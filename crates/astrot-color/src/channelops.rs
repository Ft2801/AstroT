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

use crate::color_math::{SplineData, max3, min3, spline_eval};

/// `ChannelOps::LumaMethod` (same discriminants as the C++ enum).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LumaMethod {
    Rec709 = 0,
    Rec601 = 1,
    Rec2020 = 2,
    Average = 3,
    Max = 4,
    Median = 5,
    Snr = 6,
    Custom = 7,
}

impl LumaMethod {
    pub fn from_index(i: i64) -> Option<Self> {
        Some(match i {
            0 => Self::Rec709,
            1 => Self::Rec601,
            2 => Self::Rec2020,
            3 => Self::Average,
            4 => Self::Max,
            5 => Self::Median,
            6 => Self::Snr,
            7 => Self::Custom,
            _ => return None,
        })
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.to_ascii_lowercase().as_str() {
            "rec709" | "709" => Self::Rec709,
            "rec601" | "601" => Self::Rec601,
            "rec2020" | "2020" => Self::Rec2020,
            "average" | "avg" | "mean" => Self::Average,
            "max" => Self::Max,
            "median" => Self::Median,
            "snr" => Self::Snr,
            "custom" => Self::Custom,
            _ => return None,
        })
    }
}

/// `ChannelOps::ColorSpaceMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSpaceMode {
    Hsl = 0,
    Hsv = 1,
    CieLab = 2,
}

impl ColorSpaceMode {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.to_ascii_lowercase().as_str() {
            "hsl" | "0" => Self::Hsl,
            "hsv" | "1" => Self::Hsv,
            "lab" | "cielab" | "2" => Self::CieLab,
            _ => return None,
        })
    }
}

/// Value `std::nth_element` leaves at position `k` (the k-th smallest).
fn nth(v: &mut [f32], k: usize) -> f32 {
    let (_, x, _) = v.select_nth_unstable_by(k, |a, b| crate::parx::cmp_nan_last(a, b));
    *x
}

/// `ChannelOps::estimateNoiseSigma`: per channel `1.4826 x MAD` of every 4th pixel of every
/// 4th row (every pixel below 10 px), floored at 1e-12.
pub fn estimate_noise_sigma(planes: &[&[f32]], w: usize, h: usize) -> Vec<f32> {
    let step = if w < 10 || h < 10 { 1 } else { 4 };
    crate::parx::tasks(planes, |p| {
        let mut sub = crate::parx::gather_rows(h.div_ceil(step), w, |k, out| out.extend((0..w).step_by(step).map(|x| p[k * step * w + x])));
        if sub.is_empty() {
            return 1e-5;
        }
        let n = sub.len();
        let med = nth(&mut sub, n / 2);
        let mut dev: Vec<f32> = crate::parx::map_collect(&sub[..], |v| (v - med).abs());
        let mad = nth(&mut dev, n / 2);
        let sigma = 1.4826f32 * mad;
        if sigma < 1e-12 { 1e-12 } else { sigma }
    })
}

fn luma_weights(method: LumaMethod, custom: &[f32]) -> [f32; 3] {
    if method == LumaMethod::Custom && custom.len() >= 3 {
        return [custom[0], custom[1], custom[2]];
    }
    match method {
        LumaMethod::Rec601 => [0.299, 0.587, 0.114],
        LumaMethod::Rec2020 => [0.2627, 0.6780, 0.0593],
        LumaMethod::Average => [0.3333, 0.3333, 0.3333],
        _ => [0.2126, 0.7152, 0.0722],
    }
}

