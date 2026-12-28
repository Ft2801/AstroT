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

"""Network operations that are tried again when the network fails.

A server that is busy, a connection that drops or a name that does not resolve for a moment must not
fail a whole run of the CI or of the release: the operation waits and is tried again, each time a
little longer. An answer that would not change (a missing file, a forbidden one) fails at once.

    python scripts/netretry.py COMMAND [ARGUMENT ...]    run a command, again while it fails

The scripts that download import `with_retries`. Only the Python standard library is used.
"""

from __future__ import annotations

import http.client
import shutil
import subprocess
import sys
import time
import urllib.error

# The seconds waited before each new attempt: five attempts in all, over about four minutes.
WAITS = (5, 20, 60, 150)
# The seconds one run can wait in all: a server that is down for good is not waited for at every file.
BUDGET = 600
# The HTTP answers of a server that is busy or restarting.
PASSING = {408, 425, 429, 500, 502, 503, 504, 520, 521, 522, 523, 524}


class Damaged(ValueError):
    """A download that is not the file it should be: cut short, or the page of a proxy."""


def passing(exc: BaseException) -> bool:
    """Whether the same operation can succeed a little later."""
    if isinstance(exc, urllib.error.HTTPError):
        return exc.code in PASSING
    return isinstance(
        exc,
        (
            Damaged,
            urllib.error.URLError,
            http.client.HTTPException,
            ConnectionError,
            TimeoutError,
            subprocess.CalledProcessError,
            subprocess.TimeoutExpired,
        ),
    )


waited = 0


def with_retries(what: str, operation):
    """The result of `operation`, called again after a wait while the network fails."""
    global waited
    for wait in WAITS:
        try:
            return operation()
        except Exception as exc:
            if not passing(exc) or waited + wait > BUDGET:
                raise
            waited += wait
            print(f"{what}: {exc}. Trying again in {wait} s.", flush=True)
            time.sleep(wait)
    return operation()


def main(argv: list[str]) -> int:
    if not argv:
        print(__doc__)
        return 2
    # npm is a script on Windows: its full name is needed to start it
    command = [shutil.which(argv[0]) or argv[0], *argv[1:]]
    try:
        with_retries(argv[0], lambda: subprocess.run(command, check=True))
    except subprocess.CalledProcessError as exc:
        return exc.returncode or 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
