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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

const MAX_STATS_PIXELS: usize = 1_000_000;
/// Levels of the fast LUT (`_U8_MAX` in the engine, 12 bits).
pub const LEVELS_12: u32 = 4095;
/// Levels of the default LUT (`_U24_MAX`, 24 bits).
pub const LEVELS_24: u32 = 16_777_215;
/// Default robust sigma of the black point.
pub const DEFAULT_SIGMA: f64 = 3.0;
/// Default low-percentile floor.
const QFLOOR: f64 = 0.001;

/// Quantise a float image (`_to_uN`): `min(trunc(v * maxv + 0.5), maxv)` with a clamp to [0, 1].
///
/// The reference works in single precision here, and the truncation is not a rounding away
/// from zero: with 24-bit levels the two differ, so this must stay `f32` to reproduce it.
pub fn to_levels(values: &[f32], maxv: u32) -> Vec<u32> {
    let m = maxv as f32;

    crate::parx::map_collect(values, |&v| quantise(v, m, maxv))
}

/// One level of [`to_levels`].
fn quantise(v: f32, m: f32, maxv: u32) -> u32 {
    let v = v.clamp(0.0, 1.0);
    let q = v * m + 0.5;
    (q as u32).min(maxv)
}

/// `_choose_stride`: the subsampling step that keeps the sample under `max_pixels`.
pub fn choose_stride(h: usize, w: usize, max_pixels: usize) -> (usize, usize) {
    let n = h.saturating_mul(w);
    if n <= max_pixels {
        return (1, 1);
    }
    let s = ((n as f64 / max_pixels as f64).sqrt().floor() as usize).max(1);
    (s, s)
}

/// `_bincount_nonzero`: how many sample pixels have each level, with level 0 disregarded.
pub fn histogram(sample: &[u32], maxv: u32) -> Vec<u64> {
    let mut hist = vec![0u64; maxv as usize + 1];
    for &v in sample {
        if let Some(c) = hist.get_mut(v as usize) {
            *c += 1;
        }
    }
    hist[0] = 0;
    hist
}

/// `np.searchsorted(cdf, value)` with the default `left` side.
fn searchsorted_left(cdf: &[u64], value: u64) -> usize {
    cdf.partition_point(|&c| c < value)
}

/// `numpy.add.reduce` on `float64`: the pairwise summation the reference uses for the low half.
///
/// Summing sequentially changes the last bits of the mean and of the variance, and a black point
/// that sits within one bit of an integer level then lands on a different level. Reproducing the
/// order of the additions keeps the LUT bit for bit (blocks of 128, eight interleaved partial
/// sums, recursive halves).
fn pairwise_sum(values: &[f64]) -> f64 {
    const BLOCK: usize = 128;
    let n = values.len();
    if n < 8 {
        return values.iter().sum();
    }
    if n <= BLOCK {
        let mut r = [0.0f64; 8];
        r.copy_from_slice(&values[..8]);
        let body = n - n % 8;
        let mut i = 8;
        while i < body {
            for (k, acc) in r.iter_mut().enumerate() {
                *acc += values[i + k];
            }
            i += 8;
        }
        let mut res = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        while i < n {
            res += values[i];
            i += 1;
        }
        return res;
    }
    let mut n2 = n / 2;
    n2 -= n2 % 8;
    pairwise_sum(&values[..n2]) + pairwise_sum(&values[n2..])
}

/// The black point and the median of the sample (`_compute_lut_from_sample` and
/// `_fast_channel_autostretch_uN` share this arithmetic).
pub fn black_and_median(hist: &[u64], sigma: f64, maxv: u32, no_black_clip: bool) -> (i64, i64) {
    let total: u64 = hist.iter().sum();
    let total = if total == 0 { 1 } else { total };
    let mut cdf = Vec::with_capacity(hist.len());
    let mut acc = 0u64;
    for &c in hist {
        acc += c;
        cdf.push(acc);
    }
    let med = searchsorted_left(&cdf, total.div_ceil(2)) as i64;
    if no_black_clip {
        let nz = hist.iter().position(|&c| c > 0).unwrap_or(0);
        let bp = if hist.get(nz).is_some_and(|&c| c > 0) { nz as i64 } else { 0 };
        return (bp, med);
    }
    let bins_hi = (med.max(0) as usize + 1).min(hist.len());
    let low: u64 = hist[..bins_hi].iter().sum();
    let total_low = if low == 0 { 1 } else { low };
    let weighted: Vec<f64> = hist[..bins_hi].iter().enumerate().map(|(i, &c)| c as f64 * i as f64).collect();
    let mean_low = pairwise_sum(&weighted) / total_low as f64;
    let squared: Vec<f64> = hist[..bins_hi].iter().enumerate().map(|(i, &c)| c as f64 * (i as f64 - mean_low).powi(2)).collect();
    let var_low = pairwise_sum(&squared) / total_low as f64;
    let std_low = var_low.max(1e-12).sqrt();
    let floor_idx = searchsorted_left(&cdf, (QFLOOR * total as f64) as u64) as i64;
    let bp = floor_idx.max((med as f64 - sigma * std_low).trunc() as i64);
    (bp.clamp(0, i64::from(maxv) - 1), med)
}

