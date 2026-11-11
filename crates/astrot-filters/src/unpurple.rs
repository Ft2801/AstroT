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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

pub const INV_USHRT_MAX_SINGLE: f32 = 0.000_015_259_022;

/// the engine `rgb_to_hsvf`: hue, saturation and value in `[0, 1]` (hue wraps negative values).
pub fn rgb_to_hsvf(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    // the engine `max` / `min` macros: `a > b ? a : b`, `a < b ? a : b`.
    let mx = |a: f32, b: f32| if a > b { a } else { b };
    let mn = |a: f32, b: f32| if a < b { a } else { b };
    let cmax = mx(mx(r, g), b);
    let cmin = mn(mn(r, g), b);
    let delta = cmax - cmin;
    let v = cmax;
    if delta == 0.0 {
        return (0.0, 0.0, v);
    }
    let s = delta / cmax;
    let mut h = if cmax == r {
        ((g - b) / delta) / 6.0
    } else if cmax == g {
        (((b - r) / delta) + 2.0) / 6.0
    } else {
        (((r - g) / delta) + 4.0) / 6.0
    };
    if h < 0.0 {
        h += 1.0;
    }
    (h, s, v)
}

/// the engine `is_purple`.
pub fn is_purple(r: f32, g: f32, b: f32) -> bool {
    let (h, s, v) = rgb_to_hsvf(r, g, b);
    (0.40..=0.99).contains(&h) && s >= 0.0 && v >= 0.0
}

/// New blue value of one pixel, or `None` when the pixel is left alone. `in_mask` is the star
/// mask sample when a mask is used.
fn modify(red: f32, green: f32, blue: f32, in_mask: Option<bool>, mod_b: f64, thresh: f64) -> Option<f32> {
    let luminance = 0.299f32 * red + 0.587f32 * green + 0.114f32 * blue;
    if !is_purple(red, green, blue) {
        return None;
    }
    let selected = match in_mask {
        Some(m) => m,
        None => f64::from(luminance) > thresh,
    };
    if !selected || mod_b >= 1.0 {
        return None;
    }
    let m = mod_b as f32;
    let target_blue = green * (0.587f32 / 0.114f32);
    let blue = blue * m + target_blue * (1.0 - m);
    let luminance_factor = green;
    Some(blue * (m * luminance_factor + m))
}

/// C conversion of a float to `WORD` as GCC emits it on x86-64: `cvttss2si` to a 32-bit
/// integer (`0x80000000` for NaN and out-of-range values), then the low 16 bits.
pub fn c_float_to_word(v: f32) -> u16 {
    let i = if v.is_nan() || !(-2_147_483_648.0..2_147_483_648.0).contains(&v) { i32::MIN } else { v as i32 };
    i as u16
}

/// `unpurple` on float planes. `mask`, when given, has one entry per pixel.
pub fn unpurple_f32(r: &[f32], g: &[f32], b: &mut [f32], mask: Option<&[bool]>, mod_b: f64, thresh: f64) {
    if mod_b >= 1.0 {
        return;
    }
    let n = r.len().min(g.len()).min(b.len());
    crate::parx::each_mut_enum(&mut b[..n], |i, b_at| {
        let m = mask.map(|m| m.get(i).copied().unwrap_or(false));
        if let Some(nb) = modify(r[i], g[i], *b_at, m, mod_b, thresh) {
            (*b_at) = nb;
        }
    });
}

/// `unpurple` on 16-bit planes (`DATA_USHORT`).
pub fn unpurple_u16(r: &[u16], g: &[u16], b: &mut [u16], mask: Option<&[bool]>, mod_b: f64, thresh: f64) {
    if mod_b >= 1.0 {
        return;
    }
    let n = r.len().min(g.len()).min(b.len());
    crate::parx::each_mut_enum(&mut b[..n], |i, b_at| {
        let red = f32::from(r[i]) * INV_USHRT_MAX_SINGLE;
        let green = f32::from(g[i]) * INV_USHRT_MAX_SINGLE;
        let blue = f32::from(*b_at) * INV_USHRT_MAX_SINGLE;
        let m = mask.map(|m| m.get(i).copied().unwrap_or(false));
        if let Some(nb) = modify(red, green, blue, m, mod_b, thresh) {
            (*b_at) = c_float_to_word(nb * 65535.0);
        }
    });
}

