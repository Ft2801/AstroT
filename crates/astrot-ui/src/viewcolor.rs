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
use astrot_stretch::display::{self, DisplayImage, DisplayOptions, Viewer};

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

/// The view of a frame worked out once: any part of it is then drawn with the colours it has in the
/// whole, as [`render_view`] draws it.
pub(crate) struct View {
    viewer: Viewer,
    inverted: bool,
    /// The tables of a script read the numbers of the image: what they draw is translated.
    tables: bool,
    lut: Option<PreviewLut>,
}

impl View {
    pub(crate) fn new(img: &Image, opt: &DisplayOptions, tables: Option<&[Vec<u8>]>, lut: Option<PreviewLut>) -> Self {
        let viewer = match tables {
            Some(_) => Viewer::new(img, opt, tables),
            None => Viewer::new(&on_screen(img), opt, None),
        };
        Self { viewer, inverted: opt.inverted, tables: tables.is_some(), lut }
    }

    /// One pixel every `step` of the part `region` of `img`, tinted by `mask` when it has its size.
    pub(crate) fn part(&self, img: &Image, mask: Option<&[f32]>, region: [usize; 4], step: usize) -> DisplayImage {
        let [left, top, w, h] = region;
        let (iw, ih) = (img.width(), img.height());
        let mut drawn = if self.tables || !differs(img) {
            self.viewer.draw(img, region, step)
        } else {
            // the pixels to draw alone are translated
            let (ow, oh) = (w / step, h / step);
            let mut data = vec![0f32; ow * oh * img.channels()];
            if !data.is_empty() {
                crate::parx::chunks_mut_enum(&mut data[..], ow, |i, row| {
                    let plane = img.plane(i / oh).unwrap_or(&[]);
                    let line = (top + i % oh * step).min(ih - 1) * iw;
                    row.iter_mut().enumerate().for_each(|(x, v)| *v = plane[line + (left + x * step).min(iw - 1)]);
                });
                screen::translate(&mut data, img.channels(), img.meta.icc_profile.as_deref().unwrap_or_default());
            }
            match Image::from_planar(ow, oh, img.channels(), data) {
                Ok(part) => self.viewer.draw(&part, [0, 0, ow, oh], 1),
                Err(_) => self.viewer.draw(img, region, step),
            }
        };
        if self.tables
            && let Some(screen) = img.meta.icc_profile.as_deref().and_then(|p| screen::of(p, img.channels()))
        {
            screen.apply(&mut drawn.rgba, self.inverted);
        }
        if let Some(lut) = &self.lut {
            crate::app::apply_preview_lut(&mut drawn.rgba, lut);
        }
        if let Some(mask) = mask.filter(|m| m.len() == iw * ih && iw * ih > 0) {
            let at = |x: usize, y: usize| mask[(top + y * step).min(ih - 1) * iw + (left + x * step).min(iw - 1)];
            crate::mdi::mask_overlay(&mut drawn.rgba, drawn.width, at);
        }
        drawn
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use astrot_stretch::display::DisplayMode;

    use super::*;

    /// A part of a view is, pixel by pixel, that part of the whole view.
    #[test]
    fn a_part_is_drawn_as_the_whole() {
        let (w, h) = (97, 61);
        let data = (0..w * h * 3).map(|i| (i * 7919 % 1009) as f32 / 1009.0).collect();
        let mut img = Image::from_planar(w, h, 3, data).unwrap();
        let mask: Vec<f32> = (0..w * h).map(|i| (i % 5) as f32 / 4.0).collect();
        for profile in [None, astrot_color::icc::default_bytes("prophoto", 3)] {
            img.meta.icc_profile = profile;
            for (mode, hd) in [(DisplayMode::AutoStretch, true), (DisplayMode::AutoStretch, false), (DisplayMode::Histogram, false)] {
                let opt = DisplayOptions { mode, hd, max_width: 0, max_height: 0, ..DisplayOptions::default() };
                let whole = render_view(&img, &opt, None, None);
                let view = View::new(&img, &opt, None, None);
                for (region, step) in [([0, 0, w, h], 1), ([13, 7, 40, 30], 1), ([12, 9, 87, 54], 3)] {
                    let part = view.part(&img, None, region, step);
                    let tinted = view.part(&img, Some(&mask), region, step);
                    assert_eq!((part.width, part.height), (region[2] / step, region[3] / step));
                    for y in 0..part.height {
                        for x in 0..part.width {
                            let (sx, sy) = ((region[0] + x * step).min(w - 1), (region[1] + y * step).min(h - 1));
                            let (a, b) = ((y * part.width + x) * 4, (sy * w + sx) * 4);
                            assert_eq!(part.rgba[a..a + 4], whole.rgba[b..b + 4], "{mode:?} {region:?} {x} {y}");
                            if mask[sy * w + sx] >= 1.0 {
                                assert_eq!(tinted.rgba[a..a + 3], [255, 0, 0]);
                            }
                        }
                    }
                }
            }
        }
    }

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
