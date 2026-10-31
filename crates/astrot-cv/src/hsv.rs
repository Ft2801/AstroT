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
// Prominent Notice of Modification and Original Copyright
// -----------------------------------------------------------------------------
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use std::sync::OnceLock;

/// The shift of the two tables: the divisions are done with twelve bits of fraction.
const HSV_SHIFT: i32 = 12;

/// `sdiv_table` of `RGB2HSV_b`: the reciprocal of the value, twelve bits to the left.
pub fn sdiv_table() -> &'static [i32; 256] {
    static T: OnceLock<[i32; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0_i32; 256];
        for (i, v) in t.iter_mut().enumerate().skip(1) {
            *v = ((255 << HSV_SHIFT) as f64 / (i as f64)).round_ties_even() as i32;
        }
        t
    })
}

/// `hdiv_table180`: the reciprocal of six times the chroma, twelve bits to the left, for the hue
/// range of 180 that `COLOR_BGR2HSV` gives eight-bit images.
pub fn hdiv_table_180() -> &'static [i32; 256] {
    static T: OnceLock<[i32; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0_i32; 256];
        for (i, v) in t.iter_mut().enumerate().skip(1) {
            *v = (((180 << HSV_SHIFT) as f64) / (6.0 * i as f64)).round_ties_even() as i32;
        }
        t
    })
}

/// One pixel of `RGB2HSV_b`, the scalar tail of the operator: hue, saturation and value, with the
/// hue on the 0 to 179 scale OpenCV gives an eight-bit image.
pub fn bgr_to_hsv_8u(r: u8, g: u8, b: u8) -> [u8; 3] {
    let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
    let v = b.max(g).max(r);
    let vmin = b.min(g).min(r);
    let diff = v - vmin;
    let vr = if v == r { -1 } else { 0 };
    let vg = if v == g { -1 } else { 0 };
    let s = (diff * sdiv_table()[v as usize] + (1 << (HSV_SHIFT - 1))) >> HSV_SHIFT;
    let mut h = (vr & (g - b)) + (!vr & ((vg & (b - r + 2 * diff)) + (!vg & (r - g + 4 * diff))));
    h = (h * hdiv_table_180()[diff as usize] + (1 << (HSV_SHIFT - 1))) >> HSV_SHIFT;
    if h < 0 {
        h += 180;
    }
    [h as u8, s as u8, v as u8]
}

#[cfg(test)]
mod tests {
    use super::bgr_to_hsv_8u;

    #[test]
    fn the_primaries_sit_on_their_hue() {
        // Red, green and blue: full saturation, full value, hue 0, 60 and 120 of the 180 scale.
        assert_eq!(bgr_to_hsv_8u(255, 0, 0), [0, 255, 255]);
        assert_eq!(bgr_to_hsv_8u(0, 255, 0), [60, 255, 255]);
        assert_eq!(bgr_to_hsv_8u(0, 0, 255), [120, 255, 255]);
    }

    #[test]
    fn a_grey_has_no_hue_and_no_saturation() {
        assert_eq!(bgr_to_hsv_8u(0, 0, 0), [0, 0, 0]);
        assert_eq!(bgr_to_hsv_8u(128, 128, 128), [0, 0, 128]);
    }

    #[test]
    fn the_hue_walks_the_three_sextants() {
        // Yellow, cyan and magenta: halfway between the primaries.
        assert_eq!(bgr_to_hsv_8u(255, 255, 0), [30, 255, 255]);
        assert_eq!(bgr_to_hsv_8u(0, 255, 255), [90, 255, 255]);
        assert_eq!(bgr_to_hsv_8u(255, 0, 255), [150, 255, 255]);
    }

    #[test]
    fn the_saturation_follows_the_chroma() {
        // A chroma of 64 over a value of 255 is a saturation of 64: the table holds the
        // reciprocal of the value with twelve bits of fraction, and the shift rounds it.
        let hsv = bgr_to_hsv_8u(255, 191, 191);
        assert_eq!(hsv[2], 255);
        assert_eq!(hsv[1], 64);
        assert_eq!(hsv[0], 0);
    }
}
