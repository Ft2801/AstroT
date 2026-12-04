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
"""Exercise the Windows ZIP writer without invoking Windows or a compiler."""
from __future__ import annotations

import importlib.util
import os
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "dev/automation"))
from common import extract_portable_archive, verify_portable_archive

spec = importlib.util.spec_from_file_location("astrot_portable_zip_test", ROOT / "packaging/windows/write_portable_zip.py")
writer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(writer)


def case_insensitive(directory: Path) -> bool:
    """Whether two names that differ only by case denote the same file here."""
    probe = directory / ".astrot-case-probe"
    probe.write_bytes(b"probe")
    try:
        return (directory / ".ASTROT-CASE-PROBE").exists()
    finally:
        probe.unlink()


class WindowsPortableZipTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="astrot-zip-test-")
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.stage = self.root / "stage"
        self.stage.mkdir()
        self.archive = self.root / "output.zip"

    def put(self, name, data=b"fixture"):
        path = self.stage / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)

    def test_standard_names_hidden_files_and_required_contents(self):
        for name in (
            "bin/astrot.exe", "bin/astrot-cli.exe", "share/astrot/python/python.exe",
            "share/astrot/scripts/astrot_onnx.py", "share/astrot/scripts/cosmic_bridge.py", "share/astrot/scripts/graxpert_bridge.py",
            "share/astrot/scripts/rar_worker.py", "share/astrot/scripts/starnet_converter.py",
            "share/astrot/scripts/example.tss", "share/astrot/data/spcc-database/one.json",
            "share/astrot/python/.hidden-file",
        ):
            self.put(name, name.encode())
        for path in (ROOT / "docs/licenses").rglob("*"):
            if path.is_file():
                self.put(path.relative_to(ROOT).as_posix())
        writer.create_portable_zip(self.stage, self.archive)
        with zipfile.ZipFile(self.archive) as archive:
            self.assertIsNone(archive.testzip())
            names = archive.namelist()
            self.assertTrue(all("\\" not in name and not name.startswith("/") for name in names))
            self.assertIn("share/astrot/python/.hidden-file", names)
        verify_portable_archive(self.archive, "x86_64-pc-windows-msvc", "v1.0.0", require_fftw=False)
        dest = self.root / "extracted"
        extract_portable_archive(self.archive, dest)
        self.assertEqual((dest / "bin/astrot-cli.exe").read_bytes(), b"bin/astrot-cli.exe")
        self.assertEqual((dest / "share/astrot/python/.hidden-file").read_bytes(), b"share/astrot/python/.hidden-file")

    def test_portable_verifier_rejects_backslash_names(self):
        with zipfile.ZipFile(self.archive, "w") as archive:
            # ZipInfo turns the separator of the host into "/" (on Windows a backslash too):
            # the name is set after it, so the member keeps its backslash everywhere.
            info = zipfile.ZipInfo("bin/astrot.exe")
            info.filename = r"bin\astrot.exe"
            archive.writestr(info, b"exe")
        with self.assertRaisesRegex(ValueError, "backslash"):
            verify_portable_archive(self.archive, "x86_64-pc-windows-msvc", "v1.0.0")

    def test_old_files_do_not_break_zip_timestamps(self):
        self.put("payload")
        os.utime(self.stage / "payload", (0, 0))
        writer.create_portable_zip(self.stage, self.archive)
        with zipfile.ZipFile(self.archive) as archive:
            self.assertEqual(archive.read("payload"), b"fixture")
            self.assertEqual(archive.getinfo("payload").date_time[0], 1980)

    def test_output_inside_stage_is_rejected(self):
        self.put("payload")
        with self.assertRaisesRegex(ValueError, "outside"):
            writer.create_portable_zip(self.stage, self.stage / "output.zip")

    @unittest.skipIf(os.name == "nt", "Windows does not allow these names or case collisions")
    def test_unsafe_names_and_case_collisions_are_rejected(self):
        self.put("item\\outside")
        with self.assertRaisesRegex(ValueError, "unsafe"):
            writer.create_portable_zip(self.stage, self.archive)
        (self.stage / "item\\outside").unlink()
        if case_insensitive(self.stage):
            # APFS and NTFS cannot hold both names, so the collision cannot be staged: the
            # writer still rejects it, as the case-sensitive run on Linux proves.
            self.skipTest("a case-insensitive filesystem cannot stage a case collision")
        self.put("same")
        self.put("SAME")
        with self.assertRaisesRegex(ValueError, "duplicate"):
            writer.create_portable_zip(self.stage, self.archive)

    @unittest.skipIf(os.name == "nt", "creating symlinks may require Windows privileges")
    def test_symlinks_are_rejected(self):
        self.put("payload")
        (self.stage / "link").symlink_to(self.root / "outside")
        with self.assertRaisesRegex(ValueError, "link"):
            writer.create_portable_zip(self.stage, self.archive)

    def test_failed_write_does_not_replace_existing_archive(self):
        self.put("payload")
        self.archive.write_bytes(b"old")
        with patch.object(zipfile.ZipFile, "write", side_effect=OSError("simulated write failure")):
            with self.assertRaisesRegex(OSError, "simulated"):
                writer.create_portable_zip(self.stage, self.archive)
        self.assertEqual(self.archive.read_bytes(), b"old")
        self.assertEqual(list(self.root.glob("*.part")), [])

    def test_powershell_invokes_standard_zip_writer(self):
        script = (ROOT / "packaging/windows/portable_zip.ps1").read_text(encoding="utf-8")
        self.assertIn("python packaging\\windows\\write_portable_zip.py", script)
        self.assertNotIn("Compress-Archive -Path", script)
        self.assertIn("if ($LASTEXITCODE -ne 0)", script)
        self.assertIn("robocopy $python", script)
        self.assertIn("if ($LASTEXITCODE -ge 8)", script)
        installer = (ROOT / "packaging/windows/build_installer.bat").read_text(encoding="utf-8")
        self.assertIn('robocopy "%PYDIR%"', installer)
        self.assertIn("if errorlevel 8", installer)
        self.assertIn('attrib -h -s "%STAGE%\\python\\*" /s /d', installer)


if __name__ == "__main__":
    unittest.main()
