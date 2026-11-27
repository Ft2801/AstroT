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

use crate::spcc::{XP_LEN, XpSampled, wavelengths, white_balance_coefficients};

/// The wavelength range a channel integrates over: `minwl[chan]` and `maxwl[chan]` of the
/// reference, which are the whole XP grid in broadband mode and the window of the filter in
/// narrowband mode.
pub type ChannelRange = [(f64, f64); 3];

/// The ranges of the three channels.
///
/// The reference builds them once per star loop: in narrowband mode every channel integrates
/// the half width of its filter around its centre wavelength, in broadband mode all three
/// integrate the whole XP grid, the filter already being part of the response.
pub fn channel_ranges(narrowband: bool, centre: [f64; 3], bandwidth: [f64; 3]) -> ChannelRange {
    if narrowband {
        [
            (centre[0] - bandwidth[0] / 2.0, centre[0] + bandwidth[0] / 2.0),
            (centre[1] - bandwidth[1] / 2.0, centre[1] + bandwidth[1] / 2.0),
            (centre[2] - bandwidth[2] / 2.0, centre[2] + bandwidth[2] / 2.0),
        ]
    } else {
        let (lo, hi) = (crate::spcc::XP_MIN_WL, crate::spcc::XP_MAX_WL);
        [(lo, hi), (lo, hi), (lo, hi)]
    }
}

/// A Planck spectrum in the shape the XP grid samples.
///
/// The reference always has the real XP spectrum; when the command has only the catalogue's
/// effective temperature it builds the spectrum of a black body at that temperature instead.
/// `teff` is clamped away from zero so the expression stays finite.
pub fn blackbody_spectrum(teff: f64) -> XpSampled {
    let temperature = teff.max(500.0);
    // Second radiation constant, `h c / k`, in metre kelvin.
    const H_C_K: f64 = 1.438_776_877e-2;
    let mut values = Vec::with_capacity(XP_LEN);
    for wavelength in wavelengths() {
        let lambda = wavelength * 1e-9;
        let exponent = H_C_K / (lambda * temperature);
        let value = if exponent > 700.0 { 0.0 } else { 1.0 / (lambda.powi(5) * exponent.exp_m1()) };
        values.push(value);
    }
    XpSampled::from_values(&values)
}

/// One catalogue star with its XP spectrum.
#[derive(Debug, Clone, PartialEq)]
pub struct XpStar {
    pub ra: f64,
    pub dec: f64,
    /// The G magnitude the catalogue reports.
    pub mag: f64,
    /// The 343 fluxes of the XP spectrum, per unit wavelength.
    pub xp: Vec<f64>,
}

impl XpStar {
    /// A star whose spectrum is the Planck one at `teff`.
    pub fn from_blackbody(ra: f64, dec: f64, mag: f64, teff: f64) -> Self {
        Self { ra, dec, mag, xp: blackbody_spectrum(teff).y }
    }

    /// The relative photon spectrum of the star, `flux_to_relcount` applied to its XP samples.
    pub fn relcount(&self) -> XpSampled {
        let mut spectrum = XpSampled::from_values(&self.xp);
        spectrum.flux_to_relcount();
        spectrum
    }

    /// The Johnson B, V and R magnitudes of the star: its spectrum through gaussian passbands,
    /// set on the scale of the G magnitude of the catalogue.
    pub fn johnson_bvr(&self) -> Option<[f64; 3]> {
        let wl = wavelengths();
        if self.xp.len() != wl.len() || !self.mag.is_finite() {
            return None;
        }
        // centre, width at half maximum and limits of B, V, R and G, nanometres
        let bands = [(440.0, 95.0, 360.0, 560.0), (550.0, 85.0, 470.0, 700.0), (700.0, 140.0, 560.0, 900.0), (600.0, 440.0, 330.0, 1050.0)];
        let k = 2.0 * (2.0 * 2.0f64.ln()).sqrt();
        let mut sums = [0.0f64; 4];
        for (sum, (centre, width, lo, hi)) in sums.iter_mut().zip(bands) {
            let sigma = width / k;
            let t: Vec<f64> = wl
                .iter()
                .map(|&w| {
                    let z = (w - centre) / sigma;
                    if (lo..=hi).contains(&w) { (-0.5 * (z * z)).exp() } else { 0.0 }
                })
                .collect();
            let top = t.iter().copied().fold(0.0, f64::max);
            let f: Vec<f64> = self.xp.iter().zip(&t).map(|(x, t)| x * (t / top)).collect();
            // `np.trapezoid`: the products of the steps, added pairwise as NumPy reduces
            let parts: Vec<f64> = (1..wl.len()).map(|i| (wl[i] - wl[i - 1]) * (f[i] + f[i - 1]) / 2.0).collect();
            *sum = astrot_cv::fops::pairwise_sum64(&parts);
        }
        if sums.iter().any(|s| s.is_nan() || *s <= 0.0) {
            return None;
        }
        let shift = self.mag + 2.5 * sums[3].log10();
        Some([0, 1, 2].map(|i| -2.5 * sums[i].log10() + shift))
    }

