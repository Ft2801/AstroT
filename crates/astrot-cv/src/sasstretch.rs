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

//! The statistical stretch the tools of the reference suite run on their inputs
//! (`imageops.stretch.stretch_mono_image` / `stretch_color_image`, default options): a black
//! point at `sigma` robust deviations under the median, then the rational curve that takes the
//! median to the target. The curve runs in the numba kernels of `numba_utils`, compiled with
//! `fastmath`; the operations below are the ones their machine code performs, read from it:
//!
//! - the division by `denom` is a multiplication by its reciprocal, taken once;
//! - `(m - 1) t` is `fma(m, t, -t)`, `t + r - 1` is `r + (t - 1)`;
//! - the denominator is `fma(m, r + (t - 1), -(r t))`, the last division a true one;
//! - the mono and the linked kernels work in double precision (the black point is a Python
//!   float), the unlinked one takes `(x - bp) * (1 / denom)` in single precision first.
//!
//! Anything under the black point is black (the vector body of the kernels turns a NaN black as
//! well).

/// `np.median` of a single precision array: the middle element, or the mean of the two middle
/// ones taken in single precision.
pub fn np_median(v: &[f32]) -> f32 {
    let n = v.len();
    if n == 0 {
        return f32::NAN;
    }
    let mut t = v.to_vec();
    let (_, hi, _) = t.select_nth_unstable_by(n / 2, |a, b| a.total_cmp(b));
    let hi = *hi;
    if n % 2 == 1 {
        return hi;
    }
    let lo = t[..n / 2].iter().copied().fold(f32::NEG_INFINITY, f32::max);
    (lo + hi) / 2.0
}

/// `_sample_flat`: every `n // 400000`-th sample of the array in its memory order.
fn sample_flat(flat: &[f32], max_n: usize) -> Vec<f32> {
    let n = flat.len();
    if n <= max_n {
        return flat.to_vec();
    }
    let stride = (n / max_n).max(1);
    flat.iter().step_by(stride).copied().collect()
}

/// `_robust_sigma_lower_half_fast`: 1.4826 times the MAD of the lower half of the sample.
pub fn robust_sigma_lower_half(flat: &[f32]) -> f64 {
    let s = sample_flat(flat, 400_000);
    let med = np_median(&s);
    let lo: Vec<f32> = s.iter().copied().filter(|v| *v <= med).collect();
    let mad = if lo.len() < 16 {
        let d: Vec<f32> = s.iter().map(|v| (*v - med).abs()).collect();
        np_median(&d)
    } else {
        let med_lo = np_median(&lo);
        let d: Vec<f32> = lo.iter().map(|v| (*v - med_lo).abs()).collect();
        np_median(&d)
    };
    1.4826 * f64::from(mad)
}

/// `_compute_blackpoint_sigma`: the black point (Python float) and the median.
fn blackpoint(flat: &[f32], sigma: f64) -> (f64, f64) {
    let med = f64::from(np_median(flat));
    let noise = robust_sigma_lower_half(flat);
    let mn = f64::from(flat.iter().copied().fold(f32::INFINITY, f32::min));
    let bp = (med - sigma * noise).max(mn).min(0.99);
    (bp, med)
}

/// The double precision kernel of `numba_mono_from_img` / `numba_color_linked_from_img`.
fn curve_f64(x: f32, bp: f64, rcp: f64, m: f64, t: f64, k: f64, tm1: f64) -> f32 {
    let v = (f64::from(x) - bp) * rcp;
    let r = if v >= 0.0 { v } else { 0.0 };
    let numer = r * k;
    let rt = r * t;
    let mut d = m.mul_add(r + tm1, -rt);
    if d.abs() < 1e-12 {
        d = 1e-12;
    }
    (numer / d) as f32
}

/// `stretch_mono_image(img, target_median)`: the stretched plane, clipped to [0, 1].
pub fn stretch_mono(plane: &[f32], target: f64, sigma: f64) -> Vec<f32> {
    let (bp, med) = blackpoint(plane, sigma);
    let denom = (1.0 - bp).max(1e-12);
    let m = (med - bp) / denom;
    let (rcp, k, tm1) = (1.0 / denom, m.mul_add(target, -target), target + -1.0);
    crate::parx::map_collect(plane, |&x| curve_f64(x, bp, rcp, m, target, k, tm1).clamp(0.0, 1.0))
}

/// `stretch_color_image(img, target_median, linked)` on the planes of a colour frame: the
/// statistics of the linked form are taken over the interleaved samples (HWC order), those of
/// the unlinked form over each channel.
pub fn stretch_color(planes: &[&[f32]], target: f64, linked: bool, sigma: f64) -> Vec<Vec<f32>> {
    if linked {
        let n = planes.first().map_or(0, |p| p.len());
        let c = planes.len();
        let interleaved: Vec<f32> = (0..n * c).map(|k| planes[k % c][k / c]).collect();
        let (bp, med) = blackpoint(&interleaved, sigma);
        let denom = (1.0 - bp).max(1e-12);
        let m = (med - bp) / denom;
        let (rcp, k, tm1) = (1.0 / denom, m.mul_add(target, -target), target + -1.0);
        return planes.iter().map(|p| crate::parx::map_collect(p, |&x| curve_f64(x, bp, rcp, m, target, k, tm1).clamp(0.0, 1.0))).collect();
    }
    planes
        .iter()
        .map(|p| {
            // `_blackpoint_and_median_per_channel`: stored in float32 arrays
            let noise = robust_sigma_lower_half(p);
            let mn = f64::from(p.iter().copied().fold(f32::INFINITY, f32::min));
            let med = np_median(p);
            let bp = (f64::from(med) - sigma * noise).max(mn).min(0.99) as f32;
            // `np.maximum(1.0 - bp3, 1e-12)` and `(med3 - bp3) / denom3`, in single precision
            let denom = (1.0 - bp).max(1e-12);
            let ms = (med - bp) / denom;
            let rcp = 1.0 / denom;
            let m = f64::from(ms);
            let (k, tm1) = (m.mul_add(target, -target), target + -1.0);
            crate::parx::map_collect(p, |&x| {
                let v = f64::from((x - bp) * rcp);
                let r = if v >= 0.0 { v } else { 0.0 };
                let numer = r * k;
                let rt = r * target;
                let mut d = m.mul_add(r + tm1, -rt);
                if d.abs() < 1e-12 {
                    d = 1e-12;
                }
                ((numer / d) as f32).clamp(0.0, 1.0)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_median_is_the_one_of_numpy() {
        assert_eq!(np_median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(np_median(&[4.0, 1.0, 2.0, 3.0]), 2.5);
    }

    #[test]
    fn the_median_lands_near_the_target() {
        let plane: Vec<f32> = (0..10_000).map(|i| 0.01 + 0.0001 * (i % 97) as f32 + if i % 500 == 0 { 0.5 } else { 0.0 }).collect();
        let out = stretch_mono(&plane, 0.25, 5.0);
        let m = np_median(&out);
        assert!((m - 0.25).abs() < 0.02, "{m}");
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
    }
}
