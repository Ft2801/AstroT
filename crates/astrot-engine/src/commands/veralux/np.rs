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
// This file reproduces the numerical behaviour of NumPy (hosted at
// https://github.com/numpy/numpy), which is licensed under BSD-3-Clause.
// Original copyright (C) 2005-2025 NumPy Developers.
// -----------------------------------------------------------------------------

//! The NumPy 2 reductions the VeraLux scripts compute with, on single precision samples: the
//! linear `np.percentile` (its weight is a Python float, so `1 - t` is rounded once from double
//! precision), `np.median`, `np.std` with the pairwise sums, and `flatten()[::stride]`.

use astrot_cv::fops::pairwise_sum;

/// `a.flatten()[::stride]`.
pub(crate) fn strided(a: &[f32], stride: usize) -> Vec<f32> {
    a.iter().step_by(stride.max(1)).copied().collect()
}

/// `a.flatten()[::stride]` of a double precision array.
pub(crate) fn strided64(a: &[f64], stride: usize) -> Vec<f64> {
    a.iter().step_by(stride.max(1)).copied().collect()
}

fn order_f32(a: &f32, b: &f32) -> std::cmp::Ordering {
    a.total_cmp(b)
}

/// The value of rank `k` and the one of rank `k + 1` of `v` (`np.partition`).
fn ranks_f32(v: &mut [f32], k: usize) -> (f32, f32) {
    let n = v.len();
    let (_, lo, rest) = v.select_nth_unstable_by(k, order_f32);
    let lo = *lo;
    let hi = if k + 1 < n { rest.iter().copied().min_by(order_f32).unwrap_or(lo) } else { lo };
    (lo, hi)
}

/// The rank and the weight of the linear method (`(n - 1) * q / 100`).
fn virtual_index(n: usize, q: f64) -> (usize, usize, f64) {
    let vi = (n as f64 - 1.0) * (q / 100.0);
    let lo = vi.floor().max(0.0) as usize;
    let lo = lo.min(n - 1);
    let hi = (lo + 1).min(n - 1);
    (lo, hi, vi - lo as f64)
}

/// `np.percentile(sample, q)` of a single precision sample.
pub(crate) fn percentile32(sample: &[f32], q: f64) -> f32 {
    let n = sample.len();
    if n == 0 {
        return f32::NAN;
    }
    let (lo, hi, g) = virtual_index(n, q);
    let mut v = sample.to_vec();
    let (a, b) = ranks_f32(&mut v, lo);
    let b = if hi == lo { a } else { b };
    let d = b - a;
    if g >= 0.5 { b - d * ((1.0 - g) as f32) } else { a + d * (g as f32) }
}

/// `np.percentile(sample, q)` of a double precision sample.
pub(crate) fn percentile64(sample: &[f64], q: f64) -> f64 {
    let n = sample.len();
    if n == 0 {
        return f64::NAN;
    }
    let (lo, hi, g) = virtual_index(n, q);
    let mut v = sample.to_vec();
    let (_, a, rest) = v.select_nth_unstable_by(lo, f64::total_cmp);
    let a = *a;
    let b = if hi == lo + 1 { rest.iter().copied().min_by(f64::total_cmp).unwrap_or(a) } else { a };
    let d = b - a;
    if g >= 0.5 { b - d * (1.0 - g) } else { a + d * g }
}

/// `np.median` of a single precision array: the middle value, or the mean of the two middle ones.
pub(crate) fn median32(a: &[f32]) -> f32 {
    let n = a.len();
    if n == 0 {
        return f32::NAN;
    }
    let mut v = a.to_vec();
    if n % 2 == 1 {
        return *v.select_nth_unstable_by(n / 2, order_f32).1;
    }
    let (lo, hi) = ranks_f32(&mut v, n / 2 - 1);
    (-0.0 + lo + hi) / 2.0
}

/// `np.median` of a double precision array.
pub(crate) fn median64(a: &[f64]) -> f64 {
    let n = a.len();
    if n == 0 {
        return f64::NAN;
    }
    let mut v = a.to_vec();
    let (below, m, _) = v.select_nth_unstable_by(n / 2, f64::total_cmp);
    let m = *m;
    if n % 2 == 1 {
        return m;
    }
    let below = below.iter().copied().max_by(f64::total_cmp).unwrap_or(m);
    (below + m) / 2.0
}

/// `np.std` of a contiguous single precision array (the mean and the squares by pairwise sums).
pub(crate) fn std32(a: &[f32]) -> f32 {
    let n = a.len() as f32;
    let mean = (0.0 + pairwise_sum(a)) / n;
    let sq: Vec<f32> = a
        .iter()
        .map(|v| {
            let d = *v - mean;
            d * d
        })
        .collect();
    ((0.0 + pairwise_sum(&sq)) / n).sqrt()
}

pub(crate) use astrot_cv::fops::pairwise_sum64;

