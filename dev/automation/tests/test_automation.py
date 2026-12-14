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
"""Offline tests for the gates and publication state machine."""

from __future__ import annotations

import ast
import contextlib
import ctypes
import errno
import hashlib
import importlib.util
import io
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

AUTOMATION = Path(__file__).resolve().parents[1]
ROOT = AUTOMATION.parents[1]
sys.path.insert(0, str(AUTOMATION))

# The fixture Report objects of this suite must never reach the summary or the error files of a
# real CI run: the job inherits GITHUB_STEP_SUMMARY and ASTROT_CI_REPORT_DIR from the workflow.
os.environ.pop("GITHUB_STEP_SUMMARY", None)
os.environ.pop("ASTROT_CI_REPORT_DIR", None)

from build_release import clean_previous_outputs, expected_files
from common import Report, TARGETS, check_windows_crt_environment, host_details, require_native_rust, require_native_target, rosetta_translated, workspace_version
from publish import GitHub, changelog_notes, publish, verify_local_assets, write_checksums


class QuietTests(unittest.TestCase):
    def setUp(self):
        self.output = io.StringIO()
        capture = contextlib.redirect_stdout(self.output)
        capture.__enter__()
        self.addCleanup(capture.__exit__, None, None, None)


class ReportTests(QuietTests):
    def test_failure_does_not_prevent_independent_work(self):
        report = Report("test")
        called = []
        report.call("first", lambda: False)
        report.call("independent", lambda: called.append(True))
        self.assertEqual(called, [True])
        self.assertEqual(report.finish(), 1)

    def test_unexpected_exception_does_not_prevent_independent_work(self):
        report = Report("test")
        called = []
        def unexpected():
            raise KeyError("simulated missing field")
        with contextlib.redirect_stderr(io.StringIO()):
            report.call("first", unexpected)
        report.call("dependent", lambda: called.append("dependent"), ("first",))
        report.call("independent", lambda: called.append("independent"))
        self.assertEqual(called, ["independent"])
        self.assertEqual(report.results["first"][0], "FAIL")
        self.assertEqual(report.results["dependent"][0], "SKIP")
        self.assertEqual(report.finish(), 1)

    def test_missing_or_failed_prerequisite_never_becomes_success(self):
        report = Report("test")
        called = []
        report.call("dependent", lambda: called.append(True), ("missing",))
        self.assertEqual(called, [])
        self.assertEqual(report.results["dependent"][0], "SKIP")
        self.assertEqual(report.finish(), 1)

    def test_empty_report_fails(self):
        self.assertEqual(Report("empty").finish(), 1)

    def test_missing_lockfile_does_not_abort_host_diagnostics(self):
        with patch("common.sha256", side_effect=FileNotFoundError("missing lockfile")):
            host_details()
        self.assertIn("Cargo.lock SHA-256: unavailable", self.output.getvalue())

    def test_failed_step_errors_reach_the_text_report(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, {"ASTROT_CI_REPORT_DIR": folder, "ASTROT_CI_REPORT_NAME": "job"}):
            report = Report("errors")
            # A coloured rustc error between other lines, as cargo prints it.
            script = "import sys; e = chr(27); print('compiling'); print(e + '[31merror[E0382]: use of moved value' + e + '[0m'); print('  --> lib.rs:617:10'); print(''); print('done'); sys.exit(101)"
            report.run("build", [sys.executable, "-c", script])
            report.record("other", "PASS")
            self.assertEqual(report.finish(), 1)
            text = (Path(folder) / "job.txt").read_text(encoding="utf-8")
        self.assertIn("[FAIL] build", text)
        self.assertIn("[PASS] other", text)
        self.assertIn("error[E0382]: use of moved value\n  --> lib.rs:617:10", text)
        excerpt = text.split("--- build: errors ---")[1].split("--- build: full output ---")[0]
        self.assertNotIn("compiling", excerpt)
        # The complete output of the failed step is in the same file, verbatim.
        full = text.split("--- build: full output ---")[1]
        self.assertIn("compiling", full)
        self.assertIn("error[E0382]: use of moved value\n  --> lib.rs:617:10", full)
        self.assertIn("done", full)
        self.assertNotIn(chr(27), text)

    def test_failed_step_full_output_is_complete_even_without_error_markers(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, {"ASTROT_CI_REPORT_DIR": folder, "ASTROT_CI_REPORT_NAME": "job"}):
            report = Report("errors")
            # 5000 plain lines with one WiX-style error in the middle: the excerpt is capped,
            # the full output must keep every line, from the first to the last.
            script = (
                "import sys\n"
                "print('\\n'.join('AstroT.wxs(12) : error WIX0104: undeclared prefix.' if i == 2500 else f'line {i}' for i in range(5000)))\n"
                "sys.exit(1)"
            )
            report.run("installer", [sys.executable, "-c", script])
            self.assertEqual(report.finish(), 1)
            text = (Path(folder) / "job.txt").read_text(encoding="utf-8")
        excerpt = text.split("--- installer: errors ---")[1].split("--- installer: full output ---")[0]
        self.assertIn("AstroT.wxs(12) : error WIX0104: undeclared prefix.", excerpt)
        full = text.split("--- installer: full output ---")[1]
        self.assertIn("line 0\n", full)
        self.assertIn("AstroT.wxs(12) : error WIX0104: undeclared prefix.", full)
        self.assertIn("line 4999", full)

    def test_failed_call_without_a_log_still_emits_its_detail_annotation(self):
        # The installed-package smokes are `call` steps: they keep no console log, so their failure
        # detail (the command that failed and its exit code) must still reach the Annotations panel,
        # otherwise a release failure shows only the generic "Process completed with exit code 1".
        def boom():
            raise RuntimeError("msiexec install -> exit 1603\nfatal error during installation")

        with patch.dict(os.environ, {"GITHUB_ACTIONS": "true", "ASTROT_CI_REPORT_DIR": ""}):
            report = Report("smoke")
            report.call("Installed Windows smoke", boom)
            self.assertEqual(report.finish(), 1)
        out = self.output.getvalue()
        self.assertIn("::error title=CI Installed Windows smoke::", out)
        self.assertIn("msiexec install -> exit 1603", out)

    def test_duplicate_name_is_an_error(self):
        report = Report("duplicate")
        report.record("item", "PASS")
        with self.assertRaises(ValueError):
            report.record("item", "PASS")


