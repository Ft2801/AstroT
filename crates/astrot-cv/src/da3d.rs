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

/// One interleaved float image, the layout of `da3d::Image` (`row * columns * channels +
/// col * channels + chan`).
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

    #[inline]
    fn idx(&self, col: usize, row: usize, chan: usize) -> usize {
        (row * self.cols + col) * self.chans + chan
    }

    #[inline]
    fn get(&self, col: usize, row: usize, chan: usize) -> f32 {
        self.data[self.idx(col, row, chan)]
    }

    #[inline]
    fn set(&mut self, col: usize, row: usize, chan: usize, v: f32) {
        let i = self.idx(col, row, chan);
        self.data[i] = v;
    }

    #[inline]
    fn add(&mut self, col: usize, row: usize, chan: usize, v: f32) {
        let i = self.idx(col, row, chan);
        self.data[i] += v;
    }

    /// `accumulate(k.begin(), k.end(), 0.f)`: the sum in storage order.
    fn sum(&self) -> f32 {
        self.data.iter().fold(0.0f32, |a, &b| a + b)
    }

    /// `utils::isMonochrome`: every pixel has the same value in every channel.
    fn is_monochrome(&self) -> bool {
        (0..self.rows).all(|row| {
            (0..self.cols).all(|col| {
                let v = self.get(col, row, 0);
                (1..self.chans).all(|ch| self.get(col, row, ch) == v)
            })
        })
    }

    /// `utils::makeMonochrome`: the mean of the channels, in double precision.
    fn to_monochrome(&self) -> Self {
        let mut out = Img::new(self.rows, self.cols, 1);
        for row in 0..self.rows {
            for col in 0..self.cols {
                let mut v = 0.0f64;
                for ch in 0..self.chans {
                    v += f64::from(self.get(col, row, ch));
                }
                out.set(col, row, 0, (v / self.chans as f64) as f32);
            }
        }
        out
    }

    /// `ColorTransform`: an orthonormal luminance/chroma rotation, applied to colour images.
    fn color_transform(mut self) -> Self {
        if self.chans == 3 {
            let (s3, s2, s6) = (3.0f32.sqrt(), 2.0f32.sqrt(), 6.0f32.sqrt());
            for row in 0..self.rows {
                for col in 0..self.cols {
                    let r = self.get(col, row, 0);
                    let g = self.get(col, row, 1);
                    let b = self.get(col, row, 2);
                    self.set(col, row, 0, (r + g + b) / s3);
                    self.set(col, row, 1, (r - b) / s2);
                    self.set(col, row, 2, (r - 2.0 * g + b) / s6);
                }
            }
        }
        self
    }

    /// `ColorTransformInverse`.
    fn color_transform_inverse(mut self) -> Self {
        if self.chans == 3 {
            let (s3, s2, s6) = (3.0f32.sqrt(), 2.0f32.sqrt(), 6.0f32.sqrt());
            for row in 0..self.rows {
                for col in 0..self.cols {
                    let y = self.get(col, row, 0);
                    let u = self.get(col, row, 1);
                    let v = self.get(col, row, 2);
                    self.set(col, row, 0, (s2 * y + s3 * u + v) / s6);
                    self.set(col, row, 1, (y - s2 * v) / s3);
                    self.set(col, row, 2, (s2 * y - s3 * u + v) / s6);
                }
            }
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

/// A single precision complex sample, the element of FFTW's `fftwf_complex`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Cf32 {
    re: f32,
    im: f32,
}

impl Cf32 {
    #[inline]
    fn mul(self, o: Cf32) -> Cf32 {
        Cf32 { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }

    /// `std::norm`: the modulus squared.
    #[inline]
    fn norm(self) -> f32 {
        self.re * self.re + self.im * self.im
    }
}

/// The factors of the transforms of one length, forward and inverse, level after level: each one
/// evaluated directly rather than accumulated (FFTW computes its own from cos / sin, and an
/// accumulated product drifts in single precision).
#[derive(Debug, Clone)]
struct Twiddles {
    tables: [Vec<Cf32>; 2],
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
                    out.push(Cf32 { re: a.cos(), im: a.sin() });
                }
                len <<= 1;
            }
            out
        };
        Self { tables: [table(-1.0), table(1.0)] }
    }
}