/// `ChannelOps::computeLuminance`: one plane in [0, 1]. `custom_noise` is used by the SNR
/// method when it has one value per channel (otherwise the noise is estimated).
pub fn compute_luminance(
    planes: &[&[f32]],
    w: usize,
    h: usize,
    method: LumaMethod,
    custom_weights: &[f32],
    custom_noise: &[f32],
) -> Vec<f32> {
    let c = planes.len();
    let n = w * h;
    if c == 1 {
        return planes[0][..n].to_vec();
    }
    let mut weights = vec![0.0f32; c];
    match method {
        LumaMethod::Max | LumaMethod::Median => {}
        LumaMethod::Snr => {
            let sigmas = if custom_noise.len() == c { custom_noise.to_vec() } else { estimate_noise_sigma(planes, w, h) };
            let mut sum_w = 0.0f32;
            for i in 0..c {
                weights[i] = 1.0 / (sigmas[i] * sigmas[i] + 1e-12);
                sum_w += weights[i];
            }
            if sum_w > 0.0 {
                for wv in &mut weights {
                    *wv /= sum_w;
                }
            } else {
                weights.fill(1.0 / c as f32);
            }
        }
        _ => {
            if c >= 3 {
                weights[..3].copy_from_slice(&luma_weights(method, custom_weights));
            } else if c == 2 {
                weights[0] = 0.5;
                weights[1] = 0.5;
            }
        }
    }
    let mut dst = vec![0.0f32; n];
    crate::parx::each_mut_enum(&mut dst, |i, d| {
        let val = match method {
            LumaMethod::Max => {
                let mut v = planes[0][i];
                for p in &planes[1..] {
                    // std::max(val, x) = val < x ? x : val
                    if v < p[i] {
                        v = p[i];
                    }
                }
                v
            }
            LumaMethod::Median => {
                if c == 3 {
                    let mut v = [planes[0][i], planes[1][i], planes[2][i]];
                    if v[0] > v[1] {
                        v.swap(0, 1);
                    }
                    if v[1] > v[2] {
                        v.swap(1, 2);
                    }
                    if v[0] > v[1] {
                        v.swap(0, 1);
                    }
                    v[1]
                } else {
                    let mut tmp: Vec<f32> = planes.iter().map(|p| p[i]).collect();
                    nth(&mut tmp, c / 2)
                }
            }
            _ => {
                let mut v = 0.0f32;
                for (k, p) in planes.iter().enumerate() {
                    v += p[i] * weights[k];
                }
                v
            }
        };
        *d = std_clamp01(val);
    });
    dst
}

/// `std::clamp(v, 0, 1)` (`v < 0 ? 0 : (1 < v ? 1 : v)`), which `f32::clamp` matches.
#[inline]
fn std_clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// `ChannelOps::recombineLuminance`: replaces the lightness (HSL), value (HSV) or L* (CIELAB)
/// of an RGB image by `L / max(L)`, blended with the original when `blend < 1`. The planes
/// must hold 3 or more channels of the same size as `lum`; extra channels are untouched.
/// For CIELAB `L` is the relative luminance, as an L filter or the extraction gives it, and goes
/// through the L* curve: the luminance of an image put back into it leaves the image as it was.
pub fn recombine_luminance(planes: &mut [&mut [f32]], lum: &[f32], mode: ColorSpaceMode, blend: f32) -> bool {
    if planes.len() < 3 {
        return false;
    }
    let mut lum_max = crate::parx::extremes(lum).1.max(0.0);
    if lum_max < 1e-12 {
        lum_max = 1.0;
    }
    let (rp, rest) = planes.split_at_mut(1);
    let (gp, rest) = rest.split_at_mut(1);
    let (rp, gp, bp) = (&mut *rp[0], &mut *gp[0], &mut *rest[0]);
    crate::parx::each_mut_enum3(&mut rp[..lum.len()], &mut gp[..lum.len()], &mut bp[..lum.len()], |i, rp_at, gp_at, bp_at| {
        let (r, g, b) = ((*rp_at), (*gp_at), (*bp_at));
        let new_l = lum[i] / lum_max;
        let (nr, ng, nb) = match mode {
            ColorSpaceMode::Hsl => hsl_replace(r, g, b, new_l, blend),
            ColorSpaceMode::Hsv => hsv_replace(r, g, b, new_l, blend),
            ColorSpaceMode::CieLab => lab_replace(r, g, b, (116.0 * lab_f(new_l) - 16.0) / 100.0, blend),
        };
        (*rp_at) = std_clamp01(nr);
        (*gp_at) = std_clamp01(ng);
        (*bp_at) = std_clamp01(nb);
    });
    true
}

