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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use crate::color_math::{max3, min3};
use crate::wavescale::{lab_to_rgb, rgb_to_lab};

/// `Y_MIN`, `Y_MAX`, `Y_NEUT` and `N_CURVE` of the tool.
pub const Y_MIN: f32 = 0.0;
pub const Y_MAX: f32 = 3.0;
pub const Y_NEUT: f32 = 1.0;
pub const N_CURVE: usize = 4096;

/// `_DEFAULT_POINTS`: the neutral curve, red at both ends.
pub const DEFAULT_POINTS: [(f64, f64); 7] =
    [(0.0, 1.0), (1.0 / 6.0, 1.0), (2.0 / 6.0, 1.0), (3.0 / 6.0, 1.0), (4.0 / 6.0, 1.0), (5.0 / 6.0, 1.0), (1.0, 1.0)];

/// `scipy.interpolate.PchipInterpolator` through `points`, sampled at `n` evenly spaced
/// abscissae on `[0, 1]` and clamped to `[Y_MIN, Y_MAX]`.
///
/// The monotone cubic Hermite slopes are the Fritsch-Carlson ones: the weighted harmonic mean
/// of the two neighbouring secants inside the interval, zero where the secants change sign,
/// and the one-sided three point estimate at the ends, flattened when it would overshoot and
/// limited to three times the first secant when the data changes direction. Duplicate
/// abscissae are nudged forward, as the tool does before handing the points to scipy.
pub fn pchip_lut(points: &[(f64, f64)], n: usize) -> Vec<f32> {
    let n = n.max(2);
    let mut xs: Vec<f64> = crate::parx::map_collect(points, |p| p.0);
    let ys: Vec<f64> = crate::parx::map_collect(points, |p| p.1);
    if xs.len() < 2 {
        // A single point is a constant curve (scipy refuses it; the tool would raise).
        let v = ys.first().copied().unwrap_or(1.0);
        return vec![v.clamp(f64::from(Y_MIN), f64::from(Y_MAX)) as f32; n];
    }
    for i in 1..xs.len() {
        if xs[i] <= xs[i - 1] {
            xs[i] = xs[i - 1] + 1e-9;
        }
    }
    let h: Vec<f64> = xs.windows(2).map(|w| w[1] - w[0]).collect();
    let delta: Vec<f64> = crate::parx::collect_range(h.len(), |k| (ys[k + 1] - ys[k]) / h[k]);
    let m = xs.len();
    let mut d = vec![0.0f64; m];
    // Interior nodes: weighted harmonic mean, zero where the secants do not agree in sign.
    for k in 1..m - 1 {
        let (d0, d1) = (delta[k - 1], delta[k]);
        if d0 * d1 <= 0.0 {
            d[k] = 0.0;
            continue;
        }
        let w1 = 2.0 * h[k] + h[k - 1];
        let w2 = h[k] + 2.0 * h[k - 1];
        d[k] = (w1 + w2) / (w1 / d0 + w2 / d1);
    }
    if m == 2 {
        // Two points are a line: the slope is the secant at both ends.
        d[0] = delta[0];
        d[1] = delta[0];
    } else {
        d[0] = edge_case(h[0], h[1], delta[0], delta[1]);
        d[m - 1] = edge_case(h[m - 2], h[m - 3], delta[m - 2], delta[m - 3]);
    }
    let mut lut = Vec::with_capacity(n);
    let last = (n - 1) as f64;
    for i in 0..n {
        let x = i as f64 / last;
        // Locate the interval; the clamp keeps the ends inside the first and last spans.
        let k = match xs.windows(2).position(|w| x < w[1]) {
            Some(k) => k,
            None => m - 2,
        };
        let t = (x - xs[k]) / h[k];
        let (t2, t3) = (t * t, t * t * t);
        let y = (2.0 * t3 - 3.0 * t2 + 1.0) * ys[k]
            + (t3 - 2.0 * t2 + t) * h[k] * d[k]
            + (-2.0 * t3 + 3.0 * t2) * ys[k + 1]
            + (t3 - t2) * h[k] * d[k + 1];
        lut.push(y.clamp(f64::from(Y_MIN), f64::from(Y_MAX)) as f32);
    }
    lut
}

