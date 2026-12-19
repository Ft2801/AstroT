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

"""End-to-end test of AstroT's actual X11 image clipboard path.

Requirements: a built target/debug/astrot, xvfb-run, xclip, and Python 3.
Run from any directory with:
    xvfb-run -a python3 dev/scripts/clipboard_e2e.py

The test opens a real AstroT eframe window on Xvfb, requests both the PNG snapshot
and clipboard action through AstroT's authenticated UI control channel, reads the
image/png selection back from the X11 clipboard, decodes both PNGs, and compares
all RGBA pixels. No clipboard-success claim is inferred from egui's queued command.
"""

from __future__ import annotations

import json
import os
import pathlib
import socket
import struct
import subprocess
import tempfile
import time
import zlib


ROOT = pathlib.Path(__file__).resolve().parents[2]
APP = ROOT / "target" / "debug" / "astrot"


def decode_rgba_png(path: pathlib.Path) -> tuple[int, int, bytes]:
    """Decode non-interlaced 8-bit RGBA PNGs, including all five PNG row filters."""
    content = path.read_bytes()
    if content[:8] != b"\x89PNG\r\n\x1a\n":
        raise AssertionError(f"{path}: clipboard/snapshot data is not a PNG")

    offset = 8
    width = height = bit_depth = color_type = interlace = None
    compressed = bytearray()
    while offset < len(content):
        if offset + 12 > len(content):
            raise AssertionError(f"{path}: truncated PNG chunk")
        length = struct.unpack_from(">I", content, offset)[0]
        tag = content[offset + 4 : offset + 8]
        start = offset + 8
        end = start + length
        if end + 4 > len(content):
            raise AssertionError(f"{path}: truncated {tag!r} chunk")
        chunk = content[start:end]
        if tag == b"IHDR":
            width, height, bit_depth, color_type, _compression, _filter, interlace = struct.unpack(">IIBBBBB", chunk)
        elif tag == b"IDAT":
            compressed.extend(chunk)
        elif tag == b"IEND":
            break
        offset = end + 4

    if width is None or height is None:
        raise AssertionError(f"{path}: missing PNG IHDR")
    if bit_depth != 8 or color_type != 6 or interlace != 0:
        raise AssertionError(
            f"{path}: expected non-interlaced 8-bit RGBA PNG, got bit_depth={bit_depth}, color_type={color_type}, interlace={interlace}"
        )

    row_bytes = width * 4
    raw = zlib.decompress(compressed)
    if len(raw) != height * (row_bytes + 1):
        raise AssertionError(f"{path}: decompressed PNG has an unexpected length")
    pixels = bytearray(height * row_bytes)
    src = 0
    for y in range(height):
        filter_type = raw[src]
        src += 1
        row_start = y * row_bytes
        row = pixels[row_start : row_start + row_bytes]
        previous = pixels[row_start - row_bytes : row_start] if y else bytearray(row_bytes)
        for x in range(row_bytes):
            value = raw[src + x]
            left = row[x - 4] if x >= 4 else 0
            above = previous[x]
            upper_left = previous[x - 4] if x >= 4 else 0
            if filter_type == 1:
                value += left
            elif filter_type == 2:
                value += above
            elif filter_type == 3:
                value += (left + above) // 2
            elif filter_type == 4:
                p = left + above - upper_left
                pa = abs(p - left)
                pb = abs(p - above)
                pc = abs(p - upper_left)
                predictor = left if pa <= pb and pa <= pc else above if pb <= pc else upper_left
                value += predictor
            elif filter_type != 0:
                raise AssertionError(f"{path}: unknown PNG filter {filter_type}")
            row[x] = value & 0xFF
        pixels[row_start : row_start + row_bytes] = row
        src += row_bytes
    return width, height, bytes(pixels)


def request(port: int, token: str, method: str, params: dict) -> dict:
    payload = json.dumps({"id": 1, "token": token, "method": method, "params": params}).encode() + b"\n"
    with socket.create_connection(("127.0.0.1", port), timeout=3) as connection:
        connection.sendall(payload)
        connection.shutdown(socket.SHUT_WR)
        response = bytearray()
        while not response.endswith(b"\n"):
            part = connection.recv(65536)
            if not part:
                break
            response.extend(part)
    result = json.loads(response)
    if not result.get("ok"):
        raise AssertionError(f"AstroT control request {method!r} failed: {result}")
    return result.get("result", {})


