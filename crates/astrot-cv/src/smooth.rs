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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file reproduces selected filter behaviour of OpenCV 4.5.3 and 4.11.0 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0: GaussianBlur, medianBlur
// and the CPU CV_32F bilateralFilter. Original copyright (C) 2000-2021 Intel Corporation,
// NVIDIA Corporation, Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

use crate::parx::{middle, taps};

pub fn gaussian_kernel(n: usize, sigma: f64) -> Vec<f32> {
    kernel_f64(n, sigma).iter().map(|v| *v as f32).collect()
}

/// The taps in double precision, before they are rounded to the type the filter wants.
fn kernel_f64(n: usize, sigma: f64) -> Vec<f64> {
    assert!(n > 0);
    if sigma <= 0.0 {
        // `getGaussianKernelBitExact` answers a non-positive sigma with the binomial kernels,
        // rounded to the exact binary fractions the source lists.
        let exact: &[f64] = match n {
            1 => &[1.0],
            3 => &[0.25, 0.5, 0.25],
            5 => &[0.0625, 0.25, 0.375, 0.25, 0.0625],
            7 => &[0.03125, 0.109375, 0.21875, 0.28125, 0.21875, 0.109375, 0.03125],
            9 => &[
                4.0 / 256.0,
                13.0 / 256.0,
                30.0 / 256.0,
                51.0 / 256.0,
                60.0 / 256.0,
                51.0 / 256.0,
                30.0 / 256.0,
                13.0 / 256.0,
                4.0 / 256.0,
            ],
            _ => &[],
        };
        if !exact.is_empty() {
            return exact.to_vec();
        }
    }
    let sigma_x = if sigma > 0.0 { sigma } else { n as f64 * 0.15 + 0.35 };
    let scale2x = -0.125 / (sigma_x * sigma_x);
    let half = (n - 1) / 2;

    let mut values = Vec::with_capacity(half + 1);
    let mut sum = 0.0_f64;
    let mut x = 1 - n as i64;
    for _ in 0..half {
        let t = ((x * x) as f64 * scale2x).exp();
        values.push(t);
        sum += t;
        x += 2;
    }
    sum = sum * 2.0 + 1.0;

    let mul = 1.0 / sum;
    let mut k = vec![0.0_f64; n];
    for (i, t) in values.iter().enumerate() {
        let v = t * mul;
        k[i] = v;
        k[n - 1 - i] = v;
    }
    k[half] = mul;
    k
}

/// The taps a 16-bit image is blurred with (`ufixedpoint32`, sixteen fractional bits). OpenCV
/// rounds them one at a time, carries the rounding error over to the next tap and sets the centre
/// to whatever is left, so that the taps add up to exactly one (`getGaussianKernelFixedPoint_ED`).
pub fn gaussian_kernel_fixed(n: usize, sigma: f64) -> Vec<u32> {
    let k = kernel_f64(n, sigma);
    let (half, scale) = (n / 2, 65_536.0_f64);
    let (mut out, mut err, mut sum) = (vec![0_u32; n], 0.0_f64, 0_i64);
    for i in 0..half {
        let adj = k[i] * scale + err;
        let v = adj.round_ties_even() as i64;
        err = adj - v as f64;
        out[i] = v as u32;
        out[n - 1 - i] = v as u32;
        sum += v;
    }
    out[half] = (65_536 - 2 * sum) as u32;
    out
}

/// The taps an 8-bit image is blurred with (`ufixedpoint16`, eight fractional bits): the same
/// error-diffused rounding as [`gaussian_kernel_fixed`], the centre taking what is left of 256.
pub fn gaussian_kernel_fixed8(n: usize, sigma: f64) -> Vec<u32> {
    let k = kernel_f64(n, sigma);
    let (half, scale) = (n / 2, 256.0_f64);
    let (mut out, mut err, mut sum) = (vec![0_u32; n], 0.0_f64, 0_i64);
    for i in 0..half {
        let adj = k[i] * scale + err;
        let v = adj.round_ties_even() as i64;
        err = adj - v as f64;
        out[i] = v as u32;
        out[n - 1 - i] = v as u32;
        sum += v;
    }
    out[half] = (256 - 2 * sum) as u32;
    out
}

/// `GaussianBlur` on 8-bit samples with the size of the kernel given, the bit-exact fixed-point
/// path of OpenCV (`GaussianBlurFixedPoint`): the row pass sums `tap * sample` in `ufixedpoint16`
/// (eight fractional bits), the column pass sums `tap * row` in `ufixedpoint32` and rounds half up
/// back to a byte, the border mirrored without its edge (`BORDER_REFLECT_101`).
pub fn gaussian_blur_8u_ksize(src: &[u8], dst: &mut [u8], width: usize, height: usize, ksize: usize, sigma: f64) {
    assert_eq!(src.len(), width * height);
    assert_eq!(dst.len(), width * height);
    let kw = ksize.max(1) | 1;
    if kw == 1 {
        dst.copy_from_slice(src);
        return;
    }
    let k = gaussian_kernel_fixed8(kw, sigma);
    let half = kw / 2;
    let along: Vec<(u32, usize)> = k.iter().copied().enumerate().skip(1).map(|(j, tap)| (tap, j)).collect();
    let mut buf = vec![0_u32; src.len()];
    crate::parx::chunks_mut_enum_init(&mut buf[..], width, Vec::new, |y, out, line: &mut Vec<u32>| {
        taps::extend(line, &src[y * width..y * width + width], half, |i| reflect101(i, width), u32::from);
        taps::sums(line, out, 0, &along, |v| k[0] * v, |s, tap, v| s + tap * v, |s| s.min(u32::from(u16::MAX)));
    });
    // a tap stays below 2^9 and a row sum below 2^16: the sums of the columns fit in 32 bits
    taps::strips(dst, width, kw, 4, Vec::new, |y, x0, out, down: &mut Vec<(u32, usize)>| {
        let row = |j: usize| reflect101(y as i64 + j as i64 - half as i64, height) * width + x0;
        down.clear();
        down.extend(along.iter().map(|&(tap, j)| (tap, row(j))));
        taps::sums(&buf, out, row(0), down, |v| k[0] * v, |s, tap, v| s + tap * v, |s| ((s + (1 << 15)) >> 16).min(255) as u8);
    });
}

/// The kernel size OpenCV derives from sigma: `cvRound(sigma * 4 * 2 + 1) | 1` for every depth
/// but `CV_8U`, which uses 3 instead of 4. `cvRound` rounds halves to even.
pub fn kernel_size(sigma: f64, eight_bit: bool) -> usize {
    let span = if eight_bit { 3.0 } else { 4.0 };
    let n = (sigma * span * 2.0 + 1.0).round_ties_even();
    (n as i64 | 1).max(1) as usize
}

/// [`reflect101`] for the other crates of the suite.
pub fn reflect101_pub(p: i64, len: usize) -> usize {
    reflect101(p, len)
}

/// `borderInterpolate(p, len, BORDER_REFLECT_101)`, OpenCV's default border: the edge pixel is
/// the mirror, so the sample before it is the second pixel, not the first.
pub(crate) fn reflect101(p: i64, len: usize) -> usize {
    let len = len as i64;
    let mut p = p;
    if p >= 0 && p < len {
        return p as usize;
    }
    if len == 1 {
        return 0;
    }
    loop {
        p = if p < 0 { -p } else { 2 * len - 2 - p };
        if p >= 0 && p < len {
            return p as usize;
        }
    }
}

