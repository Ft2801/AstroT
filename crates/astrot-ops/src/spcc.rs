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
// The CIE 1931 2 degree standard observer table is `cie_standard_observer.h` of
// the engine, sampled at 1 nm from 360 nm to 830 nm and obtained from
// http://www.cis.rit.edu/mcsl/online/cie.php.
// -----------------------------------------------------------------------------

use astrot_gsl::GslError;
use astrot_gsl::akima::AkimaSpline;

/// Number of samples of the Gaia XP wavelength grid (`XPSAMPLED_LEN`).
pub const XP_LEN: usize = 343;
/// First wavelength of the grid in nanometres (`XPSAMPLED_MIN_WL`).
pub const XP_MIN_WL: f64 = 336.0;
/// Last wavelength of the grid in nanometres (`XPSAMPLED_MAX_WL`).
pub const XP_MAX_WL: f64 = 1020.0;
/// Index of the sample used to normalise a flux to relative photon counts (`xps->y[82]`).
pub const RELCOUNT_INDEX: usize = 82;

/// `xpsampled_wl`: 336 to 1020 nm in 2 nm steps.
const XP_WL: [f64; XP_LEN] = [
    336.0, 338.0, 340.0, 342.0, 344.0, 346.0, 348.0, 350.0, 352.0, 354.0, 356.0, 358.0, 360.0, 362.0, 364.0, 366.0, 368.0, 370.0, 372.0,
    374.0, 376.0, 378.0, 380.0, 382.0, 384.0, 386.0, 388.0, 390.0, 392.0, 394.0, 396.0, 398.0, 400.0, 402.0, 404.0, 406.0, 408.0, 410.0,
    412.0, 414.0, 416.0, 418.0, 420.0, 422.0, 424.0, 426.0, 428.0, 430.0, 432.0, 434.0, 436.0, 438.0, 440.0, 442.0, 444.0, 446.0, 448.0,
    450.0, 452.0, 454.0, 456.0, 458.0, 460.0, 462.0, 464.0, 466.0, 468.0, 470.0, 472.0, 474.0, 476.0, 478.0, 480.0, 482.0, 484.0, 486.0,
    488.0, 490.0, 492.0, 494.0, 496.0, 498.0, 500.0, 502.0, 504.0, 506.0, 508.0, 510.0, 512.0, 514.0, 516.0, 518.0, 520.0, 522.0, 524.0,
    526.0, 528.0, 530.0, 532.0, 534.0, 536.0, 538.0, 540.0, 542.0, 544.0, 546.0, 548.0, 550.0, 552.0, 554.0, 556.0, 558.0, 560.0, 562.0,
    564.0, 566.0, 568.0, 570.0, 572.0, 574.0, 576.0, 578.0, 580.0, 582.0, 584.0, 586.0, 588.0, 590.0, 592.0, 594.0, 596.0, 598.0, 600.0,
    602.0, 604.0, 606.0, 608.0, 610.0, 612.0, 614.0, 616.0, 618.0, 620.0, 622.0, 624.0, 626.0, 628.0, 630.0, 632.0, 634.0, 636.0, 638.0,
    640.0, 642.0, 644.0, 646.0, 648.0, 650.0, 652.0, 654.0, 656.0, 658.0, 660.0, 662.0, 664.0, 666.0, 668.0, 670.0, 672.0, 674.0, 676.0,
    678.0, 680.0, 682.0, 684.0, 686.0, 688.0, 690.0, 692.0, 694.0, 696.0, 698.0, 700.0, 702.0, 704.0, 706.0, 708.0, 710.0, 712.0, 714.0,
    716.0, 718.0, 720.0, 722.0, 724.0, 726.0, 728.0, 730.0, 732.0, 734.0, 736.0, 738.0, 740.0, 742.0, 744.0, 746.0, 748.0, 750.0, 752.0,
    754.0, 756.0, 758.0, 760.0, 762.0, 764.0, 766.0, 768.0, 770.0, 772.0, 774.0, 776.0, 778.0, 780.0, 782.0, 784.0, 786.0, 788.0, 790.0,
    792.0, 794.0, 796.0, 798.0, 800.0, 802.0, 804.0, 806.0, 808.0, 810.0, 812.0, 814.0, 816.0, 818.0, 820.0, 822.0, 824.0, 826.0, 828.0,
    830.0, 832.0, 834.0, 836.0, 838.0, 840.0, 842.0, 844.0, 846.0, 848.0, 850.0, 852.0, 854.0, 856.0, 858.0, 860.0, 862.0, 864.0, 866.0,
    868.0, 870.0, 872.0, 874.0, 876.0, 878.0, 880.0, 882.0, 884.0, 886.0, 888.0, 890.0, 892.0, 894.0, 896.0, 898.0, 900.0, 902.0, 904.0,
    906.0, 908.0, 910.0, 912.0, 914.0, 916.0, 918.0, 920.0, 922.0, 924.0, 926.0, 928.0, 930.0, 932.0, 934.0, 936.0, 938.0, 940.0, 942.0,
    944.0, 946.0, 948.0, 950.0, 952.0, 954.0, 956.0, 958.0, 960.0, 962.0, 964.0, 966.0, 968.0, 970.0, 972.0, 974.0, 976.0, 978.0, 980.0,
    982.0, 984.0, 986.0, 988.0, 990.0, 992.0, 994.0, 996.0, 998.0, 1000.0, 1002.0, 1004.0, 1006.0, 1008.0, 1010.0, 1012.0, 1014.0, 1016.0,
    1018.0, 1020.0,
];

