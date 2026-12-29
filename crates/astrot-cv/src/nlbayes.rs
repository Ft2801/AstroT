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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

/// Dimensions of a channel-planar float image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NlbImageSize {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
}

impl NlbImageSize {
    #[inline]
    fn wh(&self) -> usize {
        self.width * self.height
    }
    #[inline]
    fn whc(&self) -> usize {
        self.wh() * self.channels
    }
}

/// Parameters of one NL-Bayes step (`nlbParams` of NlBayes.h).
#[derive(Debug, Clone)]
pub struct NlbParams {
    pub sigma: f32,
    pub size_patch: usize,
    pub n_similar_patches: usize,
    pub size_search_window: usize,
    pub boundary: usize,
    pub offset: usize,
    pub use_homogeneous_area: bool,
    pub gamma: f32,
    pub beta: f32,
    pub tau: f32,
    pub is_first_step: bool,
    pub do_paste_boost: bool,
}

/// `initializeNlbParameters` of NlBayes.cpp, with the exact threshold structure.
pub fn initialize_nlb_parameters(sigma: f32, size: NlbImageSize, use_area1: bool, use_area2: bool) -> (NlbParams, NlbParams) {
    let (size_patch1, size_patch2, n_sim1, n_sim2, beta1, beta2);
    if size.channels == 1 {
        size_patch1 = if sigma < 30.0 { 5 } else { 7 };
        size_patch2 = 5;
        n_sim1 = if sigma < 10.0 {
            35
        } else if sigma < 30.0 {
            45
        } else if sigma < 80.0 {
            90
        } else {
            100
        };
        n_sim2 = if sigma < 20.0 {
            15
        } else if sigma < 40.0 {
            25
        } else if sigma < 80.0 {
            30
        } else {
            45
        };
        beta1 = if sigma < 15.0 {
            1.1
        } else if sigma < 70.0 {
            1.0
        } else {
            0.9
        };
        beta2 = if sigma < 15.0 {
            1.1
        } else if sigma < 35.0 {
            1.0
        } else {
            0.9
        };
    } else {
        size_patch1 = if sigma < 20.0 {
            3
        } else if sigma < 50.0 {
            5
        } else {
            7
        };
        size_patch2 = if sigma < 50.0 {
            3
        } else if sigma < 70.0 {
            5
        } else {
            7
        };
        n_sim1 = size_patch1 * size_patch1 * 3;
        n_sim2 = size_patch2 * size_patch2 * 3;
        beta1 = 1.0;
        beta2 = if sigma < 50.0 { 1.2 } else { 1.0 };
    }
    let mut step1 = NlbParams {
        sigma,
        size_patch: size_patch1,
        n_similar_patches: n_sim1,
        size_search_window: 0,
        boundary: 0,
        offset: size_patch1 / 2,
        use_homogeneous_area: use_area1,
        gamma: 1.05,
        beta: beta1,
        tau: 0.0,
        is_first_step: true,
        do_paste_boost: true,
    };
    let mut step2 = NlbParams {
        sigma,
        size_patch: size_patch2,
        n_similar_patches: n_sim2,
        size_search_window: 0,
        boundary: 0,
        offset: size_patch2 / 2,
        use_homogeneous_area: use_area2,
        gamma: 1.05,
        beta: beta2,
        tau: 16.0 * (size_patch2 * size_patch2 * size.channels) as f32,
        is_first_step: false,
        do_paste_boost: true,
    };
    let mut sw1 = step1.n_similar_patches / 2;
    if sw1.is_multiple_of(2) {
        sw1 += 1;
    }
    step1.size_search_window = sw1;
    let mut sw2 = step2.n_similar_patches / 2;
    if sw2.is_multiple_of(2) {
        sw2 += 1;
    }
    step2.size_search_window = sw2;
    step1.boundary = (1.5f32 * sw1 as f32) as usize;
    step2.boundary = (1.5f32 * sw2 as f32) as usize;
    (step1, step2)
}

/// `sanitize` of NlBayes.cpp: NaN/inf repaired from the previous pixel (row wrap goes up
/// one row, first pixel gets EPSILON), values below zero become EPSILON. Port note: the
/// reference `error` counter is sticky once set (every later pixel is "repaired"), the
/// loop reproduces that literally.
pub fn sanitize(out: &mut [f32], size: NlbImageSize) {
    const EPSILON: f32 = 1.0e-29;
    // without a sample to repair each one stands by itself
    if crate::parx::count(out, |v| !v.is_finite()) == 0 {
        crate::parx::each_mut(out, |v| *v = if *v < 0.0 { EPSILON } else { *v });
        return;
    }
    let mut error = false;
    for i in 0..out.len() {
        let x = i % size.width;
        if out[i].is_nan() || out[i].is_infinite() {
            error = true;
        }
        if error {
            if i == 0 {
                out[i] = EPSILON;
            } else if x < size.width - 1 {
                out[i] = out[i - 1];
            } else if x == 0 {
                out[i] = out[i - size.width];
            }
        }
        if out[i] < 0.0 {
            out[i] = EPSILON.max(out[i]);
        }
    }
}

/// `transformColorSpace` of Utilities.cpp: no-op for mono; RGB<->YUV (orthonormal) and
/// the 4-channel Gr-R-B-Gb form for CFA work. Channel-planar layout.
pub fn transform_color_space(im: &mut [f32], size: NlbImageSize, forward: bool) {
    if size.channels == 1 {
        return;
    }
    let wh = size.wh();
    let (first, rest) = im.split_at_mut(wh);
    let (second, rest) = rest.split_at_mut(wh);
    if size.channels == 3 {
        let a = 1.0f32 / 3.0f32.sqrt();
        let b = 1.0f32 / 2.0f32.sqrt();
        if forward {
            let c = 2.0 * a * 2.0f32.sqrt();
            crate::parx::each_mut_enum3(first, second, rest, |_, x, y, z| {
                let (red, green, blue) = (*x, *y, *z);
                *x = a * (red + green + blue);
                *y = b * (red - blue);
                *z = c * (0.25 * red - 0.5 * green + 0.25 * blue);
            });
        } else {
            let c = a / b;
            crate::parx::each_mut_enum3(first, second, rest, |_, x, y, z| {
                let (l, u, v) = (*x, *y, *z);
                *x = a * l + b * u + c * 0.5 * v;
                *y = a * l - c * v;
                *z = a * l - b * u + c * 0.5 * v;
            });
        }
        return;
    }
    let (third, fourth) = rest.split_at_mut(wh);
    let a = 0.5f32;
    let b = 1.0f32 / 2.0f32.sqrt();
    let planes = first.iter_mut().zip(second).zip(third).zip(fourth);
    for (((gr, rr), bb), gb) in planes {
        let (p, q, r, s) = (*gr, *rr, *bb, *gb);
        if forward {
            *gr = a * (p + q + r + s);
            *rr = b * (q - r);
            *bb = a * (-p + q + r - s);
            *gb = b * (-p + s);
        } else {
            *gr = a * p - a * r - b * s;
            *rr = a * p + b * q + a * r;
            *bb = a * p - b * q + a * r;
            *gb = a * p - a * r + b * s;
        }
    }
}

