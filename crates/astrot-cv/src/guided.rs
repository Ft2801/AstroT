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
    let run_row = |line: &mut Vec<f64>, (y, out): (usize, &mut [f64])| {
        crate::parx::simd(|| {
            let base = y * width;
            for (i, slot) in line[..pad].iter_mut().enumerate() {
                *slot = f64::from(src[base + border(i as i64 - anchor as i64, width)]);
            }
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
    };
    if n < crate::parx::MIN_LEN {
        let mut line = vec![0.0_f64; pad];
        for item in rows.chunks_mut(width).enumerate() {
            run_row(&mut line, item);
        }
    } else {
        use rayon::prelude::*;
        rows.par_chunks_mut(width).enumerate().for_each_init(|| vec![0.0_f64; pad], run_row);
    }
    let row_at = |j: usize| border(j as i64 - anchor as i64, height) * width;
    crate::parx::taps::columns(&mut dst[..n], width, |x0, out| {
        let wide = out.first().map_or(0, |r| r.len());
        let mut sum = vec![0.0_f64; wide];
        for j in 0..ksize - 1 {
            add_row(&mut sum, &rows[row_at(j) + x0..][..wide]);
        }
        for (y, out) in out.iter_mut().enumerate() {
            crate::smooth::slide_row(&mut sum, &rows[row_at(y + ksize - 1) + x0..][..wide], &rows[row_at(y) + x0..][..wide], out, scale);
        }
    });
}

#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn add_row(sum: &mut [f64], row: &[f64]) {
    for (s, v) in sum.iter_mut().zip(row) {
        *s += v;
    }
}

/// `guidedFilter(guide, image, r, eps)` on `CV_32F` planes, one or three of each, the result in the
/// order of the image's: `epf -guided`. A single plane follows its guide; three take the colour guide
/// of the paper, whose local model inverts the 3x3 covariance matrix of its planes. `r` is the radius
/// of the paper, so the box filters run with a kernel of `2 * r + 1` samples. Without a guide the
/// image is its own.
///
/// The filter needs some thirty planes for every one of the image: it is worked out a tile at a time,
/// each one with the samples its windows reach, so that they never leave the cache of a core.
pub fn guided_filter(image: &[&[f32]], guide: Option<&[&[f32]]>, width: usize, height: usize, r: i64, eps: f64) -> Vec<Vec<f32>> {
    let mut out: Vec<Vec<f32>> = image.iter().map(|p| vec![0.0_f32; p.len()]).collect();
    if width == 0 || height == 0 {
        return out;
    }
    // a window wider than the image repeats its edges
    let r = r.max(0) as usize;
    let side = (4 * r).clamp(64, 512);
    let mut bands: Vec<(usize, Vec<&mut [f32]>)> = (0..height.div_ceil(side)).map(|k| (k * side, Vec::new())).collect();
    for plane in &mut out {
        for ((_, band), rows) in bands.iter_mut().zip(plane.chunks_mut(side * width)) {
            band.push(rows);
        }
    }
    crate::parx::each_task(&mut bands, |(y, band)| {
        let mut means = Means { r, width, height, line: Vec::new(), rows: Vec::new(), sum: Vec::new() };
        let wide = 4 * side;
        for x in (0..width).step_by(wide) {
            let tile = Part { x, y: *y, w: wide.min(width - x), h: side.min(height - *y) };
            crate::parx::simd(|| match (image, &mut band[..]) {
                ([p], [out]) => means.grey(p, guide.map_or(*p, |g| g[0]), out, tile, eps),
                ([a, b, c], [x, y, z]) => {
                    let own = [*a, *b, *c];
                    let guide = guide.map(|g| [g[0], g[1], g[2]]);
                    means.colour(own, guide, [x, y, z], tile, eps);
                }
                _ => debug_assert!(false, "one plane or three"),
            });
        }
    });
    out
}

/// A part of the image.
#[derive(Clone, Copy)]
struct Part {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

impl Part {
    /// The samples of `plane` in this part.
    #[inline(always)]
    fn of(self, plane: &[f32], width: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.w * self.h);
        for y in self.y..self.y + self.h {
            out.extend_from_slice(&plane[y * width + self.x..][..self.w]);
        }
        out
    }
}

/// The means of the windows of a tile.
struct Means {
    r: usize,
    width: usize,
    height: usize,
    line: Vec<f64>,
    rows: Vec<f64>,
    sum: Vec<f64>,
}

