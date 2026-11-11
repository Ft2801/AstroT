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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use serde::{Deserialize, Serialize};

/// One detected source with the second-moment semi-axes of the reference (`sep` `a` and `b`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub x: f64,
    pub y: f64,
    pub a: f64,
    pub b: f64,
}

/// The smallest aperture radius of `_per_star_radii`.
pub const R_AP_MIN: f64 = 2.0;
/// The largest aperture radius of `_per_star_radii`.
pub const R_AP_MAX: f64 = 15.0;
/// The aperture radius in units of the full width at half maximum.
pub const AP_FACTOR: f64 = 1.5;
/// The inner radius of the annulus in units of the full width at half maximum.
pub const IN_FACTOR: f64 = 3.0;
/// The outer radius of the annulus in units of the full width at half maximum.
pub const OUT_FACTOR: f64 = 4.5;
/// The subpixel sampling factor of the reference.
const SUBPIX: i32 = 5;
/// The relative distance under which a sample counts as lying on the boundary itself.
const TIE: f64 = 1e-12;

/// `sep.sum_circle` with `subpix = 5`: the flux of one circle, each pixel weighted by the share
/// of its twenty-five sample points that fall strictly inside the radius.
pub fn sum_circle(plane: &[f32], w: usize, h: usize, x: f64, y: f64, r: f64) -> f64 {
    let (r_in, r_out) = (-1.0_f64, r * r);
    sum_ring(plane, w, h, x, y, r_in, r_out)
}

/// `sep.sum_circann` with `subpix = 5`: the same integration between two radii.
pub fn sum_circann(plane: &[f32], w: usize, h: usize, x: f64, y: f64, r_in: f64, r_out: f64) -> f64 {
    sum_ring(plane, w, h, x, y, r_in * r_in, r_out * r_out)
}

/// The number of sample points of one pixel inside the square of radius `r_out` and outside
/// the square of radius `r_in`.
fn sample_weight(x: f64, y: f64, px: f64, py: f64, r_in2: f64, r_out2: f64) -> u32 {
    let n = SUBPIX;
    let step = 1.0 / f64::from(n);
    let mut inside = 0;
    let mut j = 0;
    while j < n {
        let dy = (f64::from(j) + 0.5) * step - 0.5;
        let mut i = 0;
        while i < n {
            let dx = (f64::from(i) + 0.5) * step - 0.5;
            let d2 = (px + dx - x) * (px + dx - x) + (py + dy - y) * (py + dy - y);
            // A sample that falls exactly on the boundary belongs to neither side; the
            // tolerance keeps that rule when the arithmetic of the sample lands a hair short.
            if d2 > r_in2 * (1.0 + TIE) && d2 < r_out2 * (1.0 - TIE) {
                inside += 1;
            }
            i += 1;
        }
        j += 1;
    }
    inside
}

/// The common body of `sum_circle` and `sum_circann`.
fn sum_ring(plane: &[f32], w: usize, h: usize, x: f64, y: f64, r_in2: f64, r_out2: f64) -> f64 {
    if !x.is_finite() || !y.is_finite() || r_out2 <= 0.0 || w == 0 || h == 0 {
        return 0.0;
    }
    let radius = r_out2.sqrt();
    let x0 = (x - radius).floor().max(0.0) as usize;
    let y0 = (y - radius).floor().max(0.0) as usize;
    let x1 = ((x + radius).ceil().max(0.0) as usize).min(w.saturating_sub(1));
    let y1 = ((y + radius).ceil().max(0.0) as usize).min(h.saturating_sub(1));
    if x1 < x0 || y1 < y0 {
        return 0.0;
    }
    let scale = 1.0 / f64::from(SUBPIX * SUBPIX);
    let mut total = 0.0_f64;
    for py in y0..=y1 {
        let row = py * w;
        for px in x0..=x1 {
            let k = sample_weight(x, y, px as f64, py as f64, r_in2, r_out2);
            if k > 0 {
                let v = plane.get(row + px).copied().unwrap_or(0.0);
                if v.is_finite() {
                    total += f64::from(v) * f64::from(k) * scale;
                }
            }
        }
    }
    total
}