/// The same blur with the size of the kernel decided by the caller instead of by sigma. the engine
/// asks for its difference of Gaussians with an explicit size, `2 * round(3 * sigma) + 1`, which
/// is narrower than the one OpenCV would derive for a `CV_32F` image.
pub fn gaussian_blur_32f_ksize(src: &[f32], dst: &mut [f32], width: usize, height: usize, ksize: usize, sigma: f64) {
    assert_eq!(src.len(), width * height);
    assert_eq!(dst.len(), width * height);
    let k = gaussian_kernel(ksize.max(1) | 1, sigma);
    let mut buf = vec![0.0_f32; src.len()];
    row_pass(src, &mut buf, width, height, &k, 1, 0);
    column_pass(&buf, dst, width, height, &k);
}

/// `cv::medianBlur` over one `CV_32F` plane. The border repeats the nearest edge sample, and a
/// channel is filtered independently of its neighbours as in OpenCV's CPU implementation.
pub fn median_blur_32f(src: &[f32], dst: &mut [f32], width: usize, height: usize, ksize: usize) {
    assert_eq!(src.len(), width * height);
    assert_eq!(dst.len(), width * height);
    assert!(ksize > 0 && ksize % 2 == 1);
    if src.is_empty() {
        return;
    }
    if ksize == 1 {
        dst.copy_from_slice(src);
        return;
    }
    let radius = (ksize / 2) as isize;
    // the window by itself, the nearest edge sample standing for those outside the plane
    let alone = |x: usize, y: usize| {
        let mut window = Vec::with_capacity(ksize * ksize);
        for dy in -radius..=radius {
            let yy = (y as isize + dy).clamp(0, height as isize - 1) as usize;
            window.extend((-radius..=radius).map(|dx| src[yy * width + (x as isize + dx).clamp(0, width as isize - 1) as usize]));
        }
        let mid = window.len() / 2;
        *window.select_nth_unstable_by(mid, f32::total_cmp).1
    };
    if ksize <= middle::WIDEST {
        middle::medians(src, dst, width, ksize, middle::key_of, |m, _| middle::of_key(m), alone);
    } else {
        crate::parx::chunks_mut_enum(dst, width, |y, row| row.iter_mut().enumerate().for_each(|(x, o)| *o = alone(x, y)));
    }
}

/// The median of a wide window: the samples on 65536 levels between the least and the greatest of
/// the plane, counted in a window that slides along the row, so that its size hardly matters. The
/// border repeats the nearest edge sample; a sample that is not a number counts as the least.
pub fn median_blur_32f_wide(src: &[f32], dst: &mut [f32], width: usize, height: usize, ksize: usize) {
    assert_eq!(src.len(), width * height);
    assert_eq!(dst.len(), width * height);
    assert!(ksize % 2 == 1);
    let none = (f32::INFINITY, f32::NEG_INFINITY);
    let wider = |(l, h): (f32, f32), (a, b): (f32, f32)| (l.min(a), h.max(b));
    let (low, high) = crate::parx::blocks(src, |_, part| part.iter().filter(|v| v.is_finite()).fold(none, |ends, v| wider(ends, (*v, *v))))
        .into_iter()
        .fold(none, wider);
    if low >= high {
        dst.copy_from_slice(src);
        return;
    }
    let step = (f64::from(high) - f64::from(low)) / 65535.0;
    let level: Vec<u16> = crate::parx::map_collect(src, |v| ((f64::from(*v) - f64::from(low)) / step).round() as u16);
    let radius = ksize / 2;
    let half = (ksize * ksize / 2) as u32;
    crate::parx::chunks_mut_enum_init(
        dst,
        width,
        || (vec![0u32; 65536], vec![0u32; 256]),
        |y, row, (fine, coarse)| {
            let rows: Vec<&[u16]> = (0..ksize)
                .map(|k| {
                    let at = (y + k).saturating_sub(radius).min(height - 1);
                    &level[at * width..(at + 1) * width]
                })
                .collect();
            let column = |x: usize, add: bool, fine: &mut [u32], coarse: &mut [u32]| {
                for r in &rows {
                    let v = usize::from(r[x]);
                    for slot in [&mut fine[v], &mut coarse[v >> 8]] {
                        *slot = if add { *slot + 1 } else { *slot - 1 };
                    }
                }
            };
            let of = |x: usize, k: usize| (x + k).saturating_sub(radius).min(width - 1);
            for k in 0..ksize {
                column(of(0, k), true, fine, coarse);
            }
            for (x, out) in row.iter_mut().enumerate() {
                if x > 0 {
                    column(of(x - 1, 0), false, fine, coarse);
                    column(of(x, ksize - 1), true, fine, coarse);
                }
                let (mut below, mut block) = (0u32, 0usize);
                while below + coarse[block] <= half {
                    below += coarse[block];
                    block += 1;
                }
                let mut v = block << 8;
                while below + fine[v] <= half {
                    below += fine[v];
                    v += 1;
                }
                *out = (f64::from(low) + v as f64 * step) as f32;
            }
            // the counts go back to zero for the next row
            for k in 0..ksize {
                column(of(width - 1, k), false, fine, coarse);
            }
        },
    );
}

/// OpenCV's CPU `CV_32F` bilateral filter of one or three planes, given in the order its interleaved
/// channels have. Three planes use the source's L1 colour distance; the image border is
/// `BORDER_REFLECT_101`.
pub fn bilateral_32f(planes: &[&[f32]], width: usize, height: usize, d: usize, sigma_color: f64, sigma_space: f64) -> Vec<Vec<f32>> {
    let mut out: Vec<Vec<f32>> = planes.iter().map(|p| vec![0.0_f32; p.len()]).collect();
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for (low, high) in crate::parx::tasks(planes, |p| p.iter().fold((min_v, max_v), |(l, h), v| (l.min(*v), h.max(*v)))) {
        min_v = min_v.min(low);
        max_v = max_v.max(high);
    }
    // A sigma of exactly zero makes the filter the identity (cv 4.12 measured behaviour:
    // `cv2.bilateralFilter(x, d, 0, 0)` returns `x`; if either sigma is zero every spatial or
    // colour weight vanishes). A tolerance of zero of the engine frequency separation reaches it.
    if (f64::from(max_v) - f64::from(min_v)).abs() < f64::from(f32::EPSILON) || sigma_color == 0.0 || sigma_space == 0.0 {
        return planes.iter().map(|p| p.to_vec()).collect();
    }
    let gauss_color_coeff = -0.5 / (sigma_color * sigma_color);
    let gauss_space_coeff = -0.5 / (sigma_space * sigma_space);
    let radius = if d == 0 { (sigma_space * 1.5).round_ties_even() as i64 } else { (d / 2) as i64 }.max(1);
    let bins = 4096 * planes.len();
    let len = ((f64::from(max_v) - f64::from(min_v)) as f32) * planes.len() as f32;
    let scale_index = bins as f32 / len;
    let weight = |i: usize| {
        let val = i as f32 / scale_index;
        (f64::from(val) * f64::from(val) * gauss_color_coeff).exp() as f32
    };
    let mut b =
        Bilateral { width, height, bins, scale_index, table: (0..=bins).map(|i| [weight(i), weight(i + 1)]).collect(), near: Vec::new() };
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let r = ((dy * dy + dx * dx) as f64).sqrt();
            if r <= radius as f64 && (dy, dx) != (0, 0) {
                b.near.push(((r * r * gauss_space_coeff).exp() as f32, dy, dx));
            }
        }
    }
    match (planes, &mut out[..]) {
        ([src], [o]) => {
            crate::parx::chunks_mut_enum_init(o, width.max(1), Vec::new, |y, row, at| b.row([*src], [row], y, radius as usize, at));
        }
        ([p, q, r], [x, y, z]) => {
            crate::parx::chunks_mut_enum3(x, y, z, width.max(1), |at, x, y, z| {
                b.row([*p, *q, *r], [x, y, z], at, radius as usize, &mut Vec::new());
            });
        }
        _ => debug_assert!(false, "one plane or three"),
    }
    out
}

