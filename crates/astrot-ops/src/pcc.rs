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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::wcs::Wcs;

/// One catalogue star with the colour the reference predicts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Star {
    pub ra: f64,
    pub dec: f64,
    /// Johnson B-V, converted from Gaia BP-RP when the catalogue gives that.
    pub bv: f64,
    /// Effective temperature in kelvin when the catalogue knows it, otherwise zero.
    pub teff: f64,
}

impl Star {
    /// The temperature the calibration uses: the catalogue one above 1000 K, otherwise the
    /// Ballesteros formula on B-V, exactly as `calibrateWithAperture` picks it.
    pub fn temperature(&self) -> f64 {
        if self.teff > 1000.0 {
            self.teff
        } else {
            let bv = self.bv.clamp(-0.4, 2.0);
            bv_to_temp(bv)
        }
    }
}

/// The Gaia BP-RP to Johnson B-V polynomial of `CatalogClient::gaiaBpRpToBV`.
pub fn gaia_bp_rp_to_bv(bp_rp: f64) -> f64 {
    0.3930 + 0.4750 * bp_rp - 0.0548 * bp_rp * bp_rp
}

/// `BV_to_T`: the Ballesteros (2012) main sequence approximation.
pub fn bv_to_temp(bv: f64) -> f64 {
    4600.0 * (1.0 / (0.92 * bv + 1.7) + 1.0 / (0.92 * bv + 0.62))
}

/// `temp_to_xyY`: Kim's cubic spline for the Planckian locus, 1667 K to 25000 K.
pub fn temp_to_xy(t: f64) -> Option<(f64, f64)> {
    let x = if t < 1667.0 {
        0.0
    } else if t < 4000.0 {
        (-0.2661239e9 / (t * t * t)) - (0.2343589e6 / (t * t)) + (0.8776956e3 / t) + 0.179910
    } else if t < 25000.0 {
        (-3.0258469e9 / (t * t * t)) + (2.1070379e6 / (t * t)) + (0.2226347e3 / t) + 0.240390
    } else {
        0.0
    };
    let y = if t < 1667.0 {
        0.0
    } else if t < 2222.0 {
        (-1.1063814 * x * x * x) - (1.34811020 * x * x) + (2.18555832 * x) - 0.20219683
    } else if t < 4000.0 {
        (-0.9549476 * x * x * x) - (1.37418593 * x * x) + (2.09137015 * x) - 0.16748867
    } else if t < 25000.0 {
        (3.0817580 * x * x * x) - (5.87338670 * x * x) + (3.75112997 * x) - 0.37001483
    } else {
        0.0
    };
    (x != 0.0 || y != 0.0).then_some((x, y))
}

/// `temp_to_rgb`: the black body colour in linear sRGB, clamped and normalised so that the
/// brightest channel is one. `None` for a temperature outside the locus, where the reference
/// returns an invalid colour and the star is skipped.
pub fn temp_to_rgb(t: f64) -> Option<[f32; 3]> {
    let (x, y) = temp_to_xy(t)?;
    if y < 1e-9 {
        return None;
    }
    let (big_x, big_y, big_z) = (x / y, 1.0, (1.0 - x - y) / y);
    let mut rgb = [
        (3.2404542 * big_x - 1.5371385 * big_y - 0.4985314 * big_z) as f32,
        (-0.9692660 * big_x + 1.8760108 * big_y + 0.0415560 * big_z) as f32,
        (0.0556434 * big_x - 0.2040259 * big_y + 1.0572252 * big_z) as f32,
    ];
    crate::parx::each_mut(&mut rgb[..], |v| {
        *v = v.max(0.0);
    });
    let max = rgb[0].max(rgb[1]).max(rgb[2]);
    if max > 1e-6 {
        rgb.iter_mut().for_each(|v| *v /= max);
    }
    (rgb.iter().all(|v| v.is_finite() && *v > 0.0)).then_some(rgb)
}

/// The aperture of `AperturePhotometry`: fixed radius with a sky annulus, values strictly
/// inside `minval..maxval` only.
#[derive(Debug, Clone, Copy)]
pub struct ApertureConfig {
    pub aperture: f64,
    pub inner: f64,
    pub outer: f64,
    pub minval: f64,
    pub maxval: f64,
}

impl Default for ApertureConfig {
    fn default() -> Self {
        Self { aperture: 10.0, inner: 20.0, outer: 30.0, minval: 0.0, maxval: 1.0 }
    }
}