class WorkflowSafetyTests(unittest.TestCase):
    def test_pinned_rust_action_explicitly_installs_stable(self):
        pattern = re.compile(r"(?m)^\s*uses: dtolnay/rust-toolchain@([0-9a-f]{40})[^\n]*\n\s*with:\n\s*toolchain: stable\s*$")
        for filename, expected in (("ci.yml", 2), ("release.yml", 2)):
            text = (ROOT / ".github/workflows" / filename).read_text(encoding="utf-8")
            self.assertEqual(len(pattern.findall(text)), expected, filename)

    def test_already_compressed_artifacts_are_uploaded_without_recompression(self):
        text = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
        self.assertEqual(text.count("compression-level: 0"), 3, "release.yml")

    def test_python_action_uses_native_architecture(self):
        expression = "architecture: ${{ runner.arch == 'ARM64' && 'arm64' || 'x64' }}"
        for filename, expected in (("ci.yml", 2), ("release.yml", 2)):
            text = (ROOT / ".github/workflows" / filename).read_text(encoding="utf-8")
            self.assertEqual(text.count(expression), expected, filename)
            self.assertEqual(text.count('python-version: "3.14"'), expected, filename)
            self.assertEqual(text.count('check-latest: true'), expected, filename)

    def test_release_packaging_tools_are_hash_locked_and_yaml_safe(self):
        text = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
        # A plain YAML scalar containing `: ` in --only-binary=:all: is invalid.
        self.assertNotRegex(text, r"(?m)^\s*run: [^\n]*--only-binary=:all:")
        self.assertEqual(text.count("--only-binary=:all: --require-hashes"), 2)
        self.assertEqual(text.count("-r packaging/python/tools-requirements.txt"), 2)
        self.assertIn("python3 packaging/python/setup_python.py --bootstrap /tmp/astrot-release-tools", text)
        self.assertIn('echo "/tmp/astrot-release-tools/bin" >> "$GITHUB_PATH"', text)

    def test_release_uses_documented_multi_job_queue(self):
        text = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        self.assertIn("group: astrot-publish-main\n      queue: max", text)
        self.assertNotIn("cancel-in-progress: true", text)