/// What the rows of a bilateral filter share.
struct Bilateral {
    width: usize,
    height: usize,
    bins: usize,
    scale_index: f32,
    /// The weight of a colour distance and that of the next one.
    table: Vec<[f32; 2]>,
    /// The neighbours, each with its weight, its row and its column from the sample.
    near: Vec<(f32, i64, i64)>,
}

impl Bilateral {
    /// The samples of a row worked out side by side.
    const LANES: usize = 16;

    /// The place of a colour distance in the table and how far it is from it.
    #[inline(always)]
    fn place(&self, alpha: f32) -> (usize, f32) {
        let idx = (alpha as i32).max(0);
        ((idx as usize).min(self.bins), alpha - idx as f32)
    }

    /// `BilateralFilter_32f_Invoker` of an AVX2 build: the neighbours go in groups of four, then one
    /// by one. Over the vector body of the row (whole blocks of eight pixels) every neighbour is
    /// folded in with fused multiply-adds; over the last `width % 8` pixels a group of four is
    /// weighed with 128-bit lanes and added through `v_reduce_sum` ((a0 + a2) + (a1 + a3)), and the
    /// neighbours left over take the scalar loop, unfused. The colour distance adds the channels in
    /// the order they are given: the callers hand them as their reference interleaves them for
    /// OpenCV (BGR for a colour image).
    #[inline(always)]
    fn row<const C: usize>(&self, src: [&[f32]; C], mut out: [&mut [f32]; C], y: usize, radius: usize, rows: &mut Vec<usize>) {
        let (width, body) = (self.width, self.width / 8 * 8);
        rows.clear();
        rows.extend(self.near.iter().map(|&(_, dy, _)| reflect101(y as i64 + dy, self.height) * width));
        let first = radius.min(body);
        let blocks = body.min(width.saturating_sub(radius)).saturating_sub(first) / Self::LANES;
        for x in (0..first).chain(first + blocks * Self::LANES..width) {
            let of = self.alone(&src, y * width + x, x, x < body, rows);
            out.iter_mut().zip(of).for_each(|(o, v)| o[x] = v);
        }
        for block in 0..blocks {
            let x = first + block * Self::LANES;
            let of = self.together(&src, y * width + x, x, rows);
            out.iter_mut().zip(of).for_each(|(o, v)| o[x..x + Self::LANES].copy_from_slice(&v));
        }
    }

    /// The samples from `base` on, all their neighbours in the image.
    #[inline(always)]
    fn together<const C: usize>(&self, src: &[&[f32]; C], base: usize, x: usize, rows: &[usize]) -> [[f32; Self::LANES]; C] {
        const N: usize = Bilateral::LANES;
        let lanes = |s: &[f32], at: usize| -> [f32; N] {
            let mut v = [0.0_f32; N];
            v.copy_from_slice(&s[at..at + N]);
            v
        };
        let centre: [[f32; N]; C] = std::array::from_fn(|c| lanes(src[c], base));
        let mut sum = [[0.0_f32; N]; C];
        let mut wsum = [0.0_f32; N];
        for (&(kw, _, dx), &row) in self.near.iter().zip(rows) {
            let at = (row + x).wrapping_add_signed(dx as isize);
            let near: [[f32; N]; C] = std::array::from_fn(|c| lanes(src[c], at));
            let mut alpha = [0.0_f32; N];
            for (i, a) in alpha.iter_mut().enumerate() {
                let mut far = (near[0][i] - centre[0][i]).abs();
                for c in 1..C {
                    far += (near[c][i] - centre[c][i]).abs();
                }
                *a = far * self.scale_index;
            }
            let mut place = [0_i32; N];
            let mut part = [0.0_f32; N];
            for ((p, a), &alpha) in place.iter_mut().zip(&mut part).zip(&alpha) {
                let idx = (alpha as i32).max(0);
                *a = alpha - idx as f32;
                *p = idx.min(self.bins as i32);
            }
            let (mut low, mut high) = ([0.0_f32; N], [0.0_f32; N]);
            for ((l, h), &p) in low.iter_mut().zip(&mut high).zip(&place) {
                [*l, *h] = self.table[p as usize];
            }
            let mut w = [0.0_f32; N];
            for (i, w) in w.iter_mut().enumerate() {
                *w = kw * high[i].mul_add(part[i], low[i] * (1.0 - part[i]));
            }
            wsum.iter_mut().zip(&w).for_each(|(s, w)| *s += w);
            for (sum, near) in sum.iter_mut().zip(&near) {
                for ((s, v), w) in sum.iter_mut().zip(near).zip(&w) {
                    *s = v.mul_add(*w, *s);
                }
            }
        }
        for (sum, centre) in sum.iter_mut().zip(&centre) {
            for ((s, v), w) in sum.iter_mut().zip(centre).zip(&wsum) {
                *s = Self::end::<C>(*s + v, *w);
            }
        }
        sum
    }

    /// The sum over the weights: three channels multiply by the reciprocal of the weight.
    #[inline(always)]
    fn end<const C: usize>(sum: f32, wsum: f32) -> f32 {
        if C == 1 { sum / (wsum + 1.0) } else { sum * (1.0 / (wsum + 1.0)) }
    }

    /// The sample at `base`, in the vector body of the row or after it.
    #[inline(always)]
    fn alone<const C: usize>(&self, src: &[&[f32]; C], base: usize, x: usize, in_body: bool, rows: &[usize]) -> [f32; C] {
        let neighbour = |k: usize| rows[k] + reflect101(x as i64 + self.near[k].2, self.width);
        let alpha_of = |n: usize| {
            let mut far = (src[0][n] - src[0][base]).abs();
            for s in &src[1..] {
                far += (s[n] - s[base]).abs();
            }
            far * self.scale_index
        };
        // The vector form of the colour weight: `muladd(lut[idx + 1], a, lut[idx] * (1 - a))`.
        let fused_weight = |k: usize, n: usize| {
            let (i, a) = self.place(alpha_of(n));
            let [low, high] = self.table[i];
            self.near[k].0 * high.mul_add(a, low * (1.0 - a))
        };
        let mut sum = [0.0_f32; C];
        let mut wsum = 0.0_f32;
        let (maxk, groups) = (self.near.len(), self.near.len() / 4 * 4);
        if in_body {
            for k in 0..maxk {
                let n = neighbour(k);
                let w = fused_weight(k, n);
                wsum += w;
                sum.iter_mut().zip(src).for_each(|(s, v)| *s = v[n].mul_add(w, *s));
            }
        } else {
            let reduce = |v: [f32; 4]| (v[0] + v[2]) + (v[1] + v[3]);
            for k in (0..groups).step_by(4) {
                let ns: [usize; 4] = std::array::from_fn(|q| neighbour(k + q));
                let ws: [f32; 4] = std::array::from_fn(|q| fused_weight(k + q, ns[q]));
                wsum += reduce(ws);
                for (s, v) in sum.iter_mut().zip(src) {
                    *s += reduce(std::array::from_fn(|q| v[ns[q]] * ws[q]));
                }
            }
            for k in groups..maxk {
                // `expLUT[idx] + alpha * (expLUT[idx + 1] - expLUT[idx])`, unfused.
                let n = neighbour(k);
                let (i, a) = self.place(alpha_of(n));
                let [low, high] = self.table[i];
                let w = self.near[k].0 * (low + a * (high - low));
                wsum += w;
                sum.iter_mut().zip(src).for_each(|(s, v)| *s += v[n] * w);
            }
        }
        std::array::from_fn(|c| Self::end::<C>(sum[c] + src[c][base], wsum))
    }
}

