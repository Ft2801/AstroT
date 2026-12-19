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
"""Offline tests for extracting a pinned standalone Python runtime."""

from __future__ import annotations

import importlib.util
import io
import os
import stat
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location(
    "astrot_setup_python_archive_test", ROOT / "packaging/python/setup_python.py"
)
setup = importlib.util.module_from_spec(spec)
spec.loader.exec_module(setup)


class StandaloneArchiveTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="astrot-python-archive-")
        self.addCleanup(self.temp.cleanup)
        self.folder = Path(self.temp.name)
        self.archive = self.folder / "fixture.tar.gz"
        self.destination = self.folder / "runtime"
        self.cache = patch.object(setup, "CACHE", self.folder / "cache")
        self.cache.start()
        self.addCleanup(self.cache.stop)

    @staticmethod
    def file(name, data=b"ok", mode=0o644):
        info = tarfile.TarInfo(name)
        info.size = len(data)
        info.mode = mode
        info.uid = info.gid = 12345
        return info, io.BytesIO(data)

    @staticmethod
    def link(name, target, kind=tarfile.SYMTYPE):
        info = tarfile.TarInfo(name)
        info.type = kind
        info.linkname = target
        info.mode = 0o755
        return info, None

    def make_archive(self, entries):
        with tarfile.open(self.archive, "w:gz") as tar:
            for member, data in entries:
                tar.addfile(member, data)

    def test_duplicate_and_unsafe_names_leave_existing_destination_untouched(self):
        cases = (
            [self.file("python/bin/python"), self.file("python/bin/python")],
            [self.file("python/../../outside")],
            [self.file("/python/absolute")],
            [self.file("python/C:/outside")],
            [self.file("python\\outside")],
            [self.file("other/file")],
        )
        for entries in cases:
            with self.subTest(name=entries[0][0].name):
                self.make_archive(entries)
                self.destination.mkdir(exist_ok=True)
                (self.destination / "original").write_bytes(b"keep")
                with self.assertRaises(ValueError):
                    setup.install_standalone(self.archive, self.destination)
                self.assertEqual((self.destination / "original").read_bytes(), b"keep")
                self.assertFalse((self.folder / "outside").exists())

    def test_links_cannot_escape_runtime(self):
        for kind, target in (
            (tarfile.SYMTYPE, "../../outside"),
            (tarfile.LNKTYPE, "../outside"),
            (tarfile.SYMTYPE, "C:/outside"),
        ):
            with self.subTest(kind=kind, target=target):
                self.make_archive([self.link("python/bin/link", target, kind)])
                with self.assertRaisesRegex(ValueError, "unsafe archive link|escapes python"):
                    setup.install_standalone(self.archive, self.destination)

    def test_special_files_and_excessive_size_are_rejected(self):
        fifo = tarfile.TarInfo("python/fifo")
        fifo.type = tarfile.FIFOTYPE
        self.make_archive([(fifo, None)])
        with self.assertRaisesRegex(ValueError, "unsupported"):
            setup.install_standalone(self.archive, self.destination)
        huge = tarfile.TarInfo("python/huge")
        huge.size = 4 * 1024**3 + 1
        # Header only: the size check must fail before trying to materialise the body.
        self.archive.write_bytes(huge.tobuf() + b"\0" * 1024)
        with self.assertRaisesRegex(ValueError, "size"):
            setup.install_standalone(self.archive, self.destination)

    @unittest.skipIf(os.name == "nt", "POSIX link and permission semantics")
    def test_filtered_and_legacy_extraction_strip_special_bits_and_preserve_links(self):
        entries = [
            self.file("python/bin/python3", b"executable", mode=0o6755),
            self.link("python/bin/python", "python3"),
            self.link("python/bin/hard", "python/bin/python3", tarfile.LNKTYPE),
        ]
        for legacy in (False, True):
            with self.subTest(legacy=legacy):
                self.make_archive(
                    entries
                    if not legacy
                    else [
                        self.file("python/bin/python3", b"executable", mode=0o6755),
                        self.link("python/bin/python", "python3"),
                        self.link("python/bin/hard", "python/bin/python3", tarfile.LNKTYPE),
                    ]
                )
                if legacy:
                    with patch.object(setup, "hasattr", return_value=False, create=True):
                        setup.install_standalone(self.archive, self.destination)
                else:
                    setup.install_standalone(self.archive, self.destination)
                binary = self.destination / "bin/python3"
                self.assertEqual(binary.read_bytes(), b"executable")
                self.assertEqual((self.destination / "bin/python").read_bytes(), b"executable")
                self.assertEqual((self.destination / "bin/hard").read_bytes(), b"executable")
                self.assertTrue((self.destination / "bin/python").is_symlink())
                self.assertTrue(binary.stat().st_mode & stat.S_IXUSR)
                self.assertFalse(binary.stat().st_mode & (stat.S_ISUID | stat.S_ISGID))

    def test_legacy_rejects_hardlink_to_unextracted_member(self):
        self.make_archive(
            [self.link("python/bin/link", "python/bin/later", tarfile.LNKTYPE), self.file("python/bin/later")]
        )
        with patch.object(setup, "hasattr", return_value=False, create=True):
            with self.assertRaisesRegex(ValueError, "not yet extracted"):
                setup.install_standalone(self.archive, self.destination)

    def test_case_collisions_rejected_on_case_insensitive_platforms(self):
        self.make_archive([self.file("python/A"), self.file("python/a")])
        with patch.object(setup.sys, "platform", "win32"):
            with self.assertRaisesRegex(ValueError, "duplicate"):
                setup.install_standalone(self.archive, self.destination)


if __name__ == "__main__":
    unittest.main()
