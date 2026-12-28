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

//! The colours of an image on screen. The numbers of an image mean the colours its profile says,
//! and a screen takes sRGB: a picture is translated from one to the other when it is drawn, so an
//! image converted to a wider space keeps its look. An image in sRGB needs nothing.

use std::sync::{Arc, Mutex, PoisonError};

use lcms2::{DisallowCache, Flags, Intent, PixelFormat, Profile, ThreadContext, Transform};

use crate::icc::{self, shipped};

type Pixels = Transform<[u8; 4], [u8; 4], ThreadContext, DisallowCache>;

/// The translation of the drawn pixels of one profile to the screen.
pub enum Screen {
    /// A mono image: one level for each level.
    Gray(Box<[u8; 256]>),
    Rgb(Pixels),
}

impl std::fmt::Debug for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if matches!(self, Self::Gray(_)) { "Screen::Gray" } else { "Screen::Rgb" })
    }
}

impl Screen {
    /// Translates an RGBA picture in place; the colours of an `inverted` one are those of its negative.
    pub fn apply(&self, rgba: &mut [u8], inverted: bool) {
        let turn = |px: &mut [[u8; 4]]| {
            if inverted {
                px.iter_mut().for_each(|p| p[..3].iter_mut().for_each(|v| *v = u8::MAX - *v));
            }
        };
        crate::parx::chunks_mut(rgba, 1 << 18, |block| {
            let px = block.as_chunks_mut::<4>().0;
            turn(px);
            match self {
                Self::Gray(table) => px.iter_mut().for_each(|p| p[..3].iter_mut().for_each(|v| *v = table[usize::from(*v)])),
                Self::Rgb(t) => t.transform_in_place(px),
            }
            turn(px);
        });
    }
}

/// A profile, the planes of the image and its translation.
type Known = (Vec<u8>, usize, Option<Arc<Screen>>);

static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());

/// The translation of an image of `channels` planes with this `profile`, `None` when it needs none.
pub fn of(profile: &[u8], channels: usize) -> Option<Arc<Screen>> {
    if !icc::describes(profile, channels) || !matches!(channels, 1 | 3) {
        return None;
    }
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((.., screen)) = known.iter().find(|(p, c, _)| *c == channels && p == profile) {
        return screen.clone();
    }
    let screen = make(profile, channels).map(Arc::new);
    if known.len() >= 16 {
        known.remove(0);
    }
    known.push((profile.to_vec(), channels, screen.clone()));
    screen
}