/// One separable pass over the columns of `buf` and one over the rows of `src`, `CV_32F` in and
/// `CV_32F` out, exactly as the filter engine of OpenCV chains them.
pub fn gaussian_blur_32f(src: &[f32], dst: &mut [f32], width: usize, height: usize, sigma: f64) {
    assert_eq!(src.len(), width * height);
    assert_eq!(dst.len(), width * height);
    // A single row or a single column drops that dimension out of the blur: OpenCV asks for a
    // kernel of one tap there, so the two kernels only agree when the image is square.
    let mut kw = kernel_size(sigma, false);
    let mut kh = kw;
    if width == 1 {
        kw = 1;
    }
    if height == 1 {
        kh = 1;
    }
    if kw == 1 && kh == 1 {
        dst.copy_from_slice(src);
        return;
    }
    let kx = gaussian_kernel(kw, sigma);
    let mut buf = vec![0.0_f32; src.len()];
    row_pass(src, &mut buf, width, height, &kx, 1, 0);
    if kh == kw {
        column_pass(&buf, dst, width, height, &kx);
    } else {
        column_pass(&buf, dst, width, height, &gaussian_kernel(kh, sigma));
    }
}

/// [`gaussian_blur_32f`] applied to one plane of an interleaved image, as OpenCV 4.11 computes it
/// (eight lanes with fused multiply-adds, an unfused scalar tail, in both passes). The channel
/// matters: the scalar tail at the end of a row is a handful of samples of the row, not of the
/// plane, so a plane of an RGB image belongs to the tail at a different pixel than a mono one.
pub fn gaussian_blur_plane_32f(src: &[f32], dst: &mut [f32], width: usize, height: usize, channels: usize, channel: usize, sigma: f64) {
    let mut kw = kernel_size(sigma, false);
    let mut kh = kw;
    if width == 1 {
        kw = 1;
    }
    if height == 1 {
        kh = 1;
    }
    if kw == 1 && kh == 1 {
        dst.copy_from_slice(src);
        return;
    }
    let kx = gaussian_kernel(kw, sigma);
    let mut buf = vec![0.0_f32; src.len()];
    row_pass_411(src, &mut buf, width, height, &kx, channels, channel);
    if kh == kw {
        column_pass_plane(&buf, dst, width, height, &kx, channels, channel);
    } else {
        column_pass_plane(&buf, dst, width, height, &gaussian_kernel(kh, sigma), channels, channel);
    }
}

/// [`gaussian_blur_plane_32f`] with the size of the kernel given (`GaussianBlur(img, (k, k),
/// sigma)`, a sigma of zero taking the one OpenCV derives from the size).
#[allow(clippy::too_many_arguments)]
pub fn gaussian_blur_plane_32f_ksize(
    src: &[f32],
    dst: &mut [f32],
    width: usize,
    height: usize,
    channels: usize,
    channel: usize,
    ksize: usize,
    sigma: f64,
) {
    let k = ksize.max(1) | 1;
    let (kw, kh) = (if width == 1 { 1 } else { k }, if height == 1 { 1 } else { k });
    if kw == 1 && kh == 1 {
        dst.copy_from_slice(src);
        return;
    }
    let mut buf = vec![0.0_f32; src.len()];
    row_pass_411(src, &mut buf, width, height, &gaussian_kernel(kw, sigma), channels, channel);
    column_pass_plane(&buf, dst, width, height, &gaussian_kernel(kh, sigma), channels, channel);
}

/// `GaussianBlur(ksize x ksize, sigma)` on a `CV_16U` plane, caller-chosen kernel size
/// (`xi` of the OpenCV original). Same fixed-point arithmetic as
/// [`gaussian_blur_plane_16u`]; needed by the engine MPP, which passes an explicit
/// `frames_gauss_width`.
pub fn gaussian_blur_16u_ksize(src: &[u16], dst: &mut [u16], width: usize, height: usize, ksize: usize, sigma: f64) {
    gaussian_blur_16u_ksize_shl(src, dst, width, height, ksize, sigma, 0);
}

thread_local! {
    static BLUR16_SCRATCH: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// [`gaussian_blur_16u_ksize`] of the samples `src << shl` (an 8-bit frame on the 16-bit scale
/// is `shl = 8`) without the shifted copy: the taps are whole numbers, so a row sum of shifted
/// samples is the row sum of the samples shifted, bit for bit, as long as `src << shl` fits in
/// sixteen bits.
#[allow(clippy::too_many_arguments)]
pub fn gaussian_blur_16u_ksize_shl(src: &[u16], dst: &mut [u16], width: usize, height: usize, ksize: usize, sigma: f64, shl: u32) {
    assert_eq!(src.len(), width * height);
    assert_eq!(dst.len(), width * height);
    let kw = (ksize.max(1)) | 1;
    if kw == 1 {
        crate::parx::each_mut_zip(dst, src, |d, s| *d = s << shl);
        return;
    }
    let k = gaussian_kernel_fixed(kw, sigma);
    let half = kw / 2;
    // The taps are non-negative and sum to 65536 (sixteen fractional bits): a row sum stays below
    // 65536 * 65535 < 2^32 and a column sum below 2^48, so the saturating arithmetic of the
    // reference never saturates and plain integer sums give the same samples, bit for bit. The
    // mirrored border only concerns the first and last `half` samples; the inside reads straight
    // through, which lets the compiler vectorise both passes.
    // A scratch kept by the thread between calls (a frame of a sequence after another): every
    // sample of it is written by the row pass, so a used one gives the same result as a new one,
    // without asking the system for fresh pages each time.
    let mut scratch = BLUR16_SCRATCH.with(|c| std::mem::take(&mut *c.borrow_mut()));
    if scratch.len() < src.len() {
        scratch.resize(src.len(), 0);
    }
    let buf = &mut scratch[..src.len()];
    crate::parx::chunks_mut_enum(&mut buf[..], width, |y, out| {
        if y >= height {
            return;
        }
        let row = &src[y * width..y * width + width];
        let edge = |i: usize| -> u32 {
            let mut s = 0_u32;
            for (j, tap) in k.iter().enumerate() {
                s += tap * u32::from(row[reflect101(i as i64 + j as i64 - half as i64, width)]);
            }
            s
        };
        if width <= 2 * half {
            for (i, o) in out.iter_mut().enumerate() {
                *o = edge(i) << shl;
            }
            return;
        }
        for i in 0..half {
            out[i] = edge(i) << shl;
            out[width - 1 - i] = edge(width - 1 - i) << shl;
        }
        blur16_row_inner(row, &mut out[half..width - half], &k);
        if shl > 0 {
            for o in &mut out[half..width - half] {
                *o <<= shl;
            }
        }
    });
    if kw <= 64 {
        crate::parx::chunks_mut_enum(&mut dst[..], width, |y, out| {
            if y >= height {
                return;
            }
            // a product stays below 2^48 and a sum below 2^51: f64 holds them exactly, and its
            // multiplies vectorise where 64-bit integer ones do not; the rounding (half up, then the
            // 32 fractional bits dropped) is a power-of-two scale and a floor, exact as well
            let mut rows = [0usize; 64];
            let rows = &mut rows[..kw];
            for (j, r) in rows.iter_mut().enumerate() {
                *r = reflect101(y as i64 + j as i64 - half as i64, height) * width;
            }
            blur16_col_row(out, buf, rows, &k, width);
        });
    } else {
        crate::parx::chunks_mut_enum_init(
            &mut dst[..],
            width,
            || vec![0_f64; width],
            |y, out, acc| {
                if y >= height {
                    return;
                }
                acc.fill(0.0);
                for (j, &tap) in k.iter().enumerate() {
                    let r = reflect101(y as i64 + j as i64 - half as i64, height) * width;
                    for (a, &v) in acc.iter_mut().zip(&buf[r..r + width]) {
                        *a += f64::from(tap) * f64::from(v);
                    }
                }
                for (o, &a) in out.iter_mut().zip(acc.iter()) {
                    *o = ((a + 2_147_483_648.0) * (1.0 / 4_294_967_296.0)).floor().min(f64::from(u16::MAX)) as u16;
                }
            },
        );
    }
    BLUR16_SCRATCH.with(|c| *c.borrow_mut() = scratch);
}

/// One output row of the column pass: the taps on the rows `rows` of `buf`, rounded back to 16
/// bits. Compiled for the widest instruction set of the processor (the parallel row loop does
/// not carry it into a closure).
#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn blur16_col_row(out: &mut [u16], buf: &[u32], rows: &[usize], k: &[u32], width: usize) {
    let mut acc = vec![0_f64; width];
    for (&r, &tap) in rows.iter().zip(k) {
        let tap = f64::from(tap);
        for (a, &v) in acc.iter_mut().zip(&buf[r..r + width]) {
            *a += tap * f64::from(v);
        }
    }
    const HALF: f64 = 2_147_483_648.0; // 2^31
    const SCALE: f64 = 1.0 / 4_294_967_296.0; // 2^-32
    for (o, &a) in out.iter_mut().zip(&acc) {
        *o = ((a + HALF) * SCALE).floor().min(f64::from(u16::MAX)) as u16;
    }
}

