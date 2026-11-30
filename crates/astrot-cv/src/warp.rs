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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use std::sync::OnceLock;

use crate::linalg::invert3x3;

/// `INTER_*` interpolation flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interpolation {
    Nearest,
    Linear,
    Cubic,
    /// `INTER_AREA`: `warpPerspective` replaces it with `INTER_LINEAR`.
    Area,
    Lanczos4,
}

/// Border handling of `remap`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Border {
    /// `BORDER_TRANSPARENT` with the default border value 0 (the engine's call): destination pixels
    /// whose centre maps outside the source keep their value; the bicubic and Lanczos kernels
    /// reflect (`BORDER_REFLECT_101`) the outside taps and weight them against 0.
    Transparent,
    /// `BORDER_CONSTANT` with the given value.
    Constant(f64),
    /// `BORDER_REPLICATE` (`aaaaaaaa`): taps outside the source clamp to the nearest edge pixel
    /// and are weighted like any in-range tap. Used by the engine's MPP warpAffine subpixel shifts
    /// and by the MPP warp engine (`registration/mpp/mpp_warp_stack.cpp`).
    Replicate,
}

/// Pixel types of the warp: `CV_32F` and `CV_16U`.
pub trait Sample: Copy + Default + Send + Sync + 'static {
    fn to_f32(self) -> f32;
    /// `saturate_cast<T>(float)`.
    fn cast(v: f32) -> Self;
    /// `saturate_cast<T>(double)` of the border value.
    fn cast_border(v: f64) -> Self;
    /// The samples as single precision floats when they already are, for the vector kernels.
    fn as_f32(_data: &[Self]) -> Option<&[f32]> {
        None
    }
}

impl Sample for f32 {
    fn as_f32(data: &[Self]) -> Option<&[f32]> {
        Some(data)
    }
    fn to_f32(self) -> f32 {
        self
    }
    fn cast(v: f32) -> Self {
        v
    }
    fn cast_border(v: f64) -> Self {
        v as f32
    }
}

/// `saturate_cast<int>(std::max(INT_MIN, std::min(INT_MAX, v)))` of `WarpPerspectiveInvoker`:
/// NaN and values above the range give `INT_MAX`, values below it `INT_MIN`, the rest are rounded
/// half to even. Written with plain comparisons and the rounding constant so that it vectorises.
#[inline(always)]
fn round_saturated(v: f64) -> i32 {
    const MAGIC: f64 = 6_755_399_441_055_744.0;
    let t = if v < 2_147_483_647.0 { v } else { 2_147_483_647.0 };
    let t = if -2_147_483_648.0 < t { t } else { -2_147_483_648.0 };
    ((t + MAGIC) - MAGIC) as i32
}

/// `cvRound(float)` / `cvRound(double)` (round half to even; NaN and overflow give `INT_MIN`).
/// Below `2^32` in magnitude the value is rounded by adding and removing `1.5 * 2^52`, which
/// leaves no fraction bits, the round-to-nearest-even of `_mm_cvtsd_si32` (the baseline target
/// has no rounding instruction and `round_ties_even` would call the C library for every pixel).
#[inline(always)]
#[allow(clippy::neg_cmp_op_on_partial_ord)] // a NaN must take this branch
fn cv_round(v: f64) -> i32 {
    const MAGIC: f64 = 6_755_399_441_055_744.0;
    if !(v.abs() < 4_294_967_296.0) {
        return i32::MIN;
    }
    let r = (v + MAGIC) - MAGIC;
    if r >= 2_147_483_648.0 || r < -2_147_483_648.0 { i32::MIN } else { r as i32 }
}

impl Sample for u16 {
    fn to_f32(self) -> f32 {
        f32::from(self)
    }
    fn cast(v: f32) -> Self {
        cv_round(f64::from(v)).clamp(0, 65535) as u16
    }
    fn cast_border(v: f64) -> Self {
        cv_round(v).clamp(0, 65535) as u16
    }
}

const INTER_BITS: i32 = 5;
const INTER_TAB_SIZE: i32 = 1 << INTER_BITS;

fn interpolate_linear(x: f32) -> [f32; 2] {
    [1.0 - x, x]
}

fn interpolate_cubic(x: f32) -> [f32; 4] {
    const A: f32 = -0.75;
    let c0 = ((A * (x + 1.0) - 5.0 * A) * (x + 1.0) + 8.0 * A) * (x + 1.0) - 4.0 * A;
    let c1 = ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
    let c2 = ((A + 2.0) * (1.0 - x) - (A + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
    let c3 = 1.0 - c0 - c1 - c2;
    [c0, c1, c2, c3]
}

/// `interpolateLanczos4` of `imgwarp.cpp` (glibc `sin`/`cos` in double precision).
fn interpolate_lanczos4(x: f32) -> [f32; 8] {
    const S45: f64 = std::f64::consts::FRAC_1_SQRT_2;
    const CS: [[f64; 2]; 8] = [[1.0, 0.0], [-S45, -S45], [0.0, 1.0], [S45, -S45], [-1.0, 0.0], [S45, S45], [0.0, -1.0], [-S45, S45]];
    let mut coeffs = [0f32; 8];
    if x < f32::EPSILON {
        coeffs[3] = 1.0;
        return coeffs;
    }
    let pi = std::f64::consts::PI;
    let mut sum = 0f32;
    let y0 = f64::from(-(x + 3.0)) * pi * 0.25;
    // `libm` gives the bits of glibc on every system; the `std` of Windows and macOS rounds a few
    // arguments differently, which would move the weights of the kernel by one unit in the last place.
    let (s0, c0) = (libm::sin(y0), libm::cos(y0));
    for (i, c) in coeffs.iter_mut().enumerate() {
        let y = f64::from(-(x + 3.0 - i as f32)) * pi * 0.25;
        *c = ((CS[i][0] * s0 + CS[i][1] * c0) / (y * y)) as f32;
        sum += *c;
    }
    let inv = 1.0f32 / sum;
    for c in coeffs.iter_mut() {
        *c *= inv;
    }
    coeffs
}

/// `initInterTab2D(method, false)`: `32*32` tables of `ksize*ksize` float weights.
fn tab2d(ksize: usize, one: fn(f32) -> Vec<f32>) -> Vec<f32> {
    let n = INTER_TAB_SIZE as usize;
    let scale = 1.0f32 / INTER_TAB_SIZE as f32;
    let t1: Vec<Vec<f32>> = crate::parx::collect_range(n, |i| one(i as f32 * scale));
    let mut tab = vec![0f32; n * n * ksize * ksize];
    for i in 0..n {
        for j in 0..n {
            let base = (i * n + j) * ksize * ksize;
            for k1 in 0..ksize {
                let vy = t1[i][k1];
                for k2 in 0..ksize {
                    tab[base + k1 * ksize + k2] = vy * t1[j][k2];
                }
            }
        }
    }
    tab
}

fn bilinear_tab() -> &'static [f32] {
    static T: OnceLock<Vec<f32>> = OnceLock::new();
    T.get_or_init(|| tab2d(2, |x| interpolate_linear(x).to_vec()))
}

fn bicubic_tab() -> &'static [f32] {
    static T: OnceLock<Vec<f32>> = OnceLock::new();
    T.get_or_init(|| tab2d(4, |x| interpolate_cubic(x).to_vec()))
}

fn lanczos4_tab() -> &'static [f32] {
    static T: OnceLock<Vec<f32>> = OnceLock::new();
    T.get_or_init(|| tab2d(8, |x| interpolate_lanczos4(x).to_vec()))
}

