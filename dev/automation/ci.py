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
"""Local pre-commit CI and the exact same per-runner commands on GitHub Actions."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from pathlib import Path

from common import ROOT, Report, ci_defaults, check_windows_crt_environment, host_details, machine, native_target, prepare_data, require_native_target, sha256, smoke_portable_archive, toolchain, verify_portable_archive


def check_prettier_version() -> None:
    exe = os.environ.get("PRETTIER") or ("prettier.cmd" if machine()[0] == "windows" else "prettier")
    result = subprocess.run([exe, "--version"], cwd=ROOT, text=True, capture_output=True, check=True).stdout.strip()
    if result != "3.10.1":
        raise ValueError(f"Prettier 3.10.1 required, found {result}")
    print(f"Prettier {result}", flush=True)


def checks(report: Report) -> None:
    prepare_data(report)
    xtask = ["cargo", "+stable", "run", "--locked", "-p", "xtask", "--"]
    report.run("Automation unit tests", [sys.executable, "-m", "unittest", "discover", "-s", "dev/automation/tests", "-v"])
    report.call("Prettier pinned version", check_prettier_version)
    report.run("Prettier", xtask + ["pretty"])
    report.run("Translations", [sys.executable, "dev/scripts/check_l10n.py"])
    report.run("rustfmt", ["cargo", "+stable", "fmt", "--all", "--", "--check"])
    for name in ("style", "layers", "assets", "headers"):
        report.run(f"xtask {name}", xtask + [name])
    prereqs = ("Rust compiler host", "Windows CRT configuration")
    report.run("Clippy strict", ["cargo", "+stable", "clippy", "--locked", "--workspace", "--all-targets", "--keep-going", "--", "-D", "warnings"], prereqs)
    report.run("All workspace tests", ["cargo", "+stable", "test", "--locked", "--workspace", "--no-fail-fast"], prereqs + ("Verified data from data.lock",))
    report.run("Development binaries", ["cargo", "+stable", "build", "--locked", "--keep-going", "-p", "astrot-cli", "-p", "astrot-app"], prereqs)


def compile_release(report: Report, target: str) -> None:
    report.call("Native target", lambda: require_native_target(target))
    report.run("CI release binaries", ["cargo", "+stable", "build", "--release", "--locked", "--keep-going", "-p", "astrot-app", "-p", "astrot-cli", "--target", target], ("Native target", "Rust compiler host", "Windows CRT configuration"))
    exe = ROOT / "target" / target / "release" / ("astrot-cli.exe" if machine()[0] == "windows" else "astrot-cli")
    report.run("CI release CLI smoke", [str(exe), "--version"], ("CI release binaries",))
    # Exercise the exact bundled interpreter and bridge dependencies on each native machine.
    python_args = [sys.executable, "packaging/python/setup_python.py"]
    if machine()[0] == "windows":
        python_args += ["--target", target.split("-")[0]]
    report.run("CI native Python runtime", python_args, ("Native target",))


def packaging_smoke(report: Report, target: str, have_data: bool = False) -> None:
    if not have_data:
        prepare_data(report)
    report.call("Linux native target", lambda: require_native_target(target) if machine()[0] == "linux" else (_ for _ in ()).throw(ValueError("Linux required")))
    report.run("CI dist binaries", ["cargo", "+stable", "build", "--profile", "dist", "--locked", "--keep-going", "-p", "astrot-app", "-p", "astrot-cli", "--target", target], ("Linux native target", "Rust compiler host", "Windows CRT configuration"))
    report.run("CI Python runtime", [sys.executable, "packaging/python/setup_python.py"], ("Linux native target",))
    commit = os.environ.get("GITHUB_SHA", "local")
    # workflow_run uses a different github.sha; use HEAD when available.
    try:
        commit = subprocess.run(["git", "rev-parse", "--short=12", "HEAD"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        commit = "local"
    tag = "ci-" + "".join(c for c in commit if c.isalnum())[:12]
    archive = ROOT / "dist" / f"AstroT-{tag}-{target}.tar.gz"
    report.call("CI clean previous archive", lambda: archive.unlink(missing_ok=True))
    report.run("CI portable archive", ["bash", "dev/scripts/package_release.sh", tag, target], ("CI clean previous archive", "CI dist binaries", "CI Python runtime", "Verified data from data.lock"))

    def inspect_archive() -> None:
        verify_portable_archive(archive, target, tag, require_fftw=False)
        (ROOT / "dist" / "CI-SHA256SUMS.txt").write_text(f"{sha256(archive)}  {archive.name}\n", encoding="ascii")
    report.call("CI archive and checksum", inspect_archive, ("CI portable archive",))
    report.call("CI portable executable smoke", lambda: smoke_portable_archive(archive, target, tag), ("CI archive and checksum",))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--github", action="store_true", help="GitHub installed Rust stable in an earlier action")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--checks-only", action="store_true")
    modes.add_argument("--build-only", action="store_true")
    modes.add_argument("--smoke-only", action="store_true")
    parser.add_argument("--target", help="native target (defaults to this machine)")
    args = parser.parse_args()
    # The text file with the errors of every failed step (GitHub sets its own folder and name).
    os.environ.setdefault("ASTROT_CI_REPORT_DIR", str(ROOT / "target" / "ci-report"))
    report = Report("AstroT CI")
    ci_defaults()
    host_details()
    report.call("Cargo.lock readable", lambda: sha256(ROOT / "Cargo.lock"))
    try:
        target = args.target or native_target()
    except ValueError as exc:
        report.record("Supported host", "FAIL", str(exc))
        return report.finish()
    report.call("Windows CRT configuration", lambda: check_windows_crt_environment(target))
    toolchain(report, args.github, target)
    if not args.build_only and not args.smoke_only:
        checks(report)
    if args.build_only or not (args.checks_only or args.smoke_only):
        compile_release(report, target)
    if args.smoke_only or (not (args.checks_only or args.build_only) and machine()[0] == "linux"):
        packaging_smoke(report, target, have_data=not args.smoke_only)
    elif not (args.checks_only or args.build_only or args.smoke_only):
        print("Linux packaging smoke is run by GitHub on Linux, not on this host.", flush=True)
    return report.finish()


if __name__ == "__main__":
    sys.exit(main())
