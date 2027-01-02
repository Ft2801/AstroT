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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
//
// The noise and mean estimators are the ones of CFITSIO (hosted at
// https://heasarc.gsfc.nasa.gov/fitsio/), Copyright (C) the United States
// Government as represented by the Administrator of NASA, under the licence of
// CFITSIO.
// -----------------------------------------------------------------------------

pub const USHRT_MAX_SINGLE: f32 = 65535.0;

/// the engine `INV_USHRT_MAX_SINGLE` (`.000015259022f`, not exactly 1/65535).
pub const INV_USHRT_MAX_SINGLE: f32 = 0.000_015_259_022;
/// the engine `INV_USHRT_MAX_DOUBLE`.
pub const INV_USHRT_MAX_DOUBLE: f64 = 0.000_015_259_022;
/// the engine `NULL_STATS`: marker of a statistic that was not computed.
pub const NULL_STATS: f64 = -999_999.0;

// ------------------------------------------------------------------------ rounding helpers

/// `round_to_WORD`: add 0.5, clamp to `[0, 65535]`, truncate.
#[inline]
pub fn round_to_word(x: f64) -> u16 {
    // NaN stays NaN through clamp and converts to 0, like the C cast in practice.
    (x + 0.5).clamp(0.0, 65535.0) as u16
}

/// `roundf_to_WORD`: the same in single precision.
#[inline]
pub fn roundf_to_word(f: f32) -> u16 {
    (f + 0.5).clamp(0.0, 65535.0) as u16
}

/// A 16-bit sample stored as `adu / 65535` (how AstroT holds images the engine keeps as USHORT)
/// back to its integer value: `float_to_ushort_range`, that is `roundf_to_WORD(f * 65535)` in
/// single precision. The product has to be taken in `f32`: `0.9f32 * 65535.0f` rounds to
/// 58981.5 and gives the word 58982, while the same product in double precision is
/// 58981.4999... and would give 58981, one word away from the reference.
#[inline]
pub fn word_of(v: f32) -> u16 {
    roundf_to_word(v * 65535.0)
}

/// `truncate_to_WORD`.
#[inline]
pub fn truncate_to_word(x: i64) -> u16 {
    x.clamp(0, 65535) as u16
}

/// `round_to_int` (branchless C version, saturating).
#[inline]
pub fn round_to_int(x: f64) -> i32 {
    let mut x = x;
    if x > f64::from(i32::MAX) - 0.5 {
        x = f64::from(i32::MAX) - 0.5;
    }
    if x < f64::from(i32::MIN) + 0.5 {
        x = f64::from(i32::MIN) + 0.5;
    }
    let offset = if x >= 0.0 { 0.5 } else { -0.5 };
    (x + offset) as i32
}

/// `double_ushort_to_float_range`: `(float)d * INV_USHRT_MAX_SINGLE`.
#[inline]
pub fn double_ushort_to_float_range(d: f64) -> f32 {
    (d as f32) * INV_USHRT_MAX_SINGLE
}

/// `set_float_in_interval`.
#[inline]
pub fn set_float_in_interval(v: f32, lo: f32, hi: f32) -> f32 {
    let v = if v < lo { lo } else { v };
    if v > hi { hi } else { v }
}

// ------------------------------------------------------------------------ sorting networks

macro_rules! sw {
    ($a:ident, $i:expr, $j:expr) => {
        if $a[$i] > $a[$j] {
            $a.swap($i, $j);
        }
    };
}

/// Apply the engine's optimal sorting network for `n` in `2..=9` (no-op otherwise).
#[inline]
pub(crate) fn sortnet<T: PartialOrd + Copy>(a: &mut [T]) {
    match a.len() {
        2 => {
            sw!(a, 0, 1);
        }
        3 => {
            sw!(a, 0, 1);
            sw!(a, 1, 2);
            sw!(a, 0, 1);
        }
        4 => {
            sw!(a, 0, 1);
            sw!(a, 2, 3);
            sw!(a, 0, 2);
            sw!(a, 1, 3);
            sw!(a, 1, 2);
        }
        5 => {
            sw!(a, 0, 1);
            sw!(a, 2, 3);
            sw!(a, 1, 3);
            sw!(a, 2, 4);
            sw!(a, 0, 2);
            sw!(a, 1, 4);
            sw!(a, 1, 2);
            sw!(a, 3, 4);
            sw!(a, 2, 3);
        }
        6 => {
            sw!(a, 0, 1);
            sw!(a, 2, 3);
            sw!(a, 4, 5);
            sw!(a, 0, 2);
            sw!(a, 3, 5);
            sw!(a, 1, 4);
            sw!(a, 0, 1);
            sw!(a, 2, 3);
            sw!(a, 4, 5);
            sw!(a, 1, 2);
            sw!(a, 3, 4);
            sw!(a, 2, 3);
        }
        7 => {
            sw!(a, 1, 2);
            sw!(a, 3, 4);
            sw!(a, 5, 6);
            sw!(a, 0, 2);
            sw!(a, 4, 6);
            sw!(a, 3, 5);
            sw!(a, 2, 6);
            sw!(a, 1, 5);
            sw!(a, 0, 4);
            sw!(a, 2, 5);
            sw!(a, 0, 3);
            sw!(a, 2, 4);
            sw!(a, 1, 3);
            sw!(a, 0, 1);
            sw!(a, 2, 3);
            sw!(a, 4, 5);
        }
        8 => {
            sw!(a, 0, 1);
            sw!(a, 2, 3);
            sw!(a, 4, 5);
            sw!(a, 6, 7);
            sw!(a, 0, 2);
            sw!(a, 1, 3);
            sw!(a, 4, 6);
            sw!(a, 5, 7);
            sw!(a, 1, 2);
            sw!(a, 5, 6);
            sw!(a, 0, 4);
            sw!(a, 1, 5);
            sw!(a, 2, 6);
            sw!(a, 3, 7);
            sw!(a, 2, 4);
            sw!(a, 3, 5);
            sw!(a, 1, 2);
            sw!(a, 3, 4);
            sw!(a, 5, 6);
        }
        9 => {
            sw!(a, 1, 8);
            sw!(a, 2, 7);
            sw!(a, 3, 6);
            sw!(a, 4, 5);
            sw!(a, 1, 4);
            sw!(a, 5, 8);
            sw!(a, 0, 2);
            sw!(a, 6, 7);
            sw!(a, 2, 6);
            sw!(a, 7, 8);
            sw!(a, 0, 3);
            sw!(a, 4, 5);
            sw!(a, 0, 1);
            sw!(a, 3, 5);
            sw!(a, 6, 7);
            sw!(a, 2, 4);
            sw!(a, 1, 3);
            sw!(a, 5, 7);
            sw!(a, 4, 6);
            sw!(a, 1, 2);
            sw!(a, 3, 4);
            sw!(a, 5, 6);
            sw!(a, 7, 8);
            sw!(a, 2, 3);
            sw!(a, 4, 5);
        }
        _ => {}
    }
}

