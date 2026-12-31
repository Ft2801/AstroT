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
// This file reproduces the behaviour of OpenCV 4.12 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2025 Intel Corporation, NVIDIA Corporation,
// Itseez Inc., OpenCV Foundation and contributors.
//
// This file reproduces the summation order of NumPy (hosted at
// https://github.com/numpy/numpy), which is licensed under BSD-3-Clause.
// Original copyright (C) 2005-2025 NumPy Developers.
// -----------------------------------------------------------------------------

//! Single precision image operations with the rounding of the reference libraries: the eight lane
//! vector kernels and their scalar tails of the filters, and the pairwise sum of the statistics.
//! Written without vector intrinsics, so the same bits come out on x86-64 and on ARM.

#![allow(clippy::needless_range_loop)]

/// `a * b + c` with one rounding, the fused instruction of the vector kernels. The product of two
/// single precision numbers is exact in double precision and the sum is rounded once there, which
/// decides the single precision result unless it lands exactly on a midpoint.
#[inline(always)]
pub fn fma(a: f32, b: f32, c: f32) -> f32 {
    let r = f64::from(a) * f64::from(b) + f64::from(c);
    if r.to_bits() & 0x1FFF_FFFF == 0x1000_0000 {
        return a.mul_add(b, c);
    }
    r as f32
}

/// The samples from which the two halves of a pairwise sum go to two cores.
const PAIRWISE_SPLIT: usize = 1 << 17;

/// The pairwise sum of NumPy over contiguous single precision samples.
pub fn pairwise_sum(a: &[f32]) -> f32 {
    let n = a.len();
    if n < 8 {
        let mut res = -0.0f32;
        for v in a {
            res += *v;
        }
        res
    } else if n <= 128 {
        let mut r = [a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]];
        let stop = n - n % 8;
        let mut i = 8;
        while i < stop {
            for (k, slot) in r.iter_mut().enumerate() {
                *slot += a[i + k];
            }
            i += 8;
        }
        let mut res = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        for v in &a[stop..] {
            res += *v;
        }
        res
    } else {
        let mut n2 = n / 2;
        n2 -= n2 % 8;
        // the halves are summed apart anyway
        if n > PAIRWISE_SPLIT {
            let (l, r) = rayon::join(|| pairwise_sum(&a[..n2]), || pairwise_sum(&a[n2..]));
            l + r
        } else {
            pairwise_sum(&a[..n2]) + pairwise_sum(&a[n2..])
        }
    }
}

/// The pairwise sum of NumPy over double precision samples.
pub fn pairwise_sum64(a: &[f64]) -> f64 {
    let n = a.len();
    if n < 8 {
        let mut res = -0.0f64;
        for v in a {
            res += *v;
        }
        res
    } else if n <= 128 {
        let mut r = [a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]];
        let stop = n - n % 8;
        let mut i = 8;
        while i < stop {
            for (k, slot) in r.iter_mut().enumerate() {
                *slot += a[i + k];
            }
            i += 8;
        }
        let mut res = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        for v in &a[stop..] {
            res += *v;
        }
        res
    } else {
        let mut n2 = n / 2;
        n2 -= n2 % 8;
        // the halves are summed apart anyway
        if n > PAIRWISE_SPLIT {
            let (l, r) = rayon::join(|| pairwise_sum64(&a[..n2]), || pairwise_sum64(&a[n2..]));
            l + r
        } else {
            pairwise_sum64(&a[..n2]) + pairwise_sum64(&a[n2..])
        }
    }
}

/// `np.add.reduce` of a contiguous array.
#[inline]
pub fn np_sum(a: &[f32]) -> f32 {
    0.0 + pairwise_sum(a)
}

/// `ndarray.mean()` of a contiguous single precision array.
#[inline]
pub fn np_mean(a: &[f32]) -> f32 {
    np_sum(a) / a.len() as f32
}

/// `ndarray.var()` of a contiguous single precision array.
pub fn np_var(a: &[f32]) -> f32 {
    let mean = np_mean(a);
    let x: Vec<f32> = a
        .iter()
        .map(|v| {
            let d = *v - mean;
            d * d
        })
        .collect();
    np_sum(&x) / a.len() as f32
}

/// `np.median` of a single precision array.
pub fn np_median(a: &[f32]) -> f32 {
    let mut s = a.to_vec();
    // the middle pair by selection (the values of the sorted buffer); an empty array is NaN
    let Some((lo, hi)) = crate::parx::mid_pair_total(&mut s[..]) else { return f32::NAN };
    if s.len() % 2 == 1 { hi } else { (lo + hi) / 2.0 }
}

const LANES: usize = 8;