def main() -> None:
    if not APP.is_file():
        raise SystemExit(f"missing {APP}; build the desktop app first with `cargo build -p astrot-app`")
    for tool in ("xclip",):
        if subprocess.run(["sh", "-c", f"command -v {tool} >/dev/null"], check=False).returncode:
            raise SystemExit(f"missing {tool}; install it and run this test under xvfb-run")

    with tempfile.TemporaryDirectory(prefix="astrot-clipboard-e2e-") as temp_name:
        temp = pathlib.Path(temp_name)
        token_file = temp / "control.token"
        port_probe = socket.socket()
        port_probe.bind(("127.0.0.1", 0))
        port = port_probe.getsockname()[1]
        port_probe.close()

        env = os.environ.copy()
        env["ASTROT_CONTROL_TOKEN_FILE"] = str(token_file)
        env.pop("WAYLAND_DISPLAY", None)
        env["WINIT_UNIX_BACKEND"] = "x11"
        app_log = (temp / "astrot.log").open("wb")
        process = subprocess.Popen(
            [str(APP), "--control", str(port)], cwd=temp, env=env, stdout=app_log, stderr=app_log
        )
        try:
            deadline = time.monotonic() + 60
            while time.monotonic() < deadline and not token_file.exists() and process.poll() is None:
                time.sleep(0.05)
            if not token_file.exists():
                app_log.flush()
                details = (temp / "astrot.log").read_text(errors="replace")
                raise AssertionError(
                    f"AstroT did not start the desktop control channel (exit={process.poll()}):\n{details}"
                )
            token = token_file.read_text()

            request(port, token, "doc.synthetic", {"width": 96, "height": 64, "channels": 3, "seed": 7})
            request(port, token, "ui.menu.invoke", {"path": "View/Save Display Snapshot (PNG)"})
            deadline = time.monotonic() + 20
            snapshots: list[pathlib.Path] = []
            while time.monotonic() < deadline:
                snapshots = list(temp.glob("AstroT-Snapshot-*.png"))
                if snapshots:
                    break
                time.sleep(0.05)
            if not snapshots:
                raise AssertionError("the desktop Snapshot action did not create its PNG")
            expected = decode_rgba_png(snapshots[0])

            request(port, token, "ui.menu.invoke", {"path": "View/Copy Display Snapshot to Clipboard"})
            deadline = time.monotonic() + 20
            targets: list[str] = []
            while time.monotonic() < deadline:
                try:
                    query = subprocess.run(
                        ["xclip", "-selection", "clipboard", "-o", "-t", "TARGETS"],
                        check=False,
                        capture_output=True,
                        timeout=3,
                    )
                    targets = query.stdout.decode("utf-8", "replace").split()
                except subprocess.TimeoutExpired:
                    pass
                if "image/png" in targets:
                    break
                if process.poll() is not None:
                    raise AssertionError("AstroT exited before publishing the clipboard image")
                time.sleep(0.1)
            if "image/png" not in targets:
                raise AssertionError(f"the desktop clipboard did not advertise image/png; targets={targets!r}")

            copied_path = temp / "clipboard.png"
            with copied_path.open("wb") as copied_file:
                readback = subprocess.run(
                    ["xclip", "-selection", "clipboard", "-o", "-t", "image/png"],
                    stdout=copied_file,
                    stderr=subprocess.PIPE,
                    check=False,
                    timeout=20,
                )
            if readback.returncode:
                raise AssertionError(
                    f"failed to read image/png back from X11 clipboard: {readback.stderr.decode(errors='replace')}"
                )
            actual = decode_rgba_png(copied_path)
            if actual != expected:
                raise AssertionError(
                    f"clipboard differs from saved Snapshot: saved={expected[0]}x{expected[1]}, "
                    f"clipboard={actual[0]}x{actual[1]}, RGBA pixel buffers match={actual[2] == expected[2]}"
                )
            print(
                f"PASS: X11 clipboard image/png round-trip is pixel-identical to Snapshot ({actual[0]}x{actual[1]} RGBA)"
            )
        finally:
            process.terminate()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
            app_log.close()


if __name__ == "__main__":
    main()
