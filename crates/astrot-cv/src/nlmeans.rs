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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
//
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

//! `cv::fastNlMeansDenoising` of 8 bit samples (`fast_nlmeans_denoising_invoker.hpp`, squared
//! distances): the mean of the search window weighted by the distance of the template windows,
//! in integers, so the result does not depend on how the rows are shared out. And its colour
//! form: the lightness and the two chroma planes of the linear Lab frame denoised apart.

/// `borderInterpolate` of `BORDER_REFLECT_101`.
fn reflect_101(mut p: isize, len: isize) -> usize {
    if len == 1 {
        return 0;
    }
    while p < 0 || p >= len {
        p = if p < 0 { -p } else { 2 * len - 2 - p };
    }
    p as usize
}

/// `fastNlMeansDenoising(src, None, h, template, search)`, `N` interleaved channels.
pub fn fast_nl_means<const N: usize>(src: &[u8], w: usize, h: usize, strength: f32, template: usize, search: usize) -> Vec<u8> {
    let (th, sh) = (template / 2, search / 2);
    let (tw, sw) = (2 * th + 1, 2 * sh + 1);
    let border = sh + th;
    if w == 0 || h == 0 {
        return Vec::new();
    }
    // `copyMakeBorder` with the default border
    let (ew, eh) = (w + 2 * border, h + 2 * border);
    let mut ext = vec![[0i32; N]; ew * eh];
    crate::parx::chunks_mut_enum(&mut ext[..], ew, |y, row| {
        let sy = reflect_101(y as isize - border as isize, h as isize);
        for (x, px) in row.iter_mut().enumerate() {
            let sx = reflect_101(x as isize - border as isize, w as isize);
            for (c, v) in px.iter_mut().enumerate() {
                *v = i32::from(src[(sy * w + sx) * N + c]);
            }
        }
    });
    let fixed = i32::MAX / (sw * sw * 255) as i32;
    let tsq = tw * tw;
    let mut shift = 0u32;
    while (1usize << shift) < tsq {
        shift += 1;
    }
    let mult = f64::from(1u32 << shift) / tsq as f64;
    let max_dist = 255 * 255 * N as i32;
    let almost_max = (f64::from(max_dist) / mult + 1.0) as usize;
    let den = strength * strength * N as f32;
    let weights: Vec<i32> = (0..almost_max)
        .map(|d| {
            let mut wt = (-(d as f64 * mult) / f64::from(den)).exp();
            if wt.is_nan() {
                wt = 1.0;
            }
            let v = (f64::from(fixed) * wt).round_ties_even() as i32;
            if f64::from(v) < 0.001 * f64::from(fixed) { 0 } else { v }
        })
        .collect();
    let mut out = vec![0u8; w * h * N];
    let rows_per = h.div_ceil(rayon::current_num_threads().max(1) * 2).max(1);
    crate::parx::chunks_mut_enum(&mut out[..], rows_per * w * N, |band, dst| {
        crate::parx::simd(|| nlm_band::<N>(&ext, ew, (th, sh), &weights, shift, band * rows_per, w, dst));
    });
    out
}

/// The squared distance of two samples.
#[inline(always)]
fn dist<const N: usize>(a: &[i32; N], b: &[i32; N]) -> i32 {
    let mut s = 0;
    for c in 0..N {
        let d = a[c] - b[c];
        s += d * d;
    }
    s
}

