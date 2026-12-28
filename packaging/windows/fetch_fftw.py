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

"""Fetch the FFTW libraries the Windows packages ship next to astrot.exe, in deps/fftw/.

AstroT computes the Fourier transforms of its engine-compatible tools (fftd/ffti, wiener, rl, sb,
the blind PSF estimators) with FFTW 3.3.11 in single precision, loaded at run time
(crates/astrot-fftw). The Windows build of the reference engine uses the same MSYS2 UCRT64 binaries, so the
packages are pinned by version and SHA-256 and the two FFTW libraries are checked against the
hashes of the copies of the reference engine. Windows on ARM takes the build of the MSYS2 CLANGARM64 repository
(the reference engine has none for it): the library and its POSIX threads variant, which need nothing but the C
runtime of Windows.

    python packaging/windows/fetch_fftw.py [--target x86_64|aarch64] [--check]

The result is deps/fftw/<target>/ with the DLLs and licenses/ with their licence texts. With
--check nothing is downloaded: the script only verifies an existing deps/fftw. Without the
libraries AstroT still works, with its own transforms (not bit-identical to the reference engine).
"""

from __future__ import annotations

import argparse
import hashlib
import shutil
import subprocess
import sys
import tempfile
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from netretry import Damaged, with_retries  # noqa: E402

CACHE = ROOT / "deps" / "cache"
MIRRORS = {"x86_64": "https://repo.msys2.org/mingw/ucrt64/", "aarch64": "https://repo.msys2.org/mingw/clangarm64/"}

# (package, SHA-256 of the package, files taken: {path in the package: name in deps/fftw/<target>})
PACKAGES_X64 = [
    (
        "mingw-w64-ucrt-x86_64-fftw-3.3.11-1-any.pkg.tar.zst",
        "5c3abee6745e13836db90179c1a6ec1b34c0f4988ebbf59974223bb53bffcfb3",
        {"ucrt64/bin/libfftw3f-3.dll": "libfftw3f-3.dll", "ucrt64/bin/libfftw3f_omp-3.dll": "libfftw3f_omp-3.dll"},
    ),
    (
        "mingw-w64-ucrt-x86_64-gcc-libs-16.1.0-5-any.pkg.tar.zst",
        "4dab54c95756da3e18ca375ae4c7fdeb709fc04bf209eb131c120e27704fb5b3",
        {
            "ucrt64/bin/libgomp-1.dll": "libgomp-1.dll",
            "ucrt64/share/licenses/gcc-libs/COPYING3": "licenses/gcc-libs/COPYING3",
            "ucrt64/share/licenses/gcc-libs/COPYING.RUNTIME": "licenses/gcc-libs/COPYING.RUNTIME",
        },
    ),
    (
        "mingw-w64-ucrt-x86_64-libwinpthread-14.0.0.r598.ge3d18511f-1-any.pkg.tar.zst",
        "c35d6be83d141c8cfbb61f1637dd4b53aac8f5562d766aa26d0741c40bad4e4d",
        {
            "ucrt64/bin/libwinpthread-1.dll": "libwinpthread-1.dll",
            "ucrt64/share/licenses/libwinpthread/COPYING": "licenses/libwinpthread/COPYING",
        },
    ),
]
PACKAGES_ARM64 = [
    (
        "mingw-w64-clang-aarch64-fftw-3.3.11-2-any.pkg.tar.zst",
        "6a7fb7e985f015d74bb07f94332394f84a275e742741ccbdff0cb360970aeafe",
        {
            "clangarm64/bin/libfftw3f-3.dll": "libfftw3f-3.dll",
            "clangarm64/bin/libfftw3f_threads-3.dll": "libfftw3f_threads-3.dll",
        },
    ),
]
PACKAGES = {"x86_64": PACKAGES_X64, "aarch64": PACKAGES_ARM64}
# The licence of FFTW (GPL-2.0-or-later), from the release tag of the upstream repository.
FFTW_COPYING = (
    "https://raw.githubusercontent.com/FFTW/fftw3/fftw-3.3.11/COPYING",
    "231f7edcc7352d7734a96eef0b8030f77982678c516876fcb81e25b32d68564c",
    "licenses/fftw/COPYING",
)
# The files that decide the numbers: on x86_64 byte for byte the copies the reference engine ships.
EXPECTED = {
    "x86_64": {
        "libfftw3f-3.dll": "8342e0ea84f21c00946a573232621f0fcdc6cd08b9a9dc98446828585dbe031e",
        "libfftw3f_omp-3.dll": "fb11e9897d0c5c8c39b40b122327f8f1b5d882af71ce74dff4dbaa04e5548602",
        "libgomp-1.dll": "f53cb4da77cd3ec8e9ec15c11a8fd5cfcff448e33b37da1e1eb225c455028037",
    },
    "aarch64": {},
}
REQUIRED = {
    "x86_64": ["libfftw3f-3.dll", "libfftw3f_omp-3.dll", "libgomp-1.dll", "libwinpthread-1.dll", FFTW_COPYING[2]],
    "aarch64": ["libfftw3f-3.dll", "libfftw3f_threads-3.dll", FFTW_COPYING[2]],
}


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def download(url: str, target: Path, digest: str) -> None:
    with_retries(target.name, lambda: download_once(url, target, digest))


