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
// The guided filter reproduces `src/opencv/guidedfilter.cpp` of the engine, which is
// Copyright (c) 2014 Atilim Cetin and licensed under the MIT licence (compatible with the
// GPL-3.0-or-later of AstroT).
//
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

pub fn box_blur_32f(src: &[f32], dst: &mut [f32], width: usize, height: usize, ksize: usize) {
    box_blur_border(src, dst, width, height, ksize, replicate);
}

/// `cv::blur(src, (k, k))` of one `CV_32F` plane, with the default border (`BORDER_REFLECT_101`).
pub fn box_blur_32f_101(src: &[f32], dst: &mut [f32], width: usize, height: usize, ksize: usize) {
    box_blur_border(src, dst, width, height, ksize, |p, n| {
        if n == 1 {
            return 0;
        }
        let m = 2 * (n as i64 - 1);
        let q = p.rem_euclid(m);
        (if q < n as i64 { q } else { m - q }) as usize
    });
}

fn box_blur_border(
    src: &[f32],
    dst: &mut [f32],
    width: usize,
    height: usize,
    ksize: usize,
    border: impl Fn(i64, usize) -> usize + Sync + Send,
) {
    assert!(ksize > 0, "the box filter needs a kernel");
    let n = width * height;
    assert!(src.len() >= n && dst.len() >= n, "the planes are too short");
    let anchor = ksize / 2;
    let scale = 1.0 / ((ksize * ksize) as f64);

    // Row pass: `RowSum<float, double>`, one padded row at a time. The samples it adds are the
    // doubles of the source, so the pad is built once per row and read as a double slice.
    // The rows are independent, and so are the running sums of the columns: the rows run on
    // every core, the columns too through a buffer turned on its side, each sum taken in the
    // same order as alone.
    let pad = width + ksize - 1;
    let mut rows = vec![0.0_f64; n];
    if width == 0 || height == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut rows[..], width, |y, out| {
        let base = y * width;
        let line: Vec<f64> = crate::parx::collect_range(pad, |i| f64::from(src[base + border(i as i64 - anchor as i64, width)]));
        match ksize {
            1 => out.copy_from_slice(&line[..width]),
            3 => {
                for x in 0..width {
                    out[x] = line[x] + line[x + 1] + line[x + 2];
                }
            }
            5 => {
                for x in 0..width {
                    out[x] = line[x] + line[x + 1] + line[x + 2] + line[x + 3] + line[x + 4];
                }
            }
            _ => {
                let mut s = 0.0_f64;
                for l in line.iter().take(ksize) {
                    s += *l;
                }
                out[0] = s;
                for x in 0..width - 1 {
                    s += line[x + ksize] - line[x];
                    out[x + 1] = s;
                }
            }
        }
    });
    let mut cols = vec![0.0_f32; n];
    crate::parx::chunks_mut_enum(&mut cols[..], height, |x, col| {
        let mut sum = 0.0_f64;
        for j in 0..ksize - 1 {
            sum += rows[border(j as i64 - anchor as i64, height) * width + x];
        }
        for (y, out) in col.iter_mut().enumerate() {
            let incoming = border(y as i64 + ksize as i64 - 1 - anchor as i64, height);
            let outgoing = border(y as i64 - anchor as i64, height);
            sum += rows[incoming * width + x];
            *out = (sum * scale) as f32;
            sum -= rows[outgoing * width + x];
        }
    });
    crate::parx::chunks_mut_enum(&mut dst[..n], width, |y, row| {
        crate::parx::each_mut_enum(&mut (row)[..], |x, v| {
            *v = cols[x * height + y];
        });
    });
}

/// The box filter of one channel of an interleaved matrix: what the colour guided filter does to
/// each of the three planes it splits the guide into.
pub fn box_blur_plane_32f(src: &[f32], dst: &mut [f32], width: usize, height: usize, channels: usize, channel: usize, ksize: usize) {
    let plane: Vec<f32> = crate::parx::collect_range(width * height, |i| src[i * channels + channel]);
    box_blur_32f(&plane, dst, width, height, ksize);
}