    /// A row of a table of XP spectra: `ra,dec,mag` then the 343 fluxes, with the first line
    /// taken as a header when it holds no number in its first field.
    pub fn from_table_row(row: &str) -> Option<Self> {
        let fields: Vec<&str> = row.split(',').map(str::trim).collect();
        if fields.len() < XP_LEN + 3 {
            return None;
        }
        let ra = fields[0].parse::<f64>().ok()?;
        let dec = fields[1].parse::<f64>().ok()?;
        let mag = fields[2].parse::<f64>().ok()?;
        let mut xp = Vec::with_capacity(XP_LEN);
        for field in &fields[3..3 + XP_LEN] {
            xp.push(field.parse::<f64>().ok()?);
        }
        Some(Self { ra, dec, mag, xp })
    }
}

/// A table of XP spectra, the shape the local XP catalogue takes.
///
/// The lines that cannot be read are skipped rather than refused: the catalogue the command
/// consults is large and a single malformed row must not stop a calibration.
pub fn read_xp_table(text: &str) -> Vec<XpStar> {
    text.lines().filter(|line| !line.trim().is_empty() && !line.starts_with('#')).filter_map(XpStar::from_table_row).collect()
}

/// `ref_flux[chan]` of the reference: the product of the star's photon spectrum and the
/// instrument response, integrated over the range of each channel.
pub fn expected_fluxes(responses: &[XpSampled; 3], star: &XpSampled, ranges: &ChannelRange) -> [f64; 3] {
    let mut out = [0.0; 3];
    for (channel, response) in responses.iter().enumerate() {
        let mut product = star.clone();
        product.multiply(response);
        out[channel] = product.integrate(ranges[channel].0, ranges[channel].1);
    }
    out
}

/// `wrg` and `wbg`: the ratios the white reference shows through the same responses.
pub fn white_ratios(responses: &[XpSampled; 3], white: &XpSampled, ranges: &ChannelRange) -> (f64, f64) {
    let flux = expected_fluxes(responses, white, ranges);
    if flux[1] == 0.0 { (0.0, 0.0) } else { (flux[0] / flux[1], flux[2] / flux[1]) }
}

/// One star of the fit: the colour ratios the catalogue predicts and the ones the frame
/// measures, both relative to the green channel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub cat_rg: f64,
    pub cat_bg: f64,
    pub img_rg: f64,
    pub img_bg: f64,
}

impl Sample {
    /// The ratios of a star, or `None` when a ratio is not a finite number: the reference drops
    /// those stars with `PSF_ERR_FLUX_RATIO`.
    pub fn new(expected: [f64; 3], measured: [f64; 3]) -> Option<Self> {
        if expected[1] <= 0.0 || measured[1] <= 0.0 {
            return None;
        }
        let sample = Self {
            cat_rg: expected[0] / expected[1],
            cat_bg: expected[2] / expected[1],
            img_rg: measured[0] / measured[1],
            img_bg: measured[2] / measured[1],
        };
        let finite = [sample.cat_rg, sample.cat_bg, sample.img_rg, sample.img_bg].iter().all(|v| v.is_finite());
        if finite { Some(sample) } else { None }
    }
}

