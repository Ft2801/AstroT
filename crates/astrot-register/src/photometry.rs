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

use crate::psf::{Matrix, PsfError, PsfStar};

/// `MIN_SKY`: the lowest number of background pixels for a valid photometry.
const MIN_SKY: usize = 5;
/// `hampel_a`.
const HAMPEL_A: f64 = 1.7;
/// `hampel_b`.
const HAMPEL_B: f64 = 3.4;
/// `hampel_c`.
const HAMPEL_C: f64 = 8.5;
/// `epsilon(x)`.
const EPSILON: f64 = 0.000_000_01;
/// `maxit`.
const MAXIT: usize = 50;

/// `hampel(x)`: the two-sided Hampel redescending psi function.
fn hampel(x: f64) -> f64 {
    if x >= 0.0 {
        if x < HAMPEL_A {
            return x;
        }
        if x < HAMPEL_B {
            return HAMPEL_A;
        }
        if x < HAMPEL_C {
            return HAMPEL_A * (x - HAMPEL_C) / (HAMPEL_B - HAMPEL_C);
        }
    } else {
        if x > -HAMPEL_A {
            return x;
        }
        if x > -HAMPEL_B {
            return -HAMPEL_A;
        }
        if x > -HAMPEL_C {
            return HAMPEL_A * (x + HAMPEL_C) / (HAMPEL_B - HAMPEL_C);
        }
    }
    0.0
}

/// `dhampel(x)`: the derivative of [`hampel`].
fn dhampel(x: f64) -> f64 {
    if x >= 0.0 {
        if x < HAMPEL_A {
            return 1.0;
        }
        if x < HAMPEL_B {
            return 0.0;
        }
        if x < HAMPEL_C {
            return HAMPEL_A / (HAMPEL_B - HAMPEL_C);
        }
    } else {
        if x > -HAMPEL_A {
            return 1.0;
        }
        if x > -HAMPEL_B {
            return 0.0;
        }
        if x > -HAMPEL_C {
            return -HAMPEL_A / (HAMPEL_B - HAMPEL_C);
        }
    }
    0.0
}

/// `qmedD(n, a)`: the median by the Quick Median algorithm of Wirth, `a` partially sorted in
/// place. Element `n / 2` of an odd count, `n / 2 - 1` of an even one.
fn qmed_d(a: &mut [f64]) -> f64 {
    let n = a.len() as i64;
    let k = if n & 1 == 1 { n / 2 } else { n / 2 - 1 };
    let (mut l, mut r) = (0i64, n - 1);
    while l < r {
        let x = a[k as usize];
        let (mut i, mut j) = (l, r);
        loop {
            while a[i as usize] < x {
                i += 1;
            }
            while x < a[j as usize] {
                j -= 1;
            }
            if i <= j {
                a.swap(i as usize, j as usize);
                i += 1;
                j -= 1;
            }
            if i > j {
                break;
            }
        }
        if j < k {
            l = i;
        }
        if k < i {
            r = j;
        }
    }
    a[k as usize]
}

/// `robustmean(n, x, mean, stdev)`: the Hampel location and scale of `x`. `Ok((mean, stdev))`,
/// `Err(1)` when there is nothing to measure (`n < 1`).
pub fn robustmean(x: &[f64]) -> Result<(f64, f64), i32> {
    let n = x.len();
    if n < 1 {
        return Err(1);
    }
    if n == 1 {
        return Ok((x[0], 0.0));
    }
    let mut xx = x.to_vec();
    let mut a = qmed_d(&mut xx);
    crate::parx::each_mut_enum(&mut (xx)[..], |i, v| {
        *v = (x[i] - a).abs();
    });
    let s = qmed_d(&mut xx) / 0.6745;

    // Almost identical points on input.
    if s.abs() < EPSILON {
        let sum = x.iter().map(|v| (v - a) * (v - a)).sum::<f64>();
        return Ok((a, (sum / n as f64).sqrt()));
    }

    let (mut dt, mut it) = (0.0f64, 1usize);
    let c = s * s * n as f64 * n as f64 / (n as f64 - 1.0);
    while it <= MAXIT {
        let (mut sum1, mut sum2, mut sum3) = (0.0f64, 0.0f64, 0.0f64);
        for &v in x {
            let r = (v - a) / s;
            let psir = hampel(r);
            sum1 += psir;
            sum2 += dhampel(r);
            sum3 += psir * psir;
        }
        if sum2.abs() < EPSILON {
            break;
        }
        let d = s * sum1 / sum2;
        a += d;
        dt = c * sum3 / (sum2 * sum2);
        if it > 2 && (d * d < 1e-4 * dt || d.abs() < 10.0 * EPSILON) {
            break;
        }
        it += 1;
    }
    Ok((a, if dt > 0.0 { dt.sqrt() } else { 0.0 }))
}

