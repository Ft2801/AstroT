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
# This file is an original work of AstroT.
# -----------------------------------------------------------------------------

"""Small Linux packaging fixtures; these do not replace a real release build."""

from __future__ import annotations

import importlib.util
import os
import platform
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
TARGET = "x86_64-unknown-linux-gnu"


class WixIdentifiers(unittest.TestCase):
    """The MSI authoring must give every staged file a unique WiX identifier, even for the deep
    paths of the bundled Python runtime that share their first 72 characters."""

    @classmethod
    def setUpClass(cls):
        spec = importlib.util.spec_from_file_location(
            "wix_installer_fixture", ROOT / "packaging/windows/wix_installer.py"
        )
        cls.wix = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cls.wix)

    def test_deep_paths_that_share_a_head_get_distinct_identifiers(self):
        base = "python/Lib/site-packages/astropy/timeseries/periodograms/"
        a, b = base + "lombscargle/core.py", base + "lombscargle_multiband/core.py"
        for prefix in ("Cmp_", "Fil_", "Dir_"):
            ia, ib = self.wix.wix_id(prefix, a), self.wix.wix_id(prefix, b)
            self.assertNotEqual(ia, ib, f"{prefix} collides on the lombscargle head")
            self.assertLessEqual(len(ia), 72)
            self.assertLessEqual(len(ib), 72)
            self.assertRegex(ia, r"^[A-Za-z0-9_]+$")
            self.assertEqual(ia, self.wix.wix_id(prefix, a))  # deterministic across builds

    def test_paths_that_differ_only_in_replaced_characters_get_distinct_identifiers(self):
        # The tzdata of the bundled Tcl: "+" and "-" both become "_" in a WiX identifier.
        base = "python/tcl/tcl8.6/tzdata/Etc/"
        names = [base + n for n in ("GMT+0", "GMT-0", "GMT0", "GMT_0")]
        for prefix in ("Cmp_", "Fil_"):
            ids = [self.wix.wix_id(prefix, n) for n in names]
            self.assertEqual(len(ids), len(set(ids)), ids)
            for ident in ids:
                self.assertLessEqual(len(ident), 72)
                self.assertRegex(ident, r"^[A-Za-z0-9_]+$")

    def test_author_gives_every_staged_file_a_unique_identifier(self):
        with tempfile.TemporaryDirectory() as tmp:
            staged = Path(tmp)
            base = staged / "data/Lib/site-packages/astropy/timeseries/periodograms"
            for rel in (
                "lombscargle/core.py",
                "lombscargle_multiband/core.py",
                "lombscargle/implementations/main.py",
                "lombscargle_multiband/implementations/main.py",
            ):
                p = base / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text("x", encoding="utf-8")
            source = self.wix.author("1.0.0", "x86_64-pc-windows-msvc", staged)
            ids = [e.get("Id") for e in self.wix.ET.parse(source).getroot().iter() if e.get("Id")]
        self.assertEqual(len(ids), len(set(ids)), "duplicate WiX identifier in the authored source")

    def test_the_files_of_a_directory_share_one_component(self):
        # Thousands of components make Windows Installer spend minutes computing the disk space
        # before the wizard accepts a click: one component per directory, the executable apart.
        with tempfile.TemporaryDirectory() as tmp:
            staged = Path(tmp)
            for rel in (
                "bin/astrot.exe",
                "bin/astrot-cli.exe",
                "bin/a.dll",
                "data/Lib/x.py",
                "data/Lib/y.py",
                "python/python.exe",
                "README.txt",
            ):
                p = staged / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text("x", encoding="utf-8")
            source = self.wix.author("1.0.0", "x86_64-pc-windows-msvc", staged)
            root = self.wix.ET.parse(source).getroot()
        local = lambda e: e.tag.rsplit("}", 1)[-1]
        # An update leaves the icon pinned to the taskbar: the shortcuts stay, with the picture of
        # the executable and not one in a folder of the version.
        kept = [e.get("Condition") for e in root.iter() if local(e) == "RemoveShortcuts"]
        self.assertEqual(kept, ["NOT UPGRADINGPRODUCTCODE"])
        self.assertTrue(all(e.get("Icon") is None for e in root.iter() if local(e) == "Shortcut"))
        payload = [c for c in root.iter() if local(c) == "Component" and any(local(f) == "File" for f in c)]
        sources = sorted(sorted(f.get("Source") for f in c if local(f) == "File") for c in payload)
        self.assertEqual(
            sources,
            [
                ["README.txt"],
                ["bin/a.dll", "bin/astrot-cli.exe"],
                ["bin/astrot.exe"],
                ["data/Lib/x.py", "data/Lib/y.py"],
            ],
            "one component for each folder, and the Python of the AI tools left to the portable package",
        )
        for component in payload:
            keys = [f for f in component if local(f) == "File" and f.get("KeyPath") == "yes"]
            self.assertEqual(len(keys), 1, component.get("Id"))
        guids = [c.get("Guid") for c in payload]
        self.assertEqual(len(guids), len(set(guids)))

    def test_the_install_folder_page_is_declared_once(self):
        # WiX 4/5: InstallDirectory on ui:WixUI defines WIXUI_INSTALLDIR; a Property of the same id
        # fails the build with WIX0091.
        with tempfile.TemporaryDirectory() as tmp:
            staged = Path(tmp)
            (staged / "a.txt").write_text("x", encoding="utf-8")
            source = self.wix.author("1.0.0", "x86_64-pc-windows-msvc", staged)
            root = self.wix.ET.parse(source).getroot()
        local = lambda e: e.tag.rsplit("}", 1)[-1]
        # The properties that WixUI_InstallDir defines itself: a Property of the same id is WIX0091.
        props = [
            e for e in root.iter() if local(e) == "Property" and e.get("Id") in ("WIXUI_INSTALLDIR", "ARPNOMODIFY")
        ]
        self.assertEqual(props, [])
        ui = [e for e in root.iter() if local(e) == "WixUI"]
        self.assertEqual([e.get("InstallDirectory") for e in ui], ["INSTALLFOLDER"])

    def test_the_finish_page_has_its_own_bitmap(self):
        # The exit dialog reads the binary named by the overridable string ExitDialogBitmap: the
        # localization file of every culture points it at the binary of the finish picture.
        with tempfile.TemporaryDirectory() as tmp:
            staged = Path(tmp)
            (staged / "a.txt").write_text("x", encoding="utf-8")
            source = self.wix.author("1.0.0", "x86_64-pc-windows-msvc", staged)
            root = self.wix.ET.parse(source).getroot()
            locs = {c: self.wix.ET.parse(staged / self.wix.localization(c)).getroot() for c, _ in self.wix.CULTURES}
        local = lambda e: e.tag.rsplit("}", 1)[-1]
        binaries = [e for e in root.iter() if local(e) == "Binary" and e.get("Id") == self.wix.FINISH_BITMAP_ID]
        self.assertEqual(len(binaries), 1)
        self.assertTrue(binaries[0].get("SourceFile").endswith("assets/wix-finish.bmp"))
        for culture, loc in locs.items():
            strings = {e.get("Id"): e.get("Value") for e in loc.iter() if local(e) == "String"}
            self.assertEqual(strings["ExitDialogBitmap"], self.wix.FINISH_BITMAP_ID, culture)

    def test_every_culture_defines_every_text_the_package_uses(self):
        # A !(loc.X) without its string in one culture fails that build: every culture carries the
        # same keys, and the package uses no key that the cultures lack.
        with tempfile.TemporaryDirectory() as tmp:
            staged = Path(tmp)
            (staged / "a.txt").write_text("x", encoding="utf-8")
            text = self.wix.author("1.0.0", "x86_64-pc-windows-msvc", staged).read_text(encoding="utf-8")
        used = set(re.findall(r"!\(loc\.(\w+)\)", text))
        keys = set(self.wix.TEXTS["en-us"]) | {"ProductLanguage", "ExitDialogBitmap"}
        self.assertTrue(used <= keys, used - keys)
        for culture, _ in self.wix.CULTURES:
            self.assertEqual(set(self.wix.TEXTS[culture]), set(self.wix.TEXTS["en-us"]), culture)
            for value in self.wix.TEXTS[culture].values():
                value.encode("cp1252")
        bat = (ROOT / "packaging/windows/build_installer.bat").read_text(encoding="utf-8")
        self.assertIn("--build", bat)

    def test_the_wizard_bitmaps_carry_the_workspace_version(self):
        sys.path.insert(0, str(ROOT / "packaging/scripts"))
        try:
            import make_assets
        finally:
            sys.path.pop(0)
        version = make_assets.workspace_version()
        self.assertRegex(version, r"^\d+\.\d+\.\d+")

    def test_the_launch_conditions_accept_windows_10_when_versionnt_reports_603(self):
        # Windows Installer tells a process without a Windows 10 manifest that it is on Windows 8.1,
        # so VersionNT is 603 on the release runners: a condition of `VersionNT >= 1000` alone
        # refused Windows Server 2022 and Windows 11 ARM, and every install ended with 1603. The
        # registry major version (10 on Windows 10 and 11, absent before) must be accepted too.
        local = lambda e: e.tag.rsplit("}", 1)[-1]
        for triple, arch in (
            ("x86_64-pc-windows-msvc", 'ASTROT_NATIVE_ARCH <> "ARM64"'),
            ("aarch64-pc-windows-msvc", 'ASTROT_NATIVE_ARCH = "ARM64"'),
        ):
            with self.subTest(triple=triple), tempfile.TemporaryDirectory() as tmp:
                staged = Path(tmp)
                (staged / "a.txt").write_text("x", encoding="utf-8")
                source = self.wix.author("1.0.0", triple, staged)
                root = self.wix.ET.parse(source).getroot()
                searches = [
                    e
                    for e in root.iter()
                    if local(e) == "RegistrySearch" and e.get("Name") == "CurrentMajorVersionNumber"
                ]
                self.assertEqual(len(searches), 1)
                self.assertEqual(searches[0].get("Root"), "HKLM")
                self.assertEqual(searches[0].get("Type"), "raw")
                self.assertEqual(searches[0].get("Bitness"), "always64")
                self.assertEqual(searches[0].get("Key"), "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion")
                # Windows Installer defines no ARM64 property: the native architecture comes from the
                # registry, which reports the system and not the architecture of an emulated process.
                native = [
                    e for e in root.iter() if local(e) == "RegistrySearch" and e.get("Name") == "PROCESSOR_ARCHITECTURE"
                ]
                self.assertEqual(len(native), 1)
                self.assertEqual(native[0].get("Root"), "HKLM")
                self.assertEqual(
                    native[0].get("Key"), "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment"
                )
                launch = [e for e in root.iter() if local(e) == "Launch"]
                self.assertEqual(len(launch), 1)
                condition = launch[0].get("Condition")
                self.assertIn('ASTROT_OS_MAJOR = "#10"', condition)
                self.assertIn("OR VersionNT >= 1000", condition)
                self.assertIn(arch, condition)
                self.assertTrue(condition.startswith("Installed OR ("))

    def test_author_rejects_a_duplicate_identifier(self):
        with tempfile.TemporaryDirectory() as tmp:
            staged = Path(tmp)
            for name in ("a.txt", "b.txt"):
                (staged / name).write_text("x", encoding="utf-8")
            original = self.wix.wix_id
            self.wix.wix_id = lambda prefix, relative: prefix + "same"  # force a clash
            try:
                with self.assertRaises(SystemExit):
                    self.wix.author("1.0.0", "x86_64-pc-windows-msvc", staged)
            finally:
                self.wix.wix_id = original