/// Median of a slice, sorted in place. Even counts average the two middle values, as `getMedian`.
pub fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    crate::parx::sort_stable(&mut values[..], |a, b| a.total_cmp(b));
    let n = values.len();
    if n % 2 == 1 { values[n / 2] } else { 0.5 * (values[n / 2 - 1] + values[n / 2]) }
}

/// The Hampel M-estimator of `AperturePhotometry::robustMean`: MAD scale, then up to fifty
/// Newton steps of the three-part influence function.
pub fn hampel_mean(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    if values.len() == 1 {
        return values[0];
    }
    let n = values.len();
    let mut sorted = values.to_vec();
    let med = median(&mut sorted);
    let mut dev: Vec<f64> = crate::parx::map_collect(&values[..], |v| (v - med).abs());
    let mad = median(&mut dev);
    let scale = mad / 0.6745;
    if scale < 1e-10 {
        return med;
    }
    let (a0, b0, c0) = (1.7f64, 3.4f64, 8.5f64);
    let psi = |x: f64| -> f64 {
        let ax = x.abs();
        if ax < a0 {
            x
        } else if ax < b0 {
            a0.copysign(x)
        } else if ax < c0 {
            a0 * x.signum() * (c0 - ax) / (c0 - b0)
        } else {
            0.0
        }
    };
    let dpsi = |x: f64| -> f64 {
        let ax = x.abs();
        if ax < a0 {
            1.0
        } else if ax < b0 {
            0.0
        } else if ax < c0 {
            a0 / (b0 - c0)
        } else {
            0.0
        }
    };
    let mut a = med;
    let s = scale;
    let c_factor = s * s * n as f64 * n as f64 / (n as f64 - 1.0);
    for iter in 0..50 {
        let mut sum_psi = 0.0;
        let mut sum_dpsi = 0.0;
        let mut sum_psi2 = 0.0;
        for v in values.iter() {
            let r = (v - a) / s;
            let p = psi(r);
            sum_psi += p;
            sum_dpsi += dpsi(r);
            sum_psi2 += p * p;
        }
        if sum_dpsi.abs() < 1e-10 {
            break;
        }
        let d = s * sum_psi / sum_dpsi;
        a += d;
        let dt = c_factor * sum_psi2 / (sum_dpsi * sum_dpsi);
        if iter > 2 && (d * d < 1e-4 * dt || d.abs() < 1e-8) {
            break;
        }
    }
    a
}

/// Intensity-weighted centroid refinement around `(x, y)` inside `radius` px, clamped within
/// `max_shift` px so it snaps onto a slightly offset star peak without jumping to a neighbour.
pub fn refine_centroid(plane: &[f32], w: usize, h: usize, x: f64, y: f64, radius: f64, max_shift: f64) -> (f64, f64) {
    if w == 0 || h == 0 || plane.len() < w * h {
        return (x, y);
    }
    let r = radius.clamp(3.0, 9.0);
    let (mut cx, mut cy) = (x, y);
    for _ in 0..3 {
        let x1 = (cx - r).max(0.0) as usize;
        let x2 = ((cx + r).min(w as f64 - 1.0)) as usize;
        let y1 = (cy - r).max(0.0) as usize;
        let y2 = ((cy + r).min(h as f64 - 1.0)) as usize;
        if x2 <= x1 || y2 <= y1 {
            break;
        }
        let mut ring = Vec::new();
        for py in y1..=y2 {
            for px in x1..=x2 {
                let d2 = (px as f64 - cx).powi(2) + (py as f64 - cy).powi(2);
                if d2 >= (r * 0.65).powi(2) && d2 <= r * r {
                    let v = plane[py * w + px] as f64;
                    if v.is_finite() {
                        ring.push(v);
                    }
                }
            }
        }
        if ring.len() < 4 {
            break;
        }
        let bg = median(&mut ring);
        let (mut sw, mut sx, mut sy) = (0.0, 0.0, 0.0);
        let r2 = r * r;
        for py in y1..=y2 {
            for px in x1..=x2 {
                let d2 = (px as f64 - cx).powi(2) + (py as f64 - cy).powi(2);
                if d2 <= r2 {
                    let wgt = (plane[py * w + px] as f64 - bg).max(0.0);
                    if wgt.is_finite() && wgt > 0.0 {
                        sw += wgt;
                        sx += wgt * px as f64;
                        sy += wgt * py as f64;
                    }
                }
            }
        }
        if sw <= 1e-9 {
            break;
        }
        let (nx, ny) = (sx / sw, sy / sw);
        if (nx - x).hypot(ny - y) > max_shift {
            break;
        }
        cx = nx;
        cy = ny;
    }
    (cx, cy)
}

