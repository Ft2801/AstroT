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
"""Offline tests of the Python lock command and its platform markers."""

from __future__ import annotations

import ast
import base64
import csv
import hashlib
import importlib.util
import io
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
import zipfile
from types import SimpleNamespace
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location("astrot_setup_python_test", ROOT / "packaging/python/setup_python.py")
setup = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(setup)


def marker_active(expression: str, environment: dict[str, str]) -> bool:
    tree = ast.parse(expression, mode="eval")
    allowed = (
        ast.Expression,
        ast.BoolOp,
        ast.And,
        ast.Or,
        ast.Compare,
        ast.Eq,
        ast.NotEq,
        ast.Name,
        ast.Load,
        ast.Constant,
    )
    if any(not isinstance(node, allowed) for node in ast.walk(tree)):
        raise ValueError("unexpected requirement marker syntax")
    if any(isinstance(node, ast.Name) and node.id not in environment for node in ast.walk(tree)):
        raise ValueError("unexpected requirement marker variable")
    return bool(eval(compile(tree, "<marker>", "eval"), {"__builtins__": {}}, environment))


class PythonLockTests(unittest.TestCase):
    def test_standalone_licence_metadata_covers_all_six_targets(self):
        folder = ROOT / "docs/licenses/python-build-standalone"
        files = sorted(folder.glob("PYTHON-*.json"))
        self.assertEqual(len(files), 6)
        self.assertIn(f"release `{setup.STANDALONE_RELEASE}`", (folder / "README.md").read_text(encoding="utf-8"))
        targets = set()
        for path in files:
            with self.subTest(metadata=path.name):
                metadata = json.loads(path.read_text(encoding="utf-8"))
                self.assertEqual(metadata["python_version"], setup.PYTHON_VERSION)
                targets.add(metadata["target_triple"])
                paths = []

                def collect(value):
                    if isinstance(value, dict):
                        for key, item in value.items():
                            if key == "license_path" and isinstance(item, str):
                                paths.append(item)
                            elif key == "license_paths" and isinstance(item, list):
                                paths.extend(item)
                            collect(item)
                    elif isinstance(value, list):
                        for item in value:
                            collect(item)

                collect(metadata)
                self.assertTrue(paths)
                for name in set(paths):
                    candidate = (folder / name).resolve()
                    self.assertTrue(candidate.is_relative_to(folder.resolve()), name)
                    self.assertTrue(candidate.is_file(), name)
        self.assertEqual(targets, {value[0] for value in setup.INTERPRETERS.values()})

    def test_macos_runtime_check_targets_version_14_on_both_architectures(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            python = root / "python"
            python.touch()
            for target, arch in (("x86_64", "x86_64"), ("aarch64", "arm64")):
                with (
                    self.subTest(target=target),
                    patch.object(setup, "host", return_value=("macos", target)),
                    patch.object(setup, "TARGET", target),
                    patch.object(setup, "DEST", root),
                    patch.object(setup, "interpreter_path", return_value=python),
                    patch.object(setup, "pip_check"),
                    patch.object(setup, "run") as run,
                ):
                    setup.check()
                calls = [call.args for call in run.call_args_list]
                self.assertIn(
                    (
                        sys.executable,
                        str(setup.MACOS_RUNTIME_CHECK),
                        str(root),
                        "--arch",
                        arch,
                        "--max-minimum",
                        "14.0",
                    ),
                    calls,
                )

    def test_linux_arm64_openblas_default_preserves_explicit_choice(self):
        source = setup.LINUX_ARM64_SITE.read_text(encoding="utf-8")
        for system, machine, initial, expected in (
            ("linux", "aarch64", None, "ARMV8"),
            ("linux", "arm64", "CUSTOM", "CUSTOM"),
            ("linux", "x86_64", None, None),
            ("darwin", "arm64", None, None),
        ):
            with (
                self.subTest(system=system, machine=machine),
                patch.object(sys, "platform", system),
                patch.object(os, "uname", return_value=SimpleNamespace(machine=machine), create=True),
                patch.dict(os.environ, {}, clear=True),
            ):
                if initial is not None:
                    os.environ["OPENBLAS_CORETYPE"] = initial
                exec(compile(source, str(setup.LINUX_ARM64_SITE), "exec"), {})
                self.assertEqual(os.environ.get("OPENBLAS_CORETYPE"), expected)

    def test_linux_arm64_guard_is_installed_and_checked_without_overwriting(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            python = root / "bin/python3"
            python.parent.mkdir()
            python.touch()
            site = setup.linux_arm64_site_path(root)
            site.parent.mkdir(parents=True)
            with (
                patch.object(setup, "host", return_value=("linux", "aarch64")),
                patch.object(setup, "TARGET", "aarch64"),
                patch.object(setup, "DEST", root),
                patch.object(setup, "runtime_archive", return_value=root / "archive"),
                patch.object(setup, "install_standalone"),
                patch.object(setup, "pip_install"),
                patch.object(setup, "pip_check"),
                patch.object(setup, "run") as run,
            ):
                with self.assertRaisesRegex(ValueError, "OpenBLAS safeguard"):
                    setup.check()
                setup.build()
                self.assertEqual(site.read_bytes(), setup.LINUX_ARM64_SITE.read_bytes())
                setup.check()
                self.assertGreaterEqual(run.call_count, 3)
                site.write_text("other customisation", encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "refusing to replace"):
                    setup.install_linux_arm64_site(root)
                with self.assertRaisesRegex(ValueError, "OpenBLAS safeguard"):
                    setup.check()

    def test_runtime_markers_select_one_expected_onnx_and_opencv_for_six_targets(self):
        text = (ROOT / "packaging/python/requirements.in").read_text(encoding="utf-8")
        lines = [line.strip() for line in text.splitlines() if line.strip() and not line.lstrip().startswith("#")]
        cases = (
            ("win32", "AMD64", "onnxruntime-directml==1.24.4", "opencv-python-headless==5.1.0.95"),
            ("win32", "ARM64", "onnxruntime==1.32.0", "opencv-python-headless==5.1.0.95"),
            ("linux", "x86_64", "onnxruntime==1.32.0", "opencv-python-headless==5.1.0.95"),
            ("linux", "aarch64", "onnxruntime==1.32.0", "opencv-python-headless==5.1.0.95"),
            ("darwin", "x86_64", "onnxruntime==1.23.2", "opencv-python-headless==5.0.0.93"),
            ("darwin", "arm64", "onnxruntime==1.32.0", "opencv-python-headless==5.0.0.93"),
        )
        for platform, machine, expected_ort, expected_cv in cases:
            with self.subTest(platform=platform, machine=machine):
                environment = {"sys_platform": platform, "platform_machine": machine}
                active = []
                for line in lines:
                    pin, sep, marker = line.partition(";")
                    if not sep or marker_active(marker.strip(), environment):
                        active.append(pin.strip())
                self.assertEqual(
                    [x for x in active if x.startswith(("onnxruntime==", "onnxruntime-directml=="))], [expected_ort]
                )
                webgpu = [x for x in active if x.startswith("onnxruntime-ep-webgpu==")]
                self.assertEqual(webgpu, ["onnxruntime-ep-webgpu==0.6.0"] if platform == "linux" else [])
                self.assertEqual([x for x in active if x.startswith("opencv-python-headless")], [expected_cv])

    def test_cosmic_clarity_pyqt6_pins_fit_glibc_2_31_macos_14_and_windows_arm64(self):
        # Three promises the packages make, and no single PyQt6 release keeps all of them:
        #  - Linux glibc 2.31 (Debian 11): PyQt6 6.8+ has only manylinux_2_34/2_39 wheels, while
        #    6.7.1 and PyQt6-Qt6 6.7.3 ship manylinux_2_28 for x86_64 and aarch64 alike;
        #  - macOS 14.0: the Mach-O libraries of 6.12 declare 14.4 and the runtime check refuses
        #    them, while 6.11.0 declares 13.0;
        #  - Windows ARM64: 6.7 has no win_arm64 wheel at all, so 6.11.0 covers Windows.
        # A bump that forgets one of the three fails here instead of in the release.
        text = (ROOT / "packaging/python/cosmic-requirements.in").read_text(encoding="utf-8")
        lines = [line.strip() for line in text.splitlines() if line.strip() and not line.lstrip().startswith("#")]
        cases = (
            ("linux", "x86_64", ["pyqt6==6.7.1", "pyqt6-qt6==6.7.3"]),
            ("linux", "aarch64", ["pyqt6==6.7.1", "pyqt6-qt6==6.7.3"]),
            ("darwin", "x86_64", ["pyqt6==6.11.0", "pyqt6-qt6==6.11.0"]),
            ("darwin", "arm64", ["pyqt6==6.11.0", "pyqt6-qt6==6.11.0"]),
            ("win32", "AMD64", ["pyqt6==6.11.0", "pyqt6-qt6==6.11.0"]),
            ("win32", "ARM64", ["pyqt6==6.11.0", "pyqt6-qt6==6.11.0"]),
        )
        for platform, machine, expected in cases:
            with self.subTest(platform=platform, machine=machine):
                environment = {"sys_platform": platform, "platform_machine": machine}
                active = []
                for line in lines:
                    pin, sep, marker = line.partition(";")
                    if not sep or marker_active(marker.strip(), environment):
                        active.append(pin.strip())
                self.assertEqual([x for x in active if x.startswith(("pyqt6==", "pyqt6-qt6=="))], expected)
                self.assertEqual([x for x in active if x.startswith("pyqt6-sip==")], ["pyqt6-sip==13.13.1"])
        lock = (ROOT / "packaging/python/cosmic-requirements.txt").read_text(encoding="utf-8")
        self.assertIn("pyqt6==6.7.1 ; sys_platform == 'linux'", lock)
        self.assertIn("pyqt6==6.11.0 ; sys_platform == 'darwin' or sys_platform == 'win32'", lock)

    def test_runtime_lock_retains_original_copyright_and_attribution(self):
        folder = ROOT / "packaging/python"
        source = (folder / "requirements.in").read_text(encoding="utf-8")
        header, marker, _ = source.partition("# The AI runtime ships")
        self.assertTrue(marker)
        self.assertIn("Copyright (C) 2026 Fabio Tempera (Ft2801)", header)
        self.assertIn("This file is derived from or incorporates code from TStar", header)
        lock = (folder / "requirements.txt").read_text(encoding="utf-8")
        self.assertTrue(lock.startswith(header))

    def test_every_frozen_entry_has_a_sha256_hash(self):
        for filename in (
            "requirements.txt",
            "build-requirements.txt",
            "tools-requirements.txt",
            "cosmic-requirements.txt",
        ):
            with self.subTest(filename=filename):
                text = (ROOT / "packaging/python" / filename).read_text(encoding="utf-8")
                entries = re.split(r"(?m)(?=^[A-Za-z0-9][A-Za-z0-9_.-]*==)", text)
                pins = [entry for entry in entries if re.match(r"[A-Za-z0-9][A-Za-z0-9_.-]*==", entry)]
                self.assertTrue(pins)
                for entry in pins:
                    self.assertRegex(entry, r"--hash=sha256:[a-f0-9]{64}\b")

    def test_installer_forces_locked_pip_then_requires_hashes_for_all_packages(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            lock = folder / "requirements.txt"
            lock.write_text(
                "pip==26.3 \\\n    --hash=sha256:" + "a" * 64 + "\nfixture==1 \\\n    --hash=sha256:" + "b" * 64 + "\n",
                encoding="utf-8",
            )
            calls = []

            def fake_run(*args, **_kwargs):
                command = list(args)
                selected = Path(command[command.index("-r") + 1])
                calls.append((command, selected.read_text(encoding="utf-8")))

            with patch.object(setup, "CACHE", folder / "cache"), patch.object(setup, "run", side_effect=fake_run):
                setup.pip_install(Path("python"), lock)
            self.assertEqual(len(calls), 2)
            for command, _ in calls:
                self.assertIn("--isolated", command)
                self.assertIn("--only-binary=:all:", command)
                self.assertIn("--require-hashes", command)
            self.assertIn("--force-reinstall", calls[0][0])
            self.assertIn("--no-deps", calls[0][0])
            self.assertIn("pip==26.3", calls[0][1])
            self.assertNotIn("fixture==1", calls[0][1])
            self.assertIn("fixture==1", calls[1][1])

    def test_pip_check_accepts_only_the_optional_cosmic_clarity_dependencies(self):
        def result(text, code):
            return subprocess.CompletedProcess([], code, stdout=text)

        missing = "setiastrosuitepro 2.2.2 requires scipy, which is not installed.\n"
        with patch.object(setup.subprocess, "run", return_value=result(missing, 1)):
            setup.pip_check(Path("python"), {})
        with patch.object(setup.subprocess, "run", return_value=result("No broken requirements found.\n", 0)):
            setup.pip_check(Path("python"), {})
        for text in (
            missing + "astropy 8.0.3 requires pyerfa, which is not installed.\n",
            "setiastrosuitepro 2.2.2 has requirement numpy<2, but you have numpy 2.5.5.\n",
        ):
            with self.subTest(text=text), patch.object(setup.subprocess, "run", return_value=result(text, 1)):
                with self.assertRaises(SystemExit):
                    setup.pip_check(Path("python"), {})

    def test_cosmic_clarity_lock_is_installed_without_resolving_dependencies(self):
        calls = []
        with patch.object(setup, "run", side_effect=lambda *a, **_k: calls.append(list(a))):
            setup.install_no_deps(Path("python"), setup.COSMIC_REQUIREMENTS)
        self.assertEqual(len(calls), 1)
        for flag in ("--no-deps", "--require-hashes", "--only-binary=:all:", "--isolated"):
            self.assertIn(flag, calls[0])
        lock = setup.COSMIC_REQUIREMENTS.read_text(encoding="utf-8")
        self.assertIn("setiastrosuitepro==2.2.2", lock)
        self.assertNotIn("\nscipy==", lock)

    def test_invalid_pip_lock_is_rejected_before_installation(self):
        bad_locks = (
            "pip==26.3\n",
            "pip==26.3 \\\n    --hash=sha256:abc\npip==26.3 \\\n    --hash=sha256:abc\n",
            "pip==26.3 \\\n",
        )
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(setup, "CACHE", Path(tmp) / "cache"),
            patch.object(setup, "run") as run,
        ):
            for content in bad_locks:
                with self.subTest(content=content):
                    path = Path(tmp) / "requirements.txt"
                    path.write_text(content, encoding="utf-8")
                    with self.assertRaises(ValueError):
                        setup.pip_install(Path("python"), path)
            run.assert_not_called()

    @unittest.skipUnless(importlib.util.find_spec("pip"), "pip is needed to verify a wheel hash")
    def test_real_pip_rejects_tampered_hash_without_network(self):
        with tempfile.TemporaryDirectory(prefix="astrot-hash-test-") as tmp:
            folder = Path(tmp)
            name, version = "astrot_hash_fixture", "1.0"
            dist = f"{name}-{version}.dist-info"
            files = {
                f"{name}/__init__.py": b"answer = 42\n",
                f"{dist}/METADATA": b"Metadata-Version: 2.1\nName: astrot-hash-fixture\nVersion: 1.0\n\n",
                f"{dist}/WHEEL": b"Wheel-Version: 1.0\nGenerator: AstroT test\nRoot-Is-Purelib: true\nTag: py3-none-any\n\n",
            }
            record = io.StringIO(newline="")
            writer = csv.writer(record, lineterminator="\n")
            for path, data in files.items():
                digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).decode().rstrip("=")
                writer.writerow([path, "sha256=" + digest, str(len(data))])
            writer.writerow([f"{dist}/RECORD", "", ""])
            files[f"{dist}/RECORD"] = record.getvalue().encode("utf-8")
            wheel = folder / f"{name}-{version}-py3-none-any.whl"
            with zipfile.ZipFile(wheel, "w") as out:
                for path, data in files.items():
                    out.writestr(path, data)
            good = hashlib.sha256(wheel.read_bytes()).hexdigest()
            bad = ("0" if good[0] != "0" else "1") + good[1:]
            requirements, target = folder / "locked.txt", folder / "install"
            command = [
                sys.executable,
                "-I",
                "-B",
                "-m",
                "pip",
                "--isolated",
                "install",
                "--no-index",
                "--find-links",
                str(folder),
                "--no-deps",
                "--no-compile",
                "--require-hashes",
                "--target",
                str(target),
                "-r",
                str(requirements),
            ]
            requirements.write_text(f"astrot-hash-fixture==1.0 --hash=sha256:{bad}\n", encoding="ascii")
            failed = subprocess.run(command, cwd=folder, text=True, capture_output=True, timeout=60)
            self.assertNotEqual(failed.returncode, 0, failed.stdout + failed.stderr)
            self.assertFalse((target / name / "__init__.py").exists())
            requirements.write_text(f"astrot-hash-fixture==1.0 --hash=sha256:{good}\n", encoding="ascii")
            passed = subprocess.run(command, cwd=folder, text=True, capture_output=True, timeout=60)
            self.assertEqual(passed.returncode, 0, passed.stdout + passed.stderr)
            self.assertEqual((target / name / "__init__.py").read_bytes(), files[f"{name}/__init__.py"])


if __name__ == "__main__":
    unittest.main()