/// `borderInterpolate` for `BORDER_REFLECT_101` and `BORDER_CONSTANT` (-1 outside).
fn border_interpolate(p: i32, len: i32, constant: bool) -> i32 {
    if (p as u32) < (len as u32) {
        return p;
    }
    if constant {
        return -1;
    }
    border_reflect101(p, len)
}

fn border_reflect101(mut p: i32, len: i32) -> i32 {
    if len == 1 {
        return 0;
    }
    loop {
        if p < 0 {
            p = -p;
        } else {
            p = 2 * len - p - 2;
        }
        if (p as u32) < (len as u32) {
            return p;
        }
    }
}

/// `borderInterpolate` for `BORDER_REPLICATE`: clamp into `[0, len-1]`.
fn border_replicate(p: i32, len: i32) -> i32 {
    p.clamp(0, (len - 1).max(0))
}

/// How out-of-range taps are resolved inside the kernels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EdgeMode {
    /// `BORDER_REFLECT_101` taps weighted against the constant (transparent/constant path).
    ReflectAgainstConst,
    /// `BORDER_REPLICATE`: clamp to the edge, ordinary weights, no constant subtraction.
    Replicate,
}

struct Src<'a, T> {
    data: &'a [T],
    w: i32,
    h: i32,
    cn: usize,
}

impl<T: Sample> Src<'_, T> {
    fn at(&self, y: i32, x: i32, k: usize) -> f32 {
        self.data[(y as usize * self.w as usize + x as usize) * self.cn + k].to_f32()
    }
}

/// Samples one destination pixel (all channels) from its fixed-point coordinates.
#[inline(always)]
fn sample_pixel<T: Sample>(src: &Src<'_, T>, d: &mut [T], sx0: i32, sy0: i32, alpha: usize, interp: Interpolation, border: Border) {
    let cn = src.cn;
    let (constant, cval) = match border {
        Border::Transparent | Border::Replicate => (false, T::cast_border(0.0)),
        Border::Constant(v) => (true, T::cast_border(v)),
    };
    let edge = if border == Border::Replicate { EdgeMode::Replicate } else { EdgeMode::ReflectAgainstConst };
    let (sw, sh) = (src.w, src.h);
    match interp {
        Interpolation::Nearest => {
            if (sx0 as u32) < (sw as u32) && (sy0 as u32) < (sh as u32) {
                for (k, dk) in d.iter_mut().enumerate().take(cn) {
                    *dk = src.data[(sy0 as usize * sw as usize + sx0 as usize) * cn + k];
                }
            } else if constant {
                crate::parx::each_mut(&mut (d)[..], |e| {
                    *e = cval;
                });
            } else if edge == EdgeMode::Replicate {
                let rx = border_replicate(sx0, sw);
                let ry = border_replicate(sy0, sh);
                for (k, dk) in d.iter_mut().enumerate().take(cn) {
                    *dk = src.data[(ry as usize * sw as usize + rx as usize) * cn + k];
                }
            }
        }
        Interpolation::Linear | Interpolation::Area => {
            let w = &bilinear_tab()[alpha * 4..alpha * 4 + 4];
            let (sx, sy) = (sx0, sy0);
            let width1 = (sw - 1).max(0) as u32;
            let height1 = (sh - 1).max(0) as u32;
            if (sx as u32) < width1 && (sy as u32) < height1 {
                if cn == 3 {
                    if let Some(data) = T::as_f32(src.data) {
                        let stride = sw as usize * 3;
                        let base = sy as usize * stride + sx as usize * 3;
                        if base + stride + 3 + 4 <= data.len() {
                            let v = bilinear_c3(data, base, stride, w);
                            for (dk, vk) in d.iter_mut().zip(v) {
                                *dk = T::cast(vk);
                            }
                            return;
                        }
                    }
                }
                for (k, dk) in d.iter_mut().enumerate().take(cn) {
                    let v = src.at(sy, sx, k) * w[0]
                        + src.at(sy, sx + 1, k) * w[1]
                        + src.at(sy + 1, sx, k) * w[2]
                        + src.at(sy + 1, sx + 1, k) * w[3];
                    *dk = T::cast(v);
                }
            } else if edge == EdgeMode::Replicate {
                let sx0c = border_replicate(sx, sw);
                let sx1c = border_replicate(sx + 1, sw);
                let sy0c = border_replicate(sy, sh);
                let sy1c = border_replicate(sy + 1, sh);
                for (k, dk) in d.iter_mut().enumerate().take(cn) {
                    let v = src.at(sy0c, sx0c, k) * w[0]
                        + src.at(sy0c, sx1c, k) * w[1]
                        + src.at(sy1c, sx0c, k) * w[2]
                        + src.at(sy1c, sx1c, k) * w[3];
                    *dk = T::cast(v);
                }
            } else if constant {
                if sx >= sw || sx + 1 < 0 || sy >= sh || sy + 1 < 0 {
                    crate::parx::each_mut(&mut (d)[..], |e| {
                        *e = cval;
                    });
                    return;
                }
                let sx0 = border_interpolate(sx, sw, true);
                let sx1 = border_interpolate(sx + 1, sw, true);
                let sy0 = border_interpolate(sy, sh, true);
                let sy1 = border_interpolate(sy + 1, sh, true);
                for (k, dk) in d.iter_mut().enumerate().take(cn) {
                    let cvk = cval.to_f32();
                    let v0 = if sx0 >= 0 && sy0 >= 0 { src.at(sy0, sx0, k) } else { cvk };
                    let v1 = if sx1 >= 0 && sy0 >= 0 { src.at(sy0, sx1, k) } else { cvk };
                    let v2 = if sx0 >= 0 && sy1 >= 0 { src.at(sy1, sx0, k) } else { cvk };
                    let v3 = if sx1 >= 0 && sy1 >= 0 { src.at(sy1, sx1, k) } else { cvk };
                    *dk = T::cast(v0 * w[0] + v1 * w[1] + v2 * w[2] + v3 * w[3]);
                }
            } else if sx >= 0 && sx < sw && sy >= 0 && sy < sh {
                // BORDER_TRANSPARENT of OpenCV 4.11 (`remapBilinear`): a point still inside the
                // source that lacks one of its four neighbours is computed from the ones it has,
                // their weights scaled back to the full kernel. A point outside stays untouched.
                let (right, below) = (sx < sw - 1, sy < sh - 1);
                let mut w_tot = w[0];
                if right {
                    w_tot += w[1];
                }
                if below {
                    w_tot += w[2];
                }
                if right && below {
                    w_tot += w[3];
                }
                if w_tot == 0.0 {
                    return;
                }
                let w_tot_ini = w[0] + w[1] + w[2] + w[3];
                for (k, dk) in d.iter_mut().enumerate().take(cn) {
                    let mut t0 = 0f32;
                    t0 += src.at(sy, sx, k) * w[0];
                    if right {
                        t0 += src.at(sy, sx + 1, k) * w[1];
                    }
                    if below {
                        t0 += src.at(sy + 1, sx, k) * w[2];
                    }
                    if right && below {
                        t0 += src.at(sy + 1, sx + 1, k) * w[3];
                    }
                    *dk = T::cast(t0 * w_tot_ini / w_tot);
                }
            }
        }
        Interpolation::Cubic => kernel_nxn::<T, 4>(src, d, sx0, sy0, &bicubic_tab()[alpha * 16..alpha * 16 + 16], constant, cval, edge),
        Interpolation::Lanczos4 => kernel_nxn::<T, 8>(src, d, sx0, sy0, &lanczos4_tab()[alpha * 64..alpha * 64 + 64], constant, cval, edge),
    }
}

