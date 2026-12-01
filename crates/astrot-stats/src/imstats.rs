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
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use std::ops::Range;

use crate::robust::{self, NULL_STATS};

/// min, max
pub const STATS_MINMAX: u32 = 1;
/// noise, mean, sigma
pub const STATS_SIGMEAN: u32 = 1 << 1;
/// median, mean, sigma, noise, min, max
pub const STATS_BASIC: u32 = 1 << 2;
/// median absolute deviation
pub const STATS_MAD: u32 = 1 << 3;
/// average absolute deviation
pub const STATS_AVGDEV: u32 = 1 << 4;
/// biweight midvariance
pub const STATS_BWMV: u32 = 1 << 5;
/// IKSS location and scale (normalisation)
pub const STATS_IKSS: u32 = 1 << 6;
/// work on CFA channels
pub const STATS_FOR_CFA: u32 = 1 << 7;
pub const STATS_MAIN: u32 = STATS_BASIC | STATS_AVGDEV | STATS_MAD | STATS_BWMV;
pub const STATS_EXTRA: u32 = STATS_MAIN | STATS_IKSS;
pub const STATS_NORM: u32 = STATS_BASIC | STATS_MAD | STATS_IKSS;
pub const STATS_LITENORM: u32 = STATS_BASIC | STATS_MAD;

/// the engine `imstats`. Fields equal to [`NULL_STATS`] (and counts at -1) were not computed.
/// Units follow the engine: ADU for 8 and 16-bit data (`norm_value` 255 or 65535), `[0, 1]` for
/// float data (`norm_value` 1), except that float samples of an integer sequence are stored
/// in ADU too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImStats {
    pub total: i64,
    pub ngoodpix: i64,
    pub mean: f64,
    pub median: f64,
    pub sigma: f64,
    pub avg_dev: f64,
    pub mad: f64,
    pub sqrtbwmv: f64,
    pub location: f64,
    pub scale: f64,
    pub min: f64,
    pub max: f64,
    pub norm_value: f64,
    pub bgnoise: f64,
}

impl Default for ImStats {
    /// `stats_set_default_values`.
    fn default() -> Self {
        Self {
            total: -1,
            ngoodpix: -1,
            mean: NULL_STATS,
            median: NULL_STATS,
            sigma: NULL_STATS,
            avg_dev: NULL_STATS,
            mad: NULL_STATS,
            sqrtbwmv: NULL_STATS,
            location: NULL_STATS,
            scale: NULL_STATS,
            min: NULL_STATS,
            max: NULL_STATS,
            norm_value: NULL_STATS,
            bgnoise: NULL_STATS,
        }
    }
}

/// The `BITPIX` classes the engine distinguishes for `normValue`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// `BYTE_IMG`: 8-bit data held as WORDs.
    Byte,
    /// `USHORT_IMG` (and `SHORT_IMG`, converted on read).
    Ushort,
    /// `FLOAT_IMG`.
    Float,
}

fn is_null(v: f64) -> bool {
    v == NULL_STATS
}

fn wants_median(option: u32) -> bool {
    option & (STATS_BASIC | STATS_AVGDEV | STATS_MAD | STATS_BWMV | STATS_IKSS) != 0
}

/// the engine's cache-only call (`statistics_internal(NULL, ...)`): `true` when `st` already holds
/// every field `option` needs, so the engine returns it without reading the image.
pub fn cache_satisfies(st: &ImStats, option: u32) -> bool {
    if option & (STATS_MINMAX | STATS_BASIC) != 0 && (is_null(st.min) || is_null(st.max)) {
        return false;
    }
    if option & (STATS_SIGMEAN | STATS_BASIC) != 0 && (st.ngoodpix <= 0 || is_null(st.mean) || is_null(st.sigma) || is_null(st.bgnoise)) {
        return false;
    }
    if st.ngoodpix == 0 {
        return false;
    }
    if wants_median(option) && is_null(st.median) {
        return false;
    }
    if option & STATS_AVGDEV != 0 && is_null(st.avg_dev) {
        return false;
    }
    if option & (STATS_MAD | STATS_BWMV | STATS_IKSS) != 0 && is_null(st.mad) {
        return false;
    }
    if option & STATS_BWMV != 0 && is_null(st.sqrtbwmv) {
        return false;
    }
    if option & STATS_IKSS != 0 && (is_null(st.location) || is_null(st.scale)) {
        return false;
    }
    true
}

// ------------------------------------------------------------------------- threading

