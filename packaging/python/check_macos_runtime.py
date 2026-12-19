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
"""Check the actual Mach-O slices of a bundled Python for its macOS minimum.

This is a static check, not proof that the runtime works on the oldest supported
macOS. Native execution on that macOS version is still necessary.
"""

from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path
from typing import BinaryIO

THIN_MAGIC = {
    b"\xce\xfa\xed\xfe": ("<", False),
    b"\xcf\xfa\xed\xfe": ("<", True),
    b"\xfe\xed\xfa\xce": (">", False),
    b"\xfe\xed\xfa\xcf": (">", True),
}
FAT_MAGIC = {
    b"\xca\xfe\xba\xbe": (">", False),
    b"\xbe\xba\xfe\xca": ("<", False),
    b"\xca\xfe\xba\xbf": (">", True),
    b"\xbf\xba\xfe\xca": ("<", True),
}
CPU = {"x86_64": 0x01000007, "arm64": 0x0100000C}
CPU_BASE_SUBTYPE = {"x86_64": 3, "arm64": 0}
LC_VERSION_MIN_MACOSX = 0x24
LC_BUILD_VERSION = 0x32
PLATFORM_MACOS = 1


def packed_version(value: int) -> tuple[int, int, int]:
    return (value >> 16, (value >> 8) & 255, value & 255)


def read_at(source: BinaryIO, offset: int, length: int, limit: int) -> bytes:
    if offset < 0 or length < 0 or offset > limit or length > limit - offset:
        raise ValueError("Mach-O structure lies outside the file")
    source.seek(offset)
    data = source.read(length)
    if len(data) != length:
        raise ValueError("truncated Mach-O structure")
    return data


def thin_minimum(
    source: BinaryIO, start: int, size: int, expected_cpu: int, expected_subtype: int, total: int
) -> tuple[int, int, int]:
    if start < 0 or size < 28 or start + size > total:
        raise ValueError("invalid Mach-O slice bounds")
    magic = read_at(source, start, 4, total)
    if magic not in THIN_MAGIC:
        raise ValueError("fat archive contains a non-Mach-O slice")
    endian, is64 = THIN_MAGIC[magic]
    header_size = 32 if is64 else 28
    header = read_at(source, start, header_size, start + size)
    cpu, subtype = struct.unpack_from(endian + "II", header, 4)
    if cpu != expected_cpu or (subtype & 0x00FFFFFF) != expected_subtype:
        raise ValueError("Mach-O slice does not have the requested baseline architecture")
    ncmds, sizeofcmds = struct.unpack_from(endian + "II", header, 16)
    if ncmds > 65536 or sizeofcmds > 64 * 1024 * 1024:
        raise ValueError("unreasonable Mach-O load-command table")
    commands = read_at(source, start + header_size, sizeofcmds, start + size)
    cursor = 0
    versions = []
    for _ in range(ncmds):
        if cursor + 8 > len(commands):
            raise ValueError("truncated Mach-O load command")
        cmd, cmdsize = struct.unpack_from(endian + "II", commands, cursor)
        if cmdsize < 8 or cursor + cmdsize > len(commands):
            raise ValueError("invalid Mach-O load-command length")
        if cmd == LC_BUILD_VERSION:
            if cmdsize < 24:
                raise ValueError("invalid LC_BUILD_VERSION")
            platform, minimum = struct.unpack_from(endian + "II", commands, cursor + 8)
            if platform != PLATFORM_MACOS:
                raise ValueError("Mach-O slice targets a different Apple platform")
            versions.append(packed_version(minimum))
        elif cmd == LC_VERSION_MIN_MACOSX:
            if cmdsize < 16:
                raise ValueError("invalid LC_VERSION_MIN_MACOSX")
            versions.append(packed_version(struct.unpack_from(endian + "I", commands, cursor + 8)[0]))
        cursor += cmdsize
    if not versions:
        raise ValueError("Mach-O slice has no macOS minimum-version command")
    return max(versions)


def file_minimum(path: Path, arch: str) -> tuple[int, int, int] | None:
    """Return the target slice's minimum, or None if the file is not Mach-O."""
    total = path.stat().st_size
    if total < 4:
        return None
    with path.open("rb") as source:
        magic = read_at(source, 0, 4, total)
        want, subtype = CPU[arch], CPU_BASE_SUBTYPE[arch]
        if magic in THIN_MAGIC:
            return thin_minimum(source, 0, total, want, subtype, total)
        if magic not in FAT_MAGIC:
            return None
        endian, is64 = FAT_MAGIC[magic]
        count = struct.unpack(endian + "I", read_at(source, 4, 4, total))[0]
        if not 1 <= count <= 128:
            raise ValueError("invalid number of Mach-O slices")
        entry_size = 32 if is64 else 20
        entries = read_at(source, 8, count * entry_size, total)
        matching = []
        for index in range(count):
            offset = index * entry_size
            cpu, kind = struct.unpack_from(endian + "II", entries, offset)
            if cpu != want or (kind & 0x00FFFFFF) != subtype:
                continue
            if is64:
                start, size = struct.unpack_from(endian + "QQ", entries, offset + 8)
            else:
                start, size = struct.unpack_from(endian + "II", entries, offset + 8)
            matching.append(thin_minimum(source, start, size, want, subtype, total))
        if len(matching) != 1:
            raise ValueError("fat Mach-O lacks exactly one requested baseline-architecture slice")
        return matching[0]


def verify_runtime(root: Path, arch: str, maximum: tuple[int, int, int]) -> int:
    root = root.resolve()
    if arch not in CPU or not root.is_dir():
        raise ValueError("an existing runtime directory and supported architecture are required")
    checked = 0
    problems = []
    for path in root.rglob("*"):
        if path.is_symlink():
            if not path.resolve().is_relative_to(root):
                problems.append(f"{path.relative_to(root)}: link escapes the runtime")
            continue
        if not path.is_file():
            continue
        try:
            minimum = file_minimum(path, arch)
            if minimum is None:
                continue
            checked += 1
            if minimum > maximum:
                problems.append(f"{path.relative_to(root)}: macOS {'.'.join(map(str, minimum))}")
        except (OSError, ValueError, struct.error) as exc:
            problems.append(f"{path.relative_to(root)}: {exc}")
    if not checked:
        problems.append("no target Mach-O files found")
    if problems:
        shown = "\n".join(problems[:50])
        extra = f"\n... and {len(problems) - 50} more" if len(problems) > 50 else ""
        raise ValueError(f"macOS runtime compatibility check failed:\n{shown}{extra}")
    print(f"Checked {checked} Mach-O files for {arch}, minimum at most macOS {'.'.join(map(str, maximum))}")
    return checked


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("runtime", type=Path)
    parser.add_argument("--arch", choices=sorted(CPU), required=True)
    parser.add_argument("--max-minimum", default="14.0")
    args = parser.parse_args()
    try:
        parts = tuple(int(x) for x in args.max_minimum.split("."))
        if not 1 <= len(parts) <= 3 or any(x < 0 or x > 255 for x in parts):
            raise ValueError("invalid macOS version")
        maximum = (parts + (0, 0, 0))[:3]
        verify_runtime(args.runtime, args.arch, maximum)
    except (OSError, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