/// `measure`: the flux of a circular aperture at `(x, y)`, sky subtracted.
pub fn measure_flux(plane: &[f32], w: usize, h: usize, x: f64, y: f64, cfg: ApertureConfig) -> Option<f64> {
    if w == 0 || h == 0 || plane.len() < w * h {
        return None;
    }
    let (r1, r2) = (cfg.inner, cfg.outer);
    let x1 = (x - r2).max(0.0) as usize;
    let x2 = ((x + r2).min(w as f64 - 1.0)) as usize;
    let y1 = (y - r2).max(0.0) as usize;
    let y2 = ((y + r2).min(h as f64 - 1.0)) as usize;
    if x2 <= x1 || y2 <= y1 {
        return None;
    }
    let (r1_sq, r2_sq) = (r1 * r1, r2 * r2);
    let rmin_sq = (cfg.aperture - 0.5) * (cfg.aperture - 0.5);
    let mut sky = Vec::new();
    let mut sum = 0.0;
    let mut area = 0.0;
    for py in y1..=y2 {
        let dy = py as f64 - y;
        for px in x1..=x2 {
            let dx = px as f64 - x;
            let r_sq = dx * dx + dy * dy;
            let pixel = plane[py * w + px] as f64;
            if pixel <= cfg.minval || pixel >= cfg.maxval {
                continue;
            }
            let r = r_sq.sqrt();
            let f = if r_sq < rmin_sq { 1.0 } else { cfg.aperture - r + 0.5 };
            if f > 0.0 {
                area += f;
                sum += pixel * f;
            }
            if r_sq > r1_sq && r_sq < r2_sq {
                sky.push(pixel);
            }
        }
    }
    if area < 1.0 || sky.len() < 5 {
        return None;
    }
    let sky_mean = hampel_mean(&mut sky);
    let signal = sum - area * sky_mean;
    (signal > 0.0 && signal.is_finite()).then_some(signal)
}

/// `repeatedMedianFit`: Siegel's repeated median line, with the robust residual sigma.
pub fn repeated_median_fit(x: &[f64], y: &[f64]) -> Option<(f64, f64, f64)> {
    let n = x.len().min(y.len());
    if n < 2 {
        return None;
    }
    let mut point_medians = Vec::with_capacity(n);
    for i in 0..n {
        let mut slopes = Vec::with_capacity(n - 1);
        for j in 0..n {
            if i == j {
                continue;
            }
            if (x[j] - x[i]).abs() > 1e-9 {
                slopes.push((y[j] - y[i]) / (x[j] - x[i]));
            }
        }
        point_medians.push(if slopes.is_empty() { 0.0 } else { median(&mut slopes) });
    }
    let slope = median(&mut point_medians.clone());
    let mut intercepts: Vec<f64> = crate::parx::collect_range(n, |i| y[i] - slope * x[i]);
    let intercept = median(&mut intercepts);
    let mut residuals: Vec<f64> = crate::parx::collect_range(n, |i| (y[i] - (intercept + slope * x[i])).abs());
    let sum_sq: f64 = residuals.iter().map(|r| r * r).sum();
    let mad = median(&mut residuals);
    let mad_sigma = mad * 1.4826;
    let mut inliers = 0usize;
    let mut robust_sq = 0.0;
    for i in 0..n {
        let res = y[i] - (intercept + slope * x[i]);
        if res.abs() <= 3.0 * mad_sigma {
            inliers += 1;
            robust_sq += res * res;
        }
    }
    let sigma = if inliers > 2 { (robust_sq / inliers as f64).sqrt() } else { (sum_sq / n as f64).sqrt() };
    Some((slope, intercept, sigma))
}

/// The result of `calibrateWithAperture`, including the pairs the distribution dialog plots.
#[derive(Debug, Clone, PartialEq)]
pub struct Calibration {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub slope_rg: f64,
    pub intercept_rg: f64,
    pub slope_bg: f64,
    pub intercept_bg: f64,
    pub cat_rg: Vec<f64>,
    pub img_rg: Vec<f64>,
    pub cat_bg: Vec<f64>,
    pub img_bg: Vec<f64>,
}

