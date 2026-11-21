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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

use rayon::prelude::*;

fn factors(sigma: f64) -> (f64, f64, f64, f64, [[f64; 3]; 3]) {
    let q = if sigma < 2.5 { 3.97156 - 4.14554 * (1.0 - 0.26891 * sigma).sqrt() } else { 0.98711 * sigma - 0.96330 };
    let b0 = 1.57825 + 2.44413 * q + 1.4281 * q * q + 0.422205 * q * q * q;
    let mut b1 = 2.44413 * q + 2.85619 * q * q + 1.26661 * q * q * q;
    let mut b2 = -1.4281 * q * q - 1.26661 * q * q * q;
    let mut b3 = 0.422205 * q * q * q;
    let bb = 1.0 - (b1 + b2 + b3) / b0;
    b1 /= b0;
    b2 /= b0;
    b3 /= b0;
    let mut m = [[0.0f64; 3]; 3];
    m[0][0] = -b3 * b1 + 1.0 - b3 * b3 - b2;
    m[0][1] = (b3 + b1) * (b2 + b3 * b1);
    m[0][2] = b3 * (b1 + b3 * b2);
    m[1][0] = b1 + b3 * b2;
    m[1][1] = -(b2 - 1.0) * (b2 + b3 * b1);
    m[1][2] = -(b3 * b1 + b3 * b3 + b2 - 1.0) * b3;
    m[2][0] = b3 * b1 + b2 + b1 * b1 - b2 * b2;
    m[2][1] = b1 * b2 + b3 * b2 * b2 - b1 * b3 * b3 - b3 * b3 * b3 - b3 * b2 + b3;
    m[2][2] = b3 * (b1 + b3 * b2);
    for row in m.iter_mut() {
        crate::parx::each_mut(&mut (row)[..], |v| {
            *v *= 1.0 + b2 + (b1 - b3) * b3;
            *v /= (1.0 + b1 - b2 + b3) * (1.0 - b1 - b2 - b3);
        });
    }
    (b1, b2, b3, bb, m)
}

/// One lane of the SSE kernels: filter the sequence `src` (length `n`) in single precision.
#[cfg(test)]
fn lane_f32(src: &[f32], out: &mut [f32], c: &Coeffs) {
    let n = src.len();
    let (b, b1, b2, b3) = (c.bf, c.b1f, c.b2f, c.b3f);
    let tv0 = src[0];
    let mut tm3 = tv0 * (((b + b1) + b2) + b3);
    out[0] = tm3;
    let mut tm2 = src[1] * b + tm3 * b1 + tv0 * (b2 + b3);
    out[1] = tm2;
    let mut r = src[2] * b + tm2 * b1 + tm3 * b2 + tv0 * b3;
    out[2] = r;
    for j in 3..n {
        let t = r;
        r = src[j] * b + t * b1 + tm2 * b2 + tm3 * b3;
        out[j] = r;
        tm3 = tm2;
        tm2 = t;
    }
    let tv = src[n - 1];
    let m = &c.mf;
    let temp2wp1 = tv + m[2][0] * (r - tv) + m[2][1] * (tm2 - tv) + m[2][2] * (tm3 - tv);
    let temp2w = tv + m[1][0] * (r - tv) + m[1][1] * (tm2 - tv) + m[1][2] * (tm3 - tv);
    r = tv + m[0][0] * (r - tv) + m[0][1] * (tm2 - tv) + m[0][2] * (tm3 - tv);
    out[n - 1] = r;
    tm2 = b * tm2 + b1 * r + b2 * temp2w + b3 * temp2wp1;
    out[n - 2] = tm2;
    tm3 = b * tm3 + b1 * tm2 + b2 * r + b3 * temp2w;
    out[n - 3] = tm3;
    std::mem::swap(&mut r, &mut tm3);
    for j in (0..n.saturating_sub(3)).rev() {
        let t = r;
        r = out[j] * b + t * b1 + tm2 * b2 + tm3 * b3;
        out[j] = r;
        tm3 = tm2;
        tm2 = t;
    }
}

