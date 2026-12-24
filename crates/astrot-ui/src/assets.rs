// -----------------------------------------------------------------------------
// This file is part of AstroT, a Professional Astrophotography Processing Suite.
// Copyright (C) 2026 Fabio Tempera (Ft2801)
//
// AstroT is free software: you can redistribute it and/or modify it under the
// terms of the GNU General Public License as published by the Free Software
// Foundation, either version 3 of the License, or (at your option) any later
// version.
//
// AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
// WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
// A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with
// AstroT.  If not, see <https://www.gnu.org/licenses/>.
//
// -----------------------------------------------------------------------------
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use std::collections::HashMap;

use egui::{ColorImage, TextureHandle, TextureOptions};

/// Every icon, by name.
pub const ICONS: &[(&str, &[u8])] = &[
    ("undo", include_bytes!("../../../assets/icons/undo.png")),
    ("redo", include_bytes!("../../../assets/icons/redo.png")),
    ("zoom_in", include_bytes!("../../../assets/icons/zoom_in.png")),
    ("zoom_out", include_bytes!("../../../assets/icons/zoom_out.png")),
    ("fit_screen", include_bytes!("../../../assets/icons/fit_screen.png")),
    ("zoom_100", include_bytes!("../../../assets/icons/zoom_100.png")),
    ("rotate_left", include_bytes!("../../../assets/icons/rotate_left.png")),
    ("rotate_right", include_bytes!("../../../assets/icons/rotate_right.png")),
    ("flip_horiz", include_bytes!("../../../assets/icons/flip_horiz.png")),
    ("flip_vert", include_bytes!("../../../assets/icons/flip_vert.png")),
    ("crop", include_bytes!("../../../assets/icons/crop.png")),
    ("win_close", include_bytes!("../../../assets/icons/win_close.png")),
    ("win_maximize", include_bytes!("../../../assets/icons/win_maximize.png")),
    ("win_restore", include_bytes!("../../../assets/icons/win_restore.png")),
    ("win_shade", include_bytes!("../../../assets/icons/win_shade.png")),
    ("win_unshade", include_bytes!("../../../assets/icons/win_unshade.png")),
    ("adapt", include_bytes!("../../../assets/icons/adapt.png")),
    ("resize", include_bytes!("../../../assets/icons/resize.png")),
    ("home", include_bytes!("../../../assets/icons/home.png")),
    ("burn", include_bytes!("../../../assets/icons/burn.png")),
    ("false_color", include_bytes!("../../../assets/icons/false_color.png")),
    ("invert", include_bytes!("../../../assets/icons/invert.png")),
    ("linked", include_bytes!("../../../assets/icons/linked.png")),
    ("unlinked", include_bytes!("../../../assets/icons/unlinked.png")),
    ("help", include_bytes!("../../../assets/icons/help.png")),
    ("info", include_bytes!("../../../assets/icons/info.png")),
    ("refresh", include_bytes!("../../../assets/icons/refresh.png")),
    ("astrometry", include_bytes!("../../../assets/icons/astrometry.png")),
    ("color_management", include_bytes!("../../../assets/icons/color_management.png")),
];

/// The logo drawn in the middle of the empty workspace, kept as a vector drawing: it is rendered
/// at the exact size it takes on the screen (see [`render_logo_ui`]), so it is sharp at every
/// zoom and on every monitor.
pub const LOGO_UI_SVG: &[u8] = include_bytes!("../../../assets/logo-svg/logo_ui.svg");

