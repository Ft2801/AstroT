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

"""Generate every icon and bitmap the installers use, from the logo of the application.

The icons are not hand-edited bitmaps committed once and forgotten: they are rendered from
`assets/images/logo.png` (the 1000 px master of the logo), so a change of the logo is one run of
this script away from every Windows, macOS and Linux installer. The welcome page of the MSI wizard
shows the logo and the finish page the look of the splash screen, in a band on the left of the
text the wizard draws; both carry the version of the workspace `Cargo.toml`, and the installer
build runs this script, so the pictures follow every version change. The top banner of the inner
pages is plain white.

    python3 packaging/scripts/make_assets.py

Outputs, relative to the root of the repository:

    packaging/assets/AstroT.ico                 multi-size icon for Windows (16 to 256 px)
    packaging/assets/AstroT.icns                icon bundle for macOS (16 to 1024 px)
    packaging/assets/astrot-{16..512}.png       hicolor icons for Linux
    packaging/assets/wix-banner.bmp             plain white top banner of the MSI wizard (493 x 58)
    packaging/assets/wix-dialog.bmp             welcome page of the MSI wizard, the logo (493 x 312)
    packaging/assets/wix-finish.bmp             finish page of the MSI wizard, the splash look (493 x 312)
    assets/icons/app/logo_{16..256}.png         the icons the application embeds (window, splash)

Requires Pillow (`pip install pillow`); nothing else.
"""

from __future__ import annotations

import re
import struct
import sys
from pathlib import Path

try:
    from PIL import Image, ImageDraw, ImageFont
except ImportError:
    # Reading the version (workspace_version) needs no Pillow: main() reports the missing module.
    Image = ImageDraw = ImageFont = None

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / "packaging" / "assets"
APP_ICONS = ROOT / "assets" / "icons" / "app"
SOURCE_LOGO = ROOT / "assets" / "images" / "logo.png"
if not SOURCE_LOGO.is_file():
    SOURCE_LOGO = ROOT / "assets" / "logo-svg" / "logo.png"
if not SOURCE_LOGO.is_file():
    SOURCE_LOGO = ROOT / "assets" / "logo-svg" / "Logo.png"
WHITE = (255, 255, 255)
FONT = ROOT / "assets" / "fonts" / "SpaceGrotesk-Regular.ttf"
# The pages of the wizard are 493 x 312 pixels; their title and text start at 180 px, so the
# picture keeps to a band on the left of it.
DIALOG = (493, 312)
BAND = 164


def load_logo(size: int) -> Image.Image:
    logo = Image.open(SOURCE_LOGO).convert("RGBA")
    return logo.resize((size, size), Image.Resampling.LANCZOS)


def write_ico(path: Path) -> None:
    base = load_logo(256)
    base.save(path, format="ICO", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])


def write_icns(path: Path) -> None:
    """The ICNS container is a header and a list of PNG payloads, each with its own fourcc."""
    entries = {
        b"icp4": 16,
        b"icp5": 32,
        b"icp6": 64,
        b"ic07": 128,
        b"ic08": 256,
        b"ic09": 512,
        b"ic10": 1024,
        b"ic11": 32,
        b"ic12": 64,
        b"ic13": 256,
        b"ic14": 512,
    }
    blobs = []
    for fourcc, size in entries.items():
        tmp = ASSETS / f".icns-{size}.png"
        load_logo(size).save(tmp, format="PNG")
        payload = tmp.read_bytes()
        tmp.unlink()
        blobs.append(fourcc + struct.pack(">I", len(payload) + 8) + payload)
    body = b"".join(blobs)
    path.write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + body)


def write_plain_bitmap(path: Path, size: tuple[int, int]) -> None:
    """A plain white bitmap: the inner pages of the MSI wizard show only their own text."""
    Image.new("RGB", size, WHITE).save(path, format="BMP")


def workspace_version() -> str:
    """The version of `[workspace.package]` in the root `Cargo.toml`, the version of every package."""
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    found = re.search(r'^\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"', text, re.M | re.S)
    if not found:
        raise SystemExit("error: no version in [workspace.package] of Cargo.toml")
    return found.group(1)


