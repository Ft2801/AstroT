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
# Prominent Notice of Modification and Original Copyright
# -----------------------------------------------------------------------------
# This file is an original work of AstroT: no code of another suite is
# incorporated in it.
# -----------------------------------------------------------------------------

# Builds the Linux packages of AstroT: the portable AppImage and the Debian package.
#
#   packaging/linux/package_linux.sh [version] [arch] [target-triple]
#   packaging/linux/package_linux.sh 1.0.0 x86_64 x86_64-unknown-linux-gnu
#
# The AppImage needs appimagetool, the Debian package needs dpkg-deb; each one is skipped with a
# warning when its tool is missing, and the script stops only when both are missing.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

# Without an argument the version is the one of the workspace ([workspace.package] in Cargo.toml).
WORKSPACE_VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n1)"
VERSION="${1:-${WORKSPACE_VERSION:-1.0.0}}"
ARCH="${2:-$(uname -m)}"
TRIPLE="${3:-}"
case "$ARCH" in
    x86_64 | amd64) ARCH="x86_64"; DEB_ARCH="amd64" ;;
    aarch64 | arm64) ARCH="aarch64"; DEB_ARCH="arm64" ;;
    *) echo "error: unsupported architecture ${ARCH}" >&2; exit 1 ;;
esac

APP_NAME="AstroT"
APP_ID="io.github.ft2801.astrot"
APPDIR="packaging/stage/linux/${APP_NAME}.AppDir"
PREFIX="usr"

echo "Building the ${APP_NAME} ${VERSION} packages for ${ARCH}"

python3 packaging/scripts/make_text_assets.py
python3 packaging/scripts/make_assets.py

# Only the dist profile (fat LTO, one code generation unit) is packaged.
RELEASE="target/dist"
if [ -n "$TRIPLE" ] && [ -x "target/${TRIPLE}/dist/astrot" ]; then
    RELEASE="target/${TRIPLE}/dist"
fi
[ -x "${RELEASE}/astrot" ] || { echo "error: ${RELEASE}/astrot is missing, run cargo build --profile dist first" >&2; exit 1; }
[ -d data/spcc-database ] || { echo "error: data/spcc-database is missing" >&2; exit 1; }
# The glibc the packages require is the one of the machine that built them.
GLIBC="$(ldd --version | head -n1 | grep -oE '[0-9]+\.[0-9]+$')"