/// scipy's `_edge_case`: the one-sided three point slope at the ends of the spline.
fn edge_case(h0: f64, h1: f64, m0: f64, m1: f64) -> f64 {
    let mut d = ((2.0 * h0 + h1) * m0 - h0 * m1) / (h0 + h1);
    if d.signum() != m0.signum() {
        d = 0.0;
    } else if m0.signum() != m1.signum() && d.abs() > 3.0 * m0.abs() {
        d = 3.0 * m0;
    }
    d
}

/// Applies a multiplier curve to a LUT sample index taken from a normalised hue.
#[inline]
fn multiplier(lut: &[f32], hue_norm: f32) -> f32 {
    let idx = ((hue_norm * (lut.len() as f32 - 1.0)) as i32).clamp(0, lut.len() as i32 - 1) as usize;
    lut[idx]
}

/// `colorsys.hsv_to_rgb` on the same hue convention as [`crate::color_math::rgb_to_hsv`].
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    if s <= 0.0 {
        return (v, v, v);
    }
    let h6 = (h - h.floor()) * 6.0;
    let i = h6.floor();
    let f = h6 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match i as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

/// Mode `Saturation`: the HSV saturation of every pixel is multiplied by the curve value of its
/// hue and clipped to `[0, 1]`. Needs three planes of the same length.
pub fn satchroma_hsv(planes: &mut [&mut [f32]], lut: &[f32]) {
    if planes.len() < 3 || lut.is_empty() {
        return;
    }
    let (rp, rest) = planes.split_at_mut(1);
    let (gp, bp) = rest.split_at_mut(1);
    let (rp, gp, bp) = (&mut *rp[0], &mut *gp[0], &mut *bp[0]);
    crate::parx::each_mut_enum3(rp, gp, bp, |_, r_out, g_out, b_out| {
        let (r, g, b) = (*r_out, *g_out, *b_out);
        let cmax = max3(r, g, b);
        let cmin = min3(r, g, b);
        let delta = cmax - cmin;
        if delta == 0.0 {
            return;
        }
        let s = delta / cmax;
        let mut h = if cmax == r {
            (g - b) / delta
        } else if cmax == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        h = (h / 6.0).rem_euclid(1.0);
        let s2 = (s * multiplier(lut, h)).clamp(0.0, 1.0);
        let (r2, g2, b2) = hsv_to_rgb(h, s2, cmax);
        *r_out = r2.clamp(0.0, 1.0);
        *g_out = g2.clamp(0.0, 1.0);
        *b_out = b2.clamp(0.0, 1.0);
    });
}

/// Mode `Chroma`: the `a*` and `b*` of CIE L\*a\*b\* are multiplied by the curve value of the
/// chrominance hue, `atan2(b*, a*) / 2pi` wrapped to `[0, 1)`. Lightness is untouched.
pub fn satchroma_lab(planes: &mut [&mut [f32]], lut: &[f32]) {
    if planes.len() < 3 || lut.is_empty() {
        return;
    }
    let (rp, rest) = planes.split_at_mut(1);
    let (gp, bp) = rest.split_at_mut(1);
    let (rp, gp, bp) = (&mut *rp[0], &mut *gp[0], &mut *bp[0]);
    crate::parx::each_mut_enum3(rp, gp, bp, |_, r_out, g_out, b_out| {
        let (l, a, b) = rgb_to_lab(*r_out, *g_out, *b_out);
        let hue = (b.atan2(a) / std::f32::consts::TAU).rem_euclid(1.0);
        let m = multiplier(lut, hue);
        let (r2, g2, b2) = lab_to_rgb(l, a * m, b * m);
        *r_out = r2;
        *g_out = g2;
        *b_out = b2;
    });
}