/// The interior of `remapBicubic` / `remapLanczos4` for three interleaved channels: the three
/// channels of a tap are computed side by side as the lanes of one four-wide vector (the fourth
/// lane is ignored), so each channel sees the very products and sums of the scalar loop, in the
/// same order, single precision and unfused. `data` must hold
/// `base + (K - 1) * stride + (K - 1) * 3 + 4` samples.
#[inline(always)]
fn kernel_c3<const K: usize>(data: &[f32], base: usize, stride: usize, w: &[f32]) -> [f32; 3] {
    let mut sum = [0f32; 4];
    for r in 0..K {
        let start = base + r * stride;
        let line = &data[start..start + (K - 1) * 3 + 4];
        let wr = &w[r * K..r * K + K];
        let mut rs = [0f32; 4];
        for (c, &wc) in wr.iter().enumerate() {
            let v = &line[c * 3..c * 3 + 4];
            for q in 0..4 {
                rs[q] = if c == 0 { v[q] * wc } else { rs[q] + v[q] * wc };
            }
        }
        for q in 0..4 {
            sum[q] = if K == 4 && r == 0 { rs[q] } else { sum[q] + rs[q] };
        }
    }
    [sum[0], sum[1], sum[2]]
}

/// The interior of `remapBilinear` for three interleaved channels, in the scalar order
/// `S00*w0 + S01*w1 + S10*w2 + S11*w3`. `data` must hold `base + stride + 3 + 4` samples.
#[inline(always)]
fn bilinear_c3(data: &[f32], base: usize, stride: usize, w: &[f32]) -> [f32; 3] {
    let top = &data[base..base + 7];
    let bot = &data[base + stride..base + stride + 7];
    let mut v = [0f32; 4];
    for q in 0..4 {
        v[q] = top[q] * w[0] + top[3 + q] * w[1] + bot[q] * w[2] + bot[3 + q] * w[3];
    }
    [v[0], v[1], v[2]]
}

/// `remapBicubic` (`K = 4`) and `remapLanczos4` (`K = 8`) for one pixel.
#[allow(clippy::too_many_arguments)] // the sample position, its weights and the edge rules
#[inline(always)]
fn kernel_nxn<T: Sample, const K: usize>(
    src: &Src<'_, T>,
    d: &mut [T],
    x: i32,
    y: i32,
    w: &[f32],
    constant: bool,
    cval: T,
    edge: EdgeMode,
) {
    let half = (K / 2 - 1) as i32;
    let (sx, sy) = (x - half, y - half);
    let (sw, sh) = (src.w, src.h);
    let width1 = (sw - (K as i32 - 1)).max(0) as u32;
    let height1 = (sh - (K as i32 - 1)).max(0) as u32;
    let cn = src.cn;
    if (sx as u32) < width1 && (sy as u32) < height1 {
        // The whole kernel is inside the source: one slice per kernel row, the products summed
        // in the same order as `remapLanczos4` / `remapBicubic`.
        let stride = src.w as usize * cn;
        let base = sy as usize * stride + sx as usize * cn;
        if cn == 3 {
            if let Some(data) = T::as_f32(src.data) {
                if base + (K - 1) * stride + (K - 1) * 3 + 4 <= data.len() {
                    let v = kernel_c3::<K>(data, base, stride, w);
                    for (dk, vk) in d.iter_mut().zip(v) {
                        *dk = T::cast(vk);
                    }
                    return;
                }
            }
        }
        if cn == 1 {
            if let Some(data) = T::as_f32(src.data) {
                let mut sum = 0f32;
                for r in 0..K {
                    let row = &data[base + r * stride..base + r * stride + K];
                    let wr = &w[r * K..r * K + K];
                    let mut p0 = 0f32;
                    let mut p1 = 0f32;
                    let mut c = 0usize;
                    while c + 1 < K {
                        p0 += row[c] * wr[c];
                        p1 += row[c + 1] * wr[c + 1];
                        c += 2;
                    }
                    if c < K {
                        p0 += row[c] * wr[c];
                    }
                    sum += p0 + p1;
                }
                d[0] = T::cast(sum);
                return;
            }
        }
        for (k, dk) in d.iter_mut().enumerate().take(cn) {
            let mut sum = 0f32;
            for r in 0..K {
                let start = base + r * stride + k;
                let line = &src.data[start..start + (K - 1) * cn + 1];
                let wr = &w[r * K..r * K + K];
                let mut rs = line[0].to_f32() * wr[0];
                for c in 1..K {
                    rs += line[c * cn].to_f32() * wr[c];
                }
                if K == 4 && r == 0 {
                    sum = rs;
                } else {
                    sum += rs;
                }
            }
            *dk = T::cast(sum);
        }
        return;
    }
    if edge == EdgeMode::Replicate {
        // BORDER_REPLICATE: all taps clamp into range, ordinary sum, no constant anchor.
        let mut xs = [0i32; K];
        let mut ys = [0i32; K];
        crate::parx::each_mut_enum2(&mut xs[..K], &mut ys[..K], |i, xs_at, ys_at| {
            (*xs_at) = border_replicate(sx + i as i32, sw);
            (*ys_at) = border_replicate(sy + i as i32, sh);
        });
        for (k, dk) in d.iter_mut().enumerate().take(cn) {
            let mut sum = 0f32;
            for i in 0..K {
                for j in 0..K {
                    sum += src.at(ys[i], xs[j], k) * w[i * K + j];
                }
            }
            *dk = T::cast(sum);
        }
        return;
    }
    if !constant && ((sx + half) as u32 >= sw as u32 || (sy + half) as u32 >= sh as u32) {
        return; // BORDER_TRANSPARENT: the centre pixel is outside
    }
    if constant && (sx >= sw || sx + K as i32 <= 0 || sy >= sh || sy + K as i32 <= 0) {
        crate::parx::each_mut(&mut (d)[..], |e| {
            *e = cval;
        });
        return;
    }
    let mut xs = [0i32; K];
    let mut ys = [0i32; K];
    crate::parx::each_mut_enum2(&mut xs[..K], &mut ys[..K], |i, xs_at, ys_at| {
        (*xs_at) = border_interpolate(sx + i as i32, sw, constant);
        (*ys_at) = border_interpolate(sy + i as i32, sh, constant);
    });
    for (k, dk) in d.iter_mut().enumerate().take(cn) {
        let cvf = cval.to_f32();
        let mut sum = cvf * 1.0;
        for i in 0..K {
            if ys[i] < 0 {
                continue;
            }
            for j in 0..K {
                if xs[j] >= 0 {
                    sum += (src.at(ys[i], xs[j], k) - cvf) * w[i * K + j];
                }
            }
        }
        *dk = T::cast(sum);
    }
}