/// `_per_star_radii`: the aperture and the two radii of the annulus of every star.
pub fn per_star_radii(sources: &[Source]) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let n = sources.len();
    let mut r_ap = Vec::with_capacity(n);
    let mut r_in = Vec::with_capacity(n);
    let mut r_out = Vec::with_capacity(n);
    for s in sources {
        let a = if s.a.is_finite() && s.a > 0.0 { Some(s.a) } else { None };
        let b = if s.b.is_finite() && s.b > 0.0 { Some(s.b) } else { None };
        let fwhm = match (a, b) {
            (Some(a), Some(b)) => 2.35 * 2.0 * (a * b).sqrt(),
            (Some(a), None) => 2.35 * 2.0 * a,
            _ => R_AP_MAX / AP_FACTOR,
        };
        let ap = (AP_FACTOR * fwhm).clamp(R_AP_MIN, R_AP_MAX);
        let inner = (ap + 1.0).max(IN_FACTOR * fwhm);
        let outer = (inner + 2.0).max(OUT_FACTOR * fwhm);
        r_ap.push(ap);
        r_in.push(inner);
        r_out.push(outer);
    }
    (r_ap, r_in, r_out)
}

/// `_aperture_photometry_mono`: the background subtracted flux of every star of one plane.
#[allow(clippy::too_many_arguments)]
pub fn aperture_photometry_mono(
    plane: &[f32],
    w: usize,
    h: usize,
    xs: &[f64],
    ys: &[f64],
    r_ap: &[f64],
    r_in: &[f64],
    r_out: &[f64],
) -> Vec<f64> {
    let n = xs.len().min(ys.len());
    let mut flux = vec![0.0; n];
    crate::parx::each_mut_enum(&mut flux[..n], |i, flux_at| {
        let (ap, inner, outer) = (r_ap[i], r_in[i], r_out[i]);
        let ap_area = std::f64::consts::PI * ap * ap;
        let ann_area = std::f64::consts::PI * (outer * outer - inner * inner);
        let f_ap = sum_circle(plane, w, h, xs[i], ys[i], ap);
        let bkg = sum_circann(plane, w, h, xs[i], ys[i], inner, outer);
        let bkg_per_pix = bkg / ann_area.max(1e-8);
        (*flux_at) = f_ap - bkg_per_pix * ap_area;
    });
    flux
}

/// `_aperture_photometry_rgb`: the same on the three planes of a colour image.
#[allow(clippy::too_many_arguments)]
pub fn aperture_photometry_rgb(
    planes: [&[f32]; 3],
    w: usize,
    h: usize,
    xs: &[f64],
    ys: &[f64],
    r_ap: &[f64],
    r_in: &[f64],
    r_out: &[f64],
) -> Vec<[f64; 3]> {
    let mut out = vec![[0.0; 3]; xs.len()];
    for (c, plane) in planes.iter().enumerate() {
        let f = aperture_photometry_mono(plane, w, h, xs, ys, r_ap, r_in, r_out);
        for (i, v) in f.into_iter().enumerate() {
            out[i][c] = v;
        }
    }
    out
}

/// The median of `_sigma_clip`: the middle value, or the mean of the two middle values.
fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let mut v = values.to_vec();
    crate::parx::sort_total64(&mut v[..]);
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) * 0.5 }
}

/// The population standard deviation of `_sigma_clip` (`numpy.std`).
fn std_dev(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    (values.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / values.len() as f64).sqrt()
}