@unittest.skipIf(platform.system() == "Windows", "POSIX shell fixture")
class FftwBuildSettings(unittest.TestCase):
    def test_invalid_job_count_fails_before_download(self):
        env = dict(os.environ, ASTROT_FFTW_BUILD_JOBS="0")
        result = subprocess.run(
            ["bash", str(ROOT / "packaging/scripts/build_fftw.sh"), TARGET], env=env, capture_output=True, text=True
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("must be a positive integer", result.stderr)

    def test_linux_build_invokes_fftw_relocator(self):
        script = (ROOT / "packaging/scripts/build_fftw.sh").read_text(encoding="utf-8")
        self.assertIn('bash "${ROOT}/packaging/scripts/relocate_fftw_linux.sh" "$DEST/lib"', script)
        self.assertIn("patchelf", (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8"))

    @unittest.skipUnless(
        platform.system() == "Linux" and shutil.which("cc") and shutil.which("patchelf"),
        "Linux, C compiler and patchelf required",
    )
    def test_linux_fftw_relocation_uses_only_origin(self):
        with tempfile.TemporaryDirectory(prefix="astrot-fftw-relocate-") as tmp:
            root = Path(tmp)
            lib = root / "old"
            lib.mkdir()
            (root / "main.c").write_text("int fixture_main(void) { return 123; }\n", encoding="utf-8")
            library = lib / "libfftw3f.so.3"
            subprocess.run(
                [
                    "cc",
                    "-fPIC",
                    "-shared",
                    "-Wl,-soname,libfftw3f.so.3",
                    "-Wl,-rpath,/old/build/path",
                    "-o",
                    str(library),
                    str(root / "main.c"),
                ],
                check=True,
            )
            helper = ROOT / "packaging/scripts/relocate_fftw_linux.sh"
            subprocess.run(["bash", str(helper), str(lib)], check=True)
            self.assertEqual(
                subprocess.check_output(["patchelf", "--print-rpath", str(library)], text=True).strip(), "$ORIGIN"
            )
            moved = root / "relocated"
            lib.rename(moved)
            code = "import ctypes, sys; lib = ctypes.CDLL(sys.argv[1]); assert lib.fixture_main() == 123"
            subprocess.run([sys.executable, "-I", "-B", "-c", code, str(moved / "libfftw3f.so.3")], check=True)
            (moved / "libfftw3f.so.3").unlink()
            missing = subprocess.run(["bash", str(helper), str(moved)], capture_output=True, text=True)
            self.assertNotEqual(missing.returncode, 0)
            self.assertIn("is missing", missing.stderr)


class FileTypes(unittest.TestCase):
    """Every format the application opens is declared to the file managers of each system."""

    def formats(self):
        raw = (ROOT / "crates/astrot-io/src/raw.rs").read_text(encoding="utf-8")
        dialog = (ROOT / "crates/astrot-ui/src/filedlg.rs").read_text(encoding="utf-8")
        lists = (
            re.search(r"RAW_EXTENSIONS: &\[&str\] = &\[(.*?)\]", raw, re.S),
            re.search(r"const IMAGE_EXT: &\[&str\] =\s*&\[(.*?)\]", dialog, re.S),
        )
        return [set(re.findall(r'"(\w+)"', found[1])) for found in lists]

    def test_macos_windows_and_linux_know_every_format(self):
        raw, images = self.formats()
        self.assertGreater(len(raw), 30)
        info = plistlib.loads((ROOT / "packaging/macos/Info.plist.in").read_bytes())
        declared = {e for kind in info["CFBundleDocumentTypes"] for e in kind["CFBundleTypeExtensions"]}
        self.assertEqual((raw | images) - declared, set())
        sys.path.insert(0, str(ROOT / "packaging/windows"))
        import wix_installer

        self.assertEqual((raw | images) - set(wix_installer.IMAGE_TYPES), set())
        mime = (ROOT / "packaging/linux/astrot.mime.xml").read_text(encoding="utf-8")
        for extension in raw | {"fits", "fit", "fts", "xisf", "jxl"}:
            self.assertIn(f'pattern="*.{extension}"', mime)
        desktop = (ROOT / "packaging/linux/astrot.desktop").read_text(encoding="utf-8")
        types = re.search(r"^MimeType=(.*)$", desktop, re.M)[1].split(";")
        for name in re.findall(r'<mime-type type="([^"]+)"', mime):
            self.assertIn(name, types)
        for name in ("tiff", "png", "jpeg", "webp", "bmp", "x-portable-pixmap", "x-portable-graymap", "x-dcraw"):
            self.assertIn(f"image/{name}", types)


@unittest.skipUnless(platform.system() == "Linux", "Linux shell packaging fixture")
class PackagingFixtures(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="astrot-packaging-test-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        for relative in ("packaging/linux/package_linux.sh",):
            destination = self.root / relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / relative, destination)
        self.make_file("Cargo.toml", '[workspace.package]\nversion = "1.0.0"\n')
        for name in ("astrot", "astrot-cli"):
            self.make_file(f"target/{TARGET}/dist/{name}", "#!/bin/sh\nexit 0\n", executable=True)
        self.make_file("deps/python/bin/python3", "#!/bin/sh\nexit 0\n", executable=True)
        self.make_file(f"deps/fftw/{TARGET}/lib/libfftw3f.so.3", "fake FFTW")
        self.make_file(f"deps/fftw/{TARGET}/licenses/fftw/COPYING", "fixture licence")
        self.data = self.root / "verified data cache"
        self.make_file("verified data cache/spcc-database/curve.json", "{}")
        for name in ("astrot_onnx", "cosmic_setup", "graxpert_bridge", "rar_worker", "starnet_converter"):
            self.make_file(f"scripts/{name}.py", "# fixture\n")
        self.make_file("scripts/example.atsf", "fixture")
        self.make_file("docs/licenses/sep/LGPL_LICENSE.txt", "fixture licence")
        self.make_file("docs/licenses/python-build-standalone/licenses/LICENSE.openssl-3.txt", "fixture licence")
        self.make_file("packaging/scripts/make_assets.py", "# fixture\n")
        self.make_file("packaging/scripts/make_text_assets.py", "# fixture\n")
        self.make_file("packaging/scripts/crate_licenses.py", "# fixture\n")
        for size in (16, 24, 32, 48, 64, 128, 256, 512):
            self.make_file(f"packaging/assets/astrot-{size}.png", "fixture")
        for name in ("astrot.desktop", "AppRun", "astrot.metainfo.xml.in", "astrot.mime.xml"):
            self.make_file(f"packaging/linux/{name}", "fixture __VERSION__ __DATE__")
        runtime_dir = self.root / "packaging/linux/appimage-runtime"
        runtime_dir.mkdir()
        for arch in ("x86_64", "aarch64"):
            shutil.copy2(ROOT / f"packaging/linux/appimage-runtime/runtime-{arch}", runtime_dir)
        self.trace = self.root / "tools.log"
        self.make_file(
            "tools/appimagetool",
            "#!/bin/sh\n"
            'test "$1" = --no-appstream && test "$2" = --runtime-file && test -f "$3" || exit 42\n'
            'test "$(basename "$3")" = "runtime-$ARCH" || exit 43\n'
            'echo appimage >> "$TRACE"\nfor last do :; done\nprintf appimage > "$last"\n',
            executable=True,
        )
        # The glibc the package requires comes from the symbol versions of the binaries.
        self.make_file(
            "tools/objdump",
            '#!/bin/sh\necho "0000 DF *UND* 0 GLIBC_2.17 memcpy"\necho "0000 DF *UND* 0 GLIBC_2.31 stat64"\n',
            executable=True,
        )
        self.make_file(
            "tools/dpkg-deb",
            '#!/bin/sh\necho deb >> "$TRACE"\nfor last do :; done\nprintf deb > "$last"\n',
            executable=True,
        )
        self.env = dict(os.environ, ASTROT_PACKAGE_DATA_DIR=str(self.data), TRACE=str(self.trace))
        self.env["PATH"] = str(self.root / "tools") + os.pathsep + self.env.get("PATH", "")

    def make_file(self, relative, text, executable=False):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        if executable:
            path.chmod(0o755)

    def run_script(self, *args):
        result = subprocess.run(["bash", *args], cwd=self.root, env=self.env, text=True, capture_output=True)
        if result.returncode:
            self.fail(f"script {args} failed ({result.returncode}):\n{result.stdout}\n{result.stderr}")
        return result

    def test_linux_formats_can_be_attempted_independently(self):
        script = "packaging/linux/package_linux.sh"
        self.run_script(script, "1.0.0", "x86_64", TARGET, "appimage")
        self.assertEqual(self.trace.read_text().splitlines(), ["appimage"])
        self.run_script(script, "1.0.0", "x86_64", TARGET, "deb")
        self.assertEqual(self.trace.read_text().splitlines(), ["appimage", "deb"])
        self.assertTrue((self.root / "dist/AstroT-1.0.0-x86_64.AppImage").is_file())
        self.assertTrue((self.root / "dist/AstroT-1.0.0-linux-x86_64.deb").is_file())

    def test_arm_appimage_selects_the_arm_runtime_in_fixture(self):
        self.run_script("packaging/linux/package_linux.sh", "1.0.0", "aarch64", TARGET, "appimage")
        self.assertEqual(self.trace.read_text().splitlines(), ["appimage"])
        self.assertTrue((self.root / "dist/AstroT-1.0.0-aarch64.AppImage").is_file())

    def test_changed_appimage_runtime_stops_packaging_before_tool(self):
        runtime = self.root / "packaging/linux/appimage-runtime/runtime-x86_64"
        runtime.write_bytes(runtime.read_bytes() + b"tampered")
        command = ["bash", "packaging/linux/package_linux.sh", "1.0.0", "x86_64", TARGET, "appimage"]
        result = subprocess.run(command, cwd=self.root, env=self.env, text=True, capture_output=True)
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("FAILED", result.stdout + result.stderr)
        self.assertFalse(self.trace.exists(), "appimagetool ran despite a changed runtime")
        # The Debian package is independent of the AppImage runtime.
        self.run_script("packaging/linux/package_linux.sh", "1.0.0", "x86_64", TARGET, "deb")
        self.assertEqual(self.trace.read_text().splitlines(), ["deb"])


if __name__ == "__main__":
    unittest.main()
