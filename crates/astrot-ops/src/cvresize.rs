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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CvInterp {
    Nearest,
    Linear,
    Cubic,
    Area,
    Lanczos4,
}

/// Sample depth of the OpenCV matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CvDepth {
    /// `CV_32F`.
    F32,
    /// `CV_16U`: samples are integer values held in `f32`.
    U16,
}

/// `cvRound` on a double (round half to even, as `_mm_cvtsd_si32`).
fn cv_round_f64(x: f64) -> i64 {
    x.round_ties_even() as i64
}

fn cv_floor_f32(x: f32) -> i32 {
    x.floor() as i32
}

fn cv_floor_f64(x: f64) -> i32 {
    x.floor() as i32
}

fn cv_ceil_f64(x: f64) -> i32 {
    x.ceil() as i32
}

/// `saturate_cast<ushort>(float)`: `cvRound` (round half to even; out-of-range values give
/// `INT_MIN`, which saturates to 0) then saturation.
fn sat_u16(v: f32) -> f32 {
    if v.is_nan() || v.abs() >= 2_147_483_648.0 {
        return 0.0;
    }
    v.round_ties_even().clamp(0.0, 65535.0)
}

/// OpenCV `interpolateCubic` (A = -0.75), in single precision.
pub fn interpolate_cubic(x: f32) -> [f32; 4] {
    const A: f32 = -0.75;
    let c0 = ((A * (x + 1.0) - 5.0 * A) * (x + 1.0) + 8.0 * A) * (x + 1.0) - 4.0 * A;
    let c1 = ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
    let c2 = ((A + 2.0) * (1.0 - x) - (A + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
    let c3 = 1.0 - c0 - c1 - c2;
    [c0, c1, c2, c3]
}

/// OpenCV `interpolateLanczos4`: double-precision sine and cosine (glibc), float sums.
pub fn interpolate_lanczos4(x: f32) -> [f32; 8] {
    // OpenCV's `s45 = 0.70710678118654752440084436210485` rounds to this double.
    const S45: f64 = std::f64::consts::FRAC_1_SQRT_2;
    const CS: [[f64; 2]; 8] = [[1.0, 0.0], [-S45, -S45], [0.0, 1.0], [S45, -S45], [-1.0, 0.0], [S45, S45], [0.0, -1.0], [-S45, S45]];
    let pi = std::f64::consts::PI;
    let mut coeffs = [0f32; 8];
    let mut sum = 0f32;
    let y0 = f64::from(-(x + 3.0)) * pi * 0.25;
    // `libm` gives the bits of glibc on every system; the `std` of Windows and macOS rounds a few
    // arguments differently, which would move the weights of the kernel by one unit in the last place.
    let (s0, c0) = (libm::sin(y0), libm::cos(y0));
    for (i, c) in coeffs.iter_mut().enumerate() {
        let y0_ = x + 3.0 - i as f32;
        if y0_.abs() >= 1e-6 {
            let y = f64::from(-y0_) * pi * 0.25;
            *c = ((CS[i][0] * s0 + CS[i][1] * c0) / (y * y)) as f32;
        } else {
            *c = 1e30;
        }
        sum += *c;
    }
    let inv = 1.0f32 / sum;
    for c in coeffs.iter_mut() {
        *c *= inv;
    }
    coeffs
}

/// Interleaved image (`cn` channels per pixel).
struct Mat<'a> {
    data: &'a [f32],
    w: usize,
    h: usize,
    cn: usize,
}

impl Mat<'_> {
    fn row(&self, y: usize) -> &[f32] {
        let s = self.w * self.cn;
        &self.data[y * s..(y + 1) * s]
    }
}