class NativeTargetTests(QuietTests):
    def test_windows_arm_rejects_emulated_x64_python(self):
        with patch("common.machine", return_value=("windows", "aarch64")), patch("common.sysconfig.get_platform", return_value="win-amd64"):
            with self.assertRaisesRegex(ValueError, "native.*Python"):
                require_native_target("aarch64-pc-windows-msvc")
        with patch("common.machine", return_value=("windows", "aarch64")), patch("common.sysconfig.get_platform", return_value="win-arm64"):
            require_native_target("aarch64-pc-windows-msvc")

    def test_windows_crt_flags_are_preserved_and_unsafe_overrides_fail(self):
        target = "x86_64-pc-windows-msvc"
        key = "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS"
        clean = {name: value for name, value in os.environ.items() if name not in {"RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", key}}
        with patch.dict(os.environ, clean, clear=True):
            before = dict(os.environ)
            check_windows_crt_environment(target)
            self.assertEqual(dict(os.environ), before)
            for name in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", key):
                with patch.dict(os.environ, {name: "-C target-feature=+crt-static"}):
                    with self.assertRaisesRegex(ValueError, name):
                        check_windows_crt_environment(target)
        config = (ROOT / ".cargo/config.toml").read_text(encoding="utf-8")
        self.assertIn('LCMS2_STATIC = "1"', config)
        self.assertIn('linker = "rust-lld"', config)
        self.assertEqual(config.count('/NODEFAULTLIB:libucrt.lib'), 2)
        self.assertEqual(config.count('/DEFAULTLIB:ucrt.lib'), 2)
        self.assertIn('run --quiet --locked -p xtask --', config)

    def test_compiler_host_must_match_the_native_target(self):
        good = subprocess.CompletedProcess([], 0, stdout="rustc 1.0\nhost: aarch64-pc-windows-msvc\n")
        bad = subprocess.CompletedProcess([], 0, stdout="rustc 1.0\nhost: x86_64-pc-windows-msvc\n")
        with patch("common.subprocess.run", return_value=good):
            require_native_rust("aarch64-pc-windows-msvc")
        with patch("common.subprocess.run", return_value=bad):
            with self.assertRaisesRegex(ValueError, "native compiler"):
                require_native_rust("aarch64-pc-windows-msvc")

    def test_macos_rosetta_is_rejected(self):
        with patch("common.machine", return_value=("macos", "x86_64")), patch("common.rosetta_translated", return_value=True):
            with self.assertRaisesRegex(ValueError, "Rosetta"):
                require_native_target("x86_64-apple-darwin")

    def test_rosetta_probe_queries_current_process_and_handles_intel(self):
        def translated(_name, output, _size, _new, _newlen):
            ctypes.cast(output, ctypes.POINTER(ctypes.c_int)).contents.value = 1
            return 0
        library = Mock()
        library.sysctlbyname.side_effect = translated
        with patch("common.ctypes.CDLL", return_value=library):
            self.assertTrue(rosetta_translated())
        library.sysctlbyname.side_effect = None
        library.sysctlbyname.return_value = -1
        with patch("common.ctypes.CDLL", return_value=library), patch("common.ctypes.get_errno", return_value=errno.ENOENT):
            self.assertFalse(rosetta_translated())
        with patch("common.ctypes.CDLL", return_value=library), patch("common.ctypes.get_errno", return_value=errno.EPERM):
            with self.assertRaises(OSError):
                rosetta_translated()


class RuntimeTests(unittest.TestCase):
    def test_embedded_python_self_test_imports_all_required_modules(self):
        spec = importlib.util.spec_from_file_location("setup_python_fixture", ROOT / "packaging/python/setup_python.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        imports = {alias.name for node in ast.walk(ast.parse(module.SELF_TEST))
                   if isinstance(node, ast.Import) for alias in node.names}
        self.assertTrue(set(module.SELF_TEST_MODULES).issubset(imports), imports)


