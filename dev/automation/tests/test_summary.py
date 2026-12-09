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
"""Exercise the one-summary-per-run formatter with reports shaped like the CI ones."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import summary  # noqa: E402  (the module of the folder above, like the other suites)

REPORTS = {
    "checks-ubuntu-24.04.txt": """=== checks-ubuntu-24.04 ===
host: Linux-6.1.0 / ('linux', 'x86_64')
[PASS] rustfmt
[FAIL] clippy: exit status 101
[SKIP] l10n: prerequisite(s): clippy

--- clippy: errors ---
error[E0308]: mismatched types
error: could not compile `astrot-core` (lib)

--- clippy: full output ---
   Compiling astrot-core v1.0.0
[FAIL] not a result line: it is inside the log of the step
error[E0308]: mismatched types
  --> crates/astrot-core/src/lib.rs:12:5
error: could not compile `astrot-core` (lib)
""",
    "checks-windows-latest.txt": """=== checks-windows-latest ===
host: Windows-11 / ('windows', 'AMD64')
[PASS] rustfmt
[PASS] clippy
""",
    "build-aarch64-unknown-linux-gnu.txt": """=== build-aarch64-unknown-linux-gnu ===
host: Linux-6.1 / ('linux', 'aarch64')
[PASS] Rust compiler host
""",
    "build-x86_64-pc-windows-msvc.txt": """=== build-x86_64-pc-windows-msvc ===
host: Windows-11 / ('windows', 'AMD64')
[PASS] Rust compiler host
[FAIL] Native Windows installer
--- Native Windows installer: errors ---
error WIX0104: 'ui' is an undeclared prefix.
""",
}


class SummaryTests(unittest.TestCase):
    def setUp(self) -> None:
        self.folder = Path(self.enterContext(tempfile.TemporaryDirectory()))
        for name, text in REPORTS.items():
            (self.folder / name).write_text(text, encoding="utf-8")

    def render(self, kind: str = "ci") -> str:
        reports = {}
        raw = {}
        for path in sorted(self.folder.glob("*.txt")):
            name, results, errors = summary.parse_report(path)
            reports[path.stem] = (name, results, errors)
            raw[path.stem] = path.read_text(encoding="utf-8")
        text = summary.render(kind, reports, "abc123", "456", "AstroT CI summary")
        # The details file must carry the whole report of every job, under its stage.
        details = summary.details(kind, reports, raw)
        self.assertIn("## checks", details)
        self.assertIn("error[E0308]", details)
        return text

    def test_one_file_with_a_section_per_stage_and_a_subsection_per_system(self) -> None:
        text = self.render()
        self.assertTrue(text.startswith("AstroT CI summary: commit abc123, run 456"))
        self.assertIn("## checks", text)
        self.assertIn("## build", text)
        # Both systems of a stage appear as subsections, with their true results.
        self.assertIn("### Linux\n", text)
        self.assertIn("### Windows", text)
        self.assertIn("### Linux ARM64", text)
        self.assertIn("### Windows x86-64", text)

    def test_the_verdict_lines_name_the_failed_system_not_a_generic_table(self) -> None:
        text = self.render()
        self.assertIn("checks: FAILED on Linux", text)
        self.assertIn("build: FAILED on Windows", text)
        self.assertNotIn("| Check | Result |", text)

    def test_the_error_lines_of_each_failed_check_are_kept(self) -> None:
        text = self.render()
        self.assertIn("error[E0308]: mismatched types", text)
        self.assertIn("error WIX0104: 'ui' is an undeclared prefix.", text)
        self.assertIn("PASS rustfmt", text)
        self.assertIn("**SKIP** l10n: prerequisite(s): clippy", text)

    def test_the_complete_step_output_reaches_the_single_file_not_the_short_summary(self) -> None:
        reports = {}
        raw = {}
        for path in sorted(self.folder.glob("*.txt")):
            name, results, errors = summary.parse_report(path)
            reports[path.stem] = (name, results, errors)
            raw[path.stem] = path.read_text(encoding="utf-8")
            # The full output is not parsed as results nor mixed into the excerpt.
            self.assertNotIn("not a result line", [check for _, check, _ in results])
            self.assertNotIn("Compiling astrot-core", "\n".join(errors.get("clippy", [])))
        text = summary.render("ci", reports, "abc123", "456", "AstroT CI summary")
        self.assertNotIn("Compiling astrot-core", text)
        self.assertNotIn("not a result line", text)
        details = summary.details("ci", reports, raw)
        self.assertIn("--- clippy: full output ---", details)
        self.assertIn("Compiling astrot-core", details)
        self.assertIn("--> crates/astrot-core/src/lib.rs:12:5", details)

    def test_a_stage_that_did_not_report_is_named(self) -> None:
        reports = {}
        for path in sorted(self.folder.glob("checks-*.txt")):
            name, results, errors = summary.parse_report(path)
            reports[path.stem] = (name, results, errors)
        text = summary.render("release", reports, "", "", "AstroT release summary")
        self.assertIn("windows: NOT REPORTED", text)
        self.assertIn("No job of this stage reported a result", text)

    def test_a_job_that_stopped_before_its_first_check_is_reported(self) -> None:
        (self.folder / "checks-macos-15.txt").write_text("=== checks-macos-15 ===\n", encoding="utf-8")
        text = self.render()
        self.assertIn("stopped before its first check", text)

    def test_the_stage_of_a_job_comes_from_its_name(self) -> None:
        self.assertEqual(summary.stage_of("checks-ubuntu-24.04"), "checks")
        self.assertEqual(summary.stage_of("build-x86_64-pc-windows-msvc"), "build")
        self.assertEqual(summary.stage_of("release-aarch64-apple-darwin"), "macos")
        self.assertEqual(summary.stage_of("publish"), "publish")
        self.assertEqual(summary.system_and_arch("checks-windows-latest"), ("Windows", ""))
        self.assertEqual(summary.system_and_arch("build-aarch64-unknown-linux-gnu"), ("Linux", "ARM64"))
        self.assertEqual(summary.system_and_arch("release-x86_64-apple-darwin"), ("macOS", "x86-64"))


if __name__ == "__main__":
    unittest.main()