impl Means {
    /// The part the windows around the samples of `to` take theirs from.
    fn around(&self, to: Part) -> Part {
        let (x, y) = (to.x.saturating_sub(self.r), to.y.saturating_sub(self.r));
        Part { x, y, w: (to.x + to.w + self.r).min(self.width) - x, h: (to.y + to.h + self.r).min(self.height) - y }
    }

    /// `boxFilter(src, (2 r + 1, 2 r + 1), BORDER_REPLICATE)` of `CV_32F` samples, the sums in double:
    /// the windows around the samples of `to`, from those of the part `from`.
    #[inline(always)]
    fn of(&mut self, src: &[f32], from: Part, to: Part) -> Vec<f32> {
        let (r, k) = (self.r, 2 * self.r + 1);
        let scale = 1.0 / ((k * k) as f64);
        self.rows.resize(from.h * to.w, 0.0);
        for (row, out) in src.chunks_exact(from.w).zip(self.rows.chunks_exact_mut(to.w)) {
            // the samples outside the image repeat the nearest one
            let before = r.saturating_sub(to.x - from.x);
            self.line.clear();
            self.line.resize(before, f64::from(row[0]));
            self.line.extend(row.iter().map(|&v| f64::from(v)));
            self.line.resize(to.w + 2 * r, f64::from(row[from.w - 1]));
            let line = &self.line[..];
            if k <= 9 {
                out.copy_from_slice(&line[..to.w]);
                for j in 1..k {
                    out.iter_mut().zip(&line[j..]).for_each(|(o, v)| *o += v);
                }
            } else {
                let mut s = line[..k].iter().sum::<f64>();
                out[0] = s;
                for ((o, enters), leaves) in out[1..].iter_mut().zip(&line[k..]).zip(line) {
                    s += enters - leaves;
                    *o = s;
                }
            }
        }
        let row = |y: usize| &self.rows[(y.clamp(r, self.height - 1 + r) - r - from.y) * to.w..][..to.w];
        self.sum.clear();
        self.sum.resize(to.w, 0.0);
        for j in 0..k - 1 {
            self.sum.iter_mut().zip(row(to.y + j)).for_each(|(s, v)| *s += v);
        }
        let mut out = vec![0.0_f32; to.w * to.h];
        for (y, out) in out.chunks_exact_mut(to.w).enumerate() {
            let (enters, leaves) = (row(to.y + y + k - 1), row(to.y + y));
            for (((o, s), e), l) in out.iter_mut().zip(self.sum.iter_mut()).zip(enters).zip(leaves) {
                let whole = *s + e;
                *o = (whole * scale) as f32;
                *s = whole - l;
            }
        }
        out
    }

    /// The mean of the products of two planes less the product of their means.
    #[inline(always)]
    fn covariance(&mut self, p: &[f32], q: &[f32], (mp, mq): (&[f32], &[f32]), from: Part, to: Part) -> Vec<f32> {
        let products: Vec<f32> = p.iter().zip(q).map(|(p, q)| p * q).collect();
        let mut mean = self.of(&products, from, to);
        mean.iter_mut().zip(mp.iter().zip(mq)).for_each(|(m, (p, q))| *m -= p * q);
        mean
    }

    /// `add(var, eps)` of OpenCV: a `CV_32F` matrix plus a scalar is summed in double precision and
    /// rounded to single once, so a small `eps` is not lost.
    #[inline(always)]
    fn plus(v: f32, eps: f64) -> f32 {
        (f64::from(v) + eps) as f32
    }

    /// One plane and its guide, into the rows of a band.
    #[inline(always)]
    fn grey(&mut self, image: &[f32], guide: &[f32], out: &mut [f32], tile: Part, eps: f64) {
        let slopes = self.around(tile);
        let samples = self.around(slopes);
        let (p, g) = (samples.of(image, self.width), samples.of(guide, self.width));
        let (mean_p, mean_g) = (self.of(&p, samples, slopes), self.of(&g, samples, slopes));
        let var = self.covariance(&g, &g, (&mean_g, &mean_g), samples, slopes);
        let mut a = self.covariance(&g, &p, (&mean_g, &mean_p), samples, slopes);
        let mut b = mean_p;
        for ((a, b), (var, mean)) in a.iter_mut().zip(&mut b).zip(var.iter().zip(&mean_g)) {
            *a /= Self::plus(*var, eps);
            *b -= *a * mean;
        }
        let (a, b) = (self.of(&a, slopes, tile), self.of(&b, slopes, tile));
        for y in 0..tile.h {
            let guide = &guide[(tile.y + y) * self.width + tile.x..][..tile.w];
            let (a, b) = (&a[y * tile.w..][..tile.w], &b[y * tile.w..][..tile.w]);
            for (x, o) in out[y * self.width + tile.x..][..tile.w].iter_mut().enumerate() {
                *o = a[x] * guide[x] + b[x];
            }
        }
    }

