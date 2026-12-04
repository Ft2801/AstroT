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

The assets are not hand-edited bitmaps committed once and forgotten: they are rendered from
`assets/images/logo.png` (the 1000 px master of the logo) and the Space Grotesk font that the
application already ships, so a change of the logo or of the name is one run of this script away
from every Windows, macOS and Linux installer.

    python3 packaging/scripts/make_assets.py

Outputs, relative to the root of the repository:

    packaging/assets/AstroT.ico                 multi-size icon for Windows (16 to 256 px)
    packaging/assets/AstroT.icns                icon bundle for macOS (16 to 1024 px)
    packaging/assets/astrot-{16..512}.png       hicolor icons for Linux
    packaging/assets/wix-banner.bmp             top banner of the MSI wizard (493 x 58)
    packaging/assets/wix-dialog.bmp             side panel of the MSI wizard (493 x 312)
    packaging/assets/dmg-background.png         background of the macOS disk image (660 x 430)
    assets/icons/app/logo_{16..256}.png         the icons the application embeds (window, splash)

Requires Pillow (`pip install pillow`); nothing else.
"""

from __future__ import annotations

import math
import re
import struct
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / "packaging" / "assets"
APP_ICONS = ROOT / "assets" / "icons" / "app"
SOURCE_LOGO = ROOT / "assets" / "images" / "logo.png"
if not SOURCE_LOGO.is_file():
    SOURCE_LOGO = ROOT / "assets" / "logo-svg" / "logo.png"
if not SOURCE_LOGO.is_file():
    SOURCE_LOGO = ROOT / "assets" / "logo-svg" / "Logo.png"
FONT = ROOT / "assets" / "fonts" / "SpaceGrotesk-Regular.ttf"

APP_NAME = "AstroT"
TAGLINE = "Professional Astrophotography\nProcessing Suite"


def workspace_version() -> str:
    """The `version` of `[workspace.package]` in Cargo.toml: the pictures carry the release they ship in."""
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    section = text.split("[workspace.package]", 1)[-1]
    match = re.search(r'^version\s*=\s*"([^"]+)"', section, re.MULTILINE)
    if match is None:
        raise SystemExit("Cargo.toml has no [workspace.package] version")
    return match.group(1)


VERSION = workspace_version()

NAVY_TOP = (7, 20, 46)
NAVY_BOTTOM = (13, 47, 125)
NAVY_MID = (10, 33, 88)
ORANGE = (240, 138, 30)
WHITE = (255, 255, 255)
GREY = (176, 190, 214)


def vertical_gradient(size: tuple[int, int], top: tuple[int, int, int], bottom: tuple[int, int, int]) -> Image.Image:
    """A vertical gradient, the background of every panel of the installers."""
    width, height = size
    column = Image.new("RGB", (1, height))
    for y in range(height):
        t = y / max(1, height - 1)
        # A slight ease in the middle keeps the logo readable on both halves of the panel.
        t = t * t * (3.0 - 2.0 * t)
        column.putpixel((0, y), tuple(round(top[i] + (bottom[i] - top[i]) * t) for i in range(3)))
    return column.resize((width, height), Image.Resampling.BILINEAR)


def star_field(size: tuple[int, int], count: int = 220, seed: int = 20261030) -> Image.Image:
    """Deterministic pseudo stars: a fixed seed keeps the assets identical between builds."""
    width, height = size
    layer = Image.new("RGBA", size, (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    state = seed
    for _ in range(count):
        state = (1103515245 * state + 12345) & 0x7FFFFFFF
        x = state % width
        state = (1103515245 * state + 12345) & 0x7FFFFFFF
        y = state % height
        state = (1103515245 * state + 12345) & 0x7FFFFFFF
        brightness = 60 + state % 150
        radius = 0 if brightness < 150 else 1
        draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=(brightness, brightness, min(255, brightness + 25), 210))
    return layer.filter(ImageFilter.GaussianBlur(0.4))


def glow(size: int, color: tuple[int, int, int, int] = (240, 138, 30, 90)) -> Image.Image:
    """A soft radial glow behind the logo."""
    layer = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    for i in range(28, 0, -1):
        alpha = int(color[3] * (i / 28.0) ** 2)
        r = int(size * 0.5 * i / 28.0)
        draw.ellipse((size // 2 - r, size // 2 - r, size // 2 + r, size // 2 + r), fill=(color[0], color[1], color[2], alpha))
    return layer.filter(ImageFilter.GaussianBlur(size // 24))


def font(size: int) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(str(FONT), size)


def centered_text(draw: ImageDraw.ImageDraw, box_width: int, y: int, text: str, fnt, fill) -> int:
    """Draw a centred line and return the y of the next line."""
    left, top, right, bottom = draw.textbbox((0, 0), text, font=fnt)
    draw.text(((box_width - (right - left)) / 2.0, y), text, font=fnt, fill=fill)
    return y + (bottom - top) + int(fnt.size * 0.55)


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




def write_wix_banner(path: Path) -> None:
    """493 x 58, the banner across the top of the pages of the MSI wizard (WiX `WixUIBannerBmp`)."""
    width, height = 493, 58
    panel = vertical_gradient((width, height), NAVY_TOP, NAVY_MID).convert("RGBA")
    panel.alpha_composite(star_field((width, height), 90))
    logo = load_logo(40)
    panel.alpha_composite(glow(56), (14, 9))
    panel.alpha_composite(logo, (22, 9))
    draw = ImageDraw.Draw(panel)
    centered_text(draw, width + 86, 12, APP_NAME, font(24), WHITE)
    centered_text(draw, width + 86, 38, TAGLINE.replace("\n", " "), font(10), GREY)
    panel.convert("RGB").save(path, format="BMP")


def write_wix_dialog(path: Path) -> None:
    """493 x 312, the picture beside the first and last page of the MSI wizard (`WixUIDialogBmp`)."""
    width, height = 493, 312
    panel = vertical_gradient((width, height), NAVY_TOP, NAVY_BOTTOM).convert("RGBA")
    panel.alpha_composite(star_field((width, height), 420))
    logo_size = 128
    panel.alpha_composite(glow(logo_size + 48), ((width - logo_size - 48) // 2, 44))
    panel.alpha_composite(load_logo(logo_size), ((width - logo_size) // 2, 68))
    draw = ImageDraw.Draw(panel)
    y = 220
    y = centered_text(draw, width, y, APP_NAME, font(34), WHITE)
    draw.line((170, y + 2, width - 170, y + 2), fill=ORANGE, width=2)
    y += 14
    for line in TAGLINE.split("\n"):
        y = centered_text(draw, width, y, line, font(12), GREY)
    centered_text(draw, width, height - 28, f"Version {VERSION} - GPL-3.0-or-later", font(10), ORANGE)
    panel.convert("RGB").save(path, format="BMP")


def write_dmg_background(path: Path) -> None:
    """660 x 430, the background of the macOS disk image: the two drop targets sit at the
    coordinates the build script assigns to the icons (190, 196) and (470, 196)."""
    width, height = 660, 430
    canvas = vertical_gradient((width, height), NAVY_TOP, NAVY_BOTTOM).convert("RGBA")
    canvas.alpha_composite(star_field((width, height), 320))

    draw = ImageDraw.Draw(canvas)
    logo = load_logo(64)
    canvas.alpha_composite(glow(96), (width // 2 - 48, 22))
    canvas.alpha_composite(logo, (width // 2 - 32, 38))
    centered_text(draw, width, 124, APP_NAME, font(28), WHITE)

    # The two drop targets: the application on the left, the Applications folder on the right.
    mid_y = 196
    for cx in (190, 470):
        draw.rounded_rectangle((cx - 48, mid_y - 48, cx + 48, mid_y + 48), radius=14, outline=(120, 140, 175), width=2)
    draw.line((258, mid_y, 396, mid_y), fill=ORANGE, width=4)
    draw.polygon([(396, mid_y - 12), (422, mid_y), (396, mid_y + 12)], fill=ORANGE)

    centered_text(draw, width, 292, "Drag the application into the Applications folder", font(16), WHITE)
    centered_text(draw, width, 330, f"Version {VERSION} - GPL-3.0-or-later", font(13), GREY)

    canvas.convert("RGB").save(path, format="PNG")



def write_linux_icons() -> None:
    for size in (16, 24, 32, 48, 64, 128, 256, 512):
        load_logo(size).save(ASSETS / f"astrot-{size}.png", format="PNG")


def write_app_icons() -> None:
    """The sizes `crates/astrot-ui/src/assets.rs` embeds in the binary."""
    APP_ICONS.mkdir(parents=True, exist_ok=True)
    for size in (16, 24, 32, 48, 64, 128, 256):
        load_logo(size).save(APP_ICONS / f"logo_{size}.png", format="PNG")


def main() -> int:
    if not SOURCE_LOGO.is_file():
        print(f"error: the master logo {SOURCE_LOGO.relative_to(ROOT)} is missing (the name is case sensitive)", file=sys.stderr)
        return 1
    ASSETS.mkdir(parents=True, exist_ok=True)
    write_app_icons()
    write_ico(ASSETS / "AstroT.ico")
    write_icns(ASSETS / "AstroT.icns")
    write_linux_icons()
    write_wix_banner(ASSETS / "wix-banner.bmp")
    write_wix_dialog(ASSETS / "wix-dialog.bmp")
    write_dmg_background(ASSETS / "dmg-background.png")
    produced = sorted(p.name for p in ASSETS.iterdir() if p.is_file())
    print(f"{len(produced)} assets in {ASSETS.relative_to(ROOT)}: {', '.join(produced)}")
    print(f"application icons in {APP_ICONS.relative_to(ROOT)}: logo_{{16..256}}.png")
    return 0


if __name__ == "__main__":
    sys.exit(main())