/// `cv::warpPerspective(src, dst, M, dst.size(), interp | (inverse ? WARP_INVERSE_MAP : 0), border)`.
/// `dst` must be initialised by the caller (it is kept where the border is transparent).
#[allow(clippy::too_many_arguments)]
pub fn warp_perspective<T: Sample>(
    src: &[T],
    sw: usize,
    sh: usize,
    cn: usize,
    dst: &mut [T],
    dw: usize,
    dh: usize,
    m: &[f64; 9],
    inverse_map: bool,
    interp: Interpolation,
    border: Border,
) {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return;
    }
    let interp = if interp == Interpolation::Area { Interpolation::Linear } else { interp };
    let mm = if inverse_map { *m } else { invert3x3(m).unwrap_or([0.0; 9]) };
    let bh0 = 16.min(dh);
    let bw0 = (1024 / bh0).min(dw);
    let s = Src { data: src, w: sw as i32, h: sh as i32, cn };
    crate::parx::chunks_mut_enum(&mut dst[..], dw * cn, |y, row| {
        let yf = y as f64;
        let mut xb = 0usize;
        while xb < dw {
            let bw = bw0.min(dw - xb);
            let xbf = xb as f64;
            let x0 = mm[0] * xbf + mm[1] * yf + mm[2];
            let y0 = mm[3] * xbf + mm[4] * yf + mm[5];
            let w0 = mm[6] * xbf + mm[7] * yf + mm[8];
            // WarpPerspectiveInvoker: the coordinates of the whole block row first (a loop the
            // compiler vectorises, the same double operations per pixel), then the samples.
            let (mut xs, mut ys, mut al) = ([0i32; 1024], [0i32; 1024], [0u16; 1024]);
            let nearest = interp == Interpolation::Nearest;
            let tab = if nearest { 1.0 } else { f64::from(INTER_TAB_SIZE) };
            for x1 in 0..bw {
                let x1f = x1 as f64;
                let w = w0 + mm[6] * x1f;
                let w = if w != 0.0 { tab / w } else { 0.0 };
                let ix = round_saturated((x0 + mm[0] * x1f) * w);
                let iy = round_saturated((y0 + mm[3] * x1f) * w);
                if nearest {
                    xs[x1] = ix.clamp(-32768, 32767);
                    ys[x1] = iy.clamp(-32768, 32767);
                } else {
                    xs[x1] = (ix >> INTER_BITS).clamp(-32768, 32767);
                    ys[x1] = (iy >> INTER_BITS).clamp(-32768, 32767);
                    al[x1] = ((iy & (INTER_TAB_SIZE - 1)) * INTER_TAB_SIZE + (ix & (INTER_TAB_SIZE - 1))) as u16;
                }
            }
            for x1 in 0..bw {
                let px = &mut row[(xb + x1) * cn..(xb + x1 + 1) * cn];
                sample_pixel(&s, px, xs[x1], ys[x1], al[x1] as usize, interp, border);
            }
            xb += bw;
        }
    });
}

/// `cv::remap` with `CV_32F` coordinate maps and the same interpolation and border rules as
/// [`warp_perspective`]. Each coordinate is split into a whole sample and a fraction of `1/32`
/// of a sample, exactly as the reference library does for a floating point map.
#[allow(clippy::too_many_arguments)]
pub fn remap<T: Sample>(
    src: &[T],
    sw: usize,
    sh: usize,
    cn: usize,
    dst: &mut [T],
    dw: usize,
    dh: usize,
    map_x: &[f32],
    map_y: &[f32],
    interp: Interpolation,
    border: Border,
) {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return;
    }
    let interp = if interp == Interpolation::Area { Interpolation::Linear } else { interp };
    let s = Src { data: src, w: sw as i32, h: sh as i32, cn };
    let tab = INTER_TAB_SIZE as f32;
    crate::parx::chunks_mut_enum(&mut dst[..], dw * cn, |y, row| {
        for x in 0..dw {
            let i = y * dw + x;
            let px = &mut row[x * cn..(x + 1) * cn];
            let fx = map_x.get(i).copied().unwrap_or(f32::NAN);
            let fy = map_y.get(i).copied().unwrap_or(f32::NAN);
            if !fx.is_finite() || !fy.is_finite() {
                let cval = match border {
                    Border::Transparent | Border::Replicate => T::cast_border(0.0),
                    Border::Constant(v) => T::cast_border(v),
                };
                crate::parx::each_mut(&mut (px)[..], |e| {
                    *e = cval;
                });
                continue;
            }
            if interp == Interpolation::Nearest {
                let sx = cv_round(f64::from(fx)).clamp(-32768, 32767);
                let sy = cv_round(f64::from(fy)).clamp(-32768, 32767);
                sample_pixel(&s, px, sx, sy, 0, interp, border);
                continue;
            }
            let sx0 = fx.floor();
            let sy0 = fy.floor();
            let mut ix = cv_round(f64::from((fx - sx0) * tab));
            let mut iy = cv_round(f64::from((fy - sy0) * tab));
            let mut sx = sx0 as i32;
            let mut sy = sy0 as i32;
            if ix >= INTER_TAB_SIZE {
                ix = 0;
                sx += 1;
            }
            if iy >= INTER_TAB_SIZE {
                iy = 0;
                sy += 1;
            }
            let alpha = ((iy * INTER_TAB_SIZE + ix) as usize).min(INTER_TAB_SIZE as usize * INTER_TAB_SIZE as usize - 1);
            sample_pixel(&s, px, sx.clamp(-32768, 32767), sy.clamp(-32768, 32767), alpha, interp, border);
        }
    });
}

/// `cv::warpAffine(src, M, size, INTER_LINEAR, BORDER_REPLICATE)` of `CV_32F` samples with `cn`
/// interleaved channels: the matrix is inverted, the coordinates run in fixed point with 10
/// fraction bits and the weights come from the table of `1/32` of a sample.
pub fn warp_affine_linear_replicate(src: &[f32], w: usize, h: usize, cn: usize, m: &[f64; 6], dst: &mut [f32]) {
    let d = m[0] * m[4] - m[1] * m[3];
    let d = if d != 0.0 { 1.0 / d } else { 0.0 };
    let (a11, a22) = (m[4] * d, m[0] * d);
    let (a12, a21) = (-m[1] * d, -m[3] * d);
    let b1 = -a11 * m[2] - a12 * m[5];
    let b2 = -a21 * m[2] - a22 * m[5];
    const AB_SCALE: f64 = 1024.0;
    const ROUND_DELTA: i32 = 16;
    let adelta: Vec<i32> = crate::parx::collect_range(w, |x| cv_round(a11 * x as f64 * AB_SCALE));
    let bdelta: Vec<i32> = crate::parx::collect_range(w, |x| cv_round(a21 * x as f64 * AB_SCALE));
    let s = Src { data: src, w: w as i32, h: h as i32, cn };
    crate::parx::chunks_exact_mut_enum(&mut (dst)[..], w * cn, |y, row| {
        let x0 = cv_round((a12 * y as f64 + b1) * AB_SCALE) + ROUND_DELTA;
        let y0 = cv_round((a22 * y as f64 + b2) * AB_SCALE) + ROUND_DELTA;
        for x in 0..w {
            let xx = (x0 + adelta[x]) >> 5;
            let yy = (y0 + bdelta[x]) >> 5;
            let alpha = ((yy & (INTER_TAB_SIZE - 1)) * INTER_TAB_SIZE + (xx & (INTER_TAB_SIZE - 1))) as usize;
            let px = &mut row[x * cn..(x + 1) * cn];
            sample_pixel(
                &s,
                px,
                (xx >> 5).clamp(-32768, 32767),
                (yy >> 5).clamp(-32768, 32767),
                alpha,
                Interpolation::Linear,
                Border::Replicate,
            );
        }
    });
}

/// `cv::remap(src, map_x, map_y, INTER_LINEAR, BORDER_REPLICATE)` of `CV_32F` samples: each
/// coordinate is multiplied by 32 in single precision and rounded half to even.
pub fn remap_linear_replicate(src: &[f32], w: usize, h: usize, cn: usize, map_x: &[f32], map_y: &[f32], dst: &mut [f32]) {
    let s = Src { data: src, w: w as i32, h: h as i32, cn };
    let tab = INTER_TAB_SIZE as f32;
    crate::parx::chunks_exact_mut_enum(&mut (dst)[..], w * cn, |y, row| {
        for x in 0..w {
            let i = y * w + x;
            let xx = cv_round(f64::from(map_x[i] * tab));
            let yy = cv_round(f64::from(map_y[i] * tab));
            let alpha = ((yy & (INTER_TAB_SIZE - 1)) * INTER_TAB_SIZE + (xx & (INTER_TAB_SIZE - 1))) as usize;
            let px = &mut row[x * cn..(x + 1) * cn];
            sample_pixel(
                &s,
                px,
                (xx >> 5).clamp(-32768, 32767),
                (yy >> 5).clamp(-32768, 32767),
                alpha,
                Interpolation::Linear,
                Border::Replicate,
            );
        }
    });
}