/// The inside of a row of the 16-bit blur (no border), compiled for the widest instruction set.
#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn blur16_row_inner(row: &[u16], inner: &mut [u32], k: &[u32]) {
    inner.fill(0);
    for (j, &tap) in k.iter().enumerate() {
        let src_j = &row[j..j + inner.len()];
        for (o, &p) in inner.iter_mut().zip(src_j) {
            *o += tap * u32::from(p);
        }
    }
}

/// The reference form of [`gaussian_blur_16u_ksize`] (every sample through `reflect101`, the
/// saturating sums of OpenCV), kept for the test that the fast form matches it bit for bit.
#[cfg(test)]
fn gaussian_blur_16u_ksize_reference(src: &[u16], dst: &mut [u16], width: usize, height: usize, ksize: usize, sigma: f64) {
    let kw = (ksize.max(1)) | 1;
    if kw == 1 {
        dst.copy_from_slice(src);
        return;
    }
    let k = gaussian_kernel_fixed(kw, sigma);
    let half = kw / 2;
    let mut buf = vec![0_u32; src.len()];
    crate::parx::chunks_mut_enum(&mut buf[..], width, |y, out| {
        if y >= height {
            return;
        }
        let row = &src[y * width..y * width + width];
        for i in 0..width {
            let mut s = 0_u32;
            for (j, tap) in k.iter().enumerate().take(kw) {
                let p = row[reflect101(i as i64 + j as i64 - half as i64, width)];
                s = s.saturating_add(tap.saturating_mul(u32::from(p)));
            }
            out[i] = s;
        }
    });
    crate::parx::chunks_mut_enum(&mut dst[..], width, |y, out| {
        if y >= height {
            return;
        }
        let mut row_ptrs = [0usize; 32];
        let use_stack = kw <= 32;
        let mut row_heap = if use_stack { Vec::new() } else { vec![0usize; kw] };
        let rows_idx: &mut [usize] = if use_stack { &mut row_ptrs[..kw] } else { &mut row_heap[..] };
        for (j, slot) in rows_idx.iter_mut().enumerate() {
            *slot = reflect101(y as i64 + j as i64 - half as i64, height) * width;
        }
        for i in 0..width {
            let mut acc = 0_u64;
            for (j, tap) in k.iter().enumerate().take(kw) {
                acc = acc.saturating_add(u64::from(*tap) * u64::from(buf[rows_idx[j] + i]));
            }
            let v = acc.saturating_add(1_u64 << 31) >> 32;
            out[i] = v.min(u64::from(u16::MAX)) as u16;
        }
    });
}

/// `GaussianBlur` on 16-bit samples, the fixed-point path OpenCV takes for `CV_16U`: the taps have
/// sixteen fractional bits and the row pass accumulates them in an unsigned 32-bit saturating
/// sum; the column pass then runs in 64 bits, so it is the only place a rounding happens, half
/// way up (`ufixedpoint64` back to `ushort`).
pub fn gaussian_blur_plane_16u(src: &[u16], dst: &mut [u16], width: usize, height: usize, channels: usize, channel: usize, sigma: f64) {
    assert_eq!(src.len(), width * height);
    assert_eq!(dst.len(), width * height);
    let mut kw = kernel_size(sigma, false);
    let mut kh = kw;
    if width == 1 {
        kw = 1;
    }
    if height == 1 {
        kh = 1;
    }
    if kw == 1 && kh == 1 {
        dst.copy_from_slice(src);
        return;
    }
    let _ = (channels, channel);
    if kw == kh {
        return gaussian_blur_16u_ksize(src, dst, width, height, kw, sigma);
    }
    // a single row or a single column: one pass
    let n = width.max(height);
    let k = gaussian_kernel_fixed(kw.max(kh), sigma);
    let half = k.len() / 2;
    crate::parx::each_mut_enum(dst, |i, o| {
        let sum: u64 =
            k.iter().enumerate().map(|(j, tap)| u64::from(*tap) * u64::from(src[reflect101(i as i64 + j as i64 - half as i64, n)])).sum();
        // the pass left out has the single tap 1.0, sixteen fractional bits
        *o = (((sum << 16) + (1_u64 << 31)) >> 32).min(u64::from(u16::MAX)) as u16;
    });
}

/// The whole `cvUnsharpFilter`: blur the plane, then blend it back into the source as
/// `addWeighted(src, 1 + amount, blur, -amount, 0)`. With `amount == 0` it is a plain blur.
#[allow(clippy::too_many_arguments)]
pub fn unsharp_plane_32f(
    src: &[f32],
    dst: &mut [f32],
    width: usize,
    height: usize,
    channels: usize,
    channel: usize,
    sigma: f64,
    amount: f64,
) {
    gaussian_blur_plane_32f(src, dst, width, height, channels, channel, sigma);
    if amount == 0.0 {
        return;
    }
    // `addWeighted(src, 1 + amount, blur, -amount, 0)` on `CV_32F`: the scaled planes are
    // summed in double precision and the result is rounded to single once, not fused.
    let (alpha, beta) = (1.0_f64 + amount, -amount);
    crate::parx::each_mut_zip(dst, src, |d, s| *d = (f64::from(*s) * alpha + f64::from(*d) * beta) as f32);
}