/// `cv::resize(src, dst, Size(nw, nh), 0, 0, interp)` on an interleaved buffer.
#[allow(clippy::too_many_arguments)]
pub fn resize_interleaved(src: &[f32], w: usize, h: usize, cn: usize, nw: usize, nh: usize, interp: CvInterp, depth: CvDepth) -> Vec<f32> {
    if nw == w && nh == h {
        return src.to_vec();
    }
    let m = Mat { data: src, w, h, cn };
    let inv_scale_x = nw as f64 / w as f64;
    let inv_scale_y = nh as f64 / h as f64;
    if interp == CvInterp::Nearest {
        return resize_nn(&m, nw, nh, inv_scale_x, inv_scale_y);
    }
    let scale_x = 1.0 / inv_scale_x;
    let scale_y = 1.0 / inv_scale_y;
    let iscale_x = cv_round_f64(scale_x);
    let iscale_y = cv_round_f64(scale_y);
    let is_area_fast = (scale_x - iscale_x as f64).abs() < f64::EPSILON && (scale_y - iscale_y as f64).abs() < f64::EPSILON;
    let mut interp = interp;
    if interp == CvInterp::Linear && is_area_fast && iscale_x == 2 && iscale_y == 2 {
        interp = CvInterp::Area;
    }
    if interp == CvInterp::Area && scale_x >= 1.0 && scale_y >= 1.0 {
        if is_area_fast {
            return resize_area_fast(&m, nw, nh, iscale_x as usize, iscale_y as usize, depth);
        }
        return resize_area(&m, nw, nh, scale_x, scale_y, depth);
    }
    resize_generic(&m, nw, nh, inv_scale_x, inv_scale_y, scale_x, scale_y, interp, depth)
}

/// OpenCV `resizeNN`.
fn resize_nn(m: &Mat, nw: usize, nh: usize, inv_scale_x: f64, inv_scale_y: f64) -> Vec<f32> {
    let (ifx, ify) = (1.0 / inv_scale_x, 1.0 / inv_scale_y);
    let cn = m.cn;
    let mut out = vec![0f32; nw * nh * cn];
    let xofs: Vec<usize> = crate::parx::collect_range(nw, |x| (cv_floor_f64(x as f64 * ifx).max(0) as usize).min(m.w - 1));
    crate::parx::chunks_mut_enum(&mut (out)[..], nw * cn, |y, row_out| {
        if y >= nh {
            return;
        }
        let sy = (cv_floor_f64(y as f64 * ify).max(0) as usize).min(m.h - 1);
        let row = m.row(sy);
        for (x, &sx) in xofs.iter().enumerate() {
            for c in 0..cn {
                row_out[x * cn + c] = row[sx * cn + c];
            }
        }
    });
    out
}

/// OpenCV `resizeAreaFast_` (integer shrink factors).
fn resize_area_fast(m: &Mat, nw: usize, nh: usize, sx: usize, sy: usize, depth: CvDepth) -> Vec<f32> {
    let cn = m.cn;
    let area = sx * sy;
    let scale = 1.0f32 / area as f32;
    let dwidth = nw * cn;
    let swidth = m.w * cn;
    let dwidth1 = (m.w / sx) * cn;
    let mut out = vec![0f32; dwidth * nh];
    // ofs[k] for k over (row, column) of the block, in OpenCV's order.
    let mut ofs = Vec::with_capacity(area);
    for r in 0..sy {
        for c in 0..sx {
            ofs.push((r, c * cn));
        }
    }
    let float_fast = depth == CvDepth::F32 && sx == 2 && sy == 2 && (cn == 1 || cn == 4);
    let u16_fast = depth == CvDepth::U16 && sx == 2 && sy == 2 && (cn == 1 || cn == 3 || cn == 4);
    if dwidth > 0 && nh > 0 {
        crate::parx::chunks_mut_enum(&mut out, dwidth, |dy, d| {
            let sy0 = dy * sy;
            if sy0 >= m.h {
                return;
            }
            let w = if sy0 + sy <= m.h { dwidth1 } else { 0 };
            let mut dx = 0usize;
            if float_fast && w > 0 {
                let (s0, s1) = (m.row(sy0), m.row(sy0 + 1));
                let vec_end = w - w % 4;
                while dx < vec_end {
                    // cn == 1: pairs of neighbours; cn == 4: blocks of 4 channels.
                    for lane in 0..4 {
                        let x = dx + lane;
                        let (a, b, c, e) = if cn == 1 {
                            (s0[2 * x], s0[2 * x + 1], s1[2 * x], s1[2 * x + 1])
                        } else {
                            let p = (x / 4) * 8 + x % 4;
                            (s0[p], s0[p + 4], s1[p], s1[p + 4])
                        };
                        d[x] = ((a + b) + (c + e)) * 0.25;
                    }
                    dx += 4;
                }
            }
            if u16_fast && w > 0 {
                let (s0, s1) = (m.row(sy0), m.row(sy0 + 1));
                while dx < w {
                    let px = dx / cn;
                    let ch = dx % cn;
                    let i0 = px * 2 * cn + ch;
                    let sum = s0[i0] as u32 + s0[i0 + cn] as u32 + s1[i0] as u32 + s1[i0 + cn] as u32;
                    d[dx] = ((sum + 2) >> 2) as f32;
                    dx += 1;
                }
            }
            // Generic scalar loop: sum over the block, four at a time (CV_ENABLE_UNROLLED).
            while dx < w {
                let px = dx / cn;
                let ch = dx % cn;
                let base = px * sx * cn + ch;
                let at = |k: usize| -> f32 {
                    let (r, c) = ofs[k];
                    m.row(sy0 + r)[base + c]
                };
                let mut sum = 0f32;
                let mut k = 0;
                while k + 4 <= area {
                    sum += ((at(k) + at(k + 1)) + at(k + 2)) + at(k + 3);
                    k += 4;
                }
                while k < area {
                    sum += at(k);
                    k += 1;
                }
                let v = sum * scale;
                d[dx] = if depth == CvDepth::U16 { sat_u16(v) } else { v };
                dx += 1;
            }
            // Partial blocks at the right/bottom edge (not reached for exact integer factors).
            while dx < dwidth {
                let px = dx / cn;
                let ch = dx % cn;
                let sx0 = px * sx * cn + ch;
                let (mut sum, mut count) = (0f32, 0u32);
                for r in 0..sy {
                    if sy0 + r >= m.h {
                        break;
                    }
                    let row = m.row(sy0 + r);
                    let mut c = 0;
                    while c < sx * cn {
                        if sx0 + c >= swidth {
                            break;
                        }
                        sum += row[sx0 + c];
                        count += 1;
                        c += cn;
                    }
                }
                let v = if count > 0 { sum / count as f32 } else { 0.0 };
                d[dx] = if depth == CvDepth::U16 { sat_u16(v) } else { v };
                dx += 1;
            }
        });
    }
    out
}