/// [`remap`] with Lanczos4 and replicated borders for mono `f32` frames, the products of the
/// 8 x 8 kernel summed on eight lanes (one per kernel column) instead of the order of the
/// reference library: same sample positions, same weights and fractions of `1/32`, only the last
/// bits of the sum differ. Several times faster where the vector unit is wide.
#[allow(clippy::too_many_arguments)]
pub fn remap_lanczos4_lanes_f32(
    src: &[f32],
    sw: usize,
    sh: usize,
    cn: usize,
    dst: &mut [f32],
    dw: usize,
    dh: usize,
    map_x: &[f32],
    map_y: &[f32],
) {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 || cn == 0 {
        return;
    }
    let tab = lanczos4_tab();
    if cn == 1 {
        crate::parx::chunks_mut_enum(&mut dst[..dw * dh], dw, |y, row| {
            lanczos_lanes_row(src, sw, sh, row, &map_x[y * dw..(y + 1) * dw], &map_y[y * dw..(y + 1) * dw], tab);
        });
        return;
    }
    // interleaved channels: the rectangle of the source the kernels reach, every channel as a
    // plane of its own (the taps of a kernel row are then contiguous), all the channels of an
    // output pixel from the same position and weights
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (&fx, &fy) in map_x[..dw * dh].iter().zip(&map_y[..dw * dh]) {
        if fx.is_finite() && fy.is_finite() {
            x0 = x0.min(fx);
            x1 = x1.max(fx);
            y0 = y0.min(fy);
            y1 = y1.max(fy);
        }
    }
    let rect = |lo: f32, hi: f32, n: usize| -> (usize, usize) {
        if hi < lo {
            return (0, 0);
        }
        let a = (lo.floor() - 4.0).clamp(0.0, n as f32) as usize;
        let b = (hi.ceil() + 5.0).clamp(0.0, n as f32) as usize;
        (a, b.max(a))
    };
    let ((px0, px1), (py0, py1)) = (rect(x0, x1, sw), rect(y0, y1, sh));
    let (pw, ph) = (px1 - px0, py1 - py0);
    let mut planes = vec![0f32; pw * ph * cn];
    for (c, plane) in planes.chunks_mut((pw * ph).max(1)).enumerate().take(cn) {
        crate::parx::chunks_mut_enum(&mut plane[..pw * ph], pw.max(1), |y, row| {
            let s = ((py0 + y) * sw + px0) * cn + c;
            for (x, v) in row.iter_mut().enumerate() {
                *v = src[s + x * cn];
            }
        });
    }
    let sub = Planes { data: &planes, w: pw, h: ph, x0: px0, y0: py0, cn };
    crate::parx::chunks_mut_enum(&mut dst[..dw * dh * cn], dw * cn, |y, row| {
        lanczos_lanes_row_planes(src, sw, sh, &sub, row, &map_x[y * dw..(y + 1) * dw], &map_y[y * dw..(y + 1) * dw], tab);
    });
}

/// A rectangle `[x0, x0 + w) x [y0, y0 + h)` of a frame with `cn` channels, stored as channel
/// rows: row `y` holds the `w` samples of channel 0, then of channel 1, ...
/// (`data[(y * cn + c) * w + x]`). The maps of the readers below are in frame coordinates; a
/// kernel that leaves the rectangle reads its edge (the border of the frame where the rectangle
/// reaches it).
#[derive(Debug, Clone, Copy)]
pub struct RectRows<'a> {
    pub data: &'a [f32],
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
    pub cn: usize,
}

/// `remap` with Lanczos4 of a [`RectRows`] source into interleaved `dst` (`dw x dh`, `cn`
/// channels): the samples of [`remap_lanczos4_lanes_f32`] inside the rectangle, every channel
/// from the same position and weights; a sample that is not finite gives 0.
pub fn remap_lanczos4_lanes_rect(src: &RectRows<'_>, dst: &mut [f32], dw: usize, dh: usize, map_x: &[f32], map_y: &[f32]) {
    if src.w == 0 || src.h == 0 || src.cn == 0 || dw == 0 || dh == 0 {
        return;
    }
    let tab = lanczos4_tab();
    let cn = src.cn;
    crate::parx::chunks_mut_enum(&mut dst[..dw * dh * cn], dw * cn, |y, row| {
        lanczos_rect_row(src, row, &map_x[y * dw..(y + 1) * dw], &map_y[y * dw..(y + 1) * dw], tab);
    });
}

#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn lanczos_rect_row(src: &RectRows<'_>, row: &mut [f32], mx: &[f32], my: &[f32], tab: &[f32]) {
    let (cn, w, h) = (src.cn, src.w, src.h);
    let t = INTER_TAB_SIZE as f32;
    for (x, (&fx, &fy)) in mx.iter().zip(my).enumerate() {
        let out = &mut row[x * cn..(x + 1) * cn];
        if !fx.is_finite() || !fy.is_finite() {
            out.iter_mut().for_each(|v| *v = 0.0);
            continue;
        }
        let (sx0, sy0) = (fx.floor(), fy.floor());
        let mut ix = cv_round(f64::from((fx - sx0) * t));
        let mut iy = cv_round(f64::from((fy - sy0) * t));
        let (mut sx, mut sy) = (sx0 as i64, sy0 as i64);
        if ix >= INTER_TAB_SIZE {
            ix = 0;
            sx += 1;
        }
        if iy >= INTER_TAB_SIZE {
            iy = 0;
            sy += 1;
        }
        let alpha = ((iy * INTER_TAB_SIZE + ix) as usize).min(INTER_TAB_SIZE as usize * INTER_TAB_SIZE as usize - 1);
        let (kx, ky) = (sx - 3 - src.x0 as i64, sy - 3 - src.y0 as i64);
        if kx >= 0 && ky >= 0 && (kx as usize) + 8 <= w && (ky as usize) + 8 <= h {
            let (kx, ky) = (kx as usize, ky as usize);
            let wt = &tab[alpha * 64..alpha * 64 + 64];
            for (c, o) in out.iter_mut().enumerate() {
                let mut acc = [0f32; 8];
                for r in 0..8 {
                    let at = ((ky + r) * cn + c) * w + kx;
                    let (Ok(p), Ok(wr)) = (<&[f32; 8]>::try_from(&src.data[at..at + 8]), <&[f32; 8]>::try_from(&wt[r * 8..r * 8 + 8]))
                    else {
                        continue;
                    };
                    acc = mul_add8(acc, p, wr);
                }
                *o = ((acc[0] + acc[4]) + (acc[2] + acc[6])) + ((acc[1] + acc[5]) + (acc[3] + acc[7]));
            }
            continue;
        }
        // a kernel leaving the rectangle: its edge, replicated
        let cols: [usize; 8] = std::array::from_fn(|i| (kx + i as i64).clamp(0, w as i64 - 1) as usize);
        for (c, o) in out.iter_mut().enumerate() {
            let mut acc = [0f32; 8];
            for r in 0..8 {
                let yy = (ky + r as i64).clamp(0, h as i64 - 1) as usize;
                let line = &src.data[(yy * cn + c) * w..(yy * cn + c + 1) * w];
                let wo = alpha * 64 + r * 8;
                let Ok(wr) = <&[f32; 8]>::try_from(&tab[wo..wo + 8]) else { continue };
                let p: [f32; 8] = std::array::from_fn(|i| line[cols[i]]);
                acc = mul_add8(acc, &p, wr);
            }
            *o = ((acc[0] + acc[4]) + (acc[2] + acc[6])) + ((acc[1] + acc[5]) + (acc[3] + acc[7]));
        }
    }
}

