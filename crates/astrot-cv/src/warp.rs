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

use rayon::prelude::*;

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
}

impl Sample for f32 {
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

/// `cvRound(float)` / `cvRound(double)` (round half to even; NaN and overflow give `INT_MIN`).
fn cv_round(v: f64) -> i32 {
    let r = v.round_ties_even();
    if r.is_nan() || r >= 2_147_483_648.0 || r < -2_147_483_648.0 { i32::MIN } else { r as i32 }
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
    let t1: Vec<Vec<f32>> = (0..n).map(|i| one(i as f32 * scale)).collect();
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
                for e in d.iter_mut() {
                    *e = cval;
                }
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
                    for e in d.iter_mut() {
                        *e = cval;
                    }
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
            }
        }
        Interpolation::Cubic => kernel_nxn::<T, 4>(src, d, sx0, sy0, &bicubic_tab()[alpha * 16..alpha * 16 + 16], constant, cval, edge),
        Interpolation::Lanczos4 => kernel_nxn::<T, 8>(src, d, sx0, sy0, &lanczos4_tab()[alpha * 64..alpha * 64 + 64], constant, cval, edge),
    }
}

/// `remapBicubic` (`K = 4`) and `remapLanczos4` (`K = 8`) for one pixel.
#[allow(clippy::too_many_arguments)] // the sample position, its weights and the edge rules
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
        for (k, dk) in d.iter_mut().enumerate().take(cn) {
            let mut sum = 0f32;
            for r in 0..K {
                let row = sy + r as i32;
                let mut rs = src.at(row, sx, k) * w[r * K];
                for c in 1..K {
                    rs += src.at(row, sx + c as i32, k) * w[r * K + c];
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
        for i in 0..K {
            xs[i] = border_replicate(sx + i as i32, sw);
            ys[i] = border_replicate(sy + i as i32, sh);
        }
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
        for e in d.iter_mut() {
            *e = cval;
        }
        return;
    }
    let mut xs = [0i32; K];
    let mut ys = [0i32; K];
    for i in 0..K {
        xs[i] = border_interpolate(sx + i as i32, sw, constant);
        ys[i] = border_interpolate(sy + i as i32, sh, constant);
    }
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
    dst.par_chunks_mut(dw * cn).enumerate().for_each(|(y, row)| {
        let yf = y as f64;
        let mut xb = 0usize;
        while xb < dw {
            let bw = bw0.min(dw - xb);
            let xbf = xb as f64;
            let x0 = mm[0] * xbf + mm[1] * yf + mm[2];
            let y0 = mm[3] * xbf + mm[4] * yf + mm[5];
            let w0 = mm[6] * xbf + mm[7] * yf + mm[8];
            for x1 in 0..bw {
                let x1f = x1 as f64;
                let mut w = w0 + mm[6] * x1f;
                let px = &mut row[(xb + x1) * cn..(xb + x1 + 1) * cn];
                if interp == Interpolation::Nearest {
                    w = if w != 0.0 { 1.0 / w } else { 0.0 };
                    let fx = ((x0 + mm[0] * x1f) * w).min(f64::from(i32::MAX)).max(f64::from(i32::MIN));
                    let fy = ((y0 + mm[3] * x1f) * w).min(f64::from(i32::MAX)).max(f64::from(i32::MIN));
                    let sx = cv_round(fx).clamp(-32768, 32767);
                    let sy = cv_round(fy).clamp(-32768, 32767);
                    sample_pixel(&s, px, sx, sy, 0, interp, border);
                } else {
                    w = if w != 0.0 { f64::from(INTER_TAB_SIZE) / w } else { 0.0 };
                    let fx = ((x0 + mm[0] * x1f) * w).min(f64::from(i32::MAX)).max(f64::from(i32::MIN));
                    let fy = ((y0 + mm[3] * x1f) * w).min(f64::from(i32::MAX)).max(f64::from(i32::MIN));
                    let ix = cv_round(fx);
                    let iy = cv_round(fy);
                    let sx = (ix >> INTER_BITS).clamp(-32768, 32767);
                    let sy = (iy >> INTER_BITS).clamp(-32768, 32767);
                    let alpha = ((iy & (INTER_TAB_SIZE - 1)) * INTER_TAB_SIZE + (ix & (INTER_TAB_SIZE - 1))) as usize;
                    sample_pixel(&s, px, sx, sy, alpha, interp, border);
                }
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
    dst.par_chunks_mut(dw * cn).enumerate().for_each(|(y, row)| {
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
                for e in px.iter_mut() {
                    *e = cval;
                }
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

#[cfg(test)]
mod tests {
    use super::*;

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
                    // Bilinear sampling leaves the last row and column untouched with a transparent border.
                    let keep = interp == Interpolation::Linear && (x == w - 1 || y == h - 1);
                    let want = if keep { 0.0 } else { src[y * w + x] };
                    assert_eq!(dst[y * w + x], want, "{interp:?} {x},{y}");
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
