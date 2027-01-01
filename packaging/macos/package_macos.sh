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
# This file is an original work of AstroT.
# -----------------------------------------------------------------------------

# Builds the macOS application bundle and the disk image of AstroT.
#
#   packaging/macos/package_macos.sh [version] [target-triple ...]
#   packaging/macos/package_macos.sh 1.0.0 aarch64-apple-darwin
#   packaging/macos/package_macos.sh 1.0.0 x86_64-apple-darwin aarch64-apple-darwin
#
# Two triples are merged into one universal application with `lipo`. Set CODESIGN_IDENTITY to
# sign with a Developer ID and NOTARIZE_PROFILE to notarise and staple the image. Next to the disk
# image the script writes the portable package: the same signed bundle in a zip archive.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

# Without an argument the version is the one of the workspace ([workspace.package] in Cargo.toml).
WORKSPACE_VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n1)"
if [ -z "$WORKSPACE_VERSION" ]; then
    echo "error: cannot read the version from [workspace.package] in Cargo.toml" >&2
    exit 1
fi
VERSION="${1:-$WORKSPACE_VERSION}"
shift || true
TRIPLES=("$@")

APP_NAME="AstroT"
BUNDLE="packaging/stage/macos/${APP_NAME}.app"
CONTENTS="${BUNDLE}/Contents"
# One disk image per architecture (Apple Silicon `arm64`, Intel `x86_64`), each with its own Python
# runtime; two triples make one universal image instead.
if [ "${#TRIPLES[@]}" -gt 1 ]; then
    DMG_ARCH="universal"
else
    case "${TRIPLES[0]:-$(uname -m)}" in
        aarch64* | arm64*) DMG_ARCH="arm64" ;;
        *) DMG_ARCH="x86_64" ;;
    esac
fi
DMG_NAME="${APP_NAME}-${VERSION}-macos-${DMG_ARCH}.dmg"
PORTABLE_NAME="${APP_NAME}-${VERSION}-macos-${DMG_ARCH}-portable.zip"

echo "Building the ${APP_NAME} ${VERSION} application bundle"

python3 packaging/scripts/make_text_assets.py
python3 packaging/scripts/make_assets.py

binary_for() {
    # The path of a binary of the dist profile (fat LTO, one code generation unit) of one triple,
    # or of the default dist directory: no other profile is packaged.
    local triple="$1"
    if [ -n "$triple" ] && [ -f "target/${triple}/dist/astrot" ]; then
        echo "target/${triple}/dist/$2"
    else
        echo "target/dist/$2"
    fi
}

DATA_DIR="${ASTROT_PACKAGE_DATA_DIR:-data}"
[ -d "${DATA_DIR}/spcc-database" ] || { echo "error: ${DATA_DIR}/spcc-database is missing" >&2; exit 1; }

rm -rf "packaging/stage/macos"
mkdir -p "${CONTENTS}/MacOS" "${CONTENTS}/Resources/docs"

if [ "${#TRIPLES[@]}" -eq 0 ]; then
    cp "$(binary_for "" astrot)" "${CONTENTS}/MacOS/astrot"
    cp "$(binary_for "" astrot-cli)" "${CONTENTS}/MacOS/astrot-cli"
else
    for tool in astrot astrot-cli; do
        inputs=()
        for triple in "${TRIPLES[@]}"; do
            path="$(binary_for "$triple" "$tool")"
            [ -f "$path" ] || { echo "error: ${path} is missing, build it first" >&2; exit 1; }
            inputs+=("$path")
        done
        if [ "${#inputs[@]}" -gt 1 ]; then
            lipo -create "${inputs[@]}" -output "${CONTENTS}/MacOS/${tool}"
        else
            cp "${inputs[0]}" "${CONTENTS}/MacOS/${tool}"
        fi
    done
fi
chmod +x "${CONTENTS}/MacOS/astrot" "${CONTENTS}/MacOS/astrot-cli"