/// `remap` with the bilinear kernel (the 1/32 steps of `INTER_LINEAR`) of a [`RectRows`] source
/// into interleaved `dst`; a sample that is not finite gives 0.
pub fn remap_linear_rect(src: &RectRows<'_>, dst: &mut [f32], dw: usize, dh: usize, map_x: &[f32], map_y: &[f32]) {
    if src.w == 0 || src.h == 0 || src.cn == 0 || dw == 0 || dh == 0 {
        return;
    }
    let cn = src.cn;
    crate::parx::chunks_mut_enum(&mut dst[..dw * dh * cn], dw * cn, |y, row| {
        linear_rect_row(src, row, &map_x[y * dw..(y + 1) * dw], &map_y[y * dw..(y + 1) * dw]);
    });
}

#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn linear_rect_row(src: &RectRows<'_>, row: &mut [f32], mx: &[f32], my: &[f32]) {
    let (cn, w, h) = (src.cn, src.w as i64, src.h as i64);
    let t = INTER_TAB_SIZE as f32;
    for (x, (&fx, &fy)) in mx.iter().zip(my).enumerate() {
        let out = &mut row[x * cn..(x + 1) * cn];
        if !fx.is_finite() || !fy.is_finite() {
            out.iter_mut().for_each(|v| *v = 0.0);
            continue;
        }
        let ixy = (i64::from(cv_round(f64::from(fx * t))), i64::from(cv_round(f64::from(fy * t))));
        let (sx, sy) = ((ixy.0 >> INTER_BITS) - src.x0 as i64, (ixy.1 >> INTER_BITS) - src.y0 as i64);
        let ax = (ixy.0 & i64::from(INTER_TAB_SIZE - 1)) as f32 / t;
        let ay = (ixy.1 & i64::from(INTER_TAB_SIZE - 1)) as f32 / t;
        let (x0, x1) = (sx.clamp(0, w - 1) as usize, (sx + 1).clamp(0, w - 1) as usize);
        let (y0, y1) = (sy.clamp(0, h - 1) as usize, (sy + 1).clamp(0, h - 1) as usize);
        let (w00, w01, w10, w11) = ((1.0 - ax) * (1.0 - ay), ax * (1.0 - ay), (1.0 - ax) * ay, ax * ay);
        let ww = w as usize;
        for (c, o) in out.iter_mut().enumerate() {
            let a = &src.data[(y0 * cn + c) * ww..(y0 * cn + c + 1) * ww];
            let b = &src.data[(y1 * cn + c) * ww..(y1 * cn + c + 1) * ww];
            *o = a[x0] * w00 + a[x1] * w01 + b[x0] * w10 + b[x1] * w11;
        }
    }
}

/// The channels of a rectangle of the source, plane after plane.
struct Planes<'a> {
    data: &'a [f32],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    cn: usize,
}

/// [`lanczos_lanes_row`] for interleaved channels: the kernels inside the rectangle are summed
/// on its planes, the others (at the borders of the frame) sampled as `remap` does.
#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
#[allow(clippy::too_many_arguments)]
fn lanczos_lanes_row_planes(src: &[f32], sw: usize, sh: usize, sub: &Planes<'_>, row: &mut [f32], mx: &[f32], my: &[f32], tab: &[f32]) {
    let cn = sub.cn;
    let s = Src { data: src, w: sw as i32, h: sh as i32, cn };
    let t = INTER_TAB_SIZE as f32;
    let pp = sub.w * sub.h;
    for (x, (&fx, &fy)) in mx.iter().zip(my).enumerate() {
        let out = &mut row[x * cn..(x + 1) * cn];
        if !fx.is_finite() || !fy.is_finite() {
            out.iter_mut().for_each(|v| *v = 0.0);
            continue;
        }
        let (sx0, sy0) = (fx.floor(), fy.floor());
        let mut ix = cv_round(f64::from((fx - sx0) * t));
        let mut iy = cv_round(f64::from((fy - sy0) * t));
        let (mut sx, mut sy) = (sx0 as i32, sy0 as i32);
        if ix >= INTER_TAB_SIZE {
            ix = 0;
            sx += 1;
        }
        if iy >= INTER_TAB_SIZE {
            iy = 0;
            sy += 1;
        }
        let alpha = ((iy * INTER_TAB_SIZE + ix) as usize).min(INTER_TAB_SIZE as usize * INTER_TAB_SIZE as usize - 1);
        let (kx, ky) = (sx - 3 - sub.x0 as i32, sy - 3 - sub.y0 as i32);
        if kx >= 0
            && ky >= 0
            && (kx as usize) + 8 <= sub.w
            && (ky as usize) + 8 <= sub.h
            && sx >= 3
            && sy >= 3
            && (sx as usize) + 5 <= sw
            && (sy as usize) + 5 <= sh
        {
            for (c, o) in out.iter_mut().enumerate() {
                let plane = &sub.data[c * pp..(c + 1) * pp];
                let mut acc = [0f32; 8];
                for r in 0..8 {
                    let at = (ky as usize + r) * sub.w + kx as usize;
                    let wo = alpha * 64 + r * 8;
                    let (Ok(p), Ok(wr)) = (<&[f32; 8]>::try_from(&plane[at..at + 8]), <&[f32; 8]>::try_from(&tab[wo..wo + 8])) else {
                        continue;
                    };
                    acc = mul_add8(acc, p, wr);
                }
                *o = ((acc[0] + acc[4]) + (acc[2] + acc[6])) + ((acc[1] + acc[5]) + (acc[3] + acc[7]));
            }
        } else {
            sample_pixel(&s, out, sx.clamp(-32768, 32767), sy.clamp(-32768, 32767), alpha, Interpolation::Lanczos4, Border::Replicate);
        }
    }
}

/// `acc + p * w` on eight lanes (one vector multiply and add where the unit is 256 bits wide).
#[inline(always)]
fn mul_add8(acc: [f32; 8], p: &[f32; 8], w: &[f32; 8]) -> [f32; 8] {
    [
        acc[0] + p[0] * w[0],
        acc[1] + p[1] * w[1],
        acc[2] + p[2] * w[2],
        acc[3] + p[3] * w[3],
        acc[4] + p[4] * w[4],
        acc[5] + p[5] * w[5],
        acc[6] + p[6] * w[6],
        acc[7] + p[7] * w[7],
    ]
}

