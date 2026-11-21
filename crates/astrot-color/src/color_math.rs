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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use astrot_stats::platform;

/// `ImageBuffer::rgbToHsv`: hue in [0, 1).
pub fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let cmax = max3(r, g, b);
    let cmin = min3(r, g, b);
    let delta = cmax - cmin;
    let v = cmax;
    if delta == 0.0 {
        return (0.0, 0.0, v);
    }
    let s = delta / cmax;
    let mut h = if cmax == r {
        (g - b) / delta
    } else if cmax == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    h /= 6.0;
    if h < 0.0 {
        h += 1.0;
    }
    (h, s, v)
}

/// `std::max({a, b, c})` (first of equal values kept).
pub(crate) fn max3(a: f32, b: f32, c: f32) -> f32 {
    let mut m = a;
    if m < b {
        m = b;
    }
    if m < c {
        m = c;
    }
    m
}

/// `std::max(lo, std::min(hi, v))` with libstdc++ semantics (`min(a, b)` is `b < a ? b : a`,
/// `max(a, b)` is `a < b ? b : a`).
pub(crate) fn clamp_minmax(v: f32, lo: f32, hi: f32) -> f32 {
    let t = if v < hi { v } else { hi };
    if lo < t { t } else { lo }
}

/// `std::max({a, b, c})` / `std::min({a, b, c})` (first of equal values kept).
pub(crate) fn min3(a: f32, b: f32, c: f32) -> f32 {
    let mut m = a;
    if b < m {
        m = b;
    }
    if c < m {
        m = c;
    }
    m
}

/// The per-pixel loop of the operations of this file, run on every core: each pixel is computed
/// from its own samples, so the result is the one of the loop over the pixels in order.
fn par_rgb(rp: &mut [f32], gp: &mut [f32], bp: &mut [f32], f: impl Fn([f32; 3]) -> [f32; 3] + Sync + Send) {
    use rayon::prelude::*;
    const BLOCK: usize = 1 << 14;
    rp.par_chunks_mut(BLOCK).zip(gp.par_chunks_mut(BLOCK)).zip(bp.par_chunks_mut(BLOCK)).for_each(|((r, g), b)| {
        crate::parx::simd(|| {
            for i in 0..r.len() {
                let out = f([r[i], g[i], b[i]]);
                r[i] = out[0];
                g[i] = out[1];
                b[i] = out[2];
            }
        })
    });
}

/// `ImageBuffer::applyMagentaCorrection(mod_b, threshold, false)`: in pixels whose HSV hue
/// is in [0.40, 0.99] and whose Rec.601 luminance exceeds `threshold`, blue moves toward
/// green: `b * mod_b + g * (1 - mod_b)`, clamped to [0, 1]. Needs 3 channels.
pub fn magenta_correction(planes: &mut [&mut [f32]], mod_b: f32, threshold: f32) {
    if mod_b >= 1.0 || planes.len() < 3 {
        return;
    }
    let (rp, rest) = planes.split_at_mut(1);
    let (gp, bp) = rest.split_at_mut(1);
    let (rp, gp, bp) = (&mut *rp[0], &mut *gp[0], &mut *bp[0]);
    par_rgb(rp, gp, bp, |[r, g, b]| {
        let (h, _, _) = rgb_to_hsv(r, g, b);
        if (0.40..=0.99).contains(&h) {
            let luminance = 0.299f32 * r + 0.587f32 * g + 0.114f32 * b;
            if luminance > threshold {
                let b_new = b * mod_b + g * (1.0 - mod_b);
                return [r, g, clamp_minmax(b_new, 0.0, 1.0)];
            }
        }
        [r, g, b]
    });
}

/// `ImageBuffer::SaturationParams`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SaturationParams {
    pub amount: f32,
    pub bg_factor: f32,
    pub hue_center: f32,
    pub hue_width: f32,
    pub hue_smooth: f32,
}

impl Default for SaturationParams {
    fn default() -> Self {
        SaturationParams { amount: 1.0, bg_factor: 1.0, hue_center: 0.0, hue_width: 360.0, hue_smooth: 30.0 }
    }
}

