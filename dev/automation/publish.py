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

"""Fail-closed GitHub publication of the six native artifacts from one CI commit."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

from build_release import expected_files
from common import ROOT, TARGETS, sha256, workspace_version


# The file the update window of AstroT reads to verify a downloaded package (`<sha256>  <name>`).
CHECKSUMS = "SHA256SUMS.txt"
# How many times the publication is tried, and the wait between two attempts.
ATTEMPTS = 3
RETRY_WAIT = 60


def write_checksums(folder: Path, packages: list[Path]) -> Path:
    """One SHA256SUMS.txt for the packages of every target, published beside them."""
    path = folder / CHECKSUMS
    with open(path, "w", encoding="ascii", newline="\n") as out:
        for package in sorted(packages, key=lambda p: p.name):
            out.write(f"{sha256(package)}  {package.name}\n")
    return path


def changelog_notes(version: str, text: str | None = None) -> str:
    """The notes of a release: the lines of its `## vX.Y.Z` section of CHANGELOG.md, and nothing else."""
    if text is None:
        text = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    lines = text.replace("\r\n", "\n").split("\n")
    heading = f"## v{version}"
    try:
        start = next(i for i, line in enumerate(lines) if line.strip() == heading) + 1
    except StopIteration:
        raise ValueError(f"CHANGELOG.md has no {heading} section; write the notes of the release first") from None
    end = next((i for i in range(start, len(lines)) if lines[i].startswith("## ")), len(lines))
    notes = "\n".join(lines[start:end]).strip()
    if not notes:
        raise ValueError(f"the {heading} section of CHANGELOG.md is empty; write the notes of the release first")
    return notes


def release_body(version: str, text: str | None = None) -> str:
    """The text of a release page: a link to every package, then the notes. GitHub shows only the
    first ten files of a release, in alphabetical order, and hides the others behind a button."""
    base = f"https://github.com/Ft2801/AstroT/releases/download/v{version}/AstroT-{version}"
    rows = (
        ("Windows", "windows-x86_64.msi", "Setup", "windows-x86_64-portable.zip", "Portable"),
        ("Windows on ARM", "windows-arm64.msi", "Setup", "windows-arm64-portable.zip", "Portable"),
        ("macOS, Apple Silicon", "macos-arm64.dmg", "Disk image", "macos-arm64-portable.zip", "Portable"),
        ("macOS, Intel", "macos-x86_64.dmg", "Disk image", "macos-x86_64-portable.zip", "Portable"),
        ("Linux", "x86_64.AppImage", "AppImage", "linux-x86_64.deb", "Debian and Ubuntu"),
        ("Linux on ARM", "aarch64.AppImage", "AppImage", "linux-arm64.deb", "Debian and Ubuntu"),
    )
    table = "\n".join(f"| {name} | [{a}]({base}-{first}) | [{b}]({base}-{second}) |" for name, first, a, second, b in rows)
    return (
        f"### Downloads\n\n| System | | |\n| --- | --- | --- |\n{table}\n\n"
        "The setup of Windows and the disk image of macOS download the components of the AI tools the first time a tool needs them; the other packages hold everything.\n\n"
        f"### What's new\n\n{changelog_notes(version, text)}"
    )


def verify_local_assets(folder: Path, version: str) -> list[Path]:
    """Require every expected target, each exact per-target manifest and matching digests."""
    packages: list[Path] = []
    seen: set[str] = set()
    for target in sorted(TARGETS.values()):
        expected = expected_files(version, target)
        manifest = folder / f"release-{target}.SHA256SUMS.txt"
        if not manifest.is_file():
            raise ValueError(f"missing manifest for {target}")
        listed: dict[str, str] = {}
        for line in manifest.read_text(encoding="ascii").splitlines():
            match = re.fullmatch(r"([a-f0-9]{64})  ([A-Za-z0-9_.+-]+)", line)
            if not match or match.group(2) in listed:
                raise ValueError(f"invalid or duplicated checksum entry in {manifest.name}")
            listed[match.group(2)] = match.group(1)
        if set(listed) != set(expected):
            raise ValueError(f"wrong or incomplete package list for {target}: {sorted(listed)}")
        for name in expected:
            if name in seen:
                raise ValueError(f"duplicate package name across targets: {name}")
            path = folder / name
            if not path.is_file() or path.is_symlink() or path.stat().st_size == 0:
                raise ValueError(f"missing, empty or unsafe package: {name}")
            if sha256(path) != listed[name]:
                raise ValueError(f"checksum mismatch for {name}")
            seen.add(name)
            packages.append(path)
    if len(packages) != 12:
        raise ValueError(f"expected 12 packages, found {len(packages)}")
    return sorted(packages)


class GitHub:
    def __init__(self, repo: str, token: str, api: str):
        if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repo):
            raise ValueError("invalid GitHub repository")
        if not token:
            raise ValueError("GH_TOKEN is required")
        self.repo = repo
        self.prefix = f"/repos/{repo}"
        self.token = token
        self.api = api.rstrip("/")
        if not self.api.startswith("https://"):
            raise ValueError("the GitHub API must use HTTPS")

    def request(self, method: str, path: str, data: dict | None = None, missing_ok: bool = False):
        body = json.dumps(data).encode("utf-8") if data is not None else None
        req = urllib.request.Request(
            self.api + self.prefix + path,
            data=body,
            method=method,
            headers={
                "Accept": "application/vnd.github+json",
                "Authorization": f"Bearer {self.token}",
                "Content-Type": "application/json",
                "User-Agent": "astrot-release-automation",
                "X-GitHub-Api-Version": "2022-11-28",
            },
        )
        try:
            with urllib.request.urlopen(req, timeout=120) as response:
                payload = response.read()
                return json.loads(payload) if payload else None
        except urllib.error.HTTPError as exc:
            if exc.code == 404 and missing_ok:
                return None
            message = exc.read(2048).decode("utf-8", "replace")
            raise RuntimeError(f"GitHub {method} {path} failed (HTTP {exc.code}): {message}") from exc

    def pages(self, path: str) -> list:
        all_items = []
        for page in range(1, 101):
            separator = "&" if "?" in path else "?"
            batch = self.request("GET", f"{path}{separator}per_page=100&page={page}")
            if not isinstance(batch, list):
                raise ValueError(f"unexpected GitHub list response for {path}")
            all_items.extend(batch)
            if len(batch) < 100:
                return all_items
        raise ValueError(f"too many GitHub pages for {path}")

    def tag_commit(self, tag: str, missing_ok: bool = False) -> str | None:
        ref = self.request("GET", "/git/ref/tags/" + urllib.parse.quote(tag, safe=""), missing_ok=missing_ok)
        if ref is None:
            return None
        obj = ref["object"]
        for _ in range(6):
            if obj["type"] == "commit":
                return obj["sha"]
            if obj["type"] != "tag":
                raise ValueError(f"tag {tag} does not point to a commit")
            obj = self.request("GET", "/git/tags/" + obj["sha"])["object"]
        raise ValueError(f"tag {tag} has too many nested tag objects")

    def set_tag(self, tag: str, commit: str) -> None:
        existing = self.tag_commit(tag, missing_ok=True)
        if existing is None:
            self.request("POST", "/git/refs", {"ref": "refs/tags/" + tag, "sha": commit})
        elif existing != commit:
            self.request("PATCH", "/git/refs/tags/" + urllib.parse.quote(tag, safe=""), {"sha": commit, "force": True})
        if self.tag_commit(tag) != commit:
            raise ValueError("the published tag does not point to the exact CI commit")

    def current_main(self) -> str:
        data = self.request("GET", "/git/ref/heads/main")
        if data["object"]["type"] != "commit":
            raise ValueError("main does not point to a commit")
        return data["object"]["sha"]

    def compare(self, base: str, head: str) -> str:
        return self.request("GET", f"/compare/{base}...{head}")["status"]

    def assert_not_stale(self, commit: str, tag: str) -> None:
        # A force-push may remove the tested commit from main while the packages are building.
        if self.compare(commit, self.current_main()) not in {"ahead", "identical"}:
            raise ValueError("the tested commit is no longer in main; publication refused")
        latest = self.request("GET", "/releases/latest", missing_ok=True)
        # The release of the same version is the one being replaced: a rewritten history (an
        # amended release commit) leaves it on a commit main no longer has, and that is expected.
        if latest and latest.get("tag_name") != tag:
            latest_commit = self.tag_commit(latest["tag_name"])
            if self.compare(commit, latest_commit) not in {"behind", "identical"}:
                raise ValueError("a newer or divergent release is already published; stale publication refused")

    def release_for_tag(self, tag: str, notes: str = ""):
        matches = []
        for item in self.pages("/releases"):
            name = item.get("tag_name", "")
            if name == tag:
                matches.append(item)
            elif (
                item.get("draft") is True
                and item.get("name") == tag
                and (not name or isinstance(name, str) and name.startswith("untagged-"))
            ):
                # GitHub can expose a newly created draft as untagged-*. Resume only a draft
                # that this automation clearly created (its text is the notes of this version);
                # never take over an ambiguous draft.
                if not notes or str(item.get("body") or "").strip() != notes.strip():
                    raise ValueError(f"ambiguous untagged draft named {tag}; inspect it before publishing")
                matches.append(item)
        if len(matches) > 1:
            raise ValueError(f"more than one release uses {tag}")
        return matches[0] if matches else None

    def checked_upload_url(self, release_id: int, template: str) -> str:
        """Validate the release-specific endpoint before sending credentials or deleting assets."""
        if type(release_id) is not int or release_id <= 0 or not isinstance(template, str):
            raise ValueError("invalid release ID or upload URL")
        if not template.endswith("{?name,label}"):
            raise ValueError("unexpected release upload URL template")
        base = template[: -len("{?name,label}")]
        parts = urllib.parse.urlsplit(base)
        api = urllib.parse.urlsplit(self.api)
        if api.hostname == "api.github.com" and not api.path.rstrip("/"):
            expected_host = "uploads.github.com"
            expected_path = f"/repos/{self.repo}/releases/{release_id}/assets"
        else:
            # GitHub Enterprise Server uses the same host with /api/uploads rather than /api/v3.
            expected_host = api.netloc
            root = api.path.rstrip("/")
            if root.endswith("/v3"):
                root = root[:-3]
            expected_path = f"{root}/uploads/repos/{self.repo}/releases/{release_id}/assets"
        if (
            parts.scheme != "https"
            or parts.netloc != expected_host
            or parts.path != expected_path
            or parts.query
            or parts.fragment
        ):
            raise ValueError("untrusted or mismatched release upload URL")
        return base

    def upload(self, release_id: int, template: str, assets: list[Path]) -> None:
        base = self.checked_upload_url(release_id, template)
        env = os.environ.copy()
        env.pop("GH_DEBUG", None)  # Avoid verbose HTTP traces during uploads.
        env["GH_TOKEN"] = self.token
        if urllib.parse.urlsplit(self.api).hostname != "api.github.com":
            env["GH_ENTERPRISE_TOKEN"] = self.token
        failed = []
        for path in assets:
            print(f"Uploading {path.name}", flush=True)
            try:
                # Address the draft by ID and upload raw bytes to its documented endpoint.
                # Unlike gh release upload <tag>, this cannot depend on finding an untagged
                # draft by tag. A file input is streamed and credentials stay in the environment.
                url = base + "?" + urllib.parse.urlencode({"name": path.name})
                command = [
                    "gh",
                    "api",
                    "--method",
                    "POST",
                    "--header",
                    "Content-Type: application/octet-stream",
                    "--header",
                    "X-GitHub-Api-Version: 2022-11-28",
                    "--input",
                    str(path),
                    "--silent",
                    url,
                ]
                result = subprocess.run(command, cwd=ROOT, env=env, timeout=900)
                if result.returncode:
                    failed.append(path.name)
            except (OSError, subprocess.SubprocessError) as exc:
                print(f"Upload error for {path.name}: {exc}", file=sys.stderr, flush=True)
                failed.append(path.name)
        if failed:
            raise RuntimeError("asset uploads failed: " + ", ".join(failed))

    def verify_remote(self, release_id: int, assets: list[Path]) -> None:
        remote = self.pages(f"/releases/{release_id}/assets")
        found = {item.get("name"): item for item in remote}
        wanted = {p.name for p in assets}
        if len(found) != len(remote) or set(found) != wanted:
            raise ValueError("uploaded GitHub release assets do not match the exact expected set")
        for path in assets:
            item = found[path.name]
            if item.get("state") != "uploaded" or item.get("size") != path.stat().st_size:
                raise ValueError(f"uploaded asset is incomplete: {path.name}")
            digest = item.get("digest")
            if digest != "sha256:" + sha256(path):
                raise ValueError(f"GitHub asset digest is missing or mismatched: {path.name}")


def publish(api: GitHub, version: str, commit: str, ci_run: str, assets: list[Path], notes: str | None = None) -> None:
    packages = [a for a in assets if a.name != CHECKSUMS]
    if len(packages) != 12 or len(assets) != 13:
        raise ValueError(f"publication requires all 12 packages and {CHECKSUMS}")
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("CI commit must be a complete lowercase 40-character SHA")
    if not re.fullmatch(r"[0-9]+", ci_run):
        raise ValueError("CI workflow run ID is invalid")
    tag = "v" + version
    body = release_body(version) if notes is None else notes
    api.request("GET", "")  # Distinguish an inaccessible private repository from a missing tag.
    api.assert_not_stale(commit, tag)
    release = api.release_for_tag(tag, body)
    if release and release.get("immutable"):
        raise ValueError("this release is immutable; replacing its assets or moving its tag is not allowed")
    if release:
        # A release of the same version is replaced: the old one is deleted (the tag stays and is
        # moved below), so no one has to remove it by hand before the run can publish.
        print(f"Deleting the existing release {tag} to replace it.", flush=True)
        api.request("DELETE", f"/releases/{release['id']}")
        if api.release_for_tag(tag, body) is not None:
            raise ValueError(f"the existing release {tag} could not be deleted")
    staged = api.request(
        "POST",
        "/releases",
        {"tag_name": tag, "target_commitish": commit, "draft": True, "prerelease": False, "name": tag, "body": body},
    )
    release_id = staged.get("id")
    if staged.get("draft") is not True or not isinstance(release_id, int):
        raise ValueError("GitHub did not confirm the expected draft; refusing to move the tag or delete assets")
    upload_url = staged.get("upload_url", "")
    api.checked_upload_url(release_id, upload_url)
    print(f"Release {tag} is a draft during replacement; a failed run leaves it unpublished.", flush=True)
    api.set_tag(tag, commit)
    errors = []
    for asset in api.pages(f"/releases/{release_id}/assets"):
        try:
            api.request("DELETE", f"/releases/assets/{asset['id']}")
        except (RuntimeError, OSError, ValueError) as exc:
            errors.append(str(exc))
    if errors:
        raise RuntimeError("could not remove every old asset: " + "; ".join(errors))
    api.upload(release_id, upload_url, assets)
    api.verify_remote(release_id, assets)
    api.assert_not_stale(commit, tag)
    if api.tag_commit(tag) != commit:
        raise ValueError("tag changed during upload; publication refused")
    result = api.request(
        "PATCH",
        f"/releases/{release_id}",
        {
            "tag_name": tag,
            "target_commitish": commit,
            "draft": False,
            "prerelease": False,
            "make_latest": "true",
            "name": tag,
            "body": body,
        },
    )
    if result.get("draft") is not False or result.get("prerelease") is not False:
        raise ValueError("GitHub did not confirm the full release was published")
    if api.tag_commit(tag) != commit:
        raise ValueError("tag changed during publication")
    api.verify_remote(release_id, assets)
    print(f"Published {tag} for exact CI commit {commit} with {len(assets)} verified assets.", flush=True)
    if result.get("immutable"):
        print(
            "WARNING: GitHub made this release immutable; a later replacement of this version will be blocked.",
            flush=True,
        )


def main() -> int:
    try:
        commit = os.environ.get("ASTROT_RELEASE_SHA", "")
        checkout = subprocess.run(
            ["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True, check=True
        ).stdout.strip()
        if checkout != commit:
            raise ValueError("checked-out commit differs from the CI commit")
        version = workspace_version()
        packages = verify_local_assets(ROOT / "dist", version)
        assets = packages + [write_checksums(ROOT / "dist", packages)]
        notes = changelog_notes(version)
        api = GitHub(
            os.environ.get("GITHUB_REPOSITORY", ""),
            os.environ.get("GH_TOKEN", ""),
            os.environ.get("GITHUB_API_URL", "https://api.github.com"),
        )
        # The services of GitHub fail now and then at this last step: the whole publication is
        # tried again (it starts from a clean draft each time) before the run gives up.
        for attempt in range(1, ATTEMPTS + 1):
            try:
                publish(api, version, commit, os.environ.get("ASTROT_CI_RUN_ID", ""), assets, notes)
                break
            except (OSError, RuntimeError) as exc:
                if attempt == ATTEMPTS:
                    raise
                print(
                    f"Publication attempt {attempt} failed: {exc}. Trying again in {RETRY_WAIT} s.",
                    file=sys.stderr,
                    flush=True,
                )
                time.sleep(RETRY_WAIT)
        summary = os.environ.get("GITHUB_STEP_SUMMARY")
        if summary:
            with open(summary, "a", encoding="utf-8") as out:
                out.write(f"\n## Published release\n\n- Tag: v{version}\n- CI commit: `{commit}`\n- Packages: 6\n")
        return 0
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError, KeyError) as exc:
        print(
            f"Publication failed: {exc}. If replacement had begun, inspect the draft and rerun the workflow.",
            file=sys.stderr,
            flush=True,
        )
        return 1


if __name__ == "__main__":
    sys.exit(main())
