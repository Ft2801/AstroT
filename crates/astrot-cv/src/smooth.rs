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
// This file reproduces selected filter behaviour of OpenCV 4.5.3 and 4.11.0 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0: GaussianBlur, medianBlur
// and the CPU CV_32F bilateralFilter. Original copyright (C) 2000-2021 Intel Corporation,
// NVIDIA Corporation, Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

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
    let mut buf = vec![0_u32; src.len()];
    crate::parx::simd(|| {
        for y in 0..height {
            let row = &src[y * width..y * width + width];
            let out = &mut buf[y * width..y * width + width];
            crate::parx::each_mut_enum(&mut out[..width], |i, out_at| {
                let mut s = 0_u32;
                for (j, tap) in k.iter().enumerate() {
                    s += tap * u32::from(row[reflect101(i as i64 + j as i64 - half as i64, width)]);
                }
                *out_at = s.min(u32::from(u16::MAX));
            });
        }
    });
    crate::parx::simd(|| {
        for y in 0..height {
            let out = &mut dst[y * width..y * width + width];
            crate::parx::each_mut_enum(&mut out[..width], |i, out_at| {
                let mut acc = 0_u64;
                for (j, tap) in k.iter().enumerate() {
                    let r = reflect101(y as i64 + j as i64 - half as i64, height);
                    acc += u64::from(*tap) * u64::from(buf[r * width + i]);
                }
                *out_at = ((acc + (1 << 15)) >> 16).min(255) as u8;
            });
        }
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
    // The rows are independent: each worker reuses its own window buffer across rows.
    crate::parx::chunks_mut_enum_init(
        &mut dst[..width * height],
        width,
        || Vec::with_capacity(ksize * ksize),
        |y, row, window| {
            for (x, out) in row.iter_mut().enumerate() {
                window.clear();
                for dy in -radius..=radius {
                    let yy = (y as isize + dy).clamp(0, height as isize - 1) as usize;
                    for dx in -radius..=radius {
                        let xx = (x as isize + dx).clamp(0, width as isize - 1) as usize;
                        window.push(src[yy * width + xx]);
                    }
                }
                let mid = window.len() / 2;
                *out = *window.select_nth_unstable_by(mid, f32::total_cmp).1;
            }
        },
    );
}

/// `cv::bilateralFilter` over one `CV_32F` plane, the edge preserving smoothing the Clarity
/// stage of the engine stands on: over a disc of the given diameter around every pixel, each sample
/// is weighted by how far it lies in space and, through a table of exponentials indexed by the
/// distance of the values, by how close it is to the one being replaced. The centre sample is
/// left out of the sum and added back with a weight of one, and the border of the image is the
/// mirror OpenCV makes of it.
pub fn bilateral_32f(src: &[f32], dst: &mut [f32], width: usize, height: usize, d: usize, sigma_color: f64, sigma_space: f64) {
    assert_eq!(src.len(), width * height);
    assert_eq!(dst.len(), width * height);
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for &v in src {
        min_v = min_v.min(v);
        max_v = max_v.max(v);
    }
    if (f64::from(max_v) - f64::from(min_v)).abs() < f64::from(f32::EPSILON) {
        dst.copy_from_slice(src);
        return;
    }
    // A sigma of exactly zero makes the filter the identity: the table exponential of the
    // reference library has reached zero everywhere (cv 4.12 behaves this way; earlier notes
    // claiming a clamp to one were wrong).
    if sigma_color == 0.0 || sigma_space == 0.0 {
        dst.copy_from_slice(src);
        return;
    }
    let gauss_color_coeff = (-0.5 / (sigma_color * sigma_color)) as f32;
    let gauss_space_coeff = -0.5 / (sigma_space * sigma_space);
    let radius = if d == 0 { (sigma_space * 1.5).round() as i64 } else { (d / 2) as i64 };
    // The table is indexed by the distance in values scaled to four thousand and ninety six
    // bins over the whole range of the image, and read with a straight interpolation between
    // the two bins it falls between.
    let len = (f64::from(max_v) - f64::from(min_v)) as f32;
    let bins = 4096usize;
    let scale_index = bins as f32 / len;
    let mut exp_lut = vec![0.0_f32; bins + 2];
    crate::parx::each_mut_enum(&mut (exp_lut)[..], |i, slot| {
        let val = i as f32 / scale_index;
        *slot = (val * val * gauss_color_coeff).exp();
    });
    let (mut space_w, mut offs): (Vec<f32>, Vec<(i64, i64)>) = (Vec::new(), Vec::new());
    for i in -radius..=radius {
        for j in -radius..=radius {
            let r = ((i * i + j * j) as f64).sqrt();
            if r > radius as f64 || (i == 0 && j == 0) {
                continue;
            }
            space_w.push((r * r * gauss_space_coeff).exp() as f32);
            offs.push((i, j));
        }
    }
    crate::parx::chunks_mut_enum(&mut dst[..], width.max(1), |y, out| {
        for x in 0..width {
            let centre = src[y * width + x];
            let (mut sum, mut wsum) = (0.0_f32, 0.0_f32);
            for (k, &(i, j)) in offs.iter().enumerate() {
                let yy = reflect101(y as i64 + i, height);
                let xx = reflect101(x as i64 + j, width);
                let v = src[yy * width + xx];
                let alpha = (v - centre).abs() * scale_index;
                let idx = (alpha as i32).min(bins as i32) as usize;
                let frac = alpha - idx as f32;
                let weight = space_w[k] * exp_lut[idx + 1].mul_add(frac, exp_lut[idx] * (1.0 - frac));
                sum = v.mul_add(weight, sum);
                wsum += weight;
            }
            out[x] = (sum + centre) / (wsum + 1.0);
        }
    });
}

/// OpenCV's CPU `CV_32F` bilateral filter for interleaved one- or three-channel data. Three-channel
/// images use the source's L1 colour distance; the image border is `BORDER_REFLECT_101`.
#[allow(clippy::too_many_arguments)]
pub fn bilateral_32f_interleaved(
    src: &[f32],
    dst: &mut [f32],
    width: usize,
    height: usize,
    channels: usize,
    d: usize,
    sigma_color: f64,
    sigma_space: f64,
) {
    assert!(channels == 1 || channels == 3);
    assert_eq!(src.len(), width * height * channels);
    assert_eq!(dst.len(), src.len());
    if src.is_empty() {
        return;
    }
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for &v in src {
        min_v = min_v.min(v);
        max_v = max_v.max(v);
    }
    if (f64::from(max_v) - f64::from(min_v)).abs() < f64::from(f32::EPSILON) {
        dst.copy_from_slice(src);
        return;
    }

    // A sigma of exactly zero makes the filter the identity (cv 4.12 measured behaviour:
    // `cv2.bilateralFilter(x, d, 0, 0)` returns `x`; if either sigma is zero every spatial or
    // colour weight vanishes). A tolerance of zero of the engine frequency separation reaches it.
    if sigma_color == 0.0 || sigma_space == 0.0 {
        dst.copy_from_slice(src);
        return;
    }
    let gauss_color_coeff = -0.5 / (sigma_color * sigma_color);
    let gauss_space_coeff = -0.5 / (sigma_space * sigma_space);
    let radius = if d == 0 { (sigma_space * 1.5).round_ties_even() as i64 } else { (d / 2) as i64 }.max(1);
    let bins = 4096 * channels;
    let len = ((f64::from(max_v) - f64::from(min_v)) as f32) * channels as f32;
    let scale_index = bins as f32 / len;
    let mut exp_lut = vec![0.0_f32; bins + 2];
    crate::parx::each_mut_enum(&mut (exp_lut)[..], |i, slot| {
        let val = i as f32 / scale_index;
        *slot = (f64::from(val) * f64::from(val) * gauss_color_coeff).exp() as f32;
    });

    let (mut space_w, mut offsets): (Vec<f32>, Vec<(i64, i64)>) = (Vec::new(), Vec::new());
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let r = ((dy * dy + dx * dx) as f64).sqrt();
            if r > radius as f64 || (dy == 0 && dx == 0) {
                continue;
            }
            space_w.push((r * r * gauss_space_coeff).exp() as f32);
            offsets.push((dy, dx));
        }
    }

    // `BilateralFilter_32f_Invoker` of an AVX2 build: the neighbours go in groups of four, then one
    // by one. Over the vector body of the row (whole blocks of eight pixels) every neighbour is
    // folded in with fused multiply-adds; over the last `width % 8` pixels a group of four is
    // weighed with 128-bit lanes and added through `v_reduce_sum` ((a0 + a2) + (a1 + a3)), and the
    // neighbours left over take the scalar loop, unfused. The colour distance adds the channels in
    // the order they are given: the callers interleave them as their reference hands them to
    // OpenCV (BGR for a colour image).
    let maxk = offsets.len();
    let groups = maxk / 4 * 4;
    let body = width / 8 * 8;
    let reduce = |v: [f32; 4]| (v[0] + v[2]) + (v[1] + v[3]);
    crate::parx::chunks_mut_enum(&mut dst[..], (width * channels).max(1), |y, out| {
        let alpha_of = |base: usize, n: usize| -> f32 {
            if channels == 1 {
                (src[n] - src[base]).abs() * scale_index
            } else {
                let first = (src[n] - src[base]).abs();
                let second = (src[n + 1] - src[base + 1]).abs();
                let third = (src[n + 2] - src[base + 2]).abs();
                ((first + second) + third) * scale_index
            }
        };
        // The vector form of the colour weight: `muladd(lut[idx + 1], a, lut[idx] * (1 - a))`.
        let fused_weight = |alpha: f32, kw: f32| -> f32 {
            let idx = (alpha as i32).max(0) as usize;
            let a = alpha - idx as f32;
            let i = idx.min(bins);
            kw * exp_lut[i + 1].mul_add(a, exp_lut[i] * (1.0 - a))
        };
        let fma = |a: f32, b: f32, c: f32| a.mul_add(b, c);
        for x in 0..width {
            let base = (y * width + x) * channels;
            let neighbour = |k: usize| {
                let (dy, dx) = offsets[k];
                (reflect101(y as i64 + dy, height) * width + reflect101(x as i64 + dx, width)) * channels
            };
            let mut sum = [0.0_f32; 3];
            let mut wsum = 0.0_f32;
            let in_body = x < body;
            let mut k = 0;
            while k < groups {
                if in_body {
                    for kk in k..k + 4 {
                        let n = neighbour(kk);
                        let w = fused_weight(alpha_of(base, n), space_w[kk]);
                        wsum += w;
                        for c in 0..channels {
                            sum[c] = fma(src[n + c], w, sum[c]);
                        }
                    }
                } else {
                    let mut ws = [0.0_f32; 4];
                    let mut ns = [0_usize; 4];
                    for q in 0..4 {
                        ns[q] = neighbour(k + q);
                        ws[q] = fused_weight(alpha_of(base, ns[q]), space_w[k + q]);
                    }
                    wsum += reduce(ws);
                    for c in 0..channels {
                        sum[c] += reduce([src[ns[0] + c] * ws[0], src[ns[1] + c] * ws[1], src[ns[2] + c] * ws[2], src[ns[3] + c] * ws[3]]);
                    }
                }
                k += 4;
            }
            for kk in groups..maxk {
                let n = neighbour(kk);
                let alpha = alpha_of(base, n);
                if in_body {
                    let w = fused_weight(alpha, space_w[kk]);
                    wsum += w;
                    for c in 0..channels {
                        sum[c] = fma(src[n + c], w, sum[c]);
                    }
                } else {
                    // `expLUT[idx] + alpha * (expLUT[idx + 1] - expLUT[idx])`, unfused.
                    let idx = (alpha.floor() as usize).min(bins);
                    let a = alpha - idx as f32;
                    let w = space_w[kk] * (exp_lut[idx] + a * (exp_lut[idx + 1] - exp_lut[idx]));
                    wsum += w;
                    for c in 0..channels {
                        sum[c] += src[n + c] * w;
                    }
                }
            }
            if channels == 1 {
                out[x] = (sum[0] + src[base]) / (wsum + 1.0);
            } else {
                // Three channels multiply by the reciprocal of the weight.
                let inv = 1.0 / (wsum + 1.0);
                for c in 0..channels {
                    out[x * channels + c] = (sum[c] + src[base + c]) * inv;
                }
            }
        }
    });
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

