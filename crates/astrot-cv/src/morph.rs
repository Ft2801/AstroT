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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

pub const OP_NAMES: [&str; 7] = ["erode", "dilate", "open", "close", "gradient", "tophat", "blackhat"];

/// `getStructuringElement(MORPH_ELLIPSE, Size(k, k))` as a mask of ones and zeros, row major.
/// An even size is made odd first, which is what the reference process does before the call.
pub fn structuring_element_ellipse(ksize: usize) -> Vec<u8> {
    let k = odd(ksize);
    let (r, c) = (k / 2, k / 2);
    let inv_r2 = if r > 0 { 1.0 / ((r * r) as f64) } else { 0.0 };
    let mut elem = vec![0_u8; k * k];
    for i in 0..k {
        let dy = i as i64 - r as i64;
        if dy.abs() > r as i64 {
            continue;
        }
        let dx = (c as f64 * (((r * r) as i64 - dy * dy) as f64 * inv_r2).sqrt()).round_ties_even();
        let j1 = (c as i64 - dx as i64).max(0) as usize;
        let j2 = (c as i64 + dx as i64 + 1).min(k as i64) as usize;
        for v in elem[i * k..i * k + k].iter_mut().take(j2).skip(j1) {
            *v = 1;
        }
    }
    elem
}

/// The size of the kernel, made odd: the reference process rounds an even diameter up before it
/// asks OpenCV for the element.
fn odd(ksize: usize) -> usize {
    let k = ksize.max(1);
    if k.is_multiple_of(2) { k + 1 } else { k }
}

/// The offsets of the samples the mask looks at, relative to the anchor at its centre.
fn neighbourhood(mask: &[u8], k: usize) -> Vec<(i64, i64)> {
    let anchor = (k / 2) as i64;
    let mut out = Vec::new();
    for y in 0..k {
        for x in 0..k {
            if mask[y * k + x] != 0 {
                out.push((x as i64 - anchor, y as i64 - anchor));
            }
        }
    }
    out
}