/// `luminancerecombine._boost_saturation`: the HSV saturation is multiplied by `1 + amount` and
/// clipped, so the hue does not drift. `-1` is a greyscale frame, `0` is the identity.
pub fn boost_saturation(planes: &mut [&mut [f32]], amount: f32) {
    if amount.abs() < 1e-4 || planes.len() < 3 {
        return;
    }
    let factor = 1.0 + amount;
    let (rp, rest) = planes.split_at_mut(1);
    let (gp, bp) = rest.split_at_mut(1);
    let (rp, gp, bp) = (&mut *rp[0], &mut *gp[0], &mut *bp[0]);
    crate::parx::each_mut_enum3(rp, gp, bp, |_, r_out, g_out, b_out| {
        let (r, g, b) = (*r_out, *g_out, *b_out);
        let cmax = max3(r, g, b);
        let cmin = min3(r, g, b);
        let delta = cmax - cmin;
        if delta == 0.0 {
            return;
        }
        let s = delta / cmax;
        let mut h = if cmax == r {
            (g - b) / delta
        } else if cmax == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        h = (h / 6.0).rem_euclid(1.0);
        let (r2, g2, b2) = hsv_to_rgb(h, (s * factor).clamp(0.0, 1.0), cmax);
        *r_out = r2.clamp(0.0, 1.0);
        *g_out = g2.clamp(0.0, 1.0);
        *b_out = b2.clamp(0.0, 1.0);
    });
}