/// the engine `limit_threading`: `threads` capped so that every thread gets at least
/// `min_iterations` iterations (at least one thread).
pub fn limit_threading(threads: usize, min_iterations: usize, total: usize) -> usize {
    let max_chunks = (total / min_iterations.max(1)).max(1);
    if max_chunks < threads { max_chunks } else { threads.max(1) }
}

/// Iterations of thread `tid` in an OpenMP `schedule(static)` loop of `n` iterations on
/// `nthreads` threads (GCC: the first `n % nthreads` threads get one more).
pub fn static_chunk(n: usize, nthreads: usize, tid: usize) -> Range<usize> {
    let nthreads = nthreads.max(1);
    let mut q = n / nthreads;
    let mut tt = n % nthreads;
    if tid < tt {
        tt = 0;
        q += 1;
    }
    let s0 = q * tid + tt;
    s0..(s0 + q).min(n)
}

// ------------------------------------------------------------------------- sorting helpers

/// `quickmedian_double`: sorting network below 9 samples, otherwise Hoare quickselect; the
/// even case averages `a[k-1]` and `a[k]` (not always the lower middle order statistic).
pub fn quickmedian_f64(a: &mut [f64]) -> f64 {
    let n = a.len();
    if n < 9 {
        return match n {
            0 => 0.0,
            1 => a[0],
            _ => {
                robust::sortnet(a);
                let k = n / 2;
                if n % 2 == 0 { (a[k - 1] + a[k]) / 2.0 } else { a[k] }
            }
        };
    }
    let k = robust::quickselect(a);
    if n % 2 == 0 { (a[k - 1] + a[k]) / 2.0 } else { a[k] }
}

/// CFITSIO `FnCompare_double`.
fn compare_double(a: f64, b: f64) -> i32 {
    if a < b {
        -1
    } else if a > b {
        1
    } else {
        0
    }
}

/// glibc 2.36 `qsort` on doubles: the top-down merge sort of `msort.c` (`n1 = n / 2`, the
/// left element wins ties), which also fixes where NaN values land.
pub fn glibc_qsort_f64(v: &mut [f64]) {
    let mut tmp = vec![0.0f64; v.len()];
    msort_with_tmp(v, &mut tmp);
}

fn msort_with_tmp(b: &mut [f64], t: &mut [f64]) {
    let n = b.len();
    if n <= 1 {
        return;
    }
    let n1 = n / 2;
    msort_with_tmp(&mut b[..n1], t);
    msort_with_tmp(&mut b[n1..], t);
    let (mut i, mut j, mut k) = (0usize, n1, 0usize);
    while i < n1 && j < n {
        if compare_double(b[i], b[j]) <= 0 {
            t[k] = b[i];
            i += 1;
        } else {
            t[k] = b[j];
            j += 1;
        }
        k += 1;
    }
    while i < n1 {
        t[k] = b[i];
        i += 1;
        k += 1;
    }
    b[..k].copy_from_slice(&t[..k]);
}

// ------------------------------------------------------------------------- CFITSIO kernels

const SIGMA_CLIP: f64 = 5.0;
const NITER: usize = 3;
/// CFITSIO literal (not `FRAC_1_SQRT_2`), kept for bit compatibility.
#[allow(clippy::approx_constant)]
const INV_SQRT2_CFITSIO: f64 = 0.707_106_78;

fn finish_mean_sigma(ngood: usize, sum: f64, sum2: f64) -> (usize, f64, f64) {
    match ngood {
        0 => (0, 0.0, 0.0),
        1 => (1, sum, 0.0),
        _ => {
            let m = sum / ngood as f64;
            (ngood, m, ((sum2 / ngood as f64) - (m * m)).sqrt())
        }
    }
}

pub use crate::robust::{fn_mean_sigma_f32, fn_mean_sigma_u16};

/// `FnMeanSigma_int` (zeros excluded); returns `(mean, sigma)`.
fn fn_mean_sigma_i32(data: &[i32]) -> (f64, f64) {
    let (mut n, mut sum, mut sum2) = (0usize, 0.0f64, 0.0f64);
    for &v in data {
        if v != 0 {
            n += 1;
            let x = f64::from(v);
            sum += x;
            sum2 += x * x;
        }
    }
    let (_, m, s) = finish_mean_sigma(n, sum, sum2);
    (m, s)
}