/// `determineFactor` of Utilities.cpp: n = a*b with a,b as close as possible, a >= b.
fn determine_factor(n: usize) -> (usize, usize) {
    if n == 1 {
        return (1, 1);
    }
    let mut b = 2;
    while !n.is_multiple_of(b) {
        b += 1;
    }
    let mut a = n / b;
    let mut b2 = b;
    if b2 > a {
        a = b2;
        b2 = n / a;
    }
    (a, b2)
}

/// Position `i` past the end of a side of `n` samples, mirrored back into it; a border wider than
/// the side is mirrored as many times as it takes.
fn mirrored(i: usize, n: usize) -> usize {
    let k = i % (2 * n);
    if k < n { k } else { 2 * n - k - 1 }
}

/// The place of every sample of the parts of a side of `n` samples: the side is filled up to a whole
/// number of parts (mirrored past its end, `addBoundary` of LibImages.cpp), a mirrored border of
/// `boundary` samples goes around it (`symetrizeImage`) and every part takes its own with the border
/// (`subDivide`). A sample past a border wider than the side has no place: it is zero.
fn parts_of(n: usize, parts: usize, boundary: usize) -> (Vec<Vec<Option<usize>>>, usize) {
    let long = (n as f32 / parts as f32).ceil() as usize;
    let whole = long * parts + 2 * boundary;
    let mut place = vec![None; whole];
    for i in 0..long * parts {
        place[boundary + i] = Some(if i < n { i } else { mirrored(i, n) });
    }
    for i in 0..boundary {
        place[i] = place[2 * boundary - i - 1];
        place[whole - i - 1] = place[whole - 2 * boundary + i];
    }
    ((0..parts).map(|p| place[p * long..][..long + 2 * boundary].to_vec()).collect(), long)
}

/// The parts an image is worked out in, `nb` of them, each with the samples around it.
struct Parts {
    rows: Vec<Vec<Option<usize>>>,
    columns: Vec<Vec<Option<usize>>>,
    /// The size of a part without the samples around it.
    long: (usize, usize),
    boundary: usize,
    image: NlbImageSize,
}

impl Parts {
    fn new(image: NlbImageSize, boundary: usize, nb: usize) -> Self {
        let (across, down) = determine_factor(nb);
        let (columns, wide) = parts_of(image.width, across, boundary);
        let (rows, high) = parts_of(image.height, down, boundary);
        Self { rows, columns, long: (wide, high), boundary, image }
    }

    /// The size of a part with the samples around it.
    fn size(&self) -> NlbImageSize {
        let (wide, high) = self.long;
        NlbImageSize { width: wide + 2 * self.boundary, height: high + 2 * self.boundary, channels: self.image.channels }
    }

    /// The part `n` of `im`.
    fn cut(&self, im: &[f32], n: usize) -> Vec<f32> {
        let (rows, columns) = (&self.rows[n / self.columns.len()], &self.columns[n % self.columns.len()]);
        let mut out = Vec::with_capacity(self.size().whc());
        for plane in im.chunks_exact(self.image.wh()) {
            for y in rows {
                match y.map(|y| &plane[y * self.image.width..][..self.image.width]) {
                    Some(row) => out.extend(columns.iter().map(|x| x.map_or(0.0, |x| row[x]))),
                    None => out.resize(out.len() + columns.len(), 0.0),
                }
            }
        }
        out
    }

    /// Runs `work` over every part, as many at once as there are cores, and puts their middles back
    /// together (`subBuild`).
    fn run(&self, work: impl Fn(usize) -> Vec<f32> + Sync + Send) -> Vec<f32> {
        let (size, (wide, high), b) = (self.size(), self.long, self.boundary);
        let done = crate::parx::task_range(self.rows.len() * self.columns.len(), |n| {
            let part = work(n);
            let mut middle = Vec::with_capacity(wide * high * size.channels);
            for plane in part.chunks_exact(size.wh()) {
                for row in plane.chunks_exact(size.width).skip(b).take(high) {
                    middle.extend_from_slice(&row[b..b + wide]);
                }
            }
            middle
        });
        let NlbImageSize { width, height, .. } = self.image;
        let mut out = vec![0.0f32; self.image.whc()];
        crate::parx::chunks_mut_enum(&mut out, width, |r, row| {
            let (c, y) = (r / height, r % height);
            for (q, row) in row.chunks_mut(wide).enumerate() {
                let part = &done[y / high * self.columns.len() + q];
                row.copy_from_slice(&part[(c * high + y % high) * wide..][..row.len()]);
            }
        });
        out
    }
}

// ----------------------------------------------------------------------------
// LibMatrix.cpp
//
// The matrices are kept by rows of a whole number of blocks of LANES samples: every sum runs in the
// order of the reference, several of them side by side.
// ----------------------------------------------------------------------------

/// The sums worked out side by side.
const LANES: usize = 32;

/// The samples a row of `n` takes.
const fn stride_of(n: usize) -> usize {
    n.next_multiple_of(LANES)
}

/// The block of samples of `s` from `at` on.
#[inline(always)]
fn lanes(s: &[f32], at: usize) -> &[f32] {
    &s[at..at + LANES]
}

