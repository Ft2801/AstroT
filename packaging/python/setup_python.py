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
# This file is derived from or incorporates code from TStar
# (https://github.com/Ft2801/TStar), a Professional Astrophotography
# Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
# under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
# -----------------------------------------------------------------------------

"""Build and validate the relocatable Python used by AstroT's AI bridges.

CPython 3.12.16 comes from python-build-standalone on all six native targets; each
archive is pinned by SHA-256. Every published Python wheel, including transitive
packages, is version- and hash-locked. Windows ARM64 builds the two unavailable
wheels from verified upstream source using a separate hash-locked build environment.
The locally built wheels are verified for architecture, installed without fetching
anything and functionally tested; their hashes cannot be precomputed reproducibly.
Linux ARM64 defaults the bundled OpenBLAS to ARMV8 kernels for numerical safety;
an explicit OPENBLAS_CORETYPE environment setting is respected.

    python packaging/python/setup_python.py             build the native runtime
    python packaging/python/setup_python.py --check     verify and exercise it
    python packaging/python/setup_python.py --target aarch64  (native Windows ARM64)
    python packaging/python/setup_python.py --bootstrap DIR    Linux packaging tools

Only the standard library is needed by this orchestrator (Python 3.9 or newer).
"""

from __future__ import annotations

import argparse
import hashlib
import os
import platform
import shutil
import subprocess
import sys
import sysconfig
import tarfile
import tempfile
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from netretry import Damaged, with_retries  # noqa: E402

DEST = ROOT / "deps" / "python"
CACHE = ROOT / "deps" / "cache"
REQUIREMENTS = Path(__file__).resolve().parent / "requirements.txt"
BUILD_REQUIREMENTS = Path(__file__).resolve().parent / "build-requirements.txt"
TOOLS_REQUIREMENTS = Path(__file__).resolve().parent / "tools-requirements.txt"
COSMIC_REQUIREMENTS = Path(__file__).resolve().parent / "cosmic-requirements.txt"
# Cosmic Clarity is installed without its optional GUI dependencies; `pip check` may report
# only these as missing, every other problem fails the check.
COSMIC_DISTRIBUTION = "setiastrosuitepro"
COSMIC_SELF_TEST = (
    "import setiastro.saspro.runtime_torch, setiastro.saspro.accel_installer, "
    "setiastro.saspro.model_manager, setiastro.saspro.model_workers, setiastro.saspro.cli; "
    "print('Cosmic Clarity package OK')"
)
# The attempts and the patience of pip with a slow or busy index.
PIP_NETWORK = ("--retries", "10", "--timeout", "60")
SMOKE = Path(__file__).resolve().parent / "smoke_bridges.py"
MACOS_RUNTIME_CHECK = Path(__file__).resolve().parent / "check_macos_runtime.py"
LINUX_ARM64_SITE = Path(__file__).resolve().parent / "linux_arm64_sitecustomize.py"

PYTHON_VERSION = "3.12.16"
STANDALONE_RELEASE = "20261201"
STANDALONE = f"https://github.com/astral-sh/python-build-standalone/releases/download/{STANDALONE_RELEASE}/"

# The publisher's SHA256SUMS, 20261201, install_only_stripped variant. Do not
# change a URL or version without independently checking its publisher's digest.
INTERPRETERS = {
    ("windows", "x86_64"): (
        "x86_64-pc-windows-msvc",
        "952f83b16f7e8023bac5e1c48dba9e4c1b9a14d63341eb5433c05869093acb97",
    ),
    ("windows", "aarch64"): (
        "aarch64-pc-windows-msvc",
        "78595db52b1583c4be3491581ec4116a0973e3ec22a8f216b6675fbac544fdfd",
    ),
    ("linux", "x86_64"): (
        "x86_64-unknown-linux-gnu",
        "9c494efad4224aa6f6ed2e0083ff26abd2a743c6698451fd99758974b453a617",
    ),
    ("linux", "aarch64"): (
        "aarch64-unknown-linux-gnu",
        "75e8448caee1ad84d8ed3b923e7f48046da746b5f944acc9ff0834b5d27d4f67",
    ),
    ("macos", "aarch64"): ("aarch64-apple-darwin", "36a3944fac60849b70a557f7b3ae6bbe71ffd8776a903b836e9517067de83f65"),
    ("macos", "x86_64"): ("x86_64-apple-darwin", "67787e702e1deee0e5b718668371b122ae3df669298890c47a5a1b03874b1607"),
}