struct Decimate {
    si: usize,
    di: usize,
    alpha: f32,
}

/// OpenCV `computeResizeAreaTab`.
fn area_tab(ssize: usize, dsize: usize, cn: usize, scale: f64) -> Vec<Decimate> {
    let mut tab = Vec::with_capacity(ssize * 2);
    for dx in 0..dsize {
        let fsx1 = dx as f64 * scale;
        let fsx2 = fsx1 + scale;
        let cell_width = scale.min(ssize as f64 - fsx1);
        let mut sx1 = cv_ceil_f64(fsx1);
        let mut sx2 = cv_floor_f64(fsx2);
        sx2 = sx2.min(ssize as i32 - 1);
        sx1 = sx1.min(sx2);
        if f64::from(sx1) - fsx1 > 1e-3 {
            tab.push(Decimate { di: dx * cn, si: (sx1 - 1) as usize * cn, alpha: ((f64::from(sx1) - fsx1) / cell_width) as f32 });
        }
        for sx in sx1..sx2 {
            tab.push(Decimate { di: dx * cn, si: sx as usize * cn, alpha: (1.0 / cell_width) as f32 });
        }
        if fsx2 - f64::from(sx2) > 1e-3 {
            tab.push(Decimate {
                di: dx * cn,
                si: sx2 as usize * cn,
                alpha: ((fsx2 - f64::from(sx2)).min(1.0).min(cell_width) / cell_width) as f32,
            });
        }
    }
    tab
}

