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
// -----------------------------------------------------------------------------

#![allow(clippy::needless_range_loop)]

use astrot_stats::robust::{
    fit_linear, gsl_median_from_sorted_f32, gsl_median_from_sorted_u16, mad_f32, mad_u16, quickmedian_f32, quickmedian_u16, quicksort,
    roundf_to_word, sd_f32, sd_u16, sd_u16_with_mean,
};

use crate::Rejection;

/// Upper bound on the inner iterations of loops that the engine runs until convergence; never
/// reached on real data, it only guarantees termination on pathological inputs.
const MAX_LOOPS: usize = 10_000;

/// Invariant data of one stacking run.
#[derive(Debug, Clone)]
pub struct RejectionParams {
    pub rejection: Rejection,
    pub sig: [f32; 2],
    pub nb_frames: usize,
    /// GESDT critical values (`args->critical_value`).
    pub critical: Vec<f32>,
    /// Linear-fit helpers (`xf`, `m_x`, `m_dx2` of the data block).
    pub xf: Vec<f32>,
    pub m_x: f32,
    pub m_dx2: f32,
    /// The places [`sort_side`] compares, one pair after the other.
    pairs: Vec<(usize, usize)>,
}

impl RejectionParams {
    pub fn new(rejection: Rejection, sig: [f32; 2], nb_frames: usize) -> Self {
        let mut p = Self { rejection, sig, nb_frames, critical: Vec::new(), xf: Vec::new(), m_x: 0.0, m_dx2: 0.0, pairs: Vec::new() };
        if matches!(rejection, Rejection::Gesdt | Rejection::LinearFit) && (2..=MAX_SORTED_SIDE).contains(&nb_frames) {
            p.pairs = sorting_pairs(nb_frames);
        }
        match rejection {
            Rejection::Gesdt => p.critical = gesdt_critical_values(nb_frames, sig),
            Rejection::LinearFit => {
                p.m_x = (nb_frames as f32 - 1.0) * 0.5;
                let mut m_dx2 = 0.0f32;
                p.xf = (0..nb_frames)
                    .map(|j| {
                        let dx = j as f32 - p.m_x;
                        let x = 1.0f32 / (j as f32 + 1.0);
                        m_dx2 += (dx * dx - m_dx2) * x;
                        x
                    })
                    .collect();
                p.m_dx2 = 1.0 / m_dx2;
            }
            _ => {}
        }
        p
    }
}

/// GESDT critical values, `median_and_mean.c` (float arithmetic as in C, quantile from
/// [`astrot_stats::special::t_quantile`]).
pub fn gesdt_critical_values(nb_frames: usize, sig: [f32; 2]) -> Vec<f32> {
    let max_outliers = (nb_frames as f32 * sig[0]).floor() as usize;
    let mut out = Vec::with_capacity(max_outliers);
    for j in 0..max_outliers {
        let size = nb_frames as i64 - j as i64;
        let p = 1.0f32 - sig[1] / (2 * size) as f32;
        let t = astrot_stats::special::t_quantile(f64::from(p), (size - 2) as f64) as f32;
        let numerator = (size - 1) as f32 * t;
        let denominator = (size as f32).sqrt() * ((size - 2) as f32 + t * t).sqrt();
        out.push(numerator / denominator);
    }
    out
}

/// Per-thread scratch buffers (the `_data_block` arrays of one pixel).
#[derive(Debug, Clone, Default)]
pub struct Scratch<T> {
    pub stack: Vec<T>,
    pub o_stack: Vec<T>,
    pub w_stack: Vec<T>,
    pub rejected: Vec<i32>,
    pub yf: Vec<f32>,
    outliers: Vec<Outlier>,
}