/// `inverseMatrix`: the inverse of a symmetric positive definite matrix `n` x `n` in place, through
/// its Cholesky factors, in the operation order of the ccmath-derived reference. Only the part above
/// the diagonal is read. Returns `false` when a pivot is not positive (`EXIT_FAILURE`).
#[inline(always)]
fn inverse_matrix(mat: &mut [f32], n: usize, scratch: &mut Vec<f32>) -> bool {
    let stride = stride_of(n);
    scratch.clear();
    scratch.resize((n + 2) * stride, 0.0);
    let (turned, rest) = scratch.split_at_mut(n * stride);
    let (sum, inverse) = rest.split_at_mut(stride);
    // the factor, its transpose in the rows
    for j in 0..n {
        let (above, own) = mat.split_at_mut(j * stride);
        let own = &mut own[..stride];
        let mut pivot = own[j];
        for r in 0..j {
            pivot -= above[r * stride + j] * above[r * stride + j];
        }
        if pivot <= 0.0 {
            return false;
        }
        let pivot = pivot.sqrt();
        inverse[j] = 1.0 / pivot;
        let from = (j + 1) / LANES * LANES;
        for at in (from..stride).step_by(LANES) {
            let mut z = [0.0f32; LANES];
            for r in 0..j {
                let k = above[r * stride + j];
                z.iter_mut().zip(lanes(above, r * stride + at)).for_each(|(z, v)| *z += k * v);
            }
            for (v, z) in own[at..at + LANES].iter_mut().zip(&z) {
                *v = (*v - z) / pivot;
            }
        }
        own[j] = pivot;
    }
    // the inverse of the factor, a row at a time
    for i in 0..n {
        sum.fill(0.0);
        for m in i..n {
            let v = if m == i { inverse[i] } else { sum[m] * inverse[m] };
            let row = &mat[m * stride..(m + 1) * stride];
            let from = (m + 1) / LANES * LANES;
            for (s, u) in sum[from..].iter_mut().zip(&row[from..]) {
                *s -= v * u;
            }
            turned[m * stride + i] = v;
        }
        for m in i..n {
            mat[i * stride + m] = turned[m * stride + i];
        }
    }
    // the product of the inverse of the factor and its transpose
    for i in 0..n {
        sum.fill(0.0);
        for k in i..n {
            let v = mat[i * stride + k];
            let to = (k + 1).next_multiple_of(LANES);
            for (s, t) in sum[..to].iter_mut().zip(&turned[k * stride..]) {
                *s += v * t;
            }
        }
        mat[i * stride + i..i * stride + n].copy_from_slice(&sum[i..n]);
    }
    for i in 0..n {
        for j in 0..i {
            mat[i * stride + j] = mat[j * stride + i];
        }
    }
    true
}

/// `covarianceMatrix` of LibMatrix.cpp for the patches of `group`, one a row: the part above the
/// diagonal.
#[inline(always)]
fn covariance_matrix(group: &[f32], cov: &mut [f32], n: usize) {
    let stride = stride_of(n);
    let coef = 1.0f32 / (group.len() / stride) as f32;
    for i in 0..n {
        for at in (i / LANES * LANES..stride).step_by(LANES) {
            let mut sum = [0.0f32; LANES];
            for patch in group.chunks_exact(stride) {
                let v = patch[i];
                sum.iter_mut().zip(lanes(patch, at)).for_each(|(s, p)| *s += v * p);
            }
            for (c, s) in cov[i * stride + at..][..LANES].iter_mut().zip(&sum) {
                *c = s * coef;
            }
        }
    }
}

/// `centerData`: the mean of the patches, taken away from each of them.
#[inline(always)]
fn center_data(group: &mut [f32], mean: &mut [f32]) {
    let stride = mean.len();
    let inv = 1.0f32 / (group.len() / stride) as f32;
    mean.fill(0.0);
    for patch in group.chunks_exact(stride) {
        mean.iter_mut().zip(patch).for_each(|(m, v)| *m += v);
    }
    mean.iter_mut().for_each(|m| *m *= inv);
    for patch in group.chunks_exact_mut(stride) {
        patch.iter_mut().zip(&*mean).for_each(|(v, m)| *v -= m);
    }
}

/// The estimate of the patches of `noisy` (their mean taken away): each one less `diag` times its
/// product with the symmetric matrix `inverse` (`productMatrix`), and the mean put back.
#[inline(always)]
fn estimate(noisy: &mut [f32], inverse: &[f32], mean: &[f32], n: usize, diag: f32) {
    let stride = stride_of(n);
    let mut product = [0.0f32; 256];
    for patch in noisy.chunks_exact_mut(stride) {
        for at in (0..stride).step_by(LANES) {
            let mut sum = [0.0f32; LANES];
            for (k, v) in patch[..n].iter().enumerate() {
                sum.iter_mut().zip(lanes(inverse, k * stride + at)).for_each(|(s, m)| *s += m * v);
            }
            product[at..at + LANES].copy_from_slice(&sum);
        }
        for ((v, p), m) in patch.iter_mut().zip(&product).zip(mean) {
            *v = (*v - diag * p) + m;
        }
    }
}

// ----------------------------------------------------------------------------
// NlBayes.cpp processing
//
// The patches of a group lie one a row, its samples channel after channel, each row of a whole number
// of blocks of LANES samples.
// ----------------------------------------------------------------------------

/// What the groups of a part are worked out in.
struct Groups {
    mean: Vec<f32>,
    matrix: Vec<f32>,
    scratch: Vec<f32>,
    flat: Vec<f32>,
}

impl Groups {
    /// For patches of `n` samples.
    fn new(n: usize) -> Self {
        let stride = stride_of(n);
        Self { mean: vec![0.0; stride], matrix: vec![0.0; n * stride], scratch: Vec::new(), flat: Vec::new() }
    }

    /// `computeBayesEstimateStep1` for one channel: the covariance of the centred patches, inverted,
    /// takes their noise away.
    #[inline(always)]
    fn first_estimate(&mut self, group: &mut [f32], n: usize, diag: f32) {
        let stride = stride_of(n);
        center_data(group, &mut self.mean);
        covariance_matrix(group, &mut self.matrix, n);
        // A channel that holds next to nothing beside the noise is flat: a mono frame with a tint
        // has such a colour channel, whose rounding the inverse would blow up. It stays as it is.
        let trace: f32 = (0..n).map(|k| self.matrix[k * stride + k]).sum();
        if trace > diag * n as f32 * 1.0e-6 && inverse_matrix(&mut self.matrix, n, &mut self.scratch) {
            estimate(group, &self.matrix, &self.mean, n, diag);
        } else {
            put_back(group, &self.mean);
        }
    }

    /// `computeBayesEstimateStep2`: the covariance of the first estimate takes the noise away from the
    /// patches. The result lands in `basic`.
    #[inline(always)]
    fn second_estimate(&mut self, noisy: &mut [f32], basic: &mut [f32], n: usize, diag: f32) {
        let stride = stride_of(n);
        center_data(basic, &mut self.mean);
        center_data(noisy, &mut self.mean);
        covariance_matrix(basic, &mut self.matrix, n);
        for k in 0..n {
            self.matrix[k * stride + k] += diag;
        }
        if inverse_matrix(&mut self.matrix, n, &mut self.scratch) {
            estimate(noisy, &self.matrix, &self.mean, n, diag);
            basic.copy_from_slice(noisy);
        } else {
            put_back(basic, &self.mean);
        }
    }

    /// The samples of `group` as the reference lays them out: one sample of every patch, then the next.
    #[inline(always)]
    fn flatten(&mut self, group: &[f32], n: usize) {
        self.flat.clear();
        for k in 0..n {
            self.flat.extend(group.chunks_exact(stride_of(n)).map(|patch| patch[k]));
        }
    }

