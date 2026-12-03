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
"""Exercise the Python bridge APIs offline with a tiny identity ONNX model.

This smoke test does not replace testing the real, separately distributed AI models,
GPU execution providers, full application UI or platform-specific installers.
"""
from __future__ import annotations

import argparse
import base64
import os
import subprocess
import sys
import tempfile
from pathlib import Path

# Set before any bridge or ONNX Runtime import. The caller can opt in explicitly.
os.environ.setdefault("ORT_DISABLE_TELEMETRY", "1")
os.environ.setdefault("ASTROT_ONNX_THREADS", "1")

import cv2
import erfa
import imagecodecs
import numpy as np
import onnxruntime as ort
import sep
import tifffile
from astropy.io import fits
from astropy.time import Time

ROOT = Path(__file__).resolve().parents[2]
parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
parser.add_argument("--scripts", type=Path, default=ROOT / "scripts", help="directory of the bridges to exercise")
BRIDGES = parser.parse_args().scripts.resolve()
if not BRIDGES.is_dir():
    raise ValueError(f"bridge directory not found: {BRIDGES}")
sys.path.insert(0, str(BRIDGES))
import astrot_onnx as onnx_policy
import cosmic_bridge as cosmic
import graxpert_bridge as graxpert
import rar_worker as rar
import starnet_converter as starnet

# ONNX IR 8, opset 13; input and output are dynamic four-dimensional float
# tensors and the only node is Identity. Generated with onnx.helper; no model or
# extra onnx package is downloaded while testing.
IDENTITY = base64.b64decode(
    "CAgSEUFzdHJvVCBzbW9rZSB0ZXN0OncKGQoFaW5wdXQSBm91dHB1dCIISWRlbnRpdHkSD2FzdHJvdC1pZGVudGl0eVojCgVpbnB1dBIaChgIARIUCgMSAU4KAxIBQwoDEgFICgMSAVdiJAoGb3V0cHV0EhoKGAgBEhQKAxIBTgoDEgFDCgMSAUgKAxIBV0IECgAQDQ=="
)


