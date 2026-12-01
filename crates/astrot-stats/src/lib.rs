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
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
//
// This file reproduces the behaviour of NumPy, SciPy and Astropy (hosted at
// https://numpy.org, https://scipy.org, https://www.astropy.org), which are
// licensed under BSD-3-Clause.  Original copyright their respective authors.
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The element loops run on every core through `parx`, which indexes rows by position.
#![allow(clippy::needless_range_loop)]

use serde::{Deserialize, Serialize};

pub mod glibc;
pub mod imstats;
pub mod platform;
use astrot_par as parx;
pub mod robust;
pub mod special;

/// Collect the finite samples of `data`, optionally dropping exact zeros
/// (the engine treats 0 as "no data" for statistics).
pub fn finite_samples(data: &[f32], ignore_zeros: bool) -> Vec<f32> {
    data.iter().copied().filter(|v| v.is_finite() && !(ignore_zeros && *v == 0.0)).collect()
}

/// Exact median of a scratch buffer (reordered in place). `None` if empty.
/// For even lengths, the mean of the two middle order statistics.
pub fn median_inplace(buf: &mut [f32]) -> Option<f64> {
    let n = buf.len();
    if n == 0 {
        return None;
    }
    let k = n / 2;
    let (lower, upper_mid, _) = buf.select_nth_unstable_by(k, f32::total_cmp);
    let hi = f64::from(*upper_mid);
    if n % 2 == 1 {
        return Some(hi);
    }
    let lo = lower.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    Some((f64::from(lo) + hi) * 0.5)
}

/// Exact median of the finite samples of `data`.
pub fn median(data: &[f32]) -> Option<f64> {
    let mut s = finite_samples(data, false);
    median_inplace(&mut s)
}

/// "Upper median" `sorted[n/2]` as used by TStar 1.x (`std::nth_element` at `n/2`).
pub fn upper_median_inplace(buf: &mut [f32]) -> Option<f32> {
    if buf.is_empty() {
        return None;
    }
    let k = buf.len() / 2;
    let (_, v, _) = buf.select_nth_unstable_by(k, f32::total_cmp);
    Some(*v)
}

/// Quantile with linear interpolation between order statistics (numpy `linear`).
pub fn quantile(data: &[f32], q: f64) -> Option<f64> {
    let mut s = finite_samples(data, false);
    if s.is_empty() || !(0.0..=1.0).contains(&q) {
        return None;
    }
    let n = s.len();
    let pos = q * (n - 1) as f64;
    let i = pos.floor() as usize;
    let frac = pos - i as f64;
    let (_, a_ref, right) = s.select_nth_unstable_by(i, f32::total_cmp);
    let a_val = *a_ref;
    let a = f64::from(a_val);
    let b = if i + 1 < n { f64::from(right.iter().copied().min_by(f32::total_cmp).unwrap_or(a_val)) } else { a };
    Some(a + (b - a) * frac)
}

/// Raw median absolute deviation around `center` (not normalised).
pub fn mad(data: &[f32], center: f64) -> Option<f64> {
    let mut dev: Vec<f32> = data.iter().filter(|v| v.is_finite()).map(|&v| (f64::from(v) - center).abs() as f32).collect();
    median_inplace(&mut dev)
}

/// Mean absolute deviation around `center` (the engine `avgDev`).
pub fn avg_dev(data: &[f32], center: f64) -> Option<f64> {
    let mut n = 0usize;
    let mut acc = 0.0f64;
    for &v in data.iter().filter(|v| v.is_finite()) {
        acc += (f64::from(v) - center).abs();
        n += 1;
    }
    (n > 0).then(|| acc / n as f64)
}

/// Mean and population RMS sigma, the engine `FnMeanSigma_float` semantics:
/// zeros and NaN are excluded. Returns `(n, mean, sigma)`.
pub fn mean_sigma(data: &[f32], ignore_zeros: bool) -> (usize, f64, f64) {
    let mut n = 0usize;
    let mut sum = 0.0f64;
    let mut sum2 = 0.0f64;
    for &v in data {
        if v.is_nan() || (ignore_zeros && v == 0.0) {
            continue;
        }
        let x = f64::from(v);
        sum += x;
        sum2 += x * x;
        n += 1;
    }
    match n {
        0 => (0, 0.0, 0.0),
        1 => (1, sum, 0.0),
        _ => {
            let mean = sum / n as f64;
            let var = (sum2 / n as f64 - mean * mean).max(0.0);
            (n, mean, var.sqrt())
        }
    }
}

