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
# This file is an original work of AstroT: no code of another suite is
# incorporated in it.
# -----------------------------------------------------------------------------

# Regenerates the committed Astropy fixtures of the tile-compressed reader, one
# per codec and geometry the reader must accept:
#
#   tilecomp_gzip2_partial.fit.fz   GZIP_2, 20x18, 16x16 tiles (partial edges)
#   tilecomp_rice_partial.fit.fz    RICE_1, 29x25, 16x16 tiles (partial edges)
#   tilecomp_hcompress_partial.fit.fz HCOMPRESS_1, 37x23, 16x16 tiles
#   tilecomp_rgb_hcompress.fit.fz   HCOMPRESS_1, 3x31x45, one-plane tiles
#
# Every file is written by Astropy (an independent implementation) and carries
# a manifest with the decoded values Astropy itself reads back, plus the noise
# of the field the quantization step is derived from. `tests/tilecomp_astropy.rs`
# reads the files through the reader of the project and compares the pixels;
# the manifest keeps the comparison free of hardcoded numbers.
#
# Regenerate with:  python3 dev/scripts/gen_tilecomp_fixtures.py
# The seed and the sizes are pinned: the files are deterministic.

from __future__ import annotations

import json
from pathlib import Path

import numpy as np
from astropy.io import fits

DATA = Path(__file__).resolve().parents[2] / "crates" / "astrot-fits" / "tests" / "data"
NOISE = 0.01
SEED = 20261203

CASES = [
    # (file stem, width, height, channels, kind, method, q, dither)
    ("tilecomp_gzip2_partial", 20, 18, 1, "u16", "GZIP_2", 16.0, False),
    ("tilecomp_rice_partial", 29, 25, 1, "u16", "RICE_1", 16.0, False),
    ("tilecomp_hcompress_partial", 37, 23, 1, "u16", "HCOMPRESS_1", 16.0, False),
    ("tilecomp_rgb_hcompress", 45, 31, 3, "float", "HCOMPRESS_1", 16.0, False),
]


def field(width: int, height: int, channels: int, kind: str) -> np.ndarray:
    # The same generator as dev/scripts/check_fits_external.py: the two paths
    # compare the project with the same synthetic scenes.
    rng = np.random.default_rng(SEED)
    data = np.clip(rng.normal(0.25, NOISE, size=(channels, height, width)), 0.0, 1.0)
    if kind == "u16":
        return np.round(data * 65535.0).astype(np.uint16)
    return data.astype(np.float32)


def main() -> None:
    DATA.mkdir(parents=True, exist_ok=True)
    manifest = {
        "comment": "Fixtures of the tile-compressed reader, written by Astropy; file, decoded dump, width, height, channels, kind, method, q, dither.",
        "noise": NOISE,
        "cases": [],
    }
    for stem, w, h, c, kind, method, q, dither in CASES:
        values = field(w, h, c, kind)
        # The integer fixtures stay integers: the reader returns them in [0, 1]
        # (`value / 65535`), exactly like the plain FITS path.
        data = values[0] if c == 1 else values
        hdu = fits.CompImageHDU(
            data=data,
            compression_type=method,
            quantize_level=q,
            tile_shape=(1, 16, 16) if c == 3 else (16, 16),
            hcomp_smooth=False,
            dither_seed=42 if dither else None,
        )
        path = DATA / f"{stem}.fit.fz"
        fits.HDUList([fits.PrimaryHDU(), hdu]).writeto(path, overwrite=True)
        with fits.open(path, memmap=False) as hdul:
            decoded = np.asarray(hdul[len(hdul) - 1].data)
        # The decoded values, as Astropy reads them (physical units, float64).
        (DATA / f"{stem}.decoded.f64bin").write_bytes(
            np.ascontiguousarray(decoded, dtype="<f8").tobytes()
        )
        # One line per case, tab separated: the test reads it with `split`.
        manifest["cases"].append(
            "\t".join(
                [
                    path.name,
                    f"{stem}.decoded.f64bin",
                    str(w),
                    str(h),
                    str(c),
                    kind,
                    method,
                    f"{q:g}",
                    "1" if dither else "0",
                ]
            )
        )
        print(f"wrote {path.name}: {decoded.shape} {method} {kind}")
    (DATA / "tilecomp_fixtures.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print("wrote tilecomp_fixtures.json")


if __name__ == "__main__":
    main()
