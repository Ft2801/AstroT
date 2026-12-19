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
from __future__ import annotations

import importlib.util
import os
import plistlib
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location("macos_runtime_fixture", ROOT / "packaging/python/check_macos_runtime.py")
mac = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mac)


def thin(arch: str, version=(11, 0, 0), *, subtype=None, legacy=False, omit_version=False):
    cpu = mac.CPU[arch]
    subtype = mac.CPU_BASE_SUBTYPE[arch] if subtype is None else subtype
    v = (version[0] << 16) | (version[1] << 8) | version[2]
    if omit_version:
        command = b""
    elif legacy:
        command = struct.pack("<IIII", mac.LC_VERSION_MIN_MACOSX, 16, v, v)
    else:
        command = struct.pack("<IIIIII", mac.LC_BUILD_VERSION, 24, mac.PLATFORM_MACOS, v, v, 0)
    header = struct.pack("<IIIIIIII", 0xFEEDFACF, cpu, subtype, 6, int(bool(command)), len(command), 0, 0)
    return header + command


def fat(slices):
    offset = 8 + 20 * len(slices)
    table = b""
    payload = b""
    for arch, data in slices:
        table += struct.pack(">IIIII", mac.CPU[arch], mac.CPU_BASE_SUBTYPE[arch], offset, len(data), 0)
        payload += data
        offset += len(data)
    return struct.pack(">II", 0xCAFEBABE, len(slices)) + table + payload


class MachORuntimeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="astrot-macho-test-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.path = self.root / "libexample.dylib"

    def test_thin_and_legacy_minimum_versions(self):
        self.path.write_bytes(thin("x86_64", (10, 15, 0)))
        self.assertEqual(mac.file_minimum(self.path, "x86_64"), (10, 15, 0))
        self.assertEqual(mac.verify_runtime(self.root, "x86_64", (11, 0, 0)), 1)
        self.path.write_bytes(thin("arm64", (11, 0, 0), legacy=True))
        self.assertEqual(mac.file_minimum(self.path, "arm64"), (11, 0, 0))
        self.assertEqual(mac.verify_runtime(self.root, "arm64", (11, 0, 0)), 1)

    def test_newer_wrong_arch_and_specialised_cpu_fail(self):
        self.path.write_bytes(thin("x86_64", (12, 0, 0)))
        with self.assertRaisesRegex(ValueError, "macOS 12.0.0"):
            mac.verify_runtime(self.root, "x86_64", (11, 0, 0))
        with self.assertRaisesRegex(ValueError, "baseline architecture"):
            mac.file_minimum(self.path, "arm64")
        self.path.write_bytes(thin("x86_64", subtype=8))
        with self.assertRaisesRegex(ValueError, "baseline architecture"):
            mac.file_minimum(self.path, "x86_64")

    def test_fat_slices_checked_independently(self):
        self.path.write_bytes(fat([("x86_64", thin("x86_64", (10, 15, 0))), ("arm64", thin("arm64", (12, 0, 0)))]))
        self.assertEqual(mac.verify_runtime(self.root, "x86_64", (11, 0, 0)), 1)
        with self.assertRaisesRegex(ValueError, "macOS 12.0.0"):
            mac.verify_runtime(self.root, "arm64", (11, 0, 0))

    def test_macos_14_boundary_for_both_architectures(self):
        for arch in ("x86_64", "arm64"):
            with self.subTest(arch=arch):
                self.path.write_bytes(thin(arch, (14, 0, 0)))
                self.assertEqual(mac.verify_runtime(self.root, arch, (14, 0, 0)), 1)
                self.path.write_bytes(thin(arch, (14, 1, 0)))
                with self.assertRaisesRegex(ValueError, "macOS 14.1.0"):
                    mac.verify_runtime(self.root, arch, (14, 0, 0))

    def test_macos_14_is_the_default_and_bundle_minimum(self):
        self.path.write_bytes(thin("x86_64", (14, 0, 0)))
        command = [
            sys.executable,
            str(ROOT / "packaging/python/check_macos_runtime.py"),
            str(self.root),
            "--arch",
            "x86_64",
        ]
        self.assertEqual(subprocess.run(command, capture_output=True).returncode, 0)
        self.path.write_bytes(thin("x86_64", (15, 0, 0)))
        self.assertNotEqual(subprocess.run(command, capture_output=True).returncode, 0)
        info = plistlib.loads((ROOT / "packaging/macos/Info.plist.in").read_bytes())
        self.assertEqual(info["LSMinimumSystemVersion"], "14.0")
        self.assertIn(
            'MACOSX_DEPLOYMENT_TARGET: "14.0"', (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
        )
        self.assertIn(
            "export MACOSX_DEPLOYMENT_TARGET=14.0",
            (ROOT / "packaging/scripts/build_fftw.sh").read_text(encoding="utf-8"),
        )

    def test_local_ci_defaults_to_macos_14(self):
        sys.path.insert(0, str(ROOT / "dev/automation"))
        import common

        with patch.dict(os.environ, {}, clear=True), patch.object(common, "machine", return_value=("macos", "aarch64")):
            common.ci_defaults()
            self.assertEqual(os.environ["MACOSX_DEPLOYMENT_TARGET"], "14.0")

    def test_missing_version_and_truncated_file_fail(self):
        self.path.write_bytes(thin("arm64", omit_version=True))
        with self.assertRaisesRegex(ValueError, "no macOS minimum"):
            mac.verify_runtime(self.root, "arm64", (11, 0, 0))
        self.path.write_bytes(thin("arm64")[:-3])
        with self.assertRaisesRegex(ValueError, "outside the file|truncated"):
            mac.verify_runtime(self.root, "arm64", (11, 0, 0))

    def test_regular_data_is_not_a_macho_but_empty_runtime_fails(self):
        self.path.write_bytes(b"a regular text file")
        self.assertIsNone(mac.file_minimum(self.path, "x86_64"))
        with self.assertRaisesRegex(ValueError, "no target Mach-O files"):
            mac.verify_runtime(self.root, "x86_64", (11, 0, 0))

    def test_escaping_symlink_fails(self):
        self.path.write_bytes(thin("x86_64"))
        link = self.root / "escape"
        try:
            link.symlink_to(self.root.parent / "outside")
        except (NotImplementedError, OSError):
            self.skipTest("symbolic links unavailable")
        with self.assertRaisesRegex(ValueError, "link escapes"):
            mac.verify_runtime(self.root, "x86_64", (11, 0, 0))


if __name__ == "__main__":
    unittest.main()