/// `FnNoise1_float`: per row, the 5-sigma clipped (3 passes) RMS of the first differences
/// between consecutive valid pixels (zero differences are not counted); median over rows
/// (glibc `qsort`, middle pair averaged); times `0.70710678`. Rows shorter than 3 pixels
/// give 0.
pub fn fn_noise1_f32(array: &[f32], nx: usize, ny: usize) -> f64 {
    if nx < 3 || array.len() < nx.saturating_mul(ny) {
        return 0.0;
    }
    // `#pragma omp parallel for`: the rows are independent; their noise values keep the row order.
    use rayon::prelude::*;
    let valid = |v: f32| v != 0.0 && !v.is_nan();
    let mut rows: Vec<f64> = array[..nx * ny]
        .par_chunks_exact(nx)
        .map_init(
            || vec![0.0f32; nx],
            |differences, rowpix| -> Option<f64> {
                let mut ii = 0usize;
                while ii < nx && !valid(rowpix[ii]) {
                    ii += 1;
                }
                if ii == nx {
                    return None;
                }
                let mut v1 = rowpix[ii];
                let mut nvals = 0usize;
                ii += 1;
                while ii < nx {
                    while ii < nx && !valid(rowpix[ii]) {
                        ii += 1;
                    }
                    if ii == nx {
                        break;
                    }
                    differences[nvals] = v1 - rowpix[ii];
                    nvals += 1;
                    v1 = rowpix[ii];
                    ii += 1;
                }
                if nvals < 2 {
                    return None;
                }
                let (_, mut mean, mut stdev) = fn_mean_sigma_f32(&differences[..nvals]);
                if stdev > 0.0 {
                    for _ in 0..NITER {
                        // The kept values and the sums of the next iteration share one pass.
                        let m = mean as f32;
                        let limit = SIGMA_CLIP * stdev;
                        let mut kk = 0usize;
                        let (mut n, mut sum, mut sum2) = (0usize, 0.0f64, 0.0f64);
                        for i in 0..nvals {
                            let d = differences[i];
                            if f64::from((d - m).abs()) < limit {
                                differences[kk] = d;
                                kk += 1;
                                if d != 0.0 && !d.is_nan() {
                                    n += 1;
                                    let x = f64::from(d);
                                    sum += x;
                                    sum2 += x * x;
                                }
                            }
                        }
                        if kk == nvals {
                            break;
                        }
                        nvals = kk;
                        (_, mean, stdev) = robust::mean_sigma_from(n, sum, sum2);
                    }
                }
                Some(stdev)
            },
        )
        .flatten()
        .collect();
    let xnoise = match rows.len() {
        0 => 0.0,
        1 => rows[0],
        n => {
            glibc_qsort_f64(&mut rows);
            (rows[(n - 1) / 2] + rows[n / 2]) / 2.0
        }
    };
    INV_SQRT2_CFITSIO * xnoise
}

/// `FnNoise1_ushort`: integer first differences, `FnMeanSigma_int`, row median by
/// `quickmedian_double` over the rows in order.
pub fn fn_noise1_u16(array: &[u16], nx: usize, ny: usize) -> f64 {
    if nx < 3 || array.len() < nx.saturating_mul(ny) {
        return 0.0;
    }
    use rayon::prelude::*;
    let process_row = |rowpix: &[u16], differences: &mut [i32]| -> Option<f64> {
        let mut ii = 0usize;
        while ii < nx && rowpix[ii] == 0 {
            ii += 1;
        }
        if ii == nx {
            return None;
        }
        let mut v1 = rowpix[ii];
        let mut nvals = 0usize;
        ii += 1;
        while ii < nx {
            while ii < nx && rowpix[ii] == 0 {
                ii += 1;
            }
            if ii == nx {
                break;
            }
            differences[nvals] = i32::from(v1) - i32::from(rowpix[ii]);
            nvals += 1;
            v1 = rowpix[ii];
            ii += 1;
        }
        if nvals < 2 {
            return None;
        }
        let (mut mean, mut stdev) = fn_mean_sigma_i32(&differences[..nvals]);
        if stdev > 0.0 {
            for _ in 0..NITER {
                let mut kk = 0usize;
                for i in 0..nvals {
                    if (f64::from(differences[i]) - mean).abs() < SIGMA_CLIP * stdev {
                        differences[kk] = differences[i];
                        kk += 1;
                    }
                }
                if kk == nvals {
                    break;
                }
                nvals = kk;
                (mean, stdev) = fn_mean_sigma_i32(&differences[..nvals]);
            }
        }
        Some(stdev)
    };
    let mut rows: Vec<f64> = if nx * ny < crate::parx::MIN_LEN {
        let mut differences = vec![0i32; nx];
        array.chunks_exact(nx).take(ny).filter_map(|rowpix| process_row(rowpix, &mut differences)).collect()
    } else {
        array[..nx * ny]
            .par_chunks_exact(nx)
            .map_init(|| vec![0i32; nx], |differences, rowpix| process_row(rowpix, differences))
            .collect::<Vec<_>>()
            .into_iter()
            .flatten()
            .collect()
    };
    let xnoise = match rows.len() {
        0 => 0.0,
        1 => rows[0],
        _ => quickmedian_f64(&mut rows),
    };
    INV_SQRT2_CFITSIO * xnoise
}

