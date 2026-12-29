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
// The algorithm is DA3D by Nicola Pierazzo and Joan Bruna (CMLA, ENS Cachan),
// distributed inside Pipeline under `src/filters/da3d` (LICENSE: GPL-3.0).
// Original copyright (C) 2015 Nicola Pierazzo, Joan Bruna.
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Da3dSize {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
}

/// The parameters of `da3d::DA3D`, with the defaults of the call in `call_nlbayes.cpp`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Da3dOptions {
    /// Radius of the patches (`r`): the patch side is `NextPowerOf2(2 r + 1)`.
    pub r: i32,
    /// Spatial sigma of the bilateral weights (`sigma_s`).
    pub sigma_s: f32,
    /// Range sigma, in units of the noise sigma (`gamma_r`).
    pub gamma_r: f32,
    /// The weight the minimum of the weight map has to reach (`threshold`).
    pub threshold: f32,
}

impl Default for Da3dOptions {
    fn default() -> Self {
        Self { r: 31, sigma_s: 14.0, gamma_r: 0.7, threshold: 2.0 }
    }
}

/// What the run reports to the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Da3dReport {
    /// The noisy image had three equal channels and was converted to monochrome, like the
    /// reference does before running the algorithm.
    pub monochrome_input: bool,
    /// The number of patches the loop accumulated.
    pub patches: usize,
}

/// One planar float image: the rows of the first channel, then those of the next.
#[derive(Debug, Clone, PartialEq)]
struct Img {
    rows: usize,
    cols: usize,
    chans: usize,
    data: Vec<f32>,
}

impl Img {
    fn new(rows: usize, cols: usize, chans: usize) -> Self {
        Self { rows, cols, chans, data: vec![0.0; rows * cols * chans] }
    }

    fn plane(&self, chan: usize) -> &[f32] {
        let n = self.rows * self.cols;
        &self.data[chan * n..(chan + 1) * n]
    }

    #[inline(always)]
    fn line(&self, chan: usize, row: usize) -> &[f32] {
        &self.data[(chan * self.rows + row) * self.cols..][..self.cols]
    }

    #[inline(always)]
    fn line_mut(&mut self, chan: usize, row: usize) -> &mut [f32] {
        &mut self.data[(chan * self.rows + row) * self.cols..][..self.cols]
    }

    /// The three planes, each to be written.
    fn split(&mut self) -> (&mut [f32], &mut [f32], &mut [f32]) {
        let n = self.rows * self.cols;
        let (first, rest) = self.data.split_at_mut(n);
        let (second, third) = rest.split_at_mut(n);
        (first, second, third)
    }

    /// `utils::isMonochrome`: every pixel has the same value in every channel.
    fn is_monochrome(&self) -> bool {
        (1..self.chans).all(|c| self.plane(c) == self.plane(0))
    }

    /// `utils::makeMonochrome`: the mean of the channels, in double precision.
    fn to_monochrome(&self) -> Self {
        let n = self.rows * self.cols;
        let data = crate::parx::collect_range(n, |i| {
            let sum = (0..self.chans).fold(0.0f64, |sum, c| sum + f64::from(self.data[c * n + i]));
            (sum / self.chans as f64) as f32
        });
        Self { chans: 1, data, ..*self }
    }

    /// `ColorTransform`: an orthonormal luminance/chroma rotation, applied to colour images.
    fn color_transform(mut self) -> Self {
        if self.chans == 3 {
            let (s3, s2, s6) = (3.0f32.sqrt(), 2.0f32.sqrt(), 6.0f32.sqrt());
            let (first, second, third) = self.split();
            crate::parx::each_mut_enum3(first, second, third, |_, x, y, z| {
                let (r, g, b) = (*x, *y, *z);
                *x = (r + g + b) / s3;
                *y = (r - b) / s2;
                *z = (r - 2.0 * g + b) / s6;
            });
        }
        self
    }

    /// `ColorTransformInverse`.
    fn color_transform_inverse(mut self) -> Self {
        if self.chans == 3 {
            let (s3, s2, s6) = (3.0f32.sqrt(), 2.0f32.sqrt(), 6.0f32.sqrt());
            let (first, second, third) = self.split();
            crate::parx::each_mut_enum3(first, second, third, |_, r, g, b| {
                let (y, u, v) = (*r, *g, *b);
                *r = (s2 * y + s3 * u + v) / s6;
                *g = (y - s2 * v) / s3;
                *b = (s2 * y - s3 * u + v) / s6;
            });
        }
        self
    }
}

/// `utils::fastexp`: the bit-hack exponential of the reference, kept bit for bit (it is what
/// makes the weights of two builds comparable).
#[inline]
fn fastexp(x: f32) -> f32 {
    let mut result = (12102203.0f32 * x) as i32;
    result += 1065353216;
    if result <= 0 {
        result = 0;
    }
    f32::from_bits(result as u32)
}

/// `utils::NumberOfBits`.
fn number_of_bits(mut n: i32) -> i32 {
    let mut ans = 0;
    while n != 0 {
        ans += 1;
        n >>= 1;
    }
    ans
}

/// `utils::NextPowerOf2`.
fn next_power_of_2(mut n: usize) -> usize {
    if n == 0 {
        return 1;
    }
    n -= 1;
    n |= n >> 1;
    n |= n >> 2;
    n |= n >> 4;
    n |= n >> 8;
    n |= n >> 16;
    n |= n >> 32;
    n + 1
}

/// `utils::SymmetricCoordinate`: the index of the mirrored pixel when a tile reads outside the
/// image.
fn symmetric_coordinate(mut pos: i32, size: i32) -> usize {
    if pos < 0 {
        pos = -pos - 1;
    }
    if pos >= 2 * size {
        pos %= 2 * size;
    }
    if pos >= size {
        pos = 2 * size - 1 - pos;
    }
    pos.max(0) as usize
}

// ----------------------------------------------------------------------------- FFT

/// The factors of the transforms of one length, forward and inverse, level after level: each one
/// evaluated directly rather than accumulated (FFTW computes its own from cos / sin, and an
/// accumulated product drifts in single precision).
#[derive(Debug, Clone)]
struct Twiddles {
    tables: [Vec<(f32, f32)>; 2],
}

impl Twiddles {
    fn new(n: usize) -> Self {
        let table = |sign: f32| {
            let mut out = Vec::with_capacity(n);
            let mut len = 2usize;
            while len <= n {
                let ang = sign * 2.0 * std::f32::consts::PI / len as f32;
                for k in 0..len / 2 {
                    let a = ang * k as f32;
                    out.push((a.cos(), a.sin()));
                }
                len <<= 1;
            }
            out
        };
        Self { tables: [table(-1.0), table(1.0)] }
    }
}

