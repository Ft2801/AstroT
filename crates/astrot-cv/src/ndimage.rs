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
// This file reproduces the behaviour of SciPy (hosted at
// https://github.com/scipy/scipy), which is licensed under BSD-3-Clause.
// Original copyright (C) 2001-2002 Enthought, Inc., 2003-2025 SciPy Developers.
// -----------------------------------------------------------------------------

//! `scipy.ndimage` filters as SciPy computes them on float32 planes: the line is copied to a
//! double buffer, the weights are doubles, the result of each pass is stored in single precision.

use crate::parx::taps;

/// The index of sample `i` of a line of `n` samples extended with SciPy's `reflect` mode
/// (`d c b a | a b c d | d c b a`).
pub fn reflect_index(i: i64, n: usize) -> usize {
    let n = n as i64;
    if n == 1 {
        return 0;
    }
    let period = 2 * n;
    let m = i.rem_euclid(period);
    (if m >= n { period - 1 - m } else { m }) as usize
}

/// `_gaussian_kernel1d(sigma, 0, radius)`: `exp(-0.5 / sigma^2 * x^2)` over the integer taps,
/// divided by its NumPy sum.
pub fn gaussian_kernel1d(sigma: f64, radius: usize) -> Vec<f64> {
    let sigma2 = sigma * sigma;
    let phi: Vec<f64> = (0..=2 * radius)
        .map(|i| {
            let x = i as i64 - radius as i64;
            (-0.5 / sigma2 * (x * x) as f64).exp()
        })
        .collect();
    let sum = 0.0 + crate::fops::pairwise_sum64(&phi);
    phi.iter().map(|v| v / sum).collect()
}

/// `correlate1d(input, weights, axis, mode='reflect')` of a float32 plane, `axis` 0 along the
/// columns, 1 along the rows. A symmetric kernel adds the two mirrored samples before it
/// multiplies, from the outer taps inwards, as `NI_Correlate1D` does.
pub fn correlate1d_reflect(src: &[f32], w: usize, h: usize, weights: &[f64], axis: usize) -> Vec<f32> {
    let size1 = weights.len() / 2;
    let size2 = weights.len() - size1 - 1;
    let symmetric = size1 == size2 && (1..=size1).all(|k| weights[size1 - k] == weights[size1 + k]);
    let mut out = vec![0f32; w * h];
    let d = f64::from;
    // The taps of the output samples from `x` on, `at(j)` being where the tap `j` starts to read.
    let sums = |src: &[f32], out: &mut [f32], at: &dyn Fn(usize) -> usize, list: &mut Taps| {
        if symmetric {
            let centre = weights[size1];
            list.pairs.clear();
            list.pairs.extend((1..=size1).rev().map(|k| (weights[size1 - k], at(size1 - k), at(size1 + k))));
            taps::pairs(src, out, at(size1), &list.pairs, |v| d(v) * centre, |t, wk, a, b| t + (d(a) + d(b)) * wk, |t| t as f32);
        } else {
            list.single.clear();
            list.single.extend(weights.iter().enumerate().skip(1).map(|(k, &wk)| (wk, at(k))));
            taps::sums(src, out, at(0), &list.single, |v| 0.0 + d(v) * weights[0], |t, wk, v| t + d(v) * wk, |t| t as f32);
        }
    };
    if axis == 0 {
        taps::strips(&mut out, w, weights.len(), 4, Taps::default, |y, x0, part, list| {
            sums(src, part, &|j| reflect_index(y as i64 + j as i64 - size1 as i64, h) * w + x0, list);
        });
    } else {
        crate::parx::chunks_mut_enum_init(&mut out, w, Taps::default, |y, row, list| {
            let mut line = std::mem::take(&mut list.line);
            taps::extend(&mut line, &src[y * w..(y + 1) * w], size1.max(size2), |i| reflect_index(i, w), |v| v);
            sums(&line, row, &|j| j + size1.max(size2) - size1, list);
            list.line = line;
        });
    }
    out
}

/// What a thread keeps between the rows of [`correlate1d_reflect`].
#[derive(Default)]
struct Taps {
    line: Vec<f32>,
    single: Vec<(f64, usize)>,
    pairs: Vec<(f64, usize, usize)>,
}

/// `scipy.ndimage.gaussian_filter(plane, sigma, mode='reflect', truncate=4.0)` of a float32
/// plane: axis 0, then axis 1.
pub fn gaussian_filter(src: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    let radius = (4.0 * sigma + 0.5) as usize;
    let mut k = gaussian_kernel1d(sigma, radius);
    k.reverse();
    let tmp = correlate1d_reflect(src, w, h, &k, 0);
    correlate1d_reflect(&tmp, w, h, &k, 1)
}

/// `scipy.ndimage.median_filter(plane, size=size, mode='reflect')` with a square window: the
/// middle sample of the `size x size` window, the samples past the edges reflected.
pub fn median_filter(src: &[f32], w: usize, h: usize, size: usize) -> Vec<f32> {
    let size = size.max(1);
    let half = (size / 2) as i64;
    let rank = size * size / 2;
    let xs: Vec<Vec<usize>> = (0..w).map(|x| (0..size as i64).map(|k| reflect_index(x as i64 - half + k, w)).collect()).collect();
    let mut out = vec![0f32; w * h];
    crate::parx::chunks_mut_enum_init(
        &mut out[..],
        w,
        || (Vec::with_capacity(size), Vec::with_capacity(size * size)),
        |y, row, (ys, win)| {
            ys.clear();
            ys.extend((0..size as i64).map(|k| reflect_index(y as i64 - half + k, h)));
            for (x, o) in row.iter_mut().enumerate() {
                win.clear();
                for &yy in ys.iter() {
                    for &xx in &xs[x] {
                        win.push(src[yy * w + xx]);
                    }
                }
                let (_, m, _) = win.select_nth_unstable_by(rank, f32::total_cmp);
                *o = *m;
            }
        },
    );
    out
}
