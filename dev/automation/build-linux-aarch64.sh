#!/usr/bin/env bash
# -----------------------------------------------------------------------------
# This file is part of AstroT, a Professional Astrophotography Processing Suite.
# Copyright (C) 2026 Fabio Tempera (Ft2801)
#
# AstroT is free software: you can redistribute it and/or modify it under the
# terms of the GNU General Public License as published by the Free Software
# Foundation, either version 3 of the License, or (at your option) any later
# version. This software comes WITHOUT ANY WARRANTY. See the GNU General Public
# License at <https://www.gnu.org/licenses/> for details.
#
# This file is an original work of AstroT.
# -----------------------------------------------------------------------------
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec python3 "$HERE/build_release.py" --target aarch64-unknown-linux-gnu "$@"