/// A square patch of complex samples, their real and imaginary parts apart: every step of a transform
/// takes whole rows, so that the columns run side by side.
#[derive(Debug, Clone)]
struct DftPatch {
    n: usize,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl DftPatch {
    fn new(n: usize) -> Self {
        Self { n, re: vec![0.0; n * n], im: vec![0.0; n * n] }
    }

    /// The two dimensional transform, along the rows and then along the columns: forward for `inverse`
    /// false, the inverse scaled by the number of samples otherwise.
    #[inline(always)]
    fn transform(&mut self, tw: &Twiddles, inverse: bool) {
        for _ in 0..2 {
            transpose(&mut self.re, self.n);
            transpose(&mut self.im, self.n);
            self.columns(tw, inverse);
        }
    }

    /// The radix-2 transforms of the columns.
    #[inline(always)]
    fn columns(&mut self, tw: &Twiddles, inverse: bool) {
        let n = self.n;
        if n < 2 {
            return;
        }
        let mut j = 0usize;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                for part in [&mut self.re, &mut self.im] {
                    let (before, after) = part.split_at_mut(j * n);
                    before[i * n..][..n].swap_with_slice(&mut after[..n]);
                }
            }
        }
        let table = &tw.tables[usize::from(inverse)];
        let (mut half, mut at) = (1usize, 0usize);
        if n.trailing_zeros() % 2 == 1 {
            for (re, im) in self.re.chunks_exact_mut(2 * n).zip(self.im.chunks_exact_mut(2 * n)) {
                let ((a_re, b_re), (a_im, b_im)) = (re.split_at_mut(n), im.split_at_mut(n));
                for (((a_re, a_im), b_re), b_im) in a_re.iter_mut().zip(a_im).zip(b_re).zip(b_im) {
                    butterfly((a_re, a_im), (b_re, b_im), table[0]);
                }
            }
            (half, at) = (2, 1);
        }
        // two levels at a time: the samples are read and written once for both
        while half < n {
            let (near, far) = table[at..at + 3 * half].split_at(half);
            let side = half * n;
            for (re, im) in self.re.chunks_exact_mut(4 * side).zip(self.im.chunks_exact_mut(4 * side)) {
                let [a_re, b_re, c_re, d_re] = quarters(re, side);
                let [a_im, b_im, c_im, d_im] = quarters(im, side);
                for k in 0..half {
                    let row = k * n..(k + 1) * n;
                    let (first, second, third) = (near[k], far[k], far[k + half]);
                    let a = a_re[row.clone()].iter_mut().zip(&mut a_im[row.clone()]);
                    let b = b_re[row.clone()].iter_mut().zip(&mut b_im[row.clone()]);
                    let c = c_re[row.clone()].iter_mut().zip(&mut c_im[row.clone()]);
                    let d = d_re[row.clone()].iter_mut().zip(&mut d_im[row]);
                    for (((a, b), c), d) in a.zip(b).zip(c).zip(d) {
                        let ((mut ar, mut ai), (mut br, mut bi)) = ((*a.0, *a.1), (*b.0, *b.1));
                        let ((mut cr, mut ci), (mut dr, mut di)) = ((*c.0, *c.1), (*d.0, *d.1));
                        butterfly((&mut ar, &mut ai), (&mut br, &mut bi), first);
                        butterfly((&mut cr, &mut ci), (&mut dr, &mut di), first);
                        butterfly((&mut ar, &mut ai), (&mut cr, &mut ci), second);
                        butterfly((&mut br, &mut bi), (&mut dr, &mut di), third);
                        ((*a.0, *a.1), (*b.0, *b.1)) = ((ar, ai), (br, bi));
                        ((*c.0, *c.1), (*d.0, *d.1)) = ((cr, ci), (dr, di));
                    }
                }
            }
            at += 3 * half;
            half *= 4;
        }
        if inverse {
            let inv = 1.0 / n as f32;
            for part in [&mut self.re, &mut self.im] {
                part.iter_mut().for_each(|v| *v *= inv);
            }
        }
    }
}

/// `u + v w` and `u - v w`, in place of `u` and `v`.
#[inline(always)]
fn butterfly(u: (&mut f32, &mut f32), v: (&mut f32, &mut f32), (cos, sin): (f32, f32)) {
    let (re, im) = (*v.0 * cos - *v.1 * sin, *v.0 * sin + *v.1 * cos);
    (*v.0, *v.1) = (*u.0 - re, *u.1 - im);
    (*u.0, *u.1) = (*u.0 + re, *u.1 + im);
}

/// The four parts of `s`, each of `side` samples.
#[inline(always)]
fn quarters(s: &mut [f32], side: usize) -> [&mut [f32]; 4] {
    let (lo, hi) = s.split_at_mut(2 * side);
    let ((a, b), (c, d)) = (lo.split_at_mut(side), hi.split_at_mut(side));
    [a, b, c, d]
}

/// The gain of every frequency, from the transform of a patch with its guide as the imaginary part: the
/// guide alone is what the opposite frequencies differ by. The mean of the patch stays as it is.
#[inline(always)]
fn wiener_gains(both: &DftPatch, sigma_f2: f32, gains: &mut [f32]) {
    let n = both.n;
    for (row, out) in gains.chunks_exact_mut(n).enumerate() {
        let opposite = (n - row) % n;
        let (re, im) = (&both.re[row * n..][..n], &both.im[row * n..][..n]);
        let (far_re, far_im) = (&both.re[opposite * n..][..n], &both.im[opposite * n..][..n]);
        let gain = |re: f32, im: f32, far_re: f32, far_im: f32| {
            let (x, y) = (re - far_re, im + far_im);
            fastexp(-0.8f32 / ((x * x + y * y) * 0.25 / sigma_f2))
        };
        out[0] = gain(re[0], im[0], far_re[0], far_im[0]);
        let near = re[1..].iter().zip(&im[1..]);
        let far = far_re[1..].iter().rev().zip(far_im[1..].iter().rev());
        for (out, ((re, im), (far_re, far_im))) in out[1..].iter_mut().zip(near.zip(far)) {
            *out = gain(*re, *im, *far_re, *far_im);
        }
    }
    gains[0] = 1.0;
}