fn hsl_replace(r: f32, g: f32, b: f32, new_l: f32, blend: f32) -> (f32, f32, f32) {
    let max_c = max3(r, g, b);
    let min_c = min3(r, g, b);
    let vm = max_c - min_c;
    let mut hl = 0.0f32;
    let mut sl = 0.0f32;
    let ll = (max_c + min_c) * 0.5;
    if vm > 0.0 {
        sl = if ll <= 0.5 { vm / (max_c + min_c) } else { vm / (2.0 - max_c - min_c) };
        let r2 = (max_c - r) / vm;
        let g2 = (max_c - g) / vm;
        let b2 = (max_c - b) / vm;
        hl = if r == max_c {
            if g == min_c { 5.0 + b2 } else { 1.0 - g2 }
        } else if g == max_c {
            if b == min_c { 1.0 + r2 } else { 3.0 - b2 }
        } else if r == min_c {
            3.0 + g2
        } else {
            5.0 - r2
        };
        hl /= 6.0;
    }
    let mut newll = new_l;
    if blend < 1.0 {
        newll = ll * (1.0 - blend) + new_l * blend;
    }
    let v = if newll <= 0.5 { newll * (1.0 + sl) } else { newll + sl - newll * sl };
    if v <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let m = newll + newll - v;
    let sv = (v - m) / v;
    let mut h6 = hl * 6.0;
    if h6 >= 6.0 {
        h6 -= 6.0;
    }
    let sextant = h6 as i32;
    let fract = h6 - sextant as f32;
    let vsf = v * sv * fract;
    let mid1 = m + vsf;
    let mid2 = v - vsf;
    match sextant {
        0 => (v, mid1, m),
        1 => (mid2, v, m),
        2 => (m, v, mid1),
        3 => (m, mid2, v),
        4 => (mid1, m, v),
        5 => (v, m, mid2),
        _ => (r, g, b),
    }
}

fn hsv_replace(r: f32, g: f32, b: f32, new_l: f32, blend: f32) -> (f32, f32, f32) {
    let max_c = max3(r, g, b);
    let min_c = min3(r, g, b);
    let vm = max_c - min_c;
    let mut hv = 0.0f32;
    let mut sv = 0.0f32;
    let vv = max_c;
    if max_c > 0.0 {
        sv = vm / max_c;
    }
    if vm > 0.0 {
        hv = if r == max_c {
            (g - b) / vm
        } else if g == max_c {
            2.0 + (b - r) / vm
        } else {
            4.0 + (r - g) / vm
        };
        hv /= 6.0;
        if hv < 0.0 {
            hv += 1.0;
        }
    }
    let mut newvv = new_l;
    if blend < 1.0 {
        newvv = vv * (1.0 - blend) + new_l * blend;
    }
    if sv <= 0.0 {
        return (newvv, newvv, newvv);
    }
    let mut h6 = hv * 6.0;
    if h6 >= 6.0 {
        h6 -= 6.0;
    }
    let sector = h6 as i32;
    let fract = h6 - sector as f32;
    let p = newvv * (1.0 - sv);
    let q = newvv * (1.0 - sv * fract);
    let t = newvv * (1.0 - sv * (1.0 - fract));
    match sector {
        0 => (newvv, t, p),
        1 => (q, newvv, p),
        2 => (p, newvv, t),
        3 => (p, q, newvv),
        4 => (t, p, newvv),
        5 => (newvv, p, q),
        _ => (r, g, b),
    }
}