/// Calibrate three planes of `w` x `h` against the catalogue stars.
pub fn calibrate_with_aperture(
    planes: [&[f32]; 3],
    w: usize,
    h: usize,
    wcs: &Wcs,
    stars: &[Star],
    cfg: ApertureConfig,
) -> Option<Calibration> {
    let mut cat_rg = Vec::new();
    let mut img_rg = Vec::new();
    let mut cat_bg = Vec::new();
    let mut img_bg = Vec::new();
    for star in stars {
        let Some(p) = wcs.world_to_pixel(star.ra, star.dec) else { continue };
        let (px, py) = refine_centroid(planes[1], w, h, p[0] - 1.0, p[1] - 1.0, cfg.aperture.clamp(4.0, 8.0), 4.0);
        if !(15.0..(w as f64 - 15.0)).contains(&px) || !(15.0..(h as f64 - 15.0)).contains(&py) {
            continue;
        }
        let mut flux = [0.0f64; 3];
        let mut ok = true;
        for (c, plane) in planes.iter().enumerate() {
            match measure_flux(plane, w, h, px, py, cfg) {
                Some(f) if f > 0.0 => flux[c] = f,
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            continue;
        }
        let Some([tr, tg, tb]) = temp_to_rgb(star.temperature()) else { continue };
        if tr <= 0.0 || tg <= 0.0 || tb <= 0.0 {
            continue;
        }
        let (i_rg, i_bg) = (flux[0] / flux[1], flux[2] / flux[1]);
        let (c_rg, c_bg) = (tr as f64 / tg as f64, tb as f64 / tg as f64);
        if i_rg.is_finite() && c_rg.is_finite() {
            cat_rg.push(c_rg);
            img_rg.push(i_rg);
        }
        if i_bg.is_finite() && c_bg.is_finite() {
            cat_bg.push(c_bg);
            img_bg.push(i_bg);
        }
    }
    if cat_rg.len().min(cat_bg.len()) < 5 {
        return None;
    }
    let (slope_rg, intercept_rg, _) = repeated_median_fit(&cat_rg, &img_rg)?;
    let (slope_bg, intercept_bg, _) = repeated_median_fit(&cat_bg, &img_bg)?;
    let [wr, wg, wb] = temp_to_rgb(5778.0)?;
    let (wr, wb) = (wr as f64 / wg as f64, wb as f64 / wg as f64);
    let pred_rg = intercept_rg + slope_rg * wr;
    let pred_bg = intercept_bg + slope_bg * wb;
    if pred_rg <= 0.0 || pred_bg <= 0.0 {
        return None;
    }
    let (kr, kg, kb) = ((1.0 / pred_rg) as f32, 1.0f32, (1.0 / pred_bg) as f32);
    let max = kr.max(kg).max(kb);
    Some(Calibration {
        r: kr / max,
        g: kg / max,
        b: kb / max,
        slope_rg,
        intercept_rg,
        slope_bg,
        intercept_bg,
        cat_rg,
        img_rg,
        cat_bg,
        img_bg,
    })
}

/// `applyPCC`: factors and the background offsets they imply, in place.
pub fn apply(planes: [&mut [f32]; 3], k: [f32; 3], bg: [f32; 3]) {
    let bg_mean = (bg[0] + bg[1] + bg[2]) / 3.0;
    for (c, plane) in planes.into_iter().enumerate() {
        let offset = -bg[c] * k[c] + bg_mean;
        crate::parx::each_mut(&mut (plane)[..], |v| {
            *v = *v * k[c] + offset;
        });
    }
}

/// The robust background median of `get_stats_coefficients`: the median of the pixels within
/// `t0` and `t1` standard deviations (MAD based) of the channel median.
pub fn robust_background(plane: &[f32], t0: f64, t1: f64) -> f64 {
    let mut values: Vec<f64> = plane.iter().map(|v| *v as f64).filter(|v| v.is_finite()).collect();
    let med = median(&mut values.clone());
    let mut dev: Vec<f64> = crate::parx::map_collect(&values[..], |v| (v - med).abs());
    let sigma = 1.4826 * median(&mut dev);
    let (lo, hi) = (med + t0 * sigma, med + t1 * sigma);
    let mut inside: Vec<f64> = values.drain(..).filter(|v| *v >= lo && *v <= hi).collect();
    if inside.is_empty() {
        return med;
    }
    median(&mut inside)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gaia_colour_index_conversion_is_the_reference_polynomial() {
        assert!((gaia_bp_rp_to_bv(0.0) - 0.3930).abs() < 1e-12);
        assert!((gaia_bp_rp_to_bv(1.0) - 0.8132).abs() < 1e-12);
        assert!((bv_to_temp(1.0) - 4600.0 * (1.0 / 2.62 + 1.0 / 1.54)).abs() < 1e-9);
    }

    #[test]
    fn the_white_reference_colour_is_normalised_and_g2v_is_near_one() {
        let [r, g, b] = temp_to_rgb(5778.0).expect("the solar temperature");
        assert!((r.max(g).max(b) - 1.0).abs() < 1e-6);
        assert!(r > b, "a G2V star is warmer in red: {r} {b}");
        assert!(temp_to_rgb(1000.0).is_none(), "outside the Kim spline");
    }

    #[test]
    fn the_repeated_median_ignores_a_gross_outlier() {
        let x: Vec<f64> = (0..11).map(|i| i as f64).collect();
        let mut y: Vec<f64> = x.iter().map(|v| 2.0 * v + 1.0).collect();
        y[5] = 1000.0;
        let (slope, intercept, sigma) = repeated_median_fit(&x, &y).expect("the fit");
        assert!((slope - 2.0).abs() < 1e-9, "{slope}");
        assert!((intercept - 1.0).abs() < 1e-9, "{intercept}");
        assert!(sigma >= 0.0);
    }

    #[test]
    fn the_hampel_mean_resists_a_contaminated_annulus() {
        let mut v: Vec<f64> = (0..100).map(|i| 0.1 + i as f64 * 1e-4).collect();
        v.push(50.0);
        let m = hampel_mean(&mut v);
        assert!((m - 0.105).abs() < 0.01, "{m}");
    }

    /// A frame whose stars carry the fluxes `Tr/Tg/Tb = 1.2, 1, 0.8` must come out calibrated
    /// with the factors the reference derives at 5778 K, and the fit must recover the ratios.
    #[test]
    fn a_synthetic_frame_is_calibrated_to_the_white_reference() {
        let (w, h) = (256usize, 256usize);
        let wcs = Wcs {
            crval: [83.0, -5.0],
            crpix: [128.0, 128.0],
            cd: [-0.001, 0.0, 0.0, 0.001],
            sip_a: Vec::new(),
            sip_b: Vec::new(),
            sip_ap: Vec::new(),
            sip_bp: Vec::new(),
        };
        let mut planes = [vec![0.02f32; w * h], vec![0.02f32; w * h], vec![0.02f32; w * h]];
        let mut stars = Vec::new();
        // Eight stars on a grid, each a round Gaussian of the same shape, scaled per channel.
        for (i, (sx, sy)) in
            [(60.0, 60.0), (192.0, 60.0), (60.0, 192.0), (192.0, 192.0), (128.0, 60.0), (60.0, 128.0), (128.0, 192.0), (192.0, 128.0)]
                .into_iter()
                .enumerate()
        {
            let ra = 83.0 - (sx - 128.0) * 0.001;
            let dec = -5.0 + (sy - 128.0) * 0.001;
            let teff = 4000.0 + i as f64 * 350.0;
            stars.push(Star { ra, dec, bv: 0.6, teff });
            let [tr, tg, tb] = temp_to_rgb(teff).expect("the star colour");
            for (c, plane) in planes.iter_mut().enumerate() {
                let amp = 0.4 * [tr, tg, tb][c] as f64;
                for y in (sy as usize - 12)..=(sy as usize + 12) {
                    for x in (sx as usize - 12)..=(sx as usize + 12) {
                        let d2 = ((x as f64 - sx).powi(2) + (y as f64 - sy).powi(2)) / 8.0;
                        let v = plane[y * w + x] as f64 + amp * (-d2).exp() / 6.283;
                        plane[y * w + x] = v as f32;
                    }
                }
            }
        }
        let cal = calibrate_with_aperture([&planes[0], &planes[1], &planes[2]], w, h, &wcs, &stars, ApertureConfig::default())
            .expect("the calibration");
        assert!((cal.slope_rg - 1.0).abs() < 2e-3, "slope rg {}", cal.slope_rg);
        assert!((cal.slope_bg - 1.0).abs() < 2e-3, "slope bg {}", cal.slope_bg);
        let [wr, wg, wb] = temp_to_rgb(5778.0).expect("the white reference");
        let (wr, wb) = (wr as f64 / wg as f64, wb as f64 / wg as f64);
        let (kr, kb) = (1.0 / wr, 1.0 / wb);
        let max = kr.max(1.0).max(kb);
        assert!((cal.r as f64 - kr / max).abs() < 2e-3, "{:?}", cal);
        assert!((cal.b as f64 - kb / max).abs() < 2e-3, "{:?}", cal);
    }

    #[test]
    fn the_background_is_the_median_inside_the_sigma_window() {
        let mut plane = vec![0.1f32; 1000];
        for v in plane.iter_mut().take(20) {
            *v = 0.9;
        }
        plane[500] = 0.5;
        let bg = robust_background(&plane, -2.8, 2.0);
        assert!((bg - 0.1).abs() < 1e-6, "{bg}");
    }
}
