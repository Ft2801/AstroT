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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! Images drawn with the colours of their profile. The samples are translated to the space of the
//! screen before the stretch of the view reads them, so an image looks the same whatever space it
//! is converted to. Every view and every preview draws an image through here.

use std::borrow::Cow;

use astrot_color::screen;
use astrot_core::Image;
use astrot_stretch::display::{self, DisplayImage, DisplayOptions};

type PreviewLut = [[u8; 256]; 3];

/// Whether the numbers of `img` are not those of the screen.
pub(crate) fn differs(img: &Image) -> bool {
    img.meta.icc_profile.as_deref().is_some_and(|p| screen::of(p, img.channels()).is_some())
}

/// `img` with the numbers of the screen, itself when it has them already.
pub(crate) fn on_screen(img: &Image) -> Cow<'_, Image> {
    if !differs(img) {
        return Cow::Borrowed(img);
    }
    let mut shown = img.clone();
    let profile = shown.meta.icc_profile.take().unwrap_or_default();
    let channels = shown.channels();
    screen::translate(shown.data_mut(), channels, &profile);
    Cow::Owned(shown)
}

/// [`display::render`] in the colours of the profile of `img`.
pub fn render(img: &Image, opt: &DisplayOptions) -> DisplayImage {
    display::render(&on_screen(img), opt)
}

/// [`display::render_identity`] in the colours of the profile of `img`.
pub(crate) fn render_identity(img: &Image, max_width: usize, max_height: usize) -> DisplayImage {
    display::render_identity(&on_screen(img), max_width, max_height)
}

/// The view of an image, with the `tables` a script draws it through instead of the stretch and the
/// `lut` it puts over it.
pub(crate) fn render_view(img: &Image, opt: &DisplayOptions, tables: Option<&[Vec<u8>]>, lut: Option<&PreviewLut>) -> DisplayImage {
    let mut drawn = match tables {
        // The tables read the numbers of the image: what they draw is translated.
        Some(_) => {
            let mut drawn = display::render_with_tables(img, opt, tables);
            if let Some(screen) = img.meta.icc_profile.as_deref().and_then(|p| screen::of(p, img.channels())) {
                screen.apply(&mut drawn.rgba, opt.inverted);
            }
            drawn
        }
        None => render(img, opt),
    };
    if let Some(lut) = lut {
        crate::app::apply_preview_lut(&mut drawn.rgba, lut);
    }
    drawn
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use astrot_stretch::display::DisplayMode;

    use super::*;

    /// An image and its copies in the other profiles look the same, stretched or not.
    #[test]
    fn a_change_of_profile_does_not_change_the_view() {
        let (w, h) = (90, 60);
        let mut data = vec![0.0f32; w * h * 3];
        for i in 0..w * h {
            let t = 0.05 + 0.8 * (i % w) as f32 / w as f32;
            (data[i], data[w * h + i], data[2 * w * h + i]) = (t, t * 0.8 + 0.02, t * 0.6 + 0.05);
        }
        let mut engine = astrot_engine::Engine::new();
        let mut img = Image::from_planar(w, h, 3, data).unwrap();
        img.meta.icc_profile = astrot_color::icc::default_bytes("sRGB", 3);
        let shown = |img: &Image, mode| render(img, &DisplayOptions { mode, max_width: 45, max_height: 45, ..DisplayOptions::default() });
        let far = |a: &DisplayImage, b: &DisplayImage| {
            assert_eq!((a.width, a.height, a.step), (b.width, b.height, b.step));
            a.rgba.iter().zip(&b.rgba).map(|(x, y)| x.abs_diff(*y)).max().unwrap()
        };
        for profile in ["adobergb", "prophoto", "linear", "srgb"] {
            engine.image = Some(img.clone());
            engine.exec_json("icctool", &serde_json::json!({ "profile": profile, "action": "convert" })).unwrap();
            let other = engine.image.take().unwrap();
            for mode in [DisplayMode::Linear, DisplayMode::AutoStretch, DisplayMode::ArcSinh, DisplayMode::Histogram] {
                let by = far(&shown(&img, mode), &shown(&other, mode));
                assert!(by <= 2, "{profile} {mode:?}: {by} levels away");
            }
            let by = far(&render_identity(&img, 45, 45), &render_identity(&other, 45, 45));
            assert!(by <= 1, "{profile}: {by} levels away in the tools");
            let lock = |img: &Image| display::lock_of(&on_screen(img), &DisplayOptions::default());
            assert!((0..3).all(|c| (lock(&img)[c].midtones - lock(&other)[c].midtones).abs() < 1e-3), "{profile}");
            // The stretch written into the pixels looks as it did on screen.
            let view = shown(&other, DisplayMode::AutoStretch);
            engine.image = Some(other.clone());
            let burn = serde_json::json!({ "mode": "autostretch", "target": 0.25, "linked": DisplayOptions::default().linked,
                "inverted": false, "false_color": false, "channel": "rgb", "table": false });
            engine.exec_json("burn_display", &burn).unwrap();
            let burnt = engine.image.take().unwrap();
            assert_eq!(burnt.meta.icc_profile, other.meta.icc_profile);
            let by = far(&view, &render_identity(&burnt, 45, 45));
            assert!(by <= 2, "{profile}: {by} levels away once burnt");
            // Assigned, not converted: the same numbers are other colours.
            let mut named = img.clone();
            named.meta.icc_profile = other.meta.icc_profile.clone();
            assert_eq!(far(&shown(&img, DisplayMode::Linear), &shown(&named, DisplayMode::Linear)) > 3, profile != "srgb", "{profile}");
        }
    }
}