class VersionAndAssetsTests(QuietTests):
    def test_workspace_version_rejects_prereleases(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "Cargo.toml").write_text('[workspace.package]\nversion = "1.2.3"\n', encoding="utf-8")
            self.assertEqual(workspace_version(root), "1.2.3")
            (root / "Cargo.toml").write_text('[workspace.package]\nversion = "1.2.3-rc1"\n', encoding="utf-8")
            with self.assertRaises(ValueError):
                workspace_version(root)

    def test_workspace_version_follows_the_windows_installer_limits(self):
        # Major and minor go up to 255 and the build number up to 65535; anything else would be
        # rejected by the WiX compiler, so the version is refused here first.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for version in ("0.0.0", "255.255.65535", "1.0.0"):
                (root / "Cargo.toml").write_text(f'[workspace.package]\nversion = "{version}"\n', encoding="utf-8")
                self.assertEqual(workspace_version(root), version)
            for version in ("256.0.0", "1.256.0", "1.0.65536"):
                (root / "Cargo.toml").write_text(f'[workspace.package]\nversion = "{version}"\n', encoding="utf-8")
                with self.assertRaises(ValueError):
                    workspace_version(root)

    def test_cleanup_failure_does_not_stop_independent_release_steps(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            target = "x86_64-unknown-linux-gnu"
            names = expected_files("1.0.0", target)
            (folder / names[0]).mkdir()  # unlink must fail rather than treating this as a valid output
            report = Report("release fixture")
            report.call("Clean", lambda: clean_previous_outputs(folder, names, target))
            called = []
            report.call("Packaging", lambda: called.append("package"), ("Clean",))
            report.call("Independent tests", lambda: called.append("tests"))
            self.assertEqual(called, ["tests"])
            self.assertEqual(report.results["Clean"][0], "FAIL")
            self.assertEqual(report.results["Packaging"][0], "SKIP")
            self.assertEqual(report.finish(), 1)

    def test_cleanup_removes_only_the_target_outputs(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            target = "x86_64-unknown-linux-gnu"
            names = expected_files("1.0.0", target)
            for name in names + [f"release-{target}.SHA256SUMS.txt", "other-target.zip"]:
                (folder / name).write_bytes(b"stale")
            clean_previous_outputs(folder, names, target)
            self.assertEqual({p.name for p in folder.iterdir()}, {"other-target.zip"})

    def make_assets(self, folder: Path):
        for target in TARGETS.values():
            lines = []
            for name in expected_files("1.0.0", target):
                payload = (target + name).encode()
                (folder / name).write_bytes(payload)
                lines.append(f"{hashlib.sha256(payload).hexdigest()}  {name}\n")
            (folder / f"release-{target}.SHA256SUMS.txt").write_text("".join(lines), encoding="ascii")

    def test_all_eight_packages_and_checksum(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            self.make_assets(folder)
            paths = verify_local_assets(folder, "1.0.0")
            self.assertEqual(len(paths), 6)
            self.assertEqual(len({path.name for path in paths}), 6)

    def test_corrupted_or_missing_asset_blocks_publication(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            self.make_assets(folder)
            first = folder / expected_files("1.0.0", next(iter(TARGETS.values())))[0]
            first.write_bytes(b"wrong")
            with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                verify_local_assets(folder, "1.0.0")
            first.unlink()
            with self.assertRaisesRegex(ValueError, "missing"):
                verify_local_assets(folder, "1.0.0")

    def test_missing_or_duplicate_manifest_entry_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            self.make_assets(folder)
            target = next(iter(TARGETS.values()))
            manifest = folder / f"release-{target}.SHA256SUMS.txt"
            lines = manifest.read_text().splitlines()
            manifest.write_text("")
            with self.assertRaises(ValueError):
                verify_local_assets(folder, "1.0.0")
            manifest.write_text(lines[0] + "\n" + lines[0] + "\n")
            with self.assertRaises(ValueError):
                verify_local_assets(folder, "1.0.0")


class FakeGitHub:
    def __init__(self, immutable=False, upload_failure=False, stale=False):
        self.events = []
        self.is_draft = False
        self.immutable = immutable
        self.upload_failure = upload_failure
        self.stale = stale
        self.tag = "a" * 40
        self.old_deleted = False

    def request(self, method, path, data=None, missing_ok=False):
        self.events.append((method, path, data))
        if method == "PATCH" and path == "/releases/42":
            if data.get("draft") is False:
                if not self.is_draft:
                    raise AssertionError("published without staging a draft")
                self.is_draft = False
                return {"draft": False, "prerelease": False}
            self.is_draft = True
            return {"id": 42, "draft": True, "upload_url": "https://uploads.github.com/repos/owner/repository/releases/42/assets{?name,label}"}
        if method == "DELETE" and path == "/releases/41":
            self.old_deleted = True
            return None
        if method == "POST" and path == "/releases":
            self.is_draft = True
            return {"id": 42, "draft": True, "upload_url": "https://uploads.github.com/repos/owner/repository/releases/42/assets{?name,label}"}
        return {}

    def assert_not_stale(self, commit, tag):
        self.events.append(("stale-check", commit, tag))
        if self.stale:
            raise ValueError("stale")

    def release_for_tag(self, tag, notes=""):
        # The release of the same version already published, until the run deletes it.
        return None if self.old_deleted else {"id": 41, "immutable": self.immutable}

    def set_tag(self, tag, commit):
        if not self.is_draft:
            raise AssertionError("tag moved before hiding the old release")
        self.tag = commit
        self.events.append(("tag", tag, commit))

    def tag_commit(self, tag):
        return self.tag

    def pages(self, path):
        return [{"id": 99}]

    def checked_upload_url(self, release_id, template):
        self.events.append(("check-upload-url", release_id))
        if release_id != 42 or not template.endswith("/42/assets{?name,label}"):
            raise ValueError("unsafe upload URL")
        return template

    def upload(self, release_id, template, assets):
        self.events.append(("upload", release_id))
        if self.upload_failure:
            raise RuntimeError("upload failed")

    def verify_remote(self, release_id, assets):
        self.events.append(("verify", release_id))


class PublicationTests(QuietTests):
    commit = "b" * 40
    assets = [Path(f"package-{n}") for n in range(6)] + [Path("SHA256SUMS.txt")]

    def test_the_checksums_are_published_with_the_packages(self):
        with self.assertRaises(ValueError):
            publish(FakeGitHub(), "1.0.0", self.commit, "123", self.assets[:6])
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            packages = []
            for name in ("b.msi", "a.dmg"):
                (folder / name).write_bytes(name.encode())
                packages.append(folder / name)
            text = write_checksums(folder, packages).read_text(encoding="ascii")
        self.assertEqual(text, "".join(f"{hashlib.sha256(n.encode()).hexdigest()}  {n}\n" for n in ("a.dmg", "b.msi")))

    def test_complete_replacement_drafts_before_moving_tag(self):
        api = FakeGitHub()
        publish(api, "1.0.0", self.commit, "123", self.assets)
        tag_index = next(i for i, event in enumerate(api.events) if event[0] == "tag")
        delete_index = api.events.index(("DELETE", "/releases/41", None))
        draft_index = next(i for i, event in enumerate(api.events) if event[0] == "POST" and event[2].get("draft") is True)
        self.assertLess(delete_index, draft_index)
        publish_index = next(i for i, event in enumerate(api.events) if event[0] == "PATCH" and event[2].get("draft") is False)
        verify_index = next(i for i, event in enumerate(api.events) if event[0] == "verify")
        self.assertLess(draft_index, tag_index)
        self.assertLess(verify_index, publish_index)
        self.assertFalse(api.is_draft)

    def test_new_release_uses_the_created_draft_id_for_upload(self):
        api = FakeGitHub()
        api.release_for_tag = lambda *_: None
        publish(api, "1.0.0", self.commit, "123", self.assets)
        self.assertIn(("upload", 42), api.events)
        final = next(event[2] for event in api.events if event[0] == "PATCH" and event[2].get("draft") is False)
        self.assertEqual(final["tag_name"], "v1.0.0")
        self.assertEqual(final["target_commitish"], self.commit)

    def test_invalid_draft_upload_url_prevents_tag_move_and_deletion(self):
        api = FakeGitHub()
        def reject_url(_release_id, _url):
            raise ValueError("unsafe upload URL")
        api.checked_upload_url = reject_url
        with self.assertRaisesRegex(ValueError, "unsafe upload URL"):
            publish(api, "1.0.0", self.commit, "123", self.assets)
        self.assertFalse(any(event[0] in {"tag", "upload"} for event in api.events))
        self.assertFalse(any(event[0] == "DELETE" and event[1].startswith("/releases/assets/") for event in api.events))

    def test_upload_failure_leaves_a_draft_and_never_publishes(self):
        api = FakeGitHub(upload_failure=True)
        with self.assertRaisesRegex(RuntimeError, "upload failed"):
            publish(api, "1.0.0", self.commit, "123", self.assets)
        self.assertTrue(api.is_draft)
        self.assertFalse(any(event[0] == "PATCH" and event[2].get("draft") is False for event in api.events))

    def test_immutable_or_stale_release_is_never_modified(self):
        for api in (FakeGitHub(immutable=True), FakeGitHub(stale=True)):
            with self.assertRaises(ValueError):
                publish(api, "1.0.0", self.commit, "123", self.assets)
            self.assertFalse(any(event[0] in {"POST", "PATCH", "DELETE", "tag"} for event in api.events))

    def test_no_confirmed_draft_means_no_tag_move_or_asset_deletion(self):
        api = FakeGitHub()
        original = api.request
        def request(method, path, data=None, missing_ok=False):
            result = original(method, path, data, missing_ok)
            if method == "POST" and data.get("draft") is True:
                return {"draft": False}
            return result
        api.request = request
        with self.assertRaisesRegex(ValueError, "did not confirm"):
            publish(api, "1.0.0", self.commit, "123", self.assets)
        self.assertFalse(any(event[0] in {"tag", "upload"} for event in api.events))
        self.assertFalse(any(event[0] == "DELETE" and event[1].startswith("/releases/assets/") for event in api.events))

    def test_every_upload_is_attempted_after_independent_failures(self):
        api = GitHub("owner/repository", "fixture-token", "https://api.github.com")
        results = [subprocess.CompletedProcess([], 1), subprocess.CompletedProcess([], 0), subprocess.CompletedProcess([], 1)]
        assets = [Path("first.zip"), Path("second.zip"), Path("third.zip")]
        with patch("publish.subprocess.run", side_effect=results) as upload:
            with self.assertRaisesRegex(RuntimeError, "first.zip.*third.zip"):
                api.upload(42, "https://uploads.github.com/repos/owner/repository/releases/42/assets{?name,label}", assets)
        self.assertEqual(upload.call_count, 3)
        self.assertTrue(all(call.kwargs["timeout"] == 900 for call in upload.call_args_list))
        command = upload.call_args_list[0].args[0]
        self.assertEqual(command[:2], ["gh", "api"])
        self.assertIn("--input", command)
        self.assertIn("releases/42/assets?name=first.zip", command[-1])
        self.assertNotIn("fixture-token", command)

    def test_upload_timeout_still_attempts_other_assets(self):
        api = GitHub("owner/repository", "fixture-token", "https://api.github.com")
        assets = [Path("first.zip"), Path("second.zip"), Path("third.zip")]
        outcomes = [subprocess.TimeoutExpired(["gh", "api"], 900), subprocess.CompletedProcess([], 0), subprocess.CompletedProcess([], 1)]
        with patch("publish.subprocess.run", side_effect=outcomes) as upload, contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaisesRegex(RuntimeError, "first.zip.*third.zip"):
                api.upload(42, "https://uploads.github.com/repos/owner/repository/releases/42/assets{?name,label}", assets)
        self.assertEqual(upload.call_count, 3)

    def test_untrusted_upload_url_is_rejected_before_any_subprocess(self):
        api = GitHub("owner/repository", "fixture-token", "https://api.github.com")
        bad = (
            "https://evil.invalid/repos/owner/repository/releases/42/assets{?name,label}",
            "http://uploads.github.com/repos/owner/repository/releases/42/assets{?name,label}",
            "https://uploads.github.com/repos/other/repository/releases/42/assets{?name,label}",
            "https://uploads.github.com/repos/owner/repository/releases/41/assets{?name,label}",
            "https://uploads.github.com/repos/owner/repository/releases/42/assets?token=x{?name,label}",
        )
        with patch("publish.subprocess.run") as upload:
            for url in bad:
                with self.assertRaises(ValueError):
                    api.upload(42, url, [Path("asset.zip")])
            upload.assert_not_called()

    def test_enterprise_upload_url_is_restricted_to_its_api_host_and_release(self):
        api = GitHub("owner/repository", "fixture-token", "https://github.example.invalid/api/v3")
        valid = "https://github.example.invalid/api/uploads/repos/owner/repository/releases/42/assets{?name,label}"
        self.assertEqual(api.checked_upload_url(42, valid), valid[:-len("{?name,label}")])
        with self.assertRaises(ValueError):
            api.checked_upload_url(42, valid.replace("github.example.invalid", "evil.invalid"))

    def test_untagged_draft_is_resumed_only_with_our_notes(self):
        api = GitHub("owner/repository", "fixture-token", "https://api.github.com")
        notes = "- Fixed a thing"
        draft = {"id": 42, "draft": True, "tag_name": "untagged-abc", "name": "v1.0.0", "body": notes}
        api.pages = lambda path: [draft]
        self.assertIs(api.release_for_tag("v1.0.0", notes), draft)
        draft["body"] = "manually drafted release"
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            api.release_for_tag("v1.0.0", notes)
        self.assertIsNone(api.release_for_tag("v2.0.0", notes))

    def test_the_release_text_is_only_its_changelog_section(self):
        text = "# Changelog\r\n\nIntro.\n\n## v1.0.3\n\n- First\n- Second\n\n## v1.0.2\n\n- Older\n"
        self.assertEqual(changelog_notes("1.0.3", text), "- First\n- Second")
        self.assertEqual(changelog_notes("1.0.2", text), "- Older")
        with self.assertRaisesRegex(ValueError, "no ## v9.9.9 section"):
            changelog_notes("9.9.9", text)
        with self.assertRaisesRegex(ValueError, "is empty"):
            changelog_notes("1.0.3", "## v1.0.3\n\n## v1.0.2\n- x\n")
        api = FakeGitHub()
        api.release_for_tag = lambda *_: None
        publish(api, "1.0.0", self.commit, "123", self.assets, "- Only the notes")
        bodies = [event[2]["body"] for event in api.events if event[0] in {"POST", "PATCH"} and isinstance(event[2], dict) and "body" in event[2]]
        self.assertEqual(bodies, ["- Only the notes", "- Only the notes"])

    def test_remote_assets_require_matching_digests(self):
        with tempfile.TemporaryDirectory() as tmp:
            asset = Path(tmp) / "asset.bin"
            asset.write_bytes(b"release")
            api = object.__new__(GitHub)
            item = {"name": asset.name, "state": "uploaded", "size": asset.stat().st_size, "digest": "sha256:" + hashlib.sha256(b"release").hexdigest()}
            api.pages = lambda _path: [item]
            api.verify_remote(42, [asset])
            item["digest"] = None
            with self.assertRaisesRegex(ValueError, "digest"):
                api.verify_remote(42, [asset])

    def test_stale_comparison_rules(self):
        api = object.__new__(GitHub)
        api.current_main = lambda: "c" * 40
        api.tag_commit = lambda _tag: "d" * 40
        api.request = lambda method, path, **kwargs: {"tag_name": "v1.0.0"}
        answers = iter(["ahead", "ahead"])
        api.compare = lambda _base, _head: next(answers)
        with self.assertRaisesRegex(ValueError, "newer"):
            api.assert_not_stale(self.commit, "v0.9.0")
        answers = iter(["diverged"])
        api.compare = lambda _base, _head: next(answers)
        with self.assertRaisesRegex(ValueError, "no longer"):
            api.assert_not_stale(self.commit, "v0.9.0")
        answers = iter(["ahead", "behind"])
        api.compare = lambda _base, _head: next(answers)
        api.assert_not_stale(self.commit, "v0.9.0")
        # The release of the same version, left on a rewritten history, is replaced.
        answers = iter(["ahead"])
        api.compare = lambda _base, _head: next(answers)
        api.assert_not_stale(self.commit, "v1.0.0")

    def test_the_publication_is_tried_again_after_a_failure(self):
        import publish as module
        calls = []
        def flaky(*_args):
            calls.append(1)
            if len(calls) < 3:
                raise RuntimeError("GitHub 502")
        with patch.object(module, "publish", flaky), patch.object(module.time, "sleep"), \
                patch.object(module, "verify_local_assets", lambda *_a: []), patch.object(module, "write_checksums", lambda *_a: Path("SHA256SUMS.txt")), \
                patch.object(module.subprocess, "run", lambda *a, **k: subprocess.CompletedProcess([], 0, stdout="b" * 40)), \
                patch.dict(os.environ, {"ASTROT_RELEASE_SHA": "b" * 40, "GITHUB_REPOSITORY": "owner/repository", "GH_TOKEN": "fixture-token"}):
            self.assertEqual(module.main(), 0)
        self.assertEqual(len(calls), 3)

class DataFetchTests(QuietTests):
    @classmethod
    def setUpClass(cls):
        spec = importlib.util.spec_from_file_location("astrot_fetch_data", ROOT / "scripts/fetch_data.py")
        cls.fetch = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cls.fetch)

    def test_vizier_fallback_keeps_query_and_digest_is_checked_later(self):
        url = "https://vizier.cds.unistra.fr/viz-bin/asu-tsv?-source=VII/237/pgc"
        with patch.object(self.fetch, "http_get", side_effect=[OSError("offline"), b"mirror"]) as get, \
             patch.object(self.fetch, "vizier_to_siril_csv", lambda tsv: tsv):
            self.assertEqual(self.fetch.fetch_vizier(url), b"mirror")
        self.assertEqual(get.call_args_list[1].args[0], url.replace("vizier.cds.unistra.fr", "vizier.cfa.harvard.edu"))

    def test_vizier_tries_every_mirror_and_then_retries(self):
        url = "https://vizier.cds.unistra.fr/viz-bin/asu-tsv?-source=VII/237/pgc"
        answers = [OSError("404"), OSError("504"), OSError("down"), OSError("404"), OSError("504"), b"idia"]
        with patch.object(self.fetch, "http_get", side_effect=answers) as get, patch.object(self.fetch.time, "sleep") as pause, \
             patch.object(self.fetch, "vizier_to_siril_csv", lambda tsv: tsv):
            self.assertEqual(self.fetch.fetch_vizier(url), b"idia")
        hosts = [c.args[0].split("/viz-bin")[0] for c in get.call_args_list]
        self.assertEqual(hosts[:3], ["https://vizier.cds.unistra.fr", "https://vizier.cfa.harvard.edu", "https://vizier.idia.ac.za"])
        self.assertEqual(hosts[3:], hosts[:3])
        pause.assert_called_once()
        with patch.object(self.fetch, "http_get", side_effect=OSError("down")), patch.object(self.fetch.time, "sleep"):
            with self.assertRaises(OSError):
                self.fetch.fetch_vizier(url)

    def test_vizier_moves_on_when_a_server_sends_a_different_table(self):
        url = "https://vizier.cds.unistra.fr/viz-bin/asu-tsv?-source=VII/237/pgc"
        pin = self.fetch.sha256_bytes(b"full")
        with patch.object(self.fetch, "http_get", side_effect=[OSError("404"), b"cut", b"full"]) as get, \
             patch.object(self.fetch, "vizier_to_siril_csv", lambda tsv: tsv):
            self.assertEqual(self.fetch.fetch_vizier(url, pin), b"full")
        self.assertEqual(get.call_count, 3)
        answers = [OSError("404"), b"cut", b"cut", OSError("404"), b"cut", b"cut"]
        with patch.object(self.fetch, "http_get", side_effect=answers), patch.object(self.fetch.time, "sleep"), \
             patch.object(self.fetch, "vizier_to_siril_csv", lambda tsv: tsv):
            self.assertEqual(self.fetch.fetch_vizier(url, pin), b"cut")

    def test_an_unreachable_source_only_warns_when_the_network_is_optional(self):
        row = {"name": "pgc", "kind": "vizier", "source": "https://vizier.cds.unistra.fr/x", "rev": "-", "sha256": "0" * 64, "dest": "pgc.csv", "licence": "-"}
        with tempfile.TemporaryDirectory() as tmp, patch.object(self.fetch, "read_lock", return_value=[row]), \
             patch.object(self.fetch, "fetch_vizier", side_effect=OSError("HTTP Error 504")):
            with patch.object(sys, "argv", ["fetch_data.py", "--dest", tmp, "--network-optional"]):
                self.fetch.main()
            with patch.object(sys, "argv", ["fetch_data.py", "--dest", tmp]), self.assertRaises(SystemExit):
                self.fetch.main()
        bad = dict(row, kind="unknown")
        with tempfile.TemporaryDirectory() as tmp, patch.object(self.fetch, "read_lock", return_value=[bad]):
            with patch.object(sys, "argv", ["fetch_data.py", "--dest", tmp, "--network-optional"]), self.assertRaises(SystemExit):
                self.fetch.main()

    def test_network_timeout_is_bounded_and_configurable(self):
        with patch.dict(os.environ, {"ASTROT_DATA_TIMEOUT_SECONDS": "12"}):
            self.assertEqual(self.fetch.network_timeout(), 12)
        for bad in ("0", "3601", "nan", "invalid"):
            with patch.dict(os.environ, {"ASTROT_DATA_TIMEOUT_SECONDS": bad}):
                with self.assertRaises(ValueError):
                    self.fetch.network_timeout()

    def test_tree_digest_uses_case_sensitive_posix_order(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "beta.json").write_bytes(b"b")
            (root / "Alpha.json").write_bytes(b"a")
            manifest = (f"{hashlib.sha256(b'a').hexdigest()}  Alpha.json\n"
                        f"{hashlib.sha256(b'b').hexdigest()}  beta.json\n").encode()
            self.assertEqual(self.fetch.tree_hash(root), hashlib.sha256(manifest).hexdigest())

    def test_git_data_checkout_ignores_global_autocrlf(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo = root / "source"
            repo.mkdir()
            subprocess.run(["git", "init", "-q", str(repo)], check=True)
            (repo / "curve.json").write_bytes(b'{"value": 1}\n')
            subprocess.run(["git", "-C", str(repo), "-c", "core.autocrlf=false", "add", "curve.json"], check=True)
            subprocess.run(["git", "-C", str(repo), "-c", "user.name=AstroT Test", "-c", "user.email=test@example.invalid", "commit", "-qm", "fixture"], check=True)
            commit = subprocess.run(["git", "-C", str(repo), "rev-parse", "HEAD"], text=True, capture_output=True, check=True).stdout.strip()
            config = root / "global-gitconfig"
            config.write_text("[core]\n  autocrlf = true\n", encoding="utf-8")
            with patch.dict(os.environ, {"GIT_CONFIG_GLOBAL": str(config), "ASTROT_DATA_TIMEOUT_SECONDS": "30"}):
                with patch.object(self.fetch.shutil, "rmtree", wraps=self.fetch.shutil.rmtree) as remove:
                    with patch.object(self.fetch.subprocess, "run", wraps=self.fetch.subprocess.run) as git_run:
                        self.fetch.fetch_gittree({"source": str(repo), "rev": commit}, root / "result")
                self.assertFalse(any(Path(call.args[0]).name == ".git" for call in remove.call_args_list))
                git_fetch = next(call for call in git_run.call_args_list if "fetch" in call.args[0])
                self.assertEqual(git_fetch.kwargs["timeout"], 30)
                self.assertEqual(git_fetch.kwargs["env"]["GIT_TERMINAL_PROMPT"], "0")
            self.assertFalse((root / "result/.git").exists())
            self.assertEqual((root / "result/curve.json").read_bytes(), b'{"value": 1}\n')

    def test_unknown_data_kind_does_not_prevent_the_next(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            lock = root / "data.lock"
            good = b"verified"
            digest = hashlib.sha256(good).hexdigest()
            lock.write_text(f"bad\tunknown\thttps://example.invalid/a\tx\t{digest}\tbad.txt\tGPL\n"
                            f"good\tgitfile\thttps://example.invalid/b\tx\t{digest}\tgood.txt\tGPL\n", encoding="utf-8")
            with patch.object(self.fetch, "LOCK", lock), patch.object(self.fetch, "fetch_gitfile", return_value=good), patch.object(sys, "argv", ["fetch", "--dest", str(root / "out")]):
                with self.assertRaises(SystemExit):
                    self.fetch.main()
            self.assertEqual((root / "out/good.txt").read_bytes(), good)

    def test_git_fetch_timeout_does_not_prevent_later_sources(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            lock = root / "data.lock"
            good = b"good after timeout"
            digest = hashlib.sha256(good).hexdigest()
            lock.write_text(f"bad\tgittree\thttps://example.invalid/repo\tx\t{digest}\tbad-tree\tGPL\n"
                            f"good\tgitfile\thttps://example.invalid/good\tx\t{digest}\tgood.txt\tGPL\n", encoding="utf-8")
            with patch.object(self.fetch, "LOCK", lock), patch.object(self.fetch, "fetch_gittree", side_effect=subprocess.TimeoutExpired(["git", "fetch"], 1)), patch.object(self.fetch, "fetch_gitfile", return_value=good), patch.object(sys, "argv", ["fetch", "--dest", str(root / "out")]):
                with self.assertRaises(SystemExit) as error:
                    self.fetch.main()
            self.assertIn("1 artefact(s) failed", str(error.exception))
            self.assertEqual((root / "out/good.txt").read_bytes(), good)

    def test_one_unreachable_data_source_does_not_prevent_the_next(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            lock = root / "data.lock"
            good = b"good data"
            digest = hashlib.sha256(good).hexdigest()
            lock.write_text(f"bad\tgitfile\thttps://example.invalid/a\tx\t{digest}\tbad.txt\tGPL\n"
                            f"good\tgitfile\thttps://example.invalid/b\tx\t{digest}\tgood.txt\tGPL\n", encoding="utf-8")
            with patch.object(self.fetch, "LOCK", lock), patch.object(self.fetch, "fetch_gitfile", side_effect=[OSError("offline"), good]), patch.object(sys, "argv", ["fetch", "--dest", str(root / "out")]):
                with self.assertRaises(SystemExit):
                    self.fetch.main()
            self.assertEqual((root / "out/good.txt").read_bytes(), good)


if __name__ == "__main__":
    unittest.main()
