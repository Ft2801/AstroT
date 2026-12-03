#!/usr/bin/env bash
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
# -----------------------------------------------------------------------------
# This file is an original work of AstroT: no code of another suite is
# incorporated in it.
# -----------------------------------------------------------------------------
#
# Build FFTW 3.3.11 in single precision for the Linux and macOS packages, into deps/fftw/<triple>.
#
#   packaging/scripts/build_fftw.sh <rust target triple>
#
# AstroT loads FFTW at run time (crates/astrot-fftw) for the Fourier transforms of its
# Siril-compatible tools; the Windows packages ship the build of Siril for Windows
# (packaging/windows/fetch_fftw.py). Here the official source, pinned by SHA-256, is built with
# the SIMD kernels of the architecture and the threads of POSIX (no OpenMP runtime to carry):
#   - Linux: inside the build container of the release (glibc 2.31), with $ORIGIN as run path;
#   - macOS: for macOS 14, the install names rewritten to @loader_path so the libraries load
#     from Contents/Frameworks.
# The result: lib/ with libfftw3f and libfftw3f_threads, and licenses/fftw/COPYING.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

TRIPLE="${1:?usage: build_fftw.sh <target triple>}"
VERSION="3.3.11"
SHA256="5630c24cdeb33b131612f7eb4b1a9934234754f9f388ff8617458d0be6f239a1"
URL="https://www.fftw.org/fftw-${VERSION}.tar.gz"
DEST="${ROOT}/deps/fftw/${TRIPLE}"
CACHE="${ROOT}/deps/cache"
WORK="${ROOT}/packaging/stage/fftw-${TRIPLE}"
# Respect the same resource budget as Cargo; callers may override FFTW separately.
JOBS="${ASTROT_FFTW_BUILD_JOBS:-${CARGO_BUILD_JOBS:-2}}"
if [[ ! "$JOBS" =~ ^[1-9][0-9]*$ ]]; then
    echo "error: ASTROT_FFTW_BUILD_JOBS/CARGO_BUILD_JOBS must be a positive integer" >&2
    exit 1
fi

case "$TRIPLE" in
    x86_64-*) SIMD=(--enable-sse2 --enable-avx --enable-avx2) ;;
    aarch64-*) SIMD=(--enable-neon) ;;
    *) echo "error: no FFTW build for ${TRIPLE}" >&2; exit 1 ;;
esac
case "$TRIPLE" in
    *-linux-gnu) command -v patchelf >/dev/null 2>&1 || { echo "error: patchelf is required for relocatable Linux FFTW" >&2; exit 1; } ;;
    *-apple-darwin) ;;
    *) echo "error: no FFTW build for ${TRIPLE}" >&2; exit 1 ;;
esac

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

mkdir -p "$CACHE"
TARBALL="${CACHE}/fftw-${VERSION}.tar.gz"
if [ ! -f "$TARBALL" ] || [ "$(sha256_of "$TARBALL")" != "$SHA256" ]; then
    echo "downloading ${URL}"
    curl --fail --show-error --location --proto '=https' --tlsv1.2 --connect-timeout 30 --max-time 300 --retry 3 --output "${TARBALL}.download" "$URL"
    mv "${TARBALL}.download" "$TARBALL"
fi
got="$(sha256_of "$TARBALL")"
[ "$got" = "$SHA256" ] || { echo "error: fftw-${VERSION}.tar.gz has SHA-256 ${got}, expected ${SHA256}" >&2; rm -f "$TARBALL"; exit 1; }

rm -rf "$WORK" "$DEST"
mkdir -p "$WORK" "$DEST/lib" "$DEST/licenses/fftw"
tar -xzf "$TARBALL" -C "$WORK"
cd "${WORK}/fftw-${VERSION}"

CONFIGURE=(--prefix="${WORK}/install" --enable-single --enable-shared --disable-static --enable-threads
    --disable-fortran --disable-doc "${SIMD[@]}")
case "$TRIPLE" in
    *-apple-darwin)
        # built on a runner of the same architecture (macos-15 arm64, macos-15-intel x86_64)
        export MACOSX_DEPLOYMENT_TARGET=14.0
        ;;
    *-linux-gnu)
        # libtool's build-directory paths are removed after installation below.
        ;;
esac
./configure "${CONFIGURE[@]}" >/dev/null
echo "Building FFTW with ${JOBS} parallel job(s)"
make -j"$JOBS" >/dev/null
make install >/dev/null

case "$TRIPLE" in
    *-apple-darwin)
        cp "${WORK}/install/lib/libfftw3f.3.dylib" "${WORK}/install/lib/libfftw3f_threads.3.dylib" "$DEST/lib/"
        install_name_tool -id "@rpath/libfftw3f.3.dylib" "$DEST/lib/libfftw3f.3.dylib"
        install_name_tool -id "@rpath/libfftw3f_threads.3.dylib" "$DEST/lib/libfftw3f_threads.3.dylib"
        old="$(otool -L "$DEST/lib/libfftw3f_threads.3.dylib" | awk '/libfftw3f\.3\.dylib/ {print $1}' | head -n1)"
        install_name_tool -change "$old" "@loader_path/libfftw3f.3.dylib" "$DEST/lib/libfftw3f_threads.3.dylib"
        ;;
    *-linux-gnu)
        # The real files under the names the loader opens (sonames). Keep only
        # $ORIGIN in RUNPATH: neither a broken Make escape nor the build path.
        cp -L "${WORK}/install/lib/libfftw3f.so.3" "${WORK}/install/lib/libfftw3f_threads.so.3" "$DEST/lib/"
        bash "${ROOT}/packaging/scripts/relocate_fftw_linux.sh" "$DEST/lib"
        ;;
esac
cp COPYING "$DEST/licenses/fftw/COPYING"
cd "$ROOT"
rm -rf "$WORK"
echo "deps/fftw/${TRIPLE}: FFTW ${VERSION} single precision with threads"
ls -l "$DEST/lib"