/// `_build_lut_generic`: the tone curve, as a table of `maxv + 1` floats.
///
/// The reference builds the table in single precision (`np.arange(maxv + 1, dtype=np.float32)`
/// with `float32` arithmetic throughout), so the table is reproduced bit for bit only if the
/// same widths are used here.
pub fn build_lut(bp: i64, target_median: f64, median: f64, maxv: u32) -> Vec<f32> {
    let denom_bp = (i64::from(maxv) - bp).max(1) as f64;
    let median_rescaled = ((median - bp as f64) / denom_bp).clamp(1e-9, 1.0);
    // `(median_rescaled - 1.0) * target_median` multiplies two scalars, so the reference
    // evaluates it in double precision and rounds once when it meets the single precision table;
    // rounding the difference first loses one bit and moves a quarter of the table by one level.
    let lead = ((median_rescaled - 1.0) * target_median) as f32;
    let median32 = median_rescaled as f32;
    let target = target_median as f32;
    let span = denom_bp as f32;
    let shift = bp as f32;
    let mut lut = Vec::with_capacity(maxv as usize + 1);
    for i in 0..=maxv {
        let r = ((i as f32 - shift) / span).clamp(0.0, 1.0);
        let mut denom = median32 * (target + r - 1.0) - target * r;
        if denom.abs() < 1e-12f32 {
            denom = 1e-12f32;
        }
        let out = lead * r / denom;
        lut.push(out.clamp(0.0, 1.0));
    }
    if let Some(first) = lut.first_mut() {
        *first = 0.0;
    }
    lut
}

/// The LUT of one sample (`_compute_lut_from_sample`).
pub fn lut_from_sample(sample: &[u32], target: f64, sigma: f64, maxv: u32, no_black_clip: bool) -> Vec<f32> {
    let hist = histogram(sample, maxv);
    let (bp, med) = black_and_median(&hist, sigma, maxv, no_black_clip);
    build_lut(bp, target, med as f64, maxv)
}

/// Options of the display stretch, the same the view of the reference keeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayStretch {
    /// Target median of the stretched image.
    pub target: f64,
    /// Robust sigma of the black point.
    pub sigma: f64,
    /// One LUT for the luminance instead of one per channel.
    pub linked: bool,
    /// Do not clip the shadows (`no_black_clip`).
    pub no_black_clip: bool,
    /// Number of LUT levels: [`LEVELS_12`] or [`LEVELS_24`].
    pub levels: u32,
}

impl Default for DisplayStretch {
    fn default() -> Self {
        Self { target: 0.25, sigma: DEFAULT_SIGMA, linked: false, no_black_clip: false, levels: LEVELS_24 }
    }
}

/// A complete result: the stretched values and the LUTs that produced them.
#[derive(Debug, Clone, PartialEq)]
pub struct StretchResult {
    /// Stretched pixels in [0, 1], same layout as the input.
    pub values: Vec<f32>,
    /// The LUT of the monochrome image, or of the luminance when linked, or the red channel.
    pub primary: Vec<f32>,
    /// The green and blue LUTs of an unlinked colour image.
    pub channels: Vec<Vec<f32>>,
}

