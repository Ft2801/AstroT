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
"""Offline orchestration tests; all platform commands are simulated."""

from __future__ import annotations

import io
import os
import plistlib
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import build_release
import ci
import common


class RuntimeWiringTests(unittest.TestCase):
    def test_workspace_tests_require_the_verified_external_catalogues(self):
        report = Mock()
        with patch.object(ci, "prepare_data") as prepare:
            ci.checks(report)
        prepare.assert_called_once_with(report)
        workspace = [call.args for call in report.run.call_args_list if call.args[0] == "All workspace tests"]
        self.assertEqual(len(workspace), 1)
        self.assertIn("--locked", workspace[0][1])
        self.assertIn("Verified data from data.lock", workspace[0][2])

    def test_prepare_data_supplies_the_same_directory_to_tests_and_packaging(self):
        report = Mock()
        with tempfile.TemporaryDirectory(prefix="AstroT test data ") as tmp, \
             patch.dict(os.environ, {"ASTROT_AUTOMATION_DATA_DIR": tmp}, clear=False):
            expected = Path(tmp).resolve()
            self.assertEqual(common.prepare_data(report), expected)
            self.assertEqual(os.environ["ASTROT_DATA_DIR"], str(expected))
            self.assertEqual(os.environ["ASTROT_PACKAGE_DATA_DIR"], str(expected))
            report.run.assert_called_once_with(
                "Verified data from data.lock",
                [sys.executable, "scripts/fetch_data.py", "--dest", str(expected)],
            )

    def test_native_ci_uses_valid_windows_architecture_arguments(self):
        for system, arch, target in (
            ("windows", "x86_64", "x86_64-pc-windows-msvc"),
            ("windows", "aarch64", "aarch64-pc-windows-msvc"),
            ("linux", "aarch64", "aarch64-unknown-linux-gnu"),
            ("macos", "x86_64", "x86_64-apple-darwin"),
        ):
            with self.subTest(target=target), patch.object(ci, "machine", return_value=(system, arch)):
                report = Mock()
                ci.compile_release(report, target)
                name, command, requires = report.run.call_args_list[-1].args
                self.assertEqual(name, "CI native Python runtime")
                self.assertEqual(command[:2], [sys.executable, "packaging/python/setup_python.py"])
                self.assertEqual(command[2:], ["--target", arch] if system == "windows" else [])
                self.assertEqual(requires, ("Native target",))

    def test_runtime_smoke_uses_isolated_interpreter_and_packaged_bridges(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            python, bridges = root / "python", root / "scripts"
            python.touch()
            bridges.mkdir()
            with patch.dict(os.environ, {"ASTROT_DATA_DIR": "should-not-leak"}), patch.object(common.subprocess, "run") as run:
                common.smoke_bundled_runtime(python, bridges)
            command = run.call_args.args[0]
            self.assertEqual(command[:3], [str(python), "-I", "-B"])
            self.assertEqual(command[-2:], ["--scripts", str(bridges)])
            self.assertNotIn("ASTROT_DATA_DIR", run.call_args.kwargs["env"])
            self.assertTrue(run.call_args.kwargs["check"])

    def test_linux_arm64_packaged_smoke_requires_unmodified_openblas_guard(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            python = root / "bin/python3"
            python.parent.mkdir()
            python.touch()
            bridges = root / "scripts"
            bridges.mkdir()
            site = root / "lib/python3.13/site-packages/sitecustomize.py"
            site.parent.mkdir(parents=True)
            with patch.object(common, "machine", return_value=("linux", "aarch64")), patch.object(common.subprocess, "run") as run:
                with self.assertRaisesRegex(ValueError, "OpenBLAS safeguard"):
                    common.smoke_bundled_runtime(python, bridges)
                site.write_bytes((common.ROOT / "packaging/python/linux_arm64_sitecustomize.py").read_bytes())
                common.smoke_bundled_runtime(python, bridges)
                run.assert_called_once()
                site.write_text("altered", encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "OpenBLAS safeguard"):
                    common.smoke_bundled_runtime(python, bridges)

    def test_portable_smoke_uses_windows_and_unix_layouts(self):
        for windows in (False, True):
            with self.subTest(windows=windows), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                target = "x86_64-pc-windows-msvc" if windows else "x86_64-unknown-linux-gnu"
                prefix = "" if windows else f"AstroT-v1.0.0-{target}/"
                cli = prefix + ("bin/astrot-cli.exe" if windows else "bin/astrot-cli")
                runtime = prefix + ("share/astrot/python/python.exe" if windows else "share/astrot/python/bin/python3")
                bridge = prefix + "share/astrot/scripts/cosmic_bridge.py"
                archive = root / ("fixture.zip" if windows else "fixture.tar.gz")
                if windows:
                    with zipfile.ZipFile(archive, "w") as out:
                        for name in (cli, runtime, bridge):
                            out.writestr(name, b"fixture")
                else:
                    with tarfile.open(archive, "w:gz") as out:
                        for name in (cli, runtime, bridge):
                            member = tarfile.TarInfo(name)
                            member.size = len(b"fixture")
                            member.mode = 0o755
                            out.addfile(member, io.BytesIO(b"fixture"))
                with patch.object(common.subprocess, "run") as run, patch.object(common, "smoke_bundled_runtime") as smoke, \
                     patch.object(common, "verify_packaged_licenses") as notices:
                    common.smoke_portable_archive(archive, target, "v1.0.0")
                self.assertTrue(Path(notices.call_args.args[0]).as_posix().endswith(prefix + "docs/licenses"))
                self.assertTrue(Path(run.call_args.args[0][0]).as_posix().endswith(cli))
                self.assertTrue(Path(smoke.call_args.args[0]).as_posix().endswith(runtime))
                self.assertTrue(Path(smoke.call_args.args[1]).as_posix().endswith(prefix + "share/astrot/scripts"))

    def test_windows_installer_exercises_installed_runtime_and_bridges(self):
        with tempfile.TemporaryDirectory() as tmp, patch.dict(os.environ, {"RUNNER_TEMP": tmp}), \
             patch.object(build_release.subprocess, "run") as run, \
             patch.object(build_release, "smoke_bundled_runtime") as smoke, \
             patch.object(build_release, "verify_packaged_licenses") as notices:
            build_release.windows_installed_smoke(Path("fixture-setup.exe"))
            dest = Path(tmp) / "AstroT-release-smoke"
            self.assertEqual(run.call_args.args[0], [str(dest / "bin/astrot-cli.exe"), "--version"])
            smoke.assert_called_once_with(dest / "python/python.exe", dest / "scripts")
            notices.assert_called_once_with(dest / "docs/docs/licenses")

    def test_macos_image_exercises_bundled_bridges_and_always_detaches(self):
        with tempfile.TemporaryDirectory() as tmp:
            mount = Path(tmp) / "mount"
            resources = mount / "AstroT.app/Contents/Resources"
            python = resources / "python-x86_64/bin/python3"
            python.parent.mkdir(parents=True)
            python.touch()
            attached = SimpleNamespace(stdout=plistlib.dumps({"system-entities": [{"mount-point": str(mount)}]}))
            with patch.object(build_release.subprocess, "run", side_effect=[attached, None, None, None]) as run, \
                 patch.object(build_release, "smoke_bundled_runtime", side_effect=ValueError("fixture error")) as smoke, \
                 patch.object(build_release, "verify_packaged_licenses") as notices:
                with self.assertRaisesRegex(ValueError, "fixture error"):
                    build_release.macos_dmg_smoke(Path("fixture.dmg"))
            notices.assert_called_once_with(resources / "docs/docs/licenses")
            smoke.assert_called_once_with(python, resources / "scripts")
            self.assertEqual(run.call_args.args[0], ["hdiutil", "detach", str(mount)])

    def test_packaged_notices_must_match_every_source_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            original = root / "source/docs/licenses/component"
            packaged = root / "package/component"
            original.mkdir(parents=True)
            packaged.mkdir(parents=True)
            (original / "LICENSE.txt").write_bytes(b"original\n")
            (packaged / "LICENSE.txt").write_bytes(b"original\n")
            with patch.object(common, "ROOT", root / "source"):
                common.verify_packaged_licenses(root / "package")
                (packaged / "LICENSE.txt").write_bytes(b"altered\n")
                with self.assertRaisesRegex(ValueError, "altered packaged licence"):
                    common.verify_packaged_licenses(root / "package")
                (packaged / "LICENSE.txt").unlink()
                with self.assertRaisesRegex(ValueError, "missing or altered packaged licence"):
                    common.verify_packaged_licenses(root / "package")

    def test_appimage_extracts_and_checks_notices_and_bundled_python(self):
        with patch.object(build_release.subprocess, "run") as run, \
             patch.object(build_release, "verify_packaged_licenses") as notices, \
             patch.object(build_release, "smoke_bundled_runtime") as smoke:
            build_release.appimage_contents_smoke(Path("fixture.AppImage"))
        self.assertEqual(run.call_args.args[0][1], "--appimage-extract")
        package = Path(run.call_args.kwargs["cwd"]) / "squashfs-root/usr"
        notices.assert_called_once_with(package / "share/doc/astrot/docs/licenses")
        smoke.assert_called_once_with(package / "share/astrot/python/bin/python3", package / "share/astrot/scripts")

    def test_release_checksums_depend_on_packaged_smokes(self):
        class CapturingReport:
            def __init__(self, _title):
                self.calls = {}
                self.commands = {}
                self.environments = {}
            def call(self, name, fn, requires=()):
                self.calls[name] = tuple(requires)
                if name == "Release version":
                    fn()
                return True
            def run(self, name, command, requires=(), env=None):
                self.calls[name] = tuple(requires)
                self.commands[name] = command
                self.environments[name] = env
                return True
            def ok(self, _name):
                return True
            def finish(self):
                return 0

        cases = (
            ("windows", "x86_64", "x86_64-pc-windows-msvc", "Installed Windows smoke"),
            ("windows", "aarch64", "aarch64-pc-windows-msvc", "Installed Windows smoke"),
            ("macos", "x86_64", "x86_64-apple-darwin", "macOS disk image smoke"),
            ("macos", "aarch64", "aarch64-apple-darwin", "macOS disk image smoke"),
            ("linux", "x86_64", "x86_64-unknown-linux-gnu", "Installed Debian Python"),
            ("linux", "aarch64", "aarch64-unknown-linux-gnu", "Installed Debian Python"),
        )
        for system, arch, target, required in cases:
            with self.subTest(system=system):
                report = CapturingReport("fixture")
                with patch.object(build_release, "Report", return_value=report), \
                     patch.object(build_release, "machine", return_value=(system, arch)), \
                     patch.object(build_release, "ci_defaults"), patch.object(build_release, "host_details"), \
                     patch.object(build_release, "toolchain"), patch.object(build_release, "prepare_data"), \
                     patch.object(build_release, "workspace_version", return_value="1.0.0"), \
                     patch.object(sys, "argv", ["build_release.py", "--github", "--target", target]), \
                     patch.dict(os.environ, {}, clear=False):
                    self.assertEqual(build_release.main(), 0)
                gate = report.calls["Required packages and checksums"]
                self.assertIn(required, gate)
                self.assertIn("Portable archive executable smoke", gate)
                self.assertIn("Binary compatibility", gate)
                self.assertIn("Release target tests", gate)
                self.assertEqual(report.calls["Release target tests"], ("Rust compiler host", "Windows CRT configuration", "Verified data from data.lock"))
                self.assertEqual(report.calls["Portable archive executable smoke"], ("Portable archive contents",))
                self.assertEqual(report.calls["FFTW runtime tests"], ("Rust compiler host", "Windows CRT configuration", "FFTW libraries"))
                fftw_command = report.commands["FFTW runtime tests"]
                self.assertIn("--include-ignored", fftw_command)
                self.assertEqual(fftw_command[fftw_command.index("--target") + 1], target)
                fftw_dir = build_release.ROOT / "deps/fftw" / (arch if system == "windows" else target + "/lib")
                self.assertEqual(report.environments["FFTW runtime tests"]["ASTROT_FFTW_DIR"], str(fftw_dir))
                package_step = "Windows installer" if system == "windows" else "Portable archive"
                self.assertIn("FFTW runtime tests", report.calls[package_step])
                if system == "linux":
                    self.assertIn("AppImage contents smoke", gate)
                    self.assertIn("Installed Debian notices", gate)
                    self.assertEqual(report.calls["AppImage contents smoke"], ("AppImage",))
                    self.assertEqual(report.calls["Installed Debian notices"], ("Install Debian package",))
                if system == "macos":
                    self.assertEqual(report.commands["Binary compatibility"][-2:], ["--min-macos", "14.0"])
                    self.assertEqual(report.commands["FFTW binary compatibility"][-2:], ["--max-minimum", "14.0"])
                    self.assertEqual(report.calls["FFTW binary compatibility"], ("FFTW libraries",))
                    self.assertIn("FFTW binary compatibility", report.calls["Portable archive"])
                    self.assertIn("FFTW binary compatibility", report.calls["macOS disk image"])


if __name__ == "__main__":
    unittest.main()
