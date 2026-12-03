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
# This file is an original work of AstroT: no code of another suite is
# incorporated in it.
# -----------------------------------------------------------------------------
"""Build and verify exactly one native release target, locally or on GitHub."""

from __future__ import annotations

import argparse
import os
import plistlib
import subprocess
import sys
import tempfile
from pathlib import Path

from common import ROOT, Report, ci_defaults, check_windows_crt_environment, host_details, machine, prepare_data, require_native_target, sha256, smoke_bundled_runtime, smoke_portable_archive, toolchain, verify_packaged_licenses, verify_portable_archive, workspace_version


def expected_files(version: str, target: str) -> list[str]:
    arch = target.split("-")[0]
    tag = "v" + version
    portable = f"AstroT-{tag}-{target}"
    if target.endswith("-pc-windows-msvc"):
        setup_suffix = "_arm64" if arch == "aarch64" else ""
        return [f"AstroT_Setup_{version}{setup_suffix}.exe", portable + ".zip"]
    if target.endswith("-apple-darwin"):
        dmg_arch = "arm64" if arch == "aarch64" else "x86_64"
        return [f"AstroT-{version}-macos-{dmg_arch}.dmg", portable + ".tar.gz"]
    if target.endswith("-unknown-linux-gnu"):
        deb_arch = "arm64" if arch == "aarch64" else "amd64"
        return [f"AstroT-{version}-{arch}.AppImage", f"astrot_{version}_{deb_arch}.deb", portable + ".tar.gz"]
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


def windows_installed_smoke(setup: Path) -> None:
    # The GitHub runner is disposable; never silently install on the developer's computer.
    dest = Path(os.environ["RUNNER_TEMP"]) / "AstroT-release-smoke"
    script = (
        "$ErrorActionPreference='Stop'; "
        "$p=Start-Process -Wait -PassThru -FilePath $env:ASTROT_SETUP "
        "-ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/CURRENTUSER',('/DIR='+$env:ASTROT_SMOKE_DEST)); "
        "if ($p.ExitCode -ne 0) { throw ('installer exit code '+$p.ExitCode) }"
    )
    env = os.environ.copy()
    env.update(ASTROT_SETUP=str(setup), ASTROT_SMOKE_DEST=str(dest))
    env.pop("ASTROT_DATA_DIR", None)
    subprocess.run(["powershell.exe", "-NoProfile", "-Command", script], cwd=ROOT, env=env, check=True)
    verify_packaged_licenses(dest / "docs/docs/licenses")
    subprocess.run([str(dest / "bin/astrot-cli.exe"), "--version"], cwd=dest, env=env, check=True)
    smoke_bundled_runtime(dest / "python/python.exe", dest / "scripts")


def macos_dmg_smoke(image: Path) -> None:
    attached = subprocess.run(["hdiutil", "attach", "-plist", "-nobrowse", "-readonly", str(image)], cwd=ROOT, capture_output=True, check=True)
    info = plistlib.loads(attached.stdout)
    mount = next((entity.get("mount-point") for entity in info.get("system-entities", []) if entity.get("mount-point")), None)
    if not mount:
        raise ValueError("hdiutil did not report a mount point")
    try:
        bundle = Path(mount) / "AstroT.app"
        verify_packaged_licenses(bundle / "Contents/Resources/docs/docs/licenses")
        env = os.environ.copy()
        env.pop("ASTROT_DATA_DIR", None)
        subprocess.run(["codesign", "--verify", "--deep", "--strict", "--verbose=2", str(bundle)], cwd=ROOT, env=env, check=True)
        subprocess.run([str(bundle / "Contents/MacOS/astrot-cli"), "--version"], cwd=ROOT, env=env, check=True)
        python = next((bundle / "Contents/Resources").glob("python-*/bin/python3"), None)
        if python is None:
            raise ValueError("the disk image has no bundled Python")
        smoke_bundled_runtime(python, bundle / "Contents/Resources/scripts")
    finally:
        subprocess.run(["hdiutil", "detach", mount], cwd=ROOT, check=True)