    /// Three planes and their guide, into the rows of a band.
    #[inline(always)]
    fn colour(&mut self, image: [&[f32]; 3], guide: Option<[&[f32]; 3]>, out: [&mut [f32]; 3], tile: Part, eps: f64) {
        const PAIRS: [(usize, usize); 6] = [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)];
        /// The place of a pair among [`PAIRS`].
        const PLACE: [[usize; 3]; 3] = [[0, 1, 2], [1, 3, 4], [2, 4, 5]];
        let slopes = self.around(tile);
        let samples = self.around(slopes);
        let own = guide.is_none();
        let guide = guide.unwrap_or(image);
        let g = guide.map(|p| samples.of(p, self.width));
        let mean: [Vec<f32>; 3] = std::array::from_fn(|c| self.of(&g[c], samples, slopes));
        // The symmetric covariance matrix of the guide in every patch: only the 6 unique
        // upper-triangle entries (00, 01, 02, 11, 12, 22) are stored.
        let var = PAIRS.map(|(a, b)| self.covariance(&g[a], &g[b], (&mean[a], &mean[b]), samples, slopes));
        // The inverse of that matrix, with `eps` on the diagonal, written as the cofactors divided by
        // the determinant.
        let n = slopes.w * slopes.h;
        let mut inv: [Vec<f32>; 6] = std::array::from_fn(|_| vec![0.0_f32; n]);
        {
            let v: [&[f32]; 6] = std::array::from_fn(|k| &var[k][..n]);
            let [i00, i01, i02, i11, i12, i22] = &mut inv;
            let first = i00.iter_mut().zip(i01).zip(i02);
            let second = i11.iter_mut().zip(i12).zip(i22);
            for (i, (((o00, o01), o02), ((o11, o12), o22))) in first.zip(second).enumerate() {
                let (vrr, vrg, vrb) = (Self::plus(v[0][i], eps), v[1][i], v[2][i]);
                let (vgg, vgb, vbb) = (Self::plus(v[3][i], eps), v[4][i], Self::plus(v[5][i], eps));
                let c00 = vgg * vbb - vgb * vgb;
                let c01 = vgb * vrb - vrg * vbb;
                let c02 = vrg * vgb - vgg * vrb;
                let det = c00 * vrr + c01 * vrg + c02 * vrb;
                *o00 = c00 / det;
                *o01 = c01 / det;
                *o02 = c02 / det;
                *o11 = (vrr * vbb - vrb * vrb) / det;
                *o12 = (vrb * vrg - vrr * vgb) / det;
                *o22 = (vrr * vgg - vrg * vrg) / det;
            }
        }
        for (c, out) in out.into_iter().enumerate() {
            // an image that is its own guide has these already
            let other = (!own).then(|| {
                let p = samples.of(image[c], self.width);
                let mean_p = self.of(&p, samples, slopes);
                let cov: [Vec<f32>; 3] = std::array::from_fn(|k| self.covariance(&g[k], &p, (&mean[k], &mean_p), samples, slopes));
                (mean_p, cov)
            });
            let (mean_p, cov): (&[f32], [&[f32]; 3]) = match &other {
                Some((mean_p, cov)) => (mean_p, std::array::from_fn(|k| &cov[k][..n])),
                None => (&mean[c], std::array::from_fn(|k| &var[PLACE[c][k]][..n])),
            };
            let mut a: [Vec<f32>; 3] = std::array::from_fn(|_| vec![0.0_f32; n]);
            let mut b = vec![0.0_f32; n];
            {
                let inv: [&[f32]; 6] = std::array::from_fn(|k| &inv[k][..n]);
                let m: [&[f32]; 3] = std::array::from_fn(|k| &mean[k][..n]);
                let mean_p = &mean_p[..n];
                let [a0, a1, a2] = &mut a;
                for (i, (((o0, o1), o2), b)) in a0.iter_mut().zip(a1).zip(a2).zip(&mut b).enumerate() {
                    let c = [cov[0][i], cov[1][i], cov[2][i]];
                    let s0 = inv[0][i] * c[0] + inv[1][i] * c[1] + inv[2][i] * c[2];
                    let s1 = inv[1][i] * c[0] + inv[3][i] * c[1] + inv[4][i] * c[2];
                    let s2 = inv[2][i] * c[0] + inv[4][i] * c[1] + inv[5][i] * c[2];
                    // a patch whose matrix cannot be inverted has no slope: it takes its mean
                    let known = (s0 + s1 + s2).is_finite();
                    (*o0, *o1, *o2) = if known { (s0, s1, s2) } else { (0.0, 0.0, 0.0) };
                    *b = mean_p[i] - *o0 * m[0][i] - *o1 * m[1][i] - *o2 * m[2][i];
                }
            }
            let a = a.map(|a| self.of(&a, slopes, tile));
            let b = self.of(&b, slopes, tile);
            for y in 0..tile.h {
                let guide: [&[f32]; 3] = guide.map(|g| &g[(tile.y + y) * self.width + tile.x..][..tile.w]);
                let a: [&[f32]; 3] = std::array::from_fn(|k| &a[k][y * tile.w..][..tile.w]);
                let b = &b[y * tile.w..][..tile.w];
                for (x, o) in out[y * self.width + tile.x..][..tile.w].iter_mut().enumerate() {
                    *o = a[0][x] * guide[0][x] + a[1][x] * guide[1][x] + a[2][x] * guide[2][x] + b[x];
                }
            }
        }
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
    use super::{Means, Part, box_blur_32f, guided_filter, replicate};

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
        let out = guided_filter(&[&src], None, w, h, 3, 1.0e-4).remove(0);
        // Two windows of border are excluded: the coefficients `a` and `b` are themselves box
        // filtered, so the bias the replicated edge puts in the mean reaches twice as far in.
        for y in 7..h - 7 {
            for x in 7..w - 7 {
                let i = y * w + x;
                assert!((out[i] - src[i]).abs() < 2e-6, "mono sample {i}: {} vs {}", out[i], src[i]);
            }
        }
        let (half, double): (Vec<f32>, Vec<f32>) = src.iter().map(|v| (v * 0.5, v * 2.0)).unzip();
        let rgb: [&[f32]; 3] = [&src, &half, &double];
        let own = guided_filter(&rgb, None, w, h, 2, 1.0e-3);
        assert_eq!(own, guided_filter(&rgb, Some(&rgb), w, h, 2, 1.0e-3));
        for y in 5..h - 5 {
            for x in 5..w - 5 {
                let i = y * w + x;
                for c in 0..3 {
                    assert!((own[c][i] - rgb[c][i]).abs() < 4e-6, "colour sample {i}: {} vs {}", own[c][i], rgb[c][i]);
                }
            }
        }
    }

    /// The means of a tile are those of the plane, on its borders too and with windows wider than it.
    #[test]
    fn the_means_of_a_tile_are_those_of_the_plane() {
        let (w, h) = (83usize, 41usize);
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 7919) % 1009) as f32 / 1009.0 - 0.2).collect();
        for r in [0usize, 1, 3, 4, 5, 12, 50] {
            let mut whole = vec![0.0_f32; w * h];
            box_blur_32f(&src, &mut whole, w, h, 2 * r + 1);
            let mut means = Means { r, width: w, height: h, line: Vec::new(), rows: Vec::new(), sum: Vec::new() };
            for to in [(0, 0, w, h), (0, 0, 9, 7), (40, 20, 17, 5), (70, 30, 13, 11), (82, 40, 1, 1)] {
                let to = Part { x: to.0, y: to.1, w: to.2, h: to.3 };
                let from = means.around(to);
                let got = means.of(&from.of(&src, w), from, to);
                for (i, v) in got.iter().enumerate() {
                    let want = whole[(to.y + i / to.w) * w + to.x + i % to.w];
                    assert!((v - want).abs() < 1e-6, "radius {r}, sample {i} of {} {}: {v} {want}", to.x, to.y);
                }
            }
        }
    }
}
