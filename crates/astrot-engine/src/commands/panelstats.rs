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

use astrot_core::Image;
use astrot_register::FinderParams;

use super::stars::peaker_stars_with;
use crate::Engine;

/// Mirror of TStar `ImageStats` (`ImageStatsWidget.h`): the plain record the
/// widget stores per sub-window and prints in the Stats sidebar tab.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelStats {
    pub global_median: f64,
    pub global_mean: f64,
    pub global_min: f64,
    pub global_max: f64,
    pub global_stddev: f64,
    pub global_mad: f64,
    pub global_avgdev: f64,
    pub global_noise: f64,
    /// The AstroSpike-style fast count (blur 1.5 + strict local maximum).
    pub stars_count: usize,
    pub mean_fwhm: f64,
    pub median_fwhm: f64,
    pub min_fwhm: f64,
    pub max_fwhm: f64,
    pub stddev_fwhm: f64,
    /// "Gaussian" or "Moffat" of the best-fit star ("N/A" before analysis).
    pub best_profile: String,
    pub best_fwhm: f64,
    pub best_flux: f64,
    pub mean_roundness: f64,
    pub min_roundness: f64,
    pub max_roundness: f64,
    pub stddev_roundness: f64,
    pub mean_rmse: f64,
    pub saturated_count: usize,
    pub mean_background: f64,
    pub mean_flux: f64,
    pub max_peak: f64,
    /// Stars that kept a successful PSF fit (hidden in TStar, kept for tests).
    pub fitted_count: usize,
}

impl Default for PanelStats {
    fn default() -> Self {
        Self {
            global_median: 0.0,
            global_mean: 0.0,
            global_min: 0.0,
            global_max: 0.0,
            global_stddev: 0.0,
            global_mad: 0.0,
            global_avgdev: 0.0,
            global_noise: 0.0,
            stars_count: 0,
            mean_fwhm: 0.0,
            median_fwhm: 0.0,
            min_fwhm: 0.0,
            max_fwhm: 0.0,
            stddev_fwhm: 0.0,
            best_profile: "N/A".to_string(),
            best_fwhm: 0.0,
            best_flux: 0.0,
            mean_roundness: 0.0,
            min_roundness: 0.0,
            max_roundness: 0.0,
            stddev_roundness: 0.0,
            mean_rmse: 0.0,
            saturated_count: 0,
            mean_background: 0.0,
            mean_flux: 0.0,
            max_peak: 0.0,
            fitted_count: 0,
        }
    }
}

/// `ImageStatsWidget::calculateStatistics` terminal status: Ready/Complete or
/// one of the two "no stars" endings of the pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelStatus {
    Complete,
    NoStars,
    NoStarsFitted,
}

/// Separable Gaussian blur of a single channel of an interleaved buffer, a 1:1
/// port of `StarDetector::gaussianBlur` (kernel radius ceil(3*sigma), edges
/// clamped). AstroT images are planar, so `channels == 1` everywhere.
fn tstar_gaussian_blur(src: &[f32], dst: &mut [f32], w: usize, h: usize, channels: usize, channel: usize, sigma: f32) {
    let kr = ((sigma * 3.0).ceil() as i32).max(1) as usize;
    let ksize = 2 * kr + 1;
    let mut kern = vec![0.0f32; ksize];
    let mut sumk = 0.0f32;
    for (k, v) in kern.iter_mut().enumerate() {
        let x = k as f32 - kr as f32;
        *v = (-x * x / (2.0 * sigma * sigma)).exp();
        sumk += *v;
    }
    crate::parx::each_mut(&mut kern[..], |v| {
        *v /= sumk;
    });
    let mut tmp = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (tmp)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut val = 0.0f32;
            for (k, &kw) in kern.iter().enumerate().take(ksize) {
                let nx = (x as i64 + k as i64 - kr as i64).clamp(0, w as i64 - 1) as usize;
                val += src[(y * w + nx) * channels + channel] * kw;
            }
            row_out[x] = val;
        }
    });
    crate::parx::chunks_mut_enum(&mut (dst)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let mut val = 0.0f32;
            for (k, &kw) in kern.iter().enumerate().take(ksize) {
                let ny = (y as i64 + k as i64 - kr as i64).clamp(0, h as i64 - 1) as usize;
                val += tmp[ny * w + x] * kw;
            }
            row_out[x] = val;
        }
    });
}

