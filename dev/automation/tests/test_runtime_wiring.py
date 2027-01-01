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

"""Offline orchestration tests; all platform commands are simulated."""

from __future__ import annotations

import os
import plistlib
import subprocess
import sys
import tempfile
import unittest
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
        prepare.assert_called_once_with(report, network_optional=True)
        workspace = [call.args for call in report.run.call_args_list if call.args[0] == "All workspace tests"]
        self.assertEqual(len(workspace), 1)
        self.assertIn("--locked", workspace[0][1])
        self.assertIn("Verified data from data.lock", workspace[0][2])

    def test_prepare_data_supplies_the_same_directory_to_tests_and_packaging(self):
        report = Mock()
        with (
            tempfile.TemporaryDirectory(prefix="AstroT test data ") as tmp,
            patch.dict(os.environ, {"ASTROT_AUTOMATION_DATA_DIR": tmp}, clear=False),
        ):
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
            with (
                patch.dict(os.environ, {"ASTROT_DATA_DIR": "should-not-leak"}),
                patch.object(common.subprocess, "run") as run,
            ):
                run.return_value.returncode = 0
                common.smoke_bundled_runtime(python, bridges)
            command = run.call_args.args[0]
            self.assertEqual(command[:3], [str(python), "-I", "-B"])
            self.assertEqual(command[-2:], ["--scripts", str(bridges)])
            self.assertNotIn("ASTROT_DATA_DIR", run.call_args.kwargs["env"])
            self.assertTrue(run.call_args.kwargs["capture_output"])

    def test_linux_arm64_packaged_smoke_requires_unmodified_openblas_guard(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            python = root / "bin/python3"
            python.parent.mkdir()
            python.touch()
            bridges = root / "scripts"
            bridges.mkdir()
            site = root / "lib/python3.12/site-packages/sitecustomize.py"
            site.parent.mkdir(parents=True)
            with (
                patch.object(common, "machine", return_value=("linux", "aarch64")),
                patch.object(common.subprocess, "run") as run,
            ):
                run.return_value.returncode = 0
                with self.assertRaisesRegex(ValueError, "OpenBLAS safeguard"):
                    common.smoke_bundled_runtime(python, bridges)
                site.write_bytes((common.ROOT / "packaging/python/linux_arm64_sitecustomize.py").read_bytes())
                common.smoke_bundled_runtime(python, bridges)
                run.assert_called_once()
                site.write_text("altered", encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "OpenBLAS safeguard"):
                    common.smoke_bundled_runtime(python, bridges)

    def test_msiexec_log_excerpt_decodes_utf16_and_names_the_failing_action(self):
        # A verbose install log: UTF-16, thousands of copied files, then the action that returned 3
        # and a long rollback epilogue. The reason must survive, readable, without the epilogue.
        head = [
            f"MSI (s) (E4:9C) [13:53:4{i % 10}:000]: Executing op: FileCopy(SourceName=file{i}.py)" for i in range(300)
        ]
        reason = "MSI (s) (E4:9C) [13:53:51:900]: Note: 1: 1320 2: D:\\a\\_temp\\AstroT-release-smoke\\python\\Lib\\site-packages\\long.py"
        failed = "Action ended 13:53:52: InstallFiles. Return value 3."
        tail = ["MSI (s) (E4:9C) [13:53:52:032]: Product: AstroT -- Installation failed."] * 200
        text = "\r\n".join(head + [reason, failed] + tail)
        for name, raw in (
            ("bom", text.encode("utf-16")),
            ("no-bom", text.encode("utf-16-le")),
            ("ansi", text.encode("utf-8")),
        ):
            with self.subTest(encoding=name), tempfile.TemporaryDirectory() as tmp:
                log = Path(tmp) / "install.log"
                log.write_bytes(raw)
                excerpt = build_release.msiexec_log_excerpt(log)
                self.assertNotIn("\x00", excerpt)
                self.assertIn("InstallFiles. Return value 3.", excerpt)
                self.assertIn("Note: 1: 1320", excerpt)
                self.assertIn("long.py", excerpt)
                # The operation right before the failure is kept, the 200-line rollback epilogue is not.
                self.assertIn("file299.py", excerpt)
                self.assertLessEqual(excerpt.count("Installation failed."), 3)
                self.assertLessEqual(len(excerpt), 5200)

    def test_msiexec_log_excerpt_falls_back_to_the_tail_and_reports_a_missing_log(self):
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / "install.log"
            self.assertEqual(build_release.msiexec_log_excerpt(log), "(no install log)")
            log.write_bytes("first line\r\nlast line\r\n".encode("utf-16"))
            self.assertEqual(build_release.msiexec_log_excerpt(log), "first line\nlast line")

    def test_windows_installer_exercises_installed_runtime_and_bridges(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.dict(os.environ, {"RUNNER_TEMP": tmp}),
            patch.object(build_release.subprocess, "run") as run,
            patch.object(build_release, "downloaded_components_smoke") as smoke,
            patch.object(build_release, "verify_packaged_licenses") as notices,
        ):
            run.return_value.returncode = 0
            portable = Path("fixture-portable.zip")
            build_release.windows_installed_smoke(Path("fixture-setup.msi"), portable)
            dest = Path(tmp) / "AstroT-release-smoke"
            # The MSI is installed silently under the temporary folder, the package is exercised,
            # and the uninstaller is the last command: the licence and runtime checks must not run
            # after the files are gone.
            commands = [call.args[0] for call in run.call_args_list]
            self.assertEqual(commands[0][0], "msiexec.exe")
            self.assertIn("/i", commands[0])
            self.assertIn(f"INSTALLFOLDER={dest}", commands[0])
            self.assertEqual(commands[-1][:3], ["msiexec.exe", "/x", "fixture-setup.msi"])
            self.assertIn([str(dest / "bin/astrot-cli.exe"), "--version"], commands)
            smoke.assert_called_once_with(dest / "bin/astrot-cli.exe", portable, dest / "scripts")
            notices.assert_called_once_with(dest / "docs/docs/licenses")

    def test_macos_image_exercises_bundled_bridges_and_always_detaches(self):
        with tempfile.TemporaryDirectory() as tmp:
            mount = Path(tmp) / "mount"
            resources = mount / "AstroT.app/Contents/Resources"
            resources.mkdir(parents=True)
            portable = Path("fixture-portable.zip")
            attached = SimpleNamespace(stdout=plistlib.dumps({"system-entities": [{"mount-point": str(mount)}]}))
            with (
                patch.object(build_release.subprocess, "run", side_effect=[attached, None, None, None]) as run,
                patch.object(
                    build_release, "downloaded_components_smoke", side_effect=ValueError("fixture error")
                ) as smoke,
                patch.object(build_release, "verify_packaged_licenses") as notices,
            ):
                with self.assertRaisesRegex(ValueError, "fixture error"):
                    build_release.macos_dmg_smoke(Path("fixture.dmg"), portable)
            notices.assert_called_once_with(resources / "docs/docs/licenses")
            cli = mount / "AstroT.app/Contents/MacOS/astrot-cli"
            smoke.assert_called_once_with(cli, portable, resources / "scripts")
            self.assertEqual(run.call_args.args[0], ["hdiutil", "detach", str(mount)])

    def test_the_components_of_an_installer_come_from_the_portable_package(self):
        with (
            patch.object(build_release, "smoke_command") as command,
            patch.object(build_release, "smoke_bundled_runtime") as smoke,
        ):
            build_release.downloaded_components_smoke(Path("astrot-cli"), Path("a b.zip"), Path("scripts"))
        argv, env = command.call_args.args[:2]
        self.assertEqual(argv[:2], ["astrot-cli", "exec"])
        self.assertTrue(argv[2].startswith('ai_runtime get "-file=') and argv[2].endswith('a b.zip"'), argv[2])
        self.assertTrue(smoke.call_args.args[0].is_relative_to(env["ASTROT_AI_DIR"]))

    def test_a_busy_disk_image_is_detached_on_a_later_attempt(self):
        busy = subprocess.CalledProcessError(16, ["hdiutil", "detach"])
        with (
            patch.object(build_release.subprocess, "run", side_effect=[busy, busy, None]) as run,
            patch.object(build_release.time, "sleep") as sleep,
        ):
            build_release.detach_image("/Volumes/AstroT")
        self.assertEqual(run.call_count, 3)
        self.assertEqual(sleep.call_count, 2)
        self.assertEqual(run.call_args.args[0], ["hdiutil", "detach", "/Volumes/AstroT"])

    def test_the_last_detach_attempt_is_forced(self):
        busy = subprocess.CalledProcessError(16, ["hdiutil", "detach"])
        with (
            patch.object(build_release.subprocess, "run", side_effect=[busy] * 5) as run,
            patch.object(build_release.time, "sleep"),
        ):
            with self.assertRaises(subprocess.CalledProcessError):
                build_release.detach_image("/Volumes/AstroT")
        self.assertEqual(run.call_args.args[0], ["hdiutil", "detach", "/Volumes/AstroT", "-force"])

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
        with (
            patch.object(build_release.subprocess, "run") as run,
            patch.object(build_release, "verify_packaged_licenses") as notices,
            patch.object(build_release, "smoke_bundled_runtime") as smoke,
        ):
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
                with (
                    patch.object(build_release, "Report", return_value=report),
                    patch.object(build_release, "machine", return_value=(system, arch)),
                    patch.object(build_release, "ci_defaults"),
                    patch.object(build_release, "host_details"),
                    patch.object(build_release, "toolchain"),
                    patch.object(build_release, "prepare_data"),
                    patch.object(build_release, "workspace_version", return_value="1.0.0"),
                    patch.object(sys, "argv", ["build_release.py", "--github", "--target", target]),
                    patch.dict(os.environ, {}, clear=False),
                ):
                    self.assertEqual(build_release.main(), 0)
                gate = report.calls["Required packages and checksums"]
                self.assertIn(required, gate)
                self.assertIn("Binary compatibility", gate)
                # The whole test suite runs in CI on every target; the release only builds.
                self.assertNotIn("Release target tests", report.calls)
                self.assertEqual(
                    report.calls["FFTW runtime tests"],
                    ("Rust compiler host", "Windows CRT configuration", "FFTW libraries"),
                )
                fftw_command = report.commands["FFTW runtime tests"]
                self.assertIn("--include-ignored", fftw_command)
                self.assertEqual(fftw_command[fftw_command.index("--target") + 1], target)
                fftw_dir = build_release.ROOT / "deps/fftw" / (arch if system == "windows" else target + "/lib")
                self.assertEqual(report.environments["FFTW runtime tests"]["ASTROT_FFTW_DIR"], str(fftw_dir))
                package_step = {"windows": "Windows installer", "macos": "macOS disk image", "linux": "Linux packages"}[
                    system
                ]
                self.assertIn("FFTW runtime tests", report.calls[package_step])
                if system == "linux":
                    self.assertIn("Installed Debian notices", gate)
                    self.assertEqual(report.calls["Installed Debian notices"], ("Install Debian package",))
                    self.assertIn("AppImage contents", gate)
                    self.assertEqual(report.calls["AppImage contents"], ("Linux packages",))
                    self.assertEqual(
                        report.commands["Install Debian package"][-1],
                        "./dist/" + build_release.expected_files("1.0.0", target)[1],
                    )
                    self.assertTrue(report.commands["Install Debian package"][-1].endswith(".deb"))
                if system == "macos":
                    self.assertEqual(report.commands["Binary compatibility"][-2:], ["--min-macos", "14.0"])
                    self.assertEqual(report.commands["FFTW binary compatibility"][-2:], ["--max-minimum", "14.0"])
                    self.assertEqual(report.calls["FFTW binary compatibility"], ("FFTW libraries",))
                    self.assertIn("FFTW binary compatibility", report.calls["macOS disk image"])


if __name__ == "__main__":
    unittest.main()