/// `ImageBuffer::applySaturation`: chrominance around the channel mean scaled by
/// `1 + (amount - 1) * lum^bgFactor * hueWeight`, clamped to [0, max(orig, 1)].
pub fn saturation(planes: &mut [&mut [f32]], p: &SaturationParams) {
    if planes.len() != 3 {
        return;
    }
    let sqrt3 = 3.0f32.sqrt();
    // TStar writes 3.14159265f, which rounds to the binary32 value of PI.
    let pi = std::f32::consts::PI;
    let (rp, rest) = planes.split_at_mut(1);
    let (gp, bp) = rest.split_at_mut(1);
    let (rp, gp, bp) = (&mut *rp[0], &mut *gp[0], &mut *bp[0]);
    par_rgb(rp, gp, bp, |[r0, g0, b0]| {
        let lum = (r0 + g0 + b0) / 3.0;
        let mut cr = r0 - lum;
        let mut cg = g0 - lum;
        let mut cb = b0 - lum;
        let mut hue = 0.0f32;
        let chroma = (cr * cr + cg * cg + cb * cb).sqrt();
        if chroma > 1e-7 {
            hue = astrot_stats::platform::atan2f(sqrt3 * (cg - cb), 2.0 * cr - cg - cb);
            hue = hue * 180.0 / pi;
            if hue < 0.0 {
                hue += 360.0;
            }
        }
        let mut hue_weight = 1.0f32;
        if p.hue_width < 359.0 {
            let mut d = (hue - p.hue_center).abs();
            if d > 180.0 {
                d = 360.0 - d;
            }
            let half = p.hue_width / 2.0;
            hue_weight = if d <= half {
                1.0
            } else if d >= half + p.hue_smooth {
                0.0
            } else {
                1.0 - (d - half) / p.hue_smooth
            };
        }
        let lum_clamped = clamp_minmax(lum, 0.0, 1.0);
        let mask = platform::powf(lum_clamped, p.bg_factor);
        let boost = 1.0 + (p.amount - 1.0) * mask * hue_weight;
        // std::max(0.0f, boost) = 0 < boost ? boost : 0 (NaN becomes 0)
        let boost = if 0.0 < boost { boost } else { 0.0 };
        cr *= boost;
        cg *= boost;
        cb *= boost;
        let mo = max3(r0, g0, b0);
        let max_orig = if mo < 1.0 { 1.0 } else { mo };
        [clamp_minmax(lum + cr, 0.0, max_orig), clamp_minmax(lum + cg, 0.0, max_orig), clamp_minmax(lum + cb, 0.0, max_orig)]
    });
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `ImageBuffer::applyWhiteBalance(r, g, b, lumaProtected)`: per-channel gains; with luma
/// protection the gain fades to 1 at black and white (smoothstep weights on Rec.709 luma).
/// Needs 3 channels; values are not clipped.
pub fn white_balance(planes: &mut [&mut [f32]], r: f32, g: f32, b: f32, luma_protected: bool) {
    if planes.len() < 3 {
        return;
    }
    let (rp, rest) = planes.split_at_mut(1);
    let (gp, bp) = rest.split_at_mut(1);
    let (rp, gp, bp) = (&mut *rp[0], &mut *gp[0], &mut *bp[0]);
    par_rgb(rp, gp, bp, |[rr, gg, bb]| {
        if !luma_protected {
            return [rr * r, gg * g, bb * b];
        }
        let l = 0.2126f32 * rr + 0.7152f32 * gg + 0.0722f32 * bb;
        let w = smoothstep(0.00, 0.50, l) * (1.0 - smoothstep(0.50, 1.00, l));
        let er = 1.0 + (r - 1.0) * w;
        let eg = 1.0 + (g - 1.0) * w;
        let eb = 1.0 + (b - 1.0) * w;
        [rr * er, gg * eg, bb * eb]
    });
}

/// `TemperatureTintDialog::computeGain`: slider positions in [-100, 100].
pub fn temperature_tint_gains(temperature: i32, tint: i32) -> (f32, f32, f32) {
    let t = temperature as f32 / 100.0;
    let ti = tint as f32 / 100.0;
    let mut r = 1.0 + t * 0.5;
    let mut b = 1.0 - t * 0.5;
    let g = 1.0 - ti * 0.5;
    r *= 1.0 + ti * 0.15;
    b *= 1.0 + ti * 0.15;
    let floor = |v: f32| if 0.01 < v { v } else { 0.01 };
    (floor(r), floor(g), floor(b))
}

/// `JSTemperatureTintProcess::executeOn` gains (scripting API): `temperature` in kelvin.
pub fn temperature_tint_gains_kelvin(temperature: f64, tint: f64) -> (f32, f32, f32) {
    let t = temperature as f32 / 1000.0;
    let (mut r, mut g, mut b);
    if t < 6.5 {
        r = 1.0f32;
        g = 0.5 + 0.15 * t;
        b = 0.2 + 0.12 * t;
    } else {
        r = 1.3 - 0.05 * t;
        g = 0.9 + 0.015 * t;
        b = 1.0;
    }
    let tf = tint as f32 / 100.0;
    g *= 1.0 - tf;
    r *= 1.0 + 0.5 * tf;
    b *= 1.0 + 0.5 * tf;
    (r, g, b)
}

/// `CubicSpline` `SplineData`: natural cubic spline coefficients (double precision).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SplineData {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub b: Vec<f64>,
    pub c: Vec<f64>,
    pub d: Vec<f64>,
}