/// `guidedFilter(guide, image, r, eps)` for a `CV_32FC1` pair: `epf -guided` on a monochrome
/// image, or one plane of a colour one. `r` is the radius of the paper, so the box filters run
/// with a kernel of `2 * r + 1` samples.
pub fn guided_filter_mono_32f(image: &[f32], guide: &[f32], out: &mut [f32], width: usize, height: usize, r: i64, eps: f64) {
    let ksize = (2 * r.max(0) + 1) as usize;
    let n = width * height;

    let mut mean_i = vec![0.0_f32; n];
    box_blur_32f(guide, &mut mean_i, width, height, ksize);
    let squares: Vec<f32> = crate::parx::map_collect(guide, |v| v * v);
    let mut mean_ii = vec![0.0_f32; n];
    box_blur_32f(&squares, &mut mean_ii, width, height, ksize);
    let var_i: Vec<f32> = mean_ii.iter().zip(&mean_i).map(|(ii, i)| ii - i * i).collect();

    let mut mean_p = vec![0.0_f32; n];
    box_blur_32f(image, &mut mean_p, width, height, ksize);
    let products: Vec<f32> = guide.iter().zip(image).map(|(i, p)| i * p).collect();
    let mut mean_ip = vec![0.0_f32; n];
    box_blur_32f(&products, &mut mean_ip, width, height, ksize);

    let mut a = vec![0.0_f32; n];
    let mut b = vec![0.0_f32; n];
    crate::parx::each_mut_enum2(&mut a[..n], &mut b[..n], |i, a_at, b_at| {
        let cov = mean_ip[i] - mean_i[i] * mean_p[i];
        // The same scalar sum, in double: `cov_Ip / (var_I + eps)`.
        (*a_at) = cov / ((f64::from(var_i[i]) + eps) as f32);
        (*b_at) = mean_p[i] - (*a_at) * mean_i[i];
    });
    let (mut mean_a, mut mean_b) = (vec![0.0_f32; n], vec![0.0_f32; n]);
    box_blur_32f(&a, &mut mean_a, width, height, ksize);
    box_blur_32f(&b, &mut mean_b, width, height, ksize);
    crate::parx::each_mut_enum(&mut out[..n], |i, out_at| {
        (*out_at) = mean_a[i] * guide[i] + mean_b[i];
    });
}

