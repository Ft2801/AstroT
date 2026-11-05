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

"""Turn the two documents the installers show into plain text.

Inno Setup accepts `.txt` or `.rtf` for the licence page and for the page before the
installation, and neither of them renders Markdown: this script writes the licence verbatim and
the changelog with the Markdown markers removed, in `packaging/generated/`, from the documents of
the repository root, so the pages of the Windows installer can never show a stale copy.

    python3 packaging/scripts/make_text_assets.py
"""

from __future__ import annotations

import html
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GENERATED = ROOT / "packaging" / "generated"

# The HTML comment at the top of the Markdown documents carries the licence header of the
# source file; the reader of an installer does not need it twice, the setup shows the licence.
HTML_COMMENT = re.compile(r"<!--.*?-->", re.S)


def to_plain_text(markdown: str) -> str:
    text = HTML_COMMENT.sub("", markdown)
    text = re.sub(r"^#{1,6}\s*", "", text, flags=re.M)
    text = text.replace("**", "").replace("`", "")
    text = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", r"\1 (\2)", text)
    text = re.sub(r"^[-*]\s+", "  - ", text, flags=re.M)
    text = re.sub(r"^>\s?", "", text, flags=re.M)
    # Character references such as `&copy;` render in Markdown but not on a plain text page.
    text = html.unescape(text)
    text = text.replace("\u2014", "-").replace("\u2013", "-").replace("\u2019", "'")
    text = re.sub(r"[ \t]+$", "", text, flags=re.M)
    text = re.sub(r"\n{3,}", "\n\n", text)
    return text.strip() + "\n"


def write_plain(source: Path, target: Path) -> None:
    # Inno Setup reads a text page without a byte order mark in the ANSI code page of the system,
    # which garbles every character outside ASCII (the copyright sign, accented names); the BOM
    # makes it read UTF-8.
    target.write_text(to_plain_text(source.read_text(encoding="utf-8")), encoding="utf-8-sig")
    print(f"{target.relative_to(ROOT)}  ({len(target.read_text(encoding='utf-8-sig').splitlines())} lines)")


def main() -> int:
    GENERATED.mkdir(parents=True, exist_ok=True)
    write_plain(ROOT / "LICENSE", GENERATED / "LICENSE.txt")
    write_plain(ROOT / "CHANGELOG.md", GENERATED / "CHANGELOG.txt")
    for name in ("NOTICE", "ATTRIBUTION.md", "LICENSE-THIRD-PARTY.md"):
        source = ROOT / name
        if source.exists():
            write_plain(source, GENERATED / f"{source.stem}.txt")
    return 0


if __name__ == "__main__":
    sys.exit(main())