/// The sample wavelengths of the Gaia XP grid.
pub fn wavelengths() -> &'static [f64; XP_LEN] {
    &XP_WL
}

/// One spectrum sampled on the Gaia XP grid.
#[derive(Clone, Debug, PartialEq)]
pub struct XpSampled {
    /// The 343 samples, in the order of [`wavelengths`].
    pub y: Vec<f64>,
}

impl Default for XpSampled {
    fn default() -> Self {
        Self::zeros()
    }
}

impl XpSampled {
    /// `init_xpsampled`: a spectrum of zeros.
    pub fn zeros() -> Self {
        Self { y: vec![0.0; XP_LEN] }
    }

    /// A spectrum from 343 values, panic free: extra values are ignored, missing ones are zero.
    pub fn from_values(values: &[f64]) -> Self {
        let mut y = vec![0.0; XP_LEN];
        crate::parx::each_mut_zip(&mut (y)[..], values, |slot, value| {
            *slot = *value;
        });
        Self { y }
    }

    /// `init_xpsampled_from_library`: the curve resampled with an Akima spline, zero outside the
    /// abscissae of the curve and clamped at zero.
    pub fn from_curve(x: &[f64], y: &[f64]) -> Result<Self, GslError> {
        let spline = AkimaSpline::new(x, y)?;
        let first = x[0];
        let last = x[x.len() - 1];
        let mut out = Self::zeros();
        crate::parx::each_mut_zip(&mut (out.y)[..], &(XP_WL)[..], |slot, wavelength| {
            *slot = if *wavelength < first || *wavelength > last { 0.0 } else { spline.eval(*wavelength).max(0.0) };
        });
        Ok(out)
    }

    /// `multiply_xpsampled`.
    pub fn multiply(&mut self, other: &XpSampled) {
        crate::parx::each_mut_zip(&mut (self.y)[..], &(other.y)[..], |a, b| {
            *a *= *b;
        });
    }

    /// `multiply_xpsampled_scalar`.
    pub fn scale(&mut self, factor: f64) {
        for value in &mut self.y {
            *value *= factor;
        }
    }

    /// `integrate_xpsampled`: the integral of the Akima interpolant of the samples between two
    /// wavelengths. Outside the grid the reference aborts on `GSL_EDOM`; the port returns zero and
    /// the command rejects a narrowband window that leaves the grid.
    pub fn integrate(&self, min_wl: f64, max_wl: f64) -> f64 {
        AkimaSpline::new(&XP_WL, &self.y).and_then(|s| s.integ(min_wl, max_wl).ok_or(GslError::BadLength)).unwrap_or(0.0)
    }

    /// `flux_to_relcount`: flux per unit wavelength to relative photon counts, normalised at the
    /// reference sample (index 82, 500 nm).
    pub fn flux_to_relcount(&mut self) {
        crate::parx::each_mut_zip(&mut (self.y)[..], &(XP_WL)[..], |value, wavelength| {
            *value *= *wavelength;
        });
        let norm = self.y[RELCOUNT_INDEX];
        if norm != 0.0 {
            for value in &mut self.y {
                *value /= norm;
            }
        }
    }

    /// True when every sample is finite.
    pub fn is_finite(&self) -> bool {
        self.y.iter().all(|v| v.is_finite())
    }
}

/// `cmsCIExyY` of a spectrum: the chromaticity of its CIE XYZ integral.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct XyY {
    /// `cmsCIExyY.x`.
    pub x: f64,
    /// `cmsCIExyY.y`.
    pub y: f64,
    /// `cmsCIExyY.Y`, the luminance of the integral.
    pub big_y: f64,
}