fn lab_f(t: f32) -> f32 {
    if t > 0.008856 { astrot_stats::platform::cbrtf(t) } else { 7.787 * t + 16.0f32 / 116.0f32 }
}

fn lab_f_inv(t: f32) -> f32 {
    if t > 0.206893 { t * t * t } else { (t - 16.0f32 / 116.0f32) / 7.787 }
}

fn lab_replace(r: f32, g: f32, b: f32, new_l: f32, blend: f32) -> (f32, f32, f32) {
    let x = r * 0.4124564f32 + g * 0.3575761f32 + b * 0.1804375f32;
    let y = r * 0.2126729f32 + g * 0.7151522f32 + b * 0.0721750f32;
    let z = r * 0.0193339f32 + g * 0.1191920f32 + b * 0.9503041f32;
    let (xn, yn, zn) = (0.95047f32, 1.0f32, 1.08883f32);
    let fx = lab_f(x / xn);
    let fy = lab_f(y / yn);
    let fz = lab_f(z / zn);
    let astar = 500.0 * (fx - fy);
    let bstar = 200.0 * (fy - fz);
    let mut new_lstar = new_l * 100.0;
    if blend < 1.0 {
        let orig = 116.0 * fy - 16.0;
        new_lstar = orig * (1.0 - blend) + new_lstar * blend;
    }
    let fy2 = (new_lstar + 16.0) / 116.0;
    let fx2 = astar / 500.0 + fy2;
    let fz2 = fy2 - bstar / 200.0;
    let x2 = xn * lab_f_inv(fx2);
    let y2 = yn * lab_f_inv(fy2);
    let z2 = zn * lab_f_inv(fz2);
    let nr = 3.2404542f32 * x2 - 1.5371385f32 * y2 - 0.4985314f32 * z2;
    let ng = -0.9692660f32 * x2 + 1.8760108f32 * y2 + 0.0415560f32 * z2;
    let nb = 0.0556434f32 * x2 - 0.2040259f32 * y2 + 1.0572252f32 * z2;
    (nr, ng, nb)
}

/// A curve on L\*: the lightness of every pixel goes through `s` in CIELAB, the two chroma
/// axes stay untouched, so hue and saturation survive a contrast curve. `blend` mixes the new
/// L\* with the original one. Returns false when the frame is not three channels.
pub fn curve_lightness(planes: &mut [&mut [f32]], s: &SplineData, blend: f32) -> bool {
    if planes.len() < 3 || s.n() < 2 {
        return false;
    }
    let (rp, rest) = planes.split_at_mut(1);
    let (gp, rest) = rest.split_at_mut(1);
    let (rp, gp, bp) = (&mut *rp[0], &mut *gp[0], &mut *rest[0]);
    crate::parx::each_mut_enum3(rp, gp, bp, |_, r_out, g_out, b_out| {
        let (r, g, b) = (*r_out, *g_out, *b_out);
        if !(r.is_finite() && g.is_finite() && b.is_finite()) {
            return;
        }
        let (l, a, bb) = crate::wavescale::rgb_to_lab(r, g, b);
        let curve_l = spline_eval((l / 100.0) as f64, s) as f32 * 100.0;
        let new_l = if blend < 1.0 { l * (1.0 - blend) + curve_l * blend } else { curve_l };
        let (nr, ng, nb) = crate::wavescale::lab_to_rgb(new_l, a, bb);
        *r_out = std_clamp01(nr);
        *g_out = std_clamp01(ng);
        *b_out = std_clamp01(nb);
    });
    true
}