/// The rows of a square of side `n` made its columns.
#[inline(always)]
fn transpose(s: &mut [f32], n: usize) {
    for r in 0..n {
        for c in r + 1..n {
            s.swap(r * n + c, c * n + r);
        }
    }
}

// ----------------------------------------------------------------------------- weight map

/// `da3d::WeightMap`: the accumulated weights of every patch position, with a minimum pyramid so
/// that the cheapest region of the image is found in logarithmic time.
#[derive(Debug, Clone)]
struct WeightMap {
    num_levels: usize,
    width: usize,
    height: usize,
    rows: Vec<usize>,
    cols: Vec<usize>,
    data: Vec<Vec<f32>>,
}

impl WeightMap {
    fn new(rows: usize, cols: usize) -> Self {
        assert!(rows > 0 && cols > 0, "WeightMap needs a non empty map");
        let num_levels = number_of_bits(rows as i32 - 1).max(number_of_bits(cols as i32 - 1)) as usize + 1;
        let mut map = Self {
            num_levels,
            width: cols,
            height: rows,
            rows: vec![0; num_levels],
            cols: vec![0; num_levels],
            data: vec![Vec::new(); num_levels],
        };
        let mut logical_rows = rows;
        let mut logical_cols = cols;
        let mut rows_rounded = next_power_of_2(rows);
        let mut cols_rounded = next_power_of_2(cols);
        for l in 0..num_levels {
            map.rows[l] = rows_rounded;
            map.cols[l] = cols_rounded;
            // zeros inside the map, +infinity in the padding, like the reference
            let mut d = vec![f32::INFINITY; rows_rounded * cols_rounded];
            crate::parx::chunks_mut_enum(&mut (d)[..], cols_rounded, |row, row_out| {
                if row >= logical_rows {
                    return;
                }
                for col in 0..logical_cols {
                    row_out[col] = 0.0;
                }
            });
            map.data[l] = d;
            logical_rows = (logical_rows + 1) >> 1;
            logical_cols = (logical_cols + 1) >> 1;
            rows_rounded = ((rows_rounded + 3) >> 2) << 1;
            cols_rounded = ((cols_rounded + 3) >> 2) << 1;
        }
        map
    }

    #[inline]
    fn get(&self, col: usize, row: usize, level: usize) -> f32 {
        if row >= self.rows[level] || col >= self.cols[level] {
            return f32::INFINITY;
        }
        self.data[level][row * self.cols[level] + col]
    }

    #[inline]
    fn set(&mut self, col: usize, row: usize, level: usize, v: f32) {
        if row < self.rows[level] && col < self.cols[level] {
            self.data[level][row * self.cols[level] + col] = v;
        }
    }

    fn minimum(&self) -> f32 {
        self.get(0, 0, self.num_levels - 1)
    }

    /// `FindMinimum`: the position of the minimum, resolved from the pyramid by a descending
    /// search that keeps the first of four equal children.
    fn find_minimum(&self) -> (usize, usize) {
        let mut row = 0i32;
        let mut col = 0i32;
        for l in (0..self.num_levels.saturating_sub(1)).rev() {
            row <<= 1;
            col <<= 1;
            let mut best = (row, col);
            let mut bestv = self.get(col as usize, row as usize, l);
            for cand in [(row + 1, col), (row, col + 1), (row + 1, col + 1)] {
                let v = self.get(cand.1 as usize, cand.0 as usize, l);
                if v < bestv {
                    bestv = v;
                    best = cand;
                }
            }
            row = best.0;
            col = best.1;
        }
        (row.max(0) as usize, col.max(0) as usize)
    }

    /// `IncreaseWeights`: the patch weights added to level zero inside the map, then the pyramid
    /// rebuilt over the touched blocks with the minimum of the four children.
    #[inline(always)]
    fn increase_weights(&mut self, weights: &Img, row0: i32, col0: i32) {
        let firstrow = row0.max(0);
        let lastrow = (self.height as i32).min(row0 + weights.rows as i32) - 1;
        let firstcol = col0.max(0);
        let lastcol = (self.width as i32).min(col0 + weights.cols as i32) - 1;
        if firstrow > lastrow || firstcol > lastcol {
            return;
        }
        let many = (lastcol - firstcol + 1) as usize;
        for row in firstrow..=lastrow {
            let to = &mut self.data[0][row as usize * self.cols[0] + firstcol as usize..][..many];
            let from = &weights.line(0, (row - row0) as usize)[(firstcol - col0) as usize..][..many];
            to.iter_mut().zip(from).for_each(|(v, w)| *v += w);
        }
        for l in 1..self.num_levels {
            let (first, last) = ((firstcol >> l) as usize, (lastcol >> l) as usize);
            for row in (firstrow >> l) as usize..=(lastrow >> l) as usize {
                if 2 * row + 1 < self.rows[l - 1] && 2 * last + 1 < self.cols[l - 1] {
                    let (wide, side) = (self.cols[l], self.cols[l - 1]);
                    let (below, level) = self.data.split_at_mut(l);
                    let from = &below[l - 1][2 * row * side..][..2 * side];
                    let (top, bottom) = from.split_at(side);
                    let within = 2 * first..=2 * last + 1;
                    let (top, _) = top[within.clone()].as_chunks::<2>();
                    let (bottom, _) = bottom[within].as_chunks::<2>();
                    let to = &mut level[0][row * wide + first..=row * wide + last];
                    for (v, (a, b)) in to.iter_mut().zip(top.iter().zip(bottom)) {
                        *v = a[0].min(a[1]).min(b[0].min(b[1]));
                    }
                    continue;
                }
                for col in first..=last {
                    let child = |right: usize, down: usize| self.get(2 * col + right, 2 * row + down, l - 1);
                    let least = child(0, 0).min(child(1, 0)).min(child(0, 1)).min(child(1, 1));
                    self.set(col, row, l, least);
                }
            }
        }
    }
}

// ----------------------------------------------------------------------------- tiling

/// `utils::ComputeTiling`: how many tiles along the rows and the columns, the shapes as square as
/// the number of tiles allows.
fn compute_tiling(rows: usize, columns: usize, ntiles: usize) -> (usize, usize) {
    if ntiles <= 1 || rows == 0 || columns == 0 {
        return (1, ntiles.max(1));
    }
    let best_r = ((ntiles * rows) as f32 / columns as f32).sqrt();
    let r_low = best_r as i32;
    let r_up = r_low + 1;
    if r_low < 1 {
        return (1, ntiles);
    }
    if r_up as usize > ntiles {
        return (ntiles, 1);
    }
    let mut rl = r_low.max(1) as usize;
    let mut ru = r_up as usize;
    while !ntiles.is_multiple_of(rl) {
        rl -= 1;
    }
    while !ntiles.is_multiple_of(ru) {
        ru += 1;
    }
    if ru * rl * columns > ntiles * rows { (rl, ntiles / rl) } else { (ru, ntiles / ru) }
}

