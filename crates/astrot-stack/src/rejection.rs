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
}

impl RejectionParams {
    pub fn new(rejection: Rejection, sig: [f32; 2], nb_frames: usize) -> Self {
        let mut p = Self { rejection, sig, nb_frames, critical: Vec::new(), xf: Vec::new(), m_x: 0.0, m_dx2: 0.0 };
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

/// `apply_rejection_float`: returns the number of kept pixels, now in `sc.stack[..kept]`.
#[inline]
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
        Rejection::Winsorized => {
            let w_stack = &mut sc.w_stack;
            for _ in 0..MAX_LOOPS {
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
        }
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

/// `mean_and_reject` for float data. `weights` is the per-frame weight row of the layer
/// when weighting is active.
#[inline]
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
