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
//
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{CardValue, Error, Image, Result};
use astrot_ops::pcc::{ApertureConfig, Star, apply, calibrate_with_aperture, gaia_bp_rp_to_bv, robust_background};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PccParams {
    catalog: String,
    catfile: Option<String>,
    limitmag: Option<f64>,
    relative_mag: bool,
    radius: f64,
    max: usize,
    bgtol_low: f64,
    bgtol_high: f64,
    neutralize: bool,
    aperture: f64,
    inner: f64,
    outer: f64,
    dist: Option<String>,
    /// Calibrate even when the plate solution does not fit the stars.
    #[serde(default)]
    nocheck: bool,
}

const USAGE: &str = "pcc [-catalog=gaia|gaiadr3|apass|nomad|tycho2|bsc|simbad|local] [-catfile=file.csv] \
[-limitmag=20] [-radius=1.0] [-max=3000] [-bgtol=-2.8,2.0] [-noneutralize] [-aperture=10] [-annulus=20,30] [-dist=file.csv] [-nocheck]";

fn parse_limit(text: &str) -> Result<(f64, bool)> {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('+') {
        return Ok((words::num(rest, "limitmag")?, true));
    }
    if let Some(rest) = text.strip_prefix('-') {
        return Ok((-words::num(rest, "limitmag")?, true));
    }
    Ok((words::num(text, "limitmag")?, false))
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = PccParams {
        catalog: "gaia".into(),
        catfile: None,
        limitmag: None,
        relative_mag: false,
        radius: 1.0,
        max: 3000,
        bgtol_low: -2.8,
        bgtol_high: 2.0,
        neutralize: true,
        aperture: 10.0,
        inner: 20.0,
        outer: 30.0,
        dist: None,
        nocheck: false,
    };
    for a in args {
        if !a.starts_with('-') {
            return Err(words::usage_err(USAGE));
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "catalog" | "cat" => p.catalog = words::opt(args, key).unwrap_or("gaia").to_ascii_lowercase(),
            "catfile" => p.catfile = words::opt(args, "catfile").map(str::to_string),
            "limitmag" => {
                let (mag, relative) = parse_limit(words::opt(args, "limitmag").unwrap_or("20"))?;
                p.limitmag = Some(mag);
                p.relative_mag = relative;
            }
            "radius" => p.radius = words::num(words::opt(args, "radius").unwrap_or("1"), "radius")?,
            "max" => p.max = words::int(words::opt(args, "max").unwrap_or("3000"), "max")?.clamp(10, 100_000) as usize,
            "bgtol" => {
                let text = words::opt(args, "bgtol").unwrap_or("-2.8,2.0");
                let parts: Vec<&str> = text.split(',').collect();
                if parts.len() != 2 {
                    return Err(Error::param("pcc", "-bgtol takes two values, the lower and the upper tolerance"));
                }
                p.bgtol_low = words::num(parts[0], "bgtol")?;
                p.bgtol_high = words::num(parts[1], "bgtol")?;
            }
            "neutralize" => p.neutralize = true,
            "noneutralize" => p.neutralize = false,
            "nocheck" => p.nocheck = true,
            "aperture" => p.aperture = words::num(words::opt(args, "aperture").unwrap_or("10"), "aperture")?,
            "annulus" => {
                let text = words::opt(args, "annulus").unwrap_or("20,30");
                let parts: Vec<&str> = text.split(',').collect();
                if parts.len() != 2 {
                    return Err(Error::param("pcc", "-annulus takes the inner and the outer radius"));
                }
                p.inner = words::num(parts[0], "annulus")?;
                p.outer = words::num(parts[1], "annulus")?;
            }
            "dist" => p.dist = words::opt(args, "dist").map(str::to_string),
            _ => return Err(Error::param("pcc", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if !(0.01..=10.0).contains(&p.radius) {
        return Err(Error::param("pcc", "-radius runs from 0.01 to 10 degrees"));
    }
    if p.catalog == "local" && p.catfile.is_none() {
        return Err(Error::param("pcc", "-catalog=local needs -catfile=file.csv"));
    }
    if p.catalog != "local" && astrot_net::table(&p.catalog).is_none() {
        let names: Vec<&str> = astrot_net::TABLES.iter().map(|t| t.name).collect();
        return Err(Error::param("pcc", format!("-catalog={}, it is one of local, {}", p.catalog, names.join(", "))));
    }
    if p.aperture <= 0.0 || p.inner <= p.aperture || p.outer <= p.inner {
        return Err(Error::param("pcc", "the aperture must be positive and the annulus outside it"));
    }
    ser(&p)
}

/// A local catalogue CSV: `ra,dec,bv,teff` with a header; `bv` may be replaced by `bp_rp`,
/// which is converted with the polynomial of the reference.
fn read_local(path: &std::path::Path) -> Result<Vec<Star>> {
    let text = std::fs::read_to_string(path).map_err(|err| Error::param("pcc", format!("could not read {}: {err}", path.display())))?;
    let mut header: Option<Vec<String>> = None;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        let Some(cols) = header.as_ref() else {
            header = Some(crate::parx::map_collect(&fields[..], |f| f.trim_start_matches('\u{feff}').to_ascii_lowercase()));
            continue;
        };
        if fields.len() != cols.len() {
            return Err(Error::param("pcc", format!("malformed line in {}: {line}", path.display())));
        }
        let at = |name: &str| cols.iter().position(|c| c == name);
        let value = |name: &str| at(name).and_then(|i| fields.get(i)).map(|v| v.trim()).filter(|v| !v.is_empty());
        let number = |name: &str| value(name).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
        let Some(ra) = number("ra") else { continue };
        let Some(dec) = number("dec") else { continue };
        let bv = number("bv").or_else(|| number("bp_rp").map(gaia_bp_rp_to_bv)).unwrap_or(0.6);
        let teff = number("teff").unwrap_or(0.0);
        out.push(Star { ra, dec, bv, teff });
    }
    if out.len() < 5 {
        return Err(Error::param("pcc", format!("only {} stars in {}, the calibration needs at least five", out.len(), path.display())));
    }
    Ok(out)
}

/// A line of the log while the command runs.
fn say(line: &str) {
    astrot_core::live::log(line);
}

/// The Gaia stars the colour calibrations of `img` ask with their usual options, downloaded ahead:
/// what to run on another thread, once the image is solved. The calibrations then find them on
/// the disk.
pub(crate) fn stars_ahead(img: &Image) -> Option<impl FnOnce() + Send + use<>> {
    if img.channels() < 3 {
        return None;
    }
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)?;
    let (w, h) = (img.width() as f64, img.height() as f64);
    let centre = wcs.pixel_to_world([w / 2.0, h / 2.0])?;
    let p = parse(&[]).ok().and_then(|v| de::<PccParams>(&v).ok())?;
    let table = astrot_net::table(&p.catalog)?;
    let limit =
        |radius: f64, stars: usize| super::catalogue::compute_mag_limit_from_position_and_fov(centre[0], centre[1], radius * 2.0, stars);
    let pcc = (p.radius, limit(p.radius, p.max * 3).min(20.0), p.max);
    let scale = wcs.pixel_scale();
    let radius = (scale[0].abs() + scale[1].abs()) * 0.5 * w.hypot(h) * 0.5 / 3600.0;
    let count = super::catalogue::BRIGHTEST_STARS * 2;
    let spcc = (radius.max(0.001), limit(radius, count).min(17.6), count);
    Some(move || {
        for (radius, limit, max) in [pcc, spcc] {
            let _ = super::catalogue::stars_of_cone(true, table, centre, radius, limit, max);
        }
    })
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: PccParams = de(v)?;
    let (w, h, planes, wcs) = {
        let img = e.image.as_ref().ok_or(Error::NoImage)?;
        if img.planes().count() < 3 {
            return Err(Error::param("pcc", "photometric colour calibration needs a colour image"));
        }
        let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
            .ok_or_else(|| Error::param("pcc", "the image has no WCS: plate solve it before the photometric calibration"))?;
        let planes: Vec<Vec<f32>> = img.planes().take(3).map(<[f32]>::to_vec).collect();
        (img.width(), img.height(), planes, wcs)
    };
    let centre = wcs
        .pixel_to_world([w as f64 / 2.0, h as f64 / 2.0])
        .ok_or_else(|| Error::param("pcc", "the centre of the image does not project through its WCS"))?;
    let stars = if p.catalog == "local" {
        let path = e.resolve(p.catfile.as_deref().unwrap_or(""));
        read_local(&path)?
    } else {
        let table = astrot_net::table(&p.catalog).ok_or_else(|| Error::param("pcc", "the catalogue is not known"))?;
        // Without a limit the magnitude follows the density of the sky there, with a margin: a cone
        // down to G = 20 in the Milky Way holds hundreds of thousands of stars.
        let auto = super::catalogue::compute_mag_limit_from_position_and_fov(centre[0], centre[1], p.radius * 2.0, p.max * 3);
        let limit = match p.limitmag {
            Some(offset) if p.relative_mag => auto + offset,
            // Zero in the window: the same automatic limit.
            Some(mag) if mag > 0.0 => mag,
            _ => auto,
        };
        // The query stops at G = 20 and keeps the `-max` brightest rows.
        let limit = limit.min(20.0);
        say(&format!(
            "Getting stars from online catalogue {} for PCC, with a radius of {:.2} degrees and limit magnitude {limit:.2}",
            p.catalog, p.radius
        ));
        let rows = super::catalogue::stars_of_cone(e.online, table, centre, p.radius, limit, p.max)
            .map_err(|err| Error::param("pcc", format!("the catalogue query failed: {err}")))?;
        // `photometric_cc`: the stars are projected at the date of the image (proper motions).
        let years = super::catalogue::proper_motion_years(&e.image()?.meta, table.epoch_jd());
        let is_bv_catalogue = matches!(p.catalog.as_str(), "apass" | "apass_r" | "nomad" | "tycho2" | "bsc" | "simbad");
        rows.iter()
            .map(|r| {
                let bv = match (r.bmag, r.rpmag, r.mag) {
                    (Some(bp), Some(rp), _) => gaia_bp_rp_to_bv(bp - rp),
                    (Some(b), None, Some(v)) if is_bv_catalogue => b - v,
                    (Some(bp), None, Some(g)) => bp - g,
                    _ => 0.65,
                };
                let (ra, dec) = r.moved(years);
                Star { ra, dec, bv, teff: r.teff.unwrap_or(0.0) }
            })
            .collect()
    };
    say(&format!("Fetched {} stars from {} catalogue", stars.len(), p.catalog));
    if stars.len() < 5 {
        return Err(Error::param("pcc", format!("only {} catalogue stars in the field, the calibration needs at least five", stars.len())));
    }
    if !p.nocheck {
        let places: Vec<(f64, f64)> = stars.iter().map(|s| (s.ra, s.dec)).collect();
        super::wcs_check::check_image(e, e.image()?, &wcs, &places, "pcc")?;
    }
    let cfg = ApertureConfig { aperture: p.aperture, inner: p.inner, outer: p.outer, ..ApertureConfig::default() };
    let calibration = calibrate_with_aperture([&planes[0], &planes[1], &planes[2]], w, h, &wcs, &stars, cfg).ok_or_else(|| {
        Error::param(
            "pcc",
            "the calibration found fewer than five usable stars: check the plate solve, the catalogue and the image quality",
        )
    })?;
    let bg = [
        robust_background(&planes[0], p.bgtol_low, p.bgtol_high) as f32,
        robust_background(&planes[1], p.bgtol_low, p.bgtol_high) as f32,
        robust_background(&planes[2], p.bgtol_low, p.bgtol_high) as f32,
    ];
    let bg = if p.neutralize { bg } else { [0.0; 3] };
    let k = [calibration.r, calibration.g, calibration.b];
    {
        let img: &mut Image = e.image_mut()?;
        let n = w * h;
        let data = img.data_mut();
        let (p0, rest) = data.split_at_mut(n);
        let (p1, p2) = rest.split_at_mut(n);
        apply([p0, p1, p2], k, bg);
        let set = |img: &mut Image, key: &str, value: f64, comment: &str| {
            img.meta.set(key, CardValue::Real(value), comment);
        };
        set(img, "PCC_R", k[0] as f64, "Photometric calibration factor, red");
        set(img, "PCC_G", k[1] as f64, "Photometric calibration factor, green");
        set(img, "PCC_B", k[2] as f64, "Photometric calibration factor, blue");
        set(img, "PCC_NST", stars.len() as f64, "Catalogue stars used by the photometric calibration");
        img.meta.set("PCC_CAT", CardValue::Str(p.catalog.clone()), "Catalogue of the photometric calibration");
    }
    let mut csv = String::from("panel,cat,img,slope,intercept\n");
    for (c, m) in calibration.cat_rg.iter().zip(calibration.img_rg.iter()) {
        csv.push_str(&format!("RG,{c:.8},{m:.8},{:.8},{:.8}\n", calibration.slope_rg, calibration.intercept_rg));
    }
    for (c, m) in calibration.cat_bg.iter().zip(calibration.img_bg.iter()) {
        csv.push_str(&format!("BG,{c:.8},{m:.8},{:.8},{:.8}\n", calibration.slope_bg, calibration.intercept_bg));
    }
    // The PCC Distribution window reads the pairs of the last calibration from here.
    e.prefs.insert("pcc.last_distribution".into(), csv.clone());
    if let Some(path) = p.dist.as_deref() {
        let target = e.resolve(path);
        std::fs::write(&target, csv).map_err(|err| Error::param("pcc", format!("could not write {}: {err}", target.display())))?;
    }
    let mut outcome = Outcome::default();
    outcome.messages.push(format!("PCC: {} stars, factors R {:.5} G {:.5} B {:.5}", stars.len(), k[0], k[1], k[2]));
    if stars.len() < 20 {
        outcome.messages.push("PCC: fewer than twenty stars, the solution may not be perfect".into());
    }
    outcome.messages.push(json!({"r": k[0], "g": k[1], "b": k[2], "stars": stars.len()}).to_string());
    // the figures of the reference's "PCC Result" box: the factors, the detected backgrounds and the
    // offsets the correction adds (`-bg * k + mean(bg)`)
    let bg_mean = (bg[0] + bg[1] + bg[2]) / 3.0;
    outcome.data = Some(json!({
        "k": k,
        "background": bg,
        "offset": [-bg[0] * k[0] + bg_mean, -bg[1] * k[1] + bg_mean, -bg[2] * k[2] + bg_mean],
        "stars": stars.len(),
    }));
    Ok(outcome)
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "pcc",
        aliases: &["photometric_color_calibration"],
        usage: USAGE,
        summary: "Photometric colour calibration: Gaia DR3 stars of the field, aperture photometry and repeated median fit",
        origins: &[Origin::Application, Origin::Engine],
        needs_image: true,
        records_history: true,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(tag: &str) -> (Engine, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("astrot-pcc-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let (w, h) = (192usize, 192usize);
        let mut img = Image::new(w, h, 3).expect("the image");
        for plane in img.planes_mut() {
            plane.fill(0.02);
        }
        img.meta.set("CRVAL1", CardValue::Real(83.0), "");
        img.meta.set("CRVAL2", CardValue::Real(-5.0), "");
        img.meta.set("CRPIX1", CardValue::Real(96.0), "");
        img.meta.set("CRPIX2", CardValue::Real(96.0), "");
        img.meta.set("CD1_1", CardValue::Real(-0.001), "");
        img.meta.set("CD1_2", CardValue::Real(0.0), "");
        img.meta.set("CD2_1", CardValue::Real(0.0), "");
        img.meta.set("CD2_2", CardValue::Real(0.001), "");
        let positions =
            [(40.0, 40.0), (152.0, 40.0), (40.0, 152.0), (152.0, 152.0), (96.0, 40.0), (40.0, 96.0), (96.0, 152.0), (152.0, 96.0)];
        let mut csv = String::from("ra,dec,bv,teff\n");
        for (i, (sx, sy)) in positions.iter().enumerate() {
            let teff = 4000.0 + i as f64 * 350.0;
            let [tr, tg, tb] = astrot_ops::pcc::temp_to_rgb(teff).expect("colour");
            let ra = 83.0 - (sx - 96.0) * 0.001;
            let dec = -5.0 + (sy - 96.0) * 0.001;
            csv.push_str(&format!("{ra:.6},{dec:.6},0.6,{teff:.0}\n"));
            for (c, plane) in img.planes_mut().enumerate() {
                let amp = 0.4 * [tr, tg, tb][c] as f64;
                for y in (*sy as usize - 10)..=(*sy as usize + 10) {
                    for x in (*sx as usize - 10)..=(*sx as usize + 10) {
                        let d2 = ((x as f64 - sx).powi(2) + (y as f64 - sy).powi(2)) / 8.0;
                        plane[y * w + x] += (amp * (-d2).exp() / 6.283) as f32;
                    }
                }
            }
        }
        let mut e = Engine::new();
        e.image = Some(img);
        std::fs::write(dir.join("stars.csv"), csv).expect("the catalogue");
        (e, dir)
    }

    #[test]
    fn a_local_catalogue_calibrates_the_synthetic_frame() {
        let (mut e, dir) = engine("local");
        let line = format!("pcc -catalog=local -catfile={}", dir.join("stars.csv").display());
        let out = e.exec_line(&line).expect("the calibration");
        assert!(out.messages[0].starts_with("PCC:"), "{:?}", out.messages);
        let img = e.image.as_ref().expect("the image");
        let r = img.meta.get_f64("PCC_R").expect("the factor");
        let b = img.meta.get_f64("PCC_B").expect("the factor");
        let [wr, wg, wb] = astrot_ops::pcc::temp_to_rgb(5778.0).expect("the white reference");
        let (wr, wb) = (wr as f64 / wg as f64, wb as f64 / wg as f64);
        let (kr, kb) = (1.0 / wr, 1.0 / wb);
        let max = kr.max(1.0).max(kb);
        assert!((r - kr / max).abs() < 2e-3, "r {r}");
        assert!((b - kb / max).abs() < 2e-3, "b {b}");
        assert_eq!(img.meta.get_f64("PCC_NST"), Some(8.0));
    }

    #[test]
    fn the_relative_magnitude_limit_is_interpreted_and_the_catalogue_refused_when_unknown() {
        let mut e = Engine::new();
        let err = e.exec_line("pcc -catalog=hubble").expect_err("unknown");
        assert!(err.to_string().contains("it is one of local"), "{err}");
        let (mag, relative) = parse_limit("-0.5").expect("the offset");
        assert!(relative && (mag + 0.5).abs() < 1e-12);
        let (mag, relative) = parse_limit("19.5").expect("the absolute limit");
        assert!(!relative && (mag - 19.5).abs() < 1e-12);
    }

    #[test]
    fn an_image_without_a_wcs_is_refused_before_any_query() {
        let mut e = Engine::new();
        e.image = Some(Image::new(32, 32, 3).expect("the image"));
        let err = e.exec_line("pcc -catalog=gaia").expect_err("no WCS");
        assert!(err.to_string().contains("no WCS"), "{err}");
    }
}