/// `sortnet_median_float`: sorts `a` (n in 1..=9) in place; the even case averages in
/// single precision before widening (`(a[k-1] + a[k]) / 2.0` with float operands).
#[inline]
pub fn sortnet_median_f32(a: &mut [f32]) -> f64 {
    let n = a.len();
    match n {
        0 | 10.. => 0.0,
        1 => f64::from(a[0]),
        _ => {
            sortnet(a);
            let k = n / 2;
            if n.is_multiple_of(2) { f64::from(a[k - 1] + a[k]) / 2.0 } else { f64::from(a[k]) }
        }
    }
}

/// `sortnet_median` for WORD data.
#[inline]
pub fn sortnet_median_u16(a: &mut [u16]) -> f64 {
    let n = a.len();
    match n {
        0 | 10.. => 0.0,
        1 => f64::from(a[0]),
        _ => {
            sortnet(a);
            let k = n / 2;
            if n.is_multiple_of(2) { f64::from(u32::from(a[k - 1]) + u32::from(a[k])) / 2.0 } else { f64::from(a[k]) }
        }
    }
}

/// Hoare quickselect shared by `quickmedian_float` and `quickmedian`; leaves `a` partially
/// ordered exactly like the C code and returns `k = n / 2`.
///
/// Every pass of that code places a single sample among equal ones, so a plane that is mostly black
/// or saturated would take a pass per pixel: once it has read the samples [`PASSES`] times over, the
/// rest is found by [`select_among_equals`], with the same middle samples.
#[inline]
pub(crate) fn quickselect<T: PartialOrd + Copy>(a: &mut [T]) -> usize {
    let n = a.len();
    let k = n / 2;
    let (mut left, mut right) = (0usize, n - 1);
    let mut left_to_read = n.saturating_mul(PASSES);
    while left < right {
        if left_to_read < right - left {
            select_among_equals(a, left, right, k);
            break;
        }
        left_to_read -= right - left;
        let mut pindex = (left + right) / 2;
        let pivot = a[pindex];
        a.swap(pindex, right);
        pindex = left;
        for i in left..right {
            if a[i] < pivot {
                a.swap(pindex, i);
                pindex += 1;
            }
        }
        a[right] = a[pindex];
        a[pindex] = pivot;
        if pindex < k {
            left = pindex + 1;
        } else {
            right = pindex;
        }
    }
    k
}

/// The times [`quickselect`] reads its samples before it takes them for mostly equal: about four are
/// enough when they are not.
const PASSES: usize = 32;

/// `a[k]` and `a[k - 1]` put in their place, the samples outside `left..=right` being already in
/// theirs: each pass sets aside all the samples equal to the one it compares with.
#[cold]
fn select_among_equals<T: PartialOrd + Copy>(a: &mut [T], mut left: usize, mut right: usize, k: usize) {
    while left < right {
        let pivot = a[left.midpoint(right)];
        // [left, below) comes before the pivot, [below, i) is equal to it, (above, right] after it
        let (mut below, mut i, mut above) = (left, left, right + 1);
        while i < above {
            if a[i] < pivot {
                a.swap(below, i);
                below += 1;
                i += 1;
            } else if a[i] > pivot {
                above -= 1;
                a.swap(i, above);
            } else {
                i += 1;
            }
        }
        if k < below {
            right = below - 1;
        } else if k >= above {
            left = above;
        } else {
            if k == below && below > left {
                let last = (left..below).fold(left, |m, i| if a[i] > a[m] { i } else { m });
                a.swap(last, k - 1);
            }
            return;
        }
    }
}

/// `quickmedian_float`: sortnet below 9 samples, otherwise quickselect; the even case averages
/// `a[k - 1]` and `a[k]` in double precision straight after the partial quickselect, as the
/// reference does. The partition only places `a[k]`: `a[k - 1]` is whatever sample of the lower
/// half the partition path left there, and the result must be that very value.
#[inline]
pub fn quickmedian_f32(a: &mut [f32]) -> f64 {
    let n = a.len();
    if n < 9 {
        return sortnet_median_f32(a);
    }
    let k = quickselect(a);
    if n.is_multiple_of(2) { (f64::from(a[k - 1]) + f64::from(a[k])) / 2.0 } else { f64::from(a[k]) }
}

/// `quickmedian_double`: sortnet below 9 samples, otherwise quickselect; the even case
/// averages the two middle order statistics in double precision.
#[inline]
pub fn quickmedian_f64(a: &mut [f64]) -> f64 {
    let n = a.len();
    if n < 9 {
        return sortnet_median_f64(a);
    }
    let k = quickselect(a);
    if n.is_multiple_of(2) { (a[k - 1] + a[k]) / 2.0 } else { a[k] }
}

/// `stats_trmean_from_sorted_data` (`src/algos/statistics_float.c`): the mean of the
/// samples between the two trimmed ends, `trim` of them on each side, or the median when the
/// trimming takes half of them or more. The data must be sorted, and the mean is the running
/// one of the engine, in single precision.
pub fn trmean_from_sorted_data_f32(trim: f32, sorted: &[f32]) -> f32 {
    let n = sorted.len();
    if n == 0 {
        return 0.0;
    }
    if trim >= 0.5 {
        let k = n / 2;
        return if n.is_multiple_of(2) { (sorted[k - 1] + sorted[k]) / 2.0 } else { sorted[k] };
    }
    let ilow = (trim * n as f32).floor() as usize;
    let ihigh = n - ilow - 1;
    let mut mean = 0f32;
    let mut k = 0f32;
    for value in sorted.iter().take(ihigh + 1).skip(ilow) {
        let delta = *value - mean;
        k += 1.0;
        mean += delta / k;
    }
    mean
}

/// `sortnet_median_double`: the sorting network of the engine, for the small neighbourhoods.
#[inline]
pub fn sortnet_median_f64(a: &mut [f64]) -> f64 {
    let n = a.len();
    match n {
        0 | 10.. => 0.0,
        1 => a[0],
        _ => {
            sortnet(a);
            let k = n / 2;
            if n.is_multiple_of(2) { (a[k - 1] + a[k]) / 2.0 } else { a[k] }
        }
    }
}