# These upstream PyPI source distributions currently have no Windows ARM64 wheel.
WINDOWS_ARM64_SOURCES = (
    (
        "pyerfa",
        "2.0.1.5",
        "https://files.pythonhosted.org/packages/71/39/63cc8291b0cf324ae710df41527faf7d331bce573899199d926b3e492260/pyerfa-2.0.1.5.tar.gz",
        "17d6b24fe4846c65d5e7d8c362dcb08199dc63b30a236aedd73875cc83e1f6c0",
    ),
    (
        "sep",
        "1.4.1",
        "https://files.pythonhosted.org/packages/a5/34/14537815638e3878209ad14aa51099a5ec73aca7ef517ad49b2b85072241/sep-1.4.1.tar.gz",
        "a0c8324ab66ee716080472cb212e4303e6c3e33b0d43763075b20d4cab793b25",
    ),
)
SELF_TEST_MODULES = ("numpy", "tifffile", "imagecodecs", "astropy", "erfa", "onnxruntime", "cv2", "sep")
SELF_TEST = (
    "import sys, numpy, tifffile, imagecodecs, astropy, erfa, onnxruntime, cv2, sep; "
    f"assert sys.version_info[:3] == {tuple(map(int, PYTHON_VERSION.split('.')))!r}, sys.version; "
    "from astropy.io import fits; "
    "print('Python', sys.version.split()[0], '| numpy', numpy.__version__, '| tifffile', tifffile.__version__, "
    "'| astropy', astropy.__version__, '| OpenCV', cv2.__version__, "
    "'| onnxruntime', onnxruntime.__version__, onnxruntime.get_available_providers())"
)