/// The row half of [`gaussian_blur_32f`] on its own, for one plane of an interleaved image. The
/// channel matters: the scalar tail at the end of a row covers the last samples of the row, so a
/// plane of an RGB image reaches it at a different pixel than a mono one.
pub fn gaussian_row_pass_32f(src: &[f32], dst: &mut [f32], width: usize, height: usize, channels: usize, channel: usize, sigma: f64) {
    let kw = if width == 1 { 1 } else { kernel_size(sigma, false) };
    let k = gaussian_kernel(kw, sigma);
    row_pass(src, dst, width, height, &k, channels, channel);
}

/// The column half for one plane, used to compare a single separable pass with OpenCV.
/// The row half for one plane, used to compare a single separable pass with OpenCV.
pub fn gaussian_row_pass_plane(src: &[f32], dst: &mut [f32], width: usize, channels: usize, channel: usize, sigma: f64) {
    let kw = if width == 1 { 1 } else { kernel_size(sigma, false) };
    let k = gaussian_kernel(kw, sigma);
    row_pass(src, dst, width, 1, &k, channels, channel);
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

/// The column half of [`gaussian_blur_32f`] on its own.
pub fn gaussian_col_pass_32f(src: &[f32], dst: &mut [f32], width: usize, height: usize, sigma: f64) {
    let kh = if height == 1 { 1 } else { kernel_size(sigma, false) };
    let k = gaussian_kernel(kh, sigma);
    column_pass(src, dst, width, height, &k);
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
        for (d, &s) in dst.iter_mut().zip(src) {
            *d = s << shl;
        }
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
    let kx = gaussian_kernel_fixed(kw, sigma);
    let ky = if kh == kw { kx.clone() } else { gaussian_kernel_fixed(kh, sigma) };
    let (halfx, halfy) = (kw / 2, kh / 2);
    let _ = (channels, channel);

    let mut buf = vec![0_u32; src.len()];

    crate::parx::simd(|| {
        for y in 0..height {
            let row = &src[y * width..y * width + width];
            let out = &mut buf[y * width..y * width + width];
            crate::parx::each_mut_enum(&mut out[..width], |i, out_at| {
                let mut s = 0_u32;
                for (j, tap) in kx.iter().enumerate().take(kw) {
                    let p = row[reflect101(i as i64 + j as i64 - halfx as i64, width)];
                    s = s.saturating_add(tap.saturating_mul(u32::from(p)));
                }
                (*out_at) = s;
            });
        }
    });
    crate::parx::simd(|| {
        for y in 0..height {
            let out = &mut dst[y * width..y * width + width];
            crate::parx::each_mut_enum(&mut out[..width], |i, out_at| {
                let mut acc = 0_u64;
                for (j, tap) in ky.iter().enumerate().take(kh) {
                    let r = reflect101(y as i64 + j as i64 - halfy as i64, height);
                    acc = acc.saturating_add(u64::from(*tap) * u64::from(buf[r * width + i]));
                }
                let v = acc.saturating_add(1_u64 << 31) >> 32;
                (*out_at) = v.min(u64::from(u16::MAX)) as u16;
            });
        }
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
    use rayon::prelude::*;
    dst.par_iter_mut().zip(src.par_iter()).for_each(|(d, s)| {
        crate::parx::simd(|| {
            *d = (f64::from(*s) * alpha + f64::from(*d) * beta) as f32;
        })
    });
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
    let blurred = dst.to_vec();
    for ((d, s), b) in dst.iter_mut().zip(src).zip(&blurred) {
        let v = f32::mul_add(f32::from(*s), alpha, beta * f32::from(*b));
        *d = (v.round_ties_even() as i64).clamp(0, i64::from(u16::MAX)) as u16;
    }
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
    crate::parx::chunks_mut_enum(&mut buf[..width * height], width, |y, out| {
        let row = &src[y * width..y * width + width];
        crate::parx::each_mut_enum(&mut out[..width], |i, out_at| {
            let fused = i * channels + channel < unrolled;
            let centre = row[reflect101(i as i64, width)];
            (*out_at) = if kw == 5 {
                let inner = row[reflect101(i as i64 + 1, width)] + row[reflect101(i as i64 - 1, width)];
                let outer = row[reflect101(i as i64 + 2, width)] + row[reflect101(i as i64 - 2, width)];
                if fused {
                    // `SymmRowSmallVec_32f`: the inner pair, the centre fused on it, the outer pair.
                    f32::mul_add(k[4], outer, f32::mul_add(k[2], centre, inner * k[3]))
                } else {
                    centre * k[2] + inner * k[3] + outer * k[4]
                }
            } else if kw == 3 {
                let inner = row[reflect101(i as i64 + 1, width)] + row[reflect101(i as i64 - 1, width)];
                if fused { f32::mul_add(k[1], centre, inner * k[2]) } else { centre * k[1] + inner * k[2] }
            } else {
                let mut s = k[0] * row[reflect101(i as i64 - half as i64, width)];
                for (j, kj) in k.iter().enumerate().skip(1) {
                    let x = row[reflect101(i as i64 + j as i64 - half as i64, width)];
                    s = if fused { f32::mul_add(*kj, x, s) } else { s + *kj * x };
                }
                s
            };
        });
    });
}

/// Columns: the centre first, then the symmetric pairs outwards (`SymmColumnVec_32f`). Unlike the
/// row filter, every shape of loop this one falls back to is fused too, so the whole column is
/// computed the same way whatever the width.
fn column_pass(buf: &[f32], dst: &mut [f32], width: usize, height: usize, k: &[f32]) {
    let (kh, half) = (k.len(), k.len() / 2);
    if kh == 1 {
        dst.copy_from_slice(buf);
        return;
    }
    if width == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut dst[..width * height], width, |y, out| {
        crate::parx::each_mut_enum(&mut out[..width], |i, out_at| {
            let centre = buf[reflect101(y as i64, height) * width + i];
            let mut s = k[half] * centre;
            for j in 1..=half {
                let up = buf[reflect101(y as i64 + j as i64, height) * width + i];
                let down = buf[reflect101(y as i64 - j as i64, height) * width + i];
                s = f32::mul_add(k[half + j], up + down, s);
            }
            (*out_at) = s;
        });
    });
}

/// [`column_pass`] for one plane of an interleaved image: the vector body of eight lanes runs over
/// the samples of the interleaved row and fuses its multiply-adds, the scalar tail at the end of
/// the row (the last `width * channels % 8` samples) does not.
fn column_pass_plane(buf: &[f32], dst: &mut [f32], width: usize, height: usize, k: &[f32], channels: usize, channel: usize) {
    let (kh, half) = (k.len(), k.len() / 2);
    if kh == 1 {
        dst.copy_from_slice(buf);
        return;
    }
    if width == 0 {
        return;
    }
    let samples = width * channels;
    let vec_end = samples - samples % 8;
    crate::parx::chunks_mut_enum(&mut dst[..width * height], width, |y, out| {
        crate::parx::each_mut_enum(&mut out[..width], |i, out_at| {
            let fused = i * channels + channel < vec_end;
            let centre = buf[reflect101(y as i64, height) * width + i];
            let mut s = k[half] * centre;
            for j in 1..=half {
                let up = buf[reflect101(y as i64 + j as i64, height) * width + i];
                let down = buf[reflect101(y as i64 - j as i64, height) * width + i];
                s = if fused { f32::mul_add(k[half + j], up + down, s) } else { s + k[half + j] * (up + down) };
            }
            (*out_at) = s;
        });
    });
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
    let (kn, half) = (k.len(), k.len() / 2);
    let vec_end = width - width % 8;
    let mut tmp = vec![0f32; src.len()];
    if width == 0 || height == 0 {
        return tmp;
    }
    crate::parx::chunks_mut_enum(&mut tmp[..width * height], width, |y, out| {
        let row = &src[y * width..(y + 1) * width];
        let at = |i: usize, d: i64| row[border(i as i64 + d, width)];
        for (i, o) in out.iter_mut().enumerate() {
            let fused = i < vec_end;
            *o = if kn == 5 {
                let (c, inner, outer) = (at(i, 0), at(i, 1) + at(i, -1), at(i, 2) + at(i, -2));
                if fused { f32::mul_add(k[4], outer, f32::mul_add(k[2], c, inner * k[3])) } else { c * k[2] + inner * k[3] + outer * k[4] }
            } else {
                let mut s = k[0] * at(i, -(half as i64));
                for (j, kj) in k.iter().enumerate().skip(1) {
                    let x = at(i, j as i64 - half as i64);
                    s = if fused { f32::mul_add(*kj, x, s) } else { s + *kj * x };
                }
                s
            };
        }
    });
    let mut out = vec![0f32; src.len()];
    crate::parx::chunks_mut_enum(&mut out[..width * height], width, |y, row| {
        for (i, o) in row.iter_mut().enumerate() {
            let fused = i < vec_end;
            let g = |d: i64| tmp[border(y as i64 + d, height) * width + i];
            let mut s = k[half] * g(0);
            for j in 1..=half {
                let pair = g(j as i64) + g(-(j as i64));
                s = if fused { f32::mul_add(k[half + j], pair, s) } else { s + k[half + j] * pair };
            }
            *o = s;
        }
    });
    out
}

/// `cv::blur(src, (k, k), borderType=BORDER_REFLECT)` of one `CV_32F` plane: the running sums of
/// the rows and of the columns in double precision (`RowSum` / `ColumnSum`), scaled once.
pub fn box_blur_32f_reflect(src: &[f32], width: usize, height: usize, k: usize) -> Vec<f32> {
    let r = k / 2;
    let rows: Vec<Vec<f64>> = (0..height + 2 * r)
        .map(|yy| {
            let y = reflect(yy as i64 - r as i64, height);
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
        })
        .collect();
    let scale = 1.0 / (k * k) as f64;
    let mut sum = vec![0f64; width];
    for row in rows.iter().take(k - 1) {
        for (a, b) in sum.iter_mut().zip(row) {
            *a += *b;
        }
    }
    let mut out = vec![0f32; src.len()];
    crate::parx::simd(|| {
        for y in 0..height {
            for i in 0..width {
                let s0 = sum[i] + rows[y + k - 1][i];
                out[y * width + i] = (s0 * scale) as f32;
                sum[i] = s0 - rows[y][i];
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::{bilateral_32f_interleaved, gaussian_kernel, kernel_size, median_blur_32f, reflect101};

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
    fn bilateral_interleaved_preserves_a_flat_rgb_surface_with_zero_sigma() {
        let mut src = Vec::new();
        for _ in 0..12 {
            src.extend([0.25_f32, 0.5, 0.75]);
        }
        let mut dst = vec![0.0_f32; src.len()];
        bilateral_32f_interleaved(&src, &mut dst, 4, 3, 3, 5, 0.0, 0.0);
        assert!(dst.iter().zip(&src).all(|(a, b)| (a - b).abs() < 1e-6));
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