/// `cv::magnitude`: the fused square of the vector kernel, or the plain one of a very short line.
pub fn magnitude(x: &[f32], y: &[f32], mag: &mut [f32]) {
    if x.len() < 2 * LANES {
        crate::parx::each_mut_enum(&mut mag[..x.len()], |i, mag_at| {
            (*mag_at) = (x[i] * x[i] + y[i] * y[i]).sqrt();
        });
        return;
    }
    crate::parx::each_mut_enum(&mut mag[..x.len()], |i, mag_at| {
        (*mag_at) = fma(x[i], x[i], y[i] * y[i]).sqrt();
    });
}

/// The cells of one axis of `cv::resize(INTER_AREA)`: destination, source and weight.
fn area_cells(ssize: usize, dsize: usize, scale: f64) -> Vec<(usize, usize, f32)> {
    let mut tab = Vec::with_capacity(ssize * 2);
    for dx in 0..dsize {
        let fsx1 = dx as f64 * scale;
        let fsx2 = fsx1 + scale;
        let cell = scale.min(ssize as f64 - fsx1);
        let sx2 = (fsx2.floor() as usize).min(ssize - 1);
        let sx1 = (fsx1.ceil() as usize).min(sx2);
        if sx1 as f64 - fsx1 > 1e-3 {
            tab.push((dx, sx1 - 1, ((sx1 as f64 - fsx1) / cell) as f32));
        }
        for sx in sx1..sx2 {
            tab.push((dx, sx, (1.0 / cell) as f32));
        }
        if fsx2 - sx2 as f64 > 1e-3 {
            tab.push((dx, sx2, ((fsx2 - sx2 as f64).min(1.0).min(cell) / cell) as f32));
        }
    }
    tab
}

/// `cv::resize(src, dsize, interpolation = INTER_AREA)` of a single channel image of any size:
/// the area average when both axes shrink, otherwise OpenCV's linear path with the area
/// coefficients (`sx = floor(dx * scale)`, `fx = frac((dx + 1) - (sx + 1) / scale)`, no fused
/// operations), so an exact enlargement repeats the samples.
pub fn resize_area_any(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    if dw <= sw && dh <= sh {
        return resize_area(src, sw, sh, dw, dh);
    }
    let tab = |ss: usize, ds: usize| -> Vec<(usize, f32, f32)> {
        let inv = ds as f64 / ss as f64;
        let scale = 1.0 / inv;
        (0..ds)
            .map(|d| {
                let mut s = (d as f64 * scale).floor() as i64;
                let f = ((d + 1) as f64 - (s + 1) as f64 * inv) as f32;
                let mut f = if f <= 0.0 { 0.0 } else { f - f.floor() };
                if s < 0 {
                    (s, f) = (0, 0.0);
                }
                if s >= ss as i64 - 1 {
                    (s, f) = (ss as i64 - 1, 0.0);
                }
                (s as usize, 1.0 - f, f)
            })
            .collect()
    };
    let (xt, yt) = (tab(sw, dw), tab(sh, dh));
    let xmax = xt.iter().position(|(s, _, _)| s + 1 >= sw).unwrap_or(dw);
    let mut rows = vec![0f32; sh * dw];
    if sh > 0 && dw > 0 {
        crate::parx::chunks_exact_mut_enum(&mut rows, dw, |y, dst| {
            let r = &src[y * sw..(y + 1) * sw];
            for (d, &(s, a0, a1)) in xt.iter().enumerate() {
                dst[d] = if d < xmax { r[s] * a0 + r[s + 1] * a1 } else { r[s] };
            }
        });
    }
    let mut out = vec![0f32; dw * dh];
    if dh > 0 && dw > 0 {
        crate::parx::chunks_exact_mut_enum(&mut out, dw, |dy, o| {
            let (s, b0, b1) = yt[dy];
            let s1 = (s + 1).min(sh - 1);
            let r0 = &rows[s * dw..(s + 1) * dw];
            let r1 = &rows[s1 * dw..(s1 + 1) * dw];
            for x in 0..dw {
                o[x] = r0[x] * b0 + r1[x] * b1;
            }
        });
    }
    out
}

