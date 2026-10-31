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

"""Performance budgets: time release `astrot-cli` commands on a synthetic image.

Usage: python scripts/perf.py [--quick]
Processing time = median(exec "load img" "<cmd>") - median(exec "load img"), 3 runs each.
Budgets: perf/budgets.toml (quick mode divides them by 4 on a 1024 x 1024 x 3 image).
Results: dev/perf/perf_results.json.
"""
import argparse, json, statistics, subprocess, sys, time, tomllib
from pathlib import Path

import numpy as np
from astropy.io import fits

ROOT = Path(__file__).resolve().parents[2]
EXE = ROOT / "target" / "release" / "astrot-cli"
WORK = Path.home() / ".cache" / "astrot-perf"


def timed(args):
    t = time.perf_counter()
    r = subprocess.run([str(EXE), "exec"] + args, capture_output=True, text=True)
    dt = time.perf_counter() - t
    if r.returncode != 0:
        raise RuntimeError(r.stderr[-400:])
    return dt


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--quick", action="store_true")
    a = ap.parse_args()
    side, scale = (1024, 0.25) if a.quick else (2048, 1.0)
    WORK.mkdir(parents=True, exist_ok=True)
    img = WORK / f"perf_{side}.fit"
    if not img.exists():
        rng = np.random.default_rng(1)
        data = (0.05 + 0.02 * rng.standard_normal((3, side, side))).clip(0, 1).astype(np.float32)
        fits.PrimaryHDU(data).writeto(img, overwrite=True)
    budgets = tomllib.loads((ROOT / "perf" / "budgets.toml").read_text())["budgets"]
    base = statistics.median(timed([f"load {img}"]) for _ in range(3))
    results, bad = [], []
    for cmd, budget in budgets.items():
        t = statistics.median(timed([f"load {img}", cmd]) for _ in range(3)) - base
        b = budget * scale
        ok = t <= b
        results.append({"command": cmd, "seconds": round(t, 4), "budget": b, "ok": ok, "image": f"{side}x{side}x3"})
        print(f"[{'OK ' if ok else 'SLOW'}] {cmd:<32} {t:7.3f} s  (budget {b:.3f} s)")
        if not ok:
            bad.append(cmd)
    ev = ROOT / "dev" / "perf"
    ev.mkdir(parents=True, exist_ok=True)
    (ev / ("perf_results_quick.json" if a.quick else "perf_results.json")).write_text(json.dumps({"load_seconds": round(base, 4), "results": results}, indent=1) + "\n")
    if bad:
        sys.exit(f"over budget: {bad}")


if __name__ == "__main__":
    main()