/// In place radix-2 transform of `buf` (length a power of two): forward for `inverse` false, the
/// inverse scaled by the length otherwise.
#[inline(always)]
fn fft_1d(buf: &mut [Cf32], tw: &Twiddles, inverse: bool) {
    let n = buf.len();
    if n <= 1 {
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
            buf.swap(i, j);
        }
    }
    let table = &tw.tables[usize::from(inverse)];
    let (mut len, mut at) = (2usize, 0usize);
    while len <= n {
        let half = len / 2;
        let level = &table[at..at + half];
        for block in buf.chunks_exact_mut(len) {
            let (lo, hi) = block.split_at_mut(half);
            for ((u, v), w) in lo.iter_mut().zip(hi.iter_mut()).zip(level) {
                let t = v.mul(*w);
                *v = Cf32 { re: u.re - t.re, im: u.im - t.im };
                *u = Cf32 { re: u.re + t.re, im: u.im + t.im };
            }
        }
        at += half;
        len <<= 1;
    }
    if inverse {
        let inv = 1.0 / n as f32;
        for v in buf {
            v.re *= inv;
            v.im *= inv;
        }
    }
}

/// The two dimensional transform of a square patch: `rows` transforms along the rows and
/// `columns` along the columns, which is what `fftwf_plan_dft_r2c_2d` does.
#[inline(always)]
fn fft_2d(buf: &mut [Cf32], n: usize, tw: &Twiddles, inverse: bool) {
    for r in 0..n {
        fft_1d(&mut buf[r * n..(r + 1) * n], tw, inverse);
    }
    let mut col = vec![Cf32::default(); n];
    for c in 0..n {
        for r in 0..n {
            col[r] = buf[r * n + c];
        }
        fft_1d(&mut col, tw, inverse);
        for r in 0..n {
            buf[r * n + c] = col[r];
        }
    }
}

/// `DftPatch`: a square patch held in space and in frequency, one plane per channel.
struct DftPatch {
    n: usize,
    chans: usize,
    space: Vec<f32>,
    freq: Vec<Cf32>,
    twiddles: Twiddles,
}

impl DftPatch {
    fn new(n: usize, chans: usize) -> Self {
        Self { n, chans, space: vec![0.0; n * n * chans], freq: vec![Cf32::default(); n * n * chans], twiddles: Twiddles::new(n) }
    }

    #[inline]
    fn set_space(&mut self, col: usize, row: usize, chan: usize, v: f32) {
        let i = (row * self.n + col) * self.chans + chan;
        self.space[i] = v;
    }

    #[inline]
    fn space(&self, col: usize, row: usize, chan: usize) -> f32 {
        self.space[(row * self.n + col) * self.chans + chan]
    }

    #[inline]
    fn freq(&self, col: usize, row: usize, chan: usize) -> Cf32 {
        self.freq[(row * self.n + col) * self.chans + chan]
    }

    #[inline]
    fn scale_freq(&mut self, col: usize, row: usize, chan: usize, k: f32) {
        let i = (row * self.n + col) * self.chans + chan;
        self.freq[i].re *= k;
        self.freq[i].im *= k;
    }

    /// `ToFreq`: every channel transformed, the frequency buffer replaced.
    #[allow(clippy::wrong_self_convention)]
    fn to_freq(&mut self) {
        let n = self.n;
        let chans = self.chans;
        let mut buf = vec![Cf32::default(); n * n];
        for chan in 0..chans {
            for (i, b) in buf.iter_mut().enumerate() {
                *b = Cf32 { re: self.space[i * chans + chan], im: 0.0 };
            }
            fft_2d(&mut buf, n, &self.twiddles, false);
            for (i, b) in buf.iter().enumerate() {
                self.freq[i * chans + chan] = *b;
            }
        }
    }