/// `utils::SplitTiles`: the image cut in `tiling` tiles, each padded by `pad_before` /
/// `pad_after` pixels read outside the image through [`symmetric_coordinate`].
fn split_tiles(src: &Img, pad_before: i32, pad_after: i32, tiling: (usize, usize)) -> Vec<Img> {
    crate::parx::task_range(tiling.0 * tiling.1, |n| {
        let places = |n: usize, tiles: usize, side: usize| -> Vec<usize> {
            let (from, to) = ((side * n / tiles) as i32 - pad_before, (side * (n + 1) / tiles) as i32 + pad_after);
            (from..to).map(|at| symmetric_coordinate(at, side as i32)).collect()
        };
        let (rows, cols) = (places(n / tiling.1, tiling.0, src.rows), places(n % tiling.1, tiling.1, src.cols));
        let mut data = Vec::with_capacity(rows.len() * cols.len() * src.chans);
        for chan in 0..src.chans {
            for &row in &rows {
                let line = src.line(chan, row);
                data.extend(cols.iter().map(|&col| line[col]));
            }
        }
        Img { rows: rows.len(), cols: cols.len(), chans: src.chans, data }
    })
}

/// Adds to the row `row` of a plane that of each tile that reaches it, in the order of the tiles
fn gather<'a>(
    line: &mut [f32],
    row: usize,
    of: &dyn Fn(usize, usize) -> &'a [f32],
    shape: (usize, usize),
    pad: (i32, i32),
    tiling: (usize, usize),
) {
    for tr in 0..tiling.0 {
        let from = (shape.0 * tr / tiling.0) as i32 - pad.0;
        let to = (shape.0 * (tr + 1) / tiling.0) as i32 + pad.1;
        if !(from..to).contains(&(row as i32)) {
            continue;
        }
        for tc in 0..tiling.1 {
            let left = (shape.1 * tc / tiling.1) as i32 - pad.0;
            let right = (shape.1 * (tc + 1) / tiling.1) as i32 + pad.1;
            let (first, last) = (left.max(0), right.min(shape.1 as i32));
            let tile = &of(tr * tiling.1 + tc, (row as i32 - from) as usize)[(first - left) as usize..];
            line[first as usize..last as usize].iter_mut().zip(tile).for_each(|(v, t)| *v += t);
        }
    }
}

/// `utils::MergeTiles`: the tiles accumulated back into the image with the padded margins
/// averaged, the weight of every pixel normalising it.
fn merge_tiles(tiles: &[(Img, Img)], shape: (usize, usize), pad_before: i32, pad_after: i32, tiling: (usize, usize)) -> Img {
    let channels = tiles.first().map(|t| t.0.chans).unwrap_or(1);
    let pad = (pad_before, pad_after);
    let mut weights = vec![0.0f32; shape.0 * shape.1];
    crate::parx::chunks_mut_enum(&mut weights, shape.1, |row, line| gather(line, row, &|n, r| tiles[n].1.line(0, r), shape, pad, tiling));
    let mut result = Img::new(shape.0, shape.1, channels);
    crate::parx::chunks_mut_enum(&mut result.data, shape.1, |i, line| {
        let (chan, row) = (i / shape.0, i % shape.0);
        gather(line, row, &|n, r| tiles[n].0.line(chan, r), shape, pad, tiling);
        // A pixel the tiles never reach would be 0/0 in the reference; it cannot happen with the
        // tiling `compute_tiling` returns (it is guarded instead).
        for (v, w) in line.iter_mut().zip(&weights[row * shape.1..]) {
            *v = if *w > 0.0 { *v / w } else { *v };
        }
    });
    result
}

// ----------------------------------------------------------------------------- the block

/// `ExtractPatch`: the window of `src` whose upper left pixel is `(pr, pc)`.
#[inline(always)]
fn extract_patch(src: &Img, pr: usize, pc: usize, dst: &mut Img) {
    for chan in 0..src.chans {
        for row in 0..dst.rows {
            let from = &src.line(chan, pr + row)[pc..pc + dst.cols];
            dst.line_mut(chan, row).copy_from_slice(from);
        }
    }
}

/// `BilateralWeight`: the bilateral weights of a patch around its centre, `fastexp` of the range
/// term divided by `gamma_r_sigma2` plus the spatial term divided by `2 sigma_s^2`.
#[inline(always)]
fn bilateral_weight(g: &Img, k: &mut Img, r: i32, gamma_r_sigma2: f32, sigma_s2: f32) {
    for row in 0..g.rows {
        let line = k.line_mut(0, row);
        line.fill(0.0);
        for chan in 0..g.chans {
            let central = g.line(chan, r as usize)[r as usize];
            for (x, v) in line.iter_mut().zip(g.line(chan, row)) {
                let y = v - central;
                *x += y * y;
            }
        }
        let dr = row as i32 - r;
        for (col, x) in line.iter_mut().enumerate() {
            let dc = col as i32 - r;
            let far = *x / gamma_r_sigma2 + (dr * dr + dc * dc) as f32 / (2.0 * sigma_s2);
            *x = fastexp(-far);
        }
    }
}

/// The channels an image may have.
const MAX_CHANNELS: usize = 4;

/// The sums added up side by side.
const SUMS: usize = 12;

/// The sum of the products of `k` and each of `factors`, in storage order; at most [`SUMS`] of them.
#[inline(always)]
fn weighted_sums(k: &[f32], factors: &[&[f32]]) -> [f32; SUMS] {
    const LANES: usize = 16;
    let mut sums = [0.0f32; SUMS];
    let mut product = [[0.0f32; LANES]; SUMS];
    for (n, k) in k.chunks(LANES).enumerate() {
        for (product, factor) in product.iter_mut().zip(factors) {
            for ((p, k), f) in product.iter_mut().zip(k).zip(&factor[n * LANES..]) {
                *p = k * f;
            }
        }
        for i in 0..k.len() {
            for (sum, product) in sums.iter_mut().zip(&product) {
                *sum += product[i];
            }
        }
    }
    sums
}