/// `_sigma_clip`: the surviving values and the mask of the input they come from.
pub fn sigma_clip(values: &[f64], sigma: f64, iters: usize) -> (Vec<f64>, Vec<bool>) {
    let finite: Vec<bool> = crate::parx::map_collect(values, |v| v.is_finite());
    let v: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let mut keep_finite = vec![true; v.len()];
    if v.len() >= 3 {
        let mut idx: Vec<usize> = (0..v.len()).collect();
        let mut cur = v.clone();
        for _ in 0..iters.max(1) {
            let med = median(&cur);
            let sd = std_dev(&cur);
            if !sd.is_finite() || sd <= 0.0 {
                break;
            }
            let keep: Vec<bool> = crate::parx::map_collect(&cur[..], |x| (x - med).abs() <= sigma * sd);
            if keep.iter().all(|k| *k) {
                break;
            }
            for (k, ok) in keep.iter().enumerate() {
                if !ok {
                    keep_finite[idx[k]] = false;
                }
            }
            let next_idx: Vec<usize> = idx.iter().zip(&keep).filter(|(_, k)| **k).map(|(i, _)| *i).collect();
            let next: Vec<f64> = cur.iter().zip(&keep).filter(|(_, k)| **k).map(|(x, _)| *x).collect();
            idx = next_idx;
            cur = next;
            if cur.len() < 3 {
                break;
            }
        }
        let mut out = Vec::with_capacity(cur.len());
        let mut full = vec![false; values.len()];
        for (k, ok) in keep_finite.iter().enumerate() {
            if *ok {
                out.push(v[k]);
            }
        }
        let mut seen = 0usize;
        for (i, f) in finite.iter().enumerate() {
            if *f {
                full[i] = keep_finite[seen];
                seen += 1;
            }
        }
        return (out, full);
    }
    let mut full = vec![false; values.len()];
    let mut seen = 0usize;
    for (i, f) in finite.iter().enumerate() {
        if *f {
            full[i] = true;
            seen += 1;
        }
    }
    let _ = seen;
    (v, full)
}

/// The zero point of the reference: the median of the clipped values of `mag + 2.5 log10(flux)`
/// with the count, the standard deviation and the standard error of the mean.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZeroPoint {
    pub zp: Option<f64>,
    pub n: usize,
    pub std: Option<f64>,
    pub sem: Option<f64>,
    /// How many pairs entered the clip, before the rejection.
    pub used: usize,
    /// The instrumental magnitudes `-2.5 log10(flux)` of the pairs, in the order they were made.
    pub inst: Vec<f64>,
    /// Whether the clip kept each pair.
    pub kept: Vec<bool>,
}

/// The summary of a clipped set of zero points, as `summarize` of the reference.
fn summarize(clipped: &[f64], used: usize, inst: Vec<f64>, kept: Vec<bool>) -> ZeroPoint {
    if clipped.is_empty() {
        return ZeroPoint { zp: None, n: 0, std: None, sem: None, used, inst, kept };
    }
    let med = median(clipped);
    let sd = std_dev(clipped);
    let n = clipped.len();
    let sem = if n > 1 && sd.is_finite() { Some(sd / (n as f64).sqrt()) } else { None };
    ZeroPoint { zp: Some(med), n, std: Some(sd), sem, used, inst, kept }
}

/// `_compute_zero_points_mono`: the zero point of a monochrome frame from the stars of a
/// catalogue whose magnitudes are given.
pub fn compute_zero_points_mono(sources: &[Source], mags: &[Option<f64>], plane: &[f32], w: usize, h: usize, clip_sigma: f64) -> ZeroPoint {
    let n = sources.len().min(mags.len());
    let xs: Vec<f64> = sources[..n].iter().map(|s| s.x).collect();
    let ys: Vec<f64> = sources[..n].iter().map(|s| s.y).collect();
    let (r_ap, r_in, r_out) = per_star_radii(&sources[..n]);
    let flux = aperture_photometry_mono(plane, w, h, &xs, &ys, &r_ap, &r_in, &r_out);
    let mut zps = Vec::new();
    let mut inst = Vec::new();
    let mut used = 0usize;
    for i in 0..n {
        let f = flux[i];
        if f <= 0.0 || !f.is_finite() {
            continue;
        }
        let Some(mag) = mags[i] else { continue };
        if !mag.is_finite() {
            continue;
        }
        zps.push(mag + 2.5 * f.log10());
        inst.push(-2.5 * f.log10());
        used += 1;
    }
    let (kept, mask) = sigma_clip(&zps, clip_sigma, 3);
    summarize(&kept, used, inst, mask)
}

