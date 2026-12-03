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

# Assemble an AstroT release package for one target, as produced by the release workflow.
#   dev/scripts/package_release.sh <version-tag> <rust-target-triple>
# Expects the dist-profile binaries already built (target/<triple>/dist or target/dist when the
# host triple matches) and writes dist/AstroT-<version>-<triple>.tar.gz with the layout documented
# in BUILDING.md.

set -euo pipefail
VERSION="${1:?usage: package_release.sh <version> <target-triple>}"
TARGET="${2:?usage: package_release.sh <version> <target-triple>}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
NAME="AstroT-${VERSION}-${TARGET}"
# Only the dist profile (fat LTO, one code generation unit) is packaged.
BIN_DIR="${ROOT}/target/${TARGET}/dist"

if [ ! -x "${BIN_DIR}/astrot" ]; then
    BIN_DIR="${ROOT}/target/dist"
fi
for bin in astrot astrot-cli; do
    if [ ! -x "${BIN_DIR}/${bin}" ]; then
        echo "error: ${BIN_DIR}/${bin} is missing; run cargo +stable build --locked --profile dist first" >&2
        exit 1
    fi
done

WORK="${ROOT}/dist/.work-${NAME}"
rm -rf "${WORK}"
mkdir -p "${WORK}/${NAME}/bin" "${WORK}/${NAME}/share/astrot"
cp "${BIN_DIR}/astrot" "${BIN_DIR}/astrot-cli" "${WORK}/${NAME}/bin/"
DATA_DIR="${ASTROT_PACKAGE_DATA_DIR:-${ROOT}/data}"
if [ -d "${DATA_DIR}" ]; then
    cp -R "${DATA_DIR}" "${WORK}/${NAME}/share/astrot/data"
fi
# When the release build has prepared FFTW, keep it next to the portable binaries.
if [ -d "${ROOT}/deps/fftw/${TARGET}/lib" ]; then
    cp -L "${ROOT}/deps/fftw/${TARGET}/lib/"* "${WORK}/${NAME}/bin/"
    mkdir -p "${WORK}/${NAME}/licenses"
    cp -R "${ROOT}/deps/fftw/${TARGET}/licenses/fftw" "${WORK}/${NAME}/licenses/"
fi
# The AI bridges and the Python runtime they run in (packaging/python/setup_python.py).
mkdir -p "${WORK}/${NAME}/share/astrot/scripts"
cp "${ROOT}"/scripts/{astrot_onnx,cosmic_bridge,graxpert_bridge,rar_worker,starnet_converter}.py "${WORK}/${NAME}/share/astrot/scripts/"
cp "${ROOT}"/scripts/*.tss "${WORK}/${NAME}/share/astrot/scripts/"
if [ ! -d "${ROOT}/deps/python" ]; then
    echo "error: ${ROOT}/deps/python is missing; run packaging/python/setup_python.py first" >&2
    exit 1
fi
cp -R "${ROOT}/deps/python" "${WORK}/${NAME}/share/astrot/python"
for doc in README.md CHANGELOG.md BUILDING.md CONTRIBUTING.md CODE_OF_CONDUCT.md SECURITY.md LICENSE NOTICE ATTRIBUTION.md LICENSE-THIRD-PARTY.md data.lock; do
    if [ -f "${ROOT}/${doc}" ]; then
        cp "${ROOT}/${doc}" "${WORK}/${NAME}/"
    fi
done
# Preserve the relative documentation links in README.md for users of portable archives.
if [ -d "${ROOT}/docs" ]; then
    cp -R "${ROOT}/docs" "${WORK}/${NAME}/docs"
fi
if [ -f "${ROOT}/packaging/README.md" ]; then
    mkdir -p "${WORK}/${NAME}/packaging"
    cp "${ROOT}/packaging/README.md" "${WORK}/${NAME}/packaging/"
fi

mkdir -p "${ROOT}/dist"
rm -f "${ROOT}/dist/${NAME}.tar.gz"
tar -C "${WORK}" -czf "${ROOT}/dist/${NAME}.tar.gz" "${NAME}"
rm -rf "${WORK}"
echo "wrote dist/${NAME}.tar.gz"
