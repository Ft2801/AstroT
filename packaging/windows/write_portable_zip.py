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
"""Write a portable ZIP with forward-slash names, including hidden files.

Unlike Windows PowerShell 5.1's Compress-Archive, Python's zipfile writes the
same portable names on every host. The archive is prepared next to the output
and replaced only on success. No external compressor or package is needed.
"""
from __future__ import annotations

import argparse
import os
import tempfile
import zipfile
from pathlib import Path

MAX_MEMBERS = 100_000
MAX_FILE_SIZE = 4 * 1024**3
MAX_TOTAL_SIZE = 8 * 1024**3


def create_portable_zip(stage: Path, output: Path) -> None:
    if stage.is_symlink() or not stage.is_dir():
        raise ValueError("the staged package must be an ordinary directory")
    root = stage.resolve()
    if output.is_symlink():
        raise ValueError("the archive path must not be a symlink")
    dest = output.resolve()
    if dest.is_relative_to(root):
        raise ValueError("the archive must be outside the staged package")
    dest.parent.mkdir(parents=True, exist_ok=True)
    members = sorted(root.rglob("*"))
    if not members or len(members) > MAX_MEMBERS:
        raise ValueError("the staged package is empty or has too many members")
    names: set[str] = set()
    total = 0
    for item in members:
        junction = getattr(item, "is_junction", lambda: False)()
        if item.is_symlink() or junction or not item.resolve().is_relative_to(root):
            raise ValueError(f"unsupported link in staged package: {item}")
        if not (item.is_file() or item.is_dir()):
            raise ValueError(f"unsupported staged package member: {item}")
        name = item.relative_to(root).as_posix()
        if not name or "\\" in name or ":" in name or any(part in {"", ".", ".."} for part in name.split("/")):
            raise ValueError(f"unsafe staged package member: {name}")
        key = name.casefold()  # Windows cannot distinguish differently cased names.
        if key in names:
            raise ValueError(f"duplicate staged package member: {name}")
        names.add(key)
        if item.is_file():
            size = item.stat().st_size
            if size > MAX_FILE_SIZE:
                raise ValueError(f"staged package member is too large: {name}")
            total += size
            if total > MAX_TOTAL_SIZE:
                raise ValueError("staged package is too large")

    fd, temporary = tempfile.mkstemp(prefix=dest.name + ".", suffix=".part", dir=dest.parent)
    os.close(fd)
    partial = Path(temporary)
    try:
        with zipfile.ZipFile(partial, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6, allowZip64=True, strict_timestamps=False) as archive:
            for item in members:
                archive.write(item, item.relative_to(root).as_posix())
        with zipfile.ZipFile(partial) as archive:
            if len(archive.infolist()) != len(members) or any("\\" in member.filename for member in archive.infolist()):
                raise ValueError("the created ZIP has invalid member names")
        partial.replace(dest)
    finally:
        partial.unlink(missing_ok=True)
    print(f"wrote {dest}", flush=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("stage", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    create_portable_zip(args.stage, args.output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