    /// `computeHomogeneousAreaStep2`: a group that holds nothing but noise becomes flat. The mean and the
    /// deviation of a channel run over the samples as the reference counts them, `n` for a patch, in
    /// its own layout.
    #[inline(always)]
    fn even_out(&mut self, noisy: &[f32], basic: &mut [f32], sp2: usize, chnls: usize, threshold: f32) -> bool {
        let n = sp2 * chnls;
        self.flatten(noisy, n);
        let even = compute_std_deviation(&self.flat, sp2, self.flat.len() / n, chnls) < threshold;
        if !even {
            return false;
        }
        self.flatten(basic, n);
        let count = self.flat.len() / n;
        for c in 0..chnls {
            let mut mean = 0.0f32;
            for patch in self.flat.chunks_exact(n) {
                for v in &patch[c * sp2..][..sp2] {
                    mean += v;
                }
            }
            mean /= (sp2 * count) as f32;
            for patch in self.flat.chunks_exact_mut(n) {
                patch[c * sp2..][..sp2].fill(mean);
            }
        }
        for (p, patch) in basic.chunks_exact_mut(stride_of(n)).enumerate() {
            for (k, v) in patch[..n].iter_mut().enumerate() {
                *v = self.flat[k * count + p];
            }
        }
        true
    }
}

/// The mean of the patches added to each of them.
#[inline(always)]
fn put_back(group: &mut [f32], mean: &[f32]) {
    for patch in group.chunks_exact_mut(mean.len()) {
        patch.iter_mut().zip(mean).for_each(|(v, m)| *v += m);
    }
}

/// `computeStdDeviation`: Bessel-corrected variance per channel, averaged over channels
/// (the reference returns this "sigma" without the root, exactly as in Utilities.cpp).
#[inline(always)]
fn compute_std_deviation(set: &[f32], sp: usize, n_simp: usize, n_channels: usize) -> f32 {
    // the channels side by side: each sum waits for its own last term, not for those of the others
    let (mut mean, mut square) = ([0.0f32; 4], [0.0f32; 4]);
    for patch in set.chunks_exact(sp * n_channels).take(n_simp) {
        for k in 0..sp {
            for (c, (mean, square)) in mean.iter_mut().zip(&mut square).enumerate().take(n_channels) {
                let value = patch[k + c * sp];
                *mean += value;
                *square += value * value;
            }
        }
    }
    let mut sigma = 0.0f32;
    for (mean, square) in mean.iter().zip(&square).take(n_channels) {
        sigma += variance(*mean, *square, sp * n_simp);
    }
    sigma / n_channels as f32
}

/// The variance of `n` samples, from their sum and that of their squares.
#[inline(always)]
fn variance(sum: f32, squares: f32, n: usize) -> f32 {
    (squares - sum * sum / n as f32) / (n - 1) as f32
}

/// `computeHomogeneousAreaStep1`: the group of every channel becomes flat when they hold nothing but
/// noise.
#[inline(always)]
fn even_out_first(groups: &mut [Vec<f32>], n: usize, threshold: f32) -> bool {
    let stride = stride_of(n);
    let count = groups.first().map_or(0, |g| g.len() / stride);
    let (mut sum, mut squares) = ([0.0f32; 4], [0.0f32; 4]);
    for k in 0..n {
        for p in 0..count {
            for (g, (sum, squares)) in groups.iter().zip(sum.iter_mut().zip(&mut squares)) {
                let v = g[p * stride + k];
                *sum += v;
                *squares += v * v;
            }
        }
    }
    let samples = n * count;
    let mut deviation = 0.0f32;
    for (sum, squares) in sum.iter().zip(&squares).take(groups.len()) {
        deviation += variance(*sum, *squares, samples);
    }
    let even = deviation < threshold;
    if even {
        for (g, sum) in groups.iter_mut().zip(&sum) {
            g.fill(sum / samples as f32);
        }
    }
    even
}

// ---------------------------------------------------------------------------
// Exact libstdc++ partial_sort emulation (stl_heap.h): make_heap + heap_select
// + sort_heap with the pair comparator on `.first` only, like `comparaisonFirst`.
// The C++ reference's patch selection order on equal distances is whatever these
// heap operations produce; replicating them keeps the groups bit-reproducible.
// ---------------------------------------------------------------------------

fn comp_first(a: &(f32, usize), b: &(f32, usize)) -> bool {
    a.0 < b.0
}

fn push_heap(heap: &mut [(f32, usize)], hole_index: usize, top_index: usize, value: (f32, usize)) {
    let mut hole = hole_index;
    let mut parent = (hole.wrapping_sub(1)) / 2;
    while hole > top_index && comp_first(&heap[parent], &value) {
        heap[hole] = heap[parent];
        hole = parent;
        parent = (hole.wrapping_sub(1)) / 2;
    }
    heap[hole] = value;
}

fn adjust_heap(heap: &mut [(f32, usize)], hole_index: usize, len: usize, value: (f32, usize)) {
    let top_index = hole_index;
    let mut hole = hole_index;
    let mut second_child = hole_index;
    while second_child < (len - 1) / 2 {
        second_child = 2 * (second_child + 1);
        if comp_first(&heap[second_child], &heap[second_child - 1]) {
            second_child -= 1;
        }
        heap[hole] = heap[second_child];
        hole = second_child;
    }
    if (len & 1) == 0 && second_child == (len - 2) / 2 {
        second_child = 2 * (second_child + 1);
        heap[hole] = heap[second_child - 1];
        hole = second_child - 1;
    }
    push_heap(heap, hole, top_index, value);
}

fn make_heap(heap: &mut [(f32, usize)]) {
    let len = heap.len();
    if len < 2 {
        return;
    }
    let mut parent = (len - 2) / 2;
    loop {
        let value = heap[parent];
        adjust_heap(heap, parent, len, value);
        if parent == 0 {
            return;
        }
        parent -= 1;
    }
}

fn pop_heap(heap: &mut [(f32, usize)], last: usize, result: usize) {
    let value = heap[result];
    heap[result] = heap[0];
    adjust_heap(heap, 0, last, value);
}

fn sort_heap(heap: &mut [(f32, usize)], mut last: usize) {
    while last > 1 {
        last -= 1;
        pop_heap(heap, last, last);
    }
}

/// `std::partial_sort(first, middle=first+n, last)` of libstdc++: the n smallest
/// elements (by `.first`) end up of fully sorted in the first n positions.
fn glibc_partial_sort(distance: &mut [(f32, usize)], n: usize) {
    if n == 0 || distance.len() < 2 {
        return;
    }
    let middle = n.min(distance.len());
    make_heap(&mut distance[..middle]);
    for i in middle..distance.len() {
        if comp_first(&distance[i], &distance[0]) {
            // __pop_heap(first, middle, i)
            let value = distance[i];
            distance[i] = distance[0];
            adjust_heap(&mut distance[..middle], 0, middle, value);
        }
    }
    sort_heap(&mut distance[..middle], middle);
}