/// The planes the regression needs beside the patch: how far each pixel is from the centre.
struct Distances {
    /// The squares of the rows, the products, the squares of the columns.
    products: [Vec<f32>; 3],
    /// A channel less its centre, times the rows and times the columns.
    scaled: Vec<[Vec<f32>; 2]>,
    ones: Vec<f32>,
}

impl Distances {
    fn new(s: usize, r: i32, chans: usize) -> Self {
        let plane = |f: &dyn Fn(i32, i32) -> i32| (0..s * s).map(|i| f((i / s) as i32 - r, (i % s) as i32 - r) as f32).collect();
        Self {
            products: [plane(&|dr, _| dr * dr), plane(&|dr, dc| dr * dc), plane(&|_, dc| dc * dc)],
            scaled: vec![[vec![0.0; s * s], vec![0.0; s * s]]; chans],
            ones: vec![1.0; s * s],
        }
    }

    /// `ComputeRegressionPlane`: the least squares plane through the patch, each channel on its own,
    /// weighted by the bilateral window of `k`.
    #[inline(always)]
    fn regression(&mut self, y: &Img, g: &Img, k: &Img, r: i32, reg_plane: &mut [(f32, f32)]) {
        let epsilon = 0.0001f32;
        for (chan, [down, across]) in self.scaled.iter_mut().enumerate() {
            let central = g.line(chan, r as usize)[r as usize];
            let lines = down.chunks_exact_mut(y.cols).zip(across.chunks_exact_mut(y.cols));
            for (row, (down, across)) in lines.enumerate() {
                let dr = (row as i32 - r) as f32;
                for (col, ((d, e), v)) in down.iter_mut().zip(across).zip(y.line(chan, row)).enumerate() {
                    let v = v - central;
                    *d = dr * v;
                    *e = (col as i32 - r) as f32 * v;
                }
            }
        }
        let factors: Vec<&[f32]> = self.products.iter().chain(self.scaled.iter().flatten()).map(|p| &p[..]).collect();
        let [a, b, c, ..] = weighted_sums(&k.data, &factors[..3]);
        let det = a * c - b * b;
        if det.abs() < epsilon {
            reg_plane.fill((0.0, 0.0));
            return;
        }
        for (planes, factors) in reg_plane.chunks_mut(SUMS / 2).zip(factors[3..].chunks(SUMS)) {
            let sums = weighted_sums(&k.data, factors);
            for (plane, [d, e]) in planes.iter_mut().zip(sums.as_chunks::<2>().0) {
                *plane = ((c * d - b * e) / det, (a * e - b * d) / det);
            }
        }
    }
}

/// `SubtractPlane`: the fitted plane removed from every channel of the patch.
#[inline(always)]
fn subtract_plane(r: i32, reg_plane: &[(f32, f32)], y: &mut Img) {
    for (chan, plane) in reg_plane.iter().enumerate() {
        for row in 0..y.rows {
            for (col, v) in y.line_mut(chan, row).iter_mut().enumerate() {
                *v = *v - plane.0 * (row as i32 - r) as f32 - plane.1 * (col as i32 - r) as f32;
            }
        }
    }
}

/// `ModifyPatch`: the patch shrunk towards the weighted mean of the window.
#[inline(always)]
fn modify_patch(patch: &[f32], k: &Img, average: f32, modified: &mut [f32]) {
    for ((m, k), v) in modified.iter_mut().zip(&k.data).zip(patch) {
        *m = k * v + (1.0 - k) * average;
    }
}

/// `DA3D_block`: the patch loop of one tile.
#[inline(always)]
fn da3d_block(noisy: &Img, guide: &Img, sigma: f32, o: &Da3dOptions) -> (Img, Img, usize) {
    let r = o.r;
    let s = next_power_of_2((2 * r + 1) as usize);
    let sigma2 = sigma * sigma;
    let gamma_r_sigma2 = o.gamma_r * sigma2;
    let sigma_s2 = o.sigma_s * o.sigma_s;
    let gamma_rr_sigma2 = gamma_r_sigma2 * 10.0;
    let sigma_sr2 = sigma_s2 * 2.0;
    let chans = guide.chans;

    let (mut y, mut g, mut k) = (Img::new(s, s, chans), Img::new(s, s, chans), Img::new(s, s, 1));
    let (mut both, mut gains) = (DftPatch::new(s), vec![0.0f32; s * s]);
    let twiddles = Twiddles::new(s);
    let mut distances = Distances::new(s, r, chans);
    let mut reg_plane = vec![(0.0f32, 0.0f32); chans];
    let mut agg_weights = WeightMap::new(guide.rows - s + 1, guide.cols - s + 1);
    let mut output = Img::new(guide.rows, guide.cols, chans);
    let mut weights = Img::new(guide.rows, guide.cols, 1);
    let mut patches = 0usize;

    while agg_weights.minimum() < o.threshold {
        let (pr, pc) = agg_weights.find_minimum();
        patches += 1;
        extract_patch(noisy, pr, pc, &mut y);
        extract_patch(guide, pr, pc, &mut g);
        bilateral_weight(&g, &mut k, r, gamma_rr_sigma2, sigma_sr2);
        distances.regression(&y, &g, &k, r, &mut reg_plane);
        subtract_plane(r, &reg_plane, &mut y);
        subtract_plane(r, &reg_plane, &mut g);
        bilateral_weight(&g, &mut k, r, gamma_r_sigma2, sigma_s2);
        // the weight of the window and what it does to the noise, then the channels of the two patches
        let channels = (0..chans).flat_map(|c| [y.plane(c), g.plane(c)]);
        let factors: Vec<&[f32]> = [&distances.ones[..], &k.data[..]].into_iter().chain(channels).collect();
        let sums = weighted_sums(&k.data, &factors);
        if sums[0] < 10.0 {
            k.data.iter_mut().for_each(|v| *v *= *v);
            for (chan, plane) in reg_plane.iter().enumerate() {
                for row in 0..s {
                    let to = &mut output.line_mut(chan, row + pr)[pc..pc + s];
                    for (col, ((v, g), kv)) in to.iter_mut().zip(g.line(chan, row)).zip(k.line(0, row)).enumerate() {
                        *v += (g + plane.0 * (row as i32 - r) as f32 + plane.1 * (col as i32 - r) as f32) * kv;
                    }
                }
            }
        } else {
            let sigma_f2 = sums[1] * sigma2;
            for (chan, plane) in reg_plane.iter().enumerate() {
                let average = |sum: f32| sum / sums[0];
                let (yt, gt) = (average(sums[2 + 2 * chan]), average(sums[3 + 2 * chan]));
                // one transform for the patch and its guide: the gains are the same for a frequency and the
                // opposite one, so that the patch comes back as the real part
                modify_patch(y.plane(chan), &k, yt, &mut both.re);
                modify_patch(g.plane(chan), &k, gt, &mut both.im);
                both.transform(&twiddles, false);
                wiener_gains(&both, sigma_f2, &mut gains);
                for ((re, im), gain) in both.re.iter_mut().zip(&mut both.im).zip(&gains) {
                    *re *= gain;
                    *im *= gain;
                }
                both.transform(&twiddles, true);
                for row in 0..s {
                    let to = &mut output.line_mut(chan, row + pr)[pc..pc + s];
                    let from = both.re[row * s..][..s].iter().zip(k.line(0, row));
                    for (col, (v, (space, kij))) in to.iter_mut().zip(from).enumerate() {
                        let pij = (row as i32 - r) as f32 * plane.0 + (col as i32 - r) as f32 * plane.1;
                        *v += (space - (1.0 - kij) * yt + pij * kij) * kij;
                    }
                }
            }
            k.data.iter_mut().for_each(|v| *v *= *v);
        }
        for row in 0..s {
            let to = &mut weights.line_mut(0, row + pr)[pc..pc + s];
            to.iter_mut().zip(k.line(0, row)).for_each(|(v, k)| *v += k);
        }
        agg_weights.increase_weights(&k, pr as i32 - r, pc as i32 - r);
    }
    (output, weights, patches)
}