#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn lanczos_lanes_row(src: &[f32], sw: usize, sh: usize, row: &mut [f32], mx: &[f32], my: &[f32], tab: &[f32]) {
    let s = Src { data: src, w: sw as i32, h: sh as i32, cn: 1 };
    let t = INTER_TAB_SIZE as f32;
    for (x, (&fx, &fy)) in mx.iter().zip(my).enumerate() {
        if !fx.is_finite() || !fy.is_finite() {
            row[x] = 0.0;
            continue;
        }
        let (sx0, sy0) = (fx.floor(), fy.floor());
        let mut ix = cv_round(f64::from((fx - sx0) * t));
        let mut iy = cv_round(f64::from((fy - sy0) * t));
        let (mut sx, mut sy) = (sx0 as i32, sy0 as i32);
        if ix >= INTER_TAB_SIZE {
            ix = 0;
            sx += 1;
        }
        if iy >= INTER_TAB_SIZE {
            iy = 0;
            sy += 1;
        }
        let alpha = ((iy * INTER_TAB_SIZE + ix) as usize).min(INTER_TAB_SIZE as usize * INTER_TAB_SIZE as usize - 1);
        let (kx, ky) = (sx - 3, sy - 3);
        if kx >= 0 && ky >= 0 && (kx as usize) + 8 <= sw && (ky as usize) + 8 <= sh {
            let mut acc = [0f32; 8];
            for r in 0..8 {
                let o = (ky as usize + r) * sw + kx as usize;
                let wo = alpha * 64 + r * 8;
                let (Ok(p), Ok(wr)) = (<&[f32; 8]>::try_from(&src[o..o + 8]), <&[f32; 8]>::try_from(&tab[wo..wo + 8])) else {
                    continue;
                };
                acc = mul_add8(acc, p, wr);
            }
            row[x] = ((acc[0] + acc[4]) + (acc[2] + acc[6])) + ((acc[1] + acc[5]) + (acc[3] + acc[7]));
        } else {
            sample_pixel(
                &s,
                &mut row[x..x + 1],
                sx.clamp(-32768, 32767),
                sy.clamp(-32768, 32767),
                alpha,
                Interpolation::Lanczos4,
                Border::Replicate,
            );
        }
    }
}

/// The four weights of the Catmull-Rom cubic (a = -0.5) for the samples at `-1, 0, 1, 2` around
/// a point `t` (0..1) past sample 0. They add up to one for every `t`.
#[inline]
pub fn catmull_rom_weights(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [-0.5 * t3 + t2 - 0.5 * t, 1.5 * t3 - 2.5 * t2 + 1.0, -1.5 * t3 + 2.0 * t2 + 0.5 * t, 0.5 * t3 - 0.5 * t2]
}

/// `remap` of `f32` samples with the separable Catmull-Rom cubic (4 x 4 samples, a quarter of the
/// Lanczos4 kernel) and replicated borders: `dst(x, y) = src(map_x(x, y), map_y(x, y))`. On
/// frames blurred by the seeing the cubic stays closer to the exact shift than the eight lobes
/// of Lanczos4, which lift the weak high frequencies; a sample that is not finite gives 0.
#[allow(clippy::too_many_arguments)]
pub fn remap_catmull_rom_f32(
    src: &[f32],
    sw: usize,
    sh: usize,
    cn: usize,
    dst: &mut [f32],
    dw: usize,
    dh: usize,
    map_x: &[f32],
    map_y: &[f32],
) {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut dst[..dw * dh * cn], dw * cn, |y, row| {
        catmull_rom_row(src, sw, sh, cn, row, &map_x[y * dw..(y + 1) * dw], &map_y[y * dw..(y + 1) * dw]);
    });
}

