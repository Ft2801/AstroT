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
# Prominent Notice of Modification and Original Copyright
# -----------------------------------------------------------------------------
# This file is an original work of AstroT: no code of another suite is
# incorporated in it.
# -----------------------------------------------------------------------------

"""Minimal client for the control channel (JSON lines over TCP, token protected).

Usage:
  python3 scripts/control.py --port 7777 METHOD [JSON_PARAMS]
  python3 scripts/control.py --port 7777 --tour tour.jsonl     # one request per line

The token is read from $ASTROT_CONTROL_TOKEN_FILE or ~/.cache/astrot/control-PORT.token
(written by `astrot --control PORT`). Prints one JSON response per request; exits non-zero
on the first failed request.
"""
import argparse, json, os, socket, sys, time
from pathlib import Path


def token_for(port: int) -> str:
    p = os.environ.get("ASTROT_CONTROL_TOKEN_FILE") or str(Path.home() / ".cache" / "astrot" / f"control-{port}.token")
    return Path(p).read_text().strip()


class Client:
    def __init__(self, port: int, timeout: float = 300.0):
        self.token = token_for(port)
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=timeout)
        self.file = self.sock.makefile("rw", encoding="utf-8")
        self.next_id = 1

    def call(self, method: str, params=None):
        req = {"id": self.next_id, "token": self.token, "method": method, "params": params or {}}
        self.next_id += 1
        self.file.write(json.dumps(req) + "\n")
        self.file.flush()
        line = self.file.readline()
        if not line:
            raise RuntimeError("connection closed")
        return json.loads(line)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=7777)
    ap.add_argument("--tour")
    ap.add_argument("--wait", type=float, default=20.0, help="seconds to wait for the token file")
    ap.add_argument("method", nargs="?")
    ap.add_argument("params", nargs="?")
    a = ap.parse_args()
    deadline = time.time() + a.wait
    while True:
        try:
            c = Client(a.port)
            break
        except (OSError, FileNotFoundError):
            if time.time() > deadline:
                sys.exit(f"no control channel on port {a.port}")
            time.sleep(0.5)
    reqs = []
    if a.tour:
        for line in Path(a.tour).read_text().splitlines():
            line = line.strip()
            if line and not line.startswith(("#", "//")):
                r = json.loads(line)
                reqs.append((r["method"], r.get("params", {})))
    elif a.method:
        reqs.append((a.method, json.loads(a.params) if a.params else {}))
    for method, params in reqs:
        resp = c.call(method, params)
        text = json.dumps(resp)
        print(text if len(text) < 600 else text[:600] + "...")
        if not resp.get("ok"):
            sys.exit(1)


if __name__ == "__main__":
    main()