/// The scalar border code of the SSE kernels: double arithmetic, float storage.
/// The rows or columns filtered side by side by [`gaussian_blur`].
const LANES: usize = 16;

/// [`lane_f32`] in place on `LANES` sequences at once (`buf[j][l]` is sample `j` of sequence
/// `l`): every lane performs the very operations of the single sequence, in the same order.
fn lanes_f32(buf: &mut [[f32; LANES]], c: &Coeffs) {
    let n = buf.len();
    let (b, b1, b2, b3) = (c.bf, c.b1f, c.b2f, c.b3f);
    let tv0 = buf[0];
    let tvn = buf[n - 1];
    let (mut tm3, mut tm2, mut r) = ([0f32; LANES], [0f32; LANES], [0f32; LANES]);
    for l in 0..LANES {
        tm3[l] = tv0[l] * (((b + b1) + b2) + b3);
    }
    buf[0] = tm3;
    for l in 0..LANES {
        tm2[l] = buf[1][l] * b + tm3[l] * b1 + tv0[l] * (b2 + b3);
    }
    buf[1] = tm2;
    for l in 0..LANES {
        r[l] = buf[2][l] * b + tm2[l] * b1 + tm3[l] * b2 + tv0[l] * b3;
    }
    buf[2] = r;
    for slot in buf.iter_mut().take(n).skip(3) {
        let t = r;
        let s = *slot;
        for l in 0..LANES {
            r[l] = s[l] * b + t[l] * b1 + tm2[l] * b2 + tm3[l] * b3;
        }
        *slot = r;
        tm3 = tm2;
        tm2 = t;
    }
    let m = &c.mf;
    let (mut temp2wp1, mut temp2w) = ([0f32; LANES], [0f32; LANES]);
    for l in 0..LANES {
        let tv = tvn[l];
        temp2wp1[l] = tv + m[2][0] * (r[l] - tv) + m[2][1] * (tm2[l] - tv) + m[2][2] * (tm3[l] - tv);
        temp2w[l] = tv + m[1][0] * (r[l] - tv) + m[1][1] * (tm2[l] - tv) + m[1][2] * (tm3[l] - tv);
        r[l] = tv + m[0][0] * (r[l] - tv) + m[0][1] * (tm2[l] - tv) + m[0][2] * (tm3[l] - tv);
    }
    buf[n - 1] = r;
    for l in 0..LANES {
        tm2[l] = b * tm2[l] + b1 * r[l] + b2 * temp2w[l] + b3 * temp2wp1[l];
    }
    buf[n - 2] = tm2;
    for l in 0..LANES {
        tm3[l] = b * tm3[l] + b1 * tm2[l] + b2 * r[l] + b3 * temp2w[l];
    }
    buf[n - 3] = tm3;
    std::mem::swap(&mut r, &mut tm3);
    for j in (0..n.saturating_sub(3)).rev() {
        let t = r;
        let s = buf[j];
        for l in 0..LANES {
            r[l] = s[l] * b + t[l] * b1 + tm2[l] * b2 + tm3[l] * b3;
        }
        buf[j] = r;
        tm3 = tm2;
        tm2 = t;
    }
}

