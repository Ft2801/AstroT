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
// This file is derived from or incorporates code from OpenCV
// (https://github.com/opencv/opencv, modules/imgproc/src/distransform.cpp),
// licensed under the Apache License 2.0. Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

//! `cv::distanceTransform(src, dst, DIST_L2, DIST_MASK_PRECISE)` (`trueDistTrans`): the exact
//! euclidean distance of every non-zero pixel to the nearest zero pixel, with the same integer
//! and single precision steps as OpenCV, so that the distances agree bit for bit.

const PRECISE_DIST_MAX: usize = 1 << 16;

/// The distance of each pixel where `nonzero` holds to the nearest pixel where it does not
/// (zero on those), row-major, `width` x `height`.
pub fn distance_transform_l2_precise(nonzero: &[bool], width: usize, height: usize) -> Vec<f32> {
    let (m, n) = (height, width);
    let mut dst = vec![0_f32; m * n];
    if m == 0 || n == 0 {
        return dst;
    }
    // Stage 1: the 1-D distance down each column, squared through the table.
    let col_sqr = |i: usize| -> u32 { if i < m && i < PRECISE_DIST_MAX { (i * i) as u32 } else { u32::MAX } };
    let mut dst_t = vec![0_f32; n * m];
    let run_col = |x: usize, col_out: &mut [f32], d: &mut [usize]| {
        let mut dist = m - 1;
        for j in (0..m).rev() {
            dist = if nonzero[j * n + x] { dist + 1 } else { 0 };
            d[j] = dist;
        }
        let mut dist = m - 1;
        for j in 0..m {
            dist = (dist + 1).min(d[j]);
            d[j] = dist;
            col_out[j] = col_sqr(dist) as f32;
        }
    };
    if m * n < crate::parx::MIN_LEN {
        let mut d = vec![0_usize; m];
        for (x, col_out) in dst_t.chunks_exact_mut(m).enumerate() {
            run_col(x, col_out, &mut d);
        }
    } else {
        use rayon::prelude::*;
        dst_t.par_chunks_exact_mut(m).enumerate().for_each_init(|| vec![0_usize; m], |d, (x, col_out)| run_col(x, col_out, d));
    }
    crate::parx::chunks_mut_enum(&mut dst, n, |y, row| {
        for (x, slot) in row.iter_mut().enumerate() {
            *slot = dst_t[x * m + y];
        }
    });
    // Stage 2: the lower envelope of the parabolas along each row.
    let row_sqr = |i: usize| -> u32 { if i < PRECISE_DIST_MAX { (i * i) as u32 } else { u32::MAX } };
    let inv_tab: Vec<f32> = (0..n).map(|i| if i == 0 { 0.0 } else { (0.5 / i as f64) as f32 }).collect();
    let inf = 1e15_f32;
    let run_row = |row: &mut [f32], f: &mut [f32], z: &mut [f32], v: &mut [usize]| {
        v[0] = 0;
        z[0] = -inf;
        z[1] = inf;
        f[0] = row[0];
        let mut k = 0_usize;
        for q in 1..n {
            let fq = row[q];
            f[q] = fq;
            loop {
                let p = v[k];
                let s = if q < PRECISE_DIST_MAX {
                    (fq - row[p] + row_sqr(q).wrapping_sub(row_sqr(p)) as f32) * inv_tab[q - p]
                } else {
                    (fq - row[p] + (q + p) as f32 * (q - p) as f32) * inv_tab[q - p]
                };
                if s > z[k] {
                    k += 1;
                    v[k] = q;
                    z[k] = s;
                    z[k + 1] = inf;
                    break;
                }
                k -= 1;
            }
        }
        let mut k = 0_usize;
        for q in 0..n {
            while z[k + 1] < q as f32 {
                k += 1;
            }
            let p = v[k];
            row[q] = (row_sqr(q.abs_diff(p)) as f32 + f[p]).sqrt();
        }
    };
    if m * n < crate::parx::MIN_LEN {
        let (mut f, mut z, mut v) = (vec![0_f32; n], vec![0_f32; n + 1], vec![0_usize; n + 1]);
        for row in dst.chunks_exact_mut(n) {
            run_row(row, &mut f, &mut z, &mut v);
        }
    } else {
        use rayon::prelude::*;
        dst.par_chunks_exact_mut(n).for_each_init(
            || (vec![0_f32; n], vec![0_f32; n + 1], vec![0_usize; n + 1]),
            |(f, z, v), row| {
                crate::parx::simd(|| run_row(row, f, z, v));
            },
        );
    }
    dst
}