/// The same filter for sixteen-bit samples. The blend is done in single precision, rounded half to
/// even and saturated, which is what `addWeighted` does with a `CV_16U` matrix.
#[allow(clippy::too_many_arguments)]
pub fn unsharp_plane_16u(
    src: &[u16],
    dst: &mut [u16],
    width: usize,
    height: usize,
    channels: usize,
    channel: usize,
    sigma: f64,
    amount: f64,
) {
    gaussian_blur_plane_16u(src, dst, width, height, channels, channel, sigma);
    if amount == 0.0 {
        return;
    }
    let (alpha, beta) = ((1.0_f64 + amount) as f32, (-amount) as f32);
    crate::parx::each_mut_zip(dst, src, |d, s| {
        let v = f32::mul_add(f32::from(*s), alpha, beta * f32::from(*d));
        *d = (v.round_ties_even() as i64).clamp(0, i64::from(u16::MAX)) as u16;
    });
}

/// OpenCV walks a row in up to four shapes of loop: a vector body of eight or sixteen lanes, an
/// unrolled block of two or four, and a scalar tail, in that order.
fn row_pass(src: &[f32], buf: &mut [f32], width: usize, height: usize, k: &[f32], channels: usize, channel: usize) {
    let shape = if k.len() <= 5 { (16, 2) } else { (8, 4) };
    row_pass_shaped(src, buf, width, height, k, channels, channel, shape);
}

/// The row filter of OpenCV 4.11 (the build of the VeraLux scripts): a vector body of eight
/// lanes and the scalar tail, whatever the size of the kernel.
fn row_pass_411(src: &[f32], buf: &mut [f32], width: usize, height: usize, k: &[f32], channels: usize, channel: usize) {
    row_pass_shaped(src, buf, width, height, k, channels, channel, (8, 0));
}

/// [`row_pass`] with the shape of its loops given: the lanes of the vector body and the samples
/// of the unrolled block after it (none when zero).
#[allow(clippy::too_many_arguments)]
fn row_pass_shaped(
    src: &[f32],
    buf: &mut [f32],
    width: usize,
    height: usize,
    k: &[f32],
    channels: usize,
    channel: usize,
    shape: (usize, usize),
) {
    let (kw, half) = (k.len(), k.len() / 2);
    if kw == 1 {
        buf.copy_from_slice(src);
        return;
    }
    let samples = width * channels;
    let (lanes, block) = shape;
    let v = samples - samples % lanes;
    let unrolled = (samples - v).checked_div(block).map_or(v, |n| v + n * block);
    // Only the vector body and the unrolled block fuse the multiply into the add: the tail is a
    // scalar loop, and GCC leaves `s += k * x` unfused in it. The rows are independent: they run
    // on every core (OpenCV splits the filter over row ranges too) with the same arithmetic.
    if width == 0 {
        return;
    }
    // the samples of this channel before the tail
    let fused = unrolled.saturating_sub(channel).div_ceil(channels).min(width);
    row_filter(src, &mut buf[..width * height], width, half, k, fused, |i| reflect101(i, width));
}

/// One pass over the rows with the taps `k`, the samples outside the row taken where `index` says:
/// the first `fused` samples with fused multiply-adds, the others without. Three and five taps take
/// the symmetric forms (`SymmRowSmallVec_32f`): the inner pair, the centre on it, the outer pair.
fn row_filter(
    src: &[f32],
    buf: &mut [f32],
    width: usize,
    half: usize,
    k: &[f32],
    fused: usize,
    index: impl Fn(i64) -> usize + Sync + Send,
) {
    let along: Vec<(f32, usize)> = k.iter().copied().enumerate().skip(1).map(|(j, kj)| (kj, j)).collect();
    crate::parx::chunks_mut_enum_init(buf, width, Vec::new, |y, out, line: &mut Vec<f32>| {
        taps::extend(line, &src[y * width..y * width + width], half, &index, |v| v);
        let (body, tail) = out.split_at_mut(fused);
        match k.len() {
            3 => {
                row_of_3(line, body, k[1], k[2], f32::mul_add);
                row_of_3(&line[fused..], tail, k[1], k[2], |a, b, c| a * b + c);
            }
            5 => {
                row_of_5(line, body, [k[2], k[3], k[4]]);
                for (o, l) in tail.iter_mut().zip(line[fused..].windows(5)) {
                    *o = l[2] * k[2] + (l[3] + l[1]) * k[3] + (l[4] + l[0]) * k[4];
                }
            }
            _ => {
                taps::sums(line, body, 0, &along, |v| k[0] * v, |s, kj, v| f32::mul_add(kj, v, s), |s| s);
                taps::sums(&line[fused..], tail, 0, &along, |v| k[0] * v, |s, kj, v| s + kj * v, |s| s);
            }
        }
    });
}

#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn row_of_3(line: &[f32], out: &mut [f32], centre: f32, side: f32, add: impl Fn(f32, f32, f32) -> f32) {
    for (o, l) in out.iter_mut().zip(line.windows(3)) {
        *o = add(centre, l[1], (l[2] + l[0]) * side);
    }
}

#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn row_of_5(line: &[f32], out: &mut [f32], k: [f32; 3]) {
    for (o, l) in out.iter_mut().zip(line.windows(5)) {
        *o = f32::mul_add(k[2], l[4] + l[0], f32::mul_add(k[0], l[2], (l[3] + l[1]) * k[1]));
    }
}

/// The columns of a symmetric filter: the centre first, then the pairs outwards, the rows outside
/// the picture taken where `index` says. The first `fused` samples of a row fuse their multiply-adds.
fn column_filter(buf: &[f32], dst: &mut [f32], width: usize, k: &[f32], fused: usize, index: impl Fn(i64) -> usize + Sync + Send) {
    let half = k.len() / 2;
    taps::strips(dst, width, k.len(), 4, Vec::new, |y, x0, out, down: &mut Vec<(f32, usize, usize)>| {
        let row = |d: i64| index(y as i64 + d) * width + x0;
        down.clear();
        down.extend((1..=half).map(|j| (k[half + j], row(j as i64), row(-(j as i64)))));
        let (body, tail) = out.split_at_mut(fused.saturating_sub(x0).min(out.len()));
        let (first, at, n) = (|v| k[half] * v, row(0), body.len());
        taps::pairs(buf, body, at, down, first, |s, kj, up, down| f32::mul_add(kj, up + down, s), |s| s);
        if !tail.is_empty() {
            taps::pairs(&buf[n..], tail, at, down, first, |s, kj, up, down| s + kj * (up + down), |s| s);
        }
    });
}

/// Columns: the centre first, then the symmetric pairs outwards (`SymmColumnVec_32f`). Unlike the
/// row filter, every shape of loop this one falls back to is fused too, so the whole column is
/// computed the same way whatever the width.
fn column_pass(buf: &[f32], dst: &mut [f32], width: usize, height: usize, k: &[f32]) {
    if k.len() == 1 {
        dst.copy_from_slice(buf);
        return;
    }
    if width == 0 {
        return;
    }
    column_filter(buf, &mut dst[..width * height], width, k, width, |i| reflect101(i, height));
}

