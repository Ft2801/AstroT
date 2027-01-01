#!/usr/bin/env python3
# -----------------------------------------------------------------------------
# This file is part of AstroT, a Professional Astrophotography Processing Suite.
# Copyright (C) 2026 Fabio Tempera (Ft2801)
#
# AstroT is free software: you can redistribute it and/or modify it under the
# terms of the GNU General Public License as published by the Free Software
# Foundation, either version 3 of the License, or (at your option) any later
# version.
#
# AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
# WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
# A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
#
# You should have received a copy of the GNU General Public License along with
# AstroT.  If not, see <https://www.gnu.org/licenses/>.
#
# -----------------------------------------------------------------------------
# This file is an original work of AstroT.
# -----------------------------------------------------------------------------

"""Build and verify exactly one native release target, locally or on GitHub."""

from __future__ import annotations

import argparse
import codecs
import os
import plistlib
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import zipfile
import time
from pathlib import Path

from common import (
    ROOT,
    Report,
    ci_defaults,
    check_windows_crt_environment,
    host_details,
    machine,
    prepare_data,
    require_native_target,
    sha256,
    smoke_bundled_runtime,
    toolchain,
    verify_packaged_licenses,
    workspace_version,
)


def expected_files(version: str, target: str) -> list[str]:
    arch = target.split("-")[0]
    arch_label = "arm64" if arch == "aarch64" else "x86_64"
    # The installer first, then the portable package of the same build.
    if target.endswith("-pc-windows-msvc"):
        return [f"AstroT-{version}-windows-{arch_label}.msi", f"AstroT-{version}-windows-{arch_label}-portable.zip"]
    if target.endswith("-apple-darwin"):
        return [f"AstroT-{version}-macos-{arch_label}.dmg", f"AstroT-{version}-macos-{arch_label}-portable.zip"]
    if target.endswith("-unknown-linux-gnu"):
        # The AppImage (named by the architecture, as the update check looks for it) and the
        # Debian package.
        return [f"AstroT-{version}-{arch}.AppImage", f"AstroT-{version}-linux-{arch_label}.deb"]
    raise ValueError(f"unsupported target: {target}")


def verify_files(names: list[str], target: str) -> None:
    folder = ROOT / "dist"
    for name in names:
        path = folder / name
        if not path.is_file() or path.stat().st_size == 0:
            raise ValueError(f"missing or empty required package: {path}")
    sums = folder / f"release-{target}.SHA256SUMS.txt"
    sums.write_text("".join(f"{sha256(folder / name)}  {name}\n" for name in names), encoding="ascii")
    print(sums.read_text(encoding="ascii"), flush=True)


def clean_previous_outputs(folder: Path, names: list[str], target: str) -> None:
    # A failed build must never accidentally ship files from a previous local invocation.
    folder.mkdir(exist_ok=True)
    for name in names + [f"release-{target}.SHA256SUMS.txt"]:
        (folder / name).unlink(missing_ok=True)


def smoke_command(argv: list[str], env: dict, cwd: Path = ROOT) -> None:
    """Run a smoke command capturing its output, so a failure names the command, its exit code and
    the reason it printed (a missing DLL, a Python traceback) instead of a bare exit status."""
    proc = subprocess.run(argv, cwd=cwd, env=env, capture_output=True, text=True, errors="replace")
    if proc.returncode:
        out = ((proc.stdout or "") + (proc.stderr or "")).strip()
        raise RuntimeError(f"{shlex.join(argv)} -> exit {proc.returncode}\n{out[-4000:]}")