fn lane_scalar(src: &[f32], tmp: &mut [f32], c: &Coeffs) {
    let n = src.len();
    let (b, b1, b2, b3) = (c.b, c.b1, c.b2, c.b3);
    let s = |j: usize| f64::from(src[j]);
    tmp[0] = (s(0) * (b + b1 + b2 + b3)) as f32;
    tmp[1] = (b * s(1) + b1 * f64::from(tmp[0]) + s(0) * (b2 + b3)) as f32;
    tmp[2] = (b * s(2) + b1 * f64::from(tmp[1]) + b2 * f64::from(tmp[0]) + b3 * s(0)) as f32;
    for j in 3..n {
        tmp[j] = (b * s(j) + b1 * f64::from(tmp[j - 1]) + b2 * f64::from(tmp[j - 2]) + b3 * f64::from(tmp[j - 3])) as f32;
    }
    let last = src[n - 1];
    let d1 = f64::from(tmp[n - 1] - last);
    let d2 = f64::from(tmp[n - 2] - last);
    let d3 = f64::from(tmp[n - 3] - last);
    let m = &c.m;
    let l = f64::from(last);
    let t_wm1 = (l + m[0][0] * d1 + m[0][1] * d2 + m[0][2] * d3) as f32;
    let t_w = (l + m[1][0] * d1 + m[1][1] * d2 + m[1][2] * d3) as f32;
    let t_wp1 = (l + m[2][0] * d1 + m[2][1] * d2 + m[2][2] * d3) as f32;
    tmp[n - 1] = t_wm1;
    tmp[n - 2] = (b * f64::from(tmp[n - 2]) + b1 * f64::from(tmp[n - 1]) + b2 * f64::from(t_w) + b3 * f64::from(t_wp1)) as f32;
    tmp[n - 3] = (b * f64::from(tmp[n - 3]) + b1 * f64::from(tmp[n - 2]) + b2 * f64::from(tmp[n - 1]) + b3 * f64::from(t_w)) as f32;
    for j in (0..n.saturating_sub(3)).rev() {
        tmp[j] = (b * f64::from(tmp[j]) + b1 * f64::from(tmp[j + 1]) + b2 * f64::from(tmp[j + 2]) + b3 * f64::from(tmp[j + 3])) as f32;
    }
}

struct Coeffs {
    b: f64,
    b1: f64,
    b2: f64,
    b3: f64,
    m: [[f64; 3]; 3],
    bf: f32,
    b1f: f32,
    b2f: f32,
    b3f: f32,
    mf: [[f32; 3]; 3],
}

impl Coeffs {
    fn new(sigma: f32) -> Self {
        let (b1, b2, b3, b, m) = factors(f64::from(sigma));
        let mut mf = [[0.0f32; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                mf[i][j] = m[i][j] as f32;
            }
        }
        Self { b, b1, b2, b3, m, bf: b as f32, b1f: b1 as f32, b2f: b2 as f32, b3f: b3 as f32, mf }
    }
}

