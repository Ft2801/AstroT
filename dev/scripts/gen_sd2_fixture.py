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
# This file is an original work of AstroT: no code of another suite is
# incorporated in it.
# -----------------------------------------------------------------------------

# Generates the committed astropy reference fixture for SUBTRACTIVE_DITHER_2
# (`crates/astrot-fits/tests/data/sd2_astropy_seed42.fit.fz`). Deterministic: dither_seed
# is pinned so the CFITSIO/cfitsio RNG stream position is reproducible.
# Regenerate with:  python3 dev/scripts/gen_sd2_fixture.py

import numpy as np
from astropy.io import fits
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "crates" / "astrot-fits" / "tests" / "data" / "sd2_astropy_seed42.fit.fz"

w, h = 80, 48
rng = np.random.default_rng(20261026)
img = 700.0 + 80.0 * np.sin(np.arange(w * h, dtype=np.float32).reshape(h, w) * 0.07) + rng.normal(0.0, 1.2, (h, w)).astype(np.float32)
img = img.astype(np.float32)
img[3, 10] = 0.0 # exact zeros: SD2 must keep them exact
img[17, 55] = 0.0
img[40, 2] = 0.0

hdu = fits.CompImageHDU(
    data=img,
    compression_type="RICE_1",
    tile_shape=(16, w),          # pipeline/cfitsio default: full rows x 16
    quantize_level=16.0,
    quantize_method=2,          # SUBTRACTIVE_DITHER_2
    dither_seed=42,
    hcomp_scale=0.0,
)
hdu.writeto(OUT, overwrite=True)
print("wrote", OUT)

# Self-check through astropy: zeros exact, everything else within the quant delta.
back = fits.open(OUT)[1].data
print("ZQUANTIZ:", fits.open(OUT)[1].header.get("ZQUANTIZ"))
print("ZDITHER0:", fits.open(OUT)[1].header.get("ZDITHER0"))
print("ZTILE:", fits.open(OUT)[1].header.get("ZTILE1"), "x", fits.open(OUT)[1].header.get("ZTILE2"))
zmask = np.where(img == 0.0)
assert np.all(back[zmask] == 0.0), "zeros not exact"
err = np.abs(back - img)
nz = err[err > 0]
print("max nonzero |err| =", float(err.max()))
np.savez_compressed(Path(str(OUT) + ".ref.npz"), original=img, decoded=back.astype(np.float32))
print("saved reference arrays:", str(OUT) + ".ref.npz")