/// OpenCV `resizeArea_` (`ResizeArea_Invoker`) for non-integer shrink factors.
fn resize_area(m: &Mat, nw: usize, nh: usize, scale_x: f64, scale_y: f64, depth: CvDepth) -> Vec<f32> {
    let cn = m.cn;
    let xtab = area_tab(m.w, nw, cn, scale_x);
    let ytab = area_tab(m.h, nh, 1, scale_y);
    let dwidth = nw * cn;
    let mut out = vec![0f32; dwidth * nh];
    if ytab.is_empty() || dwidth == 0 || nh == 0 {
        return out;
    }
    let cast = |v: f32| if depth == CvDepth::U16 { sat_u16(v) } else { v };
    // Group contiguous ytab entries by destination row `dy` so each output row is independent.
    let mut row_ranges = vec![(0usize, 0usize); nh];
    let mut idx = 0usize;
    while idx < ytab.len() {
        let dy = ytab[idx].di;
        let start = idx;
        while idx < ytab.len() && ytab[idx].di == dy {
            idx += 1;
        }
        if dy < nh {
            row_ranges[dy] = (start, idx);
        }
    }
    let process_row = |dy: usize, d: &mut [f32], buf: &mut [f32], sum: &mut [f32]| {
        let (start, end) = row_ranges[dy];
        if start == end {
            return;
        }
        sum.fill(0.0);
        for (ti, t) in ytab[start..end].iter().enumerate() {
            let beta = t.alpha;
            let s = m.row(t.si);
            buf.fill(0.0);
            for k in &xtab {
                for c in 0..cn {
                    buf[k.di + c] += s[k.si + c] * k.alpha;
                }
            }
            if ti == 0 {
                for dx in 0..dwidth {
                    sum[dx] = beta * buf[dx];
                }
            } else {
                for dx in 0..dwidth {
                    sum[dx] += beta * buf[dx];
                }
            }
        }
        for dx in 0..dwidth {
            d[dx] = cast(sum[dx]);
        }
    };
    if out.len() < crate::parx::MIN_LEN {
        let (mut buf, mut sum) = (vec![0f32; dwidth], vec![0f32; dwidth]);
        for (dy, d) in out.chunks_exact_mut(dwidth).enumerate() {
            process_row(dy, d, &mut buf, &mut sum);
        }
    } else {
        use rayon::prelude::*;
        out.par_chunks_exact_mut(dwidth).enumerate().for_each_init(
            || (vec![0f32; dwidth], vec![0f32; dwidth]),
            |(buf, sum), (dy, d)| {
                crate::parx::simd(|| process_row(dy, d, buf, sum));
            },
        );
    }
    out
}