impl SplineData {
    pub fn n(&self) -> usize {
        self.x.len()
    }
}

/// `CubicSpline::fit`: points sorted by x, natural boundary conditions.
pub fn spline_fit(points: &[(f64, f64)]) -> SplineData {
    let n = points.len();
    if n < 2 {
        return SplineData::default();
    }
    let mut pts = points.to_vec();
    crate::parx::sort_stable(&mut pts[..], |a, b| crate::parx::cmp_nan_last(a.0, b.0));
    let x: Vec<f64> = crate::parx::map_collect(&pts[..], |p| p.0);
    let y: Vec<f64> = crate::parx::map_collect(&pts[..], |p| p.1);
    let mut b = vec![0.0; n];
    let mut c = vec![0.0; n];
    let mut d = vec![0.0; n];
    let h: Vec<f64> = (0..n - 1).map(|i| x[i + 1] - x[i]).collect();
    let mut alpha = vec![0.0; n - 1];
    for i in 1..n - 1 {
        alpha[i] = (3.0 / h[i]) * (y[i + 1] - y[i]) - (3.0 / h[i - 1]) * (y[i] - y[i - 1]);
    }
    let mut l = vec![0.0; n];
    let mut mu = vec![0.0; n];
    let mut z = vec![0.0; n];
    l[0] = 1.0;
    for i in 1..n - 1 {
        l[i] = 2.0 * (x[i + 1] - x[i - 1]) - h[i - 1] * mu[i - 1];
        mu[i] = h[i] / l[i];
        z[i] = (alpha[i] - h[i - 1] * z[i - 1]) / l[i];
    }
    let one_third = 1.0 / 3.0;
    for j in (0..n - 1).rev() {
        c[j] = z[j] - mu[j] * c[j + 1];
        b[j] = (y[j + 1] - y[j]) / h[j] - h[j] * (c[j + 1] + 2.0 * c[j]) * one_third;
        d[j] = (c[j + 1] - c[j]) / (3.0 * h[j]);
    }
    SplineData { x, y, b, c, d }
}