/// `_compute_zero_points`: one zero point per channel of a colour frame, the red one on R
/// magnitudes, the green one on V and the blue one on B.
pub fn compute_zero_points_rgb(
    sources: &[Source],
    mags: &[[Option<f64>; 3]],
    planes: [&[f32]; 3],
    w: usize,
    h: usize,
    clip_sigma: f64,
) -> [ZeroPoint; 3] {
    let n = sources.len().min(mags.len());
    let xs: Vec<f64> = sources[..n].iter().map(|s| s.x).collect();
    let ys: Vec<f64> = sources[..n].iter().map(|s| s.y).collect();
    let (r_ap, r_in, r_out) = per_star_radii(&sources[..n]);
    let flux = aperture_photometry_rgb(planes, w, h, &xs, &ys, &r_ap, &r_in, &r_out);
    let mut zps: [Vec<f64>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut inst: [Vec<f64>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut used = 0usize;
    for i in 0..n {
        let f = flux[i];
        if !(f[0] > 0.0 || f[1] > 0.0 || f[2] > 0.0) {
            continue;
        }
        for c in 0..3 {
            if f[c] > 0.0 {
                if let Some(mag) = mags[i][c] {
                    if mag.is_finite() {
                        zps[c].push(mag + 2.5 * f[c].log10());
                        inst[c].push(-2.5 * f[c].log10());
                    }
                }
            }
        }
        used += 1;
    }
    let mut out = [
        ZeroPoint { zp: None, n: 0, std: None, sem: None, used: 0, inst: Vec::new(), kept: Vec::new() },
        ZeroPoint { zp: None, n: 0, std: None, sem: None, used: 0, inst: Vec::new(), kept: Vec::new() },
        ZeroPoint { zp: None, n: 0, std: None, sem: None, used: 0, inst: Vec::new(), kept: Vec::new() },
    ];
    for c in 0..3 {
        let (kept, mask) = sigma_clip(&zps[c], clip_sigma, 3);
        out[c] = summarize(&kept, used, std::mem::take(&mut inst[c]), mask);
    }
    out
}

/// `_mag_from_flux`.
pub fn mag_from_flux(flux: f64, zp: Option<f64>) -> Option<f64> {
    let zp = zp?;
    if flux <= 0.0 || !flux.is_finite() {
        return None;
    }
    Some(-2.5 * flux.log10() + zp)
}

/// `_mu_from_flux`: the surface brightness of a flux spread over an area in arcseconds squared.
pub fn mu_from_flux(flux: f64, area_asec2: f64, zp: Option<f64>) -> Option<f64> {
    let zp = zp?;
    if flux <= 0.0 || area_asec2 <= 0.0 || !flux.is_finite() || !area_asec2.is_finite() {
        return None;
    }
    Some(-2.5 * (flux / area_asec2).log10() + zp)
}

/// `_mag_err_from_flux`, the same form for surface brightness.
pub fn mag_err_from_flux(flux: f64, flux_err: f64, zp_err: Option<f64>) -> Option<f64> {
    let zp_err = zp_err?;
    if flux <= 0.0 || !flux.is_finite() || !flux_err.is_finite() {
        return None;
    }
    let logc = 2.5 / std::f64::consts::LN_10;
    Some((zp_err * zp_err + (logc * (flux_err.max(0.0) / flux)).powi(2)).sqrt())
}

/// `_combine_err`: the statistical error and the systematic floor in quadrature.
pub fn combine_err(stat: Option<f64>, sys: f64) -> Option<f64> {
    if stat.is_none() && sys == 0.0 {
        return None;
    }
    let a = stat.unwrap_or(0.0);
    Some((a * a + sys * sys).sqrt())
}

/// One row of `_BORTLE_BINS`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bortle {
    pub bortle: u8,
    pub label: &'static str,
    pub low: f64,
    pub high: f64,
}

/// `_BORTLE_BINS`, in the order of the reference.
pub const BORTLE_BINS: [(u8, f64, f64, &str); 9] = [
    (1, 21.99, 99.0, "Excellent (B1)"),
    (2, 21.89, 21.99, "Typical Dark (B2)"),
    (3, 21.69, 21.89, "Rural (B3)"),
    (4, 20.49, 21.69, "Rural/Suburban (B4)"),
    (5, 19.50, 20.49, "Suburban (B5)"),
    (6, 18.94, 19.50, "Bright Suburban (B6)"),
    (7, 18.38, 18.94, "Suburban/Urban (B7)"),
    (8, 17.80, 18.38, "City (B8)"),
    (9, -99.0, 17.80, "Inner City (B9)"),
];

/// `_bortle_from_sqm`: the Bortle class of a sky of the given surface brightness.
pub fn bortle_from_sqm(mu: Option<f64>) -> Option<Bortle> {
    let mu = mu?;
    if !mu.is_finite() {
        return None;
    }
    BORTLE_BINS.iter().find(|(_, lo, hi, _)| mu >= *lo && mu < *hi).map(|(b, lo, hi, label)| Bortle {
        bortle: *b,
        label,
        low: *lo,
        high: *hi,
    })
}

/// `_estimate_fwhm_from_sources`: the median full width at half maximum of the second-moment
/// semi-axes, clipped, between 1.5 and 30 pixels.
pub fn estimate_fwhm(axes: &[f64], clip_sigma: f64) -> Option<f64> {
    let a: Vec<f64> = axes.iter().copied().filter(|v| v.is_finite() && *v > 0.3 && *v < 50.0).collect();
    if a.len() < 3 {
        return None;
    }
    let (kept, _) = sigma_clip(&a, clip_sigma, 3);
    if kept.is_empty() {
        return None;
    }
    Some((2.35 * 2.0 * median(&kept)).clamp(1.5, 30.0))
}

/// `_crowding_fraction`: the share of the stars whose background annulus holds another star.
pub fn crowding_fraction(xs: &[f64], ys: &[f64], r_out: &[f64]) -> (f64, usize, usize) {
    let n = xs.len().min(ys.len()).min(r_out.len());
    if n < 2 {
        return (0.0, 0, n);
    }
    let mut crowded = 0usize;
    for i in 0..n {
        let mut best = f64::INFINITY;
        for j in 0..n {
            if i == j {
                continue;
            }
            let d2 = (xs[j] - xs[i]).powi(2) + (ys[j] - ys[i]).powi(2);
            best = best.min(d2);
        }
        if best.sqrt() <= r_out[i] {
            crowded += 1;
        }
    }
    (crowded as f64 / n as f64, crowded, n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_circle_weighs_its_pixels_by_the_subpixel_grid() {
        // A unit image: the flux is the area the twenty-five sample points describe.
        let plane = vec![1.0_f32; 40 * 40];
        let area = sum_circle(&plane, 40, 40, 20.0, 20.0, 4.0);
        // The grid of twenty-five samples reproduces the analytic area to a sample point.
        assert!((area - std::f64::consts::PI * 16.0).abs() < 0.5, "{area}");
        // A sample point exactly on the boundary is outside, as the reference counts it.
        assert!(area <= 49.96 + 1e-9, "{area}");
        // Away from the edges the area of an annulus is the difference of its circles.
        let ring = sum_circann(&plane, 40, 40, 20.0, 20.0, 6.0, 9.0);
        let (a9, a6) = (sum_circle(&plane, 40, 40, 20.0, 20.0, 9.0), sum_circle(&plane, 40, 40, 20.0, 20.0, 6.0));
        assert!((ring - (a9 - a6)).abs() < 1.0, "{ring} {}", a9 - a6);
        // A circle that leaves the frame only sums what is inside it.
        let corner = sum_circle(&plane, 40, 40, 0.0, 0.0, 4.0);
        assert!(corner > 0.0 && corner < area);
    }

    #[test]
    fn the_flux_of_a_star_is_its_sum_less_the_annulus() {
        // A Gaussian star on a flat background of 0.5: the net flux must recover the star.
        let (w, h) = (64usize, 64usize);
        let mut plane = vec![0.5_f32; w * h];
        let (cx, cy, sigma, amp) = (31.7_f64, 32.3_f64, 1.0_f64, 4.0_f64);
        let mut total = 0.0_f64;
        for y in 0..h {
            for x in 0..w {
                let d2 = (x as f64 - cx).powi(2) + (y as f64 - cy).powi(2);
                let v = amp * (-d2 / (2.0 * sigma * sigma)).exp();
                total += v;
                plane[y * w + x] += v as f32;
            }
        }
        let src = Source { x: cx, y: cy, a: sigma, b: sigma };
        let (r_ap, r_in, r_out) = per_star_radii(&[src]);
        let flux = aperture_photometry_mono(&plane, w, h, &[cx], &[cy], &r_ap, &r_in, &r_out);
        // The aperture is 1.5 FWHM wide in radius: it holds the star almost entirely.
        assert!((flux[0] - total).abs() / total < 2.0e-2, "{} vs {}", flux[0], total);
        // And a flat frame has no net flux at all.
        let flat = vec![0.5_f32; w * h];
        let zero = aperture_photometry_mono(&flat, w, h, &[cx], &[cy], &r_ap, &r_in, &r_out);
        // A flat frame leaves the bias of the grid, well under a pixel of background.
        assert!(zero[0].abs() < 0.5, "{}", zero[0]);
    }

    #[test]
    fn the_radii_follow_the_second_moments() {
        let (r_ap, r_in, r_out) = per_star_radii(&[Source { x: 0.0, y: 0.0, a: 2.0, b: 2.0 }]);
        let fwhm = 2.35_f64 * 4.0;
        assert!((r_ap[0] - (1.5 * fwhm).clamp(2.0, 15.0)).abs() < 1e-12);
        assert!((r_in[0] - (3.0 * fwhm).max(r_ap[0] + 1.0)).abs() < 1e-12);
        assert!((r_out[0] - (4.5 * fwhm).max(r_in[0] + 2.0)).abs() < 1e-12);
        // A tiny star keeps the smallest aperture and a wide one the largest.
        let small = per_star_radii(&[Source { x: 0.0, y: 0.0, a: 0.2, b: 0.2 }]);
        assert_eq!(small.0[0], R_AP_MIN);
        let wide = per_star_radii(&[Source { x: 0.0, y: 0.0, a: 12.0, b: 12.0 }]);
        assert_eq!(wide.0[0], R_AP_MAX);
        // Without a measurement the fallback is the largest aperture over the factor.
        let none = per_star_radii(&[Source { x: 0.0, y: 0.0, a: f64::NAN, b: f64::NAN }]);
        assert!((none.0[0] - R_AP_MAX).abs() < 1e-9);
    }

    #[test]
    fn the_clip_rejects_the_outliers_of_a_small_set() {
        let values = [10.0, 10.1, 9.9, 10.2, 10.05, 9.95, 10.15, 9.85, 10.0, 60.0];
        let (kept, mask) = sigma_clip(&values, 2.5, 3);
        assert_eq!(kept.len(), 9, "{kept:?}");
        assert_eq!(mask, vec![true, true, true, true, true, true, true, true, true, false]);
        // Fewer than three values cannot be clipped, and non-finite ones never survive.
        let (two, mask) = sigma_clip(&[1.0, f64::NAN, 3.0], 2.5, 3);
        assert_eq!(two, vec![1.0, 3.0]);
        assert_eq!(mask, vec![true, false, true]);
    }

    #[test]
    fn the_zero_point_is_the_median_of_the_pairs() {
        // Five stars whose catalogue magnitude is the instrumental one plus 20.
        let (w, h) = (96usize, 96usize);
        let mut plane = vec![0.0_f32; w * h];
        let positions = [(24.3, 24.7), (70.2, 26.1), (26.6, 72.4), (72.5, 70.8), (48.4, 48.4)];
        let fluxes = [500.0_f64, 300.0, 200.0, 120.0, 80.0];
        let mut sources = Vec::new();
        let mut mags = Vec::new();
        for (i, (x, y)) in positions.iter().enumerate() {
            // A flat disc of the given flux, two pixels in radius, on nothing.
            for yy in 0..h {
                for xx in 0..w {
                    let d2 = (xx as f64 - x).powi(2) + (yy as f64 - y).powi(2);
                    if d2 <= 4.0 {
                        plane[yy * w + xx] += (fluxes[i] / (std::f64::consts::PI * 4.0)) as f32;
                    }
                }
            }
            sources.push(Source { x: *x, y: *y, a: 0.5, b: 0.5 });
            mags.push(Some(-2.5 * fluxes[i].log10() + 20.0));
        }
        let zp = compute_zero_points_mono(&sources, &mags, &plane, w, h, 2.5);
        assert_eq!(zp.used, 5);
        assert_eq!(zp.n, 5);
        let value = zp.zp.expect("a zero point");
        assert!((value - 20.0).abs() < 0.05, "{value}");
        assert!(zp.std.expect("a deviation") < 0.2);
        assert!(zp.sem.expect("a standard error") < 0.1);
        assert_eq!(zp.inst.len(), 5);
    }

    #[test]
    fn the_magnitudes_and_the_bortle_class_follow_the_reference_tables() {
        assert_eq!(mag_from_flux(100.0, Some(20.0)), Some(15.0));
        assert_eq!(mag_from_flux(-1.0, Some(20.0)), None);
        assert_eq!(mag_from_flux(1.0, None), None);
        assert!((mu_from_flux(100.0, 4.0, Some(20.0)).expect("a surface brightness") - 16.50515).abs() < 1e-5);
        assert_eq!(mu_from_flux(100.0, 0.0, Some(20.0)), None);
        // The same functional form for the error: 1.0857 times the relative flux error.
        let err = mag_err_from_flux(100.0, 1.0, Some(0.0)).expect("an error");
        assert!((err - 1.08573e-2).abs() < 1e-6, "{err}");
        assert!((combine_err(Some(0.1), 0.1).expect("a total") - 0.1414213).abs() < 1e-6);
        assert_eq!(combine_err(None, 0.0), None);
        assert_eq!(bortle_from_sqm(Some(21.95)).map(|b| b.bortle), Some(2));
        assert_eq!(bortle_from_sqm(Some(19.0)).map(|b| b.bortle), Some(6));
        assert_eq!(bortle_from_sqm(Some(22.4)).map(|b| b.bortle), Some(1));
        assert_eq!(bortle_from_sqm(Some(17.0)).map(|b| b.bortle), Some(9));
        assert!(bortle_from_sqm(None).is_none());
    }

    #[test]
    fn the_fwhm_and_the_crowding_come_from_the_star_list() {
        let axes = [1.2, 1.4, 1.3, 9.0];
        let fwhm = estimate_fwhm(&axes, 2.5).expect("a width");
        assert!((fwhm - 2.35 * 2.0 * 1.35).abs() < 0.2, "{fwhm}");
        assert!(estimate_fwhm(&[1.0], 2.5).is_none());
        let (frac, crowded, n) = crowding_fraction(&[0.0, 100.0, 101.0], &[0.0, 100.0, 100.5], &[5.0, 20.0, 20.0]);
        assert_eq!((crowded, n), (2, 3));
        assert!((frac - 2.0 / 3.0).abs() < 1e-12);
        assert_eq!(crowding_fraction(&[0.0], &[0.0], &[5.0]), (0.0, 0, 1));
    }

    #[test]
    fn the_colour_zero_points_are_one_per_channel() {
        let (w, h) = (64usize, 64usize);
        let mut data = vec![0.0_f32; w * h * 3];
        let (x, y) = (30.3_f64, 32.6_f64);
        for yy in 0..h {
            for xx in 0..w {
                let d2 = (xx as f64 - x).powi(2) + (yy as f64 - y).powi(2);
                if d2 <= 4.0 {
                    for c in 0..3 {
                        data[(yy * w + xx) * 3 + c] = 10.0 * (c + 1) as f32;
                    }
                }
            }
        }
        let planes = [&data[0..], &data[1..], &data[2..]];
        // The planes of an interleaved buffer are not contiguous: build three plain ones.
        let r: Vec<f32> = (0..w * h).map(|i| data[i * 3]).collect();
        let g: Vec<f32> = (0..w * h).map(|i| data[i * 3 + 1]).collect();
        let b: Vec<f32> = (0..w * h).map(|i| data[i * 3 + 2]).collect();
        let _ = planes;
        let src = Source { x, y, a: 1.2, b: 1.2 };
        let mags = [[Some(15.0), Some(16.0), Some(17.0)]];
        let zp = compute_zero_points_rgb(&[src], &mags, [&r, &g, &b], w, h, 2.5);
        let area = std::f64::consts::PI * 4.0;
        for (c, z) in zp.iter().enumerate() {
            let f = 10.0 * (c + 1) as f64 * area;
            let expected = [15.0, 16.0, 17.0][c] + 2.5 * f.log10();
            let value = z.zp.expect("a zero point");
            assert!((value - expected).abs() < 0.05, "channel {c}: {value} vs {expected}");
        }
    }
}
