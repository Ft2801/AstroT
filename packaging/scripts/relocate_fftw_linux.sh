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
# This file is an original work of AstroT: no code of another suite is
# incorporated in it.
# -----------------------------------------------------------------------------
# Remove libtool's build-directory paths and keep only the library's own directory.
set -euo pipefail

DIR="${1:?usage: bash relocate_fftw_linux.sh <library directory>}"
command -v patchelf >/dev/null 2>&1 || { echo "error: patchelf is required for relocatable Linux FFTW" >&2; exit 1; }
for name in libfftw3f.so.3 libfftw3f_threads.so.3; do
    path="${DIR}/${name}"
    [ -f "$path" ] || { echo "error: ${path} is missing" >&2; exit 1; }
    patchelf --set-rpath "\$ORIGIN" "$path"
    [ "$(patchelf --print-rpath "$path")" = "\$ORIGIN" ] || { echo "error: invalid FFTW runpath in ${path}" >&2; exit 1; }
done
