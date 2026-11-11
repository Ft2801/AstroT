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
// -----------------------------------------------------------------------------

//! SSSC, the Spectrophotometric Standard Star Calibration of SASPro (`sssc.py`). Where SPCC
//! presumes the quantum efficiency curve of the sensor, SSSC leaves it out: the catalogue fluxes
//! are the Gaia spectra of the field through the filter curves alone, and the response of the
//! whole system is solved from the stars. With few stars (Stage 1) that is one gain per channel,
//! from 50 stars on (Stage 2) a colour-dependent gain in the ratio space, the slope-only, affine
//! or quadratic model with the smallest residual. The pixels are corrected around the median of
//! each channel (`_pivot_scale_channel`), green being the reference.

use astrot_core::{CardValue, Error, Image, Result};
use astrot_ops::spcc::XpSampled;
use astrot_ops::spcc_gaia::Sample;
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// `_STAGE1_MIN`, `_STAGE2_MIN`, `_STAGE3_MIN` of the reference.
const STAGE1_MIN: usize = 5;
const STAGE2_MIN: usize = 50;
const STAGE3_MIN: usize = 200;

/// The solved system response: the stage, the scalar gains `k` and the Stage 2 polynomials that
/// map the measured R/G and B/G ratios on the catalogue ones (`a x^2 + b x + c`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Response {
    pub stage: u8,
    pub k: [f64; 3],
    pub coeff_r: Option<[f64; 3]>,
    pub coeff_b: Option<[f64; 3]>,
    pub model: &'static str,
    pub rms: f64,
    pub stars: usize,
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    crate::parx::sort_total64(&mut v[..]);
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { 0.5 * (v[n / 2 - 1] + v[n / 2]) }
}

fn poly(c: [f64; 3], x: f64) -> f64 {
    c[0] * x * x + c[1] * x + c[2]
}

/// The relative RMS of `pred` against `expected`, `_rms_frac`.
fn rms_frac(pred: &[f64], expected: &[f64]) -> f64 {
    let n = pred.len().max(1) as f64;
    (pred.iter().zip(expected).map(|(p, e)| (p / e.max(1e-12) - 1.0).powi(2)).sum::<f64>() / n).sqrt()
}

