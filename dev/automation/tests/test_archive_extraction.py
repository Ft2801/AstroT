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

import io
import os
import stat
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import common
from common import extract_portable_archive


class PortableExtractionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="astrot-extract-test-")
        self.addCleanup(self.temp.cleanup)
        self.folder = Path(self.temp.name)
        self.output = self.folder / "out"

    def tar_file(self, name, data=b"data", *, link=None, kind=None):
        info = tarfile.TarInfo(name)
        if link is not None:
            info.type = kind or tarfile.SYMTYPE
            info.linkname = link
            return info, None
        info.size = len(data)
        return info, io.BytesIO(data)

    def make_tar(self, entries):
        archive = self.folder / "fixture.tar.gz"
        with tarfile.open(archive, "w:gz") as tar:
            for info, data in entries:
                tar.addfile(info, data)
        return archive

    def test_regular_tar_extracts(self):
        archive = self.make_tar([self.tar_file("package/file", b"test")])
        extract_portable_archive(archive, self.output)
        self.assertEqual((self.output / "package/file").read_bytes(), b"test")

    def test_traversal_and_absolute_paths_rejected(self):
        for bad in ("../../outside", "/absolute", "folder/../../outside", "C:/outside", "folder\\outside"):
            with self.subTest(bad=bad):
                archive = self.make_tar([self.tar_file(bad)])
                with self.assertRaisesRegex(ValueError, "unsafe archive path"):
                    extract_portable_archive(archive, self.output)
                self.assertFalse((self.folder / "outside").exists())

    def test_symbolic_and_hard_links_cannot_escape(self):
        for kind, link in ((tarfile.SYMTYPE, "../../../outside"), (tarfile.LNKTYPE, "../outside")):
            with self.subTest(kind=kind):
                archive = self.make_tar([self.tar_file("package/link", link=link, kind=kind)])
                with self.assertRaisesRegex(ValueError, "archive link escapes"):
                    extract_portable_archive(archive, self.output)

    @unittest.skipIf(os.name == "nt", "POSIX link and permission semantics")
    def test_safe_links_and_executable_mode_survive_extraction(self):
        program, content = self.tar_file("package/bin/program", b"program")
        program.mode = 0o755
        hard, _ = self.tar_file("package/bin/hard", link="package/bin/program", kind=tarfile.LNKTYPE)
        hard.mode = 0o755  # Hard links to the same inode necessarily share a mode.
        entries = [
            (program, content),
            self.tar_file("package/bin/alias", link="program"),
            (hard, None),
        ]
        extract_portable_archive(self.make_tar(entries), self.output)
        self.assertTrue((self.output / "package/bin/alias").is_symlink())
        self.assertEqual((self.output / "package/bin/alias").read_bytes(), b"program")
        self.assertEqual((self.output / "package/bin/hard").read_bytes(), b"program")
        self.assertTrue((self.output / "package/bin/program").stat().st_mode & stat.S_IXUSR)

    @unittest.skipIf(os.name == "nt", "POSIX link and permission semantics")
    def test_legacy_extraction_strips_special_modes_and_preserves_links(self):
        program, content = self.tar_file("package/bin/program", b"program")
        program.mode = 0o6755
        hard, _ = self.tar_file("package/bin/hard", link="package/bin/program", kind=tarfile.LNKTYPE)
        hard.mode = 0o755
        archive = self.make_tar([(program, content), self.tar_file("package/bin/alias", link="program"), (hard, None)])
        with patch.object(common, "hasattr", return_value=False, create=True):
            extract_portable_archive(archive, self.output)
        binary = self.output / "package/bin/program"
        self.assertTrue((self.output / "package/bin/alias").is_symlink())
        self.assertEqual((self.output / "package/bin/hard").read_bytes(), b"program")
        self.assertTrue(binary.stat().st_mode & stat.S_IXUSR)
        self.assertFalse(binary.stat().st_mode & (stat.S_ISUID | stat.S_ISGID))

    def test_zip_case_collisions_rejected_on_case_insensitive_platforms(self):
        archive = self.folder / "fixture.zip"
        with zipfile.ZipFile(archive, "w") as out:
            out.writestr("same", b"one")
            out.writestr("SAME", b"two")
        with patch.object(common.sys, "platform", "win32"):
            with self.assertRaisesRegex(ValueError, "duplicate"):
                extract_portable_archive(archive, self.output)

    def test_duplicate_member_and_nonempty_destination_rejected(self):
        archive = self.make_tar([self.tar_file("same"), self.tar_file("same")])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            extract_portable_archive(archive, self.output)
        with self.assertRaisesRegex(ValueError, "must be empty"):
            extract_portable_archive(archive, self.output)

    def test_zip_extracts_and_rejects_symlink(self):
        archive = self.folder / "fixture.zip"
        with zipfile.ZipFile(archive, "w") as out:
            out.writestr("bin/file", b"ok")
        extract_portable_archive(archive, self.output)
        self.assertEqual((self.output / "bin/file").read_bytes(), b"ok")
        link = zipfile.ZipInfo("link")
        link.create_system = 3
        link.external_attr = (stat.S_IFLNK | 0o777) << 16
        with zipfile.ZipFile(archive, "w") as out:
            out.writestr(link, "../outside")
        with self.assertRaisesRegex(ValueError, "zip symlink"):
            extract_portable_archive(archive, self.folder / "other")

    def test_zip_traversal_rejected(self):
        archive = self.folder / "fixture.zip"
        with zipfile.ZipFile(archive, "w") as out:
            out.writestr("../../outside", b"bad")
        with self.assertRaisesRegex(ValueError, "unsafe archive path"):
            extract_portable_archive(archive, self.output)
        self.assertFalse((self.folder / "outside").exists())


if __name__ == "__main__":
    unittest.main()