// ------------------------------------------------------------------------- GSL / the engine kernels

/// GSL `gsl_stats_float_absdev_m`: mean of `|x - m|`, accumulated in double.
pub fn absdev_m_f32(data: &[f32], m: f64) -> f64 {
    let mut sum = 0.0f64;
    for &v in data {
        sum += (f64::from(v) - m).abs();
    }
    sum / data.len() as f64
}

/// GSL `gsl_stats_ushort_absdev_m`.
pub fn absdev_m_u16(data: &[u16], m: f64) -> f64 {
    let mut sum = 0.0f64;
    for &v in data {
        sum += (f64::from(v) - m).abs();
    }
    sum / data.len() as f64
}

/// `stats_ushort_bwmv` with the engine's thread budget (see the module notes).
pub fn bwmv_u16_threads(data: &[u16], mad: f64, median: f64, threads: usize) -> f64 {
    let n = data.len();
    if mad.is_nan() || mad <= 0.0 {
        return 0.0;
    }
    let nthr = limit_threading(threads, 150_000, n);
    let (mut up, mut down) = (0.0f64, 0.0f64);
    for tid in 0..nthr {
        let (mut pu, mut pd) = (0.0f64, 0.0f64);
        for &v in &data[static_chunk(n, nthr, tid)] {
            let d = f64::from(v) - median;
            let yi = d / (9.0 * mad);
            let yi2 = yi * yi;
            let ai = if yi.abs() < 1.0 { 1.0 } else { 0.0 };
            let s = 1.0 - yi2;
            let s2 = s * s;
            pu += ai * (d * d) * (s2 * s2);
            pd += ai * s * (1.0 - 5.0 * yi2);
        }
        up += pu;
        down += pd;
    }
    if down != 0.0 { n as f64 * (up / (down * down)) } else { 0.0 }
}

/// `stats_float_minmax`: NaN skipped, the engine's `min`/`max` macros, first sample as the
/// starting value.
pub fn minmax_f32(data: &[f32]) -> (f32, f32) {
    let Some(&first) = data.first() else { return (0.0, 0.0) };
    let (mut mn, mut mx) = (first, first);
    for &x in data {
        if !x.is_nan() {
            mn = if mn < x { mn } else { x };
            mx = if mx > x { mx } else { x };
        }
    }
    (mn, mx)
}

/// [`minmax_f32`] and [`fn_mean_sigma_f32`] in one pass, each with its own order of operations.
fn minmax_mean_sigma_f32(data: &[f32]) -> ((f32, f32), (usize, f64, f64)) {
    let Some(&first) = data.first() else { return ((0.0, 0.0), fn_mean_sigma_f32(data)) };
    let (mut mn, mut mx) = (first, first);
    let (mut n, mut sum, mut sum2) = (0usize, 0.0f64, 0.0f64);
    for &x in data {
        if !x.is_nan() {
            mn = if mn < x { mn } else { x };
            mx = if mx > x { mx } else { x };
            if x != 0.0 {
                n += 1;
                let v = f64::from(x);
                sum += v;
                sum2 += v * v;
            }
        }
    }
    let ms = match n {
        0 => (0, 0.0, 0.0),
        1 => (1, sum, 0.0),
        _ => {
            let m = sum / n as f64;
            (n, m, (sum2 / n as f64 - m * m).sqrt())
        }
    };
    ((mn, mx), ms)
}

/// `stats_ushort_minmax`.
pub fn minmax_u16(data: &[u16]) -> (u16, u16) {
    let Some(&first) = data.first() else { return (0, 0) };
    let (mut mn, mut mx) = (first, first);
    for &x in data {
        mn = mn.min(x);
        mx = mx.max(x);
    }
    (mn, mx)
}

// ------------------------------------------------------------------------- sample selection

