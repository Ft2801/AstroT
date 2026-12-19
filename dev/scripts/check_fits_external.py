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
"""Cross-check the tile-compressed FITS reader and writer with Astropy.

The Rust tests of the project compare the files of the project with the files
of Astropy case by case. This script repeats the comparison through the CLI of
the tree and always with *another* implementation on the other side:

1. Astropy writes HCOMPRESS_1, RICE_1, GZIP_1 and GZIP_2 files with partial edge
   tiles, quantized floating point with and without dithering, and a
   three-channel image. `astrot-cli convert <file.fz> <plain.fits>` reads each
   one and Astropy reads the plain output back: the pixels are compared with the
   values Astropy itself decoded, inside the quantization step. The read
   direction never depends on the writer of the project.
2. `astrot-cli script` writes with `setcompress 1 -type=hcompress`, Astropy
   reads the result and compares it with the source: the write direction is
   checked by the independent reader.
3. A last tile narrower than 4 pixels is refused with a message naming the axis
   (a file Astropy could not decode is never written).

Usage:

    python3 dev/scripts/check_fits_external.py --cli target/debug/astrot-cli [--keep DIR]

It needs Astropy (the runtime of the AI tools has it) and the `astrot-cli`
binary. It is not part of `cargo test`: nothing here builds the project.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from astropy.io import fits

#: The noise of the synthetic fields: the quantization step is `noise / q`.
NOISE = 0.01

#: (name, width, height, channels, kind, method, q, dither). Every size leaves
#: a partial last tile (16-pixel tiles) while keeping at least 4 pixels on both
#: axes of that tile, the floor HCOMPRESS enforces.
CASES = [
    ("hcompress-mono-partial", 37, 23, 1, "float", "HCOMPRESS_1", 16.0, False),
    ("hcompress-rgb-partial", 45, 31, 3, "float", "HCOMPRESS_1", 16.0, False),
    ("hcompress-float-dithered", 36, 28, 1, "float", "HCOMPRESS_1", 4.0, True),
    ("rice-u16-partial", 29, 25, 1, "u16", "RICE_1", 16.0, False),
    ("gzip2-u16-partial", 20, 18, 1, "u16", "GZIP_2", 16.0, False),
    ("gzip1-float", 21, 13, 1, "float", "GZIP_1", 16.0, False),
]

#: The write direction uses these, with the geometry of the first entry.
WRITE_CASES = ["hcompress-mono-partial", "hcompress-rgb-partial"]


def field(width: int, height: int, channels: int, kind: str) -> np.ndarray:
    """A deterministic field with measurable noise: (channels, height, width)."""
    rng = np.random.default_rng(20261203)
    data = np.clip(rng.normal(0.25, NOISE, size=(channels, height, width)), 0.0, 1.0)
    if kind == "u16":
        return np.round(data * 65535.0).astype(np.uint16)
    return data.astype(np.float32)


def tile_shape(width: int, height: int, channels: int):
    """16-pixel tiles that leave a partial row and column on both axes."""
    if channels == 3:
        return (1, min(16, height), min(16, width))
    return (min(16, height), min(16, width))


def write_astropy(path: Path, values: np.ndarray, method: str, q: float, dither: bool) -> None:
    """A compressed file of Astropy: the independent writer of case 1."""
    channels, height, width = values.shape
    if channels == 1:
        values = values[0]
    hdu = fits.CompImageHDU(
        data=values,
        compression_type=method,
        quantize_level=q,
        tile_shape=tile_shape(width, height, channels),
        hcomp_smooth=False,
        dither_seed=42 if dither else None,
    )
    fits.HDUList([fits.PrimaryHDU(), hdu]).writeto(path, overwrite=True)


def decoded_by_astropy(path: Path) -> np.ndarray:
    """The image of a file, whichever HDU holds it (a plain write is the primary one)."""
    with fits.open(path, memmap=False) as hdul:
        for index in range(len(hdul) - 1, -1, -1):
            hdu = hdul[index]
            data = getattr(hdu, "data", None)
            if data is not None and getattr(data, "shape", ()):
                return np.asarray(data)
    raise AssertionError(f"no image in {path}")


def run(cli: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run([str(cli), *args], capture_output=True, text=True, check=False)


def one_plane(arr: np.ndarray, channels: int) -> np.ndarray:
    if channels == 1 and arr.ndim == 3:
        return arr[0]
    return arr


def check_read_direction(cli: Path, work: Path, problems: list[str]) -> int:
    """Astropy writes, AstroT reads, Astropy reads the plain output."""
    done = 0
    for name, w, h, c, kind, method, q, dither in CASES:
        values = field(w, h, c, kind)
        compressed = work / f"{name}.fit.fz"
        plain = work / f"{name}.out.fit"
        write_astropy(compressed, values, method, q, dither)
        expected = one_plane(decoded_by_astropy(compressed), c).astype(np.float64)
        result = run(cli, "convert", str(compressed), str(plain))
        if result.returncode != 0:
            problems.append(f"{name}: astrot-cli convert failed: {result.stdout[-300:]} {result.stderr[-300:]}")
            continue
        got = one_plane(decoded_by_astropy(plain), c)
        if got.shape != expected.shape:
            problems.append(f"{name}: shape {got.shape} != {expected.shape}")
            continue
        got = got.astype(np.float64)
        if kind == "u16":
            # The plain FITS is float32: the integers come back as `value / 65535`.
            expected = expected / 65535.0
        diff = np.abs(got - expected)
        limit = max(1.0 / 65535.0, 2.0 * NOISE / q) if kind == "float" else 1.5 / 65535.0
        worst = float(diff.max()) if diff.size else 0.0
        if worst > limit:
            problems.append(f"{name}: worst difference {worst:.3g} > {limit:.3g} (AstroT reader)")
        else:
            print(f"ok   read  {name}: {got.shape}, worst {worst:.2g} <= {limit:.2g}")
            done += 1
    return done


def check_write_direction(cli: Path, work: Path, problems: list[str]) -> int:
    """AstroT writes with setcompress, Astropy reads."""
    by_name = {case[0]: case for case in CASES}
    done = 0
    for name in WRITE_CASES:
        _, w, h, c, kind, _method, q, _dither = by_name[name]
        folder = work / f"write-{name}"
        folder.mkdir(parents=True, exist_ok=True)
        values = field(w, h, c, kind)
        fits.PrimaryHDU(data=one_plane(values, c)).writeto(folder / "in.fit", overwrite=True)
        script = folder / "session.ssf"
        script.write_text("setcompress 1 -type=hcompress 16\nload in.fit\nsave out\n", encoding="utf-8")
        result = run(cli, "script", str(script), "-d", str(folder))
        written = next(
            (p for p in (folder / "out.fz", folder / "out.fit.fz", folder / "out.fits.fz") if p.is_file()),
            folder / "out.fz",
        )
        if result.returncode != 0 or not written.is_file():
            problems.append(f"{name}: the scripted save failed: {result.stdout[-300:]} {result.stderr[-300:]}")
            continue
        try:
            got = one_plane(decoded_by_astropy(written), c).astype(np.float64)
        except Exception as exc:  # the independent reader is the point of the check
            problems.append(f"{name}: Astropy could not read the AstroT file: {exc}")
            continue
        expected = one_plane(values, c).astype(np.float64)
        diff = np.abs(got - expected)
        # The project quantizes floating-point tiles with SUBTRACTIVE_DITHER_2.
        limit = (2.0 * NOISE / q) if kind == "float" else 0.0
        worst = float(diff.max()) if diff.size else 0.0
        if worst > limit:
            problems.append(f"{name}: Astropy decoded the AstroT file with error {worst:.3g} > {limit:.3g}")
        else:
            print(f"ok   write {name}: Astropy read {got.shape}, worst {worst:.2g} <= {limit:.2g}")
            done += 1
    return done


def check_edge_refused(cli: Path, work: Path, problems: list[str]) -> bool:
    """A last tile narrower than 4 pixels is refused, not written."""
    folder = work / "edge-refused"
    folder.mkdir(parents=True, exist_ok=True)
    values = np.linspace(0, 65535, 34 * 20, dtype=np.uint16).reshape(20, 34)
    fits.writeto(folder / "in.fit", values, overwrite=True)
    script = folder / "edge.ssf"
    script.write_text("setcompress 1 -type=hcompress 16\nload in.fit\nsave out\n", encoding="utf-8")
    result = run(cli, "script", str(script), "-d", str(folder))
    combined = result.stdout + result.stderr
    produced = [p for p in (folder / "out.fz", folder / "out.fit.fz", folder / "out.fits.fz") if p.exists()]
    if produced:
        problems.append("edge-refused: the writer produced a file for a last tile narrower than 4 pixels")
        return False
    if result.returncode == 0:
        problems.append("edge-refused: the writer accepted a last tile narrower than 4 pixels")
        return False
    if "at least 4 columns in every tile" not in combined:
        problems.append(f"edge-refused: the refusal does not name the 4-column rule: {combined[-400:]}")
        return False
    print("ok   edge  the last tile narrower than 4 pixels is refused")
    return True


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", type=Path, required=True, help="the astrot-cli binary of the tree")
    parser.add_argument("--keep", type=Path, default=None, help="keep the generated files here")
    args = parser.parse_args(argv)
    if not args.cli.is_file():
        print(f"FAIL: the CLI binary {args.cli} does not exist")
        return 1
    work = args.keep or Path(tempfile.mkdtemp(prefix="astrot-fits-external-"))
    work.mkdir(parents=True, exist_ok=True)
    problems: list[str] = []
    read = check_read_direction(args.cli, work, problems)
    written = check_write_direction(args.cli, work, problems)
    edge = check_edge_refused(args.cli, work, problems)
    if args.keep is None:
        for child in sorted(work.glob("**/*"), reverse=True):
            if child.is_file():
                child.unlink()
            elif child.is_dir():
                child.rmdir()
        work.rmdir()
    print(f"{read} read cases, {written} written cases, edge refusal {'checked' if edge else 'FAILED'}")
    if problems:
        print("FAIL")
        for p in problems:
            print(f"  {p}")
        return 1
    print("External FITS check: every case decoded by the other implementation")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