/// [`column_pass`] for one plane of an interleaved image: the vector body of eight lanes runs over
/// the samples of the interleaved row and fuses its multiply-adds, the scalar tail at the end of
/// the row (the last `width * channels % 8` samples) does not.
fn column_pass_plane(buf: &[f32], dst: &mut [f32], width: usize, height: usize, k: &[f32], channels: usize, channel: usize) {
    if k.len() == 1 {
        dst.copy_from_slice(buf);
        return;
    }
    if width == 0 {
        return;
    }
    let samples = width * channels;
    let fused = (samples - samples % 8).saturating_sub(channel).div_ceil(channels).min(width);
    column_filter(buf, &mut dst[..width * height], width, k, fused, |i| reflect101(i, height));
}

/// `borderInterpolate(p, len, BORDER_REFLECT)`: the edge pixel is repeated (`cba|abc|cba`).
pub(crate) fn reflect(p: i64, len: usize) -> usize {
    let len = len as i64;
    if len == 1 {
        return 0;
    }
    let mut p = p;
    while p < 0 || p >= len {
        p = if p < 0 { -p - 1 } else { 2 * len - 1 - p };
    }
    p as usize
}

/// `cv::sepFilter2D(src, -1, k, k, borderType)` of one `CV_32F` plane as OpenCV 4.11 computes it:
/// the small symmetric row filter for five taps (the generic one otherwise), the symmetric column
/// filter, eight lanes with fused multiply-adds and an unfused scalar tail in both passes.
/// `reflect101` picks `BORDER_REFLECT_101`, otherwise `BORDER_REFLECT`.
pub fn sep_filter_32f_411(src: &[f32], width: usize, height: usize, k: &[f32], reflect101: bool) -> Vec<f32> {
    sep_filter_32f_border(src, width, height, k, if reflect101 { SepBorder::Reflect101 } else { SepBorder::Reflect })
}

/// The border modes of [`sep_filter_32f_border`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SepBorder {
    /// `BORDER_REFLECT` (`cba|abc|cba`).
    Reflect,
    /// `BORDER_REFLECT_101` (`dcb|abcd|cba`).
    Reflect101,
    /// `BORDER_REPLICATE` (`aaa|abc|ccc`).
    Replicate,
}

/// [`sep_filter_32f_411`] with the border mode given. The rows run on every core.
pub fn sep_filter_32f_border(src: &[f32], width: usize, height: usize, k: &[f32], mode: SepBorder) -> Vec<f32> {
    let border = |p: i64, n: usize| match mode {
        SepBorder::Reflect101 => self::reflect101(p, n),
        SepBorder::Reflect => reflect(p, n),
        SepBorder::Replicate => p.clamp(0, n as i64 - 1) as usize,
    };
    let half = k.len() / 2;
    let fused = width - width % 8;
    let mut tmp = vec![0f32; src.len()];
    if width == 0 || height == 0 {
        return tmp;
    }
    if k.len() == 3 {
        // three taps go through the general row filter, one after the other
        let along = [(k[1], 1), (k[2], 2)];
        crate::parx::chunks_mut_enum_init(&mut tmp[..width * height], width, Vec::new, |y, out, line: &mut Vec<f32>| {
            taps::extend(line, &src[y * width..(y + 1) * width], half, |i| border(i, width), |v| v);
            let (body, tail) = out.split_at_mut(fused);
            taps::sums(line, body, 0, &along, |v| k[0] * v, |s, kj, v| f32::mul_add(kj, v, s), |s| s);
            taps::sums(&line[fused..], tail, 0, &along, |v| k[0] * v, |s, kj, v| s + kj * v, |s| s);
        });
    } else {
        row_filter(src, &mut tmp[..width * height], width, half, k, fused, |i| border(i, width));
    }
    let mut out = vec![0f32; src.len()];
    column_filter(&tmp, &mut out[..width * height], width, k, fused, |i| border(i, height));
    out
}

/// `cv::blur(src, (k, k), borderType=BORDER_REFLECT)` of one `CV_32F` plane: the running sums of
/// the rows and of the columns in double precision (`RowSum` / `ColumnSum`), scaled once.
pub fn box_blur_32f_reflect(src: &[f32], width: usize, height: usize, k: usize) -> Vec<f32> {
    let r = k / 2;
    let rows: Vec<Vec<f64>> = crate::parx::task_range(height, |y| {
        let line = &src[y * width..(y + 1) * width];
        let ext = |x: usize| f64::from(line[reflect(x as i64 - r as i64, width)]);
        let mut out = vec![0f64; width];
        let mut s = 0.0f64;
        for i in 0..k {
            s += ext(i);
        }
        out[0] = s;
        for i in 0..width.saturating_sub(1) {
            s += ext(i + k) - ext(i);
            out[i + 1] = s;
        }
        out
    });
    let row = |yy: usize| &rows[reflect(yy as i64 - r as i64, height)];
    let scale = 1.0 / (k * k) as f64;
    let mut out = vec![0f32; src.len()];
    taps::columns(&mut out[..width * height], width, |x0, part| {
        let x1 = x0 + part.first().map_or(0, |p| p.len());
        let mut sum = vec![0f64; x1 - x0];
        for yy in 0..k - 1 {
            for (a, b) in sum.iter_mut().zip(&row(yy)[x0..x1]) {
                *a += *b;
            }
        }
        for (y, o) in part.iter_mut().enumerate() {
            slide_row(&mut sum, &row(y + k - 1)[x0..x1], &row(y)[x0..x1], o, scale);
        }
    });
    out
}

/// One channel of interleaved data through the taps `k` along the rows, then along the columns: the
/// border sample repeated outside, the sums in single precision from the first tap to the last.
pub fn separable_clamped(src: &[f32], w: usize, h: usize, channels: usize, channel: usize, k: &[f32]) -> Vec<f32> {
    let mut rows = vec![0.0f32; w * h];
    let Some((&k0, rest)) = k.split_first() else { return rows };
    if w == 0 || h == 0 {
        return rows;
    }
    let half = k.len() / 2;
    let sums = |src: &[f32], out: &mut [f32], at: usize, rest: &[(f32, usize)]| {
        taps::sums(src, out, at, rest, |v| 0.0 + v * k0, |a, k, v| a + v * k, |a| a);
    };
    let along: Vec<(f32, usize)> = rest.iter().enumerate().map(|(j, &k)| (k, j + 1)).collect();
    crate::parx::chunks_mut_enum_init(&mut rows, w, Vec::new, |y, out, line: &mut Vec<f32>| {
        let row = &src[y * w * channels..(y + 1) * w * channels];
        line.clear();
        line.extend((0..w + 2 * half).map(|i| row[i.saturating_sub(half).min(w - 1) * channels + channel]));
        sums(line, out, 0, &along);
    });
    let mut dst = vec![0.0f32; w * h];
    taps::strips(&mut dst, w, k.len(), 4, Vec::new, |y, x0, out, down: &mut Vec<(f32, usize)>| {
        let at = |j: usize| (y + j).saturating_sub(half).min(h - 1) * w + x0;
        down.clear();
        down.extend(rest.iter().enumerate().map(|(j, &k)| (k, at(j + 1))));
        sums(&rows, out, at(0), down);
    });
    dst
}