/// DA3D on a whole image: `da3d::DA3D`.
///
/// `noisy` is the image before the denoising, `guide` the denoised one, both planar, of up to
/// [`MAX_CHANNELS`]. `threads` is
/// the thread budget of the reference (`com.max_thread`), which only decides the tiling: the
/// tiles are independent and AstroT runs them in order, so the result does not depend on the
/// scheduler. `sigma` is the noise level of `noisy`, the one DA3D weights its Wiener gain with.
///
/// Returns the denoised image in the same planar layout, plus what the run reports. A zero sigma
/// or an image that cannot hold one patch comes back unchanged with a zero patch count instead of
/// producing the undefined values of the reference.
pub fn da3d(noisy: &[f32], guide: &[f32], size: Da3dSize, sigma: f32, threads: usize, o: Da3dOptions) -> (Vec<f32>, Da3dReport) {
    let (w, h, chans) = (size.width, size.height, size.channels);
    let n = w * h * chans;
    let mut report = Da3dReport::default();
    if sigma <= 0.0 || !sigma.is_finite() || w == 0 || h == 0 || chans == 0 || chans > MAX_CHANNELS || noisy.len() < n || guide.len() < n {
        return (noisy.to_vec(), report);
    }
    let s = next_power_of_2((2 * o.r + 1) as usize);
    let mut nthreads = threads.max(1);
    // the reference would build a tile smaller than one patch; reduce the tiling instead
    while nthreads > 1 {
        let (tr, tc) = compute_tiling(h, w, nthreads);
        if h / tr >= 1 && w / tc >= 1 {
            break;
        }
        nthreads -= 1;
    }
    let (tr, tc) = compute_tiling(h, w, nthreads);
    if h / tr == 0 || w / tc == 0 || (h / tr) + s <= s {
        return (noisy.to_vec(), report);
    }

    let image = |data: &[f32]| Img { rows: h, cols: w, chans, data: data[..n].to_vec() };
    let (mut noisy_img, mut guide_img) = (image(noisy), image(guide));
    // "DA3D doesn't work if a color image has monochromatic noise": the reference converts both
    // to monochrome before the colour transform.
    if chans > 1 && noisy_img.is_monochrome() {
        report.monochrome_input = true;
        noisy_img = noisy_img.to_monochrome();
        guide_img = guide_img.to_monochrome();
    }
    let noisy_t = split_tiles(&noisy_img.color_transform(), o.r, s as i32 - o.r - 1, (tr, tc));
    let guide_t = split_tiles(&guide_img.color_transform(), o.r, s as i32 - o.r - 1, (tr, tc));
    // the tiles of the reference run one per thread
    let blocks = crate::parx::task_range(noisy_t.len(), |i| crate::parx::simd(|| da3d_block(&noisy_t[i], &guide_t[i], sigma, &o)));
    drop((noisy_t, guide_t));
    let mut results = Vec::with_capacity(blocks.len());
    for (out, weights, patches) in blocks {
        report.patches += patches;
        results.push((out, weights));
    }
    let merged = merge_tiles(&results, (h, w), o.r, s as i32 - o.r - 1, (tr, tc)).color_transform_inverse();
    // a monochrome result is replicated over the channels of the input (the reference copies a one
    // channel buffer with the length of the colour one)
    let out = if merged.chans == chans { merged.data } else { merged.data.repeat(chans) };
    (out, report)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    impl Img {
        fn get(&self, col: usize, row: usize, chan: usize) -> f32 {
            self.line(chan, row)[col]
        }

        fn set(&mut self, col: usize, row: usize, chan: usize, v: f32) {
            self.line_mut(chan, row)[col] = v;
        }
    }

    /// `fastexp` is the bit trick of the reference, `exp(0) = 1` included.
    #[test]
    fn the_fast_exponential_is_the_bit_trick_of_the_reference() {
        assert_eq!(fastexp(0.0), 1.0);
        for x in [0.1f32, 0.5, 1.0, 2.0, 5.0] {
            let exact = (-x).exp();
            let fast = fastexp(-x);
            // the trick is a piecewise linear approximation of the exponential: its relative
            // error peaks just under 6%, which is the accuracy DA3D is calibrated on
            assert!((fast - exact).abs() / exact < 0.07, "{x}: {fast} vs {exact}");
        }
        // a large negative argument clamps to zero instead of wrapping
        assert_eq!(fastexp(-1.0e6), 0.0);
    }

    /// The power of two helpers of `Utils.hpp`.
    #[test]
    fn the_sizes_follow_the_reference() {
        assert_eq!(next_power_of_2(63), 64);
        assert_eq!(next_power_of_2(64), 64);
        assert_eq!(next_power_of_2(1), 1);
        assert_eq!(next_power_of_2(2), 2);
        assert_eq!(number_of_bits(0), 0);
        assert_eq!(number_of_bits(1), 1);
        assert_eq!(number_of_bits(255), 8);
        assert_eq!(number_of_bits(256), 9);
        // `SymmetricCoordinate`: the mirror of the padding
        assert_eq!(symmetric_coordinate(-1, 10), 0);
        assert_eq!(symmetric_coordinate(-2, 10), 1);
        assert_eq!(symmetric_coordinate(10, 10), 9);
        assert_eq!(symmetric_coordinate(11, 10), 8);
        assert_eq!(symmetric_coordinate(4, 10), 4);
        assert_eq!(symmetric_coordinate(-1, 1), 0);
    }

    /// The colour transform is orthonormal and its inverse restores the image.
    #[test]
    fn the_colour_transform_round_trips() {
        let mut img = Img::new(3, 4, 3);
        for row in 0..3 {
            for col in 0..4 {
                img.set(col, row, 0, 0.1 + 0.01 * col as f32);
                img.set(col, row, 1, 0.2 + 0.02 * row as f32);
                img.set(col, row, 2, 0.3 - 0.01 * (col + row) as f32);
            }
        }
        let orig = img.clone();
        let back = img.color_transform().color_transform_inverse();
        for (a, b) in back.data.iter().zip(orig.data.iter()) {
            assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        }
        // the luminance channel is the mean of the channels times sqrt(3)
        let t = orig.clone().color_transform();
        let mean = (orig.get(2, 1, 0) + orig.get(2, 1, 1) + orig.get(2, 1, 2)) / 3.0;
        assert!((t.get(2, 1, 0) - mean * 3.0f32.sqrt()).abs() < 1e-6);
    }

    /// The patch transform inverts itself: forward then inverse is the identity, and a constant
    /// patch has no energy outside DC.
    #[test]
    fn the_patch_transform_inverts_itself() {
        let n = 8;
        let tw = Twiddles::new(n);
        let mut p = DftPatch::new(n);
        for (i, (re, im)) in p.re.iter_mut().zip(&mut p.im).enumerate() {
            *re = i as f32 * 0.01;
            *im = if (i / n + i % n).is_multiple_of(2) { 0.5 } else { -0.5 };
        }
        let orig = p.clone();
        p.transform(&tw, false);
        // one frequency against its definition, the rows down and the columns across
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, (a, b)) in orig.re.iter().zip(&orig.im).enumerate() {
            let angle = -std::f64::consts::TAU * ((i / n * 2) as f64 + (i % n * 3) as f64) / n as f64;
            re += f64::from(*a) * angle.cos() - f64::from(*b) * angle.sin();
            im += f64::from(*a) * angle.sin() + f64::from(*b) * angle.cos();
        }
        assert!((f64::from(p.re[2 * n + 3]) - re).abs() < 1e-4 && (f64::from(p.im[2 * n + 3]) - im).abs() < 1e-4);
        p.transform(&tw, true);
        for (a, b) in p.re.iter().chain(&p.im).zip(orig.re.iter().chain(&orig.im)) {
            assert!((a - b).abs() < 1e-5, "{a} vs {b}");
        }
        let mut flat = DftPatch::new(n);
        flat.re.fill(0.25);
        flat.transform(&tw, false);
        assert!((flat.re[0] - 0.25 * (n * n) as f32).abs() < 1e-4);
        for i in 1..n * n {
            assert!(flat.re[i].hypot(flat.im[i]) < 1e-3, "{i}");
        }
    }

    /// The weight map starts at zero, grows where a patch lands and keeps the minimum of the four
    /// children in its pyramid.
    #[test]
    fn the_weight_map_grows_and_finds_the_minimum() {
        let mut map = WeightMap::new(8, 8);
        assert_eq!(map.minimum(), 0.0);
        assert_eq!(map.find_minimum(), (0, 0));
        let mut patch = Img::new(4, 4, 1);
        for v in patch.data.iter_mut() {
            *v = 1.0;
        }
        map.increase_weights(&patch, 0, 0);
        assert_eq!(map.get(0, 0, 0), 1.0);
        assert_eq!(map.get(4, 4, 0), 0.0);
        // the minimum is now outside the patch
        let (row, col) = map.find_minimum();
        assert!(row >= 4 || col >= 4, "{row},{col}");
        // the pyramid holds the minimum of the children
        let l1 = map.num_levels - 1;
        assert_eq!(map.get(0, 0, l1), 0.0);
        // a patch covering everything raises the minimum
        let mut big = Img::new(8, 8, 1);
        for v in big.data.iter_mut() {
            *v = 2.0;
        }
        map.increase_weights(&big, 0, 0);
        assert_eq!(map.minimum(), 2.0);
        // every position is at the minimum now, so the search returns the first one it meets
        // descending the pyramid, which is a position that holds 2.0
        let (row, col) = map.find_minimum();
        assert_eq!(map.get(col, row, 0), 2.0, "{row},{col}");
    }

    /// The tiling of `ComputeTiling`: one tile for one thread, square-ish tiles otherwise, and
    /// never more than one tile per pixel.
    #[test]
    fn the_tiling_is_square_and_complete() {
        assert_eq!(compute_tiling(100, 100, 1), (1, 1));
        assert_eq!(compute_tiling(100, 100, 4), (2, 2));
        assert_eq!(compute_tiling(100, 100, 16), (4, 4));
        assert_eq!(compute_tiling(100, 200, 2), (1, 2));
        assert_eq!(compute_tiling(200, 100, 2), (2, 1));
        let (tr, tc) = compute_tiling(97, 53, 8);
        assert_eq!(tr * tc, 8);
        assert!(tr >= 1 && tc >= 1);
    }

    /// Splitting and merging without any denoising gives the image back, padding included.
    #[test]
    fn the_tiles_recompose_the_image() {
        let (h, w) = (23, 17);
        let mut img = Img::new(h, w, 1);
        for row in 0..h {
            for col in 0..w {
                img.set(col, row, 0, (row * w + col) as f32);
            }
        }
        let s = 8usize;
        let r = 3i32;
        for threads in [1usize, 2, 4] {
            let tiling = compute_tiling(h, w, threads);
            let tiles = split_tiles(&img, r, s as i32 - r - 1, tiling);
            assert_eq!(tiles.len(), tiling.0 * tiling.1);
            let pairs: Vec<(Img, Img)> = tiles
                .into_iter()
                .map(|t| {
                    let mut w = Img::new(t.rows, t.cols, 1);
                    for v in w.data.iter_mut() {
                        *v = 1.0;
                    }
                    (t, w)
                })
                .collect();
            let merged = merge_tiles(&pairs, (h, w), r, s as i32 - r - 1, tiling);
            for row in 0..h {
                for col in 0..w {
                    assert!((merged.get(col, row, 0) - img.get(col, row, 0)).abs() < 1e-3, "{threads}: {row},{col}");
                }
            }
        }
    }

    /// A monochrome colour frame is detected and reduced to one channel, like the reference.
    #[test]
    fn a_monochrome_colour_frame_is_reduced() {
        let mut img = Img::new(2, 2, 3);
        img.data.fill(0.25);
        assert!(img.is_monochrome());
        let mono = img.to_monochrome();
        assert_eq!(mono.chans, 1);
        assert_eq!(mono.get(1, 1, 0), 0.25);
        img.set(0, 0, 2, 0.26);
        assert!(!img.is_monochrome());
    }

    /// A noisy flat frame comes back flat with less noise, and the mean is preserved.
    fn flat_with_noise(w: usize, h: usize, mean: f32, amount: f32, seed: u32) -> Vec<f32> {
        let mut s = seed;
        (0..w * h * 3)
            .map(|_| {
                s = s.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let r = (s >> 16) as f32 / 65536.0 - 0.5;
                (mean + amount * r).clamp(0.0, 1.0)
            })
            .collect()
    }

    fn deviation(plane: &[f32]) -> f32 {
        let n = plane.len() as f32;
        let mean = plane.iter().sum::<f32>() / n;
        (plane.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n).sqrt()
    }

    /// The denoising lowers the noise of the guided image, on a monochrome frame.
    #[test]
    fn da3d_denoises_a_guided_frame() {
        let (w, h) = (64, 64);
        let noisy = flat_with_noise(w, h, 0.4, 0.2, 7);
        let mut guide = noisy.clone();
        for v in guide.iter_mut() {
            *v = 0.4 + (*v - 0.4) * 0.3;
        }
        let size = Da3dSize { width: w, height: h, channels: 3 };
        let opts = Da3dOptions { r: 7, threshold: 2.0, ..Da3dOptions::default() };
        let (out, report) = da3d(&noisy, &guide, size, 0.02, 1, opts);
        assert!(report.patches > 0);
        assert_eq!(out.len(), noisy.len());
        assert!(out.iter().all(|v| v.is_finite()));
        let d_noisy = deviation(&noisy);
        let d_out = deviation(&out);
        assert!(d_out < d_noisy, "the noise went down: {d_out} vs {d_noisy}");
        let mean_noisy = noisy.iter().sum::<f32>() / noisy.len() as f32;
        let mean_out = out.iter().sum::<f32>() / out.len() as f32;
        assert!((mean_out - mean_noisy).abs() < 0.02, "{mean_out} vs {mean_noisy}");
    }

    /// The same frame denoised with two thread budgets (two tilings) stays close: the merge is an
    /// average, so only the margins differ.
    #[test]
    fn the_tiling_changes_the_result_only_at_the_margins() {
        let (w, h) = (64, 48);
        let noisy = flat_with_noise(w, h, 0.5, 0.2, 21);
        let guide: Vec<f32> = noisy.iter().map(|v| 0.5 + (v - 0.5) * 0.4).collect();
        let size = Da3dSize { width: w, height: h, channels: 3 };
        let opts = Da3dOptions { r: 7, threshold: 2.0, ..Da3dOptions::default() };
        let (a, ra) = da3d(&noisy, &guide, size, 0.02, 1, opts);
        let (b, rb) = da3d(&noisy, &guide, size, 0.02, 2, opts);
        assert!(ra.patches > 0 && rb.patches > 0);
        let diff = a.iter().zip(b.iter()).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
        assert!(diff < 0.2, "the two tilings agree: {diff}");
    }

    /// A monochrome colour frame keeps three identical channels in the result, which is what the
    /// reference means to do with the monochrome DA3D result.
    #[test]
    fn a_monochrome_colour_frame_comes_back_with_equal_channels() {
        let (w, h) = (32, 32);
        let base = flat_with_noise(w, h, 0.3, 0.1, 5);
        let mut noisy = vec![0.0f32; w * h * 3];
        let mut guide = vec![0.0f32; w * h * 3];
        for c in 0..3 {
            noisy[c * w * h..(c + 1) * w * h].copy_from_slice(&base[..w * h]);
            for (i, v) in base[..w * h].iter().enumerate() {
                guide[c * w * h + i] = 0.3 + (v - 0.3) * 0.5;
            }
        }
        let size = Da3dSize { width: w, height: h, channels: 3 };
        let opts = Da3dOptions { r: 7, threshold: 2.0, ..Da3dOptions::default() };
        let (out, report) = da3d(&noisy, &guide, size, 0.01, 1, opts);
        assert!(report.monochrome_input);
        for i in 0..w * h {
            assert_eq!(out[i], out[w * h + i], "pixel {i}");
            assert_eq!(out[i], out[2 * w * h + i], "pixel {i}");
        }
    }

    /// A zero sigma and a buffer that is shorter than the image are refused without touching the
    /// data (the reference would divide by zero); a frame smaller than one patch is padded by the
    /// symmetric read of the tiles and is processed like any other.
    #[test]
    fn the_degenerate_inputs_are_handled() {
        let noisy = vec![0.1f32, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
        let guide = noisy.clone();
        let size = Da3dSize { width: 2, height: 2, channels: 2 };
        let (out, rep) = da3d(&noisy, &guide, size, 0.0, 1, Da3dOptions::default());
        assert_eq!(out, noisy);
        assert_eq!(rep.patches, 0);
        let short = Da3dSize { width: 8, height: 8, channels: 1 };
        let (out, rep) = da3d(&noisy, &guide, short, 0.01, 1, Da3dOptions::default());
        assert_eq!(out, noisy);
        assert_eq!(rep.patches, 0);
        // a tiny frame with a tiny radius is processed
        let opts = Da3dOptions { r: 2, threshold: 1.0, ..Da3dOptions::default() };
        let (out, rep) = da3d(&noisy, &guide, size, 0.01, 1, opts);
        assert!(rep.patches > 0);
        assert_eq!(out.len(), noisy.len());
        assert!(out.iter().all(|v| v.is_finite()));
        // the same frame with the default radius of 31: the tile is padded by symmetric reads
        let opts = Da3dOptions { r: 31, threshold: 1.0, ..Da3dOptions::default() };
        let (out, rep) = da3d(&noisy, &guide, size, 0.01, 1, opts);
        assert!(rep.patches > 0);
        assert!(out.iter().all(|v| v.is_finite()));
    }
}