/// `np.std` of a contiguous double precision array.
pub(crate) fn std64(a: &[f64]) -> f64 {
    let n = a.len() as f64;
    let mean = (0.0 + pairwise_sum64(a)) / n;
    let sq: Vec<f64> = a
        .iter()
        .map(|v| {
            let d = *v - mean;
            d * d
        })
        .collect();
    ((0.0 + pairwise_sum64(&sq)) / n).sqrt()
}

/// `np.argmax` of a row-major `h x w` array (the first maximum) as (row, column).
pub(crate) fn argmax2<T: PartialOrd + Copy>(a: &[T], w: usize) -> (usize, usize) {
    let mut best = 0;
    for (i, v) in a.iter().enumerate() {
        if *v > a[best] {
            best = i;
        }
    }
    (best / w.max(1), best % w.max(1))
}

/// The 3 x 3 window around (y, x) clipped to the array, row-major (`data[y0:y1, x0:x1]`).
pub(crate) fn window3<T: Copy>(a: &[T], w: usize, h: usize, y: usize, x: usize) -> Vec<T> {
    let (y0, y1) = (y.saturating_sub(1), (y + 2).min(h));
    let (x0, x1) = (x.saturating_sub(1), (x + 2).min(w));
    let mut out = Vec::with_capacity(9);
    for r in y0..y1 {
        out.extend_from_slice(&a[r * w + x0..r * w + x1]);
    }
    out
}

/// `np.nan_to_num(x, nan=0.0, posinf=None, neginf=0.0)` then the integer-range normalization of
/// `VeraLuxCore.normalize_input` for a floating point image.
pub(crate) fn normalize_input(data: &mut [f32]) {
    crate::parx::each_mut(&mut data[..], |v| {
        if v.is_nan() || *v == f32::NEG_INFINITY {
            *v = 0.0;
        } else if *v == f32::INFINITY {
            *v = f32::MAX;
        }
    });
    let max = data.iter().copied().fold(f32::NEG_INFINITY, f32::max) as f64;
    if max <= 1.1 {
        return;
    }
    let div = if max < 100000.0 { 65535.0f32 } else { 4294967295.0f32 };
    crate::parx::each_mut(&mut data[..], |v| {
        *v /= div;
    });
}

use astrot_cv::fops::fma;

pub(crate) use astrot_cv::npmath::{asinhf_ucrt, exp_f32, sincos_f32};

/// `rows (n x 3) @ m.T` in single precision, as OpenBLAS computes it for three columns: the first
/// product rounded, the two others fused on it.
pub(crate) fn matmul3(r: f32, g: f32, b: f32, m: &[[f32; 3]; 3]) -> [f32; 3] {
    let row = |k: &[f32; 3]| fma(b, k[2], fma(g, k[1], r * k[0]));
    [row(&m[0]), row(&m[1]), row(&m[2])]
}

/// The `reflect` border of `scipy.ndimage` (`d c b a | a b c d | d c b a`).
fn reflect(p: i64, n: usize) -> usize {
    let n = n as i64;
    if n == 1 {
        return 0;
    }
    let period = 2 * n;
    let mut q = p.rem_euclid(period);
    if q >= n {
        q = period - 1 - q;
    }
    q as usize
}

/// `scipy.ndimage.convolve(a, weights, mode='reflect')` of a single precision `h x w` array with
/// a separable or full kernel given as taps `(dy, dx, weight)` in the order NumPy walks the
/// flipped kernel. The sum runs in double precision and is rounded once.
pub(crate) fn ndimage_convolve(a: &[f32], w: usize, h: usize, taps: &[(i64, i64, f64)]) -> Vec<f32> {
    let mut out = vec![0f32; a.len()];
    crate::parx::chunks_mut_enum(&mut out[..w * h], w, |y, row| {
        for x in 0..w {
            let mut acc = 0.0f64;
            for &(dy, dx, k) in taps {
                let v = a[reflect(y as i64 + dy, h) * w + reflect(x as i64 + dx, w)];
                acc += f64::from(v) * k;
            }
            row[x] = acc as f32;
        }
    });
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn percentile_follows_the_linear_method() {
        let v = [0.1f32, 0.4, 0.2, 0.3];
        assert_eq!(percentile32(&v, 50.0), 0.25);
        assert_eq!(percentile32(&v, 0.0), 0.1);
        assert_eq!(percentile32(&v, 100.0), 0.4);
        assert_eq!(median32(&v), 0.25);
        assert_eq!(median32(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(percentile64(&[1.0, 2.0, 3.0], 25.0), 1.5);
        assert_eq!(median64(&[4.0, 1.0, 3.0, 2.0]), 2.5);
    }

    #[test]
    fn std_of_a_constant_is_zero() {
        assert_eq!(std32(&[0.5; 1000]), 0.0);
        assert!((std64(&[1.0, 3.0]) - 1.0).abs() < 1e-15);
    }
}