/// `tau_R`: the wavelength dependent Rayleigh scattering coefficient, with the wavelength in
/// micrometres and the height in kilometres.
pub fn rayleigh_tau(wavelength_um: f64, height_km: f64, pressure_hpa: f64) -> f64 {
    let term1 = pressure_hpa / 1013.25;
    let term2 = 0.00864 + 6.5e-6 * height_km;
    let exponent = -(3.916 + 0.074 * wavelength_um + 0.050 / wavelength_um);
    term1 * term2 * wavelength_um.powf(exponent)
}

/// `transmittance`: Rayleigh extinction over the given airmass, wavelengths in nanometres and
/// height in metres.
pub fn transmittance(wavelength_nm: f64, height_m: f64, pressure_hpa: f64, airmass: f64) -> f64 {
    let tau = rayleigh_tau(wavelength_nm / 1000.0, height_m / 1000.0, pressure_hpa);
    (-tau * airmass).exp()
}

/// `compute_airmass`: the expression of Young (1994) at the given zenith angle in degrees.
pub fn compute_airmass(zenith_deg: f64) -> f64 {
    let z = zenith_deg * std::f64::consts::PI / 180.0;
    let cos_z = z.cos();
    let cos_z2 = cos_z * cos_z;
    let cos_z3 = cos_z2 * cos_z;
    let numerator = 1.002432 * cos_z2 + 0.148386 * cos_z + 0.0096467;
    let denominator = cos_z3 + 0.149864 * cos_z2 + 0.0102963 * cos_z + 0.000303978;
    numerator / denominator
}

/// `pressure_at_height`: the barometric formula from the sea level pressure in hPa.
pub fn pressure_at_height(sea_level_hpa: f64, height_m: f64) -> f64 {
    const L: f64 = 0.0065;
    const T0: f64 = 288.15;
    const G: f64 = 9.80665;
    const M: f64 = 0.0289644;
    const R: f64 = 8.3144598;
    let exponent = (G * M) / (R * L);
    sea_level_hpa * (1.0 - (L * height_m) / T0).powf(exponent)
}

/// The airmass the reference uses when the header gives neither `AIRMASS` nor a usable `CENTALT`:
/// `compute_airmass(41.9)`, the mean zenith angle of the sky up to 60 degrees.
pub fn default_airmass() -> f64 {
    compute_airmass(41.9)
}

/// `fill_xpsampled_from_atmos_model`: the Rayleigh transmittance of the grid, normalised to its
/// maximum.
pub fn atmosphere_spectrum(height_m: f64, pressure_hpa: f64, airmass: f64) -> XpSampled {
    let mut out = XpSampled::zeros();
    crate::parx::each_mut_zip(&mut (out.y)[..], &(XP_WL)[..], |sample, wavelength| {
        *sample = transmittance(*wavelength, height_m, pressure_hpa, airmass);
    });
    let max = out.y.iter().copied().fold(f64::MIN, f64::max);
    if max > 0.0 {
        out.scale(1.0 / max);
    }
    out
}