def appimage_contents_smoke(image: Path) -> None:
    """Exercise the embedded runtime and notices from an extracted AppImage."""
    with tempfile.TemporaryDirectory(prefix="astrot-appimage-smoke-") as tmp:
        env = os.environ.copy()
        env.pop("ASTROT_DATA_DIR", None)
        subprocess.run([str(image.resolve()), "--appimage-extract"], cwd=tmp, env=env, check=True, stdout=subprocess.DEVNULL)
        package = Path(tmp) / "squashfs-root/usr"
        verify_packaged_licenses(package / "share/doc/astrot/docs/licenses")
        smoke_bundled_runtime(package / "share/astrot/python/bin/python3", package / "share/astrot/scripts")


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
    names = expected_files(version, target) if report.ok("Release version") else []
    report.call("Clean previous target packages", lambda: clean_previous_outputs(ROOT / "dist", names, target), ("Release version",))
    prepare_data(report)
    report.run("Release target tests", ["cargo", "+stable", "test", "--workspace", "--locked", "--no-fail-fast", "--target", target], ("Rust compiler host", "Windows CRT configuration", "Verified data from data.lock"))
    report.run("Dist binaries", ["cargo", "+stable", "build", "--profile", "dist", "--locked", "--keep-going", "-p", "astrot-app", "-p", "astrot-cli", "--target", target], ("Rust compiler host", "Windows CRT configuration"))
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
    report.run("FFTW runtime tests", ["cargo", "+stable", "test", "--locked", "-p", "astrot-fftw", "--target", target, "--lib", "--", "--include-ignored"], ("Rust compiler host", "Windows CRT configuration", "FFTW libraries"), fftw_env)
    base = ("Release version", "Clean previous target packages", "Dist binaries", "Verified data from data.lock", "Bundled Python runtime", "FFTW libraries", "FFTW runtime tests")
    if system == "macos":
        fftw_arch = "arm64" if arch == "aarch64" else "x86_64"
        report.run("FFTW binary compatibility", [sys.executable, "packaging/python/check_macos_runtime.py", f"deps/fftw/{target}/lib", "--arch", fftw_arch, "--max-minimum", "14.0"], ("FFTW libraries",))
        base += ("FFTW binary compatibility",)
    if system == "windows":
        report.run("Windows installer", ["cmd.exe", "/d", "/c", "packaging\\windows\\build_installer.bat", version, target], base)
        report.run("Windows portable archive", ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "packaging/windows/portable_zip.ps1", "-Version", "v" + version, "-Target", target], base)
        report.call("Portable archive contents", lambda: verify_portable_archive(ROOT / "dist" / names[1], target, "v" + version), ("Windows portable archive",))
        report.call("Portable archive executable smoke", lambda: smoke_portable_archive(ROOT / "dist" / names[1], target, "v" + version), ("Portable archive contents",))
        if args.github:
            report.call("Installed Windows smoke", lambda: windows_installed_smoke(ROOT / "dist" / names[0]), ("Windows installer",))
        else:
            print("Installed Windows smoke: GitHub disposable runner only; not installed on the local PC.", flush=True)
        packages = ("Windows installer", "Windows portable archive", "Portable archive contents", "Portable archive executable smoke")
        if args.github:
            packages += ("Installed Windows smoke",)
    elif system == "macos":
        report.run("Portable archive", ["bash", "dev/scripts/package_release.sh", "v" + version, target], base)
        report.call("Portable archive contents", lambda: verify_portable_archive(ROOT / "dist" / names[1], target, "v" + version), ("Portable archive",))
        report.call("Portable archive executable smoke", lambda: smoke_portable_archive(ROOT / "dist" / names[1], target, "v" + version), ("Portable archive contents",))
        report.run("macOS disk image", ["bash", "packaging/macos/package_macos.sh", version, target], base)
        report.call("macOS disk image smoke", lambda: macos_dmg_smoke(ROOT / "dist" / names[0]), ("macOS disk image",))
        packages = ("Portable archive", "Portable archive contents", "Portable archive executable smoke", "macOS disk image", "macOS disk image smoke")
    else:
        report.run("Portable archive", ["bash", "dev/scripts/package_release.sh", "v" + version, target], base)
        report.call("Portable archive contents", lambda: verify_portable_archive(ROOT / "dist" / names[2], target, "v" + version), ("Portable archive",))
        report.call("Portable archive executable smoke", lambda: smoke_portable_archive(ROOT / "dist" / names[2], target, "v" + version), ("Portable archive contents",))
        report.run("AppImage", ["bash", "packaging/linux/package_linux.sh", version, arch, target, "appimage"], base)
        report.run("Debian package", ["bash", "packaging/linux/package_linux.sh", version, arch, target, "deb"], base)
        clean_env = os.environ.copy()
        clean_env.pop("ASTROT_DATA_DIR", None)
        clean_env["APPIMAGE_EXTRACT_AND_RUN"] = "1"
        report.run("AppImage smoke", [str(ROOT / "dist" / names[0]) if names else "missing", "--version"], ("AppImage",), clean_env)
        report.call("AppImage contents smoke", lambda: appimage_contents_smoke(ROOT / "dist" / names[0]), ("AppImage",))
        if args.github:
            report.run("Install Debian package", ["apt-get", "install", "-y", "./dist/" + names[1] if names else "missing"], ("Debian package",))
            report.run("Installed Debian CLI", ["astrot-cli", "--version"], ("Install Debian package",), clean_env)
            report.call("Installed Debian Python", lambda: smoke_bundled_runtime(Path("/usr/share/astrot/python/bin/python3"), Path("/usr/share/astrot/scripts")), ("Install Debian package",))
            report.call("Installed Debian notices", lambda: verify_packaged_licenses(Path("/usr/share/doc/astrot/docs/licenses")), ("Install Debian package",))
        else:
            print("Debian installation smoke: GitHub disposable container only; not installed on the local PC.", flush=True)
        packages = ("Portable archive", "Portable archive contents", "Portable archive executable smoke", "AppImage", "AppImage smoke", "AppImage contents smoke", "Debian package")
        if args.github:
            packages += ("Install Debian package", "Installed Debian CLI", "Installed Debian Python", "Installed Debian notices")
    report.call("Required packages and checksums", lambda: verify_files(names, target), packages + ("Release version", "Binary compatibility", "Dist CLI smoke", "Release target tests"))
    return report.finish()


if __name__ == "__main__":
    sys.exit(main())
