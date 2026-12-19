#!/usr/bin/env python3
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
"""Join the per-job reports of a workflow run into the one summary the run publishes.

Every job writes `ci-report/<job>.txt` with the result of each of its checks and, for the ones
that failed, a short error excerpt followed by their complete output, verbatim and never
truncated (``Report.write_errors`` in `dev/automation/common.py`). The final gate of
the CI and the one of the release call this script, which reads those files and writes one
document (not a generic table) with a section for every pipeline stage and, inside it, a
subsection for every operating system the stage runs on:

    AstroT CI summary: commit <sha>, run <id>
    <one line per stage: passed / failed / not reported>

    ## checks
    ### windows
    PASS  rustfmt
    FAIL  clippy
          <the error lines of clippy, indented>
    ...

The file is `AstroT-CI-summary.txt` or `AstroT-release-summary.txt`: one artifact of the run, also
appended to the GitHub step summary. The full report of every job is appended below the summary in
the same file, so one document carries both the short verdict and the exact, complete output of
every failed step (test name, panic location and full message included).

    python3 dev/automation/summary.py --kind ci --report ci-report --title "AstroT CI"
    python3 dev/automation/summary.py --kind release --report ci-report --sha <sha> --run <id>

Exit code 0 always: the gate itself fails on the results of the jobs, not on the layout of the file.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# The stages of each workflow, in order, with the jobs that report into them. The final gate joins
# the reports of the jobs it `needs`; a stage that produced no report at all is listed as missing,
# which is itself a failure the gate reports on its own.
CI_STAGES = (
    ("checks", "rustfmt, clippy, prettier, docs links, l10n, python tests"),
    ("build", "compile and test on every supported target"),
)
RELEASE_STAGES = (
    ("windows", "native MSI build and installed smoke"),
    ("macos", "disk image build and smoke"),
    ("linux", "AppImage and Debian package build and smoke"),
    ("publish", "release publication or replacement"),
)
# How a job name (`checks-windows-latest`, `build-x86_64-pc-windows-msvc`, `release-aarch64-apple-darwin`)
# maps to its stage: the prefix of the file name is the stage of the workflow.
STAGE_ORDER = ("checks", "build", "windows", "macos", "linux", "publish")
# The human name of an operating system, from the fragments of the job name.
SYSTEM_NAMES = (
    ("windows", "Windows"),
    ("apple-darwin", "macOS"),
    ("macos", "macOS"),
    ("linux", "Linux"),
    ("ubuntu", "Linux"),
)
ARCH_NAMES = (("aarch64", "ARM64"), ("arm64", "ARM64"), ("x86_64", "x86-64"), ("amd64", "x86-64"))


def parse_report(path: Path) -> tuple[str, list[tuple[str, str, str]], dict[str, list[str]]]:
    """Read one job report: its name, the `[RESULT] check: detail` lines and the error excerpts."""
    header = ""
    results: list[tuple[str, str, str]] = []
    errors: dict[str, list[str]] = {}
    current: str | None = None
    full = False
    for raw in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw.rstrip()
        marker = re.match(r"^--- (.+): (errors|full output) ---$", line)
        if marker:
            # The errors section feeds the summary; the full output section is the complete
            # log of the failed step, kept verbatim in the report for the details file. Its
            # lines are not parsed: they can look like result lines but belong to the log.
            current = marker.group(1) if marker.group(2) == "errors" else None
            full = current is None
            if current is not None:
                errors[current] = []
            continue
        if full:
            continue
        if not header and line.startswith("=== ") and line.endswith(" ==="):
            header = line[4:-4].strip()
            continue
        match = re.match(r"^\[(PASS|FAIL|SKIP|MISSING)\] (.+?)(?:: (.*))?$", line)
        if match and current is None:
            results.append((match.group(1), match.group(2), match.group(3) or ""))
            continue
        if current is not None:
            errors[current].append(line)
    return header or path.stem, results, errors


def system_and_arch(job: str) -> tuple[str, str]:
    """The operating system and the architecture a job name refers to, as a user names them."""
    lowered = job.lower()
    system = next((name for fragment, name in SYSTEM_NAMES if fragment in lowered), "")
    arch = next((name for fragment, name in ARCH_NAMES if fragment in lowered), "")
    if not system and "checks" in lowered:
        # The checks of CI run on ubuntu, windows and macos: the file name carries the runner.
        system = (
            "Windows" if "win" in lowered else "macOS" if "mac" in lowered else "Linux" if "ubuntu" in lowered else ""
        )
    return system or "host", arch


def stage_of(job: str) -> str:
    lowered = job.lower()
    # A release job is named after the target (`release-aarch64-apple-darwin`), not after the stage:
    # its stage is the system it builds, which the fragments name.
    if lowered.startswith("release-"):
        target = lowered[len("release-") :]
        for fragment, stage in (
            ("windows", "windows"),
            ("apple-darwin", "macos"),
            ("macos", "macos"),
            ("linux", "linux"),
        ):
            if fragment in target:
                return stage
        return "other"
    for stage in STAGE_ORDER:
        if lowered.startswith(stage):
            return stage
    return "other"


def render(
    kind: str,
    reports: dict[str, tuple[str, list[tuple[str, str, str]], dict[str, list[str]]]],
    sha: str,
    run: str,
    title: str,
) -> str:
    stages = CI_STAGES if kind == "ci" else RELEASE_STAGES
    by_stage: dict[str, list[str]] = {name: [] for name, _ in stages}
    for job in reports:
        by_stage.setdefault(stage_of(job), []).append(job)

    lines = [f"{title}: commit {sha or 'unknown'}, run {run or 'local'}", ""]
    verdicts: list[str] = []
    for name, role in stages:
        jobs = by_stage.get(name, [])
        failed = [j for j in jobs if any(status in {"FAIL", "SKIP", "MISSING"} for status, _, _ in reports[j][1])]
        if not jobs:
            verdicts.append(f"{name}: NOT REPORTED ({role})")
        elif failed:
            verdicts.append(f"{name}: FAILED on {', '.join(sorted({system_and_arch(j)[0] for j in failed}))}")
        else:
            verdicts.append(f"{name}: passed")
    lines += verdicts
    lines.append("")

    for name, role in stages:
        jobs = sorted(by_stage.get(name, []))
        lines.append(f"## {name}")
        lines.append(f"_{role}_")
        if not jobs:
            lines += ["", "No job of this stage reported a result: the stage did not run.", ""]
            continue
        for job in jobs:
            system, arch = system_and_arch(job)
            label = f"{system} {arch}".strip() if arch else system
            lines.append(f"### {label}")
            header, results, errors = reports[job]
            if header != label:
                lines.append(f"_{header}_")
            if not results:
                lines += ["", "The job wrote no result line: it stopped before its first check.", ""]
                continue
            lines.append("")
            for status, check, detail in results:
                mark = {"PASS": "PASS", "FAIL": "**FAIL**", "SKIP": "**SKIP**", "MISSING": "**MISSING**"}[status]
                lines.append(f"- {mark} {check}{': ' + detail if detail else ''}")
            for check, excerpt in errors.items():
                excerpts = [line for line in excerpt if line.strip()]
                if not excerpts:
                    continue
                lines.append("")
                lines.append(f"  Output of the failed step `{check}`:")
                lines.append("")
                lines.append("  ```")
                lines += ["  " + line for line in excerpts]
                lines.append("  ```")
            lines.append("")
    return "\n".join(lines).rstrip() + "\n"


def details(
    kind: str, reports: dict[str, tuple[str, list[tuple[str, str, str]], dict[str, list[str]]]], raw: dict[str, str]
) -> str:
    """The full text of every job report, joined under one heading per job, for the details file."""
    lines = ["AstroT detailed job reports, by stage and operating system", ""]
    stages = CI_STAGES if kind == "ci" else RELEASE_STAGES
    for stage, _ in stages:
        jobs = sorted(job for job in reports if stage_of(job) == stage)
        if not jobs:
            continue
        lines.append(f"## {stage}")
        for job in jobs:
            system, arch = system_and_arch(job)
            lines.append(f"### {system} {arch}".strip())
            lines += ["", "```", raw[job].rstrip("\n"), "```", ""]
    return "\n".join(lines).rstrip() + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--kind", choices=("ci", "release"), required=True)
    parser.add_argument("--report", default="ci-report", help="the folder with the per-job reports")
    parser.add_argument("--sha", default=os.environ.get("GITHUB_SHA", ""))
    parser.add_argument("--run", default=os.environ.get("GITHUB_RUN_ID", ""))
    parser.add_argument("--title", default="")
    args = parser.parse_args(argv)

    folder = Path(args.report)
    reports: dict[str, tuple[str, list[tuple[str, str, str]], dict[str, list[str]]]] = {}
    raw: dict[str, str] = {}
    for path in sorted(folder.glob("*.txt")):
        name, results, errors = parse_report(path)
        reports[path.stem] = (name, results, errors)
        raw[path.stem] = path.read_text(encoding="utf-8", errors="replace")

    title = args.title or ("AstroT CI summary" if args.kind == "ci" else "AstroT release summary")
    summary_path = Path("AstroT-CI-summary.txt" if args.kind == "ci" else "AstroT-release-summary.txt")
    summary = render(args.kind, reports, args.sha, args.run, title)
    # One file: the short verdict first, then the full report of every job appended below it.
    document = summary.rstrip() + "\n\n\n" + details(args.kind, reports, raw)
    summary_path.write_text(document, encoding="utf-8")
    print(summary, flush=True)
    step_summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if step_summary:
        try:
            with open(step_summary, "a", encoding="utf-8") as output:
                output.write(summary)
        except OSError as exc:
            print(f"warning: could not append the step summary: {exc}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
