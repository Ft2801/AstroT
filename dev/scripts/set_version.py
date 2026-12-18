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
"""Set the version of AstroT in its one source and in every document that quotes it.

The version lives in `[workspace.package]` of the root `Cargo.toml`: every crate inherits it,
the binaries embed it with `env!("CARGO_PKG_VERSION")`, `packaging/scripts/make_assets.py`
renders it into the installers and the automation reads it with `workspace_version()`.  The
documents, however, quote the version in example command lines and in the list of the produced
packages; this script rewrites those occurrences so a release bump is one command, not a hunt.

    python3 dev/scripts/set_version.py 1.1.0            # write the new version everywhere
    python3 dev/scripts/set_version.py 1.1.0 --dry-run  # show what would change
    python3 dev/scripts/set_version.py --check          # fail if a document quotes another version

The occurrences of a version that are *not* the version of the suite are left alone: the model
versions of the AI networks in `docs/models.md`, `ATTRIBUTION.md` and the Rust sources, the
fixtures of the tests and the `1.0` of specifications and of semantic-versioning examples.

Exit codes: 0 on success, 1 when `--check` finds a mismatch or an input is invalid.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# Where the version of the suite is written, and how to recognise it:
#
#   * `Cargo.toml`: the one source, `version = "x.y.z"` inside `[workspace.package]`.
#   * The Markdown documents: every `AstroT_Setup_<version>`, `AstroT-<version>-macos`,
#     `AstroT-<version>-<arch>.AppImage`, `astrot_<version>_<arch>.deb` and the example
#     `... <version> <triple>` command lines of the packaging scripts.
#
# A file is only rewritten when it actually quotes the version, so adding a document here is safe.
CARGO = "Cargo.toml"
DOCUMENTS = (
    "BUILDING.md",
    "packaging/README.md",
    "CHANGELOG.md",
    "docs/architecture.md",
    "dev/automation/README.md",
    "README.md",
)

# The package names the release produces, with the version as the second group.
PACKAGE_PATTERNS = (
    re.compile(r"(AstroT_Setup_)(\d+\.\d+\.\d+)()"),                   # AstroT_Setup_1.0.0.msi
    re.compile(r"(AstroT-)(\d+\.\d+\.\d+)(-macos-)"),                  # AstroT-1.0.0-macos-arm64.dmg
    re.compile(r"(AstroT-)(\d+\.\d+\.\d+)(-[A-Za-z0-9_]+\.AppImage)"), # AstroT-1.0.0-x86_64.AppImage
    re.compile(r"(astrot_)(\d+\.\d+\.\d+)(_[A-Za-z0-9]+\.deb)"),       # astrot_1.0.0_amd64.deb
)
# The example command lines of the packaging scripts (`package_macos.sh 1.0.0 aarch64-apple-darwin`).
COMMAND_PATTERN = re.compile(
    r"((?:package_linux\.sh|package_macos\.sh|build_installer\.bat)\s+)(\d+\.\d+\.\d+)(\s+[A-Za-z0-9_:-]+)"
)
# The workspace version of the root manifest: the one `version = "x.y.z"` of `[workspace.package]`.
WORKSPACE_PATTERN = re.compile(r'(?m)(^\[workspace\.package\][\s\S]*?^version\s*=\s*")(\d+\.\d+\.\d+)(")')
SEMVER = re.compile(r"^(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)$")


def current_version(root: Path = ROOT) -> str:
    text = (root / CARGO).read_text(encoding="utf-8")
    match = WORKSPACE_PATTERN.search(text)
    if not match:
        raise SystemExit("error: [workspace.package] version is not in Cargo.toml")
    return match.group(2)


def rewrite_document(text: str, old: str, new: str) -> tuple[str, int]:
    """Replace the quoted version of the suite in one document; return the text and the count."""
    changes = 0

    def swap(match: re.Match[str]) -> str:
        nonlocal changes
        if match.group(2) == old:
            changes += 1
            return match.group(1) + new + match.group(3)
        return match.group(0)

    for pattern in PACKAGE_PATTERNS:
        text = pattern.sub(swap, text)

    def swap_command(match: re.Match[str]) -> str:
        nonlocal changes
        if match.group(2) == old:
            changes += 1
            return match.group(1) + new + match.group(3)
        return match.group(0)

    text = COMMAND_PATTERN.sub(swap_command, text)
    return text, changes


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("version", nargs="?", help="the new version of the suite, X.Y.Z")
    parser.add_argument("--check", action="store_true", help="verify that every document quotes the current version")
    parser.add_argument("--dry-run", action="store_true", help="show the changes without writing them")
    args = parser.parse_args(argv)

    old = current_version()
    if args.check:
        if args.version and args.version != old:
            parser.error("--check does not take a version")
        stale: list[str] = []
        for name in DOCUMENTS:
            path = ROOT / name
            if not path.is_file():
                continue
            # A quoted version that is neither the current one nor a foreign one the patterns
            # never see (model versions) is a stale document.
            text = path.read_text(encoding="utf-8")
            for pattern in (*PACKAGE_PATTERNS, COMMAND_PATTERN):
                for match in pattern.finditer(text):
                    if match.group(2) != old:
                        stale.append(f"{name}: {match.group(0)}")
        if stale:
            print(f"error: {len(stale)} document occurrence(s) do not quote {old}:", file=sys.stderr)
            for line in stale:
                print(f"  {line}", file=sys.stderr)
            return 1
        print(f"Every document quotes {old}.")
        return 0

    if not args.version:
        parser.error("a version is required (or --check)")
    if not SEMVER.fullmatch(args.version):
        parser.error("the version must be a stable numeric X.Y.Z")
    major, minor, build = (int(part) for part in args.version.split("."))
    if major > 255 or minor > 255 or build > 65535:
        parser.error("Windows installer versions allow major and minor up to 255 and build up to 65535")
    new = args.version

    if new != old:
        cargo = ROOT / CARGO
        text = cargo.read_text(encoding="utf-8")
        updated, count = WORKSPACE_PATTERN.subn(lambda m: m.group(1) + new + m.group(3), text, count=1)
        if count != 1:
            raise SystemExit("error: the workspace version is not a single line of Cargo.toml")
        if not args.dry_run:
            cargo.write_text(updated, encoding="utf-8", newline="\n")
            # The lock carries the versions of the workspace members: `cargo` regenerates it.
            print(f"{CARGO}: {old} -> {new} (run `cargo update -w` to refresh Cargo.lock)")

    total = 0
    for name in DOCUMENTS:
        path = ROOT / name
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        updated, changes = rewrite_document(text, old, new)
        if changes and not args.dry_run:
            path.write_text(updated, encoding="utf-8", newline="\n")
        if changes:
            print(f"{name}: {changes} occurrence(s) {old} -> {new}")
        total += changes
    print(f"{total} document occurrence(s) and 1 manifest {'would change' if args.dry_run else 'updated'}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