/// The patches of the search window around the one at `at` with their distances from it, over the
/// channels of `im` (`planes` samples each), the nearest ones first (`estimateSimilarPatches`).
#[inline(always)]
fn nearest<const SP: usize>(im: &[f32], plane: usize, width: usize, at: usize, params: &NlbParams, found: &mut Vec<(f32, usize)>) {
    const WIDE: usize = 8;
    let side = params.size_search_window;
    let corner = at - (side - 1) * (width + 1) / 2;
    found.clear();
    for i in 0..side {
        let row = corner + i * width;
        found.extend((row..row + side).map(|k| (0.0, k)));
        let found = &mut found[i * side..];
        // the last block takes some patches of the one before it again
        let blocks = (0..side / WIDE).map(|b| b * WIDE).chain((!side.is_multiple_of(WIDE)).then_some(side.saturating_sub(WIDE)));
        for from in blocks {
            let wide = WIDE.min(side);
            let mut sum = [0.0f32; WIDE];
            for im in im.chunks_exact(plane) {
                for p in 0..SP {
                    let own = &im[at + p * width..][..SP];
                    let line = &im[row + from + p * width..][..wide + SP - 1];
                    for (q, own) in own.iter().enumerate() {
                        for (s, v) in sum.iter_mut().zip(&line[q..q + wide]) {
                            let far = own - v;
                            *s += far * far;
                        }
                    }
                }
            }
            for ((d, _), s) in found[from..from + wide].iter_mut().zip(&sum) {
                *d = *s;
            }
        }
    }
    glibc_partial_sort(found, params.n_similar_patches);
}

/// The patches at `index`, one a row of `group`, from the channels of `im`.
#[inline(always)]
fn gather<const SP: usize>(im: &[f32], plane: usize, width: usize, index: &[(f32, usize)], group: &mut Vec<f32>) {
    let n = SP * SP * (im.len() / plane);
    let stride = stride_of(n);
    group.resize(index.len() * stride, 0.0);
    for (patch, &(_, at)) in group.chunks_exact_mut(stride).zip(index) {
        for (im, patch) in im.chunks_exact(plane).zip(patch.chunks_exact_mut(SP * SP)) {
            for (p, line) in patch.as_chunks_mut::<SP>().0.iter_mut().enumerate() {
                let from = &im[at + p * width..][..SP];
                (0..SP).for_each(|q| line[q] = from[q]);
            }
        }
        patch[n..].fill(0.0);
    }
}

/// `computeAggregation`: adds the patches of `group` to the channels of `im` where they come from.
#[inline(always)]
fn scatter<const SP: usize>(im: &mut [f32], plane: usize, width: usize, index: &[(f32, usize)], group: &[f32]) {
    let stride = stride_of(SP * SP * (im.len() / plane));
    for (patch, &(_, at)) in group.chunks_exact(stride).zip(index) {
        for (im, patch) in im.chunks_exact_mut(plane).zip(patch.chunks_exact(SP * SP)) {
            for (p, line) in patch.as_chunks::<SP>().0.iter().enumerate() {
                let to = &mut im[at + p * width..][..SP];
                (0..SP).for_each(|q| to[q] += line[q]);
            }
        }
    }
}

/// `processNlBayes`: one step on one part of the image, the first when there is no estimate yet.
#[inline(always)]
fn process<const SP: usize>(noisy: &[f32], basic: Option<&[f32]>, size: NlbImageSize, params: &NlbParams) -> Vec<f32> {
    let (width, plane, chnls) = (size.width, size.wh(), size.channels);
    let side = params.size_search_window;
    let diag = params.beta * params.sigma * params.sigma;
    let threshold = params.sigma * params.sigma * params.gamma * if basic.is_none() { chnls as f32 } else { 1.0 };
    let mut out = vec![0.0f32; noisy.len()];
    let mut weight = vec![0.0f32; plane];
    // the patches still to work out; one that has been in a group is done, and those beside it too
    let mut mask = vec![false; plane];
    for i in side..size.height - side {
        mask[i * width + side..(i + 1) * width - side].fill(true);
    }
    let mut found: Vec<(f32, usize)> = Vec::with_capacity(side * side);
    let mut groups: Vec<Vec<f32>> = vec![Vec::new(); chnls];
    let (mut noisy_group, mut basic_group) = (Vec::new(), Vec::new());
    let mut work = Groups::new(SP * SP * if basic.is_none() { 1 } else { chnls });
    for at in (0..plane).step_by(params.offset) {
        if !mask[at] {
            continue;
        }
        if let Some(basic) = basic {
            // distances on all the channels: the patches nearer than the last of the ones asked for, or
            // than tau
            nearest::<SP>(basic, plane, width, at, params, &mut found);
            let limit = params.tau.max(found[params.n_similar_patches - 1].0);
            found.retain(|(d, _)| *d < limit);
            if found.is_empty() {
                found.push((0.0, at));
            }
            gather::<SP>(noisy, plane, width, &found, &mut noisy_group);
            gather::<SP>(basic, plane, width, &found, &mut basic_group);
            let even = params.use_homogeneous_area && work.even_out(&noisy_group, &mut basic_group, SP * SP, chnls, threshold);
            if !even {
                work.second_estimate(&mut noisy_group, &mut basic_group, SP * SP * chnls, diag);
            }
            scatter::<SP>(&mut out, plane, width, &found, &basic_group);
        } else {
            // distances on the first channel only, the luminance after the colour transform
            nearest::<SP>(&noisy[..plane], plane, width, at, params, &mut found);
            found.truncate(params.n_similar_patches);
            for (im, group) in noisy.chunks_exact(plane).zip(&mut groups) {
                gather::<SP>(im, plane, width, &found, group);
            }
            if !(params.use_homogeneous_area && even_out_first(&mut groups, SP * SP, threshold)) {
                for group in &mut groups {
                    work.first_estimate(group, SP * SP, diag);
                }
            }
            for (im, group) in out.chunks_exact_mut(plane).zip(&groups) {
                scatter::<SP>(im, plane, width, &found, group);
            }
        }
        for &(_, at) in &found {
            for p in 0..SP {
                weight[at + p * width..][..SP].iter_mut().for_each(|w| *w += 1.0);
            }
            mask[at] = false;
            if params.do_paste_boost {
                for near in [at - width, at + width, at - 1, at + 1] {
                    mask[near] = false;
                }
            }
        }
    }
    // `computeWeightedAggregation`: a sample no group had keeps its own value
    let own = basic.unwrap_or(noisy);
    for (out, own) in out.chunks_exact_mut(plane).zip(own.chunks_exact(plane)) {
        for ((o, w), v) in out.iter_mut().zip(&weight).zip(own) {
            *o = if *w > 0.0 { *o / *w } else { *v };
        }
    }
    out
}

