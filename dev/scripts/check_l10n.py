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

"""Fail when a string the interface translates has no row in a translation table.

The interface calls `self.tr("...")` and `l10n::tr(Lang::X, "...")`; the translations live in the
catalogue of the reference application (`l10n_tables.rs`, generated) and in the table this suite
adds (`l10n_extra.rs`, `l10n_manual.rs`). A string that is in neither is an English label in the middle of an Italian
window, which is exactly the defect the interface must not have.

    python3 dev/scripts/check_l10n.py [--verbose]

Exit status 0 when every translated string exists in all five languages, 1 otherwise. The command
switches (a string that begins with `-`) and the separators are not labels and are skipped; a
string is compared case-insensitively, like `l10n::tr` does at run time.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
UI = ROOT / "crates" / "astrot-ui" / "src"
TABLES = [UI / "l10n_tables.rs", UI / "l10n_extra.rs", UI / "l10n_manual.rs", UI / "l10n_ui.rs"]

CALL = re.compile(r'\btr\(\s*(?:Lang::\w+\s*,\s*)?"((?:[^"\\]|\\.)*)"\s*\)')


def table_keys_of(path: Path) -> set[str]:
    """The first string of every `("key", "it", "es", "fr", "de")` row.

    A row may be written on one line or on five, because the generator wraps the long ones: the
    scanner walks the characters instead of matching a line, so both shapes are read.
    """
    text = path.read_text(encoding="utf-8")
    keys: set[str] = set()
    i, n = 0, len(text)
    while i < n:
        if text[i] != "(":
            i += 1
            continue
        j, strings, ok = i + 1, [], True
        while j < n:
            while j < n and text[j] in " \t\r\n,":
                j += 1
            if j < n and text[j] == '"':
                j += 1
                buf = []
                while j < n and text[j] != '"':
                    if text[j] == "\\":
                        buf.append(text[j : j + 2])
                        j += 2
                    else:
                        buf.append(text[j])
                        j += 1
                j += 1
                strings.append("".join(buf))
            elif j < n and text[j] == ")":
                if len(strings) == 5 and strings[0]:
                    keys.add(strings[0].lower())
                j += 1
                break
            else:
                ok = False
                break
        i = j if ok else i + 1
    return keys


def table_keys() -> set[str]:
    keys: set[str] = set()
    for path in TABLES:
        keys.update(table_keys_of(path))
    return keys


def used_strings() -> set[str]:
    used: set[str] = set()
    for path in UI.rglob("*.rs"):
        if path.name in {"l10n.rs", "l10n_tables.rs", "l10n_extra.rs", "l10n_ui.rs", "l10n_manual.rs"}:
            continue
        for match in CALL.finditer(path.read_text(encoding="utf-8")):
            text = match.group(1).replace('\\"', '"')
            used.add(text)
    return used


def main(argv: list[str]) -> int:
    verbose = "--verbose" in argv
    keys = table_keys()
    used = used_strings()
    # A command switch is not a label; a lone separator is not a label either.
    labels = {s for s in used if s and not s.startswith("-") and s.strip() and s.strip() not in {",", ":", "."}}
    missing = sorted(s for s in labels if s.lower() not in keys)
    print(f"{len(used)} translated strings, {len(labels)} labels, {len(keys)} table rows, {len(missing)} missing")
    for s in missing:
        print(f"  missing: {s}")
    if verbose and not missing:
        for s in sorted(labels):
            print(f"  ok: {s}")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