/// `Statistics::computeNoise` (TStar Statistics.cpp:212): per-row first-order
/// differences ignoring zero pixels, sigma clip NITER=3 at SIGMA_CLIP=5.0,
/// median of the clipped row stdevs times 1/sqrt(2). Rows are subsampled by
/// `height / 500` above 1000 pixels of height, as upstream.
fn tstar_compute_noise(data: &[f32], width: usize, height: usize) -> f64 {
    const NITER: usize = 3;
    const SIGMA_CLIP: f64 = 5.0;
    if width < 3 || height < 2 {
        return 0.0;
    }
    let step = if height > 1000 { height / 500 } else { 1 };
    let mut row_noises: Vec<f64> = Vec::with_capacity(height / step);
    let mut y = 0usize;
    while y < height {
        let row = &data[y * width..(y + 1) * width];
        let mut diffs: Vec<f64> = Vec::with_capacity(width - 1);
        for x in 0..width - 1 {
            if row[x] != 0.0 && row[x + 1] != 0.0 {
                diffs.push(f64::from(row[x]) - f64::from(row[x + 1]));
            }
        }
        if diffs.len() >= 2 {
            let mut row_mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
            let mut row_stdev = {
                let var = diffs.iter().map(|v| (v - row_mean).powi(2)).sum::<f64>() / (diffs.len() - 1) as f64;
                var.sqrt()
            };
            if row_stdev > 0.0 {
                for _ in 0..NITER {
                    let mut kept: Vec<f64> = Vec::with_capacity(diffs.len());
                    let mut new_sum = 0.0;
                    for &v in &diffs {
                        if (v - row_mean).abs() < SIGMA_CLIP * row_stdev {
                            kept.push(v);
                            new_sum += v;
                        }
                    }
                    if kept.len() == diffs.len() || kept.len() < 2 {
                        break;
                    }
                    diffs = kept;
                    row_mean = new_sum / diffs.len() as f64;
                    let var = diffs.iter().map(|v| (v - row_mean).powi(2)).sum::<f64>() / (diffs.len() - 1) as f64;
                    row_stdev = var.sqrt();
                }
            }
            if row_stdev > 0.0 {
                row_noises.push(row_stdev);
            }
        }
        y += step;
    }
    if row_noises.is_empty() {
        0.0
    } else {
        crate::parx::sort_total64(&mut row_noises[..]);
        let nr = row_noises.len();
        let med = if nr % 2 == 1 { row_noises[nr / 2] } else { 0.5 * (row_noises[(nr - 1) / 2] + row_noises[nr / 2]) };
        // TStar StarDetector.cpp:279 uses the literal 1/sqrt(2); parity keeps the
        // upstream rounding, not `f64::FRAC_1_SQRT_2` (which differs from the 9th
        // significant digit onward).
        #[allow(clippy::approx_constant)]
        {
            0.70710678 * med
        }
    }
}

/// Subsampled positive-pixel median/`max` of the channel, the `computeBackground`
/// head of `StarDetector` (step 8, only v > 0 and !NaN).
fn tstar_bg_median_max(plane: &[f32], w: usize, h: usize) -> (f64, f64) {
    const STEP: usize = 8;
    let mut samp: Vec<f64> = Vec::with_capacity((w / STEP + 1) * (h / STEP + 1) + 1);
    let mut maxval = 0.0f64;
    let mut y = 0usize;
    while y < h {
        let mut x = 0usize;
        while x < w {
            let v = f64::from(plane[y * w + x]);
            if v > 0.0 && !v.is_nan() {
                samp.push(v);
                if v > maxval {
                    maxval = v;
                }
            }
            x += STEP;
        }
        y += STEP;
    }
    if samp.is_empty() {
        return (0.0, 0.0);
    }
    crate::parx::sort_total64(&mut samp[..]);
    let n = samp.len();
    let med = if n % 2 == 1 { samp[n / 2] } else { 0.5 * (samp[(n - 1) / 2] + samp[n / 2]) };
    (med, maxval)
}