/// `quickmedian` for WORD data.
#[inline]
pub fn quickmedian_u16(a: &mut [u16]) -> f64 {
    let n = a.len();
    if n < 9 {
        return sortnet_median_u16(a);
    }
    let k = quickselect(a);
    if n.is_multiple_of(2) { (f64::from(a[k - 1]) + f64::from(a[k])) / 2.0 } else { f64::from(a[k]) }
}

#[inline]
fn insertion_sort<T: PartialOrd + Copy>(a: &mut [T]) {
    for i in 1..a.len() {
        let val = a[i];
        let mut j = i;
        while j > 0 && a[j - 1] > val {
            a[j] = a[j - 1];
            j -= 1;
        }
        a[j] = val;
    }
}

/// `quicksort_f` / `quicksort_s`: insertion sort up to 32 elements, otherwise the
/// two-pointer partition around `a[n/2]` with the same recursion bounds as the C code.
#[inline]
pub fn quicksort<T: PartialOrd + Copy>(a: &mut [T]) {
    let n = a.len();
    if n <= 32 {
        insertion_sort(a);
        return;
    }
    let pivot = a[n / 2];
    // left/right are indices; right may become -1 conceptually, kept as isize.
    let mut left: isize = 0;
    let mut right: isize = n as isize - 1;
    while left <= right {
        if a[left as usize] < pivot {
            left += 1;
            continue;
        }
        if a[right as usize] > pivot {
            right -= 1;
            continue;
        }
        a.swap(left as usize, right as usize);
        left += 1;
        right -= 1;
    }
    let (lo, hi) = a.split_at_mut(left as usize);
    let lo_len = (right + 1).max(0) as usize;
    quicksort(&mut lo[..lo_len]);
    quicksort(hi);
}

/// GSL `gsl_stats_float_median_from_sorted_data`: the even case adds the two floats in
/// single precision, then divides by `2.0` in double.
#[inline]
pub fn gsl_median_from_sorted_f32(sorted: &[f32]) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return 0.0;
    }
    let (lhs, rhs) = ((n - 1) / 2, n / 2);
    if lhs == rhs { f64::from(sorted[lhs]) } else { f64::from(sorted[lhs] + sorted[rhs]) / 2.0 }
}

/// GSL `gsl_stats_ushort_median_from_sorted_data` (integer promotion, exact).
#[inline]
pub fn gsl_median_from_sorted_u16(sorted: &[u16]) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return 0.0;
    }
    let (lhs, rhs) = ((n - 1) / 2, n / 2);
    if lhs == rhs { f64::from(sorted[lhs]) } else { f64::from(u32::from(sorted[lhs]) + u32::from(sorted[rhs])) / 2.0 }
}

// ------------------------------------------------------------------------ dispersion

/// `stats_float_sd`: sample standard deviation (N-1) with the mean accumulated in
/// double and rounded to float, squared deviations computed in float and summed in double.
/// Returns `(sd, mean)`.
#[inline]
pub fn sd_f32(data: &[f32]) -> (f32, f32) {
    let n = data.len();
    let mut acc = 0.0f64;
    for &v in data {
        acc += f64::from(v);
    }
    let mean = (acc / n as f64) as f32;
    acc = 0.0;
    for &v in data {
        let d = v - mean;
        acc += f64::from(d * d);
    }
    (((acc / (n as f64 - 1.0)) as f32).sqrt(), mean)
}

/// `stats_ushort_sd_32` / `_64` (integer sum; identical results below 65536 frames).
#[inline]
pub fn sd_u16(data: &[u16]) -> f32 {
    let n = data.len();
    let intsum: u64 = data.iter().map(|&v| u64::from(v)).sum();
    let mean = (intsum as f64 / n as f64) as f32;
    let mut acc = 0.0f64;
    for &v in data {
        let p = f32::from(v);
        let d = p - mean;
        acc += f64::from(d * d);
    }
    ((acc / (n as f64 - 1.0)) as f32).sqrt()
}

/// The static `stats_ushort_sd` of `median_and_mean.c` (used by the GESDT Grubbs
/// statistic): double-accumulated mean rounded to float, deviations computed in float.
/// Returns `(sd, mean)`.
#[inline]
pub fn sd_u16_with_mean(data: &[u16]) -> (f32, f32) {
    let n = data.len();
    let mut acc = 0.0f64;
    for &v in data {
        acc += f64::from(v);
    }
    let mean = (acc / n as f64) as f32;
    acc = 0.0;
    for &v in data {
        let d = f32::from(v) - mean;
        acc += f64::from(d * d);
    }
    (((acc / (n as f64 - 1.0)) as f32).sqrt(), mean)
}

/// RawTherapee `findMinMaxPercentile` as compiled in the engine: histogram of
/// `min(65536, n)` bins over `[min, max]`, interpolated percentile. Returns `(min_out, max_out)`.
pub fn find_min_max_percentile(data: &[f32], min_prct: f32, max_prct: f32) -> Option<(f32, f32)> {
    let size = data.len();
    if size == 0 {
        return None;
    }
    // The extremes start on the first number: a NaN in front would stay the minimum and the
    // maximum (every comparison with it is false) and the range would be NaN.
    let first = data.iter().position(|v| !v.is_nan())?;
    if size >= ON_EVERY_CORE {
        let start = (data[first], data[first]);
        let wider = |(lo, hi): (f32, f32), (a, b): (f32, f32)| (if a < lo { a } else { lo }, if hi < b { b } else { hi });
        let ends = astrot_par::blocks(data, |_, part| part.iter().fold(start, |ends, v| wider(ends, (*v, *v))));
        let (min_val, max_val) = ends.into_iter().fold(start, wider);
        let histo_size = size.min(65536);
        if (max_val - min_val).abs() == 0.0 {
            return Some((min_val, min_val));
        }
        let scale = (histo_size - 1) as f32 / (max_val - min_val);
        let histo = astrot_par::histogram(data, histo_size, |v| Some((scale * (*v - min_val)) as u16 as usize));
        return Some(percentile_of_counts(&histo, size, min_val, max_val, min_prct, max_prct));
    }
    let (min_val, max_val) = if size >= 256 {
        astrot_par::simd(|| {
            let mut min_val = data[first];
            let mut max_val = data[first];
            for &v in &data[first + 1..] {
                min_val = if v < min_val { v } else { min_val };
                max_val = if max_val < v { v } else { max_val };
            }
            (min_val, max_val)
        })
    } else {
        let mut min_val = data[first];
        let mut max_val = data[first];
        for &v in &data[first + 1..] {
            min_val = if v < min_val { v } else { min_val };
            max_val = if max_val < v { v } else { max_val };
        }
        (min_val, max_val)
    };
    Some(percentile_in_range(data.iter().copied(), size, min_val, max_val, min_prct, max_prct))
}