/// [`process`] for the patches of the parameters.
fn process_nl_bayes(noisy: &[f32], basic: Option<&[f32]>, size: NlbImageSize, params: &NlbParams) -> Vec<f32> {
    match params.size_patch {
        3 => crate::parx::simd(|| process::<3>(noisy, basic, size, params)),
        5 => crate::parx::simd(|| process::<5>(noisy, basic, size, params)),
        _ => crate::parx::simd(|| process::<7>(noisy, basic, size, params)),
    }
}

/// `runNlBayes`: the whole algorithm (two steps) on a channel-planar image, with the
/// image subdivision of the reference for `threads` worker threads (nbParts = 2*threads).
pub fn run_nl_bayes(noisy: &[f32], size: NlbImageSize, use_area1: bool, use_area2: bool, sigma: f32, threads: usize) -> Option<Vec<f32>> {
    if !matches!(size.channels, 1 | 3 | 4) {
        return None;
    }
    let (param1, param2) = initialize_nlb_parameters(sigma, size, use_area1, use_area2);
    let nb_parts = 2 * threads.max(1);
    // Step 1: sanitize + RGB->YUV; note the reference sanitizes a copy and keeps using
    // i_imNoisy for step 2.
    let mut im = noisy.to_vec();
    sanitize(&mut im, size);
    transform_color_space(&mut im, size, true);
    let parts = Parts::new(size, param1.boundary, nb_parts);
    let mut basic = parts.run(|n| process_nl_bayes(&parts.cut(&im, n), None, parts.size(), &param1));
    drop(im);
    transform_color_space(&mut basic, size, false);
    sanitize(&mut basic, size);
    // Step 2: the original noisy input and the basic estimate.
    let parts = Parts::new(size, param2.boundary, nb_parts);
    Some(parts.run(|n| process_nl_bayes(&parts.cut(noisy, n), Some(&parts.cut(&basic, n)), parts.size(), &param2)))
}

// ----------------------------------------------------------------------------
// call_nlbayes.cpp do_nlbayes + anscombe.c
// ----------------------------------------------------------------------------

/// `generalized_anscombe_array`: forward VST on the full array.
pub fn generalized_anscombe_array(x: &mut [f32], mu: f32, sigma: f32, gain: f32) {
    let addterm = gain.powi(2) * 0.375 + sigma * sigma - gain * mu;
    let factor = 2.0 / gain;
    crate::parx::each_mut(&mut (x)[..], |v| {
        let y = gain * *v + addterm;
        *v = factor * y.max(0.0).sqrt();
    });
}

/// `inverse_generalized_anscombe_array`: closed-form exact unbiased inverse
/// (Makitalo & Foi 2012) on the full array.
pub fn inverse_generalized_anscombe_array(x: &mut [f32], mu: f32, sigma: f32, gain: f32) {
    crate::parx::each_mut(&mut (x)[..], |v| {
        let test = v.max(1.0);
        let mut inv = 0.25 * test.powi(2) + 0.25 * 1.5f32.sqrt() * test.powi(-1) - 1.375 * test.powi(-2)
            + 0.625 * 1.5f32.sqrt() * test.powi(-3)
            - 0.125
            - sigma.powi(2);
        inv = inv.max(0.0);
        inv *= gain;
        inv += mu;
        if inv.is_nan() {
            inv = 0.0;
        }
        *v = inv;
    });
}

/// Values returned in the reference logging path: measured sigmas before/after.
#[derive(Debug, Clone, Copy, Default)]
pub struct NlbReport {
    pub sigma_in: f32,
    pub sigma_out: f32,
    pub sos_converged: bool,
    pub sos_iterations_done: usize,
    /// The DA3D final stage found a colour image with monochromatic noise and reduced it to
    /// monochrome (`call_nlbayes.cpp` warns about it).
    pub da3d_monochrome: bool,
    /// The patches the DA3D final stage accumulated (zero when it did not run).
    pub da3d_patches: usize,
}

/// Pixel function of one background-noise estimation (`sos_update_noise_float`):
/// per channel FnNoise1 then the mean across channels. `noise_of_channel` is injected
/// (astrot-stats `FnNoise1_float`) to keep the crate layering clean.
pub fn sos_update_noise(planes: &[&[f32]], w: usize, h: usize, noise_of_channel: impl Fn(&[f32], usize, usize) -> f64) -> f64 {
    if planes.len() == 1 {
        return noise_of_channel(planes[0], w, h);
    }
    let mut acc = 0.0f64;
    for p in planes {
        acc += noise_of_channel(p, w, h);
    }
    acc / planes.len() as f64
}

/// The shares an image is denoised in, the same on every computer: each has its own patches, so
/// their number shows in the result.
const SHARES: usize = 24;