/// The white balance coefficients of the reference, including the normalisation by the largest
/// one: `kr = 1 / (arg + brg * wrg)`, `kg = 1`, `kb = 1 / (abg + bbg * wbg)`, all divided by the
/// maximum. The red and blue ratios the reference would fit from the catalogue stars are inputs
/// here, so the fit itself is not part of this function.
pub fn white_balance_coefficients(arg: f64, brg: f64, abg: f64, bbg: f64, wrg: f64, wbg: f64) -> [f64; 3] {
    let kr = 1.0 / (arg + brg * wrg);
    let kg = 1.0;
    let kb = 1.0 / (abg + bbg * wbg);
    let maxk = kr.max(kg).max(kb);
    [kr / maxk, kg / maxk, kb / maxk]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn evidence() -> String {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/spcc_curve_reference.txt");
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    #[test]
    fn resamples_the_database_curves_like_gsl() {
        let text = evidence();
        let mut x = Vec::new();
        let mut y = Vec::new();
        let mut v = Vec::new();
        let mut curves = 0;
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            match parts.next() {
                Some("CURVE") => {
                    if curves > 0 {
                        let sampled = XpSampled::from_curve(&x, &y).unwrap();
                        for (got, want) in sampled.y.iter().zip(&v) {
                            assert!((got - want).abs() <= 1e-12 * want.abs().max(1.0), "{got} vs {want}");
                        }
                    }
                    curves += 1;
                    x.clear();
                    y.clear();
                    v.clear();
                }
                Some("X") => x = parts.map(|s| s.parse().unwrap()).collect(),
                Some("Y") => y = parts.map(|s| s.parse().unwrap()).collect(),
                Some("V") => v = parts.map(|s| s.parse().unwrap()).collect(),
                _ => {}
            }
        }
        let sampled = XpSampled::from_curve(&x, &y).unwrap();
        for (got, want) in sampled.y.iter().zip(&v) {
            assert!((got - want).abs() <= 1e-12 * want.abs().max(1.0), "{got} vs {want}");
        }
        assert_eq!(curves, 8);
    }

    #[test]
    fn the_grid_is_336_to_1020_in_two_nanometre_steps() {
        let wl = wavelengths();
        assert_eq!(wl.len(), 343);
        assert_eq!(wl[0], 336.0);
        assert_eq!(wl[342], 1020.0);
        assert!(wl.windows(2).all(|w| w[1] - w[0] == 2.0));
    }

    #[test]
    fn integrates_constants_and_the_wavelength() {
        let flat = XpSampled::from_values(&[1.0; XP_LEN]);
        assert!((flat.integrate(XP_MIN_WL, XP_MAX_WL) - 684.0).abs() < 1e-9);
        assert!((flat.integrate(400.0, 700.0) - 300.0).abs() < 1e-9);
        assert_eq!(flat.integrate(200.0, 300.0), 0.0);
    }

    #[test]
    fn relative_counts_are_normalised_at_the_reference_sample() {
        let mut spectrum = XpSampled::zeros();
        for (value, wavelength) in spectrum.y.iter_mut().zip(wavelengths().iter()) {
            *value = 2.0 / wavelength;
        }
        spectrum.flux_to_relcount();
        assert!((spectrum.y[RELCOUNT_INDEX] - 1.0).abs() < 1e-12);
        assert!(spectrum.y.iter().all(|v| (*v - 1.0).abs() < 1e-12), "flat flux per wavelength");
    }

    #[test]
    fn atmosphere_matches_the_documented_formulas() {
        assert!((compute_airmass(0.0) - 1.000_000_363_647_557_2).abs() < 1e-12);
        assert!((compute_airmass(60.0) - 1.991_730_755_835_962_5).abs() < 1e-12);
        assert!((pressure_at_height(1013.25, 0.0) - 1013.25).abs() < 1e-12);
        assert!((pressure_at_height(1013.25, 1000.0) - 898.747_517_176_791_2).abs() < 1e-9);
        assert!((transmittance(550.0, 0.0, 1013.25, 1.0) - 0.907_423_683_607_125_3).abs() < 1e-12);
        assert!((transmittance(400.0, 0.0, 1013.25, 2.0) - 0.486_699_123_261_608_8).abs() < 1e-12);
        // Rayleigh extinction falls with wavelength and rises with airmass, never above one.
        assert!(transmittance(400.0, 0.0, 1013.25, 1.0) < transmittance(700.0, 0.0, 1013.25, 1.0));
        assert!(transmittance(550.0, 0.0, 1013.25, 2.0) < transmittance(550.0, 0.0, 1013.25, 1.0));
        assert!(transmittance(550.0, 0.0, 1013.25, 1.0) <= 1.0);
    }

    #[test]
    fn the_atmosphere_spectrum_is_normalised_to_one() {
        let spectrum = atmosphere_spectrum(0.0, 1013.25, default_airmass());
        let max = spectrum.y.iter().copied().fold(f64::MIN, f64::max);
        assert!((max - 1.0).abs() < 1e-12);
        assert!(spectrum.y.iter().all(|v| *v > 0.0 && *v <= 1.0));
        assert!(spectrum.y[0] < spectrum.y[XP_LEN - 1], "red transmits better than blue");
    }

    #[test]
    fn white_balance_coefficients_follow_the_fit() {
        // A neutral fit and a neutral white reference leave every channel at one.
        let kw = white_balance_coefficients(1.0, 0.0, 1.0, 0.0, 1.0, 1.0);
        assert!((kw[0] - 1.0).abs() < 1e-12 && (kw[1] - 1.0).abs() < 1e-12 && (kw[2] - 1.0).abs() < 1e-12);
        // kr = 1 / 2, kg = 1, kb = 1 / 4: normalised by 1.
        let kw = white_balance_coefficients(2.0, 0.0, 4.0, 0.0, 1.0, 1.0);
        assert!((kw[0] - 0.5).abs() < 1e-12 && (kw[1] - 1.0).abs() < 1e-12 && (kw[2] - 0.25).abs() < 1e-12);
        // The white reference enters through wrg and wbg.
        let kw = white_balance_coefficients(1.0, 0.5, 1.0, 0.5, 1.2, 0.8);
        assert!((kw[0] - 1.0 / 1.6).abs() < 1e-12, "{}", kw[0]);
        assert!((kw[2] - 1.0 / 1.4).abs() < 1e-12, "{}", kw[2]);
        assert!((kw[1] - 1.0).abs() < 1e-12);
        let max = kw.iter().copied().fold(f64::MIN, f64::max);
        assert!((max - 1.0).abs() < 1e-12);
    }
}