def msiexec_log_excerpt(log: Path, limit: int = 5200) -> str:
    """The readable reason of a failed installation, out of a Windows Installer verbose log.

    msiexec writes that log in UTF-16: read as ordinary text it is one null byte per character, which
    no annotation can show. Its tail is only the rollback epilogue ("Installation failed", the 1603
    status); the reason sits earlier, at the first action that returned 3, right after the operation
    it was performing. This keeps that window, decoded, so the failing file or action is named.
    """
    if not log.is_file():
        return "(no install log)"
    raw = log.read_bytes()
    if raw.startswith((codecs.BOM_UTF16_LE, codecs.BOM_UTF16_BE)):
        text = raw.decode("utf-16", errors="replace")
    elif raw.count(b"\x00") > len(raw) // 4:
        text = raw.decode("utf-16-le", errors="replace")
    else:
        text = raw.decode("utf-8", errors="replace")
    lines = [line.rstrip() for line in text.splitlines() if line.strip()]
    failure = re.compile(r"Return value 3|returned actual error code|MainEngineThread is returning (?!0)")
    first = next((index for index, line in enumerate(lines) if failure.search(line)), None)
    if first is None:
        return "\n".join(lines)[-limit:]
    window = lines[max(0, first - 40) : first + 3]
    return "\n".join(window)[-limit:]


def downloaded_components_smoke(cli: Path, portable: Path, scripts: Path) -> None:
    """The AI components of the installers: none inside, taken from the portable package by AstroT
    itself, then the tools run on them."""
    with tempfile.TemporaryDirectory(prefix="astrot-ai-smoke-") as tmp:
        env = os.environ.copy()
        for name in ("ASTROT_DATA_DIR", "ASTROT_PYTHON"):
            env.pop(name, None)
        env["ASTROT_AI_DIR"] = str(Path(tmp) / "ai")
        smoke_command([str(cli), "exec", f'ai_runtime get "-file={portable.resolve().as_posix()}"'], env, Path(tmp))
        python = Path(tmp) / "ai/python" / ("python.exe" if os.name == "nt" else "bin/python3")
        smoke_bundled_runtime(python, scripts)


def windows_installed_smoke(setup: Path, portable: Path) -> None:
    # The GitHub runner is disposable; never silently install on the developer's computer.
    dest = Path(os.environ["RUNNER_TEMP"]) / "AstroT-release-smoke"
    env = os.environ.copy()
    env.pop("ASTROT_DATA_DIR", None)
    # The MSI installs under Program Files for every user; `INSTALLFOLDER` is a public property, so
    # this one run redirects it under the temp folder of the runner. Every argument is one element
    # of a list: Python quotes an element with spaces the way Windows expects, so the smoke never
    # builds a command line of its own (no PowerShell, and no escaping of its own to get wrong).
    log = dest.with_name(dest.name + ".log")
    install = ["msiexec.exe", "/i", str(setup), "/qn", "/norestart", f"INSTALLFOLDER={dest}", "/l*v", str(log)]
    uninstall = ["msiexec.exe", "/x", str(setup), "/qn", "/norestart"]
    try:
        # msiexec writes its reason to the verbose log, not to the console: on a non-zero exit the
        # tail of that log is the only place the actual installation error can be read.
        proc = subprocess.run(install, cwd=ROOT, env=env, capture_output=True, text=True, errors="replace")
        if proc.returncode:
            # A full disk fails InstallFiles with the same 1603 as any other fatal error: the free
            # space of the installation drive tells the two apart without another run.
            try:
                free = (
                    f"; free on {log.parent.anchor or '/'}: {shutil.disk_usage(log.parent).free // (1024 * 1024)} MiB"
                )
            except OSError:
                free = ""
            raise RuntimeError(f"msiexec install -> exit {proc.returncode}{free}\n{msiexec_log_excerpt(log)}")
        verify_packaged_licenses(dest / "docs/docs/licenses")
        smoke_command([str(dest / "bin/astrot-cli.exe"), "--version"], env, dest)
        if (dest / "python").exists():
            raise ValueError("the setup holds the Python of the AI tools")
        downloaded_components_smoke(dest / "bin/astrot-cli.exe", portable, dest / "scripts")
    finally:
        # The uninstaller is part of the package: it runs here, and a failure above never leaves a
        # half installation behind on a runner that is kept for later jobs.
        subprocess.run(uninstall, cwd=ROOT, env=env, check=False)


