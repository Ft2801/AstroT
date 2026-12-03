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
// -----------------------------------------------------------------------------
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

//! The PSF weighting terms of Siril 1.5 (`registration/global.c`, `algos/star_finder.c`): from
//! the stars of an image matched with those of the reference, the median ratio of the fitted
//! fluxes and the median ratio of the amplitudes, both divided by the background noise of the
//! image. The stacking weighs an image by `psf_flux * psf_mean_flux` (PSF signal weight) or by
//! `psf_flux^2` (PSF SNR).

use std::cmp::Ordering;

use crate::atpmatch::{Transformation, star_match_with_retries};
use crate::psf::PsfStar;

/// `PSF_WEIGHT_MIN_PAIRS`: the pairs needed for the terms to be meaningful.
pub const PSF_WEIGHT_MIN_PAIRS: usize = 10;

/// `psf_model_flux`: the integral of the fitted Gaussian, `A 2 pi sx sy`.
pub fn psf_model_flux(s: &PsfStar) -> f64 {
    let k = 0.5 / (2.0 * 2f64.ln()).sqrt(); // sigma / FWHM
    s.a * 2.0 * std::f64::consts::PI * (k * s.fwhmx) * (k * s.fwhmy)
}

/// `psf_signal_ratios`: the median ratios of the fitted fluxes and of the amplitudes between the
/// pairs `(index in stars, index in ref_stars)`, the stars saturated in either image left out.
/// The number of pairs used, the flux ratio and the amplitude ratio.
pub fn psf_signal_ratios(stars: &[PsfStar], ref_stars: &[PsfStar], pairs: &[(i32, i32)]) -> (usize, f64, f64) {
    let mut fr = Vec::with_capacity(pairs.len());
    let mut pr = Vec::with_capacity(pairs.len());
    for &(i, r) in pairs {
        let (Some(s), Some(r)) = (stars.get(i as usize), ref_stars.get(r as usize)) else { continue };
        if s.has_saturated || r.has_saturated {
            continue;
        }
        let (fs, fref) = (psf_model_flux(s), psf_model_flux(r));
        // Keep non-positive and unordered values (NaN) out of the ratios.
        if [fs, fref, s.a, r.a].iter().any(|value| value.partial_cmp(&0.0) != Some(Ordering::Greater)) {
            continue;
        }
        fr.push(fs / fref);
        pr.push(s.a / r.a);
    }
    if fr.is_empty() {
        return (0, 0.0, 0.0);
    }
    let n = fr.len();
    (n, astrot_stats::robust::quickmedian_f64(&mut fr), astrot_stats::robust::quickmedian_f64(&mut pr))
}

/// `compute_psf_terms`: `(psf_flux, psf_mean_flux)` of an image from its pairs with the
/// reference and its background noise; zero when there are too few pairs or no noise.
pub fn compute_psf_terms(stars: &[PsfStar], ref_stars: &[PsfStar], pairs: &[(i32, i32)], noise: f64) -> (f32, f32) {
    if pairs.len() < PSF_WEIGHT_MIN_PAIRS || noise.partial_cmp(&0.0) != Some(Ordering::Greater) {
        return (0.0, 0.0);
    }
    let (used, flux_ratio, peak_ratio) = psf_signal_ratios(stars, ref_stars, pairs);
    if used >= PSF_WEIGHT_MIN_PAIRS { ((flux_ratio / noise) as f32, (peak_ratio / noise) as f32) } else { (0.0, 0.0) }
}

/// `reference_psf_terms`: the reference matched with itself, `1 / noise` for both terms.
pub fn reference_psf_terms(noise: f64) -> (f32, f32) {
    if noise.partial_cmp(&0.0) != Some(Ordering::Greater) {
        return (0.0, 0.0);
    }
    let t = (1.0 / noise) as f32;
    (t, t)
}

/// `match_psf_terms`: the terms of an image whose stars were not matched for its registration
/// (the 2-pass registration), from a match of its own with the reference.
pub fn match_psf_terms(stars: &[PsfStar], ref_stars: &[PsfStar], ttype: Transformation, noise: f64) -> (f32, f32) {
    if stars.len() < 3 || ref_stars.len() < 3 {
        return (0.0, 0.0);
    }
    match star_match_with_retries(ref_stars, stars, ttype).0 {
        Some((_, pairs)) => compute_psf_terms(stars, ref_stars, &pairs, noise),
        None => (0.0, 0.0),
    }
}

/// `psf_weight`: the PSF signal weight `psf_flux * psf_mean_flux` or the PSF SNR `psf_flux^2`.
pub fn psf_weight(psf_flux: f64, psf_mean_flux: f64, signal_weight: bool) -> f64 {
    if signal_weight { psf_flux * psf_mean_flux } else { psf_flux * psf_flux }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::psf::Profile;

    fn star(a: f64, fwhm: f64) -> PsfStar {
        PsfStar {
            profile: Profile::Gaussian,
            b: 0.0,
            a,
            x0: 0.0,
            y0: 0.0,
            beta: -1.0,
            sx: 0.0,
            sy: 0.0,
            fwhmx: fwhm,
            fwhmy: fwhm,
            angle: 0.0,
            mag: 0.0,
            rmse: 0.0,
            xpos: 0.0,
            ypos: 0.0,
            layer: 0,
            sat: 1.0,
            r: 0,
            has_saturated: false,
            fwhmx_arcsec: -1.0,
            fwhmy_arcsec: -1.0,
            ra: 0.0,
            dec: 0.0,
        }
    }

    #[test]
    fn the_terms_are_the_median_ratios_over_the_noise() {
        let refs: Vec<PsfStar> = (0..12).map(|i| star(1.0 + i as f64, 3.0)).collect();
        let stars: Vec<PsfStar> = (0..12).map(|i| star(0.5 * (1.0 + i as f64), 3.0)).collect();
        let pairs: Vec<(i32, i32)> = (0..12).map(|i| (i, i)).collect();
        let (f, m) = compute_psf_terms(&stars, &refs, &pairs, 0.01);
        assert!((f - 50.0).abs() < 1e-3 && (m - 50.0).abs() < 1e-3, "{f} {m}");
        assert_eq!(compute_psf_terms(&stars, &refs, &pairs[..9], 0.01), (0.0, 0.0), "too few pairs");
        assert_eq!(compute_psf_terms(&stars, &refs, &pairs, 0.0), (0.0, 0.0), "no noise");
        assert_eq!(compute_psf_terms(&stars, &refs, &pairs, f64::NAN), (0.0, 0.0), "unordered noise");
        assert_eq!(reference_psf_terms(0.5), (2.0, 2.0));
        assert_eq!(reference_psf_terms(f64::NAN), (0.0, 0.0), "unordered noise");
        let mut invalid = stars.clone();
        invalid[0].a = f64::NAN;
        assert_eq!(psf_signal_ratios(&invalid, &refs, &pairs).0, 11, "unordered stellar values are skipped");
        assert_eq!(psf_weight(2.0, 3.0, true), 6.0);
        assert_eq!(psf_weight(2.0, 3.0, false), 4.0);
    }
}
