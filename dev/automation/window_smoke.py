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

"""Opens the real window of AstroT and, through its control channel, one image of every kind.

    python dev/automation/window_smoke.py target/debug/astrot target/debug/astrot-cli

On Linux without a desktop it runs under `xvfb-run -a`, with the software OpenGL of Mesa.
"""

from __future__ import annotations

import json
import os
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

FORMATS = {
    "fit": "save",
    "xisf": "savexisf",
    "tif": "savetif",
    "png": "savepng",
    "jpg": "savejpg",
    "jxl": "savejxl",
    "bmp": "savebmp",
    "ppm": "savepnm",
}
START_SECONDS = 90


class Channel:
    """One connection of the control channel: a request a line, an answer a line."""

    def __init__(self, port: int, token: str) -> None:
        self.token = token
        self.stream = socket.create_connection(("127.0.0.1", port), timeout=120).makefile("rwb")

    def call(self, method: str, **params):
        line = json.dumps({"id": 1, "token": self.token, "method": method, "params": params})
        self.stream.write(line.encode() + b"\n")
        self.stream.flush()
        answer = json.loads(self.stream.readline())
        if not answer.get("ok"):
            raise RuntimeError(f"{method}: {answer.get('error')}")
        return answer.get("result")


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def connect(app: subprocess.Popen, port: int, token_file: Path) -> Channel:
    end = time.monotonic() + START_SECONDS
    while time.monotonic() < end:
        if app.poll() is not None:
            raise RuntimeError(f"AstroT ended at its start with code {app.returncode}")
        if token_file.is_file() and (token := token_file.read_text(encoding="utf-8").strip()):
            return Channel(port, token)
        time.sleep(0.2)
    raise RuntimeError(f"no window after {START_SECONDS} s")


def main() -> int:
    app_path, cli_path = (str(Path(p).resolve()) for p in sys.argv[1:3])
    with tempfile.TemporaryDirectory(prefix="astrot window ", ignore_cleanup_errors=True) as folder:
        work = Path(folder)
        token_file = work / "token"
        env = dict(os.environ, ASTROT_CONFIG=str(work / "config"), ASTROT_CONTROL_TOKEN_FILE=str(token_file))
        lines = ["new 160 120 3", "nozero 16000", f'cd "{work.as_posix()}"']
        lines += [f"{command} image" for command in FORMATS.values()]
        subprocess.run([cli_path, "exec", *lines], check=True, env=env)
        port = free_port()
        app = subprocess.Popen([app_path, "--control", str(port)], env=env)
        try:
            channel = connect(app, port, token_file)
            channel.call("ui.frames", n=5)
            for extension in FORMATS:
                channel.call("doc.open", path=str(work / f"image.{extension}"))
            channel.call("ui.frames", n=5)
            documents = channel.call("doc.list")
            documents = documents.get("docs", documents) if isinstance(documents, dict) else documents
            if len(documents) != len(FORMATS):
                raise RuntimeError(f"{len(documents)} images open, not {len(FORMATS)}")
            picture = work / "window.png"
            shot = channel.call("ui.screenshot", path=str(picture))
            if not picture.is_file() or shot["width"] < 300:
                raise RuntimeError(f"no picture of the window: {shot}")
            print(f"window open, {len(documents)} images shown, picture {shot['width']}x{shot['height']}")
        finally:
            app.kill()
            app.wait()
    return 0


if __name__ == "__main__":
    sys.exit(main())