/// `luminancerecombine._chrominance_nr`: only the chrominance is blurred, in BT.601 YCbCr, with a
/// Gaussian of `sigma` pixels (`1.402`, `0.34414`, `0.71414`, `1.772` for the way back). The
/// luminance is copied through untouched, so the detail of the frame survives.
pub fn chrominance_nr(planes: &mut [&mut [f32]], w: usize, h: usize, sigma: f32) {
    if sigma < 0.1 || planes.len() < 3 || w == 0 || h == 0 {
        return;
    }
    let n = w * h;
    let mut y = vec![0.0f32; n];
    let mut cb = vec![0.0f32; n];
    let mut cr = vec![0.0f32; n];
    crate::parx::each_mut_enum3(&mut y[..n], &mut cb[..n], &mut cr[..n], |i, y_at, cb_at, cr_at| {
        let (r, g, b) = (planes[0][i], planes[1][i], planes[2][i]);
        (*y_at) = 0.299 * r + 0.587 * g + 0.114 * b;
        (*cb_at) = -0.168_75 * r - 0.331_26 * g + 0.5 * b + 0.5;
        (*cr_at) = 0.5 * r - 0.418_69 * g - 0.081_31 * b + 0.5;
    });
    let cb = crate::wavescale::gauss_blur(&cb, w, h, f64::from(sigma));
    let cr = crate::wavescale::gauss_blur(&cr, w, h, f64::from(sigma));
    for i in 0..n {
        let (cbs, crs) = (cb[i] - 0.5, cr[i] - 0.5);
        let r = y[i] + 1.402 * crs;
        let g = y[i] - 0.344_14 * cbs - 0.714_14 * crs;
        let b = y[i] + 1.772 * cbs;
        planes[0][i] = r.clamp(0.0, 1.0);
        planes[1][i] = g.clamp(0.0, 1.0);
        planes[2][i] = b.clamp(0.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn neutral_planes() -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let red = vec![0.8f32, 0.1, 0.5, 0.9];
        let green = vec![0.1f32, 0.6, 0.2, 0.9];
        let blue = vec![0.1f32, 0.1, 0.7, 0.9];
        (red, green, blue)
    }

    #[test]
    fn a_neutral_curve_leaves_the_saturation_and_the_chrominance_alone() {
        let lut = pchip_lut(&DEFAULT_POINTS, N_CURVE);
        assert!(lut.iter().all(|v| (v - 1.0).abs() < 1e-6), "{lut:?}");
        let (r, g, b) = neutral_planes();
        let (mut r2, mut g2, mut b2) = (r.clone(), g.clone(), b.clone());
        satchroma_hsv(&mut [&mut r2, &mut g2, &mut b2], &lut);
        for i in 0..r.len() {
            assert!((r2[i] - r[i]).abs() < 1e-5 && (g2[i] - g[i]).abs() < 1e-5 && (b2[i] - b[i]).abs() < 1e-5);
        }
        // The L*a*b* round trip is exact up to the precision of the transform: a neutral LUT
        // gives back the same colour.
        let (mut r3, mut g3, mut b3) = (r, g, b);
        satchroma_lab(&mut [&mut r3, &mut g3, &mut b3], &lut);
        for i in 0..4 {
            assert!((r3[i] - r2[i]).abs() < 2e-3 && (g3[i] - g2[i]).abs() < 2e-3 && (b3[i] - b2[i]).abs() < 2e-3);
        }
    }

    #[test]
    fn the_lut_is_monotone_between_increasing_points_and_clamped() {
        let lut = pchip_lut(&[(0.0, 0.0), (0.5, 1.5), (1.0, 4.0)], 64);
        assert_eq!(lut.len(), 64);
        assert!((lut[0] - Y_MIN).abs() < 1e-6);
        assert!((lut[63] - Y_MAX).abs() < 1e-6, "the top is clamped to three: {}", lut[63]);
        assert!(lut[32] > 1.4 && lut[32] < 1.6, "the middle point is honoured: {}", lut[32]);
        // Monotone data give a monotone spline: no overshoot at the ends.
        assert!(lut.windows(2).all(|w| w[1] >= w[0]), "{lut:?}");
        // A flat point interrupts the increase without overshooting below it.
        let flat = pchip_lut(&[(0.0, 0.5), (0.25, 0.5), (0.75, 2.0), (1.0, 2.0)], 32);
        assert!(flat.windows(2).all(|w| w[1] >= w[0] - 1e-6), "{flat:?}");
        assert!(flat.iter().all(|&v| (0.5..=2.0).contains(&v)), "{flat:?}");
    }

    #[test]
    fn a_hue_selective_curve_weighs_only_the_hues_it_names() {
        // Red is double, everything else neutral.
        let lut = pchip_lut(&[(0.0, 2.0), (0.2, 1.0), (0.8, 1.0), (1.0, 2.0)], N_CURVE);
        let (mut r, mut g, mut b) = (vec![0.6f32], vec![0.2f32], vec![0.2f32]);
        satchroma_hsv(&mut [&mut r, &mut g, &mut b], &lut);
        let (h, s, v) = crate::color_math::rgb_to_hsv(0.6, 0.2, 0.2);
        let (rh, rs, rv) = crate::color_math::rgb_to_hsv(r[0], g[0], b[0]);
        assert!((rh - h).abs() < 1e-5, "the hue does not move");
        assert!((rv - v).abs() < 1e-5, "the value does not move");
        assert!((rs - (s * 2.0).min(1.0)).abs() < 1e-4, "the saturation follows the curve: {rs} {}", s * 2.0);
        // A green pixel at a quarter of the hue circle is left alone.
        let (mut r2, mut g2, mut b2) = (vec![0.2f32], vec![0.6f32], vec![0.2f32]);
        satchroma_hsv(&mut [&mut r2, &mut g2, &mut b2], &lut);
        assert!((r2[0] - 0.2).abs() < 1e-4 && (g2[0] - 0.6).abs() < 1e-4 && (b2[0] - 0.2).abs() < 1e-4);
    }

    #[test]
    fn the_saturation_boost_scales_the_saturation_and_keeps_the_hue() {
        let (mut r, mut g, mut b) = (vec![0.6f32], vec![0.3f32], vec![0.2f32]);
        let before = crate::color_math::rgb_to_hsv(0.6, 0.3, 0.2);
        boost_saturation(&mut [&mut r, &mut g, &mut b], 1.0);
        let after = crate::color_math::rgb_to_hsv(r[0], g[0], b[0]);
        assert!((after.0 - before.0).abs() < 1e-5, "the hue does not drift");
        assert!((after.1 - (before.1 * 2.0).min(1.0)).abs() < 1e-4, "{} {}", after.1, before.1);
        // Minus one is a greyscale frame, and a neutral amount leaves the pixels alone.
        let (mut r2, mut g2, mut b2) = (vec![0.6f32], vec![0.3f32], vec![0.2f32]);
        boost_saturation(&mut [&mut r2, &mut g2, &mut b2], -1.0);
        assert!((r2[0] - g2[0]).abs() < 1e-6 && (g2[0] - b2[0]).abs() < 1e-6);
        let (mut r3, mut g3, mut b3) = (vec![0.6f32], vec![0.3f32], vec![0.2f32]);
        boost_saturation(&mut [&mut r3, &mut g3, &mut b3], 0.0);
        assert_eq!((r3[0], g3[0]), (0.6, 0.3));
    }

    #[test]
    fn the_chrominance_blur_leaves_the_luminance_where_it_is() {
        let (w, h) = (9usize, 9usize);
        let mut r = vec![0.2f32; w * h];
        let mut g = vec![0.2f32; w * h];
        let mut b = vec![0.2f32; w * h];
        // A chrominance step in the middle with no luminance step: only the colour moves.
        for i in 0..w * h {
            if i % 9 < 4 {
                r[i] = 0.4;
                g[i] = 0.2;
                b[i] = 0.1;
            } else {
                r[i] = 0.1;
                g[i] = 0.2;
                b[i] = 0.3;
            }
        }
        let lum_before: Vec<f32> = (0..w * h).map(|i| 0.299 * r[i] + 0.587 * g[i] + 0.114 * b[i]).collect();
        chrominance_nr(&mut [&mut r, &mut g, &mut b], w, h, 2.0);
        let lum_after: Vec<f32> = (0..w * h).map(|i| 0.299 * r[i] + 0.587 * g[i] + 0.114 * b[i]).collect();
        for i in 0..w * h {
            assert!((lum_before[i] - lum_after[i]).abs() < 2e-3, "the luminance survives at {i}");
        }
        // The step is spread over the boundary: a pixel just across it is no longer the extreme.
        let (left, right) = (4 * 9 + 3, 4 * 9 + 4);
        assert!(r[left] < 0.4 - 1e-3 && r[right] > 0.1 + 1e-3, "{} {}", r[left], r[right]);
    }

    #[test]
    fn the_lab_mode_scales_the_chrominance_around_the_lightness() {
        let lut = vec![0.0f32; N_CURVE];
        let (mut r, mut g, mut b) = (vec![0.7f32], vec![0.3f32], vec![0.2f32]);
        let before = rgb_to_lab(0.7, 0.3, 0.2);
        satchroma_lab(&mut [&mut r, &mut g, &mut b], &lut);
        let after = rgb_to_lab(r[0], g[0], b[0]);
        assert!((after.1.abs() < 1e-3 && after.2.abs() < 1e-3), "no chrominance left: {after:?}");
        assert!((after.0 - before.0).abs() < 1e-3, "the lightness is untouched: {after:?} {before:?}");
        // And a doubling moves a and b by two, within the gamut clamp.
        let lut2 = vec![2.0f32; N_CURVE];
        let (mut r2, mut g2, mut b2) = (vec![0.7f32], vec![0.3f32], vec![0.2f32]);
        satchroma_lab(&mut [&mut r2, &mut g2, &mut b2], &lut2);
        let more = rgb_to_lab(r2[0], g2[0], b2[0]);
        assert!(more.1.abs() > before.1.abs() && more.2.abs() > before.2.abs(), "{more:?} {before:?}");
    }
}