/// `select_area_float` / `select_area_ushort`: the rows of a selection out of a plane held in
/// the engine's memory order (`rx` x `ry`, row 0 at the bottom). `x`, `y` are the engine selection
/// coordinates: `y` counts from the top of the displayed image.
pub fn select_area<T: Copy>(plane: &[T], rx: usize, ry: usize, x: usize, y: usize, w: usize, h: usize) -> Vec<T> {
    let mut out = Vec::with_capacity(w * h);
    if y + h > ry || x + w > rx {
        return out;
    }
    let start = ry - y - h;
    for row in start..start + h {
        out.extend_from_slice(&plane[row * rx + x..row * rx + x + w]);
    }
    out
}

/// `extract_CFA_buffer_*` for a 2x2 Bayer matrix: the samples of filter `layer` (0 red,
/// 1 green, 2 blue) in memory order. `pattern` holds the filter of each cell in memory order
/// (row 0 then row 1), as `get_compiled_pattern` builds it.
pub fn extract_cfa<T: Copy>(plane: &[T], rx: usize, ry: usize, pattern: [u8; 4], layer: u8) -> Vec<T> {
    let mut out = Vec::with_capacity(rx * ry / 2 + 1);
    for y in 0..ry {
        let py = (y % 2) * 2;
        for x in 0..rx {
            if pattern[py + x % 2] == layer {
                out.push(plane[y * rx + x]);
            }
        }
    }
    out
}

/// `extract_CFA_buffer_area_*`: as [`extract_cfa`] inside a selection (the engine coordinates).
#[allow(clippy::too_many_arguments)]
pub fn extract_cfa_area<T: Copy>(
    plane: &[T],
    rx: usize,
    ry: usize,
    pattern: [u8; 4],
    layer: u8,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) -> Vec<T> {
    let mut out = Vec::with_capacity(w * h / 2 + 1);
    if y + h > ry || x + w > rx {
        return out;
    }
    let start_y = ry - y - h;
    let mut pattern_y = start_y % 2;
    for row in start_y..ry - y {
        let py = pattern_y * 2;
        for col in x..x + w {
            if pattern[py + col % 2] == layer {
                out.push(plane[row * rx + col]);
            }
        }
        pattern_y = (pattern_y + 1) % 2;
    }
    out
}

// ------------------------------------------------------------------------- statistics

fn nonnull_f32(data: &[f32], ngood: usize) -> Vec<f32> {
    let mut out: Vec<f32> = data.iter().copied().filter(|v| *v != 0.0 && !v.is_nan()).take(ngood).collect();
    out.resize(ngood, 0.0);
    out
}

fn nonnull_u16(data: &[u16], ngood: usize) -> Vec<u16> {
    let mut out: Vec<u16> = data.iter().copied().filter(|v| *v > 0).take(ngood).collect();
    out.resize(ngood, 0);
    out
}

/// `statistics_internal_float` on `data` (`nx` x `ny` samples: a plane, a selection, or a CFA
/// buffer with `ny = 1`). `cached` holds what the engine already knows (only missing fields are
/// computed); `depth` is the image (or sequence) `BITPIX` class. `None` when the engine returns
/// NULL (no samples, no non-null pixel, IKSS failure).
pub fn stats_float(
    data: &[f32],
    nx: usize,
    ny: usize,
    option: u32,
    cached: Option<ImStats>,
    depth: Depth,
    threads: usize,
) -> Option<ImStats> {
    let (mut st, range) = stats_first_pass(data, nx, ny, option, cached, depth)?;
    let data = &data[..nx * ny];
    let ngood = usize::try_from(st.ngoodpix).ok()?;
    // The samples are only read from here on: the image itself serves unless zeros and NaN have
    // to be left out.
    let good: std::borrow::Cow<'_, [f32]> = if wants_median(option) && st.total != st.ngoodpix {
        std::borrow::Cow::Owned(nonnull_f32(data, ngood))
    } else if wants_median(option) {
        std::borrow::Cow::Borrowed(data)
    } else {
        std::borrow::Cow::Borrowed(&data[..ngood.min(data.len())])
    };
    stats_robust(&mut st, &good, range, option, threads);
    if wants_ikss(&st, option) {
        let nv = st.norm_value;
        let (loc, scale) = robust::ikss_lite_from(&good, (st.median / nv) as f32, (st.mad / nv) as f32, threads)?;
        st.location = loc * nv;
        st.scale = scale * nv;
    }
    Some(st)
}