def macos_dmg_smoke(image: Path, portable: Path) -> None:
    attached = subprocess.run(
        ["hdiutil", "attach", "-plist", "-nobrowse", "-readonly", str(image)], cwd=ROOT, capture_output=True, check=True
    )
    info = plistlib.loads(attached.stdout)
    mount = next(
        (entity.get("mount-point") for entity in info.get("system-entities", []) if entity.get("mount-point")), None
    )
    if not mount:
        raise ValueError("hdiutil did not report a mount point")
    try:
        bundle = Path(mount) / "AstroT.app"
        verify_packaged_licenses(bundle / "Contents/Resources/docs/docs/licenses")
        env = os.environ.copy()
        env.pop("ASTROT_DATA_DIR", None)
        subprocess.run(
            ["codesign", "--verify", "--deep", "--strict", "--verbose=2", str(bundle)], cwd=ROOT, env=env, check=True
        )
        subprocess.run([str(bundle / "Contents/MacOS/astrot-cli"), "--version"], cwd=ROOT, env=env, check=True)
        if any((bundle / "Contents/Resources").glob("python-*")):
            raise ValueError("the disk image holds the Python of the AI tools")
        downloaded_components_smoke(
            bundle / "Contents/MacOS/astrot-cli", portable, bundle / "Contents/Resources/scripts"
        )
    finally:
        detach_image(mount)


def detach_image(mount: str, attempts: int = 5) -> None:
    """Detaches a mounted disk image. Right after the smoke the volume can still be busy for a
    moment (exit 16: Spotlight indexing it, a process of the smoke not yet gone), so the detach is
    retried, and the last attempt forces it."""
    for attempt in range(attempts):
        command = ["hdiutil", "detach", mount] + (["-force"] if attempt == attempts - 1 else [])
        try:
            subprocess.run(command, cwd=ROOT, check=True)
            return
        except subprocess.CalledProcessError:
            if attempt == attempts - 1:
                raise
            time.sleep(3)


def appimage_contents_smoke(image: Path) -> None:
    """Exercise the embedded runtime and notices from an extracted AppImage."""
    with tempfile.TemporaryDirectory(prefix="astrot-appimage-smoke-") as tmp:
        env = os.environ.copy()
        env.pop("ASTROT_DATA_DIR", None)
        subprocess.run(
            [str(image.resolve()), "--appimage-extract"], cwd=tmp, env=env, check=True, stdout=subprocess.DEVNULL
        )
        package = Path(tmp) / "squashfs-root/usr"
        verify_packaged_licenses(package / "share/doc/astrot/docs/licenses")
        smoke_bundled_runtime(package / "share/astrot/python/bin/python3", package / "share/astrot/scripts")


def windows_portable_smoke(archive: Path) -> None:
    """Unpack the portable package of Windows and run it from there: the programs at the top of the
    folder, the marker of a portable copy, the notices and the bundled Python runtime."""
    with tempfile.TemporaryDirectory(prefix="astrot-portable-smoke-") as tmp:
        with zipfile.ZipFile(archive) as package:
            bad = [n for n in package.namelist() if not n.startswith("AstroT/") or ".." in Path(n).parts]
            if bad:
                raise ValueError(f"entries outside the AstroT folder: {bad[:5]}")
            package.extractall(tmp)
        folder = Path(tmp) / "AstroT"
        for name in ("astrot.exe", "astrot-cli.exe", "AstroT.portable"):
            if not (folder / name).is_file():
                raise ValueError(f"the portable package has no {name}")
        env = os.environ.copy()
        env.pop("ASTROT_DATA_DIR", None)
        verify_packaged_licenses(folder / "docs/docs/licenses")
        smoke_command([str(folder / "astrot-cli.exe"), "--version"], env, folder)
        smoke_bundled_runtime(folder / "python/python.exe", folder / "scripts")


