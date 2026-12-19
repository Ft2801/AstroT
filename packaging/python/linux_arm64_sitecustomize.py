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
"""Conservative OpenBLAS default for the bundled Linux ARM64 interpreter.

The bundled NumPy/OpenBLAS ARMv9 SME path produced incorrect matrix results with
one emulated streaming vector length. Until numerical tests on native SVE/SME
hardware establish a safe alternative, select the ARMv8 kernels by default.
This may reduce performance. An explicit OPENBLAS_CORETYPE choice is respected.
"""

import os
import sys

if sys.platform == "linux" and os.uname().machine.lower() in {"aarch64", "arm64"}:
    os.environ.setdefault("OPENBLAS_CORETYPE", "ARMV8")