/// Port of TStar `ImageStatsWidget::calculateStatistics` on the whole current
/// image: global luminance statistics, the AstroSpike style fast star count
/// and the PSF-fitted stellar metrics through the verified the engine peaker
/// pipeline (AstroT's detector is itself a Pipeline derivative). Channel 0 is used
/// for both star passes, exactly like `detector.detect(img, 0)` upstream.
pub fn tstar_panel_stats(e: &Engine, img: &Image) -> (PanelStats, PanelStatus) {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let npix = w * h;
    let mut out = PanelStats::default();

    // ── Luminance vector: single channel or per-pixel mean of the channels ──
    let mut lum = vec![0.0f32; npix];
    if c == 1 {
        lum.copy_from_slice(img.planes().next().unwrap_or(&[]));
    } else {
        crate::parx::each_mut_enum(&mut (lum)[..], |i, v| {
            let mut sum = 0.0f32;
            for pl in img.planes() {
                sum += pl[i];
            }
            *v = sum / c as f32;
        });
    }

    if npix > 0 {
        // Statistics::minMax / meanAndStdDev / quickMedian / mad / avgDev / computeNoise
        let mut min_val = f32::MAX;
        let mut max_val = f32::MIN;
        for &v in &lum {
            if v < min_val {
                min_val = v;
            }
            if v > max_val {
                max_val = v;
            }
        }
        out.global_min = f64::from(min_val);
        out.global_max = f64::from(max_val);
        let mean = lum.iter().map(|&v| f64::from(v)).sum::<f64>() / npix as f64;
        out.global_mean = mean;
        out.global_stddev =
            (lum.iter().map(|&v| (f64::from(v) - mean).powi(2)).sum::<f64>() / (npix.saturating_sub(1).max(1) as f64)).sqrt();
        let mut copy = lum.clone();
        let median = astrot_stats::median_inplace(&mut copy).unwrap_or(0.0);
        out.global_median = median;
        out.global_mad = astrot_stats::mad(&lum, median).unwrap_or(0.0);
        out.global_avgdev = lum.iter().map(|&v| (f64::from(v) - median).abs()).sum::<f64>() / npix as f64;
        out.global_noise = tstar_compute_noise(&lum, w, h);
    }

    // ── AstroSpike-style detection for COUNT ONLY (blurred channel 0, 7x7) ──
    let ch0: Vec<f32> = img.planes().next().map(|p| p.to_vec()).unwrap_or_default();
    if w >= 10 && h >= 10 {
        let mut blurred = vec![0.0f32; w * h];
        tstar_gaussian_blur(&ch0, &mut blurred, w, h, 1, 0, 1.5);
        let bg_median = out.global_median as f32;
        let bg_noise = out.global_noise as f32;
        let mut threshold = bg_median + 5.0 * bg_noise;
        if threshold < 1e-4 {
            threshold = 0.01;
        }
        let r = 3usize;
        let mut y = r;
        while y < h - r {
            let mut x = r;
            while x < w - r {
                let val = blurred[y * w + x];
                if val > threshold {
                    let mut is_max = true;
                    'outer: for dy in -3i64..=3 {
                        for dx in -3i64..=3 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let nb = blurred[(y as i64 + dy) as usize * w + (x as i64 + dx) as usize];
                            if nb > val {
                                is_max = false;
                                break 'outer;
                            }
                        }
                    }
                    if is_max {
                        out.stars_count += 1;
                        x += r;
                    }
                }
                x += 1;
            }
            y += 1;
        }
    }

    // ── Professional StarDetector for METRICS (Gaussian, maxStars 4000) ─────────
    // TStar StarFinderParams defaults: radius 3, sigma 1.0, roundness [0.5, 1.5],
    // Gaussian profile, minBeta 1.5, convergence 1.
    let finder = FinderParams { radius: 3, max_r: 1.5, ..Default::default() };
    let mut stars = peaker_stars_with(e, img, 0, &finder).unwrap_or_default().0;
    // Stage 11: final sort by flux descending, truncate to 4000.
    crate::parx::sort_stable(&mut stars[..], |a, b| {
        let fa = if a.mag < 90.0 { 10f64.powf(-0.4 * a.mag) } else { 0.0 };
        let fb = if b.mag < 90.0 { 10f64.powf(-0.4 * b.mag) } else { 0.0 };
        fb.total_cmp(&fa)
    });
    stars.truncate(4000);

    if stars.is_empty() {
        let status = if out.stars_count == 0 { PanelStatus::NoStars } else { PanelStatus::NoStarsFitted };
        return (out, status);
    }

    // Blurred channel 0 with sigma KERNEL_SIZE = 2.0 for per-star peaks.
    let mut blurred2 = vec![0.0f32; w * h.max(1)];
    if w > 0 && h > 0 {
        tstar_gaussian_blur(&ch0, &mut blurred2, w, h, 1, 0, 2.0);
    }
    let (bg_median, _bg_max) = tstar_bg_median_max(&ch0, w, h);

    out.fitted_count = stars.len();
    let mut sum_fwhm = 0.0;
    let mut sum_sq_fwhm = 0.0;
    let mut sum_round = 0.0;
    let mut sum_sq_round = 0.0;
    let mut sum_rmse = 0.0;
    let mut sum_bg = 0.0;
    let mut sum_flux = 0.0;
    let mut min_fwhm = f64::INFINITY;
    let mut max_fwhm = f64::NEG_INFINITY;
    let mut min_round = f64::INFINITY;
    let mut max_round = f64::NEG_INFINITY;
    let mut max_peak = f64::NEG_INFINITY;
    let mut best_rmse = f64::INFINITY;
    let mut best_idx: Option<usize> = None;
    let mut valid: Vec<f64> = Vec::with_capacity(stars.len());

    for (i, s) in stars.iter().enumerate() {
        if s.has_saturated {
            out.saturated_count += 1;
        }
        // TStar `ds.peak = bpix(cand.y, cand.x)`: blurred value at the detected
        // position. We use the fitted star centre (same grid within one pixel).
        // the engine's `xpos`/`ypos` are in bottom-row-first memory order, so Y is
        // flipped against the row-0-is-top planar buffer AstroT keeps.
        let px = (s.xpos.round().clamp(0.0, w.saturating_sub(1) as f64)) as usize;
        let py_bottom = (s.ypos.round().clamp(0.0, h.saturating_sub(1) as f64)) as usize;
        let py = h.saturating_sub(1).saturating_sub(py_bottom);
        let peak = f64::from(blurred2[py * w + px]);
        if peak > max_peak {
            max_peak = peak;
        }
        sum_bg += bg_median;
        let flux = if s.mag < 90.0 { 10f64.powf(-0.4 * s.mag) } else { 0.0 };
        sum_flux += flux;

        let fwhm = s.fwhmx;
        sum_fwhm += fwhm;
        sum_sq_fwhm += fwhm * fwhm;
        valid.push(fwhm);
        min_fwhm = min_fwhm.min(fwhm);
        max_fwhm = max_fwhm.max(fwhm);

        let mut round = if s.fwhmx > 0.0 { s.fwhmy / s.fwhmx } else { 0.0 };
        if round > 1.0 {
            round = 1.0 / round;
        }
        sum_round += round;
        sum_sq_round += round * round;
        min_round = min_round.min(round);
        max_round = max_round.max(round);

        sum_rmse += s.rmse;
        if s.rmse > 0.0 && s.rmse < best_rmse {
            best_rmse = s.rmse;
            best_idx = Some(i);
        }
    }

    let n = valid.len() as f64;
    crate::parx::sort_total64(&mut valid[..]);
    let mid = valid.len() / 2;
    out.median_fwhm = if valid.len() % 2 == 0 { 0.5 * (valid[mid - 1] + valid[mid]) } else { valid[mid] };
    out.mean_fwhm = sum_fwhm / n;
    out.stddev_fwhm = (sum_sq_fwhm / n - out.mean_fwhm * out.mean_fwhm).max(0.0).sqrt();
    out.min_fwhm = min_fwhm;
    out.max_fwhm = max_fwhm;
    out.mean_roundness = sum_round / n;
    out.stddev_roundness = (sum_sq_round / n - out.mean_roundness * out.mean_roundness).max(0.0).sqrt();
    out.min_roundness = min_round;
    out.max_roundness = max_round;
    out.mean_rmse = sum_rmse / n;
    out.mean_background = sum_bg / n;
    out.mean_flux = sum_flux / n;
    out.max_peak = max_peak;

    if let Some(i) = best_idx {
        out.best_profile = "Gaussian".to_string();
        out.best_fwhm = stars[i].fwhmx;
        out.best_flux = if stars[i].mag < 90.0 { 10f64.powf(-0.4 * stars[i].mag) } else { 0.0 };
    }
    (out, PanelStatus::Complete)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    /// A dark frame with a deterministic quasi-Gaussian star at the centre.
    fn synthetic_frame() -> Image {
        let w = 64usize;
        let h = 64usize;
        let mut data = vec![0.02f32; w * h];
        let sigma = 2.0f32;
        let (cx, cy) = (32.0f32, 30.0f32);
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                data[y * w + x] = 0.02 + 0.7 * (-(dx * dx + dy * dy) / (2.0 * sigma * sigma)).exp();
            }
        }
        Image::from_planar(w, h, 1, data).unwrap()
    }

    #[test]
    fn the_stats_panel_measures_a_known_star_like_tstar() {
        let mut engine = crate::Engine::new();
        let img = synthetic_frame();
        engine.image = Some(img.clone());
        let (stats, status) = tstar_panel_stats(&engine, &img);
        assert_eq!(status, PanelStatus::Complete, "one star must be fitted");
        assert_eq!(stats.stars_count, 1, "fast count must see the single star");
        assert_eq!(stats.fitted_count, 1);
        // FWHM of a Gaussian = 2.3548 * sigma and the synthetic star has sigma 2.0 px.
        assert!((stats.mean_fwhm - 2.3548 * 2.0).abs() < 0.3, "FWHM off: {}", stats.mean_fwhm);
        assert!((stats.mean_roundness - 1.0).abs() < 0.1, "roundness off: {}", stats.mean_roundness);

        // Two sigma-2 Gaussians convolve to half the raw star amplitude (0.7/2 + bg).
        assert!(stats.max_peak > 0.25 && stats.max_peak < 0.5, "blurred peak off: {}", stats.max_peak);
        assert!(stats.mean_background > 0.0, "background from the subsampled positive median");
        assert!(stats.global_median > 0.01 && stats.global_median < 0.1);
        assert_eq!(stats.best_profile, "Gaussian");
    }

    #[test]
    fn an_empty_frame_reports_no_stars() {
        let engine = crate::Engine::new();
        let img = Image::from_planar(32, 32, 1, vec![0.0f32; 32 * 32]).unwrap();
        let (stats, status) = tstar_panel_stats(&engine, &img);
        assert_eq!(status, PanelStatus::NoStars);
        assert_eq!(stats.stars_count, 0);
        assert_eq!(stats.best_profile, "N/A");
    }

    #[test]
    fn noise_estimate_matches_the_reference_formula() {
        // Two interleaved rows of ±1 alternating values give stdev per row and
        // noise = stdev / sqrt(2) after sigma-clipping nothing out.
        let w = 10usize;
        let h = 3usize;
        let data: Vec<f32> = (0..w * h).map(|i| if i % 2 == 0 { 1.0 } else { -1.0 }).collect();
        let noise = tstar_compute_noise(&data, w, h);
        let diffs: Vec<f64> = (0..w - 1).map(|x| if x % 2 == 0 { 2.0 } else { -2.0 }).collect();
        let mean: f64 = diffs.iter().sum::<f64>() / diffs.len() as f64;
        let var: f64 = diffs.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (diffs.len() - 1) as f64;
        let expect = var.sqrt() * 0.70710678;
        assert!((noise - expect).abs() < 1e-9, "noise {noise} expected {expect}");
    }

    #[test]
    fn a_sharp_star_outweights_the_galaxy_background_warning_zone() {
        // The threshold is median+5*noise of the luminance; on a 64x64 frame
        // with one bright, tight star both the fast count and the fit succeed.
        let engine = crate::Engine::new();
        let img = synthetic_frame();
        let (stats, _status) = tstar_panel_stats(&engine, &img);
        assert!(stats.mean_fwhm > 1.0, "fitted FWHM should exceed the colour floor");
        assert!(stats.median_fwhm > 0.0);
        let _ = &img;
    }
}
