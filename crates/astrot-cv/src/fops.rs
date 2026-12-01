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
        pairwise_sum(&a[..n2]) + pairwise_sum(&a[n2..])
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
        pairwise_sum64(&a[..n2]) + pairwise_sum64(&a[n2..])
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

/// `ndarray.mean()` of a window of a larger image. The iterator of NumPy copies whole rows into
/// its buffer of 8192 samples and sums each buffer contiguously.
pub fn np_mean_window(a: &[f32], stride: usize, x0: usize, y0: usize, w: usize, h: usize) -> f32 {
    let rows_per_buffer = (8192 / w).max(1);
    let mut buf = Vec::with_capacity(rows_per_buffer * w);
    let mut s = 0.0f32;
    let mut y = y0;
    while y < y0 + h {
        buf.clear();
        for r in y..(y + rows_per_buffer).min(y0 + h) {
            buf.extend_from_slice(&a[r * stride + x0..r * stride + x0 + w]);
        }
        s += pairwise_sum(&buf);
        y += rows_per_buffer;
    }
    s / (w * h) as f32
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
    crate::parx::sort_total(&mut s[..]);
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}

#[inline(always)]
fn reflect101(p: i64, len: i64) -> usize {
    if len == 1 {
        return 0;
    }
    let mut q = p;
    loop {
        if q < 0 {
            q = -q;
        } else if q >= len {
            q = 2 * len - 2 - q;
        } else {
            return q as usize;
        }
    }
}

/// One image row with its border, ready for the row kernels.
fn bordered_row(src: &[f32], w: usize, y: usize, pad: usize, out: &mut [f32]) {
    let row = &src[y * w..(y + 1) * w];
    out[pad..pad + w].copy_from_slice(row);
    for p in 0..pad {
        out[pad - 1 - p] = row[reflect101(-(p as i64) - 1, w as i64)];
        out[pad + w + p] = row[reflect101((w + p) as i64, w as i64)];
    }
}

const LANES: usize = 8;

/// `cv::Sobel(src, CV_32F, 1, 0, 3)` or `(0, 1, 3)` when `dx` is false.
pub fn sobel3(src: &[f32], w: usize, h: usize, dx: bool, dst: &mut [f32]) {
    let mut buf = vec![0f32; w * h];
    let mut line = vec![0f32; w + 2];
    crate::parx::simd(|| {
        for y in 0..h {
            bordered_row(src, w, y, 1, &mut line);
            let d = &mut buf[y * w..(y + 1) * w];
            let vec_end = if w >= LANES { w - w % LANES } else { 0 };
            crate::parx::each_mut_enum(&mut d[..w], |i, d_at| {
                let (a, b, c) = (line[i], line[i + 1], line[i + 2]);
                (*d_at) = if dx {
                    c - a
                } else if i < vec_end {
                    (a + c) + b * 2.0
                } else {
                    a + b * 2.0 + c
                };
            });
        }
    });
    crate::parx::simd(|| {
        for y in 0..h {
            let r0 = &buf[reflect101(y as i64 - 1, h as i64) * w..][..w];
            let r1 = &buf[y * w..][..w];
            let r2 = &buf[reflect101(y as i64 + 1, h as i64) * w..][..w];
            let d = &mut dst[y * w..(y + 1) * w];
            let vec_end = if w >= LANES { w - w % LANES } else { 0 };
            crate::parx::each_mut_enum(&mut d[..w], |i, d_at| {
                (*d_at) = if dx {
                    if i < vec_end { (r0[i] + r2[i]) + 0.0 + r1[i] * 2.0 } else { r0[i] + r1[i] * 2.0 + r2[i] + 0.0 }
                } else {
                    r2[i] - r0[i] + 0.0
                };
            });
        }
    });
}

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

/// The two row kernels of the fifth order Laplacian: `[1 0 -2 0 1]` and `[1 4 6 4 1]`.
fn lap_rows(src: &[f32], w: usize, h: usize, second: bool, out: &mut [f32]) {
    let mut line = vec![0f32; w + 4];
    let vec_end = if w >= LANES { w - w % LANES } else { 0 };
    crate::parx::simd(|| {
        for y in 0..h {
            bordered_row(src, w, y, 2, &mut line);
            let d = &mut out[y * w..(y + 1) * w];
            crate::parx::each_mut_enum(&mut d[..w], |i, d_at| {
                let (m2, m1, c, p1, p2) = (line[i], line[i + 1], line[i + 2], line[i + 3], line[i + 4]);
                (*d_at) = if second {
                    if i < vec_end { (m2 + p2) + c * -2.0 } else { -2.0 * c + m2 + p2 }
                } else if i < vec_end {
                    (p2 + m2) + fma(c, 6.0, (m1 + p1) * 4.0)
                } else {
                    c * 6.0 + (m1 + p1) * 4.0 + (m2 + p2) * 1.0
                };
            });
        }
    });
}

