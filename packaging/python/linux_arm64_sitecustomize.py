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