/// Background noise estimate, the engine/CFITSIO `FnNoise1_float` (exact port in
/// [`imstats::fn_noise1_f32`]): per row, the 5-sigma clipped (3 iterations) RMS of
/// first-order differences between consecutive valid (non-zero, non-NaN) pixels; median over
/// rows; times 0.70710678.
pub fn bgnoise(plane: &[f32], width: usize, height: usize) -> f64 {
    imstats::fn_noise1_f32(plane, width, height)
}

/// Iterative kappa-sigma clipping around the median.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClippedStats {
    pub n: usize,
    pub mean: f64,
    pub median: f64,
    pub sigma: f64,
}

/// Kappa-sigma clipped statistics (rejects `v < med - kl*σ` or `v > med + kh*σ`).
pub fn sigma_clipped(data: &[f32], kappa_low: f64, kappa_high: f64, max_iter: usize) -> Option<ClippedStats> {
    let mut s = finite_samples(data, false);
    let mut med = median_inplace(&mut s)?;
    let (_, mut mean, mut sigma) = mean_sigma(&s, false);
    for _ in 0..max_iter {
        if sigma <= 0.0 {
            break;
        }
        let (lo, hi) = (med - kappa_low * sigma, med + kappa_high * sigma);
        let before = s.len();
        s.retain(|&v| {
            let x = f64::from(v);
            x >= lo && x <= hi
        });
        if s.len() == before || s.is_empty() {
            break;
        }
        med = median_inplace(&mut s)?;
        (_, mean, sigma) = mean_sigma(&s, false);
    }
    Some(ClippedStats { n: s.len(), mean, median: med, sigma })
}

/// Square root of the biweight midvariance (the engine `sqrtbwmv`), with c = 9.
pub fn sqrt_biweight_midvariance(data: &[f32], median: f64, mad_raw: f64) -> Option<f64> {
    if mad_raw <= 0.0 {
        return Some(0.0);
    }
    let mut num = 0.0f64;
    let mut den = 0.0f64;
    let mut n = 0usize;
    for &v in data.iter().filter(|v| v.is_finite()) {
        n += 1;
        let d = f64::from(v) - median;
        let u = d / (9.0 * mad_raw);
        if u.abs() < 1.0 {
            let u2 = u * u;
            let w = 1.0 - u2;
            num += d * d * w.powi(4);
            den += w * (1.0 - 5.0 * u2);
        }
    }
    if n == 0 || den == 0.0 {
        return None;
    }
    Some(((n as f64) * num).sqrt() / den.abs())
}

/// Full per-channel statistics, the payload of the `stat` command.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChannelStats {
    /// Number of samples used (non-NaN, and non-zero when `ignore_zeros`).
    pub count: usize,
    pub mean: f64,
    pub median: f64,
    pub sigma: f64,
    pub avg_dev: f64,
    /// Raw MAD (multiply by [`astrot_core::MAD_NORM`]-equivalent 1.4826 for sigma).
    pub mad: f64,
    pub sqrt_bwmv: f64,
    pub min: f64,
    pub max: f64,
    pub bgnoise: f64,
}

/// Compute [`ChannelStats`] for one plane. `ignore_zeros = true` mimics the engine.
pub fn channel_stats(plane: &[f32], width: usize, height: usize, ignore_zeros: bool) -> Option<ChannelStats> {
    let mut s = finite_samples(plane, ignore_zeros);
    if s.is_empty() {
        return None;
    }
    let (count, mean, sigma) = mean_sigma(&s, false);
    let (mut min, mut max) = (f32::INFINITY, f32::NEG_INFINITY);
    for &v in &s {
        min = min.min(v);
        max = max.max(v);
    }
    let median = median_inplace(&mut s)?;
    let mad = mad(&s, median)?;
    let avg_dev = avg_dev(&s, median)?;
    let sqrt_bwmv = sqrt_biweight_midvariance(&s, median, mad).unwrap_or(0.0);
    Some(ChannelStats {
        count,
        mean,
        median,
        sigma,
        avg_dev,
        mad,
        sqrt_bwmv,
        min: f64::from(min),
        max: f64::from(max),
        bgnoise: bgnoise(plane, width, height),
    })
}

/// Fixed-range histogram.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Histogram {
    pub bins: Vec<u64>,
    pub lo: f32,
    pub hi: f32,
}