/// The column kernels of the same pair, on the output of [`lap_rows`].
fn lap_cols(buf: &[f32], w: usize, h: usize, second: bool, dst: &mut [f32]) {
    if w == 0 || h == 0 {
        return;
    }
    let vec_end = if w >= LANES { w - w % LANES } else { 0 };
    let k: [f32; 3] = if second { [-2.0, 0.0, 1.0] } else { [6.0, 4.0, 1.0] };
    crate::parx::chunks_exact_mut_enum(&mut dst[..w * h], w, |y, d| {
        let at = |o: i64, x: usize| buf[reflect101(y as i64 + o, h as i64) * w + x];
        for x in 0..w {
            let v0 = at(0, x);
            d[x] = if x < vec_end {
                let s = fma(v0, k[0], 0.0);
                let s = fma(at(1, x) + at(-1, x), k[1], s);
                fma(at(2, x) + at(-2, x), k[2], s)
            } else {
                let s = k[0] * v0 + 0.0;
                let s = s + k[1] * (at(1, x) + at(-1, x));
                s + k[2] * (at(2, x) + at(-2, x))
            };
        }
    });
}

/// `cv::Laplacian(src, CV_32F, ksize = 5)`.
pub fn laplacian5(src: &[f32], w: usize, h: usize, dst: &mut [f32]) {
    let mut buf = vec![0f32; w * h];
    let mut other = vec![0f32; w * h];
    lap_rows(src, w, h, true, &mut buf);
    lap_cols(&buf, w, h, false, dst);
    lap_rows(src, w, h, false, &mut buf);
    lap_cols(&buf, w, h, true, &mut other);
    crate::parx::each_mut_zip(&mut (dst)[..], &(other)[..], |a, b| {
        *a += *b;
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
    let mut buf = vec![0f32; dw];
    let mut sum = vec![0f32; dw];
    let mut prev_dy = ytab.first().map_or(0, |c| c.0);
    for &(dy, sy, beta) in &ytab {
        buf.fill(0.0);
        let s = &src[sy * sw..(sy + 1) * sw];
        for &(dxn, sx, alpha) in &xtab {
            buf[dxn] += s[sx] * alpha;
        }
        if dy != prev_dy {
            out[prev_dy * dw..(prev_dy + 1) * dw].copy_from_slice(&sum);
            crate::parx::each_mut_zip(&mut (sum)[..], &(buf)[..], |d, b| {
                *d = beta * *b;
            });
            prev_dy = dy;
        } else {
            crate::parx::each_mut_zip(&mut (sum)[..], &(buf)[..], |d, b| {
                *d += beta * *b;
            });
        }
    }
    out[prev_dy * dw..(prev_dy + 1) * dw].copy_from_slice(&sum);
    out
}

fn cubic_coeffs(x: f32) -> [f32; 4] {
    const A: f32 = -0.75;
    let c0 = ((A * (x + 1.0) - 5.0 * A) * (x + 1.0) + 8.0 * A) * (x + 1.0) - 4.0 * A;
    let c1 = ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
    let c2 = ((A + 2.0) * (1.0 - x) - (A + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
    let c3 = 1.0 - c0 - c1 - c2;
    [c0, c1, c2, c3]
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

/// `cv::resize(src, dsize, INTER_LINEAR)` of a `CV_64F` plane through IPP: the source position is
/// `fma(d, scale, scale / 2 - 1 / 2)`, its fraction stays in double, and each pass (rows, then
/// columns) is `fma(t, b - a, a)`, the samples outside the plane taking the edge sample.
pub fn resize_linear_ipp_f64(src: &[f64], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f64> {
    let tab = |ssz: usize, dsz: usize| -> Vec<(usize, usize, f64)> {
        let scale = ssz as f64 / dsz as f64;
        let ofs = 0.5 * scale - 0.5;
        (0..dsz)
            .map(|d| {
                let x = (d as f64).mul_add(scale, ofs);
                let i = x.floor();
                let t = x - i;
                let i = i as i64;
                let last = ssz as i64 - 1;
                (i.clamp(0, last) as usize, (i + 1).clamp(0, last) as usize, t)
            })
            .collect()
    };
    let (xt, yt) = (tab(sw, dw), tab(sh, dh));
    let mut rows = vec![0f64; dw * sh];
    crate::parx::chunks_mut_enum(&mut rows[..], dw, |y, row| {
        let s = &src[y * sw..(y + 1) * sw];
        for (v, &(x0, x1, t)) in row.iter_mut().zip(&xt) {
            *v = t.mul_add(s[x1] - s[x0], s[x0]);
        }
    });
    let mut out = vec![0f64; dw * dh];
    crate::parx::chunks_mut_enum(&mut out[..], dw, |dy, line| {
        let (y0, y1, t) = yt[dy];
        let (r0, r1) = (&rows[y0 * dw..(y0 + 1) * dw], &rows[y1 * dw..(y1 + 1) * dw]);
        for (x, v) in line.iter_mut().enumerate() {
            *v = t.mul_add(r1[x] - r0[x], r0[x]);
        }
    });
    out
}

/// `cv::resize(src, dsize, interpolation = INTER_CUBIC)` of a single channel image.
pub fn resize_cubic(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    let scale_x = 1.0 / (dw as f64 / sw as f64);
    let scale_y = 1.0 / (dh as f64 / sh as f64);
    let (mut xmin, mut xmax) = (0usize, dw);
    let mut xofs = vec![0i64; dw];
    let mut alpha = vec![[0f32; 4]; dw];
    for dx in 0..dw {
        let fx = ((dx as f64 + 0.5) * scale_x - 0.5) as f32;
        let sx = fx.floor();
        let frac = fx - sx;
        let sx = sx as i64;
        if sx < 1 {
            xmin = dx + 1;
        }
        if sx + 2 >= sw as i64 {
            xmax = xmax.min(dx);
        }
        xofs[dx] = sx;
        alpha[dx] = cubic_coeffs(frac);
    }
    let hresize = |sy: usize, d: &mut [f32]| {
        let s = &src[sy * sw..(sy + 1) * sw];
        for dx in 0..dw {
            let a = &alpha[dx];
            let sx = xofs[dx];
            if dx < xmin || dx >= xmax {
                let mut v = 0f32;
                for (j, aj) in a.iter().enumerate() {
                    let p = (sx - 1 + j as i64).clamp(0, sw as i64 - 1) as usize;
                    v += s[p] * *aj;
                }
                d[dx] = v;
            } else {
                let p = sx as usize;
                d[dx] = s[p - 1] * a[0] + s[p] * a[1] + s[p + 1] * a[2] + s[p + 2] * a[3];
            }
        }
    };
    // the vector kernel of this one is compiled for the baseline: four lanes, no fused product
    let vec_end = dw - dw % 4;
    let mut needed = vec![false; sh];
    let mut yinfo = Vec::with_capacity(dh);
    for dy in 0..dh {
        let fy = ((dy as f64 + 0.5) * scale_y - 0.5) as f32;
        let sy = fy.floor();
        let frac = fy - sy;
        let sy = sy as i64;
        let b = cubic_coeffs(frac);
        let idx: [usize; 4] = std::array::from_fn(|k| (sy - 1 + k as i64).clamp(0, sh as i64 - 1) as usize);
        for &i in &idx {
            needed[i] = true;
        }
        yinfo.push((idx, b));
    }
    let mut rows = vec![0f32; sh * dw];
    crate::parx::chunks_mut_enum(&mut rows, dw, |sy, d| {
        if needed[sy] {
            hresize(sy, d);
        }
    });
    let mut out = vec![0f32; dw * dh];
    crate::parx::chunks_mut_enum(&mut out, dw, |dy, d| {
        let (idx, b) = yinfo[dy];
        let r0 = &rows[idx[0] * dw..(idx[0] + 1) * dw];
        let r1 = &rows[idx[1] * dw..(idx[1] + 1) * dw];
        let r2 = &rows[idx[2] * dw..(idx[2] + 1) * dw];
        let r3 = &rows[idx[3] * dw..(idx[3] + 1) * dw];
        for x in 0..dw {
            let (s0, s1, s2, s3) = (r0[x], r1[x], r2[x], r3[x]);
            d[x] =
                if x < vec_end { s0 * b[0] + (s1 * b[1] + (s2 * b[2] + s3 * b[3])) } else { s0 * b[0] + s1 * b[1] + s2 * b[2] + s3 * b[3] };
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
        let m = &v[..400];
        let tall: Vec<f32> = m.iter().chain(m).chain(m).copied().collect();
        assert_eq!(f64::from(np_mean_window(&tall, 20, 3, 5, 14, 40)), 0.4885990023612976);
    }

    /// The values come from OpenCV 4.12 without IPP on the same numbers.
    #[test]
    fn filters_follow_the_reference() {
        let a = series(256);
        let mut lap = vec![0f32; 256];
        laplacian5(&a, 16, 16, &mut lap);
        assert_eq!(f64::from(lap[5 * 16]), 3.4489593505859375);
        assert_eq!(f64::from(lap[5 * 16 + 1]), -12.166498184204102);
        let c = resize_cubic(&a, 16, 16, 23, 31);
        assert_eq!(f64::from(c[7 * 23]), 0.254002183675766);
        assert_eq!(f64::from(c[7 * 23 + 2]), 0.6996729969978333);
    }

    #[test]
    fn fused_product_rounds_once() {
        let x = 1.0f32 + f32::EPSILON;
        assert_eq!(fma(x, x, -1.0), x.mul_add(x, -1.0));
        assert_eq!(fma(3.0, 0.5, 1.0), 2.5);
    }
}