impl<T: Copy + Default> Scratch<T> {
    pub fn new(n: usize) -> Self {
        Self {
            stack: vec![T::default(); n],
            o_stack: vec![T::default(); n],
            w_stack: vec![T::default(); n],
            rejected: vec![0; n],
            yf: vec![0.0; n],
            outliers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Outlier {
    x: f32,
    i: usize,
    out: bool,
}

#[inline]
fn confirm_outliers(out: &mut [Outlier], median: f64, rejected: &mut [i32], crej: &mut [i32; 2]) {
    // The test is `i >= 0`, not `i > 1`: the latter force-flags every pair.
    // Number of outliers is the largest i for which R_i > lambda_i, or none.
    let n = out.len() as i64;
    let mut i = n - 1;
    while i >= 0 && !out[i as usize].out {
        i -= 1;
    }
    let mut j = i;
    while j >= 0 {
        let o = &mut out[j as usize];
        o.out = true;
        if f64::from(o.x) >= median {
            rejected[o.i] = 1;
            crej[1] += 1;
        } else {
            rejected[o.i] = -1;
            crej[0] += 1;
        }
        j -= 1;
    }
}

#[inline]
fn compact<T: Copy>(stack: &mut [T], rejected: &[i32], n: usize) -> usize {
    let mut output = 0usize;
    for pixel in 0..n {
        if rejected[pixel] == 0 {
            if pixel != output {
                stack[output] = stack[pixel];
            }
            output += 1;
        }
    }
    output
}

// ------------------------------------------------------------------------------- float

#[inline]
fn percentile_clipping_f(pixel: f32, sig: [f32; 2], median: f32, rej: &mut [i32; 2]) -> i32 {
    if median - pixel > median * sig[0] {
        rej[0] += 1;
        -1
    } else if pixel - median > median * sig[1] {
        rej[1] += 1;
        1
    } else {
        0
    }
}

#[inline]
fn sigma_clipping_f(pixel: f32, sigma: f32, sigmalow: f32, sigmahigh: f32, median: f32, rej: &mut [i32; 2]) -> i32 {
    if median - pixel > sigma * sigmalow {
        rej[0] += 1;
        -1
    } else if pixel - median > sigma * sigmahigh {
        rej[1] += 1;
        1
    } else {
        0
    }
}

#[inline]
fn line_clipping_f(pixel: f32, sig: [f32; 2], sigma: f32, i: usize, a: f32, b: f32, rej: &mut [i32; 2]) -> i32 {
    let fi = i as f32;
    if a * fi + b - pixel > sigma * sig[0] {
        rej[0] += 1;
        -1
    } else if pixel - a * fi - b > sigma * sig[1] {
        rej[1] += 1;
        1
    } else {
        0
    }
}

#[inline]
fn grubbs_stat_f(stack: &[f32]) -> (f32, usize) {
    let n = stack.len();
    let (sd, avg) = sd_f32(stack);
    let mut max_dev = avg - stack[0];
    let md2 = stack[n - 1] - avg;
    let idx = if md2 > max_dev {
        max_dev = md2;
        n - 1
    } else {
        0
    };
    (max_dev / sd, idx)
}

/// The Winsorized clipping of the `n` samples of `stack`, those kept left in front: how many they
/// are. `first` is the deviation and the median of the first pass, when they are known already.
#[inline(always)]
fn winsorized_f32(
    p: &RejectionParams,
    stack: &mut [f32],
    rejected: &mut [i32],
    w_stack: &mut [f32],
    mut n: usize,
    mut first: Option<(f32, f32)>,
    crej: &mut [i32; 2],
) -> usize {
    let (siglow, sighigh) = (p.sig[0], p.sig[1]);
    let mut r: i64 = 0;
    for _ in 0..MAX_LOOPS {
        let (sigma, medianf) = first.take().unwrap_or_else(|| {
            let mut sigma = sd_f32(&stack[..n]).0;
            let medianf = quickmedian_f32(&mut stack[..n]) as f32;
            w_stack[..n].copy_from_slice(&stack[..n]);
            for _ in 0..MAX_LOOPS {
                let m0 = medianf - 1.5 * sigma;
                let m1 = medianf + 1.5 * sigma;
                for w in &mut w_stack[..n] {
                    let lo = if m0 > *w { m0 } else { *w };
                    *w = if m1 < lo { m1 } else { lo };
                }
                let sigma0 = sigma;
                sigma = 1.134 * sd_f32(&w_stack[..n]).0;
                if (sigma - sigma0).abs() <= sigma0 * 0.0005 {
                    break;
                }
            }
            (sigma, medianf)
        });
        for frame in 0..n {
            if n as i64 - r <= 4 {
                rejected[frame] = 0;
            } else {
                rejected[frame] = sigma_clipping_f(stack[frame], sigma, siglow, sighigh, medianf, crej);
                if rejected[frame] != 0 {
                    r += 1;
                }
            }
        }
        let output = compact(stack, rejected, n);
        let changed = n != output;
        n = output;
        if !(changed && n > 3) {
            break;
        }
    }
    n
}

/// `apply_rejection_float`: returns the number of kept pixels, now in `sc.stack[..kept]`.
#[inline(always)]
pub fn apply_rejection_f32(p: &RejectionParams, sc: &mut Scratch<f32>, drizzle: Option<&[f32]>, crej: &mut [i32; 2]) -> usize {
    let nb_frames = p.nb_frames;
    let (siglow, sighigh) = (p.sig[0], p.sig[1]);
    let stack = &mut sc.stack;
    let rejected = &mut sc.rejected;
    sc.o_stack[..nb_frames].copy_from_slice(&stack[..nb_frames]);

    let mut kept = 0usize;
    // remove null pixels (or null drizzle weights or both)
    if let Some(d_stack) = drizzle {
        for frame in 0..nb_frames {
            if stack[frame] != 0.0 && d_stack[frame] != 0.0 {
                if frame != kept {
                    stack[kept] = stack[frame];
                }
                kept += 1;
            }
        }
    } else {
        for frame in 0..nb_frames {
            if stack[frame] != 0.0 {
                if frame != kept {
                    stack[kept] = stack[frame];
                }
                kept += 1;
            }
        }
    }
    if kept <= 1 {
        return kept;
    }
    let removed = nb_frames - kept;
    let mut n = kept;
    let mut median = 0.0f64;
    let mut r: i64 = 0;

    // rejection_float.c pre-check: PERCENTILE | SIGMA | MAD give up on a mostly-zero stack
    // (median is 0), clearing the whole pixel column. Unlike the WORD lane of median_and_mean.c,
    // SIGMEDIAN and WINSORIZED compute no median here, so their stack keeps its order.
    if matches!(p.rejection, Rejection::Percentile | Rejection::Sigma | Rejection::Mad) {
        median = quickmedian_f32(&mut stack[..n]);
        if median == 0.0 {
            return 0;
        }
    }

    match p.rejection {
        Rejection::Percentile => {
            for frame in 0..n {
                rejected[frame] = percentile_clipping_f(stack[frame], p.sig, median as f32, crej);
            }
            n = compact(stack, rejected, n);
        }
        Rejection::Sigma | Rejection::Mad => {
            let mut firstloop = true;
            for _ in 0..MAX_LOOPS {
                let var = if p.rejection == Rejection::Sigma { sd_f32(&stack[..n]).0 } else { mad_f32(&stack[..n], median) as f32 };
                if !firstloop {
                    median = quickmedian_f32(&mut stack[..n]);
                } else {
                    firstloop = false;
                }
                for frame in 0..n {
                    if n as i64 - r <= 4 {
                        rejected[frame] = 0;
                    } else {
                        rejected[frame] = sigma_clipping_f(stack[frame], var, siglow, sighigh, median as f32, crej);
                        if rejected[frame] != 0 {
                            r += 1;
                        }
                    }
                }
                let output = compact(stack, rejected, n);
                let changed = n != output;
                n = output;
                if !(changed && n > 3) {
                    break;
                }
            }
        }
        Rejection::SigMedian => {
            for _ in 0..MAX_LOOPS {
                let sigma = sd_f32(&stack[..n]).0;
                let medianf = quickmedian_f32(&mut stack[..n]) as f32;
                let mut changed = 0usize;
                for frame in 0..n {
                    if sigma_clipping_f(stack[frame], sigma, siglow, sighigh, medianf, crej) != 0 {
                        stack[frame] = medianf;
                        changed += 1;
                    }
                }
                if changed == 0 {
                    break;
                }
            }
        }
        Rejection::Winsorized => n = winsorized_f32(p, stack, rejected, &mut sc.w_stack, n, None, crej),
        Rejection::LinearFit => {
            for _ in 0..MAX_LOOPS {
                quicksort(&mut stack[..n]);
                sc.yf[..n].copy_from_slice(&stack[..n]);
                let (b, a) = fit_linear(&p.xf, &sc.yf, p.m_x, p.m_dx2, n);
                let mut sigma = 0.0f32;
                for (frame, &v) in stack[..n].iter().enumerate() {
                    sigma += (v - (a * frame as f32 + b)).abs();
                }
                sigma /= n as f32;
                for frame in 0..n {
                    if n as i64 - r <= 4 {
                        rejected[frame] = 0;
                    } else {
                        rejected[frame] = line_clipping_f(stack[frame], p.sig, sigma, frame, a, b, crej);
                        if rejected[frame] != 0 {
                            r += 1;
                        }
                    }
                }
                let output = compact(stack, rejected, n);
                let changed = n != output;
                n = output;
                if !(changed && n > 3) {
                    break;
                }
            }
        }
        Rejection::Gesdt => {
            quicksort(&mut stack[..n]);
            let median = gsl_median_from_sorted_f32(&stack[..n]);
            let max_outliers_total = (nb_frames as f32 * p.sig[0]) as i64;
            if removed as i64 >= max_outliers_total {
                return kept;
            }
            let max_outliers = (max_outliers_total - removed as i64) as usize;
            let out = &mut sc.outliers;
            out.clear();
            let w_stack = &mut sc.w_stack;
            w_stack[..n].copy_from_slice(&stack[..n]);
            rejected[..n].fill(0);
            let mut cold = 0usize;
            let mut size = n;
            for iter in 0..max_outliers {
                if size == 0 {
                    break;
                }
                // With one sample left the C code divides 0 by a NaN deviation: no outlier.
                let (gstat, max_index) = grubbs_stat_f(&w_stack[..size]);
                let crit = p.critical.get(iter + removed).copied().unwrap_or(f32::NAN);
                let x = w_stack[max_index];
                // Master fix (find_ESD_candidates): after each removal the sorted
                // working stack loses the cold values already popped from its head,
                // so a non-head max_index must be offset by `cold` to map back into
                // the original sorted stack.
                let i = if max_index == 0 {
                    cold += 1;
                    cold - 1
                } else {
                    max_index + cold
                };
                out.push(Outlier { x, i, out: gstat > crit });
                w_stack.copy_within(max_index + 1..size, max_index);
                size -= 1;
            }
            confirm_outliers(out, median, rejected, crej);
            n = compact(stack, rejected, n);
        }
        Rejection::None => {}
    }
    n
}

/// The most frames whose samples are put in order side by side.
const MAX_SORTED_SIDE: usize = 128;

/// The comparisons that put `n` samples in order whatever they are: the merge exchange of Batcher.
fn sorting_pairs(n: usize) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let top = n.next_power_of_two() / 2;
    let mut p = top;
    while p > 0 {
        let (mut q, mut r, mut d) = (top, 0, p);
        loop {
            pairs.extend((0..n - d).filter(|i| i & p == r).map(|i| (i, i + d)));
            if q == p {
                break;
            }
            (d, q, r) = (q - p, q / 2, p);
        }
        p /= 2;
    }
    pairs
}

/// The columns of `rows` in ascending order, those with a NaN excepted.
#[inline(always)]
fn sort_side(rows: &mut [[f32; SIDE]], pairs: &[(usize, usize)]) {
    for &(i, j) in pairs {
        let (a, b) = (rows[i], rows[j]);
        for x in 0..SIDE {
            rows[i][x] = if b[x] < a[x] { b[x] } else { a[x] };
            rows[j][x] = if b[x] < a[x] { a[x] } else { b[x] };
        }
    }
}

/// The first pass of the clipping about a line of the ordered samples `sorted` of [`SIDE`] pixels:
/// the pixels that keep them all.
#[inline(always)]
fn kept_by_the_line(p: &RejectionParams, sorted: &[[f32; SIDE]]) -> [bool; SIDE] {
    let n = sorted.len();
    if n <= 4 {
        return [true; SIDE];
    }
    // `fit_linear`, column by column
    let mut m_y = sorted[0];
    for (row, by) in sorted.iter().zip(&p.xf).skip(1) {
        m_y.iter_mut().zip(row).for_each(|(m, y)| *m += (y - *m) * by);
    }
    let mut m_dxdy = [0.0f32; SIDE];
    let mut dx = -p.m_x;
    for (row, by) in sorted.iter().zip(&p.xf) {
        for x in 0..SIDE {
            m_dxdy[x] += (dx * (row[x] - m_y[x]) - m_dxdy[x]) * by;
        }
        dx += 1.0;
    }
    let slope = m_dxdy.map(|v| v * p.m_dx2);
    let start: [f32; SIDE] = std::array::from_fn(|x| m_y[x] - p.m_x * slope[x]);
    let mut sigma = [0.0f32; SIDE];
    for (i, row) in sorted.iter().enumerate() {
        for x in 0..SIDE {
            sigma[x] += (row[x] - (slope[x] * i as f32 + start[x])).abs();
        }
    }
    let limits = p.sig.map(|s| sigma.map(|sigma| sigma / n as f32 * s));
    let mut kept = [true; SIDE];
    for (i, row) in sorted.iter().enumerate() {
        let i = i as f32;
        for x in 0..SIDE {
            kept[x] &= !((slope[x] * i + start[x] - row[x] > limits[0][x]) | (row[x] - slope[x] * i - start[x] > limits[1][x]));
        }
    }
    kept
}

/// The pixels combined side by side by [`mean_and_reject_side_f32`].
pub const SIDE: usize = 16;

/// The deviation of each of the columns of `rows`, as [`sd_f32`] works out one: the sums are in
/// double precision, where the samples of a column add up the same in any order.
#[inline(always)]
fn sd_side(rows: &[[f32; SIDE]]) -> [f32; SIDE] {
    let n = rows.len() as f64;
    let mut acc = [0.0f64; SIDE];
    for row in rows {
        acc.iter_mut().zip(row).for_each(|(a, v)| *a += f64::from(*v));
    }
    let mean = acc.map(|a| (a / n) as f32);
    acc = [0.0; SIDE];
    for row in rows {
        for ((a, v), mean) in acc.iter_mut().zip(row).zip(&mean) {
            let d = v - mean;
            *a += f64::from(d * d);
        }
    }
    acc.map(|a| ((a / (n - 1.0)) as f32).sqrt())
}

/// [`mean_and_reject_f32`] of [`SIDE`] pixels at once, a row of `rows` for each frame. The
/// deviations are measured side by side; a column that loses a sample, or that has an empty one,
/// goes on by itself. `work` and `columns` are scratch.
#[inline(always)]
pub fn mean_and_reject_side_f32(
    p: &RejectionParams,
    sc: &mut Scratch<f32>,
    rows: &[[f32; SIDE]],
    work: &mut Vec<[f32; SIDE]>,
    columns: &mut Vec<f32>,
    weights: Option<&[f64]>,
    crej: &mut [[i32; 2]; SIDE],
) -> [f64; SIDE] {
    let n = p.nb_frames;
    *crej = [[0; 2]; SIDE];
    let measured = if n >= 2 && matches!(p.rejection, Rejection::Winsorized | Rejection::Sigma | Rejection::SigMedian) {
        measure_side(p, rows, work, columns, weights)
    } else if !p.pairs.is_empty() {
        order_side(p, rows, work, weights)
    } else {
        Side::default()
    };
    let Side { whole, kept, ordered, median, sigma, sum, norm } = measured;
    std::array::from_fn(|x| {
        if kept[x] && (weights.is_none() || (norm != 0.0 && sum[x] != 0.0)) {
            return sum[x] / norm;
        }
        if whole[x] && weights.is_none() && p.rejection == Rejection::Winsorized {
            let stack = &mut columns[x * n..(x + 1) * n];
            let first = Some((sigma[x], median[x]));
            let kept = winsorized_f32(p, stack, &mut sc.rejected, &mut sc.w_stack, n, first, &mut crej[x]);
            return stack[..kept].iter().fold(0.0, |sum, v| sum + f64::from(*v)) / kept as f64;
        }
        // The one place that takes a pixel by itself, so that it is compiled with this function.
        let from = if ordered[x] && weights.is_none() { &work[..] } else { rows };
        sc.stack.iter_mut().zip(from).for_each(|(s, row)| *s = row[x]);
        mean_and_reject_f32(p, sc, weights, None, None, &mut crej[x])
    })
}

/// What [`measure_side`] and [`order_side`] find of [`SIDE`] pixels: those without empty samples,
/// those that keep them all, those whose samples are in order in the scratch, the median and the deviation of the first pass, the weighted sums and the sum of the weights.
#[derive(Default)]
struct Side {
    whole: [bool; SIDE],
    kept: [bool; SIDE],
    ordered: [bool; SIDE],
    median: [f32; SIDE],
    sigma: [f32; SIDE],
    sum: [f64; SIDE],
    norm: f64,
}

/// The first pass of the clipping of [`SIDE`] pixels, side by side.
#[inline(always)]
fn measure_side(
    p: &RejectionParams,
    rows: &[[f32; SIDE]],
    work: &mut Vec<[f32; SIDE]>,
    columns: &mut Vec<f32>,
    weights: Option<&[f64]>,
) -> Side {
    let n = rows.len();
    let mut whole = [true; SIDE];
    for row in rows {
        whole.iter_mut().zip(row).for_each(|(w, v)| *w &= *v != 0.0 && v.is_finite());
    }
    // the median leaves the samples of a column in the order the next passes take them
    columns.resize(n * SIDE, 0.0);
    for (f, row) in rows.iter().enumerate() {
        row.iter().enumerate().for_each(|(x, v)| columns[x * n + f] = *v);
    }
    let mut median = [0.0f32; SIDE];
    for ((median, column), whole) in median.iter_mut().zip(columns.chunks_exact_mut(n)).zip(&mut whole) {
        if *whole {
            let m = quickmedian_f32(column);
            *median = m as f32;
            *whole = m != 0.0;
        }
    }
    let mut sigma = sd_side(rows);
    if p.rejection == Rejection::Winsorized {
        work.clear();
        work.extend_from_slice(rows);
        let mut settled = whole.map(|w| !w);
        for _ in 0..MAX_LOOPS {
            let (mut low, mut high) = ([0.0f32; SIDE], [0.0f32; SIDE]);
            for x in 0..SIDE {
                (low[x], high[x]) = (median[x] - 1.5 * sigma[x], median[x] + 1.5 * sigma[x]);
            }
            for row in work.iter_mut() {
                for ((w, m0), m1) in row.iter_mut().zip(&low).zip(&high) {
                    let lo = if *m0 > *w { *m0 } else { *w };
                    *w = if *m1 < lo { *m1 } else { lo };
                }
            }
            let next = sd_side(work);
            for x in 0..SIDE {
                if !settled[x] {
                    let before = sigma[x];
                    sigma[x] = 1.134 * next[x];
                    settled[x] = (sigma[x] - before).abs() <= before * 0.0005;
                }
            }
            if settled.iter().all(|s| *s) {
                break;
            }
        }
    }
    // up to four samples nothing is taken away
    let mut kept = whole;
    if n > 4 || p.rejection == Rejection::SigMedian {
        let limits: [[f32; SIDE]; 2] = p.sig.map(|s| sigma.map(|sigma| sigma * s));
        for row in rows {
            for x in 0..SIDE {
                kept[x] &= !((median[x] - row[x] > limits[0][x]) | (row[x] - median[x] > limits[1][x]));
            }
        }
    }
    let (sum, norm) = sum_side(rows, weights);
    Side { whole, kept, ordered: [false; SIDE], median, sigma, sum, norm }
}

/// The samples of [`SIDE`] pixels put in order in `work`, and the first pass of the clipping about a line.
#[inline(always)]
fn order_side(p: &RejectionParams, rows: &[[f32; SIDE]], work: &mut Vec<[f32; SIDE]>, weights: Option<&[f64]>) -> Side {
    let (mut whole, mut ordered) = ([true; SIDE], [true; SIDE]);
    for row in rows {
        for x in 0..SIDE {
            ordered[x] &= row[x].is_finite();
            whole[x] &= row[x] != 0.0;
        }
    }
    work.clear();
    work.extend_from_slice(rows);
    sort_side(work, &p.pairs);
    if p.rejection != Rejection::LinearFit {
        return Side { ordered, ..Side::default() };
    }
    let line = kept_by_the_line(p, work);
    let kept = std::array::from_fn(|x| whole[x] && ordered[x] && line[x]);
    let (sum, norm) = sum_side(if weights.is_some() { rows } else { &work[..] }, weights);
    Side { whole, kept, ordered, sum, norm, ..Side::default() }
}

/// The sum of each column of `rows`, each row by its weight, and the sum of the weights.
#[inline(always)]
fn sum_side(rows: &[[f32; SIDE]], weights: Option<&[f64]>) -> ([f64; SIDE], f64) {
    let (mut sum, mut norm) = ([0.0f64; SIDE], 0.0f64);
    match weights {
        Some(weights) => {
            for (row, weight) in rows.iter().zip(weights) {
                sum.iter_mut().zip(row).for_each(|(s, v)| *s += f64::from(*v) * weight);
                norm += weight;
            }
        }
        None => {
            for row in rows {
                sum.iter_mut().zip(row).for_each(|(s, v)| *s += f64::from(*v));
            }
            norm = rows.len() as f64;
        }
    }
    (sum, norm)
}

/// `mean_and_reject` for float data. `weights` is the per-frame weight row of the layer
/// when weighting is active.
#[inline(always)]
pub fn mean_and_reject_f32(
    p: &RejectionParams,
    sc: &mut Scratch<f32>,
    weights: Option<&[f64]>,
    masks: Option<&[f64]>,
    drizzle: Option<&[f32]>,
    crej: &mut [i32; 2],
) -> f64 {
    let n = p.nb_frames;
    let kept = apply_rejection_f32(p, sc, drizzle, crej);
    if kept == 0 {
        return quickmedian_f32(&mut sc.stack[..n]);
    }
    if weights.is_some() || masks.is_some() || drizzle.is_some() {
        let w = weights;
        let (mut pmin, mut pmax) = (f32::MAX, -f32::MAX);
        for &v in &sc.stack[..kept] {
            if pmin > v {
                pmin = v;
            }
            if pmax < v {
                pmax = v;
            }
        }
        let (mut sum, mut norm) = (0.0f64, 0.0f64);
        for frame in 0..n {
            let val = sc.o_stack[frame];
            if val >= pmin && val <= pmax && val != 0.0 {
                let mut wn = w.map_or(1.0, |a| a[frame]);
                if let Some(m) = masks {
                    wn *= m[frame];
                }
                if let Some(dz) = drizzle {
                    wn *= f64::from(dz[frame]);
                }
                sum += f64::from(val) * wn;
                norm += wn;
            }
        }
        if norm == 0.0 || sum == 0.0 {
            sum = 0.0;
            for frame in 0..n {
                let val = sc.o_stack[frame];
                if val >= pmin && val <= pmax && val > 0.0 {
                    sum += f64::from(val);
                }
            }
            return sum / kept as f64;
        }
        return sum / norm;
    }
    let mut sum = 0.0f64;
    for &v in &sc.stack[..kept] {
        sum += f64::from(v);
    }
    sum / kept as f64
}

// ------------------------------------------------------------------------------- ushort

#[inline]
fn percentile_clipping_u(pixel: u16, sig: [f32; 2], median: f32, rej: &mut [i32; 2]) -> i32 {
    let fp = f32::from(pixel);
    if (median - fp) / median > sig[0] {
        rej[0] += 1;
        -1
    } else if (fp - median) / median > sig[1] {
        rej[1] += 1;
        1
    } else {
        0
    }
}

#[inline]
fn sigma_clipping_u(pixel: u16, sig: [f32; 2], sigma: f32, median: f32, rej: &mut [i32; 2]) -> i32 {
    let fp = f32::from(pixel);
    if median - fp > sig[0] * sigma {
        rej[0] += 1;
        -1
    } else if fp - median > sig[1] * sigma {
        rej[1] += 1;
        1
    } else {
        0
    }
}

#[inline]
fn line_clipping_u(pixel: u16, sig: [f32; 2], sigma: f32, i: usize, a: f32, b: f32, rej: &mut [i32; 2]) -> i32 {
    let fp = f32::from(pixel);
    let fi = i as f32;
    if a * fi + b - fp > sigma * sig[0] {
        rej[0] += 1;
        -1
    } else if fp - a * fi - b > sigma * sig[1] {
        rej[1] += 1;
        1
    } else {
        0
    }
}

#[inline]
fn grubbs_stat_u(stack: &[u16]) -> (f32, usize) {
    let n = stack.len();
    let (sd, avg) = sd_u16_with_mean(stack);
    let mut max_dev = avg - f32::from(stack[0]);
    let md2 = f32::from(stack[n - 1]) - avg;
    let idx = if md2 > max_dev {
        max_dev = md2;
        n - 1
    } else {
        0
    };
    (max_dev / sd, idx)
}

/// `apply_rejection_ushort`.
#[inline]
pub fn apply_rejection_u16(p: &RejectionParams, sc: &mut Scratch<u16>, drizzle: Option<&[f32]>, crej: &mut [i32; 2]) -> usize {
    let nb_frames = p.nb_frames;
    let stack = &mut sc.stack;
    let rejected = &mut sc.rejected;
    sc.o_stack[..nb_frames].copy_from_slice(&stack[..nb_frames]);
    let mut kept = 0usize;
    // remove null pixels (or null drizzle weights or both)
    if let Some(d_stack) = drizzle {
        for frame in 0..nb_frames {
            if stack[frame] > 0 && d_stack[frame] != 0.0 {
                if frame != kept {
                    stack[kept] = stack[frame];
                }
                kept += 1;
            }
        }
    } else {
        for frame in 0..nb_frames {
            if stack[frame] != 0 {
                if frame != kept {
                    stack[kept] = stack[frame];
                }
                kept += 1;
            }
        }
    }
    if kept <= 1 {
        return kept;
    }
    let removed = nb_frames - kept;
    let mut n = kept;
    let mut median = 0.0f32;
    let mut r: i64 = 0;
    if matches!(p.rejection, Rejection::Percentile | Rejection::Sigma | Rejection::Mad | Rejection::SigMedian | Rejection::Winsorized) {
        median = quickmedian_u16(&mut stack[..n]) as f32;
        if median == 0.0 {
            return 0;
        }
    }
    match p.rejection {
        Rejection::Percentile => {
            for frame in 0..n {
                rejected[frame] = percentile_clipping_u(stack[frame], p.sig, median, crej);
            }
            n = compact(stack, rejected, n);
        }
        Rejection::Sigma | Rejection::Mad => {
            let mut firstloop = true;
            for _ in 0..MAX_LOOPS {
                let var = if p.rejection == Rejection::Sigma { sd_u16(&stack[..n]) } else { mad_u16(&stack[..n], f64::from(median)) };
                if !firstloop {
                    median = quickmedian_u16(&mut stack[..n]) as f32;
                } else {
                    firstloop = false;
                }
                for frame in 0..n {
                    if n as i64 - r <= 4 {
                        rejected[frame] = 0;
                    } else {
                        rejected[frame] = sigma_clipping_u(stack[frame], p.sig, var, median, crej);
                        if rejected[frame] != 0 {
                            r += 1;
                        }
                    }
                }
                let output = compact(stack, rejected, n);
                let changed = n != output;
                n = output;
                if !(changed && n > 3) {
                    break;
                }
            }
        }
        Rejection::SigMedian => {
            let mut firstloop = true;
            for _ in 0..MAX_LOOPS {
                let sigma = sd_u16(&stack[..n]);
                if !firstloop {
                    median = quickmedian_u16(&mut stack[..n]) as f32;
                } else {
                    firstloop = false;
                }
                let mut changed = 0usize;
                for frame in 0..n {
                    if sigma_clipping_u(stack[frame], p.sig, sigma, median, crej) != 0 {
                        // C float to unsigned short conversion truncates.
                        stack[frame] = median as u16;
                        changed += 1;
                    }
                }
                if changed == 0 {
                    break;
                }
            }
        }
        Rejection::Winsorized => {
            let mut firstloop = true;
            let w_stack = &mut sc.w_stack;
            for _ in 0..MAX_LOOPS {
                let mut sigma = sd_u16(&stack[..n]);
                if !firstloop {
                    median = quickmedian_u16(&mut stack[..n]) as f32;
                } else {
                    firstloop = false;
                }
                w_stack[..n].copy_from_slice(&stack[..n]);
                for _ in 0..MAX_LOOPS {
                    let m0 = roundf_to_word(median - 1.5 * sigma);
                    let m1 = roundf_to_word(median + 1.5 * sigma);
                    for w in &mut w_stack[..n] {
                        let lo = if *w < m0 { m0 } else { *w };
                        *w = if lo > m1 { m1 } else { lo };
                    }
                    let sigma0 = sigma;
                    sigma = 1.134 * sd_u16(&w_stack[..n]);
                    if (sigma - sigma0).abs() <= sigma0 * 0.0005 {
                        break;
                    }
                }
                for frame in 0..n {
                    if n as i64 - r <= 4 {
                        rejected[frame] = 0;
                    } else {
                        rejected[frame] = sigma_clipping_u(stack[frame], p.sig, sigma, median, crej);
                        if rejected[frame] != 0 {
                            r += 1;
                        }
                    }
                }
                let output = compact(stack, rejected, n);
                let changed = n != output;
                n = output;
                if !(changed && n > 3) {
                    break;
                }
            }
        }
        Rejection::LinearFit => {
            for _ in 0..MAX_LOOPS {
                quicksort(&mut stack[..n]);
                for frame in 0..n {
                    sc.yf[frame] = f32::from(stack[frame]);
                }
                let (b, a) = fit_linear(&p.xf, &sc.yf, p.m_x, p.m_dx2, n);
                let mut sigma = 0.0f32;
                for (frame, &v) in stack[..n].iter().enumerate() {
                    sigma += (f32::from(v) - (a * frame as f32 + b)).abs();
                }
                sigma /= n as f32;
                for frame in 0..n {
                    if n as i64 - r <= 4 {
                        rejected[frame] = 0;
                    } else {
                        rejected[frame] = line_clipping_u(stack[frame], p.sig, sigma, frame, a, b, crej);
                        if rejected[frame] != 0 {
                            r += 1;
                        }
                    }
                }
                let output = compact(stack, rejected, n);
                let changed = n != output;
                n = output;
                if !(changed && n > 3) {
                    break;
                }
            }
        }
        Rejection::Gesdt => {
            quicksort(&mut stack[..n]);
            let median = gsl_median_from_sorted_u16(&stack[..n]);
            let max_outliers_total = (nb_frames as f32 * p.sig[0]) as i64;
            if removed as i64 >= max_outliers_total {
                return kept;
            }
            let max_outliers = (max_outliers_total - removed as i64) as usize;
            let out = &mut sc.outliers;
            out.clear();
            let w_stack = &mut sc.w_stack;
            w_stack[..n].copy_from_slice(&stack[..n]);
            rejected[..n].fill(0);
            let mut cold = 0usize;
            let mut size = n;
            for iter in 0..max_outliers {
                if size == 0 {
                    break;
                }
                let (gstat, max_index) = grubbs_stat_u(&w_stack[..size]);
                let crit = p.critical.get(iter + removed).copied().unwrap_or(f32::NAN);
                let x = f32::from(w_stack[max_index]);
                // Master fix (find_ESD_candidates): after each removal the sorted
                // working stack loses the cold values already popped from its head,
                // so a non-head max_index must be offset by `cold` to map back into
                // the original sorted stack.
                let i = if max_index == 0 {
                    cold += 1;
                    cold - 1
                } else {
                    max_index + cold
                };
                out.push(Outlier { x, i, out: gstat > crit });
                w_stack.copy_within(max_index + 1..size, max_index);
                size -= 1;
            }
            confirm_outliers(out, median, rejected, crej);
            n = compact(stack, rejected, n);
        }
        Rejection::None => {}
    }
    n
}

/// `mean_and_reject` for 16-bit data (result in ADU).
#[inline]
pub fn mean_and_reject_u16(
    p: &RejectionParams,
    sc: &mut Scratch<u16>,
    weights: Option<&[f64]>,
    masks: Option<&[f64]>,
    drizzle: Option<&[f32]>,
    crej: &mut [i32; 2],
) -> f64 {
    let n = p.nb_frames;
    let kept = apply_rejection_u16(p, sc, drizzle, crej);
    if kept == 0 {
        return quickmedian_u16(&mut sc.stack[..n]);
    }
    if weights.is_some() || masks.is_some() || drizzle.is_some() {
        let w = weights;
        let (mut pmin, mut pmax) = (65535u16, 0u16);
        for &v in &sc.stack[..kept] {
            if pmin > v {
                pmin = v;
            }
            if pmax < v {
                pmax = v;
            }
        }
        let (mut sum, mut norm) = (0.0f64, 0.0f64);
        for frame in 0..n {
            let val = sc.o_stack[frame];
            if val >= pmin && val <= pmax && val > 0 {
                let mut wn = w.map_or(1.0, |a| a[frame]);
                if let Some(m) = masks {
                    wn *= m[frame];
                }
                if let Some(dz) = drizzle {
                    wn *= f64::from(dz[frame]);
                }
                sum += f64::from(val) * wn;
                norm += wn;
            }
        }
        if norm == 0.0 || sum == 0.0 {
            sum = 0.0;
            for frame in 0..n {
                let val = sc.o_stack[frame];
                if val >= pmin && val <= pmax && val > 0 {
                    sum += f64::from(val);
                }
            }
            return sum / kept as f64;
        }
        return sum / norm;
    }
    let sum: i64 = sc.stack[..kept].iter().map(|&v| i64::from(v)).sum();
    sum as f64 / kept as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_f(rej: Rejection, sig: [f32; 2], v: &[f32]) -> (f64, [i32; 2]) {
        let p = RejectionParams::new(rej, sig, v.len());
        let mut sc = Scratch::<f32>::new(v.len());
        sc.stack.copy_from_slice(v);
        let mut c = [0, 0];
        let m = mean_and_reject_f32(&p, &mut sc, None, None, None, &mut c);
        (m, c)
    }

    /// Sixteen pixels at once give, bit for bit, what each one gives by itself.
    #[test]
    fn the_pixels_side_by_side_are_those_combined_one_by_one() {
        let mut seed = 5u64;
        let mut next = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 40) as f32 / (1u64 << 24) as f32
        };
        for rejection in [
            Rejection::Winsorized,
            Rejection::Sigma,
            Rejection::SigMedian,
            Rejection::Mad,
            Rejection::LinearFit,
            Rejection::Gesdt,
            Rejection::None,
        ] {
            for n in [2usize, 3, 4, 5, 6, 8, 9, 10, 12, 15, 24, 41, 100] {
                let p = RejectionParams::new(rejection, if rejection == Rejection::Gesdt { [0.3, 0.05] } else { [2.5, 2.2] }, n);
                let mut sc = Scratch::<f32>::new(n);
                let given: Vec<f64> = (0..n).map(|f| 0.5 + f as f64 / n as f64).collect();
                let (mut work, mut columns) = (Vec::new(), Vec::new());
                for round in 0..60 {
                    let mut rows = vec![[0.0f32; SIDE]; n];
                    for v in rows.iter_mut().flatten() {
                        let noise = (next() + next() + next() + next() - 2.0) * 0.01;
                        let odd = next();
                        *v = if odd < 0.01 { 0.0 } else { 0.1 + noise + f32::from(odd > 0.98) * next() };
                    }
                    for weights in [None, Some(&given[..])] {
                        let mut got_rejected = [[0; 2]; SIDE];
                        let got = mean_and_reject_side_f32(&p, &mut sc, &rows, &mut work, &mut columns, weights, &mut got_rejected);
                        for x in 0..SIDE {
                            sc.stack.iter_mut().zip(&rows).for_each(|(s, row)| *s = row[x]);
                            let mut rejected = [0; 2];
                            let want = mean_and_reject_f32(&p, &mut sc, weights, None, None, &mut rejected);
                            assert_eq!((got[x] as f32).to_bits(), (want as f32).to_bits(), "{rejection:?} {n} {round} {x}");
                            assert_eq!(got_rejected[x], rejected, "{rejection:?} {n} {round} {x}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn sigma_rejects_a_hot_pixel() {
        let v = [0.20f32, 0.21, 0.19, 0.20, 0.22, 0.18, 0.95, 0.20, 0.21, 0.19];
        let (m, c) = run_f(Rejection::Sigma, [3.0, 3.0], &v);
        assert_eq!(c, [0, 1]);
        assert!((m - 0.2).abs() < 0.01, "{m}");
        let (m, c) = run_f(Rejection::Winsorized, [3.0, 3.0], &v);
        assert_eq!(c[1], 1);
        assert!((m - 0.2).abs() < 0.01, "{m}");
    }

    #[test]
    fn zeros_are_ignored_and_all_zero_gives_zero() {
        let (m, _) = run_f(Rejection::None, [0.0, 0.0], &[0.0, 0.5, 0.0, 0.7]);
        assert!((m - 0.6).abs() < 1e-7);
        let (m, _) = run_f(Rejection::Sigma, [3.0, 3.0], &[0.0, 0.0, 0.0]);
        assert_eq!(m, 0.0);
    }

    #[test]
    fn gesdt_critical_values_are_finite() {
        let c = gesdt_critical_values(10, [0.3, 0.05]);
        assert_eq!(c.len(), 3);
        assert!(c.iter().all(|v| v.is_finite() && *v > 1.0), "{c:?}");
    }

    #[test]
    fn ushort_paths_run() {
        let p = RejectionParams::new(Rejection::LinearFit, [5.0, 5.0], 8);
        let mut sc = Scratch::<u16>::new(8);
        sc.stack.copy_from_slice(&[1000, 1010, 990, 1005, 60000, 995, 1002, 998]);
        let mut c = [0, 0];
        let m = mean_and_reject_u16(&p, &mut sc, None, None, None, &mut c);
        assert!(m > 900.0 && m < 9000.0, "{m}");
        for rej in [Rejection::Percentile, Rejection::Sigma, Rejection::Mad, Rejection::SigMedian, Rejection::Winsorized, Rejection::Gesdt]
        {
            let p = RejectionParams::new(rej, if rej == Rejection::Gesdt { [0.3, 0.05] } else { [0.2, 0.1] }, 8);
            let mut sc = Scratch::<u16>::new(8);
            sc.stack.copy_from_slice(&[1000, 1010, 990, 1005, 60000, 995, 1002, 998]);
            let mut c = [0, 0];
            let m = mean_and_reject_u16(&p, &mut sc, None, None, None, &mut c);
            assert!(m.is_finite());
        }
    }
    /// `args->drizzle`: pixels with a null drizzle weight are removed from the kept set
    /// before the rejection pass (rejection_float.c / apply_rejection_ushort), and the mean
    /// multiplies the weight by the drizzle weight (median_and_mean.c `n *= dstack[frame]`).
    #[test]
    fn drizzle_null_weights_exclude_and_weights_scale_the_mean() {
        let p = RejectionParams::new(Rejection::None, [0.0, 0.0], 3);
        let mut c = [0i32; 2];
        // Float lane: values of frames 0..2, second frame has weight 0 -> excluded.
        let mut sc = Scratch::<f32>::new(3);
        sc.stack[..3].copy_from_slice(&[0.2, 0.9, 0.4]);
        let dz = [1.0f32, 0.0, 2.0];
        let m = mean_and_reject_f32(&p, &mut sc, None, None, Some(&dz), &mut c);
        let want = (0.2f64 + 0.4f64 * 2.0) / 3.0; // = 1.0/3 (0.333...)
        assert!((m - want).abs() < 1e-6, "weighted mean {m} vs {want}");
        // All weights zero -> median fallback of the unfiltered stack.
        let mut sc = Scratch::<f32>::new(3);
        sc.stack[..3].copy_from_slice(&[0.2, 0.9, 0.3]);
        let dz0 = [0.0f32; 3];
        let m = mean_and_reject_f32(&p, &mut sc, None, None, Some(&dz0), &mut c);
        assert!((m - 0.3).abs() < 1e-6, "median fallback {m}");

        // U16 lane: `stack[frame] > 0 && dstack != 0.f`.
        let mut sc = Scratch::<u16>::new(3);
        sc.stack[..3].copy_from_slice(&[1000u16, 60000, 2000]);
        let dz = [1.0f32, 0.0, 2.0];
        let m = mean_and_reject_u16(&p, &mut sc, None, None, Some(&dz), &mut c);
        let want = (1000f64 + 2000f64 * 2.0) / 3.0;
        assert!((m - want).abs() < 0.5, "u16 weighted mean {m} vs {want}");
    }
}