/// Least squares of `y` on the columns of `x` (two or three of them), by the normal equations.
fn least_squares<const N: usize>(rows: &[[f64; N]], y: &[f64]) -> Option<[f64; N]> {
    let mut a = [[0.0f64; N]; N];
    let mut b = [0.0f64; N];
    for (r, &yy) in rows.iter().zip(y) {
        for i in 0..N {
            b[i] += r[i] * yy;
            for j in 0..N {
                a[i][j] += r[i] * r[j];
            }
        }
    }
    // Gaussian elimination with partial pivoting.
    for col in 0..N {
        let pivot = (col..N).max_by(|&p, &q| a[p][col].abs().total_cmp(&a[q][col].abs()))?;
        if a[pivot][col].abs() < 1e-18 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        let (pivot_row, pivot_b) = (a[col], b[col]);
        for row in col + 1..N {
            let f = a[row][col] / pivot_row[col];
            for (cell, p) in a[row].iter_mut().zip(pivot_row.iter()).skip(col) {
                *cell -= f * p;
            }
            b[row] -= f * pivot_b;
        }
    }
    let mut x = [0.0f64; N];
    for i in (0..N).rev() {
        let s: f64 = (i + 1..N).map(|k| a[i][k] * x[k]).sum();
        x[i] = (b[i] - s) / a[i][i];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// `_solve_system_response`, Stages 1 and 2 (the ones the pixels are corrected with).
pub(crate) fn solve(samples: &[Sample]) -> Result<Response> {
    let valid: Vec<&Sample> =
        samples.iter().filter(|s| [s.cat_rg, s.cat_bg, s.img_rg, s.img_bg].iter().all(|v| v.is_finite() && *v > 0.0)).collect();
    let n = valid.len();
    if n < STAGE1_MIN {
        return Err(Error::param("sssc_calibrate", format!("Too few valid calibrator stars ({n}). Need at least {STAGE1_MIN}.")));
    }
    let meas_rg: Vec<f64> = crate::parx::map_collect(&valid[..], |s| s.img_rg);
    let meas_bg: Vec<f64> = crate::parx::map_collect(&valid[..], |s| s.img_bg);
    let exp_rg: Vec<f64> = crate::parx::map_collect(&valid[..], |s| s.cat_rg);
    let exp_bg: Vec<f64> = crate::parx::map_collect(&valid[..], |s| s.cat_bg);
    // Stage 1: the median of measured over expected, green being the reference.
    let mut q_rg: Vec<f64> = meas_rg.iter().zip(&exp_rg).map(|(m, e)| m / e).collect();
    let mut q_bg: Vec<f64> = meas_bg.iter().zip(&exp_bg).map(|(m, e)| m / e).collect();
    let k_r = median(&mut q_rg).clamp(0.1, 10.0);
    let k_b = median(&mut q_bg).clamp(0.1, 10.0);
    let resid = |m: &[f64], e: &[f64], k: f64| m.iter().zip(e).map(|(m, e)| m / (k * e) - 1.0).collect::<Vec<f64>>();
    let (r_rg, r_bg) = (resid(&meas_rg, &exp_rg, k_r), resid(&meas_bg, &exp_bg, k_b));
    let rms1 = (r_rg.iter().zip(&r_bg).map(|(a, b)| a * a + b * b).sum::<f64>() / n as f64 / 2.0).sqrt();
    let mut out = Response { stage: 1, k: [k_r, 1.0, k_b], coeff_r: None, coeff_b: None, model: "scalar", rms: rms1, stars: n };
    if n < STAGE2_MIN {
        return Ok(out);
    }
    // Stage 2: the stars past three MADs of the Stage 1 residual are left out of the fit.
    let raw: Vec<f64> = r_rg.iter().zip(&r_bg).map(|(a, b)| a.abs() + b.abs()).collect();
    let med = median(&mut raw.clone());
    let mad = median(&mut crate::parx::map_collect(&raw[..], |v| (v - med).abs())) * 1.4826;
    let keep: Vec<usize> = (0..n).filter(|&i| mad <= 0.0 || raw[i] < med + 3.0 * mad).collect();
    let pick = |v: &[f64]| crate::parx::map_collect(&keep[..], |&i| v[i]);
    let (mrg, erg, mbg, ebg) = (pick(&meas_rg), pick(&exp_rg), pick(&meas_bg), pick(&exp_bg));
    // Slope only, through the origin.
    let slope = |m: &[f64], e: &[f64]| {
        let den: f64 = m.iter().map(|v| v * v).sum();
        if den > 0.0 { m.iter().zip(e).map(|(a, b)| a * b).sum::<f64>() / den } else { 1.0 }
    };
    let (sr, sb) = (slope(&mrg, &erg), slope(&mbg, &ebg));
    let apply = |c: [f64; 3], m: &[f64]| crate::parx::map_collect(m, |&x| poly(c, x));
    let mut candidates: Vec<([f64; 3], [f64; 3], &'static str)> = vec![([0.0, sr, 0.0], [0.0, sb, 0.0], "slope-only")];
    let lin = |m: &[f64], e: &[f64]| least_squares::<2>(&crate::parx::map_collect(m, |&x| [x, 1.0]), e);
    if let (Some([ar, br]), Some([ab, bb])) = (lin(&mrg, &erg), lin(&mbg, &ebg)) {
        candidates.push(([0.0, ar, br], [0.0, ab, bb], "affine"));
    }
    if mrg.len() >= 6 {
        let quad = |m: &[f64], e: &[f64]| least_squares::<3>(&crate::parx::map_collect(m, |&x| [x * x, x, 1.0]), e);
        if let (Some(cr), Some(cb)) = (quad(&mrg, &erg), quad(&mbg, &ebg)) {
            // The quadratic is kept only when it stays positive over every star and is not wild.
            let positive = apply(cr, &meas_rg).iter().all(|v| *v > 0.0) && apply(cb, &meas_bg).iter().all(|v| *v > 0.0);
            if positive && cr[0].abs() < 1e6 && cb[0].abs() < 1e6 {
                candidates.push((cr, cb, "quadratic"));
            }
        }
    }
    let score = |(cr, cb, _): &([f64; 3], [f64; 3], &str)| rms_frac(&apply(*cr, &mrg), &erg) + rms_frac(&apply(*cb, &mbg), &ebg);
    let Some(best) = candidates.iter().min_by(|a, b| score(a).total_cmp(&score(b))).copied() else { return Ok(out) };
    let (pr, pb) = (apply(best.0, &meas_rg), apply(best.1, &meas_bg));
    // The residual of the model: what it predicts for each star against the catalogue ratio.
    let (rr, rb) = (rms_frac(&pr, &exp_rg), rms_frac(&pb, &exp_bg));
    let rms2 = ((rr * rr + rb * rb) / 2.0).sqrt();
    out.stage = 2;
    out.coeff_r = Some(best.0);
    out.coeff_b = Some(best.1);
    out.model = best.2;
    // `[degenerate→S1 fallback]`: a residual that is not a number keeps the Stage 1 one.
    out.rms = if rms2.is_finite() && rms2 < 1e6 { rms2 } else { rms1 };
    Ok(out)
}

/// `apply_sssc_correction`: red and blue scaled around their median, by the Stage 2 polynomial of
/// the pixel's own ratio or the Stage 1 gain, every factor between 0.25 and 4; green untouched.
pub(crate) fn apply(planes: [&mut [f32]; 3], r: &Response) {
    let [red, green, blue] = planes;
    let med = |p: &[f32]| median(&mut crate::parx::map_collect(p, |v| f64::from(*v)));
    let (pivot_r, pivot_b) = (med(red), med(blue));
    const EPS: f64 = 1e-8;
    for i in 0..green.len() {
        let g = f64::from(green[i]).max(EPS);
        let (rv, bv) = (f64::from(red[i]), f64::from(blue[i]));
        let (gain_r, gain_b) = match (r.coeff_r, r.coeff_b) {
            (Some(cr), Some(cb)) => {
                let (rg, bg) = (rv / g, bv / g);
                (poly(cr, rg).clamp(0.25, 4.0) / rg.max(EPS), poly(cb, bg).clamp(0.25, 4.0) / bg.max(EPS))
            }
            _ => ((1.0 / r.k[0].max(EPS)).clamp(0.25, 4.0), (1.0 / r.k[2].max(EPS)).clamp(0.25, 4.0)),
        };
        red[i] = (pivot_r + (rv - pivot_r) * gain_r).clamp(0.0, 1.0) as f32;
        blue[i] = (pivot_b + (bv - pivot_b) * gain_b).clamp(0.0, 1.0) as f32;
        green[i] = green[i].clamp(0.0, 1.0);
    }
}

/// The curve of a filter of the SPCC database by its name, among every filter list.
fn filter_curve(db: &super::spectral::SpccDatabase, name: &str) -> Result<Option<XpSampled>> {
    let name = name.trim();
    if name.is_empty() || name == "(None)" {
        return Ok(None);
    }
    let object = db
        .mono_filters
        .iter()
        .flatten()
        .chain(db.osc_filters.iter())
        .chain(db.osc_lpf.iter())
        .find(|o| o.name == name)
        .ok_or_else(|| Error::param("sssc_calibrate", format!("The filter \"{name}\" is not in the database, aborting.")))?;
    XpSampled::from_curve(&object.curve.x, &object.curve.y)
        .map(Some)
        .map_err(|_| Error::param("sssc_calibrate", format!("The curve of \"{name}\" cannot be interpolated, aborting.")))
}

fn ones() -> XpSampled {
    let mut c = XpSampled::zeros();
    c.y.iter_mut().for_each(|v| *v = 1.0);
    c
}

fn parse_sssc(args: &[String]) -> Result<Value> {
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(
            "sssc_calibrate [-r=filter] [-g=filter] [-b=filter] [-lp=filter] [-lp2=filter] [-neutralize] [-maxstars=500]",
        ));
    }
    let text = |k: &str| words::opt(args, k).unwrap_or("").to_string();
    let max_stars =
        words::opt(args, "maxstars").map(|v| v.parse::<i64>()).transpose().map_err(|_| Error::param("maxstars", "not a number"))?;
    Ok(json!({
        "r_filter": text("r"),
        "g_filter": text("g"),
        "b_filter": text("b"),
        "lp1": text("lp"),
        "lp2": text("lp2"),
        "neutralize": words::flag(args, "neutralize"),
        "maxstars": max_stars.unwrap_or(500),
    }))
}

fn exec_sssc(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let s = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let img = e.image.as_ref().ok_or(Error::NoImage)?;
    if img.channels() != 3 {
        return Err(Error::param("sssc_calibrate", "Active document must be RGB."));
    }
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
        .ok_or_else(|| Error::param("sssc_calibrate", "The image has to be plate solved first."))?;
    let (r_name, g_name, b_name) = (s("r_filter"), s("g_filter"), s("b_filter"));
    if [&r_name, &g_name, &b_name].iter().all(|n| n.trim().is_empty() || n.as_str() == "(None)") {
        return Err(Error::param("sssc_calibrate", "Select at least one R/G/B filter."));
    }
    let db = super::spectral::load_database(&super::spectral::database_dir()?)?;
    // `T_sys = T_filter x LP1 x LP2`: no sensor curve.
    let mut lp = ones();
    for name in [s("lp1"), s("lp2")] {
        if let Some(c) = filter_curve(&db, &name)? {
            lp.multiply(&c);
        }
    }
    let mut responses = [ones(), ones(), ones()];
    for (slot, name) in responses.iter_mut().zip([&r_name, &g_name, &b_name]) {
        if let Some(c) = filter_curve(&db, name)? {
            *slot = c;
        }
        slot.multiply(&lp);
    }
    // The green integrals use the part of the curve above 70.7 % of its peak, as the reference
    // does, so the shoulders the red and blue filters share do not leak into the reference.
    let peak = responses[1].y.iter().cloned().fold(0.0f64, f64::max);
    if peak > 0.0 {
        responses[1].y.iter_mut().for_each(|v| {
            if *v < 0.707 * peak {
                *v = 0.0;
            }
        });
    }
    let ranges = astrot_ops::spcc_gaia::channel_ranges(false, [0.0; 3], [0.0; 3]);
    let mut messages = vec![format!("SSSC: filters R \"{r_name}\", G \"{g_name}\", B \"{b_name}\" (no sensor curve)")];
    // The stars of the field, as SPCC fetches them.
    let (w, h) = (img.width(), img.height());
    let centre = wcs
        .pixel_to_world([w as f64 / 2.0, h as f64 / 2.0])
        .ok_or_else(|| Error::param("sssc_calibrate", "the image centre cannot be projected"))?;
    let scale = wcs.pixel_scale();
    let radius = (scale[0].abs() + scale[1].abs()) * 0.5 * ((w * w + h * h) as f64).sqrt() * 0.5 / 3600.0;
    let max_stars = p.get("maxstars").and_then(Value::as_i64).unwrap_or(500).clamp(10, 5000) as usize;
    let limit_mag = super::catalogue::compute_mag_limit_from_position_and_fov(centre[0], centre[1], radius * 2.0, max_stars).min(17.6);
    // Offline, the Gaia Local Library takes the place of the archive (`_use_gaia_fallback`).
    let rows = if e.require_online("sssc_calibrate").is_err() {
        messages.push("Offline: the stars come from the Gaia Local Library".into());
        super::gaia_library::local_cone(centre[0], centre[1], radius.max(0.001), Some(limit_mag), max_stars)
            .map_err(|err| Error::param("sssc_calibrate", format!("offline and {err}")))?
    } else {
        let gaia = astrot_net::table("gaia")
            .or_else(|| astrot_net::table("gaiadr3"))
            .ok_or_else(|| Error::param("sssc_calibrate", "the Gaia catalogue is not available; check the network"))?;
        astrot_net::cone_search(gaia, centre[0], centre[1], radius.max(0.001), Some(limit_mag), max_stars)
            .map_err(|err| Error::param("sssc_calibrate", format!("the Gaia query failed: {err}")))?
    };
    messages.push(format!("{} Gaia stars in the field (limit magnitude {limit_mag:.2})", rows.len()));
    let table = super::spectral::load_xp_table();
    let (fwhm, found) = super::stars::measure_image_fwhm_stars(e, img, 1)?;
    let fwhm = if found < 1 || fwhm == 0.0 { 6.0 } else { f64::from(fwhm) };
    let phot = super::stars::phot_set_for_image(e, img);
    let inner = 7.0f64.max(3.0 * fwhm);
    let config = astrot_ops::pcc::ApertureConfig {
        aperture: 0.5 * fwhm * phot.auto_aperture_factor,
        inner,
        outer: inner + 10.0,
        minval: phot.minval,
        maxval: phot.maxval,
    };
    let mut planes: Vec<Vec<f32>> = img.planes().take(3).map(<[f32]>::to_vec).collect();
    if p.get("neutralize").and_then(Value::as_bool).unwrap_or(false) {
        // "BG Neutralize": the three backgrounds brought to their mean before the photometry.
        let bg: Vec<f64> = crate::parx::map_collect(&planes[..], |pl| astrot_ops::pcc::robust_background(pl, -2.8, 2.0));
        let mean = bg.iter().sum::<f64>() / 3.0;
        crate::parx::each_mut_zip(&mut (planes)[..], &(bg)[..], |pl, b| {
            pl.iter_mut().for_each(|v| *v = (f64::from(*v) - b + mean) as f32);
        });
        messages.push("Background neutralized for the measurement".into());
    }
    let measured = super::spectral::measure_catalogue_stars(&planes, w, h, &wcs, &rows, &table, &responses, &ranges, config);
    let response = solve(&measured.samples)?;
    let stage_name = ["", "Stage 1 (scalar)", "Stage 2 (band-level)"][response.stage as usize];
    messages.push(format!("[SSSC] {} calibrator stars, {stage_name}", response.stars));
    messages.push(format!("[SSSC] Stage 1 gains: k_R={:.4}  k_G=1.0000  k_B={:.4}", response.k[0], response.k[2]));
    if let (Some(cr), Some(cb)) = (response.coeff_r, response.coeff_b) {
        messages.push(format!(
            "[SSSC] Stage 2 model={}  R/G: {:.4} {:.4} {:.4}  B/G: {:.4} {:.4} {:.4}",
            response.model, cr[0], cr[1], cr[2], cb[0], cb[1], cb[2]
        ));
    }
    messages.push(format!("[SSSC] residual RMS={:.4}", response.rms));
    if response.stars >= STAGE3_MIN {
        messages
            .push("[SSSC] Stage 3 star count reached: the pixels are still corrected with the Stage 2 gains, as in the reference.".into());
    }
    let image: &mut Image = e.image_mut()?;
    let n = w * h;
    {
        let (p0, rest) = image.data_mut().split_at_mut(n);
        let (p1, p2) = rest.split_at_mut(n);
        apply([p0, p1, &mut p2[..n]], &response);
    }
    image.meta.set("SSSC_STG", CardValue::Real(f64::from(response.stage)), "SSSC calibration stage");
    image.meta.set("SSSC_NST", CardValue::Real(response.stars as f64), "Stars used by the SSSC calibration");
    image.meta.set("SSSC_KR", CardValue::Real(response.k[0]), "SSSC red gain");
    image.meta.set("SSSC_KB", CardValue::Real(response.k[2]), "SSSC blue gain");
    Ok(Outcome {
        messages,
        data: Some(
            json!({ "stage": response.stage, "stars": response.stars, "k": response.k, "model": response.model, "rms": response.rms }),
        ),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "sssc_calibrate",
        aliases: &["standard_star_calibration"],
        usage: "sssc_calibrate [-r=filter] [-g=filter] [-b=filter] [-lp=filter] [-lp2=filter] [-neutralize] [-maxstars=500]",
        summary: "SSSC: spectrophotometric standard star calibration, the system response solved from the Gaia spectra through the filter curves alone",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: true,
        parse: parse_sssc,
        exec: exec_sssc,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn samples(n: usize, kr: f64, kb: f64) -> Vec<Sample> {
        (0..n)
            .map(|i| {
                let cat_rg = 0.6 + i as f64 * 0.02;
                let cat_bg = 1.4 - i as f64 * 0.015;
                Sample { cat_rg, cat_bg, img_rg: cat_rg * kr, img_bg: cat_bg * kb }
            })
            .collect()
    }

    /// Stage 1 with few stars: the gains are the median ratios of measured over expected.
    #[test]
    fn few_stars_give_the_scalar_gains_of_stage_one() {
        let r = solve(&samples(20, 1.25, 0.8)).unwrap();
        assert_eq!(r.stage, 1);
        assert!((r.k[0] - 1.25).abs() < 1e-9 && (r.k[2] - 0.8).abs() < 1e-9, "{r:?}");
        assert!(solve(&samples(3, 1.0, 1.0)).is_err(), "fewer than five stars");
    }

    /// Stage 2 from 50 stars: the fitted model maps the measured ratios back on the expected ones.
    #[test]
    fn many_stars_fit_the_colour_dependent_model_of_stage_two() {
        let s = samples(80, 1.25, 0.8);
        let r = solve(&s).unwrap();
        assert_eq!(r.stage, 2);
        let cr = r.coeff_r.unwrap();
        for x in &s {
            assert!((poly(cr, x.img_rg) - x.cat_rg).abs() < 1e-6, "{r:?}");
        }
        assert!(r.rms < 1e-6);
    }

    /// The correction scales red and blue around their median and leaves green alone.
    #[test]
    fn the_correction_divides_by_the_gain_around_the_median() {
        let r = Response { stage: 1, k: [2.0, 1.0, 0.5], coeff_r: None, coeff_b: None, model: "scalar", rms: 0.0, stars: 10 };
        let (mut red, mut green, mut blue) = (vec![0.2f32, 0.4, 0.6], vec![0.5f32; 3], vec![0.2f32, 0.3, 0.4]);
        apply([&mut red, &mut green, &mut blue], &r);
        // Red: median 0.4, half the distance to it; blue: median 0.3, twice the distance.
        assert!((red[0] - 0.3).abs() < 1e-6 && (red[2] - 0.5).abs() < 1e-6, "{red:?}");
        assert!((blue[0] - 0.1).abs() < 1e-6 && (blue[2] - 0.5).abs() < 1e-6, "{blue:?}");
        assert_eq!(green, vec![0.5f32; 3]);
    }
}