/// The width over the height of [`LOGO_UI_SVG`], from its view box.
pub fn logo_ui_aspect() -> Option<f32> {
    let tree = resvg::usvg::Tree::from_data(LOGO_UI_SVG, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    (size.height() > 0.0).then(|| size.width() / size.height())
}

/// [`LOGO_UI_SVG`] rendered to fit a square of `side` pixels, keeping its proportions; `None`
/// for an empty size or a drawing that does not parse.
pub fn render_logo_ui(side: u32) -> Option<ColorImage> {
    let tree = resvg::usvg::Tree::from_data(LOGO_UI_SVG, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = side as f32 / size.width().max(size.height());
    let (width, height) = ((size.width() * scale).round() as u32, (size.height() * scale).round() as u32);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    // tiny-skia stores premultiplied RGBA, the layout egui takes as it is.
    Some(ColorImage::from_rgba_premultiplied([width as usize, height as usize], pixmap.data()))
}

/// The application logo used by the startup splash screen.
pub const LOGO_SVG: &[u8] = include_bytes!("../../../assets/logo-svg/logo.svg");

/// Render the splash logo to fit a square of `side` pixels, keeping its proportions.
pub fn render_logo(side: u32) -> Option<ColorImage> {
    let tree = resvg::usvg::Tree::from_data(LOGO_SVG, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    if side == 0 || size.width() <= 0.0 || size.height() <= 0.0 {
        return None;
    }
    let scale = side as f32 / size.width().max(size.height());
    let width = (size.width() * scale).round() as u32;
    let height = (size.height() * scale).round() as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied([width as usize, height as usize], pixmap.data()))
}

/// The logo of the reference (window icon).
pub const LOGO_PNG: &[u8] = include_bytes!("../../../assets/images/logo.png");

/// The photograph of the Pleiades behind the splash, 500x320 like the splash window.
pub const SPLASH_PNG: &[u8] = include_bytes!("../../../assets/images/splash_pleiades.png");

/// Space Grotesk Regular, the UI font (SIL Open Font License 1.1, see `assets/fonts/OFL.txt`,
/// <https://github.com/floriankarsten/space-grotesk>).
pub const SPACE_GROTESK_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/SpaceGrotesk-Regular.ttf");

/// Space Grotesk with its weight axis (300 to 700), for the texts of the splash.
pub const SPACE_GROTESK_VARIABLE: &[u8] = include_bytes!("../../../assets/fonts/SpaceGrotesk-Variable.ttf");

/// Name of the family of the SemiBold weight.
const SEMIBOLD: &str = "semibold";

/// The SemiBold weight at `size`, or the usual face where the fonts of AstroT are not installed.
pub fn semibold(ctx: &egui::Context, size: f32) -> egui::FontId {
    let family = egui::FontFamily::Name(SEMIBOLD.into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&family)) {
        egui::FontId::new(size, family)
    } else {
        egui::FontId::proportional(size)
    }
}

/// Install Space Grotesk Regular as the proportional UI font (the monospace family keeps the
/// egui defaults, used by the console and the numeric readouts).
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("space_grotesk".into(), std::sync::Arc::new(egui::FontData::from_static(SPACE_GROTESK_REGULAR)));
    if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        fam.insert(0, "space_grotesk".into());
    }
    let mut semibold = egui::FontData::from_static(SPACE_GROTESK_VARIABLE);
    semibold.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", 600.0)]);
    fonts.font_data.insert(SEMIBOLD.into(), std::sync::Arc::new(semibold));
    // the glyphs the face lacks come from the same fonts as in the rest of the interface
    let mut family = fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    family.insert(0, SEMIBOLD.into());
    fonts.families.insert(egui::FontFamily::Name(SEMIBOLD.into()), family);
    ctx.set_fonts(fonts);
}

/// Decode a PNG into an egui image (any colour type, expanded to RGBA8).
pub fn decode_png(bytes: &[u8]) -> Option<ColorImage> {
    let (w, h, rgba) = decode_png_rgba(bytes)?;
    Some(ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

/// Decode a PNG into `(width, height, RGBA8 unmultiplied)`.
pub fn decode_png_rgba(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let src = buf.get(..info.buffer_size())?;
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => src.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => src.as_chunks::<2>().0.iter().flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => src.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    (rgba.len() == w * h * 4).then_some((w, h, rgba))
}

/// Icon textures uploaded to one egui context.
#[derive(Default)]
pub struct Icons {
    tex: HashMap<&'static str, TextureHandle>,
}

impl std::fmt::Debug for Icons {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Icons").field("count", &self.tex.len()).finish()
    }
}

impl Icons {
    pub fn load(ctx: &egui::Context) -> Self {
        let mut tex = HashMap::new();
        for (name, bytes) in ICONS {
            if let Some(img) = decode_png(bytes) {
                tex.insert(*name, ctx.load_texture(format!("icon:{name}"), img, TextureOptions::LINEAR));
            }
        }
        Self { tex }
    }

    pub fn get(&self, name: &str) -> Option<&TextureHandle> {
        self.tex.get(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_icon_decodes() {
        for (name, bytes) in ICONS {
            let img = decode_png(bytes);
            assert!(img.is_some(), "icon {name} does not decode");
        }
        assert!(decode_png_rgba(LOGO_PNG).is_some());
    }

    #[test]
    fn the_splash_logo_svg_renders() {
        let img = render_logo(240).unwrap();
        assert!(img.pixels.iter().any(|p| p.a() > 0), "the splash drawing is not empty");
        assert!(render_logo(0).is_none());
    }

    #[test]
    fn the_vector_logo_renders_at_the_size_it_is_asked_for() {
        let aspect = logo_ui_aspect().unwrap();
        // The view box of the drawing is taller than wide.
        assert!(aspect > 0.0 && aspect < 1.0, "{aspect}");
        for side in [64u32, 600, 1200] {
            let img = render_logo_ui(side).unwrap();
            assert_eq!(img.size[1], side as usize, "the taller side fills the square");
            assert_eq!(img.size[0], (side as f32 * aspect).round() as usize);
            assert!(img.pixels.iter().any(|p| p.a() > 0), "the drawing is not empty at {side} px");
        }
        assert!(render_logo_ui(0).is_none());
    }
}