/// The histogram stage of [`find_min_max_percentile`] on `size` values whose extremes are
/// already known; `values` yields them in the order of the data.
fn percentile_in_range(
    values: impl Iterator<Item = f32>,
    size: usize,
    min_val: f32,
    max_val: f32,
    min_prct: f32,
    max_prct: f32,
) -> (f32, f32) {
    if (max_val - min_val).abs() == 0.0 {
        return (min_val, min_val);
    }
    let histo_size = size.min(65536);
    let scale = (histo_size - 1) as f32 / (max_val - min_val);
    // The few samples of a pixel of a stack are counted without asking for memory.
    const FEW: usize = 64;
    let mut few = [0u64; FEW];
    let mut many = Vec::new();
    let histo = if histo_size <= FEW {
        &mut few[..histo_size]
    } else {
        many.resize(histo_size, 0u64);
        &mut many[..]
    };
    for v in values {
        // static_cast<uint16_t>(float): truncation toward zero, values are in [0, histo_size - 1].
        let idx = (scale * (v - min_val)) as u16 as usize;
        if let Some(h) = histo.get_mut(idx) {
            *h += 1;
        }
    }
    percentile_of_counts(histo, size, min_val, max_val, min_prct, max_prct)
}

/// The percentiles of [`percentile_in_range`] read off its histogram.
fn percentile_of_counts(histo: &[u64], size: usize, min_val: f32, max_val: f32, min_prct: f32, max_prct: f32) -> (f32, f32) {
    // an infinite sample leaves no scale to read
    if !(max_val - min_val).is_finite() {
        return (min_val, max_val);
    }
    let histo_size = histo.len();
    let scale = (histo_size - 1) as f32 / (max_val - min_val);
    let mut k = 0usize;
    let mut count = 0usize;
    let interp = |k: usize, count: usize, thresh: f32, histo: &[u64]| -> f32 {
        if k > 0 {
            let count_ = count - histo[k - 1] as usize;
            let c0 = count as f32 - thresh;
            let c1 = thresh - count_ as f32;
            (c1 * k as f32 + c0 * (k - 1) as f32) / (c0 + c1)
        } else {
            k as f32
        }
    };
    let threshmin = min_prct * size as f32;
    while (count as f32) < threshmin && k < histo_size {
        count += histo[k] as usize;
        k += 1;
    }
    let mut min_out = interp(k, count, threshmin, histo);
    min_out /= scale;
    min_out += min_val;
    min_out = min_out.clamp(min_val, max_val);
    if max_prct == min_prct {
        return (min_out, min_out);
    }
    let threshmax = max_prct * size as f32;
    while (count as f32) < threshmax && k < histo_size {
        count += histo[k] as usize;
        k += 1;
    }
    let mut max_out = interp(k, count, threshmax, histo);
    max_out /= scale;
    max_out += min_val;
    max_out = max_out.clamp(min_val, max_val);
    (min_out, max_out)
}

/// [`percentile_in_range`] on every core, over the samples `map` keeps: the extremes and the
/// counts of the histogram do not depend on the order the samples are visited in, so the result
/// is the same to the bit.
fn median_par(data: &[f32], map: &(impl Fn(f32) -> Option<f32> + Sync)) -> Option<f32> {
    use rayon::prelude::*;
    const CHUNK: usize = 1 << 16;
    let pick = |a: Option<(f32, f32, usize)>, b: Option<(f32, f32, usize)>| match (a, b) {
        (Some(a), Some(b)) => Some((if b.0 < a.0 { b.0 } else { a.0 }, if a.1 < b.1 { b.1 } else { a.1 }, a.2 + b.2)),
        (a, None) => a,
        (None, b) => b,
    };
    let (min_val, max_val, size) = data
        .par_chunks(CHUNK)
        .map(|chunk| {
            let mut out: Option<(f32, f32, usize)> = None;
            for v in chunk.iter().filter_map(|v| map(*v)) {
                out = Some(match out {
                    None => (v, v, 1),
                    Some((lo, hi, n)) => (if v < lo { v } else { lo }, if hi < v { v } else { hi }, n + 1),
                });
            }
            out
        })
        .reduce(|| None, pick)?;
    if (max_val - min_val).abs() == 0.0 {
        return Some(min_val);
    }
    let histo_size = size.min(65536);
    let scale = (histo_size - 1) as f32 / (max_val - min_val);
    let histo = data
        .par_chunks(CHUNK)
        .fold(
            || vec![0u64; histo_size],
            |mut h, chunk| {
                for v in chunk.iter().filter_map(|v| map(*v)) {
                    let idx = (scale * (v - min_val)) as u16 as usize;
                    if let Some(slot) = h.get_mut(idx) {
                        *slot += 1;
                    }
                }
                h
            },
        )
        .reduce(
            || vec![0u64; histo_size],
            |mut a, b| {
                for (x, y) in a.iter_mut().zip(b) {
                    *x += y;
                }
                a
            },
        );
    Some(percentile_of_counts(&histo, size, min_val, max_val, 0.5, 0.5).1)
}

/// From this many samples the medians by histogram are counted on every core.
const ON_EVERY_CORE: usize = 1 << 20;

/// Whether [`median_par`] gives the number of the serial count: a NaN has a place in that one.
fn counts_on_every_core(data: &[f32]) -> bool {
    use rayon::prelude::*;
    data.len() >= ON_EVERY_CORE && !data.par_chunks(1 << 16).any(|chunk| chunk.iter().fold(false, |any, v| any | v.is_nan()))
}

/// [`histogram_median_f32`] and [`mad_f32`] of the samples of `data` that `keep` accepts (NaN
/// never), on every core and without a copy of them: the same numbers, for the large frames the
/// viewer stretches as they open.
pub fn median_mad_f32_par(data: &[f32], keep: impl Fn(f32) -> bool + Sync) -> Option<(f64, f64)> {
    let kept = |v: f32| (!v.is_nan() && keep(v)).then_some(v);
    let median = median_par(data, &kept)?;
    let mad = median_par(data, &|v: f32| kept(v).map(|v| (v - median).abs()))?;
    Some((f64::from(median), f64::from(mad)))
}