def centred(draw: ImageDraw.ImageDraw, y: float, text: str, size: int, fill: tuple[int, ...]) -> None:
    font = ImageFont.truetype(str(FONT), size)
    draw.text(((BAND - draw.textlength(text, font=font)) / 2, y), text, font=font, fill=fill)


def write_welcome_bitmap(path: Path, version: str) -> None:
    """The welcome page: a light grey band with the logo, the name and the version."""
    img = Image.new("RGB", DIALOG, WHITE)
    draw = ImageDraw.Draw(img)
    draw.rectangle([0, 0, BAND - 1, DIALOG[1]], fill=(244, 245, 247))
    draw.line([(BAND, 0), (BAND, DIALOG[1])], fill=(222, 224, 228))
    logo = load_logo(120)
    img.paste(logo, ((BAND - 120) // 2, 70), logo)
    centred(draw, 205, "AstroT", 24, (30, 30, 30))
    centred(draw, 238, f"v{version}", 12, (120, 120, 120))
    img.save(path, format="BMP")


def write_finish_bitmap(path: Path, version: str) -> None:
    """The finish page in the look of the splash screen: black, an orange glow rising from the
    bottom, the logo, the name, the version and the copyright."""
    height = DIALOG[1]
    band = Image.new("RGBA", (BAND, height), (0, 0, 0, 255))
    glow = Image.new("RGBA", (BAND, height))
    glow_draw = ImageDraw.Draw(glow)
    for y in range(height):
        glow_draw.line([(0, y), (BAND, y)], fill=(255, 120, 0, round(64 * y / (height - 1))))
    band = Image.alpha_composite(band, glow)
    band.alpha_composite(load_logo(96), ((BAND - 96) // 2, 58))
    draw = ImageDraw.Draw(band)
    centred(draw, 170, "AstroT", 26, (255, 255, 255))
    centred(draw, 204, f"v{version}", 12, (180, 180, 200))
    centred(draw, 286, "\u00a9 2026 Fabio Tempera", 10, (160, 160, 160))
    img = Image.new("RGB", DIALOG, WHITE)
    img.paste(band.convert("RGB"), (0, 0))
    img.save(path, format="BMP")


def write_linux_icons() -> None:
    for size in (16, 24, 32, 48, 64, 128, 256, 512):
        load_logo(size).save(ASSETS / f"astrot-{size}.png", format="PNG")


def write_app_icons() -> None:
    """The sizes `crates/astrot-ui/src/assets.rs` embeds in the binary."""
    APP_ICONS.mkdir(parents=True, exist_ok=True)
    for size in (16, 24, 32, 48, 64, 128, 256):
        load_logo(size).save(APP_ICONS / f"logo_{size}.png", format="PNG")


def main() -> int:
    if Image is None:
        print("error: Pillow is missing (pip install pillow)", file=sys.stderr)
        return 1
    if not SOURCE_LOGO.is_file():
        print(
            f"error: the master logo {SOURCE_LOGO.relative_to(ROOT)} is missing (the name is case sensitive)",
            file=sys.stderr,
        )
        return 1
    ASSETS.mkdir(parents=True, exist_ok=True)
    write_app_icons()
    write_ico(ASSETS / "AstroT.ico")
    write_icns(ASSETS / "AstroT.icns")
    write_linux_icons()
    # WiX draws its own default pictures when none is given: AstroT ones replace them.
    version = workspace_version()
    write_plain_bitmap(ASSETS / "wix-banner.bmp", (493, 58))
    write_welcome_bitmap(ASSETS / "wix-dialog.bmp", version)
    write_finish_bitmap(ASSETS / "wix-finish.bmp", version)
    stale = ASSETS / "dmg-background.png"
    if stale.is_file():
        stale.unlink()
    produced = sorted(p.name for p in ASSETS.iterdir() if p.is_file())
    print(f"{len(produced)} assets in {ASSETS.relative_to(ROOT)}: {', '.join(produced)}")
    print(f"application icons in {APP_ICONS.relative_to(ROOT)}: logo_{{16..256}}.png")
    return 0


if __name__ == "__main__":
    sys.exit(main())
