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
"""Exercise the real CI CLI with fake toolchain commands and forced failures."""

from __future__ import annotations

import os
import platform
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


@unittest.skipIf(os.name == "nt", "POSIX command stubs")
class CliGateTests(unittest.TestCase):
    def test_failing_build_cannot_produce_a_green_gate(self):
        with tempfile.TemporaryDirectory(prefix="astrot-fake-rust-") as tmp:
            home = Path(tmp)
            bindir = home / ".cargo/bin"
            bindir.mkdir(parents=True)
            system = {"Linux": "unknown-linux-gnu", "Darwin": "apple-darwin"}[platform.system()]
            arch = {"arm64": "aarch64", "amd64": "x86_64"}.get(platform.machine().lower(), platform.machine().lower())
            (bindir / "rustc").write_text(
                f"#!/bin/sh\necho 'fake rustc'\necho 'host: {arch}-{system}'\n", encoding="utf-8"
            )
            (bindir / "cargo").write_text(
                "#!/bin/sh\nif [ \"$2\" = build ]; then exit 23; fi\necho 'fake cargo'\n", encoding="utf-8"
            )
            for name in ("rustc", "cargo"):
                (bindir / name).chmod(0o755)
            env = dict(os.environ, HOME=str(home), PATH=str(bindir) + os.pathsep + os.environ.get("PATH", ""))
            env.pop("GITHUB_STEP_SUMMARY", None)
            # Keep the real CLI and fake Rust executables, but intercept the independent
            # runtime step: this offline gate test must never download or alter deps/.
            launcher = """
import os, runpy, subprocess, sys
real_run = subprocess.run
real_popen = subprocess.Popen
def isolated_run(command, *args, **kwargs):
    # `ci.py` runs the runtime step with the absolute interpreter of this test
    # (`sys.executable packaging/python/setup_python.py`): match the script by name,
    # not by its argument index, or the test downloads the runtime.
    if any(os.path.basename(str(part)) == 'setup_python.py' for part in command):
        print('Simulated native Python runtime (offline test)', flush=True)
        return subprocess.CompletedProcess(command, 0)
    return real_run(command, *args, **kwargs)
class IsolatedPopen(real_popen):
    # `common.Report.run` starts the steps with Popen, not run: the runtime step has to be
    # intercepted there as well.
    def __init__(self, command, *args, **kwargs):
        if any(os.path.basename(str(part)) == 'setup_python.py' for part in command):
            print('Simulated native Python runtime (offline test)', flush=True)
            command = [sys.executable, '-c', 'pass']
        super().__init__(command, *args, **kwargs)
subprocess.Popen = IsolatedPopen
subprocess.run = isolated_run
sys.path.insert(0, 'dev/automation')
sys.argv = ['dev/automation/ci.py', '--github', '--build-only']
runpy.run_path(sys.argv[0], run_name='__main__')
"""
            result = subprocess.run(
                [sys.executable, "-B", "-c", launcher], cwd=ROOT, env=env, text=True, capture_output=True
            )
            self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn("[FAIL] CI release binaries", result.stdout)
            self.assertIn("[SKIP] CI release CLI smoke", result.stdout)
            self.assertIn("[PASS] CI native Python runtime", result.stdout)


if __name__ == "__main__":
    unittest.main()