/// [`histogram_median_f32`] of samples whose extremes are already known.
pub fn histogram_median_f32_in(data: &[f32], min_val: f32, max_val: f32) -> f64 {
    if data.is_empty() {
        return 0.0;
    }
    f64::from(percentile_in_range(data.iter().copied(), data.len(), min_val, max_val, 0.5, 0.5).1)
}

/// `histogram_median_float`: the histogram-interpolated median (not an order statistic).
pub fn histogram_median_f32(data: &[f32]) -> f64 {
    if counts_on_every_core(data) {
        return median_par(data, &Some).map_or(0.0, f64::from);
    }
    find_min_max_percentile(data, 0.5, 0.5).map(|(_, m)| f64::from(m)).unwrap_or(0.0)
}

/// `histogram_median` for WORD data: exact integer histogram median (sortnet below 10).
pub fn histogram_median_u16(a: &mut [u16]) -> f64 {
    let n = a.len();
    if n < 10 {
        return sortnet_median_u16(a);
    }
    if n >= ON_EVERY_CORE {
        return median_of_word_counts(&word_counts(a, |v| v), n);
    }
    let mut h = vec![0u32; 65536];
    for &v in a.iter() {
        h[usize::from(v)] += 1;
    }
    let k = (n / 2) as u64;
    let (mut i, mut j, mut sum) = (0usize, 0usize, 0u64);
    if n.is_multiple_of(2) {
        while sum < k && j < 65536 {
            sum += u64::from(h[j]);
            j += 1;
        }
        i = j;
    }
    while sum <= k && i < 65536 {
        sum += u64::from(h[i]);
        i += 1;
    }
    if n.is_multiple_of(2) { (i as f64 + j as f64 - 2.0) / 2.0 } else { i as f64 - 1.0 }
}

/// `stats_float_mad` of the reference: histogram median of `|x - (float)m|`.
#[inline]
pub fn mad_f32(data: &[f32], m: f64) -> f64 {
    // The deviations are computed twice (their extremes, then their histogram) instead of being
    // stored: the same values in the same order, without a second buffer of the image size.
    let median = m as f32;
    let dev = |v: f32| (v - median).abs();
    if data.len() >= ON_EVERY_CORE && !median.is_nan() && counts_on_every_core(data) {
        return median_par(data, &|v| Some(dev(v))).map_or(0.0, f64::from);
    }
    let Some(&first) = data.first() else { return 0.0 };
    let (min_val, max_val) = if data.len() >= 256 {
        astrot_par::simd(|| {
            let (mut min_val, mut max_val) = (dev(first), dev(first));
            for &v in &data[1..] {
                let d = dev(v);
                min_val = if d < min_val { d } else { min_val };
                max_val = if max_val < d { d } else { max_val };
            }
            (min_val, max_val)
        })
    } else {
        let (mut min_val, mut max_val) = (dev(first), dev(first));
        for &v in &data[1..] {
            let d = dev(v);
            min_val = if d < min_val { d } else { min_val };
            max_val = if max_val < d { d } else { max_val };
        }
        (min_val, max_val)
    };
    f64::from(percentile_in_range(data.iter().map(|&v| dev(v)), data.len(), min_val, max_val, 0.5, 0.5).1)
}

/// The counts of the 65536 levels of `data`, on every core.
fn word_counts(data: &[u16], level: impl Fn(u16) -> u16 + Sync) -> Vec<u64> {
    use rayon::prelude::*;
    data.par_chunks(1 << 16)
        .fold(
            || vec![0u64; 65536],
            |mut h, chunk| {
                for &v in chunk {
                    h[usize::from(level(v))] += 1;
                }
                h
            },
        )
        .reduce(
            || vec![0u64; 65536],
            |mut a, b| {
                for (x, y) in a.iter_mut().zip(b) {
                    *x += y;
                }
                a
            },
        )
}

/// The median of [`histogram_median_u16`] read off the counts of the levels.
fn median_of_word_counts(h: &[u64], n: usize) -> f64 {
    let k = (n / 2) as u64;
    let (mut i, mut j, mut sum) = (0usize, 0usize, 0u64);
    if n.is_multiple_of(2) {
        while sum < k && j < 65536 {
            sum += h[j];
            j += 1;
        }
        i = j;
    }
    while sum <= k && i < 65536 {
        sum += h[i];
        i += 1;
    }
    if n.is_multiple_of(2) { (i as f64 + j as f64 - 2.0) / 2.0 } else { i as f64 - 1.0 }
}

/// [`histogram_median_u16`] and [`mad_u16`] on every core, the same numbers.
pub fn median_mad_u16_par(data: &[u16]) -> Option<(f64, f32)> {
    let n = data.len();
    if n == 0 {
        return None;
    }
    if n < 10 {
        let median = histogram_median_u16(&mut data.to_vec());
        return Some((median, mad_u16(data, median)));
    }
    let median = median_of_word_counts(&word_counts(data, |v| v), n);
    let centre = round_to_int(median);
    let mad = median_of_word_counts(&word_counts(data, |v| (i32::from(v) - centre).unsigned_abs() as u16), n);
    Some((median, mad as f32))
}

/// `stats_ushort_mad`: integer deviations from `round_to_int(m)`, exact histogram median.
#[inline]
pub fn mad_u16(data: &[u16], m: f64) -> f32 {
    let median = round_to_int(m);
    if data.len() >= ON_EVERY_CORE {
        return median_of_word_counts(&word_counts(data, |v| (i32::from(v) - median).unsigned_abs() as u16), data.len()) as f32;
    }
    let mut tmp: Vec<u16> = data.iter().map(|&v| (i32::from(v) - median).unsigned_abs() as u16).collect();
    histogram_median_u16(&mut tmp) as f32
}