    /// `ToSpace`: every channel inverse transformed and divided by `rows * columns`.
    #[allow(clippy::wrong_self_convention)]
    fn to_space(&mut self) {
        let n = self.n;
        let chans = self.chans;
        let mut buf = vec![Cf32::default(); n * n];
        for chan in 0..chans {
            for (i, b) in buf.iter_mut().enumerate() {
                *b = self.freq[i * chans + chan];
            }
            fft_2d(&mut buf, n, &self.twiddles, true);
            for (i, b) in buf.iter().enumerate() {
                self.space[i * chans + chan] = b.re;
            }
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

    #[inline]
    fn add(&mut self, col: usize, row: usize, level: usize, v: f32) {
        if row < self.rows[level] && col < self.cols[level] {
            self.data[level][row * self.cols[level] + col] += v;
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
    fn increase_weights(&mut self, weights: &Img, row0: i32, col0: i32) {
        let firstrow = row0.max(0);
        let lastrow = (self.height as i32).min(row0 + weights.rows as i32) - 1;
        let firstcol = col0.max(0);
        let lastcol = (self.width as i32).min(col0 + weights.cols as i32) - 1;
        if firstrow > lastrow || firstcol > lastcol {
            return;
        }
        for row in firstrow..=lastrow {
            for col in firstcol..=lastcol {
                let v = weights.get((col - col0) as usize, (row - row0) as usize, 0);
                self.add(col as usize, row as usize, 0, v);
            }
        }
        for l in 1..self.num_levels {
            for row in (firstrow >> l)..=(lastrow >> l) {
                for col in (firstcol >> l)..=(lastcol >> l) {
                    let dc = (col << 1) as usize;
                    let dr = (row << 1) as usize;
                    let m = self.get(dc, dr, l - 1).min(self.get(dc + 1, dr, l - 1)).min(self.get(dc, dr + 1, l - 1)).min(self.get(
                        dc + 1,
                        dr + 1,
                        l - 1,
                    ));
                    self.set(col as usize, row as usize, l, m);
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
    while ntiles % rl != 0 {
        rl -= 1;
    }
    while ntiles % ru != 0 {
        ru += 1;
    }
    if ru * rl * columns > ntiles * rows { (rl, ntiles / rl) } else { (ru, ntiles / ru) }
}

/// `utils::SplitTiles`: the image cut in `tiling` tiles, each padded by `pad_before` /
/// `pad_after` pixels read outside the image through [`symmetric_coordinate`].
fn split_tiles(src: &Img, pad_before: i32, pad_after: i32, tiling: (usize, usize)) -> Vec<Img> {
    let mut result = Vec::with_capacity(tiling.0 * tiling.1);
    for tr in 0..tiling.0 {
        let rstart = (src.rows * tr / tiling.0) as i32 - pad_before;
        let rend = (src.rows * (tr + 1) / tiling.0) as i32 + pad_after;
        for tc in 0..tiling.1 {
            let cstart = (src.cols * tc / tiling.1) as i32 - pad_before;
            let cend = (src.cols * (tc + 1) / tiling.1) as i32 + pad_after;
            let mut tile = Img::new((rend - rstart) as usize, (cend - cstart) as usize, src.chans);
            for row in rstart..rend {
                for col in cstart..cend {
                    for ch in 0..src.chans {
                        let srow = symmetric_coordinate(row, src.rows as i32);
                        let scol = symmetric_coordinate(col, src.cols as i32);
                        tile.set((col - cstart) as usize, (row - rstart) as usize, ch, src.get(scol, srow, ch));
                    }
                }
            }
            result.push(tile);
        }
    }
    result
}

/// `utils::MergeTiles`: the tiles accumulated back into the image with the padded margins
/// averaged, the weight of every pixel normalising it.
fn merge_tiles(tiles: &[(Img, Img)], shape: (usize, usize), pad_before: i32, pad_after: i32, tiling: (usize, usize)) -> Img {
    let channels = tiles.first().map(|t| t.0.chans).unwrap_or(1);
    let mut result = Img::new(shape.0, shape.1, channels);
    let mut weights = Img::new(shape.0, shape.1, 1);
    let mut index = 0usize;
    for tr in 0..tiling.0 {
        let rstart = (shape.0 * tr / tiling.0) as i32 - pad_before;
        let rend = (shape.0 * (tr + 1) / tiling.0) as i32 + pad_after;
        for tc in 0..tiling.1 {
            let cstart = (shape.1 * tc / tiling.1) as i32 - pad_before;
            let cend = (shape.1 * (tc + 1) / tiling.1) as i32 + pad_after;
            if let Some((out, w)) = tiles.get(index) {
                for row in rstart.max(0)..rend.min(shape.0 as i32) {
                    for col in cstart.max(0)..cend.min(shape.1 as i32) {
                        let (tr_, tc_) = ((row - rstart) as usize, (col - cstart) as usize);
                        for ch in 0..channels {
                            result.add(col as usize, row as usize, ch, out.get(tc_, tr_, ch));
                        }
                        weights.add(col as usize, row as usize, 0, w.get(tc_, tr_, 0));
                    }
                }
            }
            index += 1;
        }
    }
    for row in 0..shape.0 {
        for col in 0..shape.1 {
            let w = weights.get(col, row, 0);
            for ch in 0..channels {
                // A pixel the tiles never reach would be 0/0 in the reference; it cannot happen
                // with the tiling `compute_tiling` returns (it is guarded instead).
                let v = result.get(col, row, ch);
                result.set(col, row, ch, if w > 0.0 { v / w } else { v });
            }
        }
    }
    result
}

// ----------------------------------------------------------------------------- the block

/// `ExtractPatch`: the `s x s` window of `src` whose upper left pixel is `(pr, pc)`.
#[inline(always)]
fn extract_patch(src: &Img, pr: usize, pc: usize, dst: &mut Img) {
    let row_elems = dst.cols * dst.chans;
    let src_stride = src.cols * src.chans;
    let col_off = pc * src.chans;
    for row in 0..dst.rows {
        let s_off = (pr + row) * src_stride + col_off;
        let d_off = row * row_elems;
        dst.data[d_off..d_off + row_elems].copy_from_slice(&src.data[s_off..s_off + row_elems]);
    }
}

/// `BilateralWeight`: the bilateral weights of a patch around its centre, `fastexp` of the range
/// term divided by `gamma_r_sigma2` plus the spatial term divided by `2 sigma_s^2`.
#[inline(always)]
fn bilateral_weight(g: &Img, k: &mut Img, r: i32, gamma_r_sigma2: f32, sigma_s2: f32) {
    for row in 0..g.rows {
        for col in 0..g.cols {
            let mut x = 0.0f32;
            for chan in 0..g.chans {
                let y = g.get(col, row, chan) - g.get(r as usize, r as usize, chan);
                x += y * y;
            }
            x /= gamma_r_sigma2;
            let dr = row as i32 - r;
            let dc = col as i32 - r;
            x += (dr * dr + dc * dc) as f32 / (2.0 * sigma_s2);
            k.set(col, row, 0, fastexp(-x));
        }
    }
}

/// `ComputeRegressionPlane`: the least squares plane through the patch, each channel on its own,
/// weighted by the bilateral window of `k`.
#[inline(always)]
fn compute_regression_plane(y: &Img, g: &Img, k: &Img, r: i32, reg_plane: &mut [(f32, f32)]) {
    let epsilon = 0.0001f32;
    let (mut a, mut b, mut c) = (0.0f32, 0.0f32, 0.0f32);
    for row in 0..y.rows {
        for col in 0..y.cols {
            let kv = k.get(col, row, 0);
            let dr = row as i32 - r;
            let dc = col as i32 - r;
            a += (dr * dr) as f32 * kv;
            b += (dr * dc) as f32 * kv;
            c += (dc * dc) as f32 * kv;
        }
    }
    let det = a * c - b * b;
    if det.abs() < epsilon {
        reg_plane.fill((0.0, 0.0));
        return;
    }
    for (chan, plane) in reg_plane.iter_mut().enumerate() {
        let (mut d, mut e) = (0.0f32, 0.0f32);
        let central = g.get(r as usize, r as usize, chan);
        for row in 0..y.rows {
            for col in 0..y.cols {
                let kv = k.get(col, row, 0);
                let dr = row as i32 - r;
                let dc = col as i32 - r;
                let v = y.get(col, row, chan) - central;
                d += dr as f32 * v * kv;
                e += dc as f32 * v * kv;
            }
        }
        *plane = ((c * d - b * e) / det, (a * e - b * d) / det);
    }
}

/// `SubtractPlane`: the fitted plane removed from every channel of the patch.
#[inline(always)]
fn subtract_plane(r: i32, reg_plane: &[(f32, f32)], y: &mut Img) {
    for row in 0..y.rows {
        for col in 0..y.cols {
            for (chan, plane) in reg_plane.iter().enumerate() {
                let v = y.get(col, row, chan) - plane.0 * (row as i32 - r) as f32 - plane.1 * (col as i32 - r) as f32;
                y.set(col, row, chan, v);
            }
        }
    }
}

/// `ModifyPatch`: the patch shrunk towards the weighted mean of the window, kept in the space
/// buffer of `modified`; `average` receives that mean per channel.
#[inline(always)]
fn modify_patch(patch: &Img, k: &Img, modified: &mut DftPatch, mut average: Option<&mut [f32]>) {
    let weight = k.sum();
    if weight == 0.0 {
        return;
    }
    for chan in 0..patch.chans {
        let mut avg = 0.0f32;
        for row in 0..patch.rows {
            for col in 0..patch.cols {
                avg += k.get(col, row, 0) * patch.get(col, row, chan);
            }
        }
        avg /= weight;
        for row in 0..patch.rows {
            for col in 0..patch.cols {
                let kv = k.get(col, row, 0);
                modified.set_space(col, row, chan, kv * patch.get(col, row, chan) + (1.0 - kv) * avg);
            }
        }
        if let Some(avg_out) = average.as_deref_mut() {
            avg_out[chan] = avg;
        }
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

    let mut y = Img::new(s, s, chans);
    let mut g = Img::new(s, s, chans);
    let mut k_reg = Img::new(s, s, 1);
    let mut k = Img::new(s, s, 1);
    let mut y_m = DftPatch::new(s, chans);
    let mut g_m = DftPatch::new(s, chans);
    let mut reg_plane = vec![(0.0f32, 0.0f32); chans];
    let mut yt = vec![0.0f32; chans];
    let mut agg_weights = WeightMap::new(guide.rows - s + 1, guide.cols - s + 1);
    let mut output = Img::new(guide.rows, guide.cols, chans);
    let mut weights = Img::new(guide.rows, guide.cols, 1);
    let mut patches = 0usize;

    while agg_weights.minimum() < o.threshold {
        let (pr, pc) = agg_weights.find_minimum();
        patches += 1;
        extract_patch(noisy, pr, pc, &mut y);
        extract_patch(guide, pr, pc, &mut g);
        bilateral_weight(&g, &mut k_reg, r, gamma_rr_sigma2, sigma_sr2);
        compute_regression_plane(&y, &g, &k_reg, r, &mut reg_plane);
        subtract_plane(r, &reg_plane, &mut y);
        subtract_plane(r, &reg_plane, &mut g);
        bilateral_weight(&g, &mut k, r, gamma_r_sigma2, sigma_s2);
        if k.sum() < 10.0 {
            for v in &mut k.data {
                *v *= *v;
            }
            for row in 0..s {
                for col in 0..s {
                    let kv = k.get(col, row, 0);
                    for (chan, plane) in reg_plane.iter().enumerate() {
                        let v = (g.get(col, row, chan) + plane.0 * (row as i32 - r) as f32 + plane.1 * (col as i32 - r) as f32) * kv;
                        output.add(col + pc, row + pr, chan, v);
                    }
                    weights.add(col + pc, row + pr, 0, kv);
                }
            }
        } else {
            modify_patch(&y, &k, &mut y_m, Some(&mut yt));
            modify_patch(&g, &k, &mut g_m, None);
            y_m.to_freq();
            g_m.to_freq();
            let mut sigma_f2 = 0.0f32;
            for &kv in &k.data {
                sigma_f2 += kv * kv;
            }
            sigma_f2 *= sigma2;
            for row in 0..s {
                for col in 0..s {
                    if row == 0 && col == 0 {
                        continue;
                    }
                    for chan in 0..chans {
                        let x = g_m.freq(col, row, chan).norm() / sigma_f2;
                        let gain = fastexp(-0.8f32 / x);
                        y_m.scale_freq(col, row, chan, gain);
                    }
                }
            }
            y_m.to_space();
            for row in 0..s {
                for col in 0..s {
                    for chan in 0..chans {
                        let pij = (row as i32 - r) as f32 * reg_plane[chan].0 + (col as i32 - r) as f32 * reg_plane[chan].1;
                        let kij = k.get(col, row, 0);
                        let v = (y_m.space(col, row, chan) - (1.0 - kij) * yt[chan] + pij * kij) * kij;
                        output.add(col + pc, row + pr, chan, v);
                    }
                    let kv = k.get(col, row, 0);
                    k.set(col, row, 0, kv * kv);
                    let kv2 = k.get(col, row, 0);
                    weights.add(col + pc, row + pr, 0, kv2);
                }
            }
        }
        agg_weights.increase_weights(&k, pr as i32 - r, pc as i32 - r);
    }
    (output, weights, patches)
}

/// DA3D on a whole image: `da3d::DA3D`.
///
/// `noisy` is the image before the denoising, `guide` the denoised one, both planar. `threads` is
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
    if sigma <= 0.0 || !sigma.is_finite() || w == 0 || h == 0 || chans == 0 || noisy.len() < n || guide.len() < n {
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

    let mut noisy_img = Img::new(h, w, chans);
    let mut guide_img = Img::new(h, w, chans);
    for c in 0..chans {
        crate::parx::simd(|| {
            for i in 0..w * h {
                noisy_img.data[i * chans + c] = noisy[c * w * h + i];
                guide_img.data[i * chans + c] = guide[c * w * h + i];
            }
        });
    }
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
    let blocks: Vec<(Img, Img, usize)> = {
        use rayon::prelude::*;
        noisy_t.par_iter().zip(guide_t.par_iter()).map(|(tn, tg)| crate::parx::simd(|| da3d_block(tn, tg, sigma, &o))).collect()
    };
    let mut results = Vec::with_capacity(blocks.len());
    for (out, weights, patches) in blocks {
        report.patches += patches;
        results.push((out, weights));
    }
    let merged = merge_tiles(&results, (h, w), o.r, s as i32 - o.r - 1, (tr, tc)).color_transform_inverse();
    let out_chans = merged.chans;
    let mut out = vec![0.0f32; n];
    for c in 0..chans {
        // a monochrome result is replicated over the channels of the input (the reference
        // copies a one channel buffer with the length of the colour one)
        let src_c = if out_chans == 1 { 0 } else { c };
        crate::parx::simd(|| {
            for i in 0..w * h {
                out[c * w * h + i] = merged.data[i * out_chans + src_c];
            }
        });
    }
    (out, report)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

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
        let mut p = DftPatch::new(n, 2);
        for row in 0..n {
            for col in 0..n {
                p.set_space(col, row, 0, (row * n + col) as f32 * 0.01);
                p.set_space(col, row, 1, if (row + col) % 2 == 0 { 0.5 } else { -0.5 });
            }
        }
        let orig = p.space.clone();
        p.to_freq();
        p.to_space();
        for (a, b) in p.space.iter().zip(orig.iter()) {
            assert!((a - b).abs() < 1e-5, "{a} vs {b}");
        }
        let mut flat = DftPatch::new(n, 1);
        for row in 0..n {
            for col in 0..n {
                flat.set_space(col, row, 0, 0.25);
            }
        }
        flat.to_freq();
        assert!((flat.freq(0, 0, 0).re - 0.25 * (n * n) as f32).abs() < 1e-4);
        for row in 0..n {
            for col in 0..n {
                if row != 0 || col != 0 {
                    assert!(flat.freq(col, row, 0).norm() < 1e-6, "{row},{col}");
                }
            }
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
        for v in img.data.chunks_exact_mut(3) {
            v[0] = 0.25;
            v[1] = 0.25;
            v[2] = 0.25;
        }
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
