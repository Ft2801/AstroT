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

"""Writes the licence texts of every Rust crate linked into the programs in one file.

    python packaging/scripts/crate_licenses.py OUTPUT [TRIPLE...]

The crates are the ones `cargo metadata --locked` resolves for the targets (every target when none
is given), without the crates of the workspace and those only used by the tests; the texts come
from their sources in the registry of cargo. Equal texts are written once, with the crates they
belong to."""

from __future__ import annotations

import collections
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
NAMES = ("license", "licence", "copying", "copyright", "notice", "unlicense", "patents")
SKIP = {"tests", "test", "examples", "benches"}


def linked(triples: list[str]) -> list[dict]:
    """The packages the programs are built from, by name and version."""
    command = ["cargo", "metadata", "--locked", "--format-version", "1"]
    for triple in triples:
        command += ["--filter-platform", triple]
    data = json.loads(subprocess.run(command, cwd=ROOT, check=True, capture_output=True, encoding="utf-8").stdout)
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    seen: set[str] = set()
    todo = list(data["workspace_members"])
    while todo:
        package = todo.pop()
        if package in seen:
            continue
        seen.add(package)
        for dep in nodes[package]["deps"]:
            if any(kind["kind"] != "dev" for kind in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    members = set(data["workspace_members"])
    found = [p for p in data["packages"] if p["id"] in seen and p["id"] not in members]
    return sorted(found, key=lambda p: (p["name"], p["version"]))


def texts(folder: Path) -> list[tuple[str, str]]:
    """The licence files of a crate, and of the sources it ships in folders of its own."""
    out = []
    for path in sorted(folder.rglob("*")):
        inside = path.relative_to(folder)
        if not path.is_file() or not path.name.lower().startswith(NAMES) or SKIP & set(inside.parts):
            continue
        if path.suffix.lower() not in {"", ".txt", ".md", ".html", ".rst"} and "license" not in path.suffix.lower():
            if path.suffix.lower() in {".rs", ".py", ".c", ".h", ".json", ".toml", ".js", ".sh"}:
                continue
        text = path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
        if text:
            out.append((inside.as_posix(), text))
    return out


def main() -> None:
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    crates = linked(sys.argv[2:])
    groups: dict[str, list[str]] = collections.OrderedDict()
    listed = []
    for crate in crates:
        label = f"{crate['name']} {crate['version']}"
        found = texts(Path(crate["manifest_path"]).parent)
        by = ", ".join(crate["authors"])
        licence = crate["license"] or "see the text"
        listed.append(f"{label}: {licence}" + (f" ({by})" if by else "") + ("" if found else " [no text in the crate]"))
        for name, text in found:
            groups.setdefault(text, []).append(f"{label} ({name})")
    rule = "=" * 80
    parts = ["Rust crates linked into AstroT, with the licence each one declares.", "\n".join(listed)]
    parts += [f"{rule}\n" + "\n".join(owners) + f"\n{rule}\n\n{text}" for text, owners in groups.items()]
    # The crates that ship no text are covered by the standard ones.
    ported = ROOT / "docs/licenses/ported"
    for name in ("MIT.txt", "BSD-3-CLAUSE.txt", "APACHE-2.0.txt"):
        text = (ported / name).read_text(encoding="utf-8")
        start = {"MIT.txt": "Permission is hereby", "BSD-3-CLAUSE.txt": "Redistribution and use"}.get(name, "")
        parts.append(f"{rule}\nStandard text: {name[:-4]}\n{rule}\n\n{text[text.index(start) :].strip()}")
    out = Path(sys.argv[1])
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n\n".join(parts) + "\n", encoding="utf-8", newline="\n")
    print(f"{out}: {len(crates)} crates, {len(groups)} texts, {sum('[no text' in l for l in listed)} without a text")


if __name__ == "__main__":
    main()
