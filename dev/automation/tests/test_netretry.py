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

"""The repeated attempts of the network operations; nothing is downloaded and nothing waits."""

from __future__ import annotations

import contextlib
import io
import sys
import unittest
import urllib.error
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts"))
import netretry  # noqa: E402


def answer(code: int) -> urllib.error.HTTPError:
    return urllib.error.HTTPError("https://example.org/file", code, "answer", {}, None)


class RetryTests(unittest.TestCase):
    def setUp(self):
        sleep = patch("netretry.time.sleep")
        self.sleep = sleep.start()
        self.addCleanup(sleep.stop)
        quiet = contextlib.redirect_stdout(io.StringIO())
        quiet.__enter__()
        self.addCleanup(quiet.__exit__, None, None, None)
        netretry.waited = 0

    def attempts(self, outcomes: list):
        calls = []

        def operation():
            calls.append(1)
            outcome = outcomes[len(calls) - 1]
            if isinstance(outcome, BaseException):
                raise outcome
            return outcome

        try:
            return netretry.with_retries("file", operation), len(calls)
        except Exception as exc:
            return exc, len(calls)

    def test_a_busy_server_is_asked_again(self):
        busy = [answer(503), ConnectionResetError(), netretry.Damaged("cut short"), "bytes"]
        self.assertEqual(self.attempts(busy), ("bytes", 4))
        self.assertEqual([c.args[0] for c in self.sleep.call_args_list], [5, 20, 60])

    def test_a_missing_file_fails_at_once(self):
        result, calls = self.attempts([answer(404), "bytes"])
        self.assertEqual((result.code, calls), (404, 1))

    def test_the_last_failure_is_reported(self):
        result, calls = self.attempts([answer(503)] * 9)
        self.assertEqual((result.code, calls), (503, 5))

    def test_a_server_that_is_down_is_not_waited_for_at_every_file(self):
        for _ in range(9):
            self.attempts([answer(503)] * 9)
        self.assertLessEqual(sum(c.args[0] for c in self.sleep.call_args_list), netretry.BUDGET)

    def test_a_command_returns_its_own_failure(self):
        self.assertEqual(netretry.main([sys.executable, "-c", "raise SystemExit(3)"]), 3)
        self.assertEqual(netretry.main([sys.executable, "-c", "pass"]), 0)


if __name__ == "__main__":
    unittest.main()
