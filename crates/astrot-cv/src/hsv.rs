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

/// `cv::cvtColor(COLOR_RGB2HLS)` of an interleaved 8-bit RGB image, as the AVX2 build of OpenCV
/// 4.11 computes it (`RGB2HLS_b`): each row goes in blocks of 256 pixels scaled by `1/255`; in
/// a block the groups of eight pixels take the vector form (`s = diff / (2 - (max + min))` above
/// half lightness, `h = fma(h, 60 / diff, part) * 0.5` with the 360 of a negative red hue added
/// first) and the remaining pixels the scalar form. H is 0..180, L and S 0..255, rounded half to
/// even.
pub fn rgb_to_hls_8u(src: &[u8], width: usize, height: usize) -> Vec<u8> {
    const BLOCK: usize = 256;
    const LANES: usize = 8;
    let mut out = vec![0_u8; width * height * 3];
    if width == 0 {
        return out;
    }
    crate::parx::chunks_mut_enum(&mut out[..], width * 3, |y, row| {
        let mut start = 0;
        while start < width {
            let dn = (width - start).min(BLOCK);
            let vector_end = dn - dn % LANES;
            for k in 0..dn {
                let i = (y * width + start + k) * 3;
                let hls = hls_pixel(src[i], src[i + 1], src[i + 2], k < vector_end);
                row[(start + k) * 3..(start + k) * 3 + 3].copy_from_slice(&hls);
            }
            start += dn;
        }
    });
    out
}

fn hls_pixel(r: u8, g: u8, b: u8, vector: bool) -> [u8; 3] {
    let inv = 1.0_f32 / 255.0;
    let (r, g, b) = (f32::from(r) * inv, f32::from(g) * inv, f32::from(b) * inv);
    let vmax = r.max(g).max(b);
    let vmin = r.min(g).min(b);
    let diff = vmax - vmin;
    let (h, l, s) = if vector {
        let msum = vmax + vmin;
        let l = msum * 0.5;
        if diff > f32::EPSILON {
            let s = diff / if l < 0.5 { msum } else { 2.0 - msum };
            let (rmax, gmax) = (vmax == r, vmax == g);
            let part = if rmax {
                if g < b { 360.0 } else { 0.0 }
            } else if gmax {
                120.0
            } else {
                240.0
            };
            let hh = if rmax {
                g - b
            } else if gmax {
                b - r
            } else {
                r - g
            };
            (hh.mul_add(60.0 / diff, part) * 0.5, l, s)
        } else {
            (0.0, l, 0.0)
        }
    } else {
        let l = (vmax + vmin) * 0.5;
        if diff > f32::EPSILON {
            let s = if l < 0.5 { diff / (vmax + vmin) } else { diff / (2.0 - vmax - vmin) };
            let k = 60.0 / diff;
            let mut h = if vmax == r {
                (g - b) * k
            } else if vmax == g {
                (b - r) * k + 120.0
            } else {
                (r - g) * k + 240.0
            };
            if h < 0.0 {
                h += 360.0;
            }
            (h * 0.5, l, s)
        } else {
            (0.0, l, 0.0)
        }
    };
    let to_u8 = |v: f32| v.round_ties_even().clamp(0.0, 255.0) as u8;
    [to_u8(h), to_u8(l * 255.0), to_u8(s * 255.0)]
}

/// `cvtColor(..., COLOR_HSV2RGB)` of an eight-bit image (`HSV2RGB_b` of OpenCV 4.12, hue on the 0
/// to 179 scale), `src` and the result interleaved by pixel. The conversion runs row by row: the
/// vector body (AVX2, blocks of 32 pixels) truncates the samples it scales back to 255, the scalar
/// tail of the row (the last `width % 32` pixels) rounds them to nearest.
pub fn hsv_to_rgb_8u(src: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut dst = vec![0u8; width * height * 3];
    if width == 0 {
        return dst;
    }
    let hscale = 6.0f32 / 180.0;
    let inv = 1.0f32 / 255.0;
    let vec_end = width / 32 * 32;
    crate::parx::chunks_mut_enum(&mut dst[..], width * 3, |y, row| {
        for x in 0..width {
            let i = (y * width + x) * 3;
            let (h, s, v) = (f32::from(src[i]), f32::from(src[i + 1]) * inv, f32::from(src[i + 2]) * inv);
            let (b, g, r) = if x < vec_end {
                // `HSV2RGB_simd`: the sector from the truncated hue, chosen by selects.
                let hh = h * hscale;
                let pre = hh.trunc();
                let f = hh - pre;
                let tab = [v, v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f))];
                let sector = pre - (pre * (1.0f32 / 6.0)).trunc() * 6.0;
                let b = if sector < 2.0 {
                    tab[1]
                } else if sector == 2.0 {
                    tab[3]
                } else if sector == 3.0 || sector == 4.0 {
                    tab[0]
                } else {
                    tab[2]
                };
                let g = if sector < 1.0 {
                    tab[3]
                } else if sector == 1.0 || sector == 2.0 {
                    tab[0]
                } else if sector == 3.0 {
                    tab[2]
                } else {
                    tab[1]
                };
                let r = if sector < 1.0 {
                    tab[0]
                } else if sector == 1.0 {
                    tab[2]
                } else if sector == 2.0 || sector == 3.0 {
                    tab[1]
                } else if sector == 4.0 {
                    tab[3]
                } else {
                    tab[0]
                };
                let to8 = |c: f32| ((c * 255.0).trunc() as i32).clamp(0, 255) as u8;
                (to8(b), to8(g), to8(r))
            } else {
                // `HSV2RGB_native` and `saturate_cast<uchar>` (round half to even).
                let (b, g, r) = if s == 0.0 {
                    (v, v, v)
                } else {
                    const SECTORS: [[usize; 3]; 6] = [[1, 3, 0], [1, 0, 2], [3, 0, 1], [0, 2, 1], [0, 1, 3], [2, 1, 0]];
                    let hh = h * hscale;
                    let fl = hh.floor();
                    let f = hh - fl;
                    let sector = (fl as i32).rem_euclid(6) as usize;
                    let tab = [v, v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f))];
                    (tab[SECTORS[sector][0]], tab[SECTORS[sector][1]], tab[SECTORS[sector][2]])
                };
                let to8 = |c: f32| ((c * 255.0).round_ties_even() as i32).clamp(0, 255) as u8;
                (to8(b), to8(g), to8(r))
            };
            row[x * 3] = r;
            row[x * 3 + 1] = g;
            row[x * 3 + 2] = b;
        }
    });
    dst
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