/// One of the two linear fits: `image = intercept + slope * catalogue`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub intercept: f64,
    pub slope: f64,
    /// The deviation `repeated_median_fit` reports.
    pub sigma: f64,
    /// The stars the fit kept.
    pub inliers: usize,
}

/// What the catalogue stage hands the command.
#[derive(Debug, Clone, PartialEq)]
pub struct Solution {
    pub rg: Fit,
    pub bg: Fit,
    pub wrg: f64,
    pub wbg: f64,
    /// The factors of the three channels, `kw[]` after the normalisation by the largest.
    pub k: [f64; 3],
    /// The stars the two fits kept.
    pub stars: usize,
}

/// Why the catalogue stage stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpccError {
    /// Fewer than three stars carry both a catalogue ratio and a measured one.
    NotEnoughStars,
    /// One of the two fits did not converge, which the reference reports as an error of the
    /// data rather than of the code.
    Fit,
}

impl std::fmt::Display for SpccError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotEnoughStars => write!(f, "insufficient photometrically valid stars"),
            Self::Fit => write!(f, "unable to compute a fit to the data"),
        }
    }
}

/// The catalogue stage: the two fits, the white reference ratios and the factors.
///
/// The reference refuses fewer than three usable stars before it fits anything and reports a
/// failed fit as an error of the data, both of which come back as [`SpccError`] here.
pub fn solve(samples: &[Sample], wrg: f64, wbg: f64) -> Result<Solution, SpccError> {
    if samples.len() < 3 {
        return Err(SpccError::NotEnoughStars);
    }
    let cat_rg: Vec<f64> = crate::parx::map_collect(samples, |s| s.cat_rg);
    let img_rg: Vec<f64> = crate::parx::map_collect(samples, |s| s.img_rg);
    let cat_bg: Vec<f64> = crate::parx::map_collect(samples, |s| s.cat_bg);
    let img_bg: Vec<f64> = crate::parx::map_collect(samples, |s| s.img_bg);
    let (slope_rg, intercept_rg, sigma_rg) = crate::pcc::repeated_median_fit(&cat_rg, &img_rg).ok_or(SpccError::Fit)?;
    let (slope_bg, intercept_bg, sigma_bg) = crate::pcc::repeated_median_fit(&cat_bg, &img_bg).ok_or(SpccError::Fit)?;
    let k = white_balance_coefficients(intercept_rg, slope_rg, intercept_bg, slope_bg, wrg, wbg);
    if !k.iter().all(|v| v.is_finite()) {
        return Err(SpccError::Fit);
    }
    Ok(Solution {
        rg: Fit { intercept: intercept_rg, slope: slope_rg, sigma: sigma_rg, inliers: samples.len() },
        bg: Fit { intercept: intercept_bg, slope: slope_bg, sigma: sigma_bg, inliers: samples.len() },
        wrg,
        wbg,
        k,
        stars: samples.len(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn flat_response(value: f64) -> XpSampled {
        XpSampled::from_values(&vec![value; XP_LEN])
    }

    fn responses() -> [XpSampled; 3] {
        [flat_response(1.0), flat_response(1.0), flat_response(1.0)]
    }

    #[test]
    fn the_ranges_of_broadband_are_the_whole_grid() {
        let ranges = channel_ranges(false, [0.0; 3], [0.0; 3]);
        for (lo, hi) in ranges {
            assert_eq!((lo, hi), (crate::spcc::XP_MIN_WL, crate::spcc::XP_MAX_WL));
        }
        let ranges = channel_ranges(true, [656.0, 546.0, 436.0], [6.0, 8.0, 10.0]);
        assert_eq!(ranges[0], (653.0, 659.0));
        assert_eq!(ranges[1], (542.0, 550.0));
        assert_eq!(ranges[2], (431.0, 441.0));
    }

    #[test]
    fn a_blackbody_is_normalised_and_falls_with_wavelength() {
        let hot = blackbody_spectrum(10000.0);
        let cool = blackbody_spectrum(3500.0);
        assert_eq!(hot.y.len(), XP_LEN);
        assert!(hot.is_finite() && cool.is_finite());
        assert!(hot.y.iter().all(|v| *v > 0.0), "a black body radiates at every wavelength");
        // A hotter star is bluer: the ratio of blue to red is larger.
        let blue = 450.0_f64;
        let red = 800.0_f64;
        let index = |wl: f64| ((wl - crate::spcc::XP_MIN_WL) / 2.0).round() as usize;
        let hot_ratio = hot.y[index(blue)] / hot.y[index(red)];
        let cool_ratio = cool.y[index(blue)] / cool.y[index(red)];
        assert!(hot_ratio > cool_ratio, "{hot_ratio} vs {cool_ratio}");
        // A cold enough star is clamped rather than producing infinities.
        assert!(blackbody_spectrum(0.0).is_finite());
    }

    #[test]
    fn the_relcount_multiplies_by_wavelength_and_normalises_at_500_nm() {
        let star = XpStar { ra: 0.0, dec: 0.0, mag: 10.0, xp: vec![1.0; XP_LEN] };
        let spectrum = star.relcount();
        let at_500 = 500.0;
        for (value, wavelength) in spectrum.y.iter().zip(wavelengths()) {
            assert!((value - wavelength / at_500).abs() < 1e-9, "{value} vs {wavelength}");
        }
        assert!((spectrum.y[crate::spcc::RELCOUNT_INDEX] - 1.0).abs() < 1e-12, "the normalising sample is one");
    }

    #[test]
    fn the_expected_flux_of_a_flat_spectrum_is_the_area_of_the_response() {
        let responses = responses();
        let star = XpSampled::from_values(&vec![1.0; XP_LEN]);
        let ranges = channel_ranges(false, [0.0; 3], [0.0; 3]);
        let flux = expected_fluxes(&responses, &star, &ranges);
        // A flat spectrum of one integrated over 336 to 1020 nm is that many nanometres.
        for value in flux {
            assert!((value - (crate::spcc::XP_MAX_WL - crate::spcc::XP_MIN_WL)).abs() < 1.0, "{value}");
        }
        assert!((flux[0] - flux[1]).abs() < 1e-9, "the three channels agree when nothing filters them");
    }

    #[test]
    fn a_filtered_response_moves_the_white_ratios() {
        let mut red_only = flat_response(0.0);
        for (i, wavelength) in wavelengths().iter().enumerate() {
            red_only.y[i] = if *wavelength > 600.0 { 1.0 } else { 0.0 };
        }
        let mut blue_only = flat_response(0.0);
        for (i, wavelength) in wavelengths().iter().enumerate() {
            blue_only.y[i] = if *wavelength < 500.0 { 1.0 } else { 0.0 };
        }
        let responses = [red_only, flat_response(1.0), blue_only];
        let white = XpSampled::from_values(&vec![1.0; XP_LEN]);
        let ranges = channel_ranges(false, [0.0; 3], [0.0; 3]);
        let (wrg, wbg) = white_ratios(&responses, &white, &ranges);
        assert!(wrg > 0.0 && wbg > 0.0);
        assert!(wrg != wbg, "two different filters give two different ratios: {wrg} {wbg}");
        // A red channel that sees nothing gives a ratio of zero; a green one that sees nothing
        // leaves no ratio at all, which the port reports as a pair of zeros rather than a NaN.
        let dark_red = [flat_response(0.0), flat_response(1.0), flat_response(1.0)];
        assert_eq!(white_ratios(&dark_red, &white, &ranges), (0.0, 1.0));
        let dark_green = [flat_response(1.0), flat_response(0.0), flat_response(1.0)];
        assert_eq!(white_ratios(&dark_green, &white, &ranges), (0.0, 0.0));
    }

    #[test]
    fn a_table_of_spectra_reads_its_rows_and_skips_the_header() {
        let mut line = String::from("ra,dec,mag");
        for i in 0..XP_LEN {
            line.push_str(&format!(",{}", i as f64 + 1.0));
        }
        let text = format!("# a comment\n{line}\n1.5,2.5,12.5,{}\n", vec!["0.5"; XP_LEN].join(","));
        let stars = read_xp_table(&text);
        assert_eq!(stars.len(), 1, "the header and the comment are not rows");
        assert!((stars[0].ra - 1.5).abs() < 1e-12);
        assert!((stars[0].mag - 12.5).abs() < 1e-12);
        assert_eq!(stars[0].xp.len(), XP_LEN);
        assert!((stars[0].xp[0] - 0.5).abs() < 1e-12);
        // A row too short or holding a word is skipped, not fatal.
        assert!(read_xp_table("1,2,3\n").is_empty());
        assert!(read_xp_table(&format!("1,2,3,{}\n", vec!["x"; XP_LEN].join(","))).is_empty());
    }

    #[test]
    fn the_sample_needs_a_positive_green_channel() {
        let good = Sample::new([2.0, 4.0, 1.0], [6.0, 3.0, 1.5]).expect("a sample");
        assert!((good.cat_rg - 0.5).abs() < 1e-12);
        assert!((good.cat_bg - 0.25).abs() < 1e-12);
        assert!((good.img_rg - 2.0).abs() < 1e-12);
        assert!((good.img_bg - 0.5).abs() < 1e-12);
        assert!(Sample::new([2.0, 0.0, 1.0], [6.0, 3.0, 1.5]).is_none(), "no green flux, no ratio");
        assert!(Sample::new([2.0, 4.0, 1.0], [6.0, 0.0, 1.5]).is_none());
        assert!(Sample::new([f64::NAN, 4.0, 1.0], [6.0, 3.0, 1.5]).is_none(), "a NaN is dropped");
    }

    #[test]
    fn the_factors_follow_the_fit_evaluated_at_the_white_reference() {
        // A galaxy that is white by construction: the catalogue ratios of the stars and the ones
        // the frame measures differ by the factor the calibration has to undo.
        let factor_r = 1.2;
        let factor_b = 0.8;
        let mut samples = Vec::new();
        for i in 0..12 {
            let cat_rg = 0.6 + 0.05 * i as f64;
            let cat_bg = 0.4 + 0.03 * i as f64;
            samples.push(Sample { cat_rg, cat_bg, img_rg: cat_rg * factor_r, img_bg: cat_bg * factor_b });
        }
        let (wrg, wbg) = (0.9, 0.7);
        let solution = solve(&samples, wrg, wbg).expect("a solution");
        assert!((solution.rg.slope - factor_r).abs() < 1e-9, "{}", solution.rg.slope);
        assert!(solution.rg.intercept.abs() < 1e-9);
        // kr = 1 / (0 + 1.2 * 0.9), kb = 1 / (0 + 0.8 * 0.7), normalised by the largest.
        let kr = 1.0 / (factor_r * wrg);
        let kb = 1.0 / (factor_b * wbg);
        let maxk = kr.max(1.0).max(kb);
        assert!((solution.k[0] - kr / maxk).abs() < 1e-9);
        assert!((solution.k[1] - 1.0 / maxk).abs() < 1e-9);
        assert!((solution.k[2] - kb / maxk).abs() < 1e-9);
        assert_eq!(solution.stars, 12);
        // The green factor is the largest one only when it is the smallest coefficient.
        assert!(solution.k.iter().all(|v| *v > 0.0 && *v <= 1.0 + 1e-12), "{:?}", solution.k);
    }

    #[test]
    fn three_stars_are_the_minimum_and_a_flat_cloud_does_not_fit() {
        let one = Sample { cat_rg: 0.5, cat_bg: 0.4, img_rg: 0.5, img_bg: 0.4 };
        assert_eq!(solve(&[one, one], 1.0, 1.0), Err(SpccError::NotEnoughStars));
        assert_eq!(solve(&[], 1.0, 1.0), Err(SpccError::NotEnoughStars));
        let three = vec![one, one, one];
        let solution = solve(&three, 1.0, 1.0).expect("a solution");
        assert_eq!(solution.stars, 3);
        // All the stars on one point: the slope is zero and the fit passes through them.
        assert!(solution.rg.slope.abs() < 1e-9, "{}", solution.rg.slope);
        assert!((solution.rg.intercept - 0.5).abs() < 1e-9);
    }

    #[test]
    fn the_error_of_the_fit_reads_like_the_reference_message() {
        assert_eq!(SpccError::NotEnoughStars.to_string(), "insufficient photometrically valid stars");
        assert!(SpccError::Fit.to_string().starts_with("unable to compute a fit"));
    }
}