impl Histogram {
    /// Histogram of finite samples over `[lo, hi]` (values outside are clamped).
    pub fn new(data: &[f32], nbins: usize, lo: f32, hi: f32) -> Option<Self> {
        if nbins == 0 || !lo.is_finite() || !hi.is_finite() || hi <= lo {
            return None;
        }
        let scale = (nbins as f32 - 1.0) / (hi - lo);
        // The counts of the blocks are added together: the same histogram, on every core.
        let bins = crate::parx::histogram(data, nbins, |v| {
            v.is_finite().then(|| (((v.clamp(lo, hi) - lo) * scale + 0.5) as usize).min(nbins - 1))
        });
        Some(Self { bins, lo, hi })
    }

    /// Total number of samples.
    pub fn total(&self) -> u64 {
        self.bins.iter().sum()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn lcg(seed: &mut u64) -> f32 {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((*seed >> 40) as f32) / ((1u64 << 24) as f32)
    }

    #[test]
    fn median_exact_even_odd() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), Some(2.5));
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[f32::NAN, 1.0]), Some(1.0));
        // Large even input: compare against a full sort.
        let mut seed = 7;
        let v: Vec<f32> = (0..10_000).map(|_| lcg(&mut seed)).collect();
        let mut sorted = v.clone();
        sorted.sort_by(f32::total_cmp);
        let want = (f64::from(sorted[4999]) + f64::from(sorted[5000])) / 2.0;
        assert_eq!(median(&v), Some(want));
    }

    #[test]
    fn quantile_matches_numpy_linear() {
        let v = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(quantile(&v, 0.5), Some(2.5));
        assert_eq!(quantile(&v, 0.0), Some(1.0));
        assert_eq!(quantile(&v, 1.0), Some(4.0));
        assert!((quantile(&v, 0.25).unwrap() - 1.75).abs() < 1e-12);
    }

    #[test]
    fn mad_and_sigma_of_gaussianish() {
        let mut seed = 11;
        // Sum of uniforms ~ normal-ish, sigma = sqrt(12 * 1/12) = 1 around 6.
        let v: Vec<f32> = (0..200_000).map(|_| (0..12).map(|_| lcg(&mut seed)).sum::<f32>()).collect();
        let med = median(&v).unwrap();
        let m = mad(&v, med).unwrap();
        assert!((med - 6.0).abs() < 0.02, "median {med}");
        assert!((m * 1.4826 - 1.0).abs() < 0.02, "mad sigma {}", m * 1.4826);
        let (_, mean, sd) = mean_sigma(&v, true);
        assert!((mean - 6.0).abs() < 0.02 && (sd - 1.0).abs() < 0.02);
    }

    #[test]
    fn bgnoise_recovers_white_noise_sigma() {
        let mut seed = 3;
        let (w, h) = (512, 256);
        let sigma = 0.01f32;
        let plane: Vec<f32> = (0..w * h).map(|_| 0.2 + sigma * ((0..12).map(|_| lcg(&mut seed)).sum::<f32>() - 6.0)).collect();
        let n = bgnoise(&plane, w, h);
        assert!((n - f64::from(sigma)).abs() < 0.0005, "bgnoise {n}");
        assert_eq!(bgnoise(&plane[..2], 2, 1), 0.0);
    }

    #[test]
    fn sigma_clip_rejects_outliers() {
        let mut v = vec![1.0f32; 1000];
        v.extend([100.0, -100.0, 50.0]);
        for (i, x) in v.iter_mut().enumerate().take(1000) {
            *x += (i % 7) as f32 * 0.01;
        }
        let c = sigma_clipped(&v, 3.0, 3.0, 5).unwrap();
        assert_eq!(c.n, 1000);
        assert!(c.mean < 1.05);
    }

    #[test]
    fn histogram_counts_everything() {
        let h = Histogram::new(&[0.0, 0.5, 1.0, 2.0, f32::NAN], 3, 0.0, 1.0).unwrap();
        assert_eq!(h.bins, vec![1, 1, 2]);
        assert_eq!(h.total(), 4);
        assert!(Histogram::new(&[0.0], 0, 0.0, 1.0).is_none());
    }

    #[test]
    fn channel_stats_ignores_zeros_like_the_reference() {
        let plane = [0.0, 0.0, 0.2, 0.4, 0.6, 0.8];
        let s = channel_stats(&plane, 3, 2, true).unwrap();
        assert_eq!(s.count, 4);
        assert!((s.median - 0.5).abs() < 1e-7);
        assert!((s.min - 0.2).abs() < 1e-7);
        let s2 = channel_stats(&plane, 3, 2, false).unwrap();
        assert_eq!(s2.count, 6);
    }
}