def main() -> None:
    # These settings can be validated without a GPU. A real DirectML session and
    # hardware execution still require a separate Windows GPU test.
    for bridge in (cosmic, rar):
        options = bridge._session_options(["DmlExecutionProvider", "CPUExecutionProvider"])
        if options.enable_mem_pattern or options.execution_mode != ort.ExecutionMode.ORT_SEQUENTIAL:
            raise AssertionError(f"{bridge.__name__}: DirectML session options are incorrect")
        cpu_options = bridge._session_options(["CPUExecutionProvider"])
        if not cpu_options.enable_mem_pattern:
            raise AssertionError(f"{bridge.__name__}: CPU defaults changed unexpectedly")

    # ONNX Runtime 1.23.2 (Intel macOS) must load only the models of the store:
    # the policy is platform-based, so it can be checked here by asking it about
    # versions and folders directly. A model outside the store, a symbolic link
    # and an absent store are all refused; a regular file inside is accepted.
    legacy = onnx_policy.legacy_intel_runtime("1.23.2")
    hardened = onnx_policy.legacy_intel_runtime("1.24.3")
    if hardened:
        raise AssertionError("ONNX Runtime 1.24.3 must not be treated as the legacy Intel build")
    if onnx_policy._version_tuple("1.23.2") >= onnx_policy._version_tuple("1.24.3"):
        raise AssertionError("the version comparison of the ONNX policy is wrong")
    with tempfile.TemporaryDirectory(prefix="astrot-store-") as store_dir, tempfile.TemporaryDirectory(prefix="astrot-other-") as other_dir:
        inside = Path(store_dir) / "rar" / "model.onnx"
        inside.parent.mkdir(parents=True)
        inside.write_bytes(b"onnx")
        outside = Path(other_dir) / "evil.onnx"
        outside.write_bytes(b"onnx")
        link = Path(store_dir) / "link.onnx"
        link.symlink_to(outside)
        if not legacy:
            # Not on an Intel Mac: the guard is inert, but its rules still hold when asked.
            saved = onnx_policy.legacy_intel_runtime
            onnx_policy.legacy_intel_runtime = lambda version=None: True
            try:
                onnx_policy.require_pinned_model(inside, store_dir)
                for bad, folder, why in ((outside, store_dir, "outside the store"), (link, store_dir, "symlink"), (inside, None, "no store")):
                    try:
                        onnx_policy.require_pinned_model(bad, folder)
                    except RuntimeError:
                        pass
                    else:
                        raise AssertionError(f"the ONNX store guard accepted a model {why}")
            finally:
                onnx_policy.legacy_intel_runtime = saved

    # Check real and double-precision matrix multiplication against elementwise
    # arithmetic. Some ARM OpenBLAS vector paths have produced silent errors.
    for dtype, tolerance in ((np.float32, 1e-6), (np.float64, 1e-12)):
        values = np.linspace(-0.75, 0.8, 96, dtype=dtype).reshape(32, 3)
        matrix = np.array([[0.3, -0.6, 0.4], [0.5, 0.2, -0.1], [-0.2, 0.1, 0.7]], dtype=dtype)
        expected = values[:, 0, None] * matrix[0] + values[:, 1, None] * matrix[1] + values[:, 2, None] * matrix[2]
        np.testing.assert_allclose(values @ matrix, expected, atol=tolerance, rtol=0)

    rgb = np.linspace(0.01, 0.99, 32 * 32 * 3, dtype=np.float32).reshape(32, 32, 3)
    mono = np.ascontiguousarray(rgb[:, :, 0])
    restored = cosmic.merge_luminance(*cosmic.extract_luminance(rgb))
    np.testing.assert_allclose(restored, rgb, atol=2e-6, rtol=0)
    resized = cv2.resize(mono, (64, 64), interpolation=cv2.INTER_CUBIC)
    if resized.shape != (64, 64) or resized.dtype != np.float32:
        raise AssertionError("OpenCV cubic resize produced an unexpected shape or type")

    stars = np.zeros((32, 32), dtype=np.float32)
    stars[14:18, 14:18] = 10.0
    if len(sep.extract(stars, 1.0, minarea=3)) < 1:
        raise AssertionError("SEP did not detect the synthetic source")
    if abs(float(erfa.epj(2451545.0, 0.0)) - 2000.0) > 1e-10:
        raise AssertionError("PyERFA returned an unexpected epoch")
    if abs(Time("2000-01-01T12:00:00", scale="utc").jd - 2451545.0) > 1e-10:
        raise AssertionError("Astropy returned an unexpected Julian date")
    data = b"AstroT compressed TIFF test" * 8
    if imagecodecs.zlib_decode(imagecodecs.zlib_encode(data)) != data:
        raise AssertionError("imagecodecs zlib round-trip failed")

    with tempfile.TemporaryDirectory(prefix="astrot-bridges-") as folder:
        temp = Path(folder)
        compressed = temp / "compressed.tif"
        tifffile.imwrite(compressed, rgb, compression="deflate", photometric="rgb")
        np.testing.assert_array_equal(tifffile.imread(compressed), rgb)
        starnet.convert(str(compressed), str(temp / "starnet.raw"))
        np.testing.assert_array_equal(np.fromfile(temp / "starnet.raw", np.float32).reshape(rgb.shape), rgb)

        mono.tofile(temp / "input.raw")
        graxpert.save(str(temp / "graxpert.tif"), 32, 32, 1, str(temp / "input.raw"))
        graxpert.load(str(temp / "graxpert.tif"), str(temp / "graxpert.raw"))
        np.testing.assert_array_equal(np.fromfile(temp / "graxpert.raw", np.float32).reshape(mono.shape), mono)
        fits.writeto(temp / "input.fits", mono, overwrite=True)
        graxpert.load(str(temp / "input.fits"), str(temp / "fits.raw"))
        np.testing.assert_array_equal(np.fromfile(temp / "fits.raw", np.float32).reshape(mono.shape), mono)

        rgb.tofile(temp / "rgb.raw")
        cosmic.save(str(temp / "cosmic.tif"), 32, 32, 3, str(temp / "rgb.raw"))
        cosmic.load(str(temp / "cosmic.tif"), str(temp / "cosmic.raw"))
        np.testing.assert_allclose(np.fromfile(temp / "cosmic.raw", np.float32).reshape(rgb.shape), rgb, atol=1.0 / 65535, rtol=0)

        # The bridge refuses an option it does not know instead of ignoring it.
        rejected = subprocess.run([sys.executable, "-I", "-B", str(BRIDGES / "cosmic_bridge.py"),
                                   "process", str(temp / "none.json"), "in.raw", "out.raw", "--bogus"],
                                  capture_output=True, text=True)
        if rejected.returncode == 0:
            raise AssertionError("cosmic_bridge accepted an unknown option")

        # Force CPU so this gate can run without a graphics adapter. GPU/DML must
        # be tested separately with a real model and device.
        model = temp / "identity.onnx"
        model.write_bytes(IDENTITY)
        options = ort.SessionOptions()
        options.intra_op_num_threads = 1
        options.inter_op_num_threads = 1
        session = ort.InferenceSession(str(model), sess_options=options, providers=["CPUExecutionProvider"])
        managed = onnx_policy.SessionManager(ort, "CPU").create_session(str(model))
        np.testing.assert_allclose(managed.run(None, {"input": mono[None, None, ...]})[0][0, 0], mono, atol=1e-6, rtol=0)
        np.testing.assert_allclose(cosmic._infer_rgb(session, rgb), rgb, atol=1e-6, rtol=0)
        np.testing.assert_allclose(cosmic._infer_2d(session, mono), mono, atol=1e-6, rtol=0)
        np.testing.assert_allclose(rar.run_onnx_tiled(session, mono, patch_size=16, overlap=4), mono, atol=1e-6, rtol=0)
        subprocess.run([sys.executable, "-I", "-B", str(BRIDGES / "rar_worker.py"),
                        "--input", str(compressed), "--output", str(temp / "rar.tif"),
                        "--model", str(model), "--patch", "16", "--overlap", "4",
                        "--provider", "CPU", f"--models-dir={temp}"], check=True)
        np.testing.assert_allclose(tifffile.imread(temp / "rar.tif"), rgb, atol=1e-6, rtol=0)
    print("Bridge smoke: NumPy, TIFF/imagecodecs, FITS/Astropy/ERFA, OpenCV, SEP and CPU ONNX inference OK")


if __name__ == "__main__":
    main()