/// One pass of the smallest or the largest sample of the neighbourhood, over every channel of an
/// interleaved plane. Samples that fall outside the image are left out, as the constant border of
/// OpenCV never wins a comparison.
fn extremum(src: &[f32], dst: &mut [f32], width: usize, height: usize, channels: usize, offs: &[(i64, i64)], smallest: bool) {
    // Each output row only reads the source: the rows run on every core (OpenCV splits the
    // filter over its threads the same way), and a minimum or a maximum does not depend on the
    // order it is taken in.
    use rayon::prelude::*;
    let row_len = width * channels;
    if row_len == 0 {
        return;
    }
    // one offset at a time over a stretch of the row that stays in the nearest memory: the samples
    // side by side are compared together
    const STRETCH: usize = 4096;
    let start = if smallest { f32::INFINITY } else { f32::NEG_INFINITY };
    dst.par_chunks_mut(row_len).enumerate().take(height).for_each(|(y, row)| {
        crate::parx::simd(|| {
            for (block, out) in row.chunks_mut(STRETCH).enumerate() {
                out.fill(start);
                let first = block * STRETCH;
                for (dx, dy) in offs {
                    let sy = y as i64 + *dy;
                    if sy < 0 || sy >= height as i64 {
                        continue;
                    }
                    let line = &src[sy as usize * row_len..][..row_len];
                    // the samples of the stretch whose neighbour is inside the frame
                    let by = *dx * channels as i64;
                    let from = (-by).max(first as i64);
                    let to = (row_len as i64 - by).min((first + out.len()).min(row_len) as i64);
                    if from >= to {
                        continue;
                    }
                    let near = &line[(from + by) as usize..(to + by) as usize];
                    let out = &mut out[from as usize - first..to as usize - first];
                    if smallest {
                        out.iter_mut().zip(near).for_each(|(v, s)| *v = if *s < *v { *s } else { *v });
                    } else {
                        out.iter_mut().zip(near).for_each(|(v, s)| *v = if *s > *v { *s } else { *v });
                    }
                }
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
pub fn morph_32f(
    src: &[f32],
    dst: &mut [f32],
    width: usize,
    height: usize,
    channels: usize,
    ksize: usize,
    iterations: usize,
    smallest: bool,
) {
    let k = odd(ksize);
    let offs = neighbourhood(&structuring_element_ellipse(k), k);
    let mut cur = src.to_vec();
    let mut next = vec![0.0_f32; src.len()];
    for _ in 0..iterations.max(1) {
        extremum(&cur, &mut next, width, height, channels, &offs, smallest);
        std::mem::swap(&mut cur, &mut next);
    }
    dst.copy_from_slice(&cur);
}

/// `cv::morphologyEx`: the two primitives and the five operations built on them. Opening is an
/// erosion then a dilation, closing the other way round, the gradient the difference between the
/// two, the top hat what the opening took away and the black hat what the closing added.
#[allow(clippy::too_many_arguments)]
pub fn morphology_ex_32f(
    src: &[f32],
    dst: &mut [f32],
    width: usize,
    height: usize,
    channels: usize,
    op: u8,
    ksize: usize,
    iterations: usize,
) {
    let n = width * height * channels;
    match op {
        0 => morph_32f(src, dst, width, height, channels, ksize, iterations, true),
        1 => morph_32f(src, dst, width, height, channels, ksize, iterations, false),
        2 | 5 => {
            let mut open = vec![0.0_f32; n];
            morph_32f(src, &mut open, width, height, channels, ksize, iterations, true);
            morph_32f(&open, dst, width, height, channels, ksize, iterations, false);
            if op == 5 {
                crate::parx::each_mut_zip(&mut (dst)[..], src, |d, s| {
                    *d = s - *d;
                });
            }
        }
        3 | 6 => {
            let mut close = vec![0.0_f32; n];
            morph_32f(src, &mut close, width, height, channels, ksize, iterations, false);
            morph_32f(&close, dst, width, height, channels, ksize, iterations, true);
            if op == 6 {
                crate::parx::each_mut_zip(&mut (dst)[..], src, |d, s| {
                    *d -= s;
                });
            }
        }
        4 => {
            let (mut lo, mut hi) = (vec![0.0_f32; n], vec![0.0_f32; n]);
            morph_32f(src, &mut lo, width, height, channels, ksize, iterations, true);
            morph_32f(src, &mut hi, width, height, channels, ksize, iterations, false);
            for (d, (a, b)) in dst.iter_mut().zip(lo.iter().zip(&hi)) {
                *d = b - a;
            }
        }
        _ => dst.copy_from_slice(src),
    }
}

#[cfg(test)]
mod tests {
    use super::{morphology_ex_32f, structuring_element_ellipse};

    fn show(k: usize) -> String {
        structuring_element_ellipse(k)
            .chunks(k | 1)
            .map(|r| r.iter().map(|v| if *v != 0 { '#' } else { '.' }).collect::<String>())
            .collect::<Vec<_>>()
            .join("/")
    }

    #[test]
    fn the_rows_give_the_extremes_of_the_window() {
        let (w, h, c) = (1500, 9, 3);
        let mut src: Vec<f32> = (0..w * h * c).map(|i| (i * 7919 % 10_007) as f32).collect();
        src[5000] = f32::NAN;
        for k in [3, 7, 21] {
            let offs = super::neighbourhood(&structuring_element_ellipse(k), k);
            for smallest in [true, false] {
                let mut got = vec![0.0; src.len()];
                super::extremum(&src, &mut got, w, h, c, &offs, smallest);
                for (i, got) in got.iter().enumerate() {
                    let (x, y) = ((i / c % w) as i64, (i / c / w) as i64);
                    let near = offs.iter().map(|(dx, dy)| (x + dx, y + dy));
                    let inside = near.filter(|(x, y)| (0..w as i64).contains(x) && (0..h as i64).contains(y));
                    let values = inside.map(|(x, y)| src[(y as usize * w + x as usize) * c + i % c]);
                    let want = if smallest { values.fold(f32::INFINITY, f32::min) } else { values.fold(f32::NEG_INFINITY, f32::max) };
                    assert_eq!(*got, want, "{k} {i}");
                }
            }
        }
    }

    #[test]
    fn the_ellipse_of_three_is_a_plus() {
        assert_eq!(show(3), ".#./###/.#.");
        assert_eq!(show(1), "#");
        assert_eq!(show(5), "..#../#####/#####/#####/..#..");
    }

    #[test]
    fn an_even_size_becomes_the_odd_one_above_it() {
        assert_eq!(structuring_element_ellipse(4), structuring_element_ellipse(5));
        assert_eq!(structuring_element_ellipse(6), structuring_element_ellipse(7));
    }

    #[test]
    fn a_constant_image_is_its_own_opening_and_closing() {
        let src = vec![0.4_f32; 24 * 16 * 3];
        let mut dst = vec![0.0_f32; src.len()];
        for op in 0..7_u8 {
            morphology_ex_32f(&src, &mut dst, 24, 16, 3, op, 5, 2);
            let want = if op == 4 || op == 5 || op == 6 { 0.0 } else { 0.4 };
            for (i, v) in dst.iter().enumerate() {
                assert!((v - want).abs() < 1e-6, "op {op} sample {i}: {v}");
            }
        }
    }

    /// The darkest sample of the image survives every erosion of it, and the brightest every
    /// dilation, however many times the filter is applied.
    #[test]
    fn an_erosion_keeps_the_darkest_sample() {
        let (w, h) = (20, 12);
        let mut src = vec![0.5_f32; w * h];
        src[0] = 0.1;
        src[w * h - 1] = 0.9;
        let mut dst = vec![0.0_f32; w * h];
        morphology_ex_32f(&src, &mut dst, w, h, 1, 0, 5, 3);
        assert_eq!(dst[0], 0.1);
        morphology_ex_32f(&src, &mut dst, w, h, 1, 1, 5, 3);
        assert_eq!(dst[w * h - 1], 0.9);
    }
}