/// `do_nlbayes` of call_nlbayes.cpp (float branch): the full the engine pipeline on a
/// channel-planar f32 image whose values are already in [0,1] scaling space.
///
/// * `modulation` in (0,1], SOS iterations `sos >= 1`, `rho` the mix-back fraction,
///   `do_anscombe` the VST switch. DA3D is dispatched by the caller.
/// * `noise_of_channel`: FnNoise1_float estimator of one channel plane.
///
/// Returns the denoised planes (modulation applied) plus the measured sigmas.
#[allow(clippy::too_many_arguments)]
pub fn do_nlbayes(
    data: &[f32],
    size: NlbImageSize,
    modulation: f32,
    mut sos: usize,
    da3d: bool,
    rho: f32,
    do_anscombe: bool,
    noise_of_channel: impl Fn(&[f32], usize, usize) -> f64,
) -> Option<(Vec<f32>, NlbReport)> {
    let np = size.whc();
    if sos < 1 {
        sos = 1;
    }
    // Sanitized [0,1]
    let bgr_f: Vec<f32> = crate::parx::map_collect(data, |&v| if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) });
    let planes: Vec<&[f32]> = crate::parx::collect_range(size.channels, |c| &bgr_f[c * size.wh()..(c + 1) * size.wh()]);
    let last_sigma = sos_update_noise(&planes, size.width, size.height, &noise_of_channel) as f32;
    let sigma_in = last_sigma;
    // the image itself until the first round is over
    let mut bgr_out: Vec<f32> = Vec::new();
    let mut bgr_v = vec![0.0f32; np];
    // Reference quirk (call_nlbayes.cpp): VST forces sos=1 and disables DA3D.
    if do_anscombe && (sos > 1 || da3d) {
        return None;
    }
    let mut sos_converged = true;
    let mut done = 0usize;
    let mut iter = 0usize;
    while iter < sos {
        let last: &[f32] = if bgr_out.is_empty() { &bgr_f } else { &bgr_out };
        crate::parx::each_mut_enum(&mut bgr_v[..np], |i, bgr_v_at| {
            (*bgr_v_at) = rho * last[i] + (1.0 - rho) * bgr_f[i];
        });
        let pv: Vec<&[f32]> = crate::parx::collect_range(size.channels, |c| &bgr_v[c * size.wh()..(c + 1) * size.wh()]);
        let mut sigma = sos_update_noise(&pv, size.width, size.height, &noise_of_channel) as f32;
        if sigma > last_sigma * 1.01 {
            sos_converged = false;
            bgr_out = bgr_f.clone();
            break;
        }
        if do_anscombe && iter == 0 {
            crate::parx::each_mut(&mut (bgr_v)[..], |v| {
                *v *= 65536.0;
            });
            generalized_anscombe_array(&mut bgr_v, 0.0, 0.0, 1.0);
            let norm = 65536.0f32 * 2.0 * (11.0f32 / 8.0).sqrt();
            crate::parx::each_mut(&mut (bgr_v)[..], |v| {
                *v /= norm;
            });
            let pv2: Vec<&[f32]> = crate::parx::collect_range(size.channels, |c| &bgr_v[c * size.wh()..(c + 1) * size.wh()]);
            sigma = sos_update_noise(&pv2, size.width, size.height, &noise_of_channel) as f32;
        }
        drop(std::mem::take(&mut bgr_out));
        bgr_out = run_nl_bayes(&bgr_v, size, true, true, sigma, SHARES)?;
        if do_anscombe && iter == 0 {
            let norm = 65536.0f32 * 2.0 * (11.0f32 / 8.0).sqrt();
            crate::parx::each_mut(&mut (bgr_out)[..], |v| {
                *v *= norm;
            });
            inverse_generalized_anscombe_array(&mut bgr_out, 0.0, 0.0, 1.0);
            crate::parx::each_mut(&mut (bgr_out)[..], |v| {
                *v /= 65536.0;
            });
        }
        done = iter + 1;
        if iter + 1 < sos {
            crate::parx::each_mut_enum(&mut bgr_out[..np], |i, bgr_out_at| {
                (*bgr_out_at) *= 1.0 / (1.0 - rho);
                (*bgr_out_at) -= bgr_v[i] * (rho / (1.0 - rho));
            });
        }
        iter += 1;
    }
    crate::parx::each_mut(&mut (bgr_out)[..], |v| {
        *v = v.clamp(0.0, 1.0);
    });
    // DA3D final stage: the noisy image is the input, the NL-Bayes output the guide, and the
    // sigma is the one measured before the denoising started (`lastfSigma` of the reference is
    // never updated inside the SOS loop).
    let mut da3d_monochrome = false;
    let mut da3d_patches = 0usize;
    if da3d {
        let size3 = crate::da3d::Da3dSize { width: size.width, height: size.height, channels: size.channels };
        let (denoised, report) = crate::da3d::da3d(&bgr_f, &bgr_out, size3, last_sigma, SHARES, crate::da3d::Da3dOptions::default());
        bgr_out = denoised;
        da3d_monochrome = report.monochrome_input;
        da3d_patches = report.patches;
    }
    let pfinal: Vec<&[f32]> = crate::parx::collect_range(size.channels, |c| &bgr_out[c * size.wh()..(c + 1) * size.wh()]);
    let sigma_out = sos_update_noise(&pfinal, size.width, size.height, &noise_of_channel) as f32;
    let mut out = vec![0.0f32; np];
    crate::parx::each_mut_enum(&mut out[..np], |i, out_at| {
        (*out_at) = if data[i].is_nan() { bgr_out[i] } else { (1.0 - modulation) * data[i] + modulation * bgr_out[i] };
    });
    Some((out, NlbReport { sigma_in, sigma_out, sos_converged, sos_iterations_done: done, da3d_monochrome, da3d_patches }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn fake_noise(plane: &[f32], _w: usize, _h: usize) -> f64 {
        // Test estimator: standard deviation of the plane (population).
        let n = plane.len() as f64;
        if n < 2.0 {
            return 0.0;
        }
        let mean = plane.iter().map(|&v| f64::from(v)).sum::<f64>() / n;
        let var = plane.iter().map(|&v| (f64::from(v) - mean).powi(2)).sum::<f64>() / n;
        var.sqrt()
    }

    #[test]
    fn sanitize_repairs_nan_inf_and_negatives_like_the_reference() {
        let size = NlbImageSize { width: 4, height: 2, channels: 1 };
        let mut out = vec![0.5, f32::NAN, 0.25, -0.5, f32::INFINITY, 0.75, 0.1, 0.2];
        sanitize(&mut out, size);
        // error at index 1: repaired from previous pixel; the sticky error flag keeps
        // "repair forward" for every following pixel, like the reference loop.
        assert_eq!(out[0], 0.5);
        assert_eq!(out[1], 0.5);
        assert_eq!(out[2], 0.5);
        // Reference quirks copied one-to-one:
        // - x == 0 always takes the (i>0 && x < width-1) branch of the C++ loop, so the
        //   else-if(x==0) row-wrap is dead code at any width > 1;
        // - the sticky error flag then propagates the last value, so once [3] collapses
        //   to EPSILON every later pixel becomes EPSILON too.
        assert_eq!(out[3], 1.0e-29);
        assert_eq!(out[4], 1.0e-29);
        assert_eq!(out[5], 1.0e-29);
        assert_eq!(out[6], 1.0e-29);
        // x == width-1 pixels are never repaired by the reference loop.
        assert_eq!(out[7], 0.2);
        assert!(out.iter().all(|v| v.is_finite() && *v >= 0.0));
    }

    #[test]
    fn color_space_round_trip_restores_rgb() {
        let size = NlbImageSize { width: 4, height: 2, channels: 3 };
        let mut im = vec![
            0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.15, 0.25, 0.35, 0.45, 0.55, 0.65, 0.75, 0.85, 0.9, 0.95, 0.11, 0.22, 0.33, 0.44,
            0.66, 0.77,
        ];
        let orig = im.clone();
        transform_color_space(&mut im, size, true);
        transform_color_space(&mut im, size, false);
        for (a, b) in im.iter().zip(orig.iter()) {
            assert!((a - b).abs() < 1e-5, "{a} vs {b}");
        }
    }

    /// A symmetric positive definite matrix: the covariance of `n` samples of some patches, more on the
    /// diagonal, its rows as the groups keep them.
    fn matrix(n: usize) -> Vec<f32> {
        let stride = stride_of(n);
        let group: Vec<f32> =
            (0..3 * n * stride).map(|i| if i % stride < n { ((i * 7919) % 1009) as f32 / 1009.0 - 0.5 } else { 0.0 }).collect();
        let mut cov = vec![0.0f32; n * stride];
        covariance_matrix(&group, &mut cov, n);
        for i in 0..n {
            cov[i * stride + i] += 0.25;
            for j in 0..i {
                cov[i * stride + j] = cov[j * stride + i];
            }
        }
        cov
    }

    /// The inversion of the reference, one sum after the other.
    fn plain_inverse(mat: &mut [f64], n: usize) {
        for j in 0..n {
            for r in 0..j {
                mat[j * n + j] -= mat[j * n + r] * mat[j * n + r];
            }
            mat[j * n + j] = mat[j * n + j].sqrt();
            for k in j + 1..n {
                let z: f64 = (0..j).map(|r| mat[j * n + r] * mat[k * n + r]).sum();
                mat[k * n + j] = (mat[k * n + j] - z) / mat[j * n + j];
            }
        }
        let l = mat.to_vec();
        for c in 0..n {
            // the column `c` of the inverse: L y = e, then L' x = y
            let mut x = vec![0.0f64; n];
            for i in 0..n {
                let z: f64 = (0..i).map(|k| l[i * n + k] * x[k]).sum();
                x[i] = (f64::from(u8::from(i == c)) - z) / l[i * n + i];
            }
            for i in (0..n).rev() {
                let z: f64 = (i + 1..n).map(|k| l[k * n + i] * x[k]).sum();
                x[i] = (x[i] - z) / l[i * n + i];
            }
            (0..n).for_each(|i| mat[i * n + c] = x[i]);
        }
    }

    #[test]
    fn the_inverse_is_the_one_of_the_plain_loops() {
        for n in [1usize, 2, 3, 9, 25, 27, 33, 49, 147] {
            let stride = stride_of(n);
            let mut got = matrix(n);
            let mut want: Vec<f64> = (0..n * n).map(|i| f64::from(got[i / n * stride + i % n])).collect();
            assert!(inverse_matrix(&mut got, n, &mut Vec::new()));
            plain_inverse(&mut want, n);
            for i in 0..n * n {
                let v = f64::from(got[i / n * stride + i % n]);
                assert!((v - want[i]).abs() < 2e-4 * want[i / n * (n + 1)].abs(), "{n}: {v} vs {}", want[i]);
            }
        }
    }

    #[test]
    fn a_tinted_mono_frame_is_denoised_as_well_as_the_mono_one() {
        let (w, h) = (64usize, 48usize);
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0 - 0.5
        };
        let mono: Vec<f32> = (0..w * h).map(|i| 0.12 + 0.05 * (i % w) as f32 / w as f32 + 0.015 * noise()).collect();
        let size = NlbImageSize { width: w, height: h, channels: 3 };
        for tint in [[(0.9f32, 0.0f32), (0.75, 0.02), (0.6, 0.03)], [(1.0, 0.0), (0.5, 0.0), (0.1, 0.0)]] {
            let data: Vec<f32> = tint.iter().flat_map(|&(k, o)| mono.iter().map(move |v| v * k + o)).collect();
            let (out, _) = do_nlbayes(&data, size, 1.0, 1, false, 0.2, false, |_, _, _| 0.004).unwrap();
            let worst = out.iter().zip(&data).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(worst < 0.02, "{tint:?}: {worst}");
        }
    }

    #[test]
    fn the_inversion_refuses_a_non_positive_pivot() {
        // matrix [1 3;3 1] has negative eigenvalue -> Cholesky fails
        let stride = stride_of(2);
        let mut m = vec![0.0f32; 2 * stride];
        (m[0], m[1], m[stride], m[stride + 1]) = (1.0, 3.0, 3.0, 1.0);
        assert!(!inverse_matrix(&mut m, 2, &mut Vec::new()));
    }

    #[test]
    fn nlbayes_reduces_measured_noise_on_a_synthetic_mono_frame() {
        // 60x60 mono, uniform 0.5 plus a deterministic grid of +- noise.
        let (w, h) = (60usize, 60usize);
        let mut plane = vec![0.5f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let s = (((x * 37 + y * 91) % 17) as f32) / 8.0 - 1.0;
                plane[y * w + x] = 0.5 + 0.02 * s;
            }
        }
        let size = NlbImageSize { width: w, height: h, channels: 1 };
        let (out, _rep) = do_nlbayes(&plane, size, 1.0, 1, false, 0.2, false, fake_noise).unwrap();
        // denoised output spreads less around 0.5 than the input
        let spread = |d: &[f32]| {
            let m = d.iter().sum::<f32>() / d.len() as f32;
            d.iter().map(|v| (v - m).powi(2)).sum::<f32>() / d.len() as f32
        };
        assert!(spread(&out) < spread(&plane), "{} vs {}", spread(&out), spread(&plane));
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn nlbayes_rgb_runs_the_three_channel_pipeline() {
        let (w, h) = (40usize, 36usize);
        let wh = w * h;
        let mut data = vec![0.3f32; wh * 3];
        for i in 0..wh {
            data[i] += ((i % 11) as f32) * 0.005;
            data[wh + i] = data[i];
            data[2 * wh + i] = data[i];
        }
        let size = NlbImageSize { width: w, height: h, channels: 3 };
        let (out, rep) = do_nlbayes(&data, size, 1.0, 1, false, 0.2, false, fake_noise).unwrap();
        assert_eq!(out.len(), data.len());
        assert!(rep.sigma_in > 0.0);
    }

    #[test]
    fn vst_path_runs_and_rejects_sos_or_da3d_combinations() {
        let (w, h) = (40usize, 36usize);
        let plane = vec![0.4f32; w * h];
        let size = NlbImageSize { width: w, height: h, channels: 1 };
        assert!(do_nlbayes(&plane, size, 1.0, 1, false, 0.2, true, fake_noise).is_some());
        assert!(do_nlbayes(&plane, size, 1.0, 2, false, 0.2, true, fake_noise).is_none());
        assert!(do_nlbayes(&plane, size, 1.0, 1, true, 0.2, true, fake_noise).is_none());
    }

    #[test]
    fn tiny_and_broken_frames_are_denoised_without_a_crash() {
        for (w, h, c) in [(1, 1, 1), (2, 2, 3), (3, 5, 3), (1, 40, 3)] {
            let size = NlbImageSize { width: w, height: h, channels: c };
            let data: Vec<f32> = (0..size.whc()).map(|i| 0.1 + (i % 7) as f32 * 0.05).collect();
            let (out, _) = do_nlbayes(&data, size, 1.0, 1, false, 0.2, false, |_, _, _| 0.01).unwrap();
            assert!(out.iter().all(|v| v.is_finite()), "{w}x{h}x{c}");
        }
        let size = NlbImageSize { width: 40, height: 32, channels: 3 };
        let data: Vec<f32> = (0..size.whc()).map(|i| if i % 5 == 0 { f32::NAN } else { (i % 11) as f32 * 0.05 }).collect();
        let (out, _) = do_nlbayes(&data, size, 1.0, 1, false, 0.2, false, |_, _, _| 0.01).unwrap();
        assert!(out.iter().all(|v| v.is_finite()));
    }
}
