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
# This file is derived from or incorporates code from TStar
# (https://github.com/Ft2801/TStar), a Professional Astrophotography
# Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
# under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
# -----------------------------------------------------------------------------

"""Fetch the pinned data artefacts listed in data.lock and verify their SHA-256.

Usage:
  python3 scripts/fetch_data.py [--dest DIR] [--only NAME] [--pin]

* --dest  defaults to $ASTROT_DATA_DIR, else ~/.cache/astrot-data. Fetched and verified data
          are included in distribution packages.
* --pin   records the SHA-256 of artefacts whose hash is "-" in data.lock (first fetch only).
          A recorded hash is never overwritten: a mismatch is an error to investigate.

The layout is that of data/: the annotation catalogues at the top level, the spectral
database as spcc-database/, the object and filter lists under celestial/, and pgc.csv built from
VizieR VII/237.
Only the Python standard library is used.
"""
from __future__ import annotations

import argparse, hashlib, io, math, os, posixpath, shutil, subprocess, sys, tempfile, tarfile, time, urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LOCK = ROOT / "data.lock"
UPSTREAM = Path.home() / ".cache" / "upstream"


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def sha256_file(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def tree_hash(d: Path) -> str:
    files = (p for p in d.rglob("*") if p.is_file() and ".git" not in p.relative_to(d).parts)
    # Sort the same case-sensitive POSIX strings on every OS; Windows Path ordering folds case.
    paths = sorted(files, key=lambda p: p.relative_to(d).as_posix())
    lines = [f"{sha256_file(p)}  {p.relative_to(d).as_posix()}" for p in paths]
    return sha256_bytes(("\n".join(lines) + "\n").encode())


def network_timeout() -> float:
    """Bound stalled connections and Git fetches, while allowing slower local networks."""
    timeout = float(os.environ.get("ASTROT_DATA_TIMEOUT_SECONDS", "180"))
    if not math.isfinite(timeout) or not 1 <= timeout <= 3600:
        raise ValueError("ASTROT_DATA_TIMEOUT_SECONDS must be between 1 and 3600")
    return timeout


def http_get(url: str, timeout: float | None = None) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": "astrot-fetch-data/1"})
    with urllib.request.urlopen(req, timeout=network_timeout() if timeout is None else timeout) as r:
        return r.read()


VIZIER_CDS = "https://vizier.cds.unistra.fr/"
# The VizieR mirrors that serve the same ASU queries, tried in this order when CDS cannot answer.
VIZIER_MIRRORS = ("https://vizier.cfa.harvard.edu/", "https://vizier.idia.ac.za/")


def fetch_vizier(url: str, want: str = "-", rounds: int = 2, pause: float = 20.0) -> bytes:
    """Use the VizieR mirrors only if the pinned CDS endpoint cannot be reached.

    Every server is tried in turn, and the whole list again after a pause, because a busy server
    answers with a temporary error (404 during a CDS outage, 504 from an overloaded mirror) or
    with a cut-short table. Returns the converted catalogue: the first one whose digest is the
    data.lock pin, else the last one received, which the caller then reports as a mismatch.
    """
    if not url.startswith(VIZIER_CDS):
        return vizier_to_siril_csv(http_get(url))
    path = url[len(VIZIER_CDS) :]
    hosts = (VIZIER_CDS,) + VIZIER_MIRRORS
    last: Exception | None = None
    got: bytes | None = None
    for attempt in range(rounds):
        if attempt:
            time.sleep(pause)
        for host in hosts:
            try:
                data = vizier_to_siril_csv(http_get(host + path))
            except (OSError, TimeoutError) as exc:
                last = exc
                print(f"warning: VizieR at {host} unavailable ({exc})", flush=True)
                continue
            if want == "-" or sha256_bytes(data) == want:
                return data
            got = data
            print(f"warning: VizieR at {host} sent a different table, trying the next server", flush=True)
    if got is not None:
        return got
    assert last is not None
    raise last


def read_lock():
    rows = []
    for line in LOCK.read_text().splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        cols = line.split("\t")
        if len(cols) != 7:
            sys.exit(f"data.lock: expected 7 tab-separated columns, got {len(cols)}: {line}")
        rows.append(dict(zip(["name", "kind", "source", "rev", "sha256", "dest", "licence"], cols)))
    return rows


def write_pin(name: str, digest: str):
    out = []
    for line in LOCK.read_text().splitlines():
        cols = line.split("\t")
        if not line.startswith("#") and len(cols) == 7 and cols[0] == name and cols[4] == "-":
            cols[4] = digest
            line = "\t".join(cols)
        out.append(line)
    LOCK.write_text("\n".join(out) + "\n")


def local_upstream_file(row) -> bytes | None:
    """Use the already fetched upstream tree when it is at the pinned commit (saves bandwidth)."""
    for name, marker in (("pipeline", "free-astro/pipeline/"), ("suite", "setiastrosuitepro/")):
        if marker in row["source"]:
            tree = UPSTREAM / name
            try:
                head = subprocess.run(["git", "-C", str(tree), "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
            except OSError:
                return None
            if head != row["rev"]:
                return None
            rel = row["source"].split("{rev}/", 1)[1]
            p = tree / rel
            return p.read_bytes() if p.exists() else None
    return None


def fetch_gitfile(row) -> bytes:
    data = local_upstream_file(row)
    return data if data is not None else http_get(row["source"].replace("{rev}", row["rev"]))


KEEP_TREE = {"LICENSE.md"}
KEEP_DIRS = {"mono_filters", "mono_sensors", "osc_filters", "osc_sensors", "wb_refs"}


def keep_tree_path(path: str) -> bool:
    """Whether a path of the upstream tree is runtime data (the rule of `prune_tree`)."""
    parts = path.split("/")
    return (posixpath.splitext(path)[1] == ".json" and (len(parts) == 1 or parts[0] in KEEP_DIRS)) or path in KEEP_TREE


def prune_tree(dest: Path) -> None:
    """Keep the database files of a fetched tree and nothing else.

    The upstream repository also carries its contribution guides, its CI configuration and its
    maintenance scripts; only the JSON curves and the licence belong to the runtime data.
    """
    for p in sorted(dest.rglob("*"), reverse=True):
        rel = p.relative_to(dest)
        if p.is_file():
            keep = (p.suffix == ".json" and (len(rel.parts) == 1 or rel.parts[0] in KEEP_DIRS)) or rel.as_posix() in KEEP_TREE
            if not keep:
                p.unlink()
        elif p.is_dir() and p != dest and p.name not in KEEP_DIRS and not any(p.iterdir()):
            p.rmdir()


def case_safe_paths(paths: list[str]) -> dict[str, str]:
    """Map the paths of a Git tree to names that coexist on a case-insensitive filesystem.

    The SPCC loader reads every JSON curve by content, so a file name carries no meaning; the
    upstream white references `wb_refs/Star_M9iii.json` and `wb_refs/star_m9iii.json` differ only
    by case, and a macOS or Windows checkout silently loses one of them. Rename the later paths
    of each case-insensitive group deterministically, on every host, so the fetched tree and its
    digest are identical everywhere and both curves stay installed.
    """
    groups: dict[str, list[str]] = {}
    for path in paths:
        groups.setdefault(path.casefold(), []).append(path)
    used = set(groups)
    renamed: dict[str, str] = {}
    for group in groups.values():
        group.sort()
        for index, path in enumerate(group):
            if index == 0:
                renamed[path] = path
                continue
            stem, ext = posixpath.splitext(path)
            suffix = index + 1
            candidate = f"{stem}~{suffix}{ext}"
            while candidate.casefold() in used:
                suffix += 1
                candidate = f"{stem}~{suffix}{ext}"
            used.add(candidate.casefold())
            renamed[path] = candidate
    return renamed


def fetch_gittree(row, dest: Path):
    with tempfile.TemporaryDirectory() as tmp:
        t = Path(tmp) / "repo"
        t.mkdir()
        subprocess.run(["git", "-C", str(t), "init", "-q"], check=True)
        subprocess.run(["git", "-C", str(t), "remote", "add", "origin", row["source"]], check=True)
        env = dict(os.environ, GIT_TERMINAL_PROMPT="0")
        subprocess.run(["git", "-C", str(t), "fetch", "-q", "--depth", "1", "origin", row["rev"]], check=True, timeout=network_timeout(), env=env)
        # Read the pinned Git blobs, not the line endings or the case-insensitive names of the
        # host checkout: `git archive` streams every path, including ones a checkout would merge.
        archive = subprocess.run(["git", "-C", str(t), "-c", "core.autocrlf=false", "-c", "core.eol=lf", "archive", "--format=tar", row["rev"]], check=True, capture_output=True).stdout
        if dest.exists():
            shutil.rmtree(dest)
        dest.mkdir(parents=True)
        with tarfile.open(fileobj=io.BytesIO(archive), mode="r:") as tar:
            members = [member for member in tar.getmembers() if member.isfile() and keep_tree_path(member.name)]
            names = case_safe_paths([member.name for member in members])
            for member in members:
                target = dest / names[member.name]
                target.parent.mkdir(parents=True, exist_ok=True)
                source = tar.extractfile(member)
                if source is None:
                    raise OSError(f"cannot read {member.name} from the fetched Git tree")
                target.write_bytes(source.read())
        prune_tree(dest)


def vizier_to_siril_csv(tsv: bytes) -> bytes:
    """VizieR VII/237 ASU-TSV -> Pipeline annotation CSV (name,ra,dec,diameter,mag,alias).

    diameter is D25 in arcmin = 0.1 * 10**logD25 (empty when unknown), mag is empty (VII/237
    has none), alias is the first alternate name.
    """
    # The mirrors of VizieR do not guarantee the same row order for a live query. Sort the
    # converted records so the digest pins the catalogue content, not the answering server.
    rows: list[str] = []
    header = None
    for raw in tsv.decode("utf-8", "replace").splitlines():
        if not raw or raw.startswith("#"):
            continue
        cols = raw.split("\t")
        if header is None:
            header = cols
            continue
        if cols[0].startswith("---") or cols[0] == "deg":
            continue
        rec = dict(zip(header, cols))
        try:
            ra, dec, pgc = float(rec["_RAJ2000"]), float(rec["_DEJ2000"]), int(rec["PGC"])
        except (KeyError, ValueError):
            continue
        d = rec.get("logD25", "").strip()
        diam = f"{0.1 * 10 ** float(d):.2f}" if d else ""
        alias = rec.get("ANames", "").strip().split("  ")[0].replace(",", " ").strip()
        rows.append(f"PGC {pgc},{ra:.6f},{dec:.6f},{diam},,{alias}\n")
    rows.sort()
    return ("name,ra,dec,diameter,mag,alias\n" + "".join(rows)).encode()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dest", default=os.environ.get("ASTROT_DATA_DIR", str(Path.home() / ".cache" / "astrot-data")))
    ap.add_argument("--only", default=None)
    ap.add_argument("--pin", action="store_true")
    # For the checks only: a source that cannot be reached is a warning, the cached copy (if any)
    # stays in use. A wrong digest is always an error, and the release packages never pass this.
    ap.add_argument("--network-optional", action="store_true")
    a = ap.parse_args()
    dest_root = Path(a.dest)
    dest_root.mkdir(parents=True, exist_ok=True)
    bad = 0
    unreachable = 0
    for row in read_lock():
        if a.only and a.only not in row["name"]:
            continue
        try:
            dest = dest_root / row["dest"]
            dest.parent.mkdir(parents=True, exist_ok=True)
            want = row["sha256"]
            if row["kind"] == "gittree":
                if not (dest.exists() and want != "-" and tree_hash(dest) == want):
                    fetch_gittree(row, dest)
                have = tree_hash(dest)
            else:
                if dest.exists() and want != "-" and sha256_file(dest) == want:
                    print(f"ok      {row['name']:<28} {row['dest']}")
                    continue
                if row["kind"] == "gitfile":
                    data = fetch_gitfile(row)
                elif row["kind"] == "vizier":
                    data = fetch_vizier(row["source"], want)
                else:
                    raise ValueError(f"unknown kind {row['kind']}")
                have = sha256_bytes(data)
                # The pinned reference snapshot was recorded with Windows line endings; GitHub raw
                # serves LF. Accept the CRLF form only when its digest is the unchanged pin.
                if row["name"] == "pgc_bright" and want != "-" and have != want:
                    crlf = data.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
                    if sha256_bytes(crlf) == want:
                        data, have = crlf, want
                        print("verified pgc_bright after CRLF normalization")
                if want == "-" or have == want:
                    dest.write_bytes(data)
            if want == "-":
                if a.pin:
                    write_pin(row["name"], have)
                    print(f"pinned  {row['name']:<28} {row['dest']} sha256:{have[:16]}")
                else:
                    print(f"UNPINNED {row['name']:<27} {row['dest']} sha256:{have} (run with --pin)")
                    bad += 1
            elif have != want:
                print(f"MISMATCH {row['name']:<27} {row['dest']}: have {have}, data.lock pins {want}")
                bad += 1
            else:
                print(f"fetched {row['name']:<28} {row['dest']}")
        except (OSError, subprocess.SubprocessError) as exc:
            if a.network_optional:
                print(f"UNREACHABLE {row['name']:<24} {exc} (network optional: not counted as a failure)", flush=True)
                unreachable += 1
            else:
                print(f"ERROR   {row['name']:<28} {exc}", flush=True)
                bad += 1
        except ValueError as exc:
            print(f"ERROR   {row['name']:<28} {exc}", flush=True)
            bad += 1
    (dest_root / "README.txt").write_text(
        "AstroT data directory, generated by scripts/fetch_data.py from data.lock.\n"
        "Provenance and licences: ATTRIBUTION.md in the AstroT repository.\n")
    if unreachable:
        print(f"warning: {unreachable} artefact(s) could not be downloaded; the tests that need them may fail", flush=True)
    if bad:
        sys.exit(f"{bad} artefact(s) failed verification")


if __name__ == "__main__":
    main()