/// `guidedFilter(guide, image, r, eps)` for interleaved `CV_32FC3` data: the colour guide of the
/// paper, whose local model inverts the 3x3 covariance matrix of the three planes.
#[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
pub fn guided_filter_color_32f(image: &[f32], guide: &[f32], out: &mut [f32], width: usize, height: usize, r: i64, eps: f64) {
    let ksize = (2 * r.max(0) + 1) as usize;
    let n = width * height;

    let mut mean = [vec![0.0_f32; n], vec![0.0_f32; n], vec![0.0_f32; n]];
    for c in 0..3 {
        box_blur_plane_32f(guide, &mut mean[c], width, height, 3, c, ksize);
    }
    // The covariance matrix of the guide in every patch, with `eps` on the diagonal.
    let plane = || vec![0.0_f32; n];
    let mut var = [[plane(), plane(), plane()], [plane(), plane(), plane()], [plane(), plane(), plane()]];
    for a in 0..3 {
        for b in a..3 {
            let products: Vec<f32> = crate::parx::collect_range(n, |i| guide[i * 3 + a] * guide[i * 3 + b]);
            let mut mean_ip = vec![0.0_f32; n];
            box_blur_32f(&products, &mut mean_ip, width, height, ksize);
            for i in 0..n {
                var[a][b][i] = mean_ip[i] - mean[a][i] * mean[b][i];
            }
            if a == b {
                // `add(var, eps)` of OpenCV: a `CV_32F` matrix plus a scalar is summed in double
                // precision and rounded to single once, so a small `eps` is not lost.
                for v in &mut var[a][b] {
                    *v = (f64::from(*v) + eps) as f32;
                }
            } else {
                var[b][a] = var[a][b].clone();
            }
        }
    }
    // The inverse of that matrix, written as the cofactors divided by the determinant.
    let mut inv = [[plane(), plane(), plane()], [plane(), plane(), plane()], [plane(), plane(), plane()]];
    for i in 0..n {
        let (vrr, vrg, vrb) = (var[0][0][i], var[0][1][i], var[0][2][i]);
        let (vgg, vgb, vbb) = (var[1][1][i], var[1][2][i], var[2][2][i]);
        inv[0][0][i] = vgg * vbb - vgb * vgb;
        inv[0][1][i] = vgb * vrb - vrg * vbb;
        inv[0][2][i] = vrg * vgb - vgg * vrb;
        inv[1][1][i] = vrr * vbb - vrb * vrb;
        inv[1][2][i] = vrb * vrg - vrr * vgb;
        inv[2][2][i] = vrr * vgg - vrg * vrg;
        let det = inv[0][0][i] * vrr + inv[0][1][i] * vrg + inv[0][2][i] * vrb;
        inv[0][0][i] /= det;
        inv[0][1][i] /= det;
        inv[0][2][i] /= det;
        inv[1][1][i] /= det;
        inv[1][2][i] /= det;
        inv[2][2][i] /= det;
    }
    let (i01, i02, i12) = (inv[0][1].clone(), inv[0][2].clone(), inv[1][2].clone());
    inv[1][0] = i01;
    inv[2][0] = i02;
    inv[2][1] = i12;

    for c in 0..3 {
        let p: Vec<f32> = crate::parx::collect_range(n, |i| image[i * 3 + c]);
        let mut mean_p = vec![0.0_f32; n];
        box_blur_32f(&p, &mut mean_p, width, height, ksize);
        let mut cov = [vec![0.0_f32; n], vec![0.0_f32; n], vec![0.0_f32; n]];
        for g in 0..3 {
            let products: Vec<f32> = crate::parx::collect_range(n, |i| guide[i * 3 + g] * p[i]);
            let mut mean_ip = vec![0.0_f32; n];
            box_blur_32f(&products, &mut mean_ip, width, height, ksize);
            for i in 0..n {
                cov[g][i] = mean_ip[i] - mean[g][i] * mean_p[i];
            }
        }
        let (mut a0, mut a1, mut a2) = (vec![0.0_f32; n], vec![0.0_f32; n], vec![0.0_f32; n]);
        let mut b = vec![0.0_f32; n];
        for i in 0..n {
            a0[i] = inv[0][0][i] * cov[0][i] + inv[0][1][i] * cov[1][i] + inv[0][2][i] * cov[2][i];
            a1[i] = inv[1][0][i] * cov[0][i] + inv[1][1][i] * cov[1][i] + inv[1][2][i] * cov[2][i];
            a2[i] = inv[2][0][i] * cov[0][i] + inv[2][1][i] * cov[1][i] + inv[2][2][i] * cov[2][i];
            b[i] = mean_p[i] - a0[i] * mean[0][i] - a1[i] * mean[1][i] - a2[i] * mean[2][i];
        }
        let (mut m0, mut m1, mut m2, mut mb) = (vec![0.0_f32; n], vec![0.0_f32; n], vec![0.0_f32; n], vec![0.0_f32; n]);
        box_blur_32f(&a0, &mut m0, width, height, ksize);
        box_blur_32f(&a1, &mut m1, width, height, ksize);
        box_blur_32f(&a2, &mut m2, width, height, ksize);
        box_blur_32f(&b, &mut mb, width, height, ksize);
        crate::parx::chunks_mut_enum(&mut (out)[..], 3, |i, row_out| {
            if i >= n {
                return;
            }
            row_out[c] = m0[i] * guide[i * 3] + m1[i] * guide[i * 3 + 1] + m2[i] * guide[i * 3 + 2] + mb[i];
        });
    }
}