fn make(bytes: &[u8], channels: usize) -> Option<Screen> {
    if channels == 1 {
        let mut levels: Vec<f32> = (0..256u16).map(|v| f32::from(v) / 255.0).collect();
        let (from, to) = (icc::from_bytes(bytes)?, icc::from_bytes(shipped::GRAY_SRGBTRC)?);
        icc::convert(&mut levels, 1, &from, &to, Intent::RelativeColorimetric).ok()?;
        let mut table = Box::new([0u8; 256]);
        for (t, v) in table.iter_mut().zip(&levels) {
            *t = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        return table.iter().enumerate().any(|(i, v)| i.abs_diff(usize::from(*v)) > 1).then_some(Screen::Gray(table));
    }
    let image = icc::precise(icc::from_bytes(bytes)?);
    if icc::same_space(&image, &icc::from_bytes(shipped::SRGB_TRC)?) {
        return None;
    }
    let ctx = ThreadContext::new();
    let from = Profile::new_icc_context(&ctx, &icc::to_bytes(&image)?).ok()?;
    let to = Profile::new_icc_context(&ctx, shipped::SRGB_TRC).ok()?;
    Transform::new_flags_context(ctx, &from, PixelFormat::RGBA_8, &to, PixelFormat::RGBA_8, Intent::RelativeColorimetric, Flags::NO_CACHE)
        .ok()
        .map(Screen::Rgb)
}

/// The samples of an image, planes one after the other, from the space of its profile to the one of
/// the screen, in float. False when nothing had to change.
pub fn translate(data: &mut [f32], channels: usize, profile: &[u8]) -> bool {
    turn(data, channels, profile, false)
}

/// The way back of [`translate`].
pub fn translate_back(data: &mut [f32], channels: usize, profile: &[u8]) -> bool {
    turn(data, channels, profile, true)
}

fn turn(data: &mut [f32], channels: usize, profile: &[u8], back: bool) -> bool {
    if of(profile, channels).is_none() {
        return false;
    }
    let screen = if channels == 1 { shipped::GRAY_SRGBTRC } else { shipped::SRGB_TRC };
    let (Some(image), Some(screen)) = (icc::from_bytes(profile), icc::from_bytes(screen)) else { return false };
    let image = icc::precise(image);
    let (from, to) = if back { (&screen, &image) } else { (&image, &screen) };
    icc::convert_exact(data, channels, from, to, Intent::RelativeColorimetric).is_ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Some colours of an sRGB image, as bytes and as planes.
    fn colours() -> Vec<[u8; 3]> {
        vec![[0, 0, 0], [30, 30, 30], [128, 128, 128], [255, 255, 255], [200, 60, 40], [40, 150, 90], [50, 80, 190], [220, 200, 60]]
    }

    fn planes(c: &[[u8; 3]]) -> Vec<f32> {
        (0..3).flat_map(|k| c.iter().map(move |p| f32::from(p[k]) / 255.0)).collect()
    }

    fn close(a: &[u8], b: &[[u8; 3]], by: u8) {
        for (x, y) in a.chunks(4).zip(b) {
            assert!(x[..3].iter().zip(y).all(|(p, q)| p.abs_diff(*q) <= by), "{x:?} for {y:?}");
            assert_eq!(x[3], 255);
        }
    }

    #[test]
    fn a_converted_image_keeps_its_look() {
        let srgb = icc::builtin("srgb").unwrap();
        for name in ["adobergb", "prophotorgb", "rec2020", "srgblinear", "rec2020linear"] {
            let profile = icc::default_bytes(name, 3).unwrap();
            let mut data = planes(&colours());
            icc::convert(&mut data, 3, &srgb, &icc::builtin(name).unwrap(), Intent::RelativeColorimetric).unwrap();
            let n = colours().len();
            if !name.ends_with("linear") {
                let mut drawn: Vec<u8> =
                    (0..n).flat_map(|i| [0, 1, 2, 3].map(|c| if c == 3 { 255 } else { (data[c * n + i] * 255.0).round() as u8 })).collect();
                of(&profile, 3).unwrap().apply(&mut drawn, false);
                close(&drawn, &colours(), 6);
            }
            assert!(translate(&mut data, 3, &profile));
            let exact = planes(&colours());
            assert!(data.iter().zip(&exact).all(|(a, b)| (a - b).abs() < 2e-3), "{name}");
            let there = data.clone();
            assert!(translate_back(&mut data, 3, &profile) && translate(&mut data, 3, &profile));
            assert!(data.iter().zip(&there).all(|(a, b)| (a - b).abs() < 1e-3), "{name}: there and back");
        }
    }

    #[test]
    fn srgb_and_what_is_not_a_profile_change_nothing() {
        for channels in [1, 3] {
            assert!(of(&icc::default_bytes("srgb", channels).unwrap(), channels).is_none());
            assert!(of(&[0; 200], channels).is_none() && of(&[], channels).is_none());
        }
    }

    #[test]
    fn a_negative_is_the_negative_of_the_colours() {
        let screen = of(&icc::default_bytes("adobergb", 3).unwrap(), 3).unwrap();
        let (mut plain, mut negative) = (vec![200u8, 60, 40, 255], vec![55u8, 195, 215, 255]);
        screen.apply(&mut plain, false);
        screen.apply(&mut negative, true);
        assert!((0..3).all(|c| plain[c] == 255 - negative[c]) && negative[3] == 255);
    }
}