/// One step down of the running sums of the columns: the row that enters, the mean, the row that leaves.
#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
pub(crate) fn slide_row(sum: &mut [f64], incoming: &[f64], outgoing: &[f64], out: &mut [f32], scale: f64) {
    for (((s, i), o), v) in sum.iter_mut().zip(incoming).zip(outgoing).zip(out) {
        *s += i;
        *v = (*s * scale) as f32;
        *s -= o;
    }
}

#[cfg(test)]
mod tests {
    use super::{Bilateral, bilateral_32f, gaussian_kernel, kernel_size, median_blur_32f, reflect101};

    #[test]
    fn the_wide_median_is_the_median() {
        let (w, h) = (61usize, 43usize);
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 7919) % 1009) as f32 / 900.0 - 0.05).collect();
        for k in [3usize, 7, 11, 71] {
            let (mut exact, mut wide) = (vec![0f32; w * h], vec![0f32; w * h]);
            super::median_blur_32f(&src, &mut exact, w, h, k);
            super::median_blur_32f_wide(&src, &mut wide, w, h, k);
            assert!(exact.iter().zip(&wide).all(|(a, b)| (a - b).abs() < 2e-5), "{k}");
        }
        let flat = vec![0.3f32; w * h];
        let mut out = vec![0f32; w * h];
        super::median_blur_32f_wide(&flat, &mut out, w, h, 11);
        assert_eq!(out, flat);
    }

    #[test]
    #[ignore = "timing (local work)"]
    fn time_16_bit_blur() {
        let (w, h) = (1024, 768);
        let src: Vec<u16> = (0..w * h).map(|i| ((i * 2_654_435_761_usize) >> 16) as u16).collect();
        let mut dst = vec![0u16; w * h];
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        pool.install(|| {
            for (name, f) in [
                ("fast", super::gaussian_blur_16u_ksize as fn(&[u16], &mut [u16], usize, usize, usize, f64)),
                ("reference", super::gaussian_blur_16u_ksize_reference),
            ] {
                let t = std::time::Instant::now();
                for _ in 0..50 {
                    f(&src, &mut dst, w, h, 7, 0.0);
                }
                eprintln!("{name}: {:.2} ms per frame", t.elapsed().as_secs_f64() * 1000.0 / 50.0);
            }
        });
    }

    #[test]
    fn the_16_bit_blur_matches_its_reference_bit_for_bit() {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 48) as u16
        };
        for (w, h) in [(1, 1), (3, 2), (5, 9), (6, 6), (7, 3), (40, 31), (257, 129)] {
            let src: Vec<u16> = (0..w * h).map(|_| next()).collect();
            for ksize in [1, 3, 5, 7, 9, 15] {
                let (mut a, mut b) = (vec![0u16; w * h], vec![0u16; w * h]);
                super::gaussian_blur_16u_ksize(&src, &mut a, w, h, ksize, 0.0);
                super::gaussian_blur_16u_ksize_reference(&src, &mut b, w, h, ksize, 0.0);
                assert_eq!(a, b, "{w}x{h} ksize {ksize}");
            }
        }
        // the brightest frame: the sums at their largest
        let src = vec![u16::MAX; 64 * 48];
        let (mut a, mut b) = (vec![0u16; src.len()], vec![0u16; src.len()]);
        super::gaussian_blur_16u_ksize(&src, &mut a, 64, 48, 7, 0.0);
        super::gaussian_blur_16u_ksize_reference(&src, &mut b, 64, 48, 7, 0.0);
        assert_eq!(a, b);
    }

    #[test]
    fn the_kernel_is_symmetric_and_normalised() {
        for (n, sigma) in [(5usize, 0.5f64), (9, 1.0), (13, 1.5), (25, 3.0), (7, 0.7)] {
            assert_eq!(kernel_size(sigma, false), n, "size for sigma {sigma}");
            let k = gaussian_kernel(n, sigma);
            for i in 0..n / 2 {
                assert_eq!(k[i], k[n - 1 - i], "kernel {n} {sigma} is symmetric");
            }
            assert!(k.iter().all(|v| v.is_finite() && *v > 0.0));
            let sum: f64 = k.iter().map(|v| f64::from(*v)).sum();
            assert!((sum - 1.0).abs() < 1e-6, "sum {sum} for {n} {sigma}");
        }
    }

    #[test]
    fn reflect101_mirrors_on_the_border_pixel() {
        // len = 4, period 2 * (len - 1) = 6: 0 1 2 3 2 1 0 1 2 3 2 1 ...
        let got: Vec<usize> = (-6..8).map(|p| reflect101(p, 4)).collect();
        assert_eq!(got, vec![0, 1, 2, 3, 2, 1, 0, 1, 2, 3, 2, 1, 0, 1]);
        assert_eq!(reflect101(-7, 1), 0);
    }

    #[test]
    fn median_blur_matches_opencv_with_replicated_edges() {
        let src = [1.0_f32, 9.0, 2.0, 5.0, 8.0, 6.0, 7.0, 4.0, 3.0];
        let mut dst = [0.0_f32; 9];
        median_blur_32f(&src, &mut dst, 3, 3, 3);
        assert_eq!(dst, [5.0, 5.0, 6.0, 5.0, 5.0, 4.0, 7.0, 5.0, 4.0]);

        let mut identity = [0.0_f32; 9];
        median_blur_32f(&src, &mut identity, 3, 3, 1);
        assert_eq!(identity, src);
    }

    #[test]
    fn a_bilateral_filter_with_zero_sigma_leaves_the_planes_alone() {
        let planes = [0.25_f32, 0.5, 0.75].map(|v| (0..12).map(|i| v + i as f32).collect::<Vec<_>>());
        assert_eq!(bilateral_32f(&[&planes[0], &planes[1], &planes[2]], 4, 3, 5, 0.0, 0.0), planes);
    }

    #[test]
    fn the_samples_side_by_side_are_those_taken_one_by_one() {
        let (w, h) = (75usize, 23usize);
        let plane = |k: usize| (0..w * h).map(|i| (((i * k) % 1009) as f32 / 1009.0).powi(2)).collect::<Vec<f32>>();
        let planes = [plane(7919), plane(104_729), plane(1_299_709)];
        let b = Bilateral {
            width: w,
            height: h,
            bins: 12288,
            scale_index: 4096.0,
            table: (0..=12288).map(|i| [(-(i as f32) / 900.0).exp(), (-(i as f32 + 1.0) / 900.0).exp()]).collect(),
            near: (0..11).map(|k| (1.0 / (1.0 + k as f32), k % 5 - 2, k % 4 - 2)).collect(),
        };
        let src = [&planes[0][..], &planes[1], &planes[2]];
        let mut rows = Vec::new();
        for y in 0..h {
            let mut out = [vec![0.0f32; w], vec![0.0; w], vec![0.0; w]];
            let [p, q, r] = &mut out;
            b.row(src, [p, q, r], y, 2, &mut rows);
            for x in 0..w {
                let one = b.alone(&src, y * w + x, x, x < w / 8 * 8, &rows);
                assert!((0..3).all(|c| out[c][x].to_bits() == one[c].to_bits()), "{x} {y}");
            }
        }
    }

    #[test]
    fn a_constant_image_blurs_to_itself() {
        let src = vec![0.25_f32; 8 * 5];
        let mut dst = vec![0.0_f32; 8 * 5];
        super::gaussian_blur_32f(&src, &mut dst, 8, 5, 1.5);
        for (i, v) in dst.iter().enumerate() {
            assert!((v - 0.25).abs() < 2e-7, "pixel {i} is {v}");
        }
    }
}