/// The filter the engine asks for: one channel for a monochrome image, the colour model for a three
/// channel one. `guide` is the guide image, or the image itself when the filter is self-guided.
#[allow(clippy::too_many_arguments)]
pub fn guided_filter_32f(image: &[f32], guide: &[f32], out: &mut [f32], width: usize, height: usize, channels: usize, r: i64, eps: f64) {
    match channels {
        1 => guided_filter_mono_32f(image, guide, out, width, height, r, eps),
        3 => guided_filter_color_32f(image, guide, out, width, height, r, eps),
        _ => out.copy_from_slice(image),
    }
}

/// `borderInterpolate(p, len, BORDER_REPLICATE)`: the nearest sample inside the image.
fn replicate(p: i64, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    p.clamp(0, len as i64 - 1) as usize
}

#[cfg(test)]
mod tests {
    use super::{box_blur_32f, guided_filter_color_32f, guided_filter_mono_32f, replicate};

    fn ramp(width: usize, height: usize) -> Vec<f32> {
        (0..height).flat_map(|y| (0..width).map(move |x| (x + y) as f32 * 0.01)).collect()
    }

    #[test]
    fn the_border_repeats_the_edge_sample() {
        assert_eq!(replicate(-3, 5), 0);
        assert_eq!(replicate(7, 5), 4);
        assert_eq!(replicate(2, 5), 2);
        assert_eq!(replicate(0, 1), 0);
    }

    #[test]
    fn a_constant_plane_blurs_to_itself() {
        let src = vec![0.375_f32; 32 * 24];
        let mut dst = vec![0.0_f32; 32 * 24];
        for k in [1usize, 3, 5, 7, 11] {
            box_blur_32f(&src, &mut dst, 32, 24, k);
            for (i, v) in dst.iter().enumerate() {
                assert_eq!(*v, 0.375, "kernel {k}, sample {i}");
            }
        }
    }

    /// Away from the border a linear ramp is its own local mean, so the box filter returns it
    /// unchanged; on the border the replicated edge pulls the sample towards the corner value.
    #[test]
    fn a_ramp_is_invariant_away_from_the_border() {
        let (w, h) = (24, 18);
        let src = ramp(w, h);
        let mut dst = vec![0.0_f32; w * h];
        box_blur_32f(&src, &mut dst, w, h, 7);
        for y in 3..h - 3 {
            for x in 3..w - 3 {
                assert_eq!(dst[y * w + x], src[y * w + x], "sample {x},{y}");
            }
        }
    }

    /// A guide equal to the image is the identity of the filter: `a` is one and `b` is zero even
    /// with a large `eps`, because the covariance of a plane with itself is its variance.
    #[test]
    fn the_guided_filter_honours_its_own_guide() {
        let (w, h) = (32, 24);
        let src = ramp(w, h);
        let mut out = vec![0.0_f32; w * h];
        guided_filter_mono_32f(&src, &src, &mut out, w, h, 3, 1.0e-4);
        // Two windows of border are excluded: the coefficients `a` and `b` are themselves box
        // filtered, so the bias the replicated edge puts in the mean reaches twice as far in.
        for y in 7..h - 7 {
            for x in 7..w - 7 {
                let i = y * w + x;
                assert!((out[i] - src[i]).abs() < 2e-6, "mono sample {i}: {} vs {}", out[i], src[i]);
            }
        }
        let rgb: Vec<f32> = (0..w * h).flat_map(|i| [src[i], src[i] * 0.5, src[i] * 2.0]).collect();
        let mut out = vec![0.0_f32; w * h * 3];
        guided_filter_color_32f(&rgb, &rgb, &mut out, w, h, 2, 1.0e-3);
        for y in 5..h - 5 {
            for x in 5..w - 5 {
                let i = (y * w + x) * 3;
                for c in 0..3 {
                    assert!((out[i + c] - rgb[i + c]).abs() < 4e-6, "colour sample {i}: {} vs {}", out[i + c], rgb[i + c]);
                }
            }
        }
    }
}