/// The photometry settings (`struct phot_config`, `com.pref.phot_set`).
#[derive(Debug, Clone, PartialEq)]
pub struct PhotConfig {
    pub inner: f64,
    pub outer: f64,
    pub aperture: f64,
    pub force_radius: bool,
    pub auto_inner_factor: f64,
    pub auto_outer_factor: f64,
    pub auto_aperture_factor: f64,
    pub gain: f64,
    pub minval: f64,
    pub maxval: f64,
}

impl Default for PhotConfig {
    /// the engine's `com.pref.phot_set` as the session starts.
    fn default() -> Self {
        Self {
            inner: 20.0,
            outer: 30.0,
            aperture: 10.0,
            force_radius: true,
            auto_inner_factor: 4.2,
            auto_outer_factor: 6.3,
            auto_aperture_factor: 4.0,
            gain: 2.3,
            minval: -1500.0,
            maxval: 60000.0,
        }
    }
}

/// The measurement of one star (`struct photometry`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Photometry {
    pub mag: f64,
    pub s_mag: f64,
    pub snr: f64,
    pub valid: bool,
}

/// `getPhotometryData(z, psf, phot_set, verbose, error)`: the aperture photometry of the star
/// `psf` in the box `z`, or `None` with the reason and the message the engine logs when it is
/// verbose.
pub fn get_photometry_data(z: &Matrix, psf: &PsfStar, phot_set: &PhotConfig) -> (Option<Photometry>, PsfError, Option<String>) {
    let (width, height) = (z.cols, z.rows);
    let (xc, yc) = (psf.x0, psf.y0);
    if xc <= 0.0 || yc <= 0.0 || xc >= width as f64 || yc >= height as f64 {
        return (None, PsfError::OutOfWindow, None);
    }

    let (r1, r2) = (phot_set.inner, phot_set.outer);
    let app_radius = if phot_set.force_radius { phot_set.aperture } else { 0.5 * psf.fwhmx * phot_set.auto_aperture_factor };
    if app_radius >= r1 {
        let msg = if phot_set.force_radius {
            format!(
                "The aperture radius ({app_radius:.1}) must be smaller than the inner radius ({r1:.1}). Please update values in preferences or with setphot."
            )
        } else {
            format!(
                "Inner and outer radii are too small ({} required for inner). Please update values in preferences or with setphot.",
                round_to_int(app_radius)
            )
        };
        return (None, PsfError::InnerTooSmall, Some(msg));
    }

    // The bounding box of the outer radius around the star, pixel x centred on x + 0.5 as in
    // the PSF fit (Siril 1.5).
    let x1 = (xc - 0.5 - r2).floor().max(0.0) as i64;
    let x2 = ((xc - 0.5 + r2).ceil() as i64).min(width as i64 - 1);
    let y1 = (yc - 0.5 - r2).floor().max(0.0) as i64;
    let y2 = ((yc - 0.5 + r2).ceil() as i64).min(height as i64 - 1);
    let ndata = (y2 - y1 + 1) * (x2 - x1 + 1);
    if ndata <= 0 || x1 > x2 || y1 > y2 {
        return (None, PsfError::OutOfWindow, Some("An error occurred in your selection. Please make another selection.".into()));
    }

    let r1 = r1 * r1;
    let r2 = r2 * r2;
    let rmin_sq = (app_radius - 0.5) * (app_radius - 0.5);
    let (lo, hi) = (phot_set.minval, phot_set.maxval);
    let (mut area, mut area_sq, mut apmag) = (0.0f64, 0.0f64, 0.0f64);
    let mut sky: Vec<f64> = Vec::with_capacity(ndata as usize);
    let mut valid = true;
    let mut error = PsfError::None;

    for y in y1..=y2 {
        let dy = y as f64 + 0.5 - yc;
        let yp = dy * dy;
        for x in x1..=x2 {
            let dx = x as f64 + 0.5 - xc;
            let r = yp + dx * dx;
            let pixel = z.get(y as usize, x as usize);
            let in_range = pixel > lo && pixel < hi;
            let f = if r < rmin_sq { 1.0 } else { app_radius - r.sqrt() + 0.5 };
            if f > 0.0 {
                if in_range {
                    area += f;
                    area_sq += f * f;
                    apmag += pixel * f;
                } else {
                    valid = false;
                    error = PsfError::InvalidPixValue;
                }
            }
            // annulus: the pixels out of range are only left out
            if in_range && r < r2 && r > r1 {
                sky.push(pixel);
            }
        }
    }
    if area < 1.0 {
        return (None, PsfError::ApertureTooSmall, None);
    }
    if sky.len() < MIN_SKY {
        let msg = "Warning: There aren't enough pixels in the sky annulus. You need to make a larger selection.";
        return (None, PsfError::TooFewBgPix, Some(msg.into()));
    }
    let Ok((mean, stdev)) = robustmean(&sky) else {
        return (None, PsfError::MeanFailed, None);
    };

    let intensity = apmag - area * mean;
    let mut snr = 0.0f64;
    let s_mag = mag_err(intensity, area, area_sq, sky.len(), stdev, phot_set.gain, &mut snr);
    let mag = if intensity > 0.0 { get_magnitude(intensity) } else { 0.0 };
    if s_mag < 9.999 {
        if valid {
            error = PsfError::None;
        }
        (Some(Photometry { mag, s_mag, snr, valid }), error, None)
    } else {
        if error == PsfError::None {
            error = PsfError::InvalidStdError;
        }
        (Some(Photometry { mag, s_mag, snr: 0.0, valid: false }), error, None)
    }
}