def host() -> tuple[str, str]:
    system = {"Windows": "windows", "Linux": "linux", "Darwin": "macos"}.get(
        platform.system(), platform.system().lower()
    )
    machine = platform.machine().lower()
    machine = {"amd64": "x86_64", "x64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    return system, machine


TARGET = host()[1]
PE_MACHINE = {"x86_64": 0x8664, "aarch64": 0xAA64}


def interpreter_path(folder: Path | None = None) -> Path:
    root = DEST if folder is None else folder
    return root / "python.exe" if host()[0] == "windows" else root / "bin" / "python3"


def windows_arm64() -> bool:
    return host()[0] == "windows" and TARGET == "aarch64"


def require_native(target: str) -> None:
    system, machine = host()
    if target != machine:
        raise SystemExit(f"error: Python target {target} requires its native {target} machine; this host is {machine}")
    if system == "windows":
        expected = "win-arm64" if machine == "aarch64" else "win-amd64"
        if sysconfig.get_platform().lower() != expected:
            raise SystemExit(f"error: use native {expected} Python, not {sysconfig.get_platform()}")


def pe_machine(path: Path) -> int:
    with path.open("rb") as fh:
        head = fh.read(4096)
    if head[:2] != b"MZ" or len(head) < 0x40:
        raise ValueError(f"not a PE executable: {path}")
    pe = int.from_bytes(head[0x3C:0x40], "little")
    if head[pe : pe + 4] != b"PE\0\0":
        raise ValueError(f"invalid PE header: {path}")
    return int.from_bytes(head[pe + 4 : pe + 6], "little")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for block in iter(lambda: fh.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def fetch(url: str, expected: str) -> Path:
    """Download what the cache does not hold, again while the network fails."""
    return with_retries(url.rsplit("/", 1)[-1], lambda: fetch_once(url, expected))


def fetch_once(url: str, expected: str) -> Path:
    """Download once, but always verify the bytes, including restored caches."""
    if not url.startswith("https://"):
        raise ValueError("downloads require HTTPS")
    CACHE.mkdir(parents=True, exist_ok=True)
    target = CACHE / url.rsplit("/", 1)[-1].replace("%2B", "+")
    if not target.is_file() or sha256(target) != expected:
        print(f"downloading {url}", flush=True)
        partial = target.with_name(target.name + ".part")
        try:
            with urllib.request.urlopen(url, timeout=120) as response, partial.open("wb") as out:
                if not response.geturl().startswith("https://"):
                    raise ValueError("download redirected outside HTTPS")
                shutil.copyfileobj(response, out)
            got = sha256(partial)
            if got != expected:
                raise Damaged(f"{url} has SHA-256 {got}, expected {expected}")
            partial.replace(target)
        finally:
            partial.unlink(missing_ok=True)
    print(f"verified {target.name} ({expected[:16]}...)", flush=True)
    return target


def runtime_archive(system: str, machine: str) -> Path:
    key = (system, machine)
    if key not in INTERPRETERS:
        raise SystemExit(f"error: no pinned Python for {key}; supported targets: {sorted(INTERPRETERS)}")
    triplet, digest = INTERPRETERS[key]
    name = f"cpython-{PYTHON_VERSION}%2B{STANDALONE_RELEASE}-{triplet}-install_only_stripped.tar.gz"
    return fetch(STANDALONE + name, digest)


def run(*args: str, env: dict[str, str] | None = None) -> None:
    print("+", " ".join(args), flush=True)
    subprocess.run(args, check=True, env=env)


def extract_legacy_member(tf: tarfile.TarFile, member: tarfile.TarInfo, base: Path) -> None:
    """Extract a validated member on Python versions without tarfile.data_filter.

    Do not restore archive ownership, special modes or timestamps. Links are
    created only after the caller has checked their resolved targets. A hard link
    must refer to an already extracted file; unsupported links fail closed.
    """
    path = base.joinpath(*PurePosixPath(member.name).parts)
    path.parent.mkdir(parents=True, exist_ok=True)
    if member.isdir():
        if path.is_symlink():
            raise ValueError(f"directory is an existing symlink: {member.name}")
        path.mkdir(exist_ok=True)
        path.chmod(0o755)
    elif member.isfile():
        source = tf.extractfile(member)
        if source is None:
            raise ValueError(f"cannot read archive member: {member.name}")
        with source, path.open("xb") as output:
            shutil.copyfileobj(source, output)
        path.chmod(0o755 if member.mode & 0o111 else 0o644)
    elif member.issym():
        path.symlink_to(member.linkname)
    elif member.islnk():
        target = (base / member.linkname).resolve()
        if not target.is_file():
            raise ValueError(f"hard link target not yet extracted: {member.name}")
        os.link(target, path)
    else:
        raise ValueError(f"unsupported archive member: {member.name}")


def install_standalone(archive: Path, destination: Path) -> None:
    """Unpack a pinned archive without letting members or links escape its python root."""
    CACHE.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="python-unpack-", dir=CACHE) as tmp:
        base = Path(tmp).resolve()
        root = base / "python"
        seen: set[str] = set()
        total = 0
        with tarfile.open(archive) as tf:
            tf.errorlevel = 2
            for member in tf:
                name = PurePosixPath(member.name)
                if (
                    not name.parts
                    or name.parts[0] != "python"
                    or ".." in name.parts
                    or "\\" in member.name
                    or ":" in member.name
                    or name.is_absolute()
                ):
                    raise ValueError(f"unsafe archive member: {member.name}")
                normalized = name.as_posix().rstrip("/")
                key = normalized.casefold() if sys.platform in {"win32", "darwin"} else normalized
                if key in seen or len(seen) >= 100_000:
                    raise ValueError(f"duplicate or too many archive members: {member.name}")
                seen.add(key)
                if member.size < 0 or member.size > 4 * 1024**3:
                    raise ValueError(f"invalid archive member size: {member.name}")
                total += member.size
                if total > 8 * 1024**3:
                    raise ValueError("Python runtime archive is too large")
                if not (member.isfile() or member.isdir() or member.issym() or member.islnk()):
                    raise ValueError(f"unsupported archive member: {member.name}")
                out = (base / member.name).resolve()
                if not out.is_relative_to(root):
                    raise ValueError(f"archive member escapes python/: {member.name}")
                if member.issym() or member.islnk():
                    link = PurePosixPath(member.linkname)
                    if link.is_absolute() or "\\" in member.linkname or ":" in member.linkname:
                        raise ValueError(f"unsafe archive link: {member.name}")
                    dest = (
                        (out.parent / member.linkname).resolve()
                        if member.issym()
                        else (base / member.linkname).resolve()
                    )
                    if not dest.is_relative_to(root):
                        raise ValueError(f"archive link escapes python/: {member.name}")
                if hasattr(tarfile, "data_filter"):
                    # The filter is also available on many patched Python 3.9-3.11 builds.
                    tf.extract(member, base, filter="data")
                else:
                    extract_legacy_member(tf, member, base)
        if not root.is_dir():
            raise ValueError("archive has no python/ directory")
        if destination.exists():
            shutil.rmtree(destination)
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.move(str(root), str(destination))


# The Visual C++ runtime the native modules of the packages load (ONNX Runtime, numpy): a PC
# without the Visual C++ Redistributable may be missing required DLLs. Copy them next to python.exe,
# the folder Windows searches first, using the app-local deployment of the Visual Studio runtime.
VC_RUNTIME = (
    "msvcp140.dll",
    "msvcp140_1.dll",
    "msvcp140_2.dll",
    "msvcp140_atomic_wait.dll",
    "msvcp140_codecvt_ids.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
    "concrt140.dll",
    "vcomp140.dll",
)
VC_REQUIRED = ("msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll")
# The x64 exception handling (FH4) of vcruntime140_1.dll: native ARM64 modules never load it, and the
# arm64 folder of the redistributable holds it only in its ARM64EC form, for emulated x64 code.
X64_ONLY = ("vcruntime140_1.dll",)


def vc_runtime_dirs() -> list[Path]:
    """The folders that hold the Visual C++ runtime of the target: the redistributable of the Visual
    Studio install (the newest first), then the system copy of the installed redistributable when
    the system is of the target's machine."""
    dirs: list[Path] = []
    redist = os.environ.get("VCToolsRedistDir")
    roots = [Path(redist)] if redist else []
    vswhere = (
        Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)"))
        / "Microsoft Visual Studio"
        / "Installer"
        / "vswhere.exe"
    )
    if vswhere.is_file():
        out = subprocess.run(
            [str(vswhere), "-all", "-products", "*", "-property", "installationPath"], capture_output=True, text=True
        )
        for install in out.stdout.splitlines():
            roots.extend(sorted((Path(install.strip()) / "VC" / "Redist" / "MSVC").glob("*"), reverse=True))
    arch = "arm64" if TARGET == "aarch64" else "x64"
    for root in roots:
        dirs.extend(sorted(root.glob(f"{arch}/Microsoft.VC14*.CRT"), reverse=True))
        dirs.extend(sorted(root.glob(f"{arch}/Microsoft.VC14*.OpenMP"), reverse=True))
    if TARGET == host()[1]:
        dirs.append(Path(os.environ.get("SystemRoot", r"C:\Windows")) / "System32")
    return [d for d in dirs if d.is_dir()]