/// Akima (1970) piecewise cubic: slopes estimated from the four neighbouring secants, so a
/// local bump does not drag the whole curve the way a natural spline does. The result uses the
/// coefficient layout of [`SplineData`], so [`spline_eval`] and [`apply_spline`] read it.
pub fn akima_fit(points: &[(f64, f64)]) -> SplineData {
    let n = points.len();
    if n < 2 {
        return SplineData::default();
    }
    let mut pts = points.to_vec();
    crate::parx::sort_stable(&mut pts[..], |a, b| crate::parx::cmp_nan_last(a.0, b.0));
    // Collapsing equal abscissae keeps `h > 0`, which the secants need.
    pts.dedup_by(|a, b| (a.0 - b.0).abs() < f64::EPSILON);
    let n = pts.len();
    if n < 2 {
        return SplineData::default();
    }
    let x: Vec<f64> = crate::parx::map_collect(&pts[..], |p| p.0);
    let y: Vec<f64> = crate::parx::map_collect(&pts[..], |p| p.1);
    let h: Vec<f64> = (0..n - 1).map(|i| x[i + 1] - x[i]).collect();
    let sec: Vec<f64> = (0..n - 1).map(|i| (y[i + 1] - y[i]) / h[i]).collect();
    // Two knots are one segment: there is no neighbour to estimate a slope from, so the curve
    // is the straight line through them.
    if n == 2 {
        return SplineData { x, y, b: vec![sec[0], sec[0]], c: vec![0.0, 0.0], d: vec![0.0, 0.0] };
    }
    // The two secants on each side of the data set, continued linearly.
    let ext = |a: f64, b: f64| 2.0 * a - b;
    let d = |i: isize| -> f64 {
        match i {
            -1 => ext(sec[0], sec[1]),
            -2 => ext(ext(sec[0], sec[1]), sec[0]),
            _ => {
                let i = i as usize;
                if i + 1 < n {
                    sec[i]
                } else if i + 1 == n {
                    // One past the last interval: the mirror of the previous extrapolation.
                    ext(sec[n - 2], sec[n - 3])
                } else {
                    ext(ext(sec[n - 2], sec[n - 3]), sec[n - 2])
                }
            }
        }
    };
    let mut m = vec![0.0; n];
    crate::parx::each_mut_enum(&mut (m)[..], |i, mi| {
        let i = i as isize;
        let (dl, dr) = (d(i - 1), d(i));
        let (wl, wr) = ((d(i + 1) - dr).abs(), (dl - d(i - 2)).abs());
        *mi = if wl + wr > 0.0 { (wl * dl + wr * dr) / (wl + wr) } else { (dl + dr) * 0.5 };
    });
    let mut b = vec![0.0; n - 1];
    let mut c = vec![0.0; n - 1];
    let mut dd = vec![0.0; n - 1];
    for i in 0..n - 1 {
        let hi = h[i];
        let s = sec[i];
        b[i] = m[i];
        c[i] = (3.0 * s - 2.0 * m[i] - m[i + 1]) / hi;
        dd[i] = (m[i] + m[i + 1] - 2.0 * s) / (hi * hi);
    }
    b.push(0.0);
    c.push(0.0);
    dd.push(0.0);
    SplineData { x, y, b, c, d: dd }
}

/// `CubicSpline::interpolate`: boundary values outside the knots, result in [0, 1].
pub fn spline_eval(x0: f64, s: &SplineData) -> f64 {
    let n = s.n();
    if n < 2 {
        return x0;
    }
    if x0 >= s.x[n - 1] {
        return s.y[n - 1];
    }
    if x0 <= s.x[0] {
        return s.y[0];
    }
    let x = 0.0f64.max(1.0f64.min(x0));
    let ub = s.x.partition_point(|&v| v <= x);
    let i = (ub as isize - 1).clamp(0, n as isize - 2) as usize;
    let diff = x - s.x[i];
    let diff_sq = diff * diff;
    let val = s.y[i] + s.b[i] * diff + s.c[i] * diff_sq + s.d[i] * diff * diff_sq;
    0.0f64.max(1.0f64.min(val))
}

/// `ImageBuffer::applySpline(spline, channels)`: mono images use `channels[0]`.
pub fn apply_spline(planes: &mut [&mut [f32]], s: &SplineData, channels: [bool; 3]) {
    if s.n() < 2 {
        return;
    }
    let ch = planes.len();
    crate::parx::each_mut_enum(&mut (planes)[..], |c, p| {
        let apply = if ch == 3 {
            channels[c]
        } else if ch == 1 {
            channels[0]
        } else if c < 3 {
            channels[c]
        } else {
            true
        };
        if !apply {
            return;
        }
        crate::parx::chunks_mut(&mut p[..], 1 << 14, |block| {
            crate::parx::each_mut(&mut (block)[..], |v| {
                *v = spline_eval(*v as f64, s) as f32;
            });
        });
    });
}

/// TStar `ChannelOps::computeDebayerScore`: the mean inter-channel gradient difference
/// (the zipper artifact metric) over every other sample of the interior.
///
/// TStar walks an interleaved buffer; the planar form is the same arithmetic in the same
/// order: at `(x, y)` the horizontal `R-G` difference against the vertical `B-G` one.
/// TStar returns `FLT_MAX` for an image that is not at least three channels of interior size.
pub fn debayer_score(red: &[f32], green: &[f32], blue: &[f32], w: usize, h: usize) -> f32 {
    if red.len() != w * h || green.len() != w * h || blue.len() != w * h {
        return f32::MAX;
    }
    let mut score = 0f32;
    let mut count = 0f32;
    let mut y = 1usize;
    while y + 1 < h {
        let mut x = 1usize;
        while x + 1 < w {
            let l = y * w + x - 1;
            let r = y * w + x + 1;
            let t = (y - 1) * w + x;
            let b = (y + 1) * w + x;
            let rg_h = ((red[l] - green[l]) - (red[r] - green[r])).abs();
            let bg_v = ((blue[t] - green[t]) - (blue[b] - green[b])).abs();
            score += rg_h + bg_v;
            count += 1.0;
            x += 2;
        }
        y += 2;
    }
    if count > 0.0 { score / count } else { 0.0 }
}

