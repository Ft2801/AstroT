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
# This file is an original work of AstroT.
# -----------------------------------------------------------------------------

"""Local pre-commit CI and the exact same per-runner commands on GitHub Actions."""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys

from common import (
    ROOT,
    Report,
    ci_defaults,
    check_windows_crt_environment,
    host_details,
    machine,
    native_target,
    prepare_data,
    require_native_target,
    sha256,
    toolchain,
)


def check_prettier_version() -> None:
    exe = os.environ.get("PRETTIER") or ("prettier.cmd" if machine()[0] == "windows" else "prettier")
    result = subprocess.run([exe, "--version"], cwd=ROOT, text=True, capture_output=True, check=True).stdout.strip()
    if result != "3.10.3":
        raise ValueError(f"Prettier 3.10.3 required, found {result}")
    print(f"Prettier {result}", flush=True)


def checks(report: Report) -> None:
    prepare_data(report, network_optional=True)
    xtask = ["cargo", "+stable", "run", "--locked", "-p", "xtask", "--"]
    report.run(
        "Automation unit tests", [sys.executable, "-m", "unittest", "discover", "-s", "dev/automation/tests", "-v"]
    )
    report.call("Prettier pinned version", check_prettier_version)
    report.run("Prettier", xtask + ["pretty"])
    report.run("Translations", [sys.executable, "dev/scripts/check_l10n.py"])
    report.run("rustfmt", ["cargo", "+stable", "fmt", "--all", "--", "--check"])
    for name in ("style", "layers", "assets", "headers"):
        report.run(f"xtask {name}", xtask + [name])
    prereqs = ("Rust compiler host", "Windows CRT configuration")
    report.run(
        "Clippy strict",
        [
            "cargo",
            "+stable",
            "clippy",
            "--locked",
            "--workspace",
            "--all-targets",
            "--keep-going",
            "--",
            "-D",
            "warnings",
        ],
        prereqs,
    )
    report.run(
        "All workspace tests",
        ["cargo", "+stable", "test", "--locked", "--workspace", "--no-fail-fast"],
        prereqs + ("Verified data from data.lock",),
    )
    report.run(
        "Development binaries",
        ["cargo", "+stable", "build", "--locked", "--keep-going", "-p", "astrot-cli", "-p", "astrot-app"],
        prereqs,
    )
    if sys.platform == "linux" and shutil.which("xvfb-run"):
        binaries = [str(ROOT / "target/debug" / name) for name in ("astrot", "astrot-cli")]
        report.run(
            "Window on X11 with software OpenGL",
            ["xvfb-run", "-a", "-s", "-screen 0 1600x1000x24", sys.executable, "dev/automation/window_smoke.py", *binaries],
            ("Development binaries",),
            dict(os.environ, LIBGL_ALWAYS_SOFTWARE="1"),
        )


def compile_release(report: Report, target: str) -> None:
    report.call("Native target", lambda: require_native_target(target))
    report.run(
        "CI release binaries",
        [
            "cargo",
            "+stable",
            "build",
            "--release",
            "--locked",
            "--keep-going",
            "-p",
            "astrot-app",
            "-p",
            "astrot-cli",
            "--target",
            target,
        ],
        ("Native target", "Rust compiler host", "Windows CRT configuration"),
    )
    exe = ROOT / "target" / target / "release" / ("astrot-cli.exe" if machine()[0] == "windows" else "astrot-cli")
    report.run("CI release CLI smoke", [str(exe), "--version"], ("CI release binaries",))
    # Exercise the exact bundled interpreter and bridge dependencies on each native machine.
    python_args = [sys.executable, "packaging/python/setup_python.py"]
    if machine()[0] == "windows":
        python_args += ["--target", target.split("-")[0]]
    report.run("CI native Python runtime", python_args, ("Native target",))


def target_tests(report: Report, target: str) -> None:
    """The whole test suite on a target the full checks do not run on (ARM Linux and Windows,
    Intel macOS): with it every release target is tested in CI, and the release only builds."""
    prepare_data(report, network_optional=True)
    report.run(
        "Target workspace tests",
        ["cargo", "+stable", "test", "--locked", "--workspace", "--no-fail-fast", "--target", target],
        ("Native target", "Rust compiler host", "Windows CRT configuration", "Verified data from data.lock"),
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--github", action="store_true", help="GitHub installed Rust stable in an earlier action")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--checks-only", action="store_true")
    modes.add_argument("--build-only", action="store_true")
    parser.add_argument("--target", help="native target (defaults to this machine)")
    parser.add_argument(
        "--tests", action="store_true", help="with --build-only: run the whole test suite on this target too"
    )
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
    if not args.build_only:
        checks(report)
    if args.build_only or not args.checks_only:
        compile_release(report, target)
    if args.build_only and args.tests:
        target_tests(report, target)
    return report.finish()


if __name__ == "__main__":
    sys.exit(main())