/// `stats_float_bwmv`: the loop is divided in [`crate::imstats::shares`] and the partial sums of
/// `up` and `down` are combined in their order.
pub fn bwmv_f32(data: &[f32], mad: f32, median: f32) -> f64 {
    let n = data.len();
    if mad.is_nan() || mad <= 0.0 {
        return 0.0;
    }
    let factor = 1.0f32 / (9.0f32 * mad);
    let nthr = crate::imstats::shares(n);
    let chunk_sums = |tid: usize| -> (f64, f64) {
        astrot_par::simd(|| {
            let (mut pu, mut pd) = (0.0f64, 0.0f64);
            for &v in &data[crate::imstats::static_chunk(n, nthr, tid)] {
                let i_med = v - median;
                let yi = i_med * factor;
                let yi2 = if yi.abs() < 1.0 { yi * yi } else { 1.0 };
                let one = 1.0 - yi2;
                let t = i_med * (one * one);
                pu += f64::from(t * t);
                pd += f64::from(one * (1.0 - 5.0 * yi2));
            }
            (pu, pd)
        })
    };
    let (mut up, mut down) = (0.0f64, 0.0f64);
    if nthr <= 1 {
        let (pu, pd) = chunk_sums(0);
        up += pu;
        down += pd;
    } else {
        use rayon::prelude::*;
        let partials: Vec<(f64, f64)> = (0..nthr).into_par_iter().map(chunk_sums).collect();
        for (pu, pd) in partials {
            up += pu;
            down += pd;
        }
    }
    if down != 0.0 { n as f64 * (up / (down * down)) } else { 0.0 }
}

/// `IKSSlite`: keeps samples within `median ± 6 mad` (compacting `data` in place like the C
/// code), then returns `(location, scale)` = (histogram median, 0.991 sqrt(bwmv)).
/// `None` when nothing is kept or the MAD is null.
pub fn ikss_lite(data: &mut [f32], median: f32, mad: f32) -> Option<(f64, f64)> {
    let xlow = (f64::from(median) - 6.0 * f64::from(mad)) as f32;
    let xhigh = (f64::from(median) + 6.0 * f64::from(mad)) as f32;
    let kept = astrot_par::retain(data, |v| v >= xlow && v <= xhigh);
    if kept == 0 {
        return None;
    }
    let kept_data = &data[..kept];
    let location = histogram_median_f32(kept_data);
    // The C code stores the MAD in the `float mad` parameter before testing and using it.
    let mad2 = mad_f32(kept_data, location) as f32;
    if mad2 == 0.0 {
        return None;
    }
    let scale = bwmv_f32(kept_data, mad2, location as f32).sqrt() * 0.991;
    Some((location, scale))
}

/// `IKSSlite` as its callers see it when they ignore its result: the values start at
/// (`location`, `scale`) = (0, 1), the location is written before the MAD is tested, and the scale
/// only after. The second value says that the MAD was null.
pub fn ikss_lite_outcome(data: &mut [f32], median: f32, mad: f32) -> ((f64, f64), bool) {
    let xlow = (f64::from(median) - 6.0 * f64::from(mad)) as f32;
    let xhigh = (f64::from(median) + 6.0 * f64::from(mad)) as f32;
    let kept = astrot_par::retain(data, |v| v >= xlow && v <= xhigh);
    if kept == 0 {
        return ((0.0, 1.0), false);
    }
    let kept_data = &data[..kept];
    let location = histogram_median_f32(kept_data);
    let mad2 = mad_f32(kept_data, location) as f32;
    if mad2 == 0.0 {
        return ((location, 1.0), true);
    }
    ((location, bwmv_f32(kept_data, mad2, location as f32).sqrt() * 0.991), false)
}

/// [`ikss_lite`] on a copy of `data` made while filtering it: the kept samples are
/// gathered in one pass, their extremes found on the way.
pub fn ikss_lite_from(data: &[f32], median: f32, mad: f32) -> Option<(f64, f64)> {
    ikss_lite_in_place(&mut data.to_vec(), median, mad)
}

/// [`ikss_lite_from`] of samples no longer needed: the kept ones stay at the start of `data`.
pub fn ikss_lite_in_place(data: &mut [f32], median: f32, mad: f32) -> Option<(f64, f64)> {
    let xlow = (f64::from(median) - 6.0 * f64::from(mad)) as f32;
    let xhigh = (f64::from(median) + 6.0 * f64::from(mad)) as f32;
    if data.len() >= ON_EVERY_CORE {
        return ikss_lite(data, median, mad);
    }
    let mut k = 0usize;
    let (mut min_val, mut max_val) = (f32::NAN, f32::NAN);
    for i in 0..data.len() {
        let v = data[i];
        if v >= xlow && v <= xhigh {
            if k == 0 {
                (min_val, max_val) = (v, v);
            } else {
                min_val = if v < min_val { v } else { min_val };
                max_val = if max_val < v { v } else { max_val };
            }
            data[k] = v;
            k += 1;
        }
    }
    if k == 0 {
        return None;
    }
    let kept = &data[..k];
    let location = f64::from(percentile_in_range(kept.iter().copied(), kept.len(), min_val, max_val, 0.5, 0.5).1);
    let mad2 = mad_f32(kept, location) as f32;
    if mad2 == 0.0 {
        return None;
    }
    let scale = bwmv_f32(kept, mad2, location as f32).sqrt() * 0.991;
    Some((location, scale))
}

/// `fit_linear` (GSL-derived running fit with precomputed `1/(i+1)` weights in `x`).
/// Returns `(c0, c1)` = (intercept, slope).
#[inline]
pub fn fit_linear(x: &[f32], y: &[f32], m_x: f32, m_dx2: f32, n: usize) -> (f32, f32) {
    let mut m_y = y[0];
    for i in 1..n {
        m_y += (y[i] - m_y) * x[i];
    }
    let mut m_dxdy = 0.0f32;
    let mut dx = -m_x;
    for i in 0..n {
        let dy = y[i] - m_y;
        m_dxdy += (dx * dy - m_dxdy) * x[i];
        dx += 1.0;
    }
    let b = m_dxdy * m_dx2;
    let a = m_y - m_x * b;
    (a, b)
}

/// CFITSIO `FnMeanSigma_float` as used by the engine statistics: zeros and NaN excluded,
/// population sigma `sqrt(sum2/n - mean^2)` without clamping. Returns `(ngood, mean, sigma)`.
pub fn fn_mean_sigma_f32(data: &[f32]) -> (usize, f64, f64) {
    let (mut n, mut sum, mut sum2) = (0usize, 0.0f64, 0.0f64);
    for &v in data {
        if v != 0.0 && !v.is_nan() {
            n += 1;
            let x = f64::from(v);
            sum += x;
            sum2 += x * x;
        }
    }
    mean_sigma_from(n, sum, sum2)
}

/// The result of `FnMeanSigma_float` from its count and sums.
pub fn mean_sigma_from(n: usize, sum: f64, sum2: f64) -> (usize, f64, f64) {
    match n {
        0 => (0, 0.0, 0.0),
        1 => (1, sum, 0.0),
        _ => {
            let m = sum / n as f64;
            (n, m, (sum2 / n as f64 - m * m).max(0.0).sqrt())
        }
    }
}