# --- the AppDir shared by both packages ---------------------------------------
rm -rf "packaging/stage/linux"
mkdir -p "${APPDIR}/${PREFIX}/bin" "${APPDIR}/${PREFIX}/share/astrot" "${APPDIR}/${PREFIX}/share/doc/astrot"
cp "${RELEASE}/astrot" "${RELEASE}/astrot-cli" "${APPDIR}/${PREFIX}/bin/"
# The AI bridges and the Python runtime they run in (packaging/python/setup_python.py).
mkdir -p "${APPDIR}/${PREFIX}/share/astrot/scripts"
cp scripts/{cosmic_bridge,graxpert_bridge,rar_worker,starnet_converter}.py "${APPDIR}/${PREFIX}/share/astrot/scripts/"
cp scripts/*.tss "${APPDIR}/${PREFIX}/share/astrot/scripts/"
if [ ! -x deps/python/bin/python3 ]; then
    echo "error: deps/python is missing; run packaging/python/setup_python.py first" >&2
    exit 1
fi
cp -R deps/python "${APPDIR}/${PREFIX}/share/astrot/python"
if [ -d data ]; then
    cp -R data "${APPDIR}/${PREFIX}/share/astrot/data"
fi
# FFTW for the Fourier transforms (packaging/scripts/build_fftw.sh), in usr/lib/astrot where
# crates/astrot-fftw looks for it, with its licence.
FFTW="deps/fftw/${TRIPLE:-$(uname -m)-unknown-linux-gnu}"
if [ ! -f "${FFTW}/lib/libfftw3f.so.3" ]; then
    echo "error: ${FFTW} is missing; run packaging/scripts/build_fftw.sh ${TRIPLE:-<triple>} first" >&2
    exit 1
fi
mkdir -p "${APPDIR}/${PREFIX}/lib/astrot" "${APPDIR}/${PREFIX}/share/doc/astrot/licenses"
cp "${FFTW}"/lib/libfftw3f*.so.3 "${APPDIR}/${PREFIX}/lib/astrot/"
cp -R "${FFTW}/licenses/fftw" "${APPDIR}/${PREFIX}/share/doc/astrot/licenses/"
for doc in README.md CHANGELOG.md BUILDING.md CONTRIBUTING.md CODE_OF_CONDUCT.md SECURITY.md LICENSE NOTICE ATTRIBUTION.md LICENSE-THIRD-PARTY.md data.lock; do
    [ -f "$doc" ] && cp "$doc" "${APPDIR}/${PREFIX}/share/doc/astrot/"
done
# Keep all relative links from the packaged README usable without a source checkout.
[ -d docs ] && cp -R docs "${APPDIR}/${PREFIX}/share/doc/astrot/docs"
if [ -f packaging/README.md ]; then
    mkdir -p "${APPDIR}/${PREFIX}/share/doc/astrot/packaging"
    cp packaging/README.md "${APPDIR}/${PREFIX}/share/doc/astrot/packaging/"
fi

for size in 16 24 32 48 64 128 256 512; do
    install -Dm644 "packaging/assets/astrot-${size}.png" "${APPDIR}/${PREFIX}/share/icons/hicolor/${size}x${size}/apps/astrot.png"
done
install -Dm644 packaging/linux/astrot.desktop "${APPDIR}/${PREFIX}/share/applications/astrot.desktop"
# The AppStream entry software centres read: the name, the developer and the version.
mkdir -p "${APPDIR}/${PREFIX}/share/metainfo"
sed -e "s/__VERSION__/${VERSION}/g" -e "s/__DATE__/$(date -u +%Y-%m-%d)/g" packaging/linux/astrot.metainfo.xml.in \
    > "${APPDIR}/${PREFIX}/share/metainfo/io.github.ft2801.astrot.metainfo.xml"
# appimagetool looks for the icon the desktop entry names (Icon=astrot) at the root of the AppDir.
install -Dm644 packaging/assets/astrot-512.png "${APPDIR}/astrot.png"
ln -sf astrot.png "${APPDIR}/.DirIcon"
install -Dm755 packaging/linux/AppRun "${APPDIR}/AppRun"
cp packaging/linux/astrot.desktop "${APPDIR}/${APP_ID}.desktop"
ln -sf "${PREFIX}/bin/astrot" "${APPDIR}/astrot"

mkdir -p dist

made_any=0
if command -v appimagetool >/dev/null 2>&1; then
    echo "Building the AppImage with appimagetool"
    APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$ARCH" appimagetool --no-appstream \
        "${APPDIR}" "dist/${APP_NAME}-${VERSION}-${ARCH}.AppImage"
    chmod +x "dist/${APP_NAME}-${VERSION}-${ARCH}.AppImage"
    made_any=1
else
    echo "warning: appimagetool is missing, the AppImage is not built"
fi

if command -v dpkg-deb >/dev/null 2>&1; then
    echo "Building the Debian package with dpkg-deb"
    DEB_ROOT="packaging/stage/linux/deb"
    mkdir -p "${DEB_ROOT}/DEBIAN"
    cp -R "${APPDIR}/${PREFIX}" "${DEB_ROOT}/"
    INSTALLED_KB="$(du -sk --exclude=DEBIAN "${DEB_ROOT}" | cut -f1)"
    cat > "${DEB_ROOT}/DEBIAN/control" <<CONTROL
Package: astrot
Version: ${VERSION}
Section: graphics
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_KB}
Depends: libc6 (>= ${GLIBC}), libgcc-s1 | libgcc1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-cursor0, libwayland-egl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libgl1, libegl1
Recommends: xdg-desktop-portal | zenity, xdg-utils
Maintainer: Fabio Tempera <ft2801@users.noreply.github.com>
Homepage: https://github.com/Ft2801/AstroT
Description: professional astrophotography processing suite
 AstroT calibrates, registers, stacks and processes astronomical images: FITS, XISF, TIFF, SER and
 camera RAW, deep-sky and planetary stacking, colour calibration, stretching, star removal and the
 scripting console. The application installs its own desktop entry and icons.
CONTROL
    cat > "${DEB_ROOT}/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
POSTINST
    chmod 755 "${DEB_ROOT}/DEBIAN/postinst"
    printf '#!/bin/sh\nset -e\nexit 0\n' > "${DEB_ROOT}/DEBIAN/postrm"
    chmod 755 "${DEB_ROOT}/DEBIAN/postrm"
    dpkg-deb --root-owner-group --build "${DEB_ROOT}" "dist/astrot_${VERSION}_${DEB_ARCH}.deb"
    made_any=1
else
    echo "warning: dpkg-deb is missing, the Debian package is not built"
fi

if [ "$made_any" -eq 0 ]; then
    echo "error: neither appimagetool nor dpkg-deb is available" >&2
    exit 1
fi

cd dist
sha256sum AstroT-*.AppImage astrot_*.deb > "linux-${ARCH}.SHA256SUMS.txt" 2>/dev/null || true
cat "linux-${ARCH}.SHA256SUMS.txt"