/// [`stats_float`] of samples no longer needed: they are reordered and overwritten in place
/// instead of being copied, with the same results.
pub fn stats_float_in_place(
    data: &mut [f32],
    nx: usize,
    ny: usize,
    option: u32,
    cached: Option<ImStats>,
    depth: Depth,
    threads: usize,
) -> Option<ImStats> {
    let (mut st, range) = stats_first_pass(data, nx, ny, option, cached, depth)?;
    let data = &mut data[..nx * ny];
    let ngood = usize::try_from(st.ngoodpix).ok()?.min(data.len());
    if wants_median(option) && st.total != st.ngoodpix {
        let mut k = 0usize;
        for i in 0..data.len() {
            let v = data[i];
            if v != 0.0 && !v.is_nan() && k < ngood {
                data[k] = v;
                k += 1;
            }
        }
        data[k..ngood].fill(0.0);
    }
    let good = if wants_median(option) && st.total == st.ngoodpix { data } else { &mut data[..ngood] };
    stats_robust(&mut st, good, range, option, threads);
    if wants_ikss(&st, option) {
        let nv = st.norm_value;
        let (loc, scale) = robust::ikss_lite_in_place(good, (st.median / nv) as f32, (st.mad / nv) as f32, threads)?;
        st.location = loc * nv;
        st.scale = scale * nv;
    }
    Some(st)
}

fn wants_ikss(st: &ImStats, option: u32) -> bool {
    option & STATS_IKSS != 0 && (is_null(st.location) || is_null(st.scale))
}

/// The statistics computed on the whole plane: extremes, mean, sigma and noise. `None` when
/// the engine returns NULL; the extremes are returned when they were computed here.
fn stats_first_pass(
    data: &[f32],
    nx: usize,
    ny: usize,
    option: u32,
    cached: Option<ImStats>,
    depth: Depth,
) -> Option<(ImStats, Option<(f32, f32)>)> {
    let mut st = cached.unwrap_or_default();
    let total = nx.checked_mul(ny)?;
    st.total = total as i64;
    if total == 0 || data.len() < total {
        return None;
    }
    let data = &data[..total];
    if is_null(st.norm_value) {
        st.norm_value = match depth {
            Depth::Float => 1.0,
            Depth::Byte => 255.0,
            Depth::Ushort => 65535.0,
        };
    }
    let nv = st.norm_value;
    let want_minmax = option & (STATS_MINMAX | STATS_BASIC) != 0 && (is_null(st.min) || is_null(st.max));
    let want_sigmean =
        option & (STATS_SIGMEAN | STATS_BASIC) != 0 && (st.ngoodpix <= 0 || is_null(st.mean) || is_null(st.sigma) || is_null(st.bgnoise));
    // The extremes and the sums share one pass over the samples when both are needed.
    let mut range: Option<(f32, f32)> = None;
    let mut sums: Option<(usize, f64, f64)> = None;
    if want_minmax && want_sigmean {
        let (mm, ms) = minmax_mean_sigma_f32(data);
        range = Some(mm);
        sums = Some(ms);
    } else if want_minmax {
        range = Some(minmax_f32(data));
    }
    if let Some((mn, mx)) = range {
        st.min = f64::from(mn) * nv;
        st.max = f64::from(mx) * nv;
    }
    if want_sigmean {
        let (ngood, mean, sigma) = sums.unwrap_or_else(|| fn_mean_sigma_f32(data));
        st.ngoodpix = ngood as i64;
        st.mean = mean * nv;
        st.sigma = sigma * nv;
        st.bgnoise = fn_noise1_f32(data, nx, ny) * nv;
    }
    if st.ngoodpix == 0 {
        return None;
    }
    Some((st, range))
}

/// The statistics computed on the non-null samples, before IKSS.
fn stats_robust(st: &mut ImStats, good: &[f32], range: Option<(f32, f32)>, option: u32, threads: usize) {
    let nv = st.norm_value;
    if wants_median(option) && is_null(st.median) {
        // Without zeros nor NaN the extremes found above are those the median histogram needs.
        st.median = match range {
            Some((mn, mx)) if st.total == st.ngoodpix => robust::histogram_median_f32_in(good, mn, mx),
            _ => robust::histogram_median_f32(good),
        } * nv;
    }
    if option & STATS_AVGDEV != 0 && is_null(st.avg_dev) {
        st.avg_dev = absdev_m_f32(good, st.median / nv) * nv;
    }
    if option & (STATS_MAD | STATS_BWMV | STATS_IKSS) != 0 && is_null(st.mad) {
        st.mad = robust::mad_f32(good, st.median / nv) * nv;
    }
    if option & STATS_BWMV != 0 && is_null(st.sqrtbwmv) {
        let bwmv = robust::bwmv_f32_threads(good, (st.mad / nv) as f32, (st.median / nv) as f32, threads);
        st.sqrtbwmv = bwmv.sqrt() * nv;
    }
}