def macos_portable_smoke(archive: Path) -> None:
    """Unpack the portable package of macOS with `ditto` and run the bundle from there."""
    with tempfile.TemporaryDirectory(prefix="astrot-portable-smoke-") as tmp:
        subprocess.run(["ditto", "-x", "-k", str(archive), tmp], cwd=ROOT, check=True)
        bundle = Path(tmp) / "AstroT.app"
        env = os.environ.copy()
        env.pop("ASTROT_DATA_DIR", None)
        subprocess.run(
            ["codesign", "--verify", "--deep", "--strict", "--verbose=2", str(bundle)], cwd=ROOT, env=env, check=True
        )
        smoke_command([str(bundle / "Contents/MacOS/astrot-cli"), "--version"], env, Path(tmp))
        verify_packaged_licenses(bundle / "Contents/Resources/docs/docs/licenses")
        python = next((bundle / "Contents/Resources").glob("python-*/bin/python3"), None)
        if python is None:
            raise ValueError("the portable package has no bundled Python")
        smoke_bundled_runtime(python, bundle / "Contents/Resources/scripts")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True)
    parser.add_argument("--github", action="store_true", help="use the disposable GitHub runner and its Rust setup")
    args = parser.parse_args()
    target = args.target
    system, arch = machine()
    # The text file with the errors of every failed step (GitHub sets its own folder and name).
    os.environ.setdefault("ASTROT_CI_REPORT_DIR", str(ROOT / "target" / "ci-report"))
    report = Report(f"Release {target}")
    ci_defaults()
    host_details()
    report.call("Cargo.lock readable", lambda: sha256(ROOT / "Cargo.lock"))
    native = report.call("Native target", lambda: require_native_target(target))
    if not native:
        # A wrong OS/architecture cannot legitimately produce or test this target.
        return report.finish()
    os.environ.setdefault("LCMS2_STATIC", "1")
    os.environ.setdefault("CARGO_INCREMENTAL", "0")
    os.environ.setdefault("CARGO_PROFILE_TEST_DEBUG", "0")
    if system == "macos":
        os.environ.setdefault("MACOSX_DEPLOYMENT_TARGET", "14.0")
    report.call("Windows CRT configuration", lambda: check_windows_crt_environment(target))
    toolchain(report, args.github, target)
    version = ""

    def read_version() -> None:
        nonlocal version
        version = workspace_version()
        print(f"Workspace version: {version}; release tag: v{version}", flush=True)

    report.call("Release version", read_version)
    # The pictures of the installers carry the version: they are rendered again for every build, so a
    # version change made without set_version.py cannot ship the pictures of the previous one.
    report.run("Installer pictures", [sys.executable, "packaging/scripts/make_assets.py"], ("Release version",))
    names = expected_files(version, target) if report.ok("Release version") else []
    report.call(
        "Clean previous target packages",
        lambda: clean_previous_outputs(ROOT / "dist", names, target),
        ("Release version",),
    )
    prepare_data(report)
    # The whole test suite of this target ran in CI (the full checks or the native build), on the
    # same commit and the same kind of machine: the release only builds, packages and smoke-tests.
    report.run(
        "Dist binaries",
        [
            "cargo",
            "+stable",
            "build",
            "--profile",
            "dist",
            "--locked",
            "--keep-going",
            "-p",
            "astrot-app",
            "-p",
            "astrot-cli",
            "--target",
            target,
        ],
        ("Rust compiler host", "Windows CRT configuration"),
    )
    binary_dir = ROOT / "target" / target / "dist"
    cli = binary_dir / ("astrot-cli.exe" if system == "windows" else "astrot-cli")
    report.run("Dist CLI smoke", [str(cli), "--version"], ("Dist binaries",))
    check = [sys.executable, "packaging/scripts/check_binaries.py", system, str(binary_dir)]
    if system == "linux":
        check += ["--max-glibc", "2.31"]
    elif system == "macos":
        check += ["--arch", "arm64" if arch == "aarch64" else "x86_64", "--min-macos", "14.0"]
    report.run("Binary compatibility", check, ("Dist binaries",))
    python_args = [sys.executable, "packaging/python/setup_python.py"]
    if system == "windows":
        python_args += ["--target", arch]
    report.run("Bundled Python runtime", python_args)
    if system == "windows":
        report.run("FFTW libraries", [sys.executable, "packaging/windows/fetch_fftw.py", "--target", arch])
    else:
        report.run("FFTW libraries", ["bash", "packaging/scripts/build_fftw.sh", target])
    fftw_dir = ROOT / "deps/fftw" / (arch if system == "windows" else target + "/lib")
    fftw_env = os.environ.copy()
    fftw_env["ASTROT_FFTW_DIR"] = str(fftw_dir)
    report.run(
        "FFTW runtime tests",
        [
            "cargo",
            "+stable",
            "test",
            "--locked",
            "-p",
            "astrot-fftw",
            "--target",
            target,
            "--lib",
            "--",
            "--include-ignored",
        ],
        ("Rust compiler host", "Windows CRT configuration", "FFTW libraries"),
        fftw_env,
    )
    base = (
        "Release version",
        "Installer pictures",
        "Clean previous target packages",
        "Dist binaries",
        "Verified data from data.lock",
        "Bundled Python runtime",
        "FFTW libraries",
        "FFTW runtime tests",
    )
    if system == "macos":
        fftw_arch = "arm64" if arch == "aarch64" else "x86_64"
        report.run(
            "FFTW binary compatibility",
            [
                sys.executable,
                "packaging/python/check_macos_runtime.py",
                f"deps/fftw/{target}/lib",
                "--arch",
                fftw_arch,
                "--max-minimum",
                "14.0",
            ],
            ("FFTW libraries",),
        )
        base += ("FFTW binary compatibility",)
    if system == "windows":
        report.run(
            "Windows installer",
            ["cmd.exe", "/d", "/c", "packaging\\windows\\build_installer.bat", version, target],
            base,
        )
        if args.github:
            report.call(
                "Installed Windows smoke",
                lambda: windows_installed_smoke(ROOT / "dist" / names[0], ROOT / "dist" / names[1]),
                ("Windows installer",),
            )
        else:
            print("Installed Windows smoke: GitHub disposable runner only; not installed on the local PC.", flush=True)
        report.call(
            "Portable Windows smoke", lambda: windows_portable_smoke(ROOT / "dist" / names[1]), ("Windows installer",)
        )
        packages = ("Windows installer", "Portable Windows smoke")
        if args.github:
            packages += ("Installed Windows smoke",)
    elif system == "macos":
        report.run("macOS disk image", ["bash", "packaging/macos/package_macos.sh", version, target], base)
        report.call(
            "macOS disk image smoke",
            lambda: macos_dmg_smoke(ROOT / "dist" / names[0], ROOT / "dist" / names[1]),
            ("macOS disk image",),
        )
        report.call(
            "Portable macOS smoke", lambda: macos_portable_smoke(ROOT / "dist" / names[1]), ("macOS disk image",)
        )
        packages = ("macOS disk image", "macOS disk image smoke", "Portable macOS smoke")
    else:
        report.run("Linux packages", ["bash", "packaging/linux/package_linux.sh", version, arch, target], base)
        appimage = next((n for n in names if n.endswith(".AppImage")), "missing.AppImage")
        deb = next((n for n in names if n.endswith(".deb")), "missing.deb")
        report.call("AppImage contents", lambda: appimage_contents_smoke(ROOT / "dist" / appimage), ("Linux packages",))
        clean_env = os.environ.copy()
        clean_env.pop("ASTROT_DATA_DIR", None)
        if args.github:
            report.run("Install Debian package", ["apt-get", "install", "-y", "./dist/" + deb], ("Linux packages",))
            report.run("Installed Debian CLI", ["astrot-cli", "--version"], ("Install Debian package",), clean_env)
            report.call(
                "Installed Debian Python",
                lambda: smoke_bundled_runtime(
                    Path("/usr/share/astrot/python/bin/python3"), Path("/usr/share/astrot/scripts")
                ),
                ("Install Debian package",),
            )
            report.call(
                "Installed Debian notices",
                lambda: verify_packaged_licenses(Path("/usr/share/doc/astrot/docs/licenses")),
                ("Install Debian package",),
            )
        else:
            print(
                "Debian installation smoke: GitHub disposable container only; not installed on the local PC.",
                flush=True,
            )
        packages = ("Linux packages", "AppImage contents")
        if args.github:
            packages += (
                "Install Debian package",
                "Installed Debian CLI",
                "Installed Debian Python",
                "Installed Debian notices",
            )
    report.call(
        "Required packages and checksums",
        lambda: verify_files(names, target),
        packages + ("Release version", "Binary compatibility", "Dist CLI smoke"),
    )
    return report.finish()


if __name__ == "__main__":
    sys.exit(main())