/// The rows of `dst` (from row `y0` of the frame), the sums of the template windows carried along
/// the columns and the rows as the source does.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn nlm_band<const N: usize>(
    ext: &[[i32; N]],
    ew: usize,
    (th, sh): (usize, usize),
    weights: &[i32],
    shift: u32,
    y0: usize,
    w: usize,
    dst: &mut [u8],
) {
    let (tw, sw) = (2 * th + 1, 2 * sh + 1);
    let cells = sw * sw;
    // for every column of the template and every offset, the sum of the distances of the column
    let mut col = vec![0i32; (w + 2 * th) * cells];
    let mut sums = vec![0i32; cells];
    for (r, dst_row) in dst.chunks_mut(w * N).enumerate() {
        let i = y0 + r;
        for (j, cols) in col.chunks_exact_mut(cells).enumerate() {
            let ax = sh + j;
            for (oy, line) in cols.chunks_exact_mut(sw).enumerate() {
                if r == 0 {
                    line.fill(0);
                    for ty in 0..tw {
                        let a = ext[(sh + i + ty) * ew + ax];
                        let bs = &ext[(i + oy + ty) * ew + j..][..sw];
                        for (s, b) in line.iter_mut().zip(bs) {
                            *s += dist(&a, b);
                        }
                    }
                } else {
                    let (au, ad) = (ext[(sh + i - 1) * ew + ax], ext[(sh + i + tw - 1) * ew + ax]);
                    let bus = &ext[(i - 1 + oy) * ew + j..][..sw];
                    let bds = &ext[(i + oy + tw - 1) * ew + j..][..sw];
                    for ((s, u), d) in line.iter_mut().zip(bus).zip(bds) {
                        *s += dist(&ad, d) - dist(&au, u);
                    }
                }
            }
        }
        for j in 0..w {
            if j == 0 {
                sums.fill(0);
                for t in 0..tw {
                    for (s, c) in sums.iter_mut().zip(&col[t * cells..(t + 1) * cells]) {
                        *s += c;
                    }
                }
            } else {
                let old = &col[(j - 1) * cells..j * cells];
                let new = &col[(j + tw - 1) * cells..(j + tw) * cells];
                for ((s, o), n) in sums.iter_mut().zip(old).zip(new) {
                    *s += n - o;
                }
            }
            let mut est = [0i32; N];
            let mut total = 0i32;
            for (oy, line) in sums.chunks_exact(sw).enumerate() {
                let row = &ext[(th + i + oy) * ew + th + j..][..sw];
                for (s, p) in line.iter().zip(row) {
                    let wt = weights[(*s >> shift) as usize];
                    for c in 0..N {
                        est[c] += wt * p[c];
                    }
                    total += wt;
                }
            }
            for c in 0..N {
                dst_row[j * N + c] = ((est[c] as u32 + total as u32 / 2) / total as u32).min(255) as u8;
            }
        }
    }
}

/// `fastNlMeansDenoisingColored(bgr, None, h, hColor, template, search)`.
pub fn fast_nl_means_colored(
    bgr: &[u8],
    w: usize,
    h: usize,
    strength: f32,
    strength_color: f32,
    template: usize,
    search: usize,
) -> Vec<u8> {
    let lab = crate::lab::lbgr_to_lab_8u(bgr);
    let l: Vec<u8> = lab.chunks_exact(3).map(|p| p[0]).collect();
    let ab: Vec<u8> = lab.chunks_exact(3).flat_map(|p| [p[1], p[2]]).collect();
    let l = fast_nl_means::<1>(&l, w, h, strength, template, search);
    let ab = fast_nl_means::<2>(&ab, w, h, strength_color, template, search);
    let joined: Vec<u8> = l.iter().zip(ab.chunks_exact(2)).flat_map(|(l, c)| [*l, c[0], c[1]]).collect();
    crate::lab::lab_to_lbgr_8u(&joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_frame_is_left_as_it_is() {
        let src = vec![90u8; 12 * 9];
        assert_eq!(fast_nl_means::<1>(&src, 12, 9, 3.0, 7, 21), src);
    }

    #[test]
    fn the_noise_of_a_flat_frame_shrinks() {
        let src: Vec<u8> = (0..64 * 48).map(|i: usize| 100 + ((i * 7919) % 5) as u8).collect();
        let out = fast_nl_means::<1>(&src, 64, 48, 10.0, 7, 21);
        let spread = |v: &[u8]| v.iter().max().copied().unwrap_or(0) - v.iter().min().copied().unwrap_or(0);
        assert!(spread(&out) < spread(&src));
    }
}