/// `statistics_internal_ushort` on WORD samples (see [`stats_float`]). Values stay in ADU;
/// `depth` selects `normValue` (255 for 8-bit data, 65535 otherwise), used by IKSS only.
pub fn stats_ushort(
    data: &[u16],
    nx: usize,
    ny: usize,
    option: u32,
    cached: Option<ImStats>,
    depth: Depth,
    threads: usize,
) -> Option<ImStats> {
    let mut st = cached.unwrap_or_default();
    let total = nx.checked_mul(ny)?;
    st.total = total as i64;
    if total == 0 || data.len() < total {
        return None;
    }
    let data = &data[..total];
    if is_null(st.norm_value) {
        st.norm_value = if depth == Depth::Byte { 255.0 } else { 65535.0 };
    }
    if option & (STATS_MINMAX | STATS_BASIC) != 0 && (is_null(st.min) || is_null(st.max)) {
        let (mn, mx) = minmax_u16(data);
        st.min = f64::from(mn);
        st.max = f64::from(mx);
    }
    if option & (STATS_SIGMEAN | STATS_BASIC) != 0 && (st.ngoodpix <= 0 || is_null(st.mean) || is_null(st.sigma) || is_null(st.bgnoise)) {
        let (ngood, mean, sigma) = fn_mean_sigma_u16(data);
        st.ngoodpix = ngood as i64;
        st.mean = mean;
        st.sigma = sigma;
        st.bgnoise = fn_noise1_u16(data, nx, ny);
    }
    if st.ngoodpix == 0 {
        return None;
    }
    let compute_median = wants_median(option);
    let ngood = usize::try_from(st.ngoodpix).ok()?;
    let mut good: Vec<u16> = if compute_median && st.total != st.ngoodpix { nonnull_u16(data, ngood) } else { data.to_vec() };
    if !compute_median {
        good.truncate(ngood.min(good.len()));
    }
    if compute_median && is_null(st.median) {
        // `histogram_median` sorts fewer than 10 samples in place, like the C code.
        st.median = robust::histogram_median_u16(&mut good);
    }
    if option & STATS_AVGDEV != 0 && is_null(st.avg_dev) {
        st.avg_dev = absdev_m_u16(&good, st.median);
    }
    if option & (STATS_MAD | STATS_BWMV | STATS_IKSS) != 0 && is_null(st.mad) {
        st.mad = f64::from(robust::mad_u16(&good, st.median));
    }
    if option & STATS_BWMV != 0 && is_null(st.sqrtbwmv) {
        st.sqrtbwmv = bwmv_u16_threads(&good, st.mad, st.median, threads).sqrt();
    }
    if option & STATS_IKSS != 0 && (is_null(st.location) || is_null(st.scale)) {
        let norm = if depth == Depth::Byte { 255.0 } else { 65535.0 };
        let inv = (1.0f64 / norm) as f32;
        let mut newdata: Vec<f32> = good.iter().map(|&v| f32::from(v) * inv).collect();
        let med = (st.median as f32) * inv;
        let mad = (st.mad as f32) * inv;
        let (loc, scale) = robust::ikss_lite_threads(&mut newdata, med, mad, threads)?;
        st.location = loc * norm;
        st.scale = scale * norm;
    }
    Some(st)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn static_schedule_matches_gcc() {
        assert_eq!(static_chunk(5, 2, 0), 0..3);
        assert_eq!(static_chunk(5, 2, 1), 3..5);
        assert_eq!(static_chunk(6, 4, 0), 0..2);
        assert_eq!(static_chunk(6, 4, 1), 2..4);
        assert_eq!(static_chunk(6, 4, 2), 4..5);
        assert_eq!(static_chunk(6, 4, 3), 5..6);
        assert_eq!(limit_threading(2, 150_000, 299_999), 1);
        assert_eq!(limit_threading(2, 150_000, 300_000), 2);
        assert_eq!(limit_threading(8, 150_000, 10), 1);
    }

    #[test]
    fn glibc_merge_sort_sorts_and_keeps_nan_positions_deterministic() {
        let mut v = vec![3.0, 1.0, 2.0, 5.0, 4.0, 0.5];
        glibc_qsort_f64(&mut v);
        assert_eq!(v, vec![0.5, 1.0, 2.0, 3.0, 4.0, 5.0]);
        let mut w = vec![2.0, f64::NAN, 1.0];
        glibc_qsort_f64(&mut w);
        // n1 = 1: [2] | [NaN, 1] -> [NaN, 1] (NaN vs 1 compares equal, left wins) ->
        // merge [2] with [NaN, 1]: 2 vs NaN equal -> 2, then NaN, 1.
        assert_eq!(w[0], 2.0);
        assert!(w[1].is_nan());
        assert_eq!(w[2], 1.0);
    }

    #[test]
    fn quickmedian_double_even_case_uses_a_k_minus_1() {
        let mut a = vec![4.0, 1.0, 3.0, 2.0];
        assert_eq!(quickmedian_f64(&mut a), 2.5);
        let mut b: Vec<f64> = (0..11).map(|i| ((i * 7) % 11) as f64).collect();
        assert_eq!(quickmedian_f64(&mut b), 5.0);
    }

    #[test]
    fn noise_skips_zero_differences_and_short_rows() {
        // Constant rows: every difference is zero, so no row has two counted differences:
        // FnMeanSigma sees no data and the row sigma is 0.
        let flat = vec![0.5f32; 30];
        assert_eq!(fn_noise1_f32(&flat, 10, 3), 0.0);
        assert_eq!(fn_noise1_f32(&flat[..2], 2, 1), 0.0);
        let ramp: Vec<u16> = (0..40).map(|i| (100 + (i % 10) * 3 + (i / 10)) as u16).collect();
        let n = fn_noise1_u16(&ramp, 10, 4);
        // Every difference is -3: mean -3, sigma 0 (no clipping), noise 0.
        assert_eq!(n, 0.0);
    }

    #[test]
    fn stats_float_fills_only_missing_fields() {
        let data: Vec<f32> = (0..64).map(|i| 0.1 + (i % 7) as f32 * 0.01 + (i / 8) as f32 * 0.001).collect();
        let st = stats_float(&data, 8, 8, STATS_MAIN, None, Depth::Float, 1).unwrap();
        assert_eq!(st.total, 64);
        assert_eq!(st.ngoodpix, 64);
        assert!(st.min <= st.median && st.median <= st.max);
        assert!(st.avg_dev > 0.0 && st.mad > 0.0 && st.sqrtbwmv > 0.0);
        assert!(is_null(st.location));
        assert!(cache_satisfies(&st, STATS_MAIN));
        assert!(!cache_satisfies(&st, STATS_NORM));
        let mut cached = st;
        cached.mean = 42.0;
        let again = stats_float(&data, 8, 8, STATS_MAIN, Some(cached), Depth::Float, 1).unwrap();
        assert_eq!(again.mean, 42.0, "a cached field is kept");
        let norm = stats_float(&data, 8, 8, STATS_NORM, Some(st), Depth::Float, 1).unwrap();
        assert!(!is_null(norm.location) && !is_null(norm.scale));
    }

    #[test]
    fn stats_ushort_excludes_zeros_and_keeps_adu() {
        let mut data: Vec<u16> = (0..100).map(|i| 1000 + (i * 37 % 101) as u16).collect();
        data[3] = 0;
        let st = stats_ushort(&data, 10, 10, STATS_MAIN | STATS_IKSS, None, Depth::Ushort, 1).unwrap();
        assert_eq!(st.total, 100);
        assert_eq!(st.ngoodpix, 99);
        assert_eq!(st.min, 0.0, "min/max run on every sample");
        assert!(st.median > 1000.0 && st.location > 1000.0 && st.norm_value == 65535.0);
    }

    #[test]
    fn cfa_and_selection_extraction_follow_memory_order() {
        // 4x2 plane, memory order rows: [0 1 2 3] (bottom), [4 5 6 7] (top)
        let plane: Vec<u16> = (0..8).collect();
        // RGGB in memory order: row 0 = R G, row 1 = G B
        let p = [0u8, 1, 1, 2];
        assert_eq!(extract_cfa(&plane, 4, 2, p, 0), vec![0, 2]);
        assert_eq!(extract_cfa(&plane, 4, 2, p, 1), vec![1, 3, 4, 6]);
        assert_eq!(extract_cfa(&plane, 4, 2, p, 2), vec![5, 7]);
        // selection y counts from the top: y = 0, h = 1 is memory row 1
        assert_eq!(select_area(&plane, 4, 2, 1, 0, 2, 1), vec![5, 6]);
        assert_eq!(extract_cfa_area(&plane, 4, 2, p, 2, 0, 0, 4, 1), vec![5, 7]);
    }
}