def bundle_vc_runtime() -> None:
    dirs = vc_runtime_dirs()
    for name in VC_RUNTIME:
        src = next((d / name for d in dirs if (d / name).is_file()), None)
        arm_skip = TARGET == "aarch64" and name in X64_ONLY
        if src is None:
            if name in VC_REQUIRED and not arm_skip:
                raise SystemExit(f"error: {name} was not found; install the Visual Studio Build Tools (C++ workload)")
            continue
        if pe_machine(src) != PE_MACHINE[TARGET]:
            if arm_skip:
                print(f"skipped {name}: the ARM64 runtime has no native copy and needs none")
                continue
            raise SystemExit(f"error: {src} is not built for {TARGET}")
        shutil.copy2(src, DEST / name)
        print(f"bundled {name} from {src.parent}")


def pip_install(python: Path, requirements: Path) -> None:
    # The standalone archive includes pip. A normal pip install treats an already
    # installed version as satisfied without checking its wheel hash. Reinstall
    # just the locked pip entry first, then install the full transitive lock. The
    # source-built ARM64 wheels are the only other preinstalled distributions.
    lines = requirements.read_text(encoding="utf-8").splitlines()
    entries = [i for i, line in enumerate(lines) if line.startswith("pip==")]
    if len(entries) != 1:
        raise ValueError(f"expected exactly one pip pin in {requirements}")
    start = entries[0]
    end = start + 1
    while lines[end - 1].rstrip().endswith("\\"):
        if end >= len(lines):
            raise ValueError(f"truncated pip pin in {requirements}")
        end += 1
    pip_entry = "\n".join(lines[start:end]) + "\n"
    if "--hash=sha256:" not in pip_entry:
        raise ValueError(f"pip has no SHA-256 hashes in {requirements}")
    CACHE.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="pip-lock-", dir=CACHE) as tmp:
        pip_lock = Path(tmp) / "pip.txt"
        pip_lock.write_text(pip_entry, encoding="utf-8")
        run(
            str(python),
            "-I",
            "-m",
            "pip",
            "--isolated",
            "install",
            "--disable-pip-version-check",
            "--no-cache-dir",
            *PIP_NETWORK,
            "--no-deps",
            "--force-reinstall",
            "--only-binary=:all:",
            "--require-hashes",
            "-r",
            str(pip_lock),
        )
    run(
        str(python),
        "-I",
        "-m",
        "pip",
        "--isolated",
        "install",
        "--disable-pip-version-check",
        "--no-cache-dir",
        *PIP_NETWORK,
        "--no-warn-script-location",
        "--only-binary=:all:",
        "--require-hashes",
        "-r",
        str(requirements),
    )