/// CFITSIO `FnMeanSigma_ushort` (zeros excluded).
pub fn fn_mean_sigma_u16(data: &[u16]) -> (usize, f64, f64) {
    // The sums of whole numbers are exact in double precision up to 2^53, in any order.
    if data.len() >= ON_EVERY_CORE {
        let (n, sum, sum2) = astrot_par::blocks(data, |_, part| {
            part.iter().fold((0usize, 0u64, 0u64), |(n, s, q), v| (n + usize::from(*v != 0), s + u64::from(*v), q + u64::from(*v).pow(2)))
        })
        .into_iter()
        .fold((0, 0, 0), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2));
        if sum2 <= 1 << 53 {
            return mean_sigma_from(n, sum as f64, sum2 as f64);
        }
    }
    let (mut n, mut sum, mut sum2) = (0usize, 0.0f64, 0.0f64);
    for &v in data {
        if v != 0 {
            n += 1;
            let x = f64::from(v);
            sum += x;
            sum2 += x * x;
        }
    }
    match n {
        0 => (0, 0.0, 0.0),
        1 => (1, sum, 0.0),
        _ => {
            let m = sum / n as f64;
            (n, m, (sum2 / n as f64 - m * m).max(0.0).sqrt())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Equal values have no scatter: the rounding of their sum of squares is not one.
    #[test]
    fn equal_values_have_a_sigma_of_zero() {
        for (v, n) in (1..400u16).flat_map(|k| [(k * 163, 977usize), (k * 163, 11800)]) {
            let (_, mean, sigma) = fn_mean_sigma_u16(&vec![v; n]);
            assert!(sigma.is_finite() && sigma < 1e-2 && (mean - f64::from(v)).abs() < 1e-6, "{v} {n}: {sigma}");
            let f = f32::from(v) / 65535.0;
            let (_, _, sigma) = fn_mean_sigma_f32(&vec![f; n]);
            assert!(sigma.is_finite() && sigma < 1e-6, "{f} {n}: {sigma}");
        }
    }

    /// The same for 16-bit levels.
    #[test]
    fn the_parallel_word_median_and_mad_are_the_sequential_ones() {
        for n in [3usize, 9, 10, 1001, 200_000] {
            let data: Vec<u16> = (0..n).map(|i| ((i * 7919) % 5003 + (i % 13) * 900) as u16).collect();
            let median = histogram_median_u16(&mut data.clone());
            let mad = mad_u16(&data, median);
            assert_eq!(median_mad_u16_par(&data), Some((median, mad)), "{n} levels");
        }
    }

    /// The median and the MAD worked out on every core are the sequential ones to the bit.
    #[test]
    fn the_parallel_median_and_mad_are_the_sequential_ones() {
        for n in [1usize, 7, 1000, 70_001, 300_000] {
            let mut x = 0x2545_f491_4f6c_dd1du64;
            let data: Vec<f32> = (0..n)
                .map(|i| {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    let u = (x >> 40) as f32 / (1u64 << 24) as f32;
                    if i % 97 == 0 { 0.9 } else { 0.001 + u * u * 0.05 }
                })
                .collect();
            let median = histogram_median_f32(&data);
            let mad = mad_f32(&data, median);
            let (pm, pmad) = median_mad_f32_par(&data, |_| true).unwrap_or_default();
            assert_eq!(median.to_bits(), pm.to_bits(), "median of {n}");
            assert_eq!(mad.to_bits(), pmad.to_bits(), "mad of {n}");
        }
    }

    #[test]
    fn rounding_helpers_match_c() {
        assert_eq!(round_to_word(-3.0), 0);
        assert_eq!(round_to_word(1.49), 1);
        assert_eq!(round_to_word(1.5), 2);
        assert_eq!(round_to_word(70000.0), 65535);
        assert_eq!(roundf_to_word(65534.6), 65535);
        assert_eq!(round_to_int(-2.5), -3);
        assert_eq!(round_to_int(2.5), 3);
        assert_eq!(truncate_to_word(-5), 0);
        assert_eq!(truncate_to_word(70000), 65535);
    }

    #[test]
    fn medians_follow_the_reference_rules() {
        let mut a = [3.0f32, 1.0, 2.0];
        assert_eq!(quickmedian_f32(&mut a), 2.0);
        let mut b = [4.0f32, 1.0, 3.0, 2.0];
        assert_eq!(quickmedian_f32(&mut b), 2.5);
        let mut c: Vec<f32> = (0..11).map(|i| ((i * 7) % 11) as f32).collect();
        assert_eq!(quickmedian_f32(&mut c), 5.0);
        let mut w = [5u16, 1, 4, 2, 3, 9, 8, 7, 6, 10];
        assert_eq!(quickmedian_u16(&mut w), 5.5);
        let s = [1.0f32, 2.0, 3.0, 4.0];
        assert_eq!(gsl_median_from_sorted_f32(&s), 2.5);
    }

    #[test]
    fn quicksort_sorts_long_inputs() {
        let mut v: Vec<f32> = (0..200).map(|i| ((i * 37) % 101) as f32 - 50.0).collect();
        quicksort(&mut v);
        assert!(v.windows(2).all(|w| w[0] <= w[1]));
        let mut u: Vec<u16> = (0..77).map(|i| ((i * 13) % 29) as u16).collect();
        quicksort(&mut u);
        assert!(u.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn sd_and_histogram_median_behave() {
        let (sd, mean) = sd_f32(&[1.0, 2.0, 3.0, 4.0]);
        assert!((mean - 2.5).abs() < 1e-7);
        assert!((sd - 1.290_994_4).abs() < 1e-6);
        assert_eq!(sd_u16(&[1, 2, 3, 4]), sd);
        // Interpolated histogram median: 0..4 gives 2.5 in the engine, not the order statistic 2.
        let m = histogram_median_f32(&[0.0, 1.0, 2.0, 3.0, 4.0]);
        assert!((m - 2.5).abs() < 1e-6, "{m}");
        let mut w: Vec<u16> = (1..=11).collect();
        assert_eq!(histogram_median_u16(&mut w), 6.0);
        let mut w2: Vec<u16> = (1..=12).collect();
        assert_eq!(histogram_median_u16(&mut w2), 6.5);
    }

    #[test]
    fn fit_linear_recovers_a_line() {
        let n = 6usize;
        let m_x = (n as f32 - 1.0) * 0.5;
        let mut x = vec![0.0f32; n];
        let mut m_dx2 = 0.0f32;
        for (j, xj) in x.iter_mut().enumerate() {
            let dx = j as f32 - m_x;
            *xj = 1.0 / (j as f32 + 1.0);
            m_dx2 += (dx * dx - m_dx2) * *xj;
        }
        m_dx2 = 1.0 / m_dx2;
        let y: Vec<f32> = (0..n).map(|i| 2.0 + 0.5 * i as f32).collect();
        let (c0, c1) = fit_linear(&x, &y, m_x, m_dx2, n);
        assert!((c0 - 2.0).abs() < 1e-5 && (c1 - 0.5).abs() < 1e-5, "{c0} {c1}");
    }

    /// The medians counted on every core are those of the serial count, a NaN included.
    #[test]
    fn large_planes_have_the_medians_of_the_serial_count() {
        let mut state = 5u64;
        let mut data: Vec<f32> = (0..ON_EVERY_CORE + 77)
            .map(|_| {
                state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                ((state >> 40) as f32 / 16_777_216.0).powi(3) - 0.01
            })
            .collect();
        let serial = |values: &[f32]| find_min_max_percentile(values, 0.5, 0.5).map_or(0.0, |(_, m)| f64::from(m));
        let words: Vec<u16> = data.iter().map(|&v| word_of(v)).collect();
        let mut sorted = words.clone();
        sorted.sort_unstable();
        let middle = usize::from(sorted[words.len() / 2]) as f64;
        assert_eq!(words.len() % 2, 1);
        assert_eq!(histogram_median_u16(&mut words.clone()), middle);
        let mut away: Vec<u16> = words.iter().map(|&v| (f64::from(v) - middle).abs() as u16).collect();
        away.sort_unstable();
        assert_eq!(mad_u16(&words, middle), f32::from(away[words.len() / 2]));
        for _ in 0..2 {
            let m = histogram_median_f32(&data);
            assert_eq!(m, serial(&data));
            let away: Vec<f32> = data.iter().map(|&v| (v - m as f32).abs()).collect();
            assert_eq!(mad_f32(&data, m), serial(&away));
            data[1234] = f32::NAN;
        }
    }

    /// Planes of a few levels give the median of the sorted samples, in a time that follows their
    /// size.
    #[test]
    fn an_infinite_sample_does_not_stop_the_statistics() {
        let data: Vec<f32> = (0..500).map(|i| if i == 77 { f32::NEG_INFINITY } else { i as f32 / 500.0 }).collect();
        let _ = mad_f32(&data, 0.5);
        assert_eq!(find_min_max_percentile(&data, 0.1, 0.9), Some((f32::NEG_INFINITY, 0.998)));
    }

    #[test]
    fn the_median_of_equal_samples_takes_no_longer() {
        let n = 400_000usize;
        let level = |i: usize| ((i * 7919) % 1009) as f32;
        let cases: [(&str, Vec<f32>); 5] = [
            ("black", vec![0.0; n]),
            ("mostly black", (0..n).map(|i| if i % 13 == 0 { level(i) } else { 0.0 }).collect()),
            ("mostly saturated", (0..n).map(|i| if i % 13 == 0 { level(i) } else { 65535.0 }).collect()),
            ("two levels in halves", (0..n).map(|i| f32::from(i >= n / 2)).collect()),
            ("three levels", (0..n).map(|i| (i % 3) as f32).collect()),
        ];
        for (name, samples) in cases {
            let mut sorted = samples.clone();
            sorted.sort_unstable_by(f32::total_cmp);
            for n in [n, n - 1] {
                let sorted: Vec<f32> = if n % 2 == 1 { sorted_without_last(&samples) } else { sorted.clone() };
                let wanted =
                    if n % 2 == 1 { f64::from(sorted[n / 2]) } else { (f64::from(sorted[n / 2 - 1]) + f64::from(sorted[n / 2])) / 2.0 };
                assert_eq!(quickmedian_f32(&mut samples[..n].to_vec()), wanted, "{name}, {n}");
                let mut doubles: Vec<f64> = samples[..n].iter().map(|&v| f64::from(v)).collect();
                assert_eq!(quickmedian_f64(&mut doubles), wanted, "{name}, {n}");
            }
        }
    }

    fn sorted_without_last(samples: &[f32]) -> Vec<f32> {
        let mut sorted = samples[..samples.len() - 1].to_vec();
        sorted.sort_unstable_by(f32::total_cmp);
        sorted
    }

    /// The selection by equal samples places both middle ones, whatever the order it finds.
    #[test]
    fn both_middle_samples_are_placed_among_equals() {
        for seed in 1..400usize {
            let n = 9 + seed % 30;
            let mut a: Vec<f32> = (0..n).map(|i| ((i * i * seed + seed * 31) % (2 + seed % 7)) as f32).collect();
            let mut sorted = a.clone();
            sorted.sort_unstable_by(f32::total_cmp);
            select_among_equals(&mut a, 0, n - 1, n / 2);
            assert_eq!((a[n / 2 - 1], a[n / 2]), (sorted[n / 2 - 1], sorted[n / 2]), "{seed}");
        }
    }

    #[test]
    fn bwmv_f32_matches_sequential_chunk_sum_bit_for_bit() {
        let data: Vec<f32> = (0..350_003).map(|i| 0.25 + ((i * 73) % 997) as f32 * 0.0005).collect();
        let median = 0.5f32;
        let mad = 0.08f32;
        let factor = 1.0f32 / (9.0f32 * mad);
        {
            let got = bwmv_f32(&data, mad, median);
            let n = data.len();
            let nthr = crate::imstats::shares(n);
            let mut up = 0.0f64;
            let mut down = 0.0f64;
            for tid in 0..nthr {
                let (mut pu, mut pd) = (0.0f64, 0.0f64);
                for &v in &data[crate::imstats::static_chunk(n, nthr, tid)] {
                    let i_med = v - median;
                    let yi = i_med * factor;
                    let yi2 = if yi.abs() < 1.0 { yi * yi } else { 1.0 };
                    let one = 1.0 - yi2;
                    let t = i_med * (one * one);
                    pu += f64::from(t * t);
                    pd += f64::from(one * (1.0 - 5.0 * yi2));
                }
                up += pu;
                down += pd;
            }
            let expected = if down != 0.0 { n as f64 * (up / (down * down)) } else { 0.0 };
            assert_eq!(got.to_bits(), expected.to_bits(), "bwmv mismatch in {nthr} shares");
        }
    }
}