#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn catmull_rom_row(src: &[f32], sw: usize, sh: usize, cn: usize, row: &mut [f32], mx: &[f32], my: &[f32]) {
    let (max_x, max_y) = (sw as i64 - 1, sh as i64 - 1);
    for (x, (&fx, &fy)) in mx.iter().zip(my).enumerate() {
        let out = &mut row[x * cn..(x + 1) * cn];
        if !fx.is_finite() || !fy.is_finite() {
            out.iter_mut().for_each(|v| *v = 0.0);
            continue;
        }
        let (x0, y0) = (fx.floor(), fy.floor());
        let (wx, wy) = (catmull_rom_weights(fx - x0), catmull_rom_weights(fy - y0));
        let (x0, y0) = (x0 as i64, y0 as i64);
        let xs = [(x0 - 1).clamp(0, max_x), x0.clamp(0, max_x), (x0 + 1).clamp(0, max_x), (x0 + 2).clamp(0, max_x)].map(|v| v as usize);
        let ys = [(y0 - 1).clamp(0, max_y), y0.clamp(0, max_y), (y0 + 1).clamp(0, max_y), (y0 + 2).clamp(0, max_y)].map(|v| v as usize);
        for (c, o) in out.iter_mut().enumerate() {
            let mut acc = 0f32;
            for (j, &yy) in ys.iter().enumerate() {
                let r = &src[yy * sw * cn..(yy + 1) * sw * cn];
                let h = wx[0] * r[xs[0] * cn + c] + wx[1] * r[xs[1] * cn + c] + wx[2] * r[xs[2] * cn + c] + wx[3] * r[xs[3] * cn + c];
                acc += wy[j] * h;
            }
            *o = acc;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rectangle_in_channel_rows_is_read_as_the_whole_frame() {
        let (sw, sh, cn) = (61usize, 47usize, 3usize);
        let src: Vec<f32> = (0..sw * sh * cn).map(|i| ((i * 2_654_435_761usize) % 5000) as f32 * 0.37).collect();
        let (dw, dh) = (23usize, 19usize);
        let mx: Vec<f32> = (0..dw * dh).map(|i| 18.0 + (i % dw) as f32 * 1.03 + 0.31 * ((i / dw) as f32 * 0.7).sin()).collect();
        let my: Vec<f32> = (0..dw * dh).map(|i| 12.0 + (i / dw) as f32 * 0.97 + 0.27 * ((i % dw) as f32 * 0.5).cos()).collect();
        // the rectangle the kernels reach, as channel rows
        let (x0, y0, w, h) = (10usize, 5usize, 40usize, 35usize);
        let mut rows = vec![0f32; w * h * cn];
        for y in 0..h {
            for c in 0..cn {
                for x in 0..w {
                    rows[(y * cn + c) * w + x] = src[((y0 + y) * sw + x0 + x) * cn + c];
                }
            }
        }
        let rect = RectRows { data: &rows, x0, y0, w, h, cn };
        let mut want = vec![0f32; dw * dh * cn];
        let mut got = vec![0f32; dw * dh * cn];
        remap_lanczos4_lanes_f32(&src, sw, sh, cn, &mut want, dw, dh, &mx, &my);
        remap_lanczos4_lanes_rect(&rect, &mut got, dw, dh, &mx, &my);
        assert_eq!(want, got, "Lanczos4");
        remap(&src, sw, sh, cn, &mut want, dw, dh, &mx, &my, Interpolation::Linear, Border::Replicate);
        remap_linear_rect(&rect, &mut got, dw, dh, &mx, &my);
        for (a, b) in want.iter().zip(&got) {
            assert!((a - b).abs() <= 1e-2 * a.abs().max(1.0), "linear {a} {b}");
        }
    }

    #[test]
    fn the_lane_lanczos_remap_matches_the_reference_order_to_the_last_bits() {
        let (w, h) = (97usize, 61usize);
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 2_654_435_761usize) % 65536) as f32 / 65535.0).collect();
        let (dw, dh) = (90usize, 57usize);
        let mx: Vec<f32> =
            (0..dw * dh).map(|i| (i % dw) as f32 + 2.37 + 0.013 * (i / dw) as f32 - 4.0 * ((i % 7) == 0) as u8 as f32).collect();
        let my: Vec<f32> = (0..dw * dh).map(|i| (i / dw) as f32 - 1.71 + 0.007 * (i % dw) as f32).collect();
        let mut want = vec![0f32; dw * dh];
        let mut got = vec![0f32; dw * dh];
        remap(&src, w, h, 1, &mut want, dw, dh, &mx, &my, Interpolation::Lanczos4, Border::Replicate);
        remap_lanczos4_lanes_f32(&src, w, h, 1, &mut got, dw, dh, &mx, &my);
        for i in 0..dw * dh {
            assert!((want[i] - got[i]).abs() <= 2e-6 * want[i].abs().max(1.0), "{i}: {} {}", want[i], got[i]);
        }
    }

    #[test]
    fn the_lane_lanczos_remap_of_colour_frames_matches_the_reference() {
        let (w, h, cn) = (53usize, 41usize, 3usize);
        let src: Vec<f32> = (0..w * h * cn).map(|i| ((i * 2_654_435_761usize) % 65536) as f32 / 65535.0).collect();
        let (dw, dh) = (49usize, 37usize);
        let mx: Vec<f32> = (0..dw * dh).map(|i| (i % dw) as f32 + 1.37 - 0.011 * (i / dw) as f32).collect();
        let my: Vec<f32> = (0..dw * dh).map(|i| (i / dw) as f32 + 0.83 + 0.005 * (i % dw) as f32).collect();
        let mut want = vec![0f32; dw * dh * cn];
        let mut got = vec![0f32; dw * dh * cn];
        remap(&src, w, h, cn, &mut want, dw, dh, &mx, &my, Interpolation::Lanczos4, Border::Replicate);
        remap_lanczos4_lanes_f32(&src, w, h, cn, &mut got, dw, dh, &mx, &my);
        for i in 0..dw * dh * cn {
            assert!((want[i] - got[i]).abs() <= 2e-6 * want[i].abs().max(1.0), "{i}: {} {}", want[i], got[i]);
        }
    }

    #[test]
    #[ignore = "timing (local work)"]
    fn time_lane_lanczos_remap() {
        let (w, h) = (1024usize, 768usize);
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 2_654_435_761) % 65536) as f32).collect();
        let (dw, dh) = (1013usize, 746usize);
        let mx: Vec<f32> = (0..dw * dh).map(|i| (i % dw) as f32 + 5.37).collect();
        let my: Vec<f32> = (0..dw * dh).map(|i| (i / dw) as f32 + 9.71).collect();
        let mut dst = vec![0f32; dw * dh];
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        pool.install(|| {
            let t = std::time::Instant::now();
            for _ in 0..10 {
                remap_lanczos4_lanes_f32(&src, w, h, 1, &mut dst, dw, dh, &mx, &my);
            }
            eprintln!("lanes lanczos remap: {:.1} ms per frame", t.elapsed().as_secs_f64() * 100.0);
        });
    }

    #[test]
    fn catmull_rom_weights_sum_to_one_and_match_the_kernel() {
        let cr = |d: f32| {
            let d = d.abs();
            if d <= 1.0 {
                1.5 * d.powi(3) - 2.5 * d.powi(2) + 1.0
            } else if d < 2.0 {
                -0.5 * d.powi(3) + 2.5 * d.powi(2) - 4.0 * d + 2.0
            } else {
                0.0
            }
        };
        for k in 0..=100 {
            let t = k as f32 / 100.0;
            let w = catmull_rom_weights(t);
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-6, "t={t}");
            let want = [cr(t + 1.0), cr(t), cr(1.0 - t), cr(2.0 - t)];
            for i in 0..4 {
                assert!((w[i] - want[i]).abs() < 1e-6, "t={t} tap {i}");
            }
        }
    }

    #[test]
    fn catmull_rom_remap_keeps_constants_and_shifts_whole_samples() {
        let (w, h) = (23usize, 17usize);
        let src: Vec<f32> = (0..w * h).map(|i| ((i % w) * 7 + (i / w) * 31) as f32).collect();
        // a constant stays constant at every fraction
        let flat = vec![1000f32; w * h];
        let mx: Vec<f32> = (0..w * h).map(|i| (i % w) as f32 + 0.37).collect();
        let my: Vec<f32> = (0..w * h).map(|i| (i / w) as f32 - 0.61).collect();
        let mut out = vec![0f32; w * h];
        remap_catmull_rom_f32(&flat, w, h, 1, &mut out, w, h, &mx, &my);
        assert!(out.iter().all(|v| (v - 1000.0).abs() < 1e-3));
        // a whole shift on both axes is the translation, sample for sample
        let mx: Vec<f32> = (0..w * h).map(|i| (i % w) as f32 - 1.0).collect();
        let my: Vec<f32> = (0..w * h).map(|i| (i / w) as f32 - 2.0).collect();
        remap_catmull_rom_f32(&src, w, h, 1, &mut out, w, h, &mx, &my);
        for y in 2..h {
            for x in 1..w {
                assert_eq!(out[y * w + x], src[(y - 2) * w + x - 1], "({x}, {y})");
            }
        }
    }

    #[test]
    #[ignore = "timing (local work)"]
    fn time_lanczos_remap() {
        let (w, h) = (1024usize, 768usize);
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 2_654_435_761) % 65536) as f32).collect();
        let (dw, dh) = (1013usize, 746usize);
        let mx: Vec<f32> = (0..dw * dh).map(|i| (i % dw) as f32 + 5.37).collect();
        let my: Vec<f32> = (0..dw * dh).map(|i| (i / dw) as f32 + 9.71).collect();
        let mut dst = vec![0f32; dw * dh];
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        pool.install(|| {
            let t = std::time::Instant::now();
            for _ in 0..10 {
                remap(&src, w, h, 1, &mut dst, dw, dh, &mx, &my, Interpolation::Lanczos4, Border::Replicate);
            }
            eprintln!("lanczos remap: {:.2} ms per frame", t.elapsed().as_secs_f64() * 100.0);
        });
    }

    #[test]
    fn identity_is_exact() {
        let (w, h) = (37, 23);
        let src: Vec<f32> = (0..w * h).map(|i| (i % 17) as f32 * 0.03).collect();
        let id = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        for interp in [Interpolation::Nearest, Interpolation::Linear, Interpolation::Cubic, Interpolation::Lanczos4] {
            let mut dst = vec![0f32; w * h];
            warp_perspective(&src, w, h, 1, &mut dst, w, h, &id, false, interp, Border::Transparent);
            for y in 0..h {
                for x in 0..w {
                    // The last row and column keep their samples too: a point inside the source
                    // is computed from the neighbours it has (`remapBilinear` of OpenCV 4.11).
                    assert_eq!(dst[y * w + x], src[y * w + x], "{interp:?} {x},{y}");
                }
            }
        }
    }

    #[test]
    fn shift_moves_pixels() {
        let (w, h) = (16, 12);
        let src: Vec<u16> = (0..w * h * 3).map(|i| (i * 7 % 1000) as u16).collect();
        let shift = [1.0, 0.0, 2.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0];
        let mut dst = vec![0u16; w * h * 3];
        warp_perspective(&src, w, h, 3, &mut dst, w, h, &shift, false, Interpolation::Linear, Border::Transparent);
        for y in 1..h {
            for x in 2..w {
                for k in 0..3 {
                    assert_eq!(dst[(y * w + x) * 3 + k], src[((y - 1) * w + x - 2) * 3 + k]);
                }
            }
        }
        assert_eq!(dst[0], 0);
    }

    #[test]
    fn tables_sum_to_one() {
        for t in [bilinear_tab(), bicubic_tab(), lanczos4_tab()] {
            let k2 = t.len() / 1024;
            for a in 0..1024 {
                let s: f32 = t[a * k2..(a + 1) * k2].iter().sum();
                assert!((s - 1.0).abs() < 1e-5);
            }
        }
        assert_eq!(border_interpolate(-1, 10, false), 1);
        assert_eq!(border_interpolate(10, 10, false), 8);
        assert_eq!(border_interpolate(-1, 10, true), -1);
    }
}