def install_no_deps(python: Path, requirements: Path) -> None:
    """Install a hash-locked list exactly as written, without resolving dependencies."""
    run(
        str(python),
        "-I",
        "-m",
        "pip",
        "--isolated",
        "install",
        "--disable-pip-version-check",
        "--no-cache-dir",
        *PIP_NETWORK,
        "--no-warn-script-location",
        "--no-deps",
        "--only-binary=:all:",
        "--require-hashes",
        "-r",
        str(requirements),
    )


def pip_check(python: Path, env: dict[str, str]) -> None:
    """`pip check`, accepting only the dependencies Cosmic Clarity is deliberately installed without."""
    result = subprocess.run(
        [str(python), "-I", "-m", "pip", "--isolated", "check"],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    lines = [line for line in result.stdout.splitlines() if line.strip()]
    tolerated = [
        line
        for line in lines
        if line.lower().startswith(COSMIC_DISTRIBUTION + " ") and line.endswith("which is not installed.")
    ]
    problems = [line for line in lines if line not in tolerated and not line.startswith("No broken requirements")]
    print(f"pip check: {len(tolerated)} optional Cosmic Clarity dependencies left out", flush=True)
    if problems or (result.returncode and not tolerated):
        raise SystemExit("error: pip check failed:\n" + "\n".join(problems or lines))


def install_windows_arm64_sources() -> None:
    """Build verified upstream sdists natively with patched, isolated, hashed tools.

    sep 1.4.1 declares setuptools<72.2. The newer builder is deliberately used
    with --no-build-isolation and has been
    source-build tested on Linux; native Windows ARM64 CI must validate it too.
    """
    if not windows_arm64():
        raise ValueError("source build is only intended for native Windows ARM64")
    with tempfile.TemporaryDirectory(prefix="python-arm64-build-", dir=CACHE) as tmp:
        folder = Path(tmp)
        envdir = folder / "env"
        wheels = folder / "wheels"
        wheels.mkdir()
        runtime = interpreter_path()
        run(str(runtime), "-I", "-m", "venv", str(envdir))
        builder = envdir / "Scripts" / "python.exe"
        pip_install(builder, BUILD_REQUIREMENTS)
        for name, version, url, digest in WINDOWS_ARM64_SOURCES:
            source = fetch(url, digest)
            run(
                str(builder),
                "-I",
                "-m",
                "pip",
                "--isolated",
                "wheel",
                "--disable-pip-version-check",
                "--no-deps",
                "--no-index",
                "--no-build-isolation",
                "--no-cache-dir",
                "--wheel-dir",
                str(wheels),
                str(source),
            )
            candidates = list(wheels.glob(f"{name}-{version}-*.whl"))
            if len(candidates) != 1 or not candidates[0].name.endswith("win_arm64.whl"):
                raise ValueError(f"expected one Windows ARM64 wheel for {name}=={version}: {candidates}")
            wheel = candidates[0]
            with zipfile.ZipFile(wheel) as zf:
                modules = [x for x in zf.namelist() if x.endswith(".pyd")]
                if not modules:
                    raise ValueError(f"{wheel.name} has no native extension")
                for module in modules:
                    data = zf.read(module)
                    path = folder / "native-module.pyd"
                    path.write_bytes(data)
                    if pe_machine(path) != PE_MACHINE["aarch64"]:
                        raise ValueError(f"{module} of {wheel.name} is not ARM64")
            print(f"built {wheel.name} SHA-256 {sha256(wheel)}", flush=True)
            run(
                str(runtime),
                "-I",
                "-m",
                "pip",
                "--isolated",
                "install",
                "--disable-pip-version-check",
                "--no-index",
                "--no-deps",
                str(wheel),
            )


def linux_arm64_site_path(folder: Path) -> Path:
    major, minor = PYTHON_VERSION.split(".")[:2]
    return folder / "lib" / f"python{major}.{minor}" / "site-packages" / "sitecustomize.py"


def install_linux_arm64_site(folder: Path) -> None:
    """Install the conservative OpenBLAS default without replacing other customizations."""
    dest = linux_arm64_site_path(folder)
    if not dest.parent.is_dir():
        raise ValueError(f"Python site-packages is missing: {dest.parent}")
    if dest.is_symlink() or (dest.exists() and dest.read_bytes() != LINUX_ARM64_SITE.read_bytes()):
        raise ValueError(f"refusing to replace an existing sitecustomize: {dest}")
    shutil.copyfile(LINUX_ARM64_SITE, dest)


def check_linux_arm64_site(folder: Path) -> None:
    dest = linux_arm64_site_path(folder)
    if dest.is_symlink() or not dest.is_file() or dest.read_bytes() != LINUX_ARM64_SITE.read_bytes():
        raise ValueError(f"missing or altered Linux ARM64 OpenBLAS safeguard: {dest}")


def unused_folders(folder: Path) -> list[Path]:
    """What no tool of AstroT reads: the Tcl and Tk scripts, IDLE, the C headers, the QML controls,
    translations and binding sources of Qt, and the test suites of astropy and sympy. They are
    thousands of small files, and the antivirus opens each one before the setup can start."""
    windows = (folder / "Lib").is_dir()
    lib = folder / "Lib" if windows else folder / "lib" / f"python{PYTHON_VERSION.rsplit('.', 1)[0]}"
    site = lib / "site-packages"
    found = [lib / name for name in ("idlelib", "lib2to3", "turtledemo")]
    found += [folder / "tcl", folder / "include"] if windows else []
    found += [p for p in (folder / "lib").glob("t[ckdhi]*") if p.is_dir()] if not windows else []
    found += [site / "PyQt6" / "bindings", *(site / "PyQt6" / "Qt6" / name for name in ("qml", "translations", "qsci"))]
    # `astropy/tests` itself is part of astropy.
    found += [p for p in (site / "astropy").glob("*/**/tests") if p.is_dir()]
    found += [p for p in (site / "sympy").glob("**/tests") if p.is_dir()]
    return [p for p in found if p.is_dir()]


def build() -> None:
    system, _ = host()
    archive = runtime_archive(system, TARGET)
    install_standalone(archive, DEST)
    if system == "windows":
        bundle_vc_runtime()
    if windows_arm64():
        install_windows_arm64_sources()
    # For Windows ARM64 pip observes the already-installed, locally built sep and
    # pyerfa. All other installed wheels are checked against the universal lock.
    pip_install(interpreter_path(), REQUIREMENTS)
    install_no_deps(interpreter_path(), COSMIC_REQUIREMENTS)
    if system == "linux" and TARGET == "aarch64":
        install_linux_arm64_site(DEST)
    for cache in [*DEST.rglob("__pycache__"), *unused_folders(DEST)]:
        shutil.rmtree(cache, ignore_errors=True)


def check() -> None:
    python = interpreter_path()
    if not python.is_file():
        raise SystemExit(f"error: {python} is missing; run packaging/python/setup_python.py")
    if host()[0] == "linux" and TARGET == "aarch64":
        check_linux_arm64_site(DEST)
    if host()[0] == "windows":
        missing = [n for n in VC_REQUIRED if not (DEST / n).is_file()]
        if missing:
            raise SystemExit(f"error: Visual C++ runtime is missing: {', '.join(missing)}")
        if pe_machine(python) != PE_MACHINE[TARGET]:
            raise SystemExit(f"error: {python} is not built for {TARGET}")
    env = os.environ.copy()
    env.setdefault("ORT_DISABLE_TELEMETRY", "1")
    run(str(python), "-I", "-c", SELF_TEST, env=env)
    run(str(python), "-I", "-c", COSMIC_SELF_TEST, env=env)
    pip_check(python, env)
    if host()[0] == "linux":
        # Import and file presence only: do not require a GPU or Vulkan driver on CI.
        run(
            str(python),
            "-I",
            "-c",
            "from pathlib import Path; import onnxruntime_ep_webgpu as w; "
            "assert Path(w.get_library_path()).is_file(); print('WebGPU plugin:', w.get_library_path())",
            env=env,
        )
    if host()[0] == "windows" and TARGET == "x86_64":
        library = DEST / "Lib" / "site-packages" / "onnxruntime" / "capi" / "DirectML.dll"
        if not library.is_file() or pe_machine(library) != PE_MACHINE[TARGET]:
            raise ValueError(f"DirectML.dll is missing or not built for {TARGET}: {library}")
        run(
            str(python),
            "-I",
            "-c",
            "import onnxruntime as ort; p = ort.get_available_providers(); "
            "print('Available ONNX providers:', p); assert 'DmlExecutionProvider' in p",
            env=env,
        )
    if host()[0] == "macos":
        arch = "arm64" if TARGET == "aarch64" else "x86_64"
        run(sys.executable, str(MACOS_RUNTIME_CHECK), str(DEST), "--arch", arch, "--max-minimum", "14.0")
    run(str(python), "-I", "-B", str(SMOKE), env=env)


def bootstrap(destination: Path) -> None:
    """Install a patched Linux interpreter and hash-locked Pillow for packaging tools."""
    system, machine = host()
    if system != "linux":
        raise SystemExit("error: --bootstrap is for Linux release containers")
    archive = runtime_archive(system, machine)
    install_standalone(archive, destination)
    python = interpreter_path(destination)
    pip_install(python, TOOLS_REQUIREMENTS)
    run(str(python), "-I", "-m", "pip", "--isolated", "check")
    run(
        str(python),
        "-I",
        "-c",
        f"import sys, PIL; assert sys.version_info[:3] == {tuple(map(int, PYTHON_VERSION.split('.')))!r}; print('Pillow', PIL.__version__)",
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="test an existing runtime")
    parser.add_argument(
        "--target", choices=["x86_64", "aarch64"], default=host()[1], help="native machine of the runtime"
    )
    parser.add_argument("--bootstrap", type=Path, help="install the Linux packaging tools to this directory")
    args = parser.parse_args()
    global DEST, TARGET
    TARGET = args.target
    require_native(TARGET)
    if args.bootstrap is not None:
        if args.check:
            parser.error("--bootstrap and --check cannot be combined")
        bootstrap(args.bootstrap.resolve())
        return 0
    if windows_arm64():
        DEST = ROOT / "deps" / "python-arm64"
    if not args.check:
        build()
    check()
    print(f"the AI runtime is ready in {DEST.relative_to(ROOT)} (Python {PYTHON_VERSION})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