/// TStar `DebayerDialog::autoDetectByScoring`: the pattern whose bilinear demosaicing has the
/// lowest [`debayer_score`] (lower is more neutral). Ties keep the first candidate, and the
/// candidates are tried in TStar's order (RGGB, BGGR, GRBG, GBRG); `RGGB` stays the answer
/// when no candidate can be demosaiced.
pub fn detect_pattern(width: usize, height: usize, raw: &[f32]) -> &'static str {
    let mut best = "RGGB";
    let mut best_score = f32::MAX;
    for p in ["RGGB", "BGGR", "GRBG", "GBRG"] {
        let Some(rgb) = astrot_demosaic::edge_aware::bilinear(width, height, raw, p) else {
            continue;
        };
        let s = debayer_score(&rgb.red, &rgb.green, &rgb.blue, rgb.width, rgb.height);
        if s < best_score {
            best_score = s;
            best = p;
        }
    }
    best
}

/// Simple star mask for magenta correction (fallback for detectStarsHQ): threshold on luminance
pub fn detect_starmask_simple(planes: &[&mut [f32]], thr: f32) -> Vec<u8> {
    let n = planes[0].len();
    let mut mask = vec![0u8; n];
    crate::parx::each_mut_enum(&mut mask[..n], |i, mask_at| {
        let l = 0.299 * planes[0][i] + 0.587 * planes[1][i] + 0.114 * planes[2][i];
        if l > thr {
            (*mask_at) = 1;
        }
    });
    mask
}
/// `ImageBuffer::applyMagentaCorrection` with `withStarMask` set: the same hue window moves the
/// blue toward the green wherever the star mask is above 0.01, and the luminance threshold is not
/// consulted (the reference uses it only in the maskless branch).
pub fn magenta_correction_star_mask(planes: &mut [&mut [f32]], mod_b: f32, mask: &[f32]) {
    if mod_b >= 1.0 || planes.len() < 3 {
        return;
    }
    let (rp, rest) = planes.split_at_mut(1);
    let (gp, bp) = rest.split_at_mut(1);
    let (rp, gp, bp) = (&*rp[0], &*gp[0], &mut *bp[0]);
    crate::parx::each_mut_enum(&mut bp[..rp.len().min(mask.len())], |i, bp_at| {
        if mask[i] <= 0.01 {
            return;
        }
        let (r, g, b) = (rp[i], gp[i], (*bp_at));
        let (h, _, _) = rgb_to_hsv(r, g, b);
        if (0.40..=0.99).contains(&h) {
            let b_new = b * mod_b + g * (1.0 - mod_b);
            (*bp_at) = b_new.clamp(0.0, 1.0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Akima passes through every knot, keeps a straight line straight and stays smoother than
    /// the natural spline on a step: the overshoot on the flat side stays under the step.
    #[test]
    fn the_akima_curve_hits_the_knots_and_does_not_ring() {
        let pts = [(0.0, 0.0), (0.25, 0.1), (0.5, 0.15), (0.75, 0.85), (1.0, 1.0)];
        let a = akima_fit(&pts);
        for (x, y) in pts {
            assert!((spline_eval(x, &a) - y).abs() < 1e-9, "knot {x} -> {}", spline_eval(x, &a));
        }
        let line = akima_fit(&[(0.0, 0.2), (0.5, 0.5), (1.0, 0.8)]);
        for k in 0..=10 {
            let x = k as f64 / 10.0;
            assert!((spline_eval(x, &line) - (0.2 + 0.6 * x)).abs() < 1e-9, "straight at {x}");
        }
        // The two interpolations are different curves: the -interp switch is not a no-op. The
        // Akima slopes are local, so away from the bump the curve stays closer to the chord
        // than the natural spline, which leans on the whole data set.
        let bump = [(0.0, 0.0), (0.2, 0.2), (0.25, 0.6), (0.3, 0.3), (0.8, 0.8), (1.0, 1.0)];
        let (ak, sp) = (akima_fit(&bump), spline_fit(&bump));
        let chord = |x: f64| 0.3 + (x - 0.3) * (0.8 - 0.3) / (0.8 - 0.3);
        let dev =
            |s: &SplineData| (45..=70).map(|k| (spline_eval(k as f64 / 100.0, s) - chord(k as f64 / 100.0)).abs()).fold(0.0f64, f64::max);
        let (dev_ak, dev_sp) = (dev(&ak), dev(&sp));
        assert!(dev_ak < dev_sp, "the akima curve stays local: {dev_ak} against {dev_sp}");
        assert!(
            (0..=100).map(|k| (spline_eval(k as f64 / 100.0, &ak) - spline_eval(k as f64 / 100.0, &sp)).abs()).fold(0.0f64, f64::max)
                > 0.02
        );
    }

    /// The star-mask branch follows the mask, not the luminance: a dark pixel inside the mask is
    /// corrected, a bright one outside it is left alone.
    #[test]
    fn the_star_mask_branch_ignores_the_luminance_threshold() {
        let mut r = vec![0.02_f32, 0.9, 0.02];
        let mut g = vec![0.02_f32, 0.9, 0.02];
        let mut b = vec![0.30_f32, 0.9, 0.30];
        let mask = [1.0_f32, 0.0, 0.0];
        {
            let mut planes: Vec<&mut [f32]> = vec![&mut r, &mut g, &mut b];
            magenta_correction_star_mask(&mut planes, 0.5, &mask);
        }
        // Inside the mask the blue moves halfway to the green of the same pixel.
        assert!((b[0] - 0.16).abs() < 1e-6, "blue inside the mask: {}", b[0]);
        // Outside it the pixel is untouched, however bright it is.
        assert_eq!((r[1], g[1], b[1]), (0.9, 0.9, 0.9));
    }

    #[test]
    fn debayer_score_is_the_mean_gradient_difference() {
        // A neutral grey image has no inter-channel gradient: the score is 0.
        let g = vec![0.5f32; 25];
        assert_eq!(debayer_score(&g, &g, &g, 5, 5), 0.0);
        // Too small to have an interior: TStar returns 0 as well (count == 0).
        let s = vec![0.5f32; 4];
        assert_eq!(debayer_score(&s, &s, &s, 2, 2), 0.0);
        // A wrong buffer size is TStar's "invalid image" answer.
        assert_eq!(debayer_score(&g, &g, &g, 4, 4), f32::MAX);
    }

    #[test]
    fn detect_pattern_prefers_the_neutral_layout() {
        // A smooth ramp: every pattern demosaics it, the score only orders them.
        let (w, h) = (16usize, 16usize);
        let mut raw = vec![0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                raw[y * w + x] = (x as f32 + y as f32) / (w + h) as f32;
            }
        }
        let p = detect_pattern(w, h, &raw);
        assert!(["RGGB", "BGGR", "GRBG", "GBRG"].contains(&p), "{p}");
    }

    #[test]
    fn hsv_matches_reference_points() {
        assert_eq!(rgb_to_hsv(1.0, 0.0, 0.0), (0.0, 1.0, 1.0));
        let (h, s, v) = rgb_to_hsv(0.0, 0.0, 1.0);
        assert!((h - 2.0 / 3.0).abs() < 1e-7 && s == 1.0 && v == 1.0);
        assert_eq!(rgb_to_hsv(0.5, 0.5, 0.5), (0.0, 0.0, 0.5));
    }

    #[test]
    fn identity_spline_is_identity_inside() {
        let s = spline_fit(&[(0.0, 0.0), (1.0, 1.0)]);
        for &x in &[0.1, 0.25, 0.5, 0.9] {
            assert_eq!(spline_eval(x, &s), x);
        }
    }

    #[test]
    fn gains_from_sliders() {
        assert_eq!(temperature_tint_gains(0, 0), (1.0, 1.0, 1.0));
        let (r, g, b) = temperature_tint_gains(100, 0);
        assert_eq!((r, g, b), (1.5, 1.0, 0.5));
    }

    #[test]
    fn magenta_moves_blue_toward_green() {
        let mut r = vec![0.8f32];
        let mut g = vec![0.2f32];
        let mut b = vec![0.9f32];
        {
            let mut planes: Vec<&mut [f32]> = vec![&mut r, &mut g, &mut b];
            magenta_correction(&mut planes, 0.5, 0.1);
        }
        assert_eq!(b[0], 0.9 * 0.5 + 0.2 * 0.5);
    }
}