/// The display stretch of the engine (`autostretch_with_lut`) on a float image in [0, 1].
///
/// `values` is planar when `channels` is 3 and interleaved when `interleaved` is set; the result
/// keeps the layout. A fourth channel is copied as `level / maxv`, as the reference does.
pub fn display_stretch(values: &[f32], w: usize, h: usize, channels: usize, interleaved: bool, opts: DisplayStretch) -> StretchResult {
    let maxv = opts.levels.clamp(LEVELS_12, LEVELS_24);
    // The reference samples only the linked luminance; per-channel LUTs use every pixel.
    let m = maxv as f32;
    let stride = if channels >= 3 && opts.linked { choose_stride(h, w, MAX_STATS_PIXELS / 3).0 } else { 1 };
    let inter = |x: usize, y: usize, c: usize| values[(y * w + x) * channels + c];
    let planar = |x: usize, y: usize, c: usize| values[c * w * h + y * w + x];
    let get = |x: usize, y: usize, c: usize| if interleaved { inter(x, y, c) } else { planar(x, y, c) };

    let mut luts: Vec<Vec<f32>> = Vec::new();
    if channels >= 3 && opts.linked {
        let mut sample = Vec::with_capacity((h.div_ceil(stride)) * (w.div_ceil(stride)));
        for y in (0..h).step_by(stride) {
            for x in (0..w).step_by(stride) {
                // The reference quantises each channel first, then mixes the integer levels in
                // double precision and truncates the result: same arithmetic, same sample.
                let r = f64::from(quantise(get(x, y, 0), m, maxv));
                let g = f64::from(quantise(get(x, y, 1), m, maxv));
                let b = f64::from(quantise(get(x, y, 2), m, maxv));
                let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                sample.push((lum as u32).min(maxv));
            }
        }
        luts.push(lut_from_sample(&sample, opts.target, opts.sigma, maxv, opts.no_black_clip));
    } else {
        let n = if channels >= 3 { 3 } else { 1 };
        for c in 0..n {
            let mut sample = Vec::with_capacity((h.div_ceil(stride)) * (w.div_ceil(stride)));
            for y in (0..h).step_by(stride) {
                for x in (0..w).step_by(stride) {
                    sample.push(quantise(get(x, y, c), m, maxv));
                }
            }
            luts.push(lut_from_sample(&sample, opts.target, opts.sigma, maxv, opts.no_black_clip));
        }
    }

    let mut out = vec![0.0f32; values.len()];
    let np = w * h;
    if interleaved {
        if channels > 0 {
            crate::parx::chunks_exact_mut_enum(&mut out[..np * channels], channels, |i, dst_px| {
                let src_px = &values[i * channels..(i + 1) * channels];
                for c in 0..channels {
                    let q = quantise(src_px[c], m, maxv) as usize;
                    dst_px[c] = if channels >= 3 && c >= 3 {
                        (q as f64 / f64::from(maxv)) as f32
                    } else {
                        let idx = if channels >= 3 && !opts.linked { c } else { 0 };
                        luts.get(idx).and_then(|l| l.get(q)).copied().unwrap_or(0.0)
                    };
                }
            });
        }
    } else {
        for c in 0..channels {
            let src_plane = &values[c * np..(c + 1) * np];
            let dst_plane = &mut out[c * np..(c + 1) * np];
            if channels >= 3 && c >= 3 {
                crate::parx::each_mut_zip(dst_plane, src_plane, |o, &v| {
                    let q = quantise(v, m, maxv) as usize;
                    *o = (q as f64 / f64::from(maxv)) as f32;
                });
            } else {
                let idx = if channels >= 3 && !opts.linked { c } else { 0 };
                let lut = luts.get(idx).map(Vec::as_slice).unwrap_or(&[]);
                crate::parx::each_mut_zip(dst_plane, src_plane, |o, &v| {
                    let q = quantise(v, m, maxv) as usize;
                    *o = lut.get(q).copied().unwrap_or(0.0);
                });
            }
        }
    }
    let primary = luts.first().cloned().unwrap_or_default();
    let channels_luts = if luts.len() > 1 { luts[1..].to_vec() } else { Vec::new() };
    StretchResult { values: out, primary, channels: channels_luts }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn level_quantisation_truncates_like_numpy() {
        assert_eq!(to_levels(&[0.0, 1.0, 0.5, -1.0, 2.0], LEVELS_12), vec![0, 4095, 2048, 0, 4095]);
        assert_eq!(to_levels(&[0.0, 1.0 / 4095.0, 2.0 / 4095.0], LEVELS_12), vec![0, 1, 2]);
    }

    #[test]
    fn stride_follows_the_reference() {
        assert_eq!(choose_stride(100, 100, 1_000_000), (1, 1));
        assert_eq!(choose_stride(2000, 2000, 1_000_000), (2, 2));
        assert_eq!(choose_stride(3000, 3000, 1_000_000), (3, 3));
    }

    #[test]
    fn black_point_and_median_match_a_hand_computation() {
        // Levels 1..=10 once each: total 10, median level 5, mean 5.5, variance 8.25.
        let mut hist = vec![0u64; 12];
        for c in hist.iter_mut().take(11).skip(1) {
            *c = 1;
        }
        let (bp, med) = black_and_median(&hist, 3.0, 11, false);
        assert_eq!(med, 5);
        // The floor of a non-null histogram is level 0 and median - 3 sigma is negative there.
        assert_eq!(bp, 0);
        let (bp_nc, _) = black_and_median(&hist, 3.0, 11, true);
        assert_eq!(bp_nc, 1);
    }

    #[test]
    fn the_tone_curve_maps_the_median_onto_the_target() {
        let lut = build_lut(10, 0.25, 100.0, LEVELS_12);
        let at_median = f64::from(lut[100]);
        assert!((at_median - 0.25).abs() < 1e-6, "{at_median}");
        assert_eq!(lut[0], 0.0);
        assert_eq!(lut[10], 0.0);
        assert!((f64::from(lut[LEVELS_12 as usize]) - 1.0).abs() < 1e-6);
        // Monotonic.
        assert!(lut.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn a_flat_grey_image_collapses_to_black_as_in_the_reference() {
        // With no spread the median is the black point, so the curve maps every pixel to 0:
        // the display stretch of the reference does the same, it is not a bug of this port.
        let values = vec![0.2f32; 64 * 64];
        let r = display_stretch(&values, 64, 64, 1, false, DisplayStretch { levels: LEVELS_12, ..Default::default() });
        assert_eq!(r.channels.len(), 0);
        assert!(r.values.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn the_median_of_a_ramp_lands_on_the_target() {
        let (w, h) = (64usize, 64usize);
        let values: Vec<f32> = (0..w * h).map(|i| i as f32 / (w * h - 1) as f32).collect();
        let r = display_stretch(&values, w, h, 1, false, DisplayStretch { levels: LEVELS_12, ..Default::default() });
        let mut sorted = r.values.clone();
        sorted.sort_by(f32::total_cmp);
        let median = sorted[sorted.len() / 2];
        assert!((f64::from(median) - 0.25).abs() < 5e-3, "{median}");
    }

    #[test]
    fn unlinked_colour_normalises_every_channel_and_linked_keeps_their_balance() {
        let (w, h) = (64usize, 64usize);
        let mut state = 12345u32;
        let mut noise = || {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 8) as f32 / 16_777_216.0
        };
        let mut values = vec![0.0f32; w * h * 3];
        for i in 0..w * h {
            values[i] = (0.2 + 0.2 * noise()).clamp(0.0, 1.0);
            values[w * h + i] = (0.25 + 0.2 * noise()).clamp(0.0, 1.0);
            values[2 * w * h + i] = (0.3 + 0.2 * noise()).clamp(0.0, 1.0);
        }
        let opts = DisplayStretch { levels: LEVELS_12, ..Default::default() };
        let unlinked = display_stretch(&values, w, h, 3, false, opts);
        assert_eq!(unlinked.channels.len(), 2);
        for c in 0..3 {
            let plane = &unlinked.values[c * w * h..(c + 1) * w * h];
            let mut sorted = plane.to_vec();
            sorted.sort_by(f32::total_cmp);
            let median = sorted[sorted.len() / 2];
            assert!((f64::from(median) - 0.25).abs() < 5e-3, "channel {c}: {median}");
        }
        let linked = display_stretch(&values, w, h, 3, false, DisplayStretch { linked: true, ..opts });
        assert_eq!(linked.channels.len(), 0);
        let median_of = |c: usize| {
            let mut sorted = linked.values[c * w * h..(c + 1) * w * h].to_vec();
            sorted.sort_by(f32::total_cmp);
            sorted[sorted.len() / 2]
        };
        // One luminance LUT keeps the brightness order of the channels.
        assert!(median_of(0) < median_of(1) && median_of(1) < median_of(2), "{} {} {}", median_of(0), median_of(1), median_of(2));
        // Every pixel of every colour plane goes through that single LUT.
        for i in 0..w * h {
            for c in 0..3 {
                let q = (f64::from(values[c * w * h + i]) * 4095.0 + 0.5) as usize;
                assert_eq!(linked.values[c * w * h + i], linked.primary[q]);
            }
        }
    }

    #[test]
    fn a_fourth_channel_is_copied_as_its_level_ratio() {
        let (w, h) = (4usize, 4usize);
        let mut values = vec![0.2f32; w * h * 4];
        for i in 0..w * h {
            values[3 * w * h + i] = 0.5;
        }
        let r = display_stretch(&values, w, h, 4, false, DisplayStretch { levels: LEVELS_12, ..Default::default() });
        assert!((r.values[3 * w * h] - 2048.0 / 4095.0).abs() < 1e-6);
    }
}