/// `getMagnitude(intensity)`.
fn get_magnitude(intensity: f64) -> f64 {
    -2.5 * intensity.log10()
}

/// `getMagErr(intensity, area, area_sq, nsky, skysig, cvf, SNR)`: the error of the magnitude,
/// capped at 9.999, and the signal-to-noise ratio in decibels. `area` is the sum of the weights
/// of the aperture pixels, `area_sq` the sum of their squares; no signal gives 9.999.
fn mag_err(intensity: f64, area: f64, area_sq: f64, nsky: usize, skysig: f64, cvf: f64, snr: &mut f64) -> f64 {
    if intensity <= 0.0 {
        *snr = 0.0;
        return 9.999;
    }
    let skyvar = skysig * skysig;
    let sigsq = skyvar / nsky as f64;
    let err1 = area_sq * skyvar;
    let err2 = intensity / cvf;
    let err3 = sigsq * area * area;
    let noise = (err1 + err2 + err3).sqrt();
    *snr = 10.0 * (intensity / noise).log10();
    (1.0857 * noise / intensity).min(9.999)
}

/// `round_to_int(x)` (`src/core/proto.h`): the nearest integer, halves away from zero.
fn round_to_int(x: f64) -> i64 {
    let x = if x > f64::from(i32::MAX) - 0.5 {
        f64::from(i32::MAX) - 0.5
    } else if x < f64::from(i32::MIN) + 0.5 {
        f64::from(i32::MIN) + 0.5
    } else {
        x
    };
    let offset = if x >= 0.0 { 0.5 } else { -0.5 };
    (x + offset) as i64
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::psf::Profile;

    fn gauss(rows: usize, cols: usize, x0: f64, y0: f64, s: f64, a: f64, b: f64) -> Matrix {
        let mut data = Vec::with_capacity(rows * cols);
        for i in 0..rows {
            for j in 0..cols {
                let dx = j as f64 + 0.5 - x0;
                let dy = i as f64 + 0.5 - y0;
                data.push(b + a * (-(dx * dx + dy * dy) / (2.0 * s * s)).exp());
            }
        }
        Matrix { rows, cols, data }
    }

    /// A synthetic star: the magnitude is `-2.5 log10` of the flux above the sky.
    #[test]
    fn the_magnitude_of_a_known_star() {
        let z = gauss(80, 80, 40.0, 40.0, 2.0, 30000.0, 1000.0);
        let star = PsfStar {
            profile: Profile::Gaussian,
            b: 1000.0,
            a: 30000.0,
            x0: 40.0,
            y0: 40.0,
            beta: -1.0,
            sx: 2.0,
            sy: 2.0,
            fwhmx: 2.0 * 2.354_820_045_03,
            fwhmy: 2.0 * 2.354_820_045_03,
            angle: 0.0,
            mag: 0.0,
            rmse: 0.0,
            xpos: 0.0,
            ypos: 0.0,
            layer: 0,
            sat: 65535.0,
            r: 0,
            has_saturated: false,
            fwhmx_arcsec: -1.0,
            fwhmy_arcsec: -1.0,
            ra: 0.0,
            dec: 0.0,
        };
        let cfg = PhotConfig { minval: -2000.0, maxval: 70000.0, ..PhotConfig::default() };
        let (phot, err, msg) = get_photometry_data(&z, &star, &cfg);
        let phot = phot.expect("the photometry");
        assert_eq!(err, PsfError::None);
        assert!(msg.is_none(), "{msg:?}");
        assert!(phot.valid, "{phot:?}");
        // The flux of a Gaussian of amplitude A and width s is 2 pi A s^2, the sky is taken
        // away by the annulus: -2.5 log10(2 pi 30000 4).
        let expected = -2.5 * (2.0 * std::f64::consts::PI * 30000.0 * 4.0f64).log10();
        assert!((phot.mag - expected).abs() < 0.02, "{} vs {expected}", phot.mag);
        assert!(phot.snr > 20.0, "{}", phot.snr);
    }

    /// A box too small for the sky annulus has no photometry, and a star outside it has none
    /// either.
    #[test]
    fn a_star_without_sky_has_no_photometry() {
        let z = gauss(10, 10, 5.0, 5.0, 2.0, 30000.0, 1000.0);
        let mut star = PsfStar {
            profile: Profile::Gaussian,
            b: 1000.0,
            a: 30000.0,
            x0: 5.0,
            y0: 5.0,
            beta: -1.0,
            sx: 2.0,
            sy: 2.0,
            fwhmx: 4.7,
            fwhmy: 4.7,
            angle: 0.0,
            mag: 0.0,
            rmse: 0.0,
            xpos: 0.0,
            ypos: 0.0,
            layer: 0,
            sat: 65535.0,
            r: 0,
            has_saturated: false,
            fwhmx_arcsec: -1.0,
            fwhmy_arcsec: -1.0,
            ra: 0.0,
            dec: 0.0,
        };
        let (phot, err, msg) = get_photometry_data(&z, &star, &PhotConfig::default());
        assert!(phot.is_none());
        assert_eq!(err, PsfError::TooFewBgPix);
        assert!(msg.unwrap().contains("enough pixels"));

        star.x0 = 0.0;
        assert_eq!(get_photometry_data(&z, &star, &PhotConfig::default()).1, PsfError::OutOfWindow);
    }

    /// A pixel outside the valid range makes the measurement invalid but not absent.
    #[test]
    fn a_pixel_out_of_range_invalidates_the_measurement() {
        let z = gauss(80, 80, 40.0, 40.0, 2.0, 30000.0, 1000.0);
        let star = PsfStar {
            profile: Profile::Gaussian,
            b: 1000.0,
            a: 30000.0,
            x0: 40.0,
            y0: 40.0,
            beta: -1.0,
            sx: 2.0,
            sy: 2.0,
            fwhmx: 4.7,
            fwhmy: 4.7,
            angle: 0.0,
            mag: 0.0,
            rmse: 0.0,
            xpos: 0.0,
            ypos: 0.0,
            layer: 0,
            sat: 65535.0,
            r: 0,
            has_saturated: false,
            fwhmx_arcsec: -1.0,
            fwhmy_arcsec: -1.0,
            ra: 0.0,
            dec: 0.0,
        };
        // The core of the star is above the ceiling.
        let cfg = PhotConfig { maxval: 20000.0, ..PhotConfig::default() };
        let (phot, err, _) = get_photometry_data(&z, &star, &cfg);
        assert!(!phot.unwrap().valid);
        assert_eq!(err, PsfError::InvalidPixValue);
    }

    /// The robust mean of a sample with outliers: the Hampel estimate, not the plain one.
    #[test]
    fn the_robust_mean_ignores_the_outliers() {
        let mut x: Vec<f64> = (0..100).map(|i| (i as f64 * 0.37).sin() * 3.0 + 100.0).collect();
        for v in x.iter_mut().step_by(10) {
            *v = 5000.0;
        }
        let (mean, stdev) = robustmean(&x).expect("a mean");
        assert!((mean - 100.0).abs() < 1.0, "{mean}");
        assert!(stdev > 0.0 && stdev < 10.0, "{stdev}");
        assert_eq!(robustmean(&[7.0]), Ok((7.0, 0.0)));
        assert_eq!(robustmean(&[]), Err(1));
    }
}