def download_once(url: str, target: Path, digest: str) -> None:
    if target.exists() and sha256(target) == digest:
        return
    target.parent.mkdir(parents=True, exist_ok=True)
    print(f"downloading {url}")
    request = urllib.request.Request(url, headers={"User-Agent": "astrot-packaging"})
    with (
        urllib.request.urlopen(request, timeout=120) as response,
        tempfile.NamedTemporaryFile(dir=target.parent, delete=False) as tmp,
    ):
        shutil.copyfileobj(response, tmp)
    Path(tmp.name).replace(target)
    got = sha256(target)
    if got != digest:
        target.unlink()
        raise Damaged(f"{target.name} has SHA-256 {got}, expected {digest}")


def tar_program() -> str:
    # The bsdtar of Windows 10 1803+ reads zstd; Git's GNU tar does not.
    system = Path(r"C:\Windows\System32\tar.exe")
    return str(system) if system.exists() else "tar"


def extract(package: Path, members: dict[str, str], dest: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run([tar_program(), "-xf", str(package), "-C", tmp, *members], check=True)
        for inner, name in members.items():
            out = dest / name
            out.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(Path(tmp) / inner, out)


def check(dest: Path, target: str) -> list[str]:
    problems = [f"{name} is missing" for name in REQUIRED[target] if not (dest / name).is_file()]
    for name, digest in EXPECTED[target].items():
        path = dest / name
        if path.is_file() and sha256(path) != digest:
            problems.append(f"{name} is not the build the reference engine ships (SHA-256 {sha256(path)})")
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--target", choices=sorted(PACKAGES), default="x86_64", help="the architecture of the package")
    parser.add_argument("--check", action="store_true", help="only verify deps/fftw/<target>")
    args = parser.parse_args()
    dest = ROOT / "deps" / "fftw" / args.target
    if not args.check:
        if dest.exists():
            shutil.rmtree(dest)
        dest.mkdir(parents=True)
        for name, digest, members in PACKAGES[args.target]:
            package = CACHE / name
            download(MIRRORS[args.target] + name, package, digest)
            extract(package, members, dest)
        url, digest, name = FFTW_COPYING
        download(url, dest / name, digest)
    problems = check(dest, args.target)
    if problems:
        for p in problems:
            print(f"error: {p}", file=sys.stderr)
        return 1
    what = {
        "x86_64": "FFTW 3.3.11 (the build of the reference engine), libgomp, libwinpthread and their licences",
        "aarch64": "FFTW 3.3.11 (MSYS2 CLANGARM64) with its threads and its licence",
    }[args.target]
    print(f"{dest.relative_to(ROOT)}: {what}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