/// Star used by [`binary_star_mask`]: position as the engine's `psf_star` (`ypos` from the top of
/// the display) and the FWHM in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaskStar {
    /// `xpos`.
    pub xpos: f64,
    /// `ypos` (display order, from the top).
    pub ypos: f64,
    /// `fwhmx` in pixels.
    pub fwhmx: f64,
    /// `fwhmy` in pixels.
    pub fwhmy: f64,
}

/// `generate_binary_starmask`: a disc per star whose diameter grows with `threshold`, in
/// the engine's memory order.
pub fn binary_star_mask(stars: &[MaskStar], dimx: usize, dimy: usize, threshold: f64) -> Vec<bool> {
    let mut mask = vec![false; dimx * dimy];
    let (dx_i, dy_i) = (dimx as i64, dimy as i64);
    for s in stars {
        let widest = if s.fwhmx > s.fwhmy { s.fwhmx } else { s.fwhmy };
        let mut size = (2.0 * widest) as i32;
        let base_fringe = 10.0;
        let fringe = base_fringe + threshold * f64::from(size).powf(1.5);
        size = (f64::from(size) * f64::from(size) + fringe * fringe).sqrt() as i32;
        if size % 2 == 0 {
            size += 1;
        }
        let half_i = f64::from(size / 2);
        let x0 = (s.xpos - half_i) as i64;
        let y0 = ((dimy as f64 - s.ypos) - half_i) as i64;
        let half = f64::from(size) / 2.0;
        for y in 0..i64::from(size) {
            for x in 0..i64::from(size) {
                let (px, py) = (x0 + x, y0 + y);
                if px >= 0 && px < dx_i && py >= 0 && py < dy_i {
                    let dx = x as f64 - half;
                    let dy = y as f64 - half;
                    if (dx * dx + dy * dy).sqrt() <= half {
                        mask[(py * dx_i + px) as usize] = true;
                    }
                }
            }
        }
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_matches_the_reference_branches() {
        assert_eq!(rgb_to_hsvf(0.5, 0.5, 0.5), (0.0, 0.0, 0.5));
        let (h, s, v) = rgb_to_hsvf(1.0, 0.0, 0.0);
        assert_eq!((h, s, v), (0.0, 1.0, 1.0));
        let (h, _, _) = rgb_to_hsvf(0.0, 0.0, 1.0);
        assert!((h - 4.0 / 6.0).abs() < 1e-7);
        // magenta: red is the maximum and g - b < 0 wraps the hue
        let (h, _, _) = rgb_to_hsvf(1.0, 0.0, 0.5);
        assert!((h - (1.0 - 0.5 / 6.0)).abs() < 1e-6);
        assert!(is_purple(0.2, 0.1, 0.6));
        assert!(!is_purple(0.6, 0.3, 0.1));
    }

    #[test]
    fn word_conversion_wraps_like_cvttss2si() {
        assert_eq!(c_float_to_word(65535.9), 65535);
        assert_eq!(c_float_to_word(65536.0), 0);
        assert_eq!(c_float_to_word(70000.0), 70000u32 as u16);
        assert_eq!(c_float_to_word(-1.5), 0xffff);
        assert_eq!(c_float_to_word(f32::NAN), 0);
        assert_eq!(c_float_to_word(3e9), 0);
    }

    #[test]
    fn filter_leaves_dim_or_non_purple_pixels() {
        let r = [0.02f32, 0.6, 0.3];
        let g = [0.03f32, 0.3, 0.2];
        let mut b = [0.04f32, 0.1, 0.9];
        unpurple_f32(&r, &g, &mut b, None, 0.5, 0.1);
        assert_eq!(b[0], 0.04);
        assert_eq!(b[1], 0.1);
        let target = 0.2f32 * (0.587f32 / 0.114f32);
        let expect = (0.9f32 * 0.5 + target * 0.5) * (0.5 * 0.2 + 0.5);
        assert_eq!(b[2], expect);
        let mut b2 = [0.04f32, 0.1, 0.9];
        unpurple_f32(&r, &g, &mut b2, None, 1.0, 0.0);
        assert_eq!(b2, [0.04, 0.1, 0.9]);
    }

    #[test]
    fn mask_discs_are_odd_and_centred() {
        let stars = [MaskStar { xpos: 20.0, ypos: 10.0, fwhmx: 2.0, fwhmy: 3.0 }];
        let m = binary_star_mask(&stars, 40, 30, 0.0);
        // size = trunc(sqrt(36 + 100)) = 11; disc around (20, 30 - 10) in memory order
        assert!(m[20 * 40 + 20]);
        assert!(!m[0]);
        let count = m.iter().filter(|&&v| v).count();
        assert!(count > 60 && count < 121, "{count}");
    }
}