/// `cv::resize(src, dsize, interpolation = INTER_AREA)` of a single channel image that shrinks.
pub fn resize_area(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    let scale_x = 1.0 / (dw as f64 / sw as f64);
    let scale_y = 1.0 / (dh as f64 / sh as f64);
    let (ix, iy) = (scale_x.round(), scale_y.round());
    let mut out = vec![0f32; dw * dh];
    if (scale_x - ix).abs() < f64::EPSILON && (scale_y - iy).abs() < f64::EPSILON {
        // The whole blocks of the fast path, the columns of a row first.
        let (ix, iy) = (ix as usize, iy as usize);
        let scale = (1.0 / (ix * iy) as f64) as f32;
        if dw > 0 && dh > 0 {
            crate::parx::chunks_exact_mut_enum_init(
                &mut out,
                dw,
                || Vec::with_capacity(ix * iy),
                |dy, row, cells| {
                    for (dx, slot) in row.iter_mut().enumerate() {
                        cells.clear();
                        for y in 0..iy {
                            for x in 0..ix {
                                cells.push(src[(dy * iy + y) * sw + dx * ix + x]);
                            }
                        }
                        // The vector kernel of the halving adds the two rows pair by pair.
                        if ix == 2 && iy == 2 && dx < dw - dw % 4 {
                            *slot = ((cells[0] + cells[1]) + (cells[2] + cells[3])) * 0.25;
                            continue;
                        }
                        let mut sum = 0f32;
                        let mut k = 0;
                        while k + 4 <= cells.len() {
                            sum += cells[k] + cells[k + 1] + cells[k + 2] + cells[k + 3];
                            k += 4;
                        }
                        for v in &cells[k..] {
                            sum += *v;
                        }
                        *slot = sum * scale;
                    }
                },
            );
        }
        return out;
    }
    let xtab = area_cells(sw, dw, scale_x);
    let ytab = area_cells(sh, dh, scale_y);
    // the source rows of every output row, one after the other in the table
    let mut of = vec![(0, 0); dh];
    for (k, cell) in ytab.iter().enumerate() {
        let (start, end): &mut (usize, usize) = &mut of[cell.0];
        (*start, *end) = (if *start == *end { k } else { *start }, k + 1);
    }
    let first = ytab.first().map_or(0, |c| c.0);
    crate::parx::costly_rows_init(
        &mut out,
        dw.max(1),
        sw * sh / dh.max(1),
        || vec![0f32; dw],
        |dy, sum, buf| {
            for (k, &(_, sy, beta)) in ytab[of[dy].0..of[dy].1].iter().enumerate() {
                buf.fill(0.0);
                let s = &src[sy * sw..(sy + 1) * sw];
                for &(dxn, sx, alpha) in &xtab {
                    buf[dxn] += s[sx] * alpha;
                }
                // the first row of all is added to zeros, the first of the others is written
                if k == 0 && dy != first {
                    sum.iter_mut().zip(buf.iter()).for_each(|(d, b)| *d = beta * *b);
                } else {
                    sum.iter_mut().zip(buf.iter()).for_each(|(d, b)| *d += beta * *b);
                }
            }
        },
    );
    out
}

/// `cv::resize(src, dsize, INTER_LINEAR)` of a `CV_32F` plane as the IPP path of OpenCV does it
/// (the default of the Python wheels, up and down): the source position is computed in double,
/// its fraction rounded to f32, then each pass (rows, then columns) is `fma(t, b - a, a)`, the
/// samples outside the plane taking the edge sample.
pub fn resize_linear_ipp(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    let tab = |ssz: usize, dsz: usize| -> Vec<(usize, usize, f32)> {
        let scale = ssz as f64 / dsz as f64;
        (0..dsz)
            .map(|d| {
                let x = (d as f64 + 0.5) * scale - 0.5;
                let i = x.floor();
                let t = (x - i) as f32;
                let i = i as i64;
                let last = ssz as i64 - 1;
                (i.clamp(0, last) as usize, (i + 1).clamp(0, last) as usize, t)
            })
            .collect()
    };
    let (xt, yt) = (tab(sw, dw), tab(sh, dh));
    let mut rows = vec![0f32; dw * sh];
    crate::parx::chunks_mut_enum(&mut rows[..], dw, |y, row| {
        let s = &src[y * sw..(y + 1) * sw];
        for (v, &(x0, x1, t)) in row.iter_mut().zip(&xt) {
            *v = t.mul_add(s[x1] - s[x0], s[x0]);
        }
    });
    let mut out = vec![0f32; dw * dh];
    crate::parx::chunks_mut_enum(&mut out[..], dw, |dy, line| {
        let (y0, y1, t) = yt[dy];
        let (r0, r1) = (&rows[y0 * dw..(y0 + 1) * dw], &rows[y1 * dw..(y1 + 1) * dw]);
        for (x, v) in line.iter_mut().enumerate() {
            *v = t.mul_add(r1[x] - r0[x], r0[x]);
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(n: usize) -> Vec<f32> {
        (0..n).map(|i| ((i * i * 7 + 3 * i) % 1009) as f32 / 1009.0).collect()
    }

    /// The values come from NumPy on the same numbers.
    #[test]
    fn statistics_follow_the_summation_of_numpy() {
        let v = series(1000);
        assert_eq!(f64::from(np_sum(&v)), 498.1565856933594);
        assert_eq!(f64::from(np_mean(&v)), 0.4981565773487091);
        assert_eq!(f64::from(np_var(&v)), 0.08142289519309998);
        assert_eq!(f64::from(np_median(&v)), 0.4876115024089813);
    }

    #[test]
    fn fused_product_rounds_once() {
        let x = 1.0f32 + f32::EPSILON;
        assert_eq!(fma(x, x, -1.0), x.mul_add(x, -1.0));
        assert_eq!(fma(3.0, 0.5, 1.0), 2.5);
    }
}
