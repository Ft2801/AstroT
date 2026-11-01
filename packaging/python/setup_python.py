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
# Prominent Notice of Modification and Original Copyright
# -----------------------------------------------------------------------------
# This file is derived from or incorporates code from TStar
# (https://github.com/Ft2801/TStar), a Professional Astrophotography
# Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
# under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
# -----------------------------------------------------------------------------
"""Build the Python runtime AstroT ships for its AI bridges, in deps/python/.

TStar bundled the embeddable Python of python.org on Windows (setup_python_dist.ps1) and a
virtual environment on macOS (setup_python_macos.sh). A virtual environment records the absolute
path of the interpreter it was made from, so it breaks once an installer moves it; this script
therefore installs a relocatable interpreter on every system and the packages into it:

    Windows         the embeddable package of python.org (the choice of TStar)
    macOS, Linux    the install_only build of python-build-standalone (python.org publishes no
                    relocatable interpreter for them)

Every archive is pinned by URL and SHA-256, like data.lock pins the catalogues; a download that
does not match is deleted and the script stops. pip is installed from its pinned wheel, the
packages from packaging/python/requirements.txt as binary wheels only, and the result is tested
by importing every module the bridges import.

    python packaging/python/setup_python.py            build deps/python for this system
    python packaging/python/setup_python.py --check    only test an existing deps/python

The installers of packaging/ copy deps/python next to the application; AstroT looks for it there
before any interpreter of the system (crates/astrot-engine/src/commands/ai_ops.rs).

Only the Python standard library is used, so any Python 3.9 or newer can run this script.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import platform
import shutil
import subprocess
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEST = ROOT / "deps" / "python"
CACHE = ROOT / "deps" / "cache"
REQUIREMENTS = Path(__file__).resolve().parent / "requirements.txt"

PYTHON_VERSION = "3.13.17"
STANDALONE = "https://github.com/astral-sh/python-build-standalone/releases/download/20261021/"

# (system, machine) -> (URL, SHA-256). The digests are the ones the publishers list
# (python.org release files API, the SHA256SUMS of the python-build-standalone release).
INTERPRETERS = {
    ("windows", "x86_64"): (
        f"https://www.python.org/ftp/python/{PYTHON_VERSION}/python-{PYTHON_VERSION}-embed-amd64.zip",
        "9e35319bffedab8b36ad44d8f377cb4f1733bcec257a0b6d04d94f01486ddb38",
    ),
    ("linux", "x86_64"): (
        STANDALONE + f"cpython-{PYTHON_VERSION}%2B20261021-x86_64-unknown-linux-gnu-install_only.tar.gz",
        "cbda6f7767884fc456860b11fd184391a9320cae00a86c0f49a1c7ac6e236f7a",
    ),
    ("linux", "aarch64"): (
        STANDALONE + f"cpython-{PYTHON_VERSION}%2B20261021-aarch64-unknown-linux-gnu-install_only.tar.gz",
        "616ab0a31b2a3f28119582f4d1943e342f13bac2ec5a8dfe8572c3c0bcadb95a",
    ),
    ("macos", "aarch64"): (
        STANDALONE + f"cpython-{PYTHON_VERSION}%2B20261021-aarch64-apple-darwin-install_only.tar.gz",
        "9c985cbf327425873469896ce748c7134b6deca8edb81e93c589ad2fc5aff445",
    ),
    ("macos", "x86_64"): (
        STANDALONE + f"cpython-{PYTHON_VERSION}%2B20261021-x86_64-apple-darwin-install_only.tar.gz",
        "b7d7c2dd63545cabe996191b6f20f0b652c7de123d9ca451dda7e5f1ebbcbbbc",
    ),
}

# The embeddable package carries no pip: it is installed from this wheel (PyPI).
PIP_WHEEL = (
    "https://files.pythonhosted.org/packages/3f/06/3e4420302363fbb71be3c7f35ce042f54bfca330e3e66b3a2e3c4cca579f/pip-26.2.2-py3-none-any.whl",
    "fd7f4dfa8190e014013b9f08f3e973f4e4c26ffd179a204895533a7254813a70",
)

# Every module the bridges of scripts/ import, checked once the packages are in place.
SELF_TEST = (
    "import numpy, tifffile, imagecodecs, astropy, onnxruntime; "
    "from astropy.io import fits; "
    "print('numpy', numpy.__version__, '| tifffile', tifffile.__version__, '| astropy', astropy.__version__, "
    "'| onnxruntime', onnxruntime.__version__, onnxruntime.get_available_providers())"
)


def host() -> tuple[str, str]:
    system = {"Windows": "windows", "Linux": "linux", "Darwin": "macos"}.get(platform.system(), platform.system().lower())
    machine = platform.machine().lower()
    machine = {"amd64": "x86_64", "x64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    return system, machine


def interpreter_path() -> Path:
    return DEST / "python.exe" if host()[0] == "windows" else DEST / "bin" / "python3"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for block in iter(lambda: fh.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def fetch(url: str, expected: str) -> Path:
    """The file of `url` in deps/cache, downloaded once and always checked against `expected`."""
    CACHE.mkdir(parents=True, exist_ok=True)
    target = CACHE / url.rsplit("/", 1)[-1].replace("%2B", "+")
    if not target.is_file() or sha256(target) != expected:
        print(f"downloading {url}")
        partial = target.with_name(target.name + ".part")
        with urllib.request.urlopen(url, timeout=120) as response, partial.open("wb") as out:
            shutil.copyfileobj(response, out)
        got = sha256(partial)
        if got != expected:
            partial.unlink()
            raise SystemExit(f"error: {url} has SHA-256 {got}, the pin is {expected}; the download was deleted")
        partial.replace(target)
    print(f"verified {target.name} ({expected[:16]}...)")
    return target


def run(*args: str) -> None:
    print("+", " ".join(args), flush=True)
    subprocess.run(args, check=True)


def install_windows(archive: Path) -> None:
    with zipfile.ZipFile(archive) as zf:
        zf.extractall(DEST)
    # The embeddable package ships `import site` commented out in its ._pth file; pip and the
    # packages need site-packages (the step 4 of TStar's setup_python_dist.ps1).
    pth = next(DEST.glob("python3*._pth"))
    text = pth.read_text(encoding="utf-8").replace("#import site", "import site")
    if "Lib\\site-packages" not in text:
        text += "Lib\\site-packages\n"
    pth.write_text(text, encoding="utf-8")
    wheel = fetch(*PIP_WHEEL)
    # pip is pure Python: its wheel unpacked into site-packages is a working pip, which then
    # reinstalls itself from the same wheel so that it is recorded like any other package.
    site_packages = DEST / "Lib" / "site-packages"
    site_packages.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(wheel) as zf:
        zf.extractall(site_packages)
    run(str(interpreter_path()), "-m", "pip", "install", "--force-reinstall", "--no-index", "--no-warn-script-location", str(wheel))


# The Visual C++ runtime the native modules of the packages load (ONNX Runtime, numpy): the
# embeddable package carries vcruntime140 alone, and a PC that never installed the Visual C++
# Redistributable has none of the others. They are copied next to python.exe, the folder Windows
# searches first, as the app-local deployment of the Visual Studio redistributable allows.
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


def vc_runtime_dirs() -> list[Path]:
    """The folders that hold the x64 Visual C++ runtime: the redistributable of the Visual Studio
    install (the newest first), then the system copy of the installed redistributable."""
    dirs: list[Path] = []
    redist = os.environ.get("VCToolsRedistDir")
    roots = [Path(redist)] if redist else []
    vswhere = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Microsoft Visual Studio" / "Installer" / "vswhere.exe"
    if vswhere.is_file():
        out = subprocess.run([str(vswhere), "-all", "-products", "*", "-property", "installationPath"], capture_output=True, text=True)
        for install in out.stdout.splitlines():
            roots.extend(sorted((Path(install.strip()) / "VC" / "Redist" / "MSVC").glob("*"), reverse=True))
    for root in roots:
        dirs.extend(sorted(root.glob("x64/Microsoft.VC14*.CRT"), reverse=True))
        dirs.extend(sorted(root.glob("x64/Microsoft.VC14*.OpenMP"), reverse=True))
    dirs.append(Path(os.environ.get("SystemRoot", r"C:\Windows")) / "System32")
    return [d for d in dirs if d.is_dir()]


def bundle_vc_runtime() -> None:
    dirs = vc_runtime_dirs()
    for name in VC_RUNTIME:
        src = next((d / name for d in dirs if (d / name).is_file()), None)
        if src is None:
            if name in VC_REQUIRED:
                raise SystemExit(f"error: {name} was not found; install the Visual Studio Build Tools (C++ workload)")
            continue
        shutil.copy2(src, DEST / name)
        print(f"bundled {name} from {src.parent}")


def install_standalone(archive: Path) -> None:
    with tarfile.open(archive) as tf:
        # The archive holds one top directory, `python/`, which becomes deps/python.
        if sys.version_info >= (3, 12):
            tf.extractall(DEST.parent, filter="data")
        else:
            tf.extractall(DEST.parent)


def build() -> None:
    key = host()
    if key not in INTERPRETERS:
        raise SystemExit(f"error: no pinned Python for {key[0]} {key[1]}; the targets are {sorted(INTERPRETERS)}")
    url, digest = INTERPRETERS[key]
    archive = fetch(url, digest)
    if DEST.exists():
        print(f"removing the previous {DEST.relative_to(ROOT)}")
        shutil.rmtree(DEST)
    DEST.mkdir(parents=True)
    if key[0] == "windows":
        install_windows(archive)
        bundle_vc_runtime()
    else:
        install_standalone(archive)
    python = str(interpreter_path())
    run(python, "-m", "pip", "install", "--disable-pip-version-check", "--no-warn-script-location", "--only-binary=:all:", "-r", str(REQUIREMENTS))
    # Byte code is written at run time where the folder is writable; none of it is shipped.
    for cache in DEST.rglob("__pycache__"):
        shutil.rmtree(cache, ignore_errors=True)


def check() -> None:
    python = interpreter_path()
    if not python.is_file():
        raise SystemExit(f"error: {python.relative_to(ROOT)} is missing; run packaging/python/setup_python.py")
    if host()[0] == "windows":
        missing = [n for n in VC_REQUIRED if not (DEST / n).is_file()]
        if missing:
            raise SystemExit(f"error: the Visual C++ runtime is not bundled ({', '.join(missing)}); run packaging/python/setup_python.py")
    run(str(python), "-I", "-c", SELF_TEST)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="only test an existing deps/python")
    args = parser.parse_args()
    if not args.check:
        build()
    check()
    print(f"the AI runtime is ready in {DEST.relative_to(ROOT)} (Python {PYTHON_VERSION})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