/// A curve on chroma: the C\* of every pixel, normalised on the largest chroma of the frame so
/// the whole curve span is used, goes through `s` in CIELAB; `a` and `b` scale together, which
/// keeps the hue and the L\* of the pixel. `blend` mixes the two chromas.
pub fn curve_chroma(planes: &mut [&mut [f32]], s: &SplineData, blend: f32) -> bool {
    if planes.len() < 3 || s.n() < 2 {
        return false;
    }
    let n = planes[0].len().min(planes[1].len()).min(planes[2].len());
    let cmax = if n < crate::parx::MIN_LEN {
        let mut m = 0.0f32;
        for i in 0..n {
            let (_, a, bb) = crate::wavescale::rgb_to_lab(planes[0][i], planes[1][i], planes[2][i]);
            m = m.max((a * a + bb * bb).sqrt());
        }
        m
    } else {
        use rayon::prelude::*;
        let (r0, g0, b0) = (&planes[0][..n], &planes[1][..n], &planes[2][..n]);
        (0..n)
            .into_par_iter()
            .fold(
                || 0.0f32,
                |acc, i| {
                    let (_, a, bb) = crate::wavescale::rgb_to_lab(r0[i], g0[i], b0[i]);
                    acc.max((a * a + bb * bb).sqrt())
                },
            )
            .reduce(|| 0.0f32, f32::max)
    };
    if cmax < 1e-6 {
        return true;
    }
    let (rp, rest) = planes.split_at_mut(1);
    let (gp, rest) = rest.split_at_mut(1);
    let (rp, gp, bp) = (&mut *rp[0], &mut *gp[0], &mut *rest[0]);
    crate::parx::each_mut_enum3(rp, gp, bp, |_, r_out, g_out, b_out| {
        let (r, g, b) = (*r_out, *g_out, *b_out);
        if !(r.is_finite() && g.is_finite() && b.is_finite()) {
            return;
        }
        let (l, a, bb) = crate::wavescale::rgb_to_lab(r, g, b);
        let c = (a * a + bb * bb).sqrt();
        if c < 1e-6 {
            return;
        }
        let curve_c = spline_eval((c / cmax) as f64, s) as f32 * cmax;
        let new_c = if blend < 1.0 { c * (1.0 - blend) + curve_c * blend } else { curve_c };
        let k = new_c / c;
        let (nr, ng, nb) = crate::wavescale::lab_to_rgb(l, a * k, bb * k);
        *r_out = std_clamp01(nr);
        *g_out = std_clamp01(ng);
        *b_out = std_clamp01(nb);
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_luminance_of_an_image_put_back_in_lab_changes_nothing() {
        let (r, g, b) = (vec![0.05f32, 0.3, 0.02, 1.0], vec![0.04f32, 0.25, 0.03, 1.0], vec![0.06f32, 0.1, 0.05, 1.0]);
        let lum: Vec<f32> = (0..4).map(|i| r[i] * 0.2126729 + g[i] * 0.7151522 + b[i] * 0.0721750).collect();
        let (mut nr, mut ng, mut nb) = (r.clone(), g.clone(), b.clone());
        assert!(recombine_luminance(&mut [&mut nr[..], &mut ng[..], &mut nb[..]], &lum, ColorSpaceMode::CieLab, 1.0));
        for (new, old) in [(nr, r), (ng, g), (nb, b)] {
            for (n, o) in new.iter().zip(&old) {
                assert!((n - o).abs() < 2e-4, "{n} {o}");
            }
        }
    }

    #[test]
    fn rec709_luminance_of_grey_is_grey() {
        let a = [0.25f32, 0.5];
        let l = compute_luminance(&[&a, &a, &a], 2, 1, LumaMethod::Rec709, &[], &[]);
        assert!((l[0] - 0.25).abs() < 1e-6 && (l[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn median_and_max_methods() {
        let (r, g, b) = ([0.1f32], [0.7f32], [0.4f32]);
        assert_eq!(compute_luminance(&[&r, &g, &b], 1, 1, LumaMethod::Median, &[], &[]), vec![0.4]);
        assert_eq!(compute_luminance(&[&r, &g, &b], 1, 1, LumaMethod::Max, &[], &[]), vec![0.7]);
    }

    #[test]
    fn hsv_recombine_with_full_blend_sets_value() {
        let mut r = vec![0.5f32];
        let mut g = vec![0.25f32];
        let mut b = vec![0.125f32];
        {
            let mut planes: Vec<&mut [f32]> = vec![&mut r, &mut g, &mut b];
            assert!(recombine_luminance(&mut planes, &[1.0], ColorSpaceMode::Hsv, 1.0));
        }
        assert_eq!(r[0], 1.0);
    }

    /// The two curve families of the dialog: L* moves the lightness of a colour and chroma moves its
    /// distance from grey. The diagonal is the identity, which is what the neutral default of the
    /// window gives, and each family touches only its own axis.
    #[test]
    fn the_lightness_and_chroma_curves_touch_only_their_axis() {
        let mut r = vec![0.20_f32, 0.80, 0.10];
        let mut g = vec![0.20_f32, 0.55, 0.10];
        let mut b = vec![0.20_f32, 0.30, 0.10];
        let (r0, g0, b0) = (r.clone(), g.clone(), b.clone());
        let identity = crate::color_math::spline_fit(&[(0.0, 0.0), (1.0, 1.0)]);
        {
            let mut planes: Vec<&mut [f32]> = vec![&mut r, &mut g, &mut b];
            assert!(curve_lightness(&mut planes, &identity, 1.0));
        }
        for i in 0..3 {
            assert!((r[i] - r0[i]).abs() < 2e-3 && (g[i] - g0[i]).abs() < 2e-3 && (b[i] - b0[i]).abs() < 2e-3, "{i}");
        }
        {
            let mut planes: Vec<&mut [f32]> = vec![&mut r, &mut g, &mut b];
            assert!(curve_chroma(&mut planes, &identity, 1.0));
        }
        for i in 0..3 {
            assert!((r[i] - r0[i]).abs() < 2e-3 && (g[i] - g0[i]).abs() < 2e-3 && (b[i] - b0[i]).abs() < 2e-3, "chroma {i}");
        }
        // A curve that lifts the shadows raises the L* of every pixel and keeps greys grey.
        let lift = crate::color_math::spline_fit(&[(0.0, 0.2), (1.0, 1.0)]);
        {
            let mut planes: Vec<&mut [f32]> = vec![&mut r, &mut g, &mut b];
            assert!(curve_lightness(&mut planes, &lift, 1.0));
        }
        for i in 0..3 {
            let (l0, _, _) = crate::wavescale::rgb_to_lab(r0[i], g0[i], b0[i]);
            let (l1, _, _) = crate::wavescale::rgb_to_lab(r[i], g[i], b[i]);
            assert!(l1 > l0 + 0.5, "the lightness rises at {i}: {l0} -> {l1}");
        }
        // The grey pixel of the ramp keeps its three samples together.
        assert!((r[2] - g[2]).abs() < 2e-3 && (g[2] - b[2]).abs() < 2e-3, "the gray stays gray");
        // A curve that closes to zero removes the chroma without touching L*.
        let drain = crate::color_math::spline_fit(&[(0.0, 0.0), (1.0, 0.0)]);
        {
            let mut planes: Vec<&mut [f32]> = vec![&mut r, &mut g, &mut b];
            assert!(curve_chroma(&mut planes, &drain, 1.0));
        }
        for i in 0..3 {
            let (l0, _, _) = crate::wavescale::rgb_to_lab(r0[i], g0[i], b0[i]);
            let (l1, a1, b1) = crate::wavescale::rgb_to_lab(r[i], g[i], b[i]);
            // The lifted lightness came from the curve above, so compare against the drained frame
            // alone: the drained pixel has no chroma left.
            assert!((a1 * a1 + b1 * b1).sqrt() < 1.0, "no chroma at {i}: {a1}, {b1}");
            assert!(l1 > l0, "the lightness is the one the L* curve set: {l0} -> {l1}");
        }
    }
}