/// OpenCV `resizeGeneric_` with the coefficient tables of `hal::resize`.
#[allow(clippy::too_many_arguments)]
fn resize_generic(
    m: &Mat,
    nw: usize,
    nh: usize,
    inv_scale_x: f64,
    inv_scale_y: f64,
    scale_x: f64,
    scale_y: f64,
    interp: CvInterp,
    depth: CvDepth,
) -> Vec<f32> {
    let cn = m.cn;
    let src_w = m.w as i32;
    let area_mode = interp == CvInterp::Area;
    let ksize: usize = match interp {
        CvInterp::Cubic => 4,
        CvInterp::Lanczos4 => 8,
        _ => 2,
    };
    let ksize2 = (ksize / 2) as i32;
    let tapered = matches!(interp, CvInterp::Cubic | CvInterp::Lanczos4);
    let coeffs = |f: f32| -> Vec<f32> {
        match interp {
            CvInterp::Cubic => interpolate_cubic(f).to_vec(),
            CvInterp::Lanczos4 => interpolate_lanczos4(f).to_vec(),
            _ => vec![1.0 - f, f],
        }
    };
    let width = nw * cn;
    let mut xofs = vec![0i32; width];
    let mut alpha = vec![0f32; width * ksize];
    let (mut xmin, mut xmax) = (0usize, nw);
    for dx in 0..nw {
        let (mut sx, mut fx);
        if !area_mode {
            fx = ((dx as f64 + 0.5) * scale_x - 0.5) as f32;
            sx = cv_floor_f32(fx);
            fx -= sx as f32;
        } else {
            sx = cv_floor_f64(dx as f64 * scale_x);
            fx = ((dx as f64 + 1.0) - f64::from(sx + 1) * inv_scale_x) as f32;
            fx = if fx <= 0.0 { 0.0 } else { fx - fx.floor() };
        }
        if sx < ksize2 - 1 {
            xmin = dx + 1;
            if sx < 0 && !tapered {
                fx = 0.0;
                sx = 0;
            }
        }
        if sx + ksize2 >= src_w {
            xmax = xmax.min(dx);
            if sx >= src_w - 1 && !tapered {
                fx = 0.0;
                sx = src_w - 1;
            }
        }
        let cb = coeffs(fx);
        for k in 0..cn {
            xofs[dx * cn + k] = sx * cn as i32 + k as i32;
            for j in 0..ksize {
                alpha[(dx * cn + k) * ksize + j] = cb[j];
            }
        }
    }
    let mut yofs = vec![0i32; nh];
    let mut beta = vec![0f32; nh * ksize];
    for dy in 0..nh {
        let (sy, mut fy);
        if !area_mode {
            fy = ((dy as f64 + 0.5) * scale_y - 0.5) as f32;
            sy = cv_floor_f32(fy);
            fy -= sy as f32;
        } else {
            sy = cv_floor_f64(dy as f64 * scale_y);
            fy = ((dy as f64 + 1.0) - f64::from(sy + 1) * inv_scale_y) as f32;
            fy = if fy <= 0.0 { 0.0 } else { fy - fy.floor() };
        }
        yofs[dy] = sy;
        let cb = coeffs(fy);
        beta[dy * ksize..(dy + 1) * ksize].copy_from_slice(&cb);
    }
    let (xmin, xmax) = (xmin * cn, xmax * cn);
    let swidth = (m.w * cn) as i32;
    let cni = cn as i32;
    // Horizontal pass of one source row.
    let hresize = |s: &[f32]| -> Vec<f32> {
        let mut d = vec![0f32; width];
        let at = |i: i32| -> f32 {
            let mut j = i;
            while j < 0 {
                j += cni;
            }
            while j >= swidth {
                j -= cni;
            }
            s[j as usize]
        };
        match ksize {
            2 => {
                for dx in 0..width {
                    let sx = xofs[dx];
                    d[dx] = if dx < xmax {
                        s[sx as usize] * alpha[dx * 2] + s[(sx + cni) as usize] * alpha[dx * 2 + 1]
                    } else {
                        s[sx as usize]
                    };
                }
            }
            _ => {
                let half = (ksize as i32 / 2 - 1) * cni;
                for dx in 0..width {
                    let a = &alpha[dx * ksize..(dx + 1) * ksize];
                    let sx = xofs[dx] - half;
                    let mut v = 0f32;
                    if dx < xmin || dx >= xmax {
                        for (j, aj) in a.iter().enumerate() {
                            v += at(sx + j as i32 * cni) * aj;
                        }
                    } else {
                        v = s[sx as usize] * a[0];
                        for (j, aj) in a.iter().enumerate().skip(1) {
                            v += s[(sx + j as i32 * cni) as usize] * aj;
                        }
                    }
                    d[dx] = v;
                }
            }
        }
        d
    };
    // OpenCV runs both passes over row ranges on its threads; every row is its own sum, so the
    // rows run on every core here too and give the same samples.
    use rayon::prelude::*;
    let hrows: Vec<Vec<f32>> = (0..m.h).into_par_iter().map(|y| hresize(m.row(y))).collect();
    let clip = |x: i32, a: i32, b: i32| -> usize { (if x >= a { if x < b { x } else { b - 1 } } else { a }) as usize };
    // Vertical pass: number of leading samples handled by the vector kernel with the
    // right-nested chain (the rest is the scalar loop, left to right).
    let nested_end = match (depth, interp) {
        (CvDepth::F32, CvInterp::Cubic | CvInterp::Lanczos4) => width & !3,
        (CvDepth::U16, CvInterp::Cubic) => width & !7,
        _ => 0,
    };
    let mut out = vec![0f32; width * nh];
    if width == 0 {
        return out;
    }
    crate::parx::chunks_mut_enum(&mut out[..], width, |dy, d| {
        let sy0 = yofs[dy];
        let b = &beta[dy * ksize..(dy + 1) * ksize];
        let rows: Vec<&[f32]> = (0..ksize).map(|k| hrows[clip(sy0 - ksize2 + 1 + k as i32, 0, m.h as i32)].as_slice()).collect();
        for x in 0..width {
            let v = if x < nested_end {
                let mut acc = rows[ksize - 1][x] * b[ksize - 1];
                for k in (0..ksize - 1).rev() {
                    // IEEE addition is commutative: this is `S_k * b_k + acc`.
                    acc += rows[k][x] * b[k];
                }
                acc
            } else {
                let mut acc = rows[0][x] * b[0];
                for k in 1..ksize {
                    acc += rows[k][x] * b[k];
                }
                acc
            };
            d[x] = if depth == CvDepth::U16 { sat_u16(v) } else { v };
        }
    });
    out
}