cp packaging/assets/AstroT.icns "${CONTENTS}/Resources/AstroT.icns"
if [ -d "$DATA_DIR" ]; then
    cp -R "$DATA_DIR" "${CONTENTS}/Resources/data"
fi
for doc in README.md CHANGELOG.md BUILDING.md CONTRIBUTING.md CODE_OF_CONDUCT.md SECURITY.md LICENSE NOTICE ATTRIBUTION.md LICENSE-THIRD-PARTY.md data.lock; do
    [ -f "$doc" ] && cp "$doc" "${CONTENTS}/Resources/docs/"
done
# Keep all relative links from the packaged README usable without a source checkout.
[ -d docs ] && cp -R docs "${CONTENTS}/Resources/docs/docs"
if [ -f packaging/README.md ]; then
    mkdir -p "${CONTENTS}/Resources/docs/packaging"
    cp packaging/README.md "${CONTENTS}/Resources/docs/packaging/"
fi

# The AI bridges. The Python runtime they run in goes only in the portable package, below.
mkdir -p "${CONTENTS}/Resources/scripts"
cp scripts/astrot_onnx.py scripts/cosmic_setup.py scripts/graxpert_bridge.py scripts/rar_worker.py scripts/starnet_converter.py "${CONTENTS}/Resources/scripts/"
cp scripts/*.atsf "${CONTENTS}/Resources/scripts/"
HOST_ARCH="$(uname -m)"
[ "$HOST_ARCH" = "arm64" ] && HOST_ARCH="aarch64"

# FFTW for the Fourier transforms (packaging/scripts/build_fftw.sh), in Contents/Frameworks where
# crates/astrot-fftw looks for it: one build per triple, joined with lipo for a universal bundle.
mkdir -p "${CONTENTS}/Frameworks" "${CONTENTS}/Resources/docs/licenses"
# (an empty array is not expanded under `set -u` by the bash 3.2 of macOS)
if [ "${#TRIPLES[@]}" -eq 0 ]; then
    FFTW_TRIPLES=("${HOST_ARCH}-apple-darwin")
else
    FFTW_TRIPLES=("${TRIPLES[@]}")
fi
lib=libfftw3f.3.dylib
inputs=()
for triple in "${FFTW_TRIPLES[@]}"; do
    path="deps/fftw/${triple}/lib/${lib}"
    [ -f "$path" ] || { echo "error: ${path} is missing; run packaging/scripts/build_fftw.sh ${triple} first" >&2; exit 1; }
    inputs+=("$path")
done
if [ "${#inputs[@]}" -gt 1 ]; then
    lipo -create "${inputs[@]}" -output "${CONTENTS}/Frameworks/${lib}"
else
    cp "${inputs[0]}" "${CONTENTS}/Frameworks/${lib}"
fi
cp -R "deps/fftw/${FFTW_TRIPLES[0]}/licenses/fftw" "${CONTENTS}/Resources/docs/licenses/"
python3 packaging/scripts/crate_licenses.py "${CONTENTS}/Resources/docs/licenses/RUST-CRATES.txt" aarch64-apple-darwin x86_64-apple-darwin

sed -e "s/__VERSION__/${VERSION}/g" -e "s/__YEAR__/$(date -u +%Y)/g" packaging/macos/Info.plist.in > "${CONTENTS}/Info.plist"
printf 'APPL????' > "${CONTENTS}/PkgInfo"

# `codesign --deep` does not reach the native code under Resources: every library and program of
# the Python runtimes is signed first, as the notary service requires of each Mach-O file.
sign_runtime() {
    local identity="$1"
    shift
    # the bundle of the disk image has no runtime
    compgen -G "${CONTENTS}/Resources/python-*" >/dev/null || return 0
    find "${CONTENTS}"/Resources/python-* -type f \( -name '*.so' -o -name '*.dylib' -o -perm -u+x \) -print0 |
        while IFS= read -r -d '' file; do
            if file -b "$file" | grep -q 'Mach-O'; then
                codesign --force "$@" --sign "$identity" "$file"
            fi
        done
}

sign_bundle() {
    if [ -n "${CODESIGN_IDENTITY:-}" ]; then
        echo "Signing with ${CODESIGN_IDENTITY}"
        sign_runtime "${CODESIGN_IDENTITY}" --options runtime --timestamp
        codesign --force --deep --options runtime --timestamp --sign "${CODESIGN_IDENTITY}" "$BUNDLE"
    else
        echo "Signing ad hoc (set CODESIGN_IDENTITY to sign with a Developer ID)"
        sign_runtime -
        codesign --force --deep --sign - "$BUNDLE"
    fi
    codesign --verify --verbose=2 "$BUNDLE"
}
sign_bundle

mkdir -p dist
STAGE="packaging/stage/macos/dmg"
rm -rf "$STAGE"
mkdir -p "$STAGE"
cp -R "$BUNDLE" "$STAGE/"
ln -s /Applications "$STAGE/Applications"

if command -v create-dmg >/dev/null 2>&1; then
    # A plain window: the application on the left, the folder of the applications on the right.
    rm -f "dist/${DMG_NAME}"
    create-dmg \
        --volname "${APP_NAME} ${VERSION}" \
        --volicon "packaging/assets/AstroT.icns" \
\
        --window-pos 200 120 \
        --window-size 660 430 \
        --icon-size 96 \
        --icon "${APP_NAME}.app" 190 196 \
        --hide-extension "${APP_NAME}.app" \
        --app-drop-link 470 196 \
        --no-internet-enable \
        "dist/${DMG_NAME}" "$STAGE" || {
        # create-dmg returns 2 when the Finder cannot script the window: the image is still built.
        [ -f "dist/${DMG_NAME}" ] || exit 1
    }
else
    hdiutil create -volname "${APP_NAME} ${VERSION}" -srcfolder "$STAGE" -ov -format UDZO "dist/${DMG_NAME}"
fi

if [ -n "${NOTARIZE_PROFILE:-}" ]; then
    echo "Notarising with the profile ${NOTARIZE_PROFILE}"
    xcrun notarytool submit "dist/${DMG_NAME}" --keychain-profile "${NOTARIZE_PROFILE}" --wait
    xcrun stapler staple "dist/${DMG_NAME}"
fi

# The Python runtime of the AI tools (packaging/python/setup_python.py), in the portable package
# only: thousands of files that the system checks before the application opens. AstroT takes it from
# there the first time a tool needs it (`ai_runtime`). It is native code of one architecture, so the
# bundle carries one per triple, in Resources/python-<arch>: from deps/python-<arch>, or from
# deps/python for the architecture of this machine.
ARCHES=()
if [ "${#TRIPLES[@]}" -eq 0 ]; then
    ARCHES=("$HOST_ARCH")
else
    for triple in "${TRIPLES[@]}"; do
        ARCHES+=("${triple%%-*}")
    done
fi
for arch in "${ARCHES[@]}"; do
    src="deps/python-${arch}"
    if [ ! -d "$src" ] && [ "$arch" = "$HOST_ARCH" ]; then
        src="deps/python"
    fi
    if [ ! -x "${src}/bin/python3" ]; then
        echo "error: no Python runtime for ${arch} (${src}); run packaging/python/setup_python.py on that architecture" >&2
        exit 1
    fi
    cp -R "$src" "${CONTENTS}/Resources/python-${arch}"
done
sign_bundle

# The portable package: the bundle as it is, runnable from any folder or drive. `ditto` keeps the
# signature, the links of the Python framework and the extended attributes of the bundle.
rm -f "dist/${PORTABLE_NAME}"
ditto -c -k --sequesterRsrc --keepParent "$BUNDLE" "dist/${PORTABLE_NAME}"

shasum -a 256 "dist/${DMG_NAME}" > "dist/${DMG_NAME}.sha256"
echo
echo "dist/${DMG_NAME}"
echo "dist/${PORTABLE_NAME}"