/// `gaussianBlurC(src, src, W, H, sigma, threads)` in place on a `w` x `h` float plane (rows in
/// the engine memory order). Only the recursive range used by the engine's callers is implemented
/// (`0.6 <= sigma < 25`); other sigmas leave the data untouched and return `false`.
pub fn gaussian_blur(data: &mut [f32], w: usize, h: usize, sigma: f64) -> bool {
    if !(0.6..25.0).contains(&sigma) || w < 4 || h < 4 || data.len() < w * h {
        return false;
    }
    let c = Coeffs::new(sigma as f32);
    // gaussHorizontalSse(src, dst = src) and gaussVerticalSse(dst, dst): every row, then every
    // column, is filtered on its own; [`lanes_f32`] runs `LANES` of them side by side, as the
    // reference's vector registers do, with the operations of [`lane_f32`] in each lane.
    // `for (i = 0; i < H - 3; i += 4)` covers H - H % 4 rows and the columns below W - W % 8; the
    // rest is filtered by the scalar code.
    let vec_rows = h - h % 4;
    let vec_cols = w - w % 8;
    data[..w * h].par_chunks_mut(LANES * w).enumerate().for_each_init(
        || (vec![[0.0f32; LANES]; w], vec![0.0f32; w], vec![0.0f32; w]),
        |(buf, src, row_out), (g, rows)| {
            let r0 = g * LANES;
            let n = rows.len() / w;
            let lanes = n.min(vec_rows.saturating_sub(r0));
            if lanes > 0 {
                for x in 0..w {
                    for l in 0..lanes {
                        buf[x][l] = rows[l * w + x];
                    }
                }
                lanes_f32(buf, &c);
                for x in 0..w {
                    for l in 0..lanes {
                        rows[l * w + x] = buf[x][l];
                    }
                }
            }
            for l in lanes..n {
                src.copy_from_slice(&rows[l * w..(l + 1) * w]);
                lane_scalar(src, row_out, &c);
                rows[l * w..(l + 1) * w].copy_from_slice(row_out);
            }
        },
    );
    let nblocks = w.div_ceil(LANES);
    let shared: &[f32] = data;
    let blocks: Vec<Vec<[f32; LANES]>> = (0..nblocks)
        .into_par_iter()
        .map(|bi| {
            crate::parx::simd(|| {
                let x0 = bi * LANES;
                let n = LANES.min(w - x0);
                let mut buf = vec![[0.0f32; LANES]; h];
                for (y, lane) in buf.iter_mut().enumerate() {
                    lane[..n].copy_from_slice(&shared[y * w + x0..y * w + x0 + n]);
                }
                let lanes = n.min(vec_cols.saturating_sub(x0));
                let scalar: Vec<(usize, Vec<f32>)> = (lanes..n)
                    .map(|k| {
                        let col: Vec<f32> = buf.iter().map(|l| l[k]).collect();
                        let mut out = vec![0.0f32; h];
                        lane_scalar(&col, &mut out, &c);
                        (k, out)
                    })
                    .collect();
                if lanes > 0 {
                    lanes_f32(&mut buf, &c);
                }
                for (k, out) in scalar {
                    for (lane, v) in buf.iter_mut().zip(out) {
                        lane[k] = v;
                    }
                }
                buf
            })
        })
        .collect();
    crate::parx::chunks_mut_enum(&mut data[..w * h], w, |y, row| {
        for (bi, block) in blocks.iter().enumerate() {
            let x0 = bi * LANES;
            let n = LANES.min(w - x0);
            row[x0..x0 + n].copy_from_slice(&block[y][..n]);
        }
    });
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn blur_preserves_a_constant_plane_and_spreads_an_impulse() {
        let (w, h) = (21, 19);
        let mut flat = vec![0.25f32; w * h];
        assert!(gaussian_blur(&mut flat, w, h, 2.0));
        for v in &flat {
            assert!((v - 0.25).abs() < 1e-5, "{v}");
        }
        let mut imp = vec![0.0f32; w * h];
        imp[10 * w + 10] = 1.0;
        assert!(gaussian_blur(&mut imp, w, h, 2.0));
        let sum: f32 = imp.iter().sum();
        assert!((sum - 1.0).abs() < 1e-3, "{sum}");
        assert!(imp[10 * w + 10] > imp[10 * w + 12] && imp[10 * w + 12] > imp[10 * w + 14]);
        assert!((imp[10 * w + 8] - imp[10 * w + 12]).abs() < 1e-3);
    }

    #[test]
    fn the_lanes_filter_exactly_as_one_sequence() {
        let c = Coeffs::new(2.0);
        let n = 37;
        let mut buf = vec![[0.0f32; LANES]; n];
        let mut seqs = vec![vec![0.0f32; n]; LANES];
        for (l, seq) in seqs.iter_mut().enumerate() {
            for (j, v) in seq.iter_mut().enumerate() {
                *v = (((j * 7919 + l * 104729) % 1009) as f32 / 1009.0).powi(3);
                buf[j][l] = *v;
            }
        }
        lanes_f32(&mut buf, &c);
        for (l, seq) in seqs.iter().enumerate() {
            let mut out = vec![0.0f32; n];
            lane_f32(seq, &mut out, &c);
            for j in 0..n {
                assert_eq!(out[j].to_bits(), buf[j][l].to_bits(), "lane {l} sample {j}");
            }
        }
    }

    #[test]
    fn row_split_matches_the_sse_loop_bounds() {
        // `for (i = 0; i < H - 3; i += 4)` then scalar rows from `H - H % 4`.
        for h in 4usize..40 {
            let mut covered = 0;
            let mut i = 0;
            while (i as i64) < h as i64 - 3 {
                covered = i + 4;
                i += 4;
            }
            assert_eq!(covered, h - h % 4, "h = {h}");
        }
    }
}