/// the engine `cvResizeGaussian` on planar data: channels are interleaved in BGR order for the
/// OpenCV call, resized, optionally de-ringed (cubic and Lanczos4 with `clamp`: an area-resized
/// guide is copied where `out < 0.98 * guide`, mask dilated by a 3x3 cross), and split back.
#[allow(clippy::too_many_arguments)]
pub fn cv_resize(
    planes: &[&[f32]],
    w: usize,
    h: usize,
    nw: usize,
    nh: usize,
    interp: CvInterp,
    depth: CvDepth,
    clamp: bool,
) -> Vec<Vec<f32>> {
    let cn = planes.len();
    // the engine planar R, G, B -> interleaved B, G, R.
    let order: Vec<usize> = if cn == 3 { vec![2, 1, 0] } else { (0..cn).collect() };
    let mut inter = vec![0f32; w * h * cn];
    if cn > 0 {
        crate::parx::chunks_mut_enum(&mut inter[..], cn, |p, px| {
            for (k, &c) in order.iter().enumerate() {
                px[k] = planes[c][p];
            }
        });
    }
    let mut out = resize_interleaved(&inter, w, h, cn, nw, nh, interp, depth);
    if clamp && matches!(interp, CvInterp::Cubic | CvInterp::Lanczos4) {
        let guide = resize_interleaved(&inter, w, h, cn, nw, nh, CvInterp::Area, depth);
        dering_interleaved(&mut out, &guide, nw, nh, cn, depth);
    }
    let mut res = vec![vec![0f32; nw * nh]; cn];
    for (c, plane) in res.iter_mut().enumerate() {
        let k = order.iter().position(|&o| o == c).unwrap_or(c);
        crate::parx::each_mut_enum(&mut plane[..], |p, v| {
            *v = out[p * cn + k];
        });
    }
    res
}

/// `CLAMPING_FACTOR` in the engine's `opencv.cpp`.
const CLAMPING_FACTOR: f32 = 0.98;

/// `tmp1 = (out < CLAMPING_FACTOR * guide); dilate(tmp1, 3x3 ellipse); guide.copyTo(out, tmp1)`
/// on interleaved data: OpenCV compares channel-wise and dilates each channel plane.
fn dering_interleaved(out: &mut [f32], guide: &[f32], w: usize, h: usize, cn: usize, depth: CvDepth) {
    let thr: Vec<f32> = guide
        .iter()
        .map(|&g| {
            let t = g * CLAMPING_FACTOR;
            if depth == CvDepth::U16 { sat_u16(t) } else { t }
        })
        .collect();
    let mask: Vec<bool> = out.iter().zip(&thr).map(|(&o, &t)| o < t).collect();
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                for c in 0..cn {
                    let i = (y * w + x) * cn + c;
                    let hit = mask[i]
                        || (x > 0 && mask[i - cn])
                        || (x + 1 < w && mask[i + cn])
                        || (y > 0 && mask[i - w * cn])
                        || (y + 1 < h && mask[i + w * cn]);
                    if hit {
                        out[i] = guide[i];
                    }
                }
            }
        }
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn lanczos_coefficients_sum_to_one_and_pick_the_sample_at_zero() {
        let c = interpolate_lanczos4(0.0);
        assert_eq!(c[3], 1.0);
        assert!(c.iter().enumerate().all(|(i, v)| i == 3 || v.abs() < 1e-20));
        let c = interpolate_lanczos4(0.3);
        let s: f32 = c.iter().sum();
        assert!((s - 1.0).abs() < 1e-6);
    }

    #[test]
    fn area_fast_2x2_float_vector_and_scalar_orders() {
        // 10 columns -> 5 outputs: 4 by the vector kernel, 1 by the scalar loop.
        let w = 10;
        let src: Vec<f32> = (0..w * 2).map(|i| 0.1 + i as f32 * 0.013).collect();
        let out = resize_interleaved(&src, w, 2, 1, 5, 1, CvInterp::Area, CvDepth::F32);
        let (s0, s1) = (&src[..w], &src[w..]);
        for x in 0..4 {
            assert_eq!(out[x], ((s0[2 * x] + s0[2 * x + 1]) + (s1[2 * x] + s1[2 * x + 1])) * 0.25);
        }
        assert_eq!(out[4], (((s0[8] + s0[9]) + s1[8]) + s1[9]) * 0.25);
    }

    #[test]
    fn u16_rounds_half_to_even() {
        assert_eq!(sat_u16(2.5), 2.0);
        assert_eq!(sat_u16(3.5), 4.0);
        assert_eq!(sat_u16(-3.0), 0.0);
        assert_eq!(sat_u16(70000.0), 65535.0);
    }

    #[test]
    fn identity_size_is_a_copy() {
        let src = vec![0.5f32; 12];
        assert_eq!(resize_interleaved(&src, 4, 3, 1, 4, 3, CvInterp::Lanczos4, CvDepth::F32), src);
    }
}
