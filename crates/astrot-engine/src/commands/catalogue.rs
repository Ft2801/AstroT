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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

// ------------------------------------------------------------------------- catquery

/// Canonical parameters of `catquery`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CatQueryParams {
    catalog: String,
    /// `-ra=`, in degrees; `None` takes the centre of the loaded frame.
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    ra: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    dec: Option<f64>,
    /// `-radius=`, in degrees; `None` takes half the field of view.
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    radius: Option<f64>,
    /// The positional limit magnitude; `None` (or a negative value) keeps them all.
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    limitmag: Option<f64>,
    out: String,
    #[serde(default)]
    obscode: Option<String>,
}

const CATQUERY_USAGE: &str = "catquery [limit_magnitude] [-cat=] [-ra=] [-dec=] [-radius=] [-obscode=] [-out=filename]";

/// The catalogues of the engine's `-cat=` that AstroT can ask, and the names of the ones it cannot
/// reach at all (they need a local database or a service AstroT does not query).
fn plan_catalogue(name: &str) -> std::result::Result<&'static str, String> {
    match name.to_ascii_lowercase().as_str() {
        "tycho2" => Ok("tycho2"),
        "nomad" => Ok("nomad"),
        "gaia" => Ok("gaia"),
        "ppmxl" => Ok("ppmxl"),
        "bsc" => Ok("bsc"),
        "apass" => Ok("apass"),
        "gcvs" => Ok("gcvs"),
        "vsx" => Ok("vsx"),
        "varisum" => Ok("varisum"),
        "simbad" => Ok("simbad"),
        "pgc" => Ok("pgc"),
        "hyperleda" => Ok("hyperleda"),
        // The Gaia Local Library (`gaia_library download`).
        "localgaia" => Ok("localgaia"),
        "exo" => Err("the exoplanet archive is not one of the catalogues AstroT queries".into()),
        "aavso_chart" => Err("the AAVSO chart service is not one of the catalogues AstroT queries".into()),
        "solsys" => Err("the solar system object service is not one of the catalogues AstroT queries".into()),
        other => Err(format!("{other} is not a catalogue")),
    }
}

fn parse_catquery(args: &[String]) -> Result<Value> {
    let mut p = CatQueryParams {
        catalog: "gaia".to_string(),
        ra: None,
        dec: None,
        radius: None,
        limitmag: None,
        out: "cat.csv".to_string(),
        obscode: None,
    };
    for a in args {
        if !a.starts_with('-') {
            let v = words::num(a, "limit_magnitude")?;
            p.limitmag = Some(v);
            continue;
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "cat" => {
                let name = words::opt(args, "cat").unwrap_or("");
                p.catalog = plan_catalogue(name).map_err(|err| Error::param("-cat", format!("{err}, aborting.")))?.to_string();
            }
            "ra" => p.ra = Some(words::num(words::opt(args, "ra").unwrap_or("0"), "ra")?),
            "dec" => p.dec = Some(words::num(words::opt(args, "dec").unwrap_or("0"), "dec")?),
            "radius" => p.radius = Some(words::num(words::opt(args, "radius").unwrap_or("0"), "radius")?),
            "obscode" => {
                let code = words::opt(args, "obscode").unwrap_or("");
                if code.len() != 3 {
                    return Err(Error::param("-obscode", "The observatory should be coded as a 3-letter word, aborting."));
                }
                p.obscode = Some(code.to_string());
            }
            "out" => {
                let v = words::opt(args, "out").unwrap_or("");
                if v.is_empty() {
                    return Err(Error::param("-out", format!("Missing argument to {a}, aborting.")));
                }
                p.out = v.to_string();
            }
            _ => return Err(Error::param("catquery", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if p.ra.is_some() != p.dec.is_some() {
        return Err(Error::param("catquery", "-ra and -dec go together, aborting."));
    }
    if let (Some(ra), Some(dec)) = (p.ra, p.dec)
        && (!(0.0..=360.0).contains(&ra) || !(-90.0..=90.0).contains(&dec))
    {
        return Err(Error::param("catquery", "the position is not on the sky, aborting."));
    }
    if p.radius.is_some_and(|r| !(0.0..=180.0).contains(&r) || r == 0.0) {
        return Err(Error::param("catquery", "the radius runs from a positive value to 180 degrees, aborting."));
    }
    ser(&p)
}

fn exec_catquery(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: CatQueryParams = de(v)?;
    let local = p.catalog == "localgaia";
    if !local {
        e.require_online("catquery")?;
    }
    // The local catalogue keeps the columns of the Gaia table.
    let table =
        astrot_net::table(if local { "gaia" } else { &p.catalog }).ok_or_else(|| Error::param("catquery", "the catalogue is not known"))?;
    let mut messages = Vec::new();
    // The search runs around the given position, or around the centre of the plate-solved frame
    // with half its field of view as the radius when none is given.
    let (ra, dec, radius) = match (p.ra, p.dec, p.radius) {
        (Some(ra), Some(dec), radius) => {
            let radius = radius.unwrap_or(0.5);
            (ra, dec, radius)
        }
        _ => {
            let img = e.image().map_err(|_| Error::param("catquery", "no position was given and no image is loaded"))?;
            let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
                .ok_or_else(|| Error::param("catquery", "no position was given and the loaded image is not plate solved"))?;
            let centre = wcs
                .pixel_to_world([img.width() as f64 * 0.5, img.height() as f64 * 0.5])
                .ok_or_else(|| Error::param("catquery", "the centre of the image does not project through its WCS"))?;
            let fov = wcs.field_of_view(img.width(), img.height());
            let radius = p.radius.unwrap_or(fov[0].max(fov[1]) / 2.0);
            messages.push(format!(
                "Searching around the centre of the frame: RA {:.4} Dec {:+.4}, radius {radius:.3} deg",
                centre[0], centre[1]
            ));
            (centre[0], centre[1], radius)
        }
    };
    if let Some(code) = p.obscode.as_deref() {
        // Only the solar-system catalogue uses it, and that one is not queried by AstroT.
        messages.push(format!("-obscode={code} is only used by the solar system catalogue and is ignored"));
    }
    let limit = p.limitmag.filter(|m| *m >= 0.0);
    let rows = if local {
        super::gaia_library::local_cone(ra, dec, radius, limit, 3000)
    } else {
        astrot_net::cone_search(table, ra, dec, radius, limit, 3000)
    }
    .map_err(|err| Error::param("catquery", format!("the catalogue query failed: {err}")))?;
    let target = e.resolve(&p.out);
    std::fs::write(&target, astrot_net::to_csv(table, &rows))
        .map_err(|err| Error::param("catquery", format!("could not write {}: {err}", target.display())))?;
    messages.push(format!("{} stars written to {}", rows.len(), target.display()));
    Ok(Outcome { messages, data: Some(json!({ "rows": rows.len() })) })
}

// --------------------------------------------------------------------------- catmag

/// Canonical parameters of `catmag`: the reference temperature and its tolerance.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CatMagParams {
    reftemp: f64,
    dtemp: f64,
    /// `TRUE` when the temperature was given on the line: the engine then filters the stars by
    /// colour, and without it the whole catalogue is used.
    limit_temperature: bool,
}

const CATMAG_USAGE: &str = "catmag [reftemp] [dtemp]";

/// `process_catmag_mono`: the temperature and its tolerance, both read leniently as
/// `g_ascii_strtod` reads them, then the range of the reference checked as one condition.
fn parse_catmag(args: &[String]) -> Result<Value> {
    let mut p = CatMagParams { reftemp: 5555.0, dtemp: 500.0, limit_temperature: false };
    if let Some(a) = args.first() {
        p.reftemp = a.trim().parse().unwrap_or(0.0);
        p.limit_temperature = true;
    }
    if let Some(a) = args.get(1) {
        p.dtemp = a.trim().parse().unwrap_or(0.0);
    }
    if p.limit_temperature && !(2000.0..=10000.0).contains(&p.reftemp) || p.limit_temperature && !(10.0..=3000.0).contains(&p.dtemp) {
        return Err(Error::param("reftemp", "Reference temperature is out of usual range [2000, 10000]K"));
    }
    ser(&p)
}

/// How many measured stars `catmag_mono_worker` wants (`enough_stars`), and the faintest
/// signal-to-noise it accepts (`star->phot->SNR < 3.0`).
const CATMAG_STARS: usize = 20;

/// `BRIGHTEST_STARS`, the star count the solver and the photometry aim for.
pub(super) const BRIGHTEST_STARS: usize = 2000;

/// `siril_catalog_project_with_WCS` with `use_proper_motion`: the Julian years from the epoch of a
/// catalogue to the DATE-OBS of the image (the start of the exposure), over which its stars move
/// by their proper motions; 0 when the image has no date, and then no star moves.
pub(super) fn proper_motion_years(meta: &astrot_core::Metadata, epoch_jd: f64) -> f64 {
    meta.get_str("DATE-OBS").and_then(super::aavso_batch::julian).map_or(0.0, |jd| (jd - epoch_jd) / 365.25)
}
const CATMAG_MIN_SNR: f64 = 3.0;

/// `compute_mag_limit_from_position_and_fov`: the brightest magnitude the frame can hold, from the
/// galactic extinction of its position and the area it covers.
///
/// The reference passed the right ascension twice from `catmag_mono_worker` up to 1.4; 1.5 gives
/// the declination, as here.
pub(super) fn compute_mag_limit_from_position_and_fov(ra: f64, dec: f64, fov_degrees: f64, nstars: usize) -> f64 {
    // one implementation: the one of the plate solver, `log10f` in single precision as the reference
    super::seq_platesolve::limit_magnitude(ra, dec, fov_degrees, nstars)
}

/// `catmag`: the mean magnitude offset between the stars of the frame and a catalogue, kept in
/// the session for every magnitude printed afterwards (the engine `com.magOffset`).
///
/// the engine prefers a local Gaia, then a local NOMAD over B-V, then the remote Gaia. AstroT has no
/// local catalogues, so the remote Gaia of [`astrot_net`] is the one it queries, filtered by the
/// same reference temperature and with the limiting magnitude the field allows.
fn exec_catmag(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: CatMagParams = de(v)?;
    let mut messages = Vec::new();
    let failed = |messages: &mut Vec<String>| -> Result<Outcome> {
        messages.push("No valid star was found".to_string());
        Ok(Outcome { messages: std::mem::take(messages), data: None })
    };

    // The precondition the user can fix without the network comes first: an unsolved frame has no
    // coordinates to query, whatever the session says about the connection.
    let img = e.image()?;
    let Some(wcs) = astrot_core::wcs::Wcs::from_meta(&img.meta) else {
        return Err(Error::param("catmag", "Image is not plate solved!"));
    };
    let (width, height) = (img.width(), img.height());
    let Some(centre) = wcs.pixel_to_world([width as f64 * 0.5, height as f64 * 0.5]) else {
        return Err(Error::param("catmag", "the centre of the image does not project through its WCS"));
    };
    let fov = wcs.field_of_view(width, height);
    let fov_degrees = fov[0].max(fov[1]);
    let layer = if img.channels() >= 3 { 1 } else { 0 };

    // the width of the stars of the frame, six pixels when none is measured.
    let (measured_fwhm, nb_stars_in_image) = super::stars::measure_image_fwhm_stars(e, img, layer)?;
    let fwhm = if nb_stars_in_image < 1 || measured_fwhm == 0.0 { 6.0 } else { f64::from(measured_fwhm) };
    let mut phot_set = super::stars::phot_set_for_image(e, img);
    phot_set.force_radius = false;
    phot_set.inner = 7.0f64.max(3.0 * fwhm);
    phot_set.outer = phot_set.inner + 10.0;
    messages.push(format!("Photometry radii set to {:.1} for inner and {:.1} for outer", phot_set.inner, phot_set.outer));

    let limit_mag = compute_mag_limit_from_position_and_fov(centre[0], centre[1], fov_degrees, nb_stars_in_image.max(1)) + 1.0;
    messages.push(format!("catalogue limit magnitude set to {limit_mag:.1}"));
    let radius = (fov_degrees / 2.0).max(0.001);
    // Prefer the offline local Gaia library when it already covers this field; otherwise query remote Gaia.
    let mut rows = match super::gaia_library::local_cone(centre[0], centre[1], radius, Some(limit_mag), 5000) {
        Ok(local_rows) if !local_rows.is_empty() => {
            messages.push(format!("Using local Gaia catalogue ({} stars in cone)", local_rows.len()));
            local_rows
        }
        _ => {
            e.require_online("catmag")?;
            let table = astrot_net::table("gaia").ok_or_else(|| Error::param("catmag", "Failed to initialize the catalogue query"))?;
            astrot_net::cone_search(table, centre[0], centre[1], radius, Some(limit_mag), 5000)
                .map_err(|err| Error::param("catmag", format!("Failed to get stars from catalog: {err}")))?
        }
    };
    if rows.is_empty() {
        return Err(Error::param("catmag", "Failed to get stars from catalog"));
    }
    crate::parx::sort_stable(&mut rows[..], |a, b| a.mag.unwrap_or(f64::MAX).total_cmp(&b.mag.unwrap_or(f64::MAX)));
    let found = rows.len();
    messages.push(format!("Found {found} stars in the catalog"));

    let mut distances: Vec<f64> = Vec::new();
    let mut differences: Vec<f64> = Vec::new();
    for row in &rows {
        if differences.len() >= CATMAG_STARS {
            break;
        }
        if p.limit_temperature && !matches!(row.teff, Some(t) if (t - p.reftemp).abs() <= p.dtemp) {
            continue;
        }
        let Some(mag) = row.mag else { continue };
        let Some(pixel) = wcs.world_to_pixel(row.ra, row.dec) else { continue };
        // `make_selection_around_a_star`: the box is `2 outer` wide around the position the
        // catalogue predicts, and a star closer than that to the border is not measured.
        let (fx, fy) = (pixel[0] - 1.0, pixel[1] - 1.0);
        let dy_display = height as f64 - fy - 1.0;
        let ax = (fx - phot_set.outer).round();
        let ay = (dy_display - phot_set.outer).round();
        let side = (phot_set.outer * 2.0).ceil();
        if ax <= 0.0 || ax + side >= width as f64 - 1.0 || ay <= 0.0 || ay + side >= height as f64 - 1.0 {
            continue;
        }
        let sel = crate::Selection { x: ax as usize, y: ay as usize, w: side as usize, h: side as usize };
        let (fit, _) = super::stars::psf_minimisation(e, img, layer, sel, &phot_set, &mut messages)?;
        let Some(fit) = fit else { continue };
        let Some(phot) = fit.phot else { continue };
        if !fit.phot_valid || !phot.valid || phot.snr < CATMAG_MIN_SNR {
            continue;
        }
        // the measured position back in the engine coordinates, to compare it with the catalogue one.
        let dxpos = ax + fit.star.x0;
        let dypos = ay + side - fit.star.y0;
        let sx = dxpos;
        let sy = height as f64 - dypos - 1.0;
        let Some(sky) = wcs.pixel_to_world([sx + 1.0, sy + 1.0]) else { continue };
        if sky[0] == 0.0 && sky[1] == 0.0 {
            continue;
        }
        let (ddx, ddy) = (fx - sx, fy - sy);
        distances.push((ddx * ddx + ddy * ddy).sqrt());
        differences.push(mag - phot.mag);
    }

    if differences.is_empty() {
        return failed(&mut messages);
    }
    let Ok((mean, stdev)) = astrot_register::photometry::robustmean(&distances) else {
        return failed(&mut messages);
    };
    let mut sum = 0.0;
    let mut kept = 0;
    for (diff, dist) in differences.iter().zip(&distances) {
        // one sided: only the stars further than a sigma from the mean prediction are dropped.
        if dist - mean > stdev {
            continue;
        }
        sum += diff;
        kept += 1;
    }
    if kept == 0 {
        return failed(&mut messages);
    }
    let new_ref = sum / kept as f64;
    messages.push(format!("Mean magnitude offset: {new_ref:.4} (using {kept} stars)"));
    e.photometry.offset = new_ref;
    Ok(Outcome { messages, data: Some(json!({ "offset": new_ref, "stars": kept })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "catmag",
            aliases: &[],
            usage: CATMAG_USAGE,
            summary: "Pipeline catmag: the mean magnitude offset between the frame and the catalogue, filtered by the reference temperature",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: false,
            parse: parse_catmag,
            exec: exec_catmag,
            params: &[],
        },
        CommandSpec {
            name: "catquery",
            aliases: &[],
            usage: CATQUERY_USAGE,
            summary: "Pipeline catquery: query a catalogue around a position and save the result to a CSV file",
            origins: &[Origin::Engine],
            needs_image: false,
            records_history: false,
            parse: parse_catquery,
            exec: exec_catquery,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat_args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_proper_motion_span_runs_from_the_catalogue_epoch_to_date_obs() {
        let mut meta = astrot_core::Metadata::default();
        assert_eq!(proper_motion_years(&meta, astrot_net::J2016), 0.0, "no date, no motion");
        // 2026-01-01 12:00 UTC is JD 2461042.0, 3653 days after J2016.0.
        meta.set("DATE-OBS", astrot_core::CardValue::Str("2026-01-01T12:00:00".into()), "");
        let years = proper_motion_years(&meta, astrot_net::J2016);
        assert!((years - 3653.0 / 365.25).abs() < 1e-9, "{years}");
        assert!(proper_motion_years(&meta, astrot_net::J2000) > 25.9, "J2000 is 26 years before");
    }

    /// The reference temperature and its tolerance follow the ranges of the reference.
    #[test]
    fn catmag_follows_the_reference_ranges() {
        let p: CatMagParams = de(&parse_catmag(&cat_args(&[])).expect("no argument")).expect("params");
        assert_eq!((p.reftemp, p.dtemp, p.limit_temperature), (5555.0, 500.0, false));
        let p: CatMagParams = de(&parse_catmag(&cat_args(&["6000", "800"])).expect("both")).expect("params");
        assert_eq!((p.reftemp, p.dtemp, p.limit_temperature), (6000.0, 800.0, true));
        // A temperature without its range keeps the default range of 500 K.
        let p: CatMagParams = de(&parse_catmag(&cat_args(&["3000"])).expect("one")).expect("params");
        assert_eq!((p.reftemp, p.dtemp), (3000.0, 500.0));
        assert!(parse_catmag(&cat_args(&["1000"])).is_err(), "below the range");
        assert!(parse_catmag(&cat_args(&["11000"])).is_err(), "above the range");
        assert!(parse_catmag(&cat_args(&["6000", "5"])).is_err(), "too narrow");
        // the reference reads the first two words and ignores the rest.
        let p: CatMagParams = de(&parse_catmag(&cat_args(&["6000", "800", "3"])).expect("the extra word")).expect("params");
        assert_eq!((p.reftemp, p.dtemp), (6000.0, 800.0));
    }

    /// A frame without a solution is refused before any catalogue is asked.
    #[test]
    fn catmag_needs_a_plate_solved_frame() {
        let mut e = Engine::new();
        e.image = Some(astrot_core::Image::filled(64, 64, 3, 0.1).expect("the frame"));
        let err = e.exec_line("catmag").expect_err("no solution").to_string();
        assert!(err.contains("Image is not plate solved!"), "{err}");
    }

    /// `catquery` reads the same catalogues as the dialog, and refuses the ones AstroT cannot
    /// reach instead of pretending to query them.
    #[test]
    fn catquery_follows_the_reference_catalogue_names() {
        let p: CatQueryParams =
            de(&parse_catquery(&cat_args(&["-cat=gaia", "-ra=10", "-dec=20", "-radius=1"])).expect("the words")).expect("params");
        assert_eq!((p.catalog.as_str(), p.ra, p.dec, p.radius), ("gaia", Some(10.0), Some(20.0), Some(1.0)));
        assert_eq!(p.out, "cat.csv");
        assert!(parse_catquery(&cat_args(&["-cat=localgaia"])).is_ok(), "the Gaia Local Library is a catalogue");
        assert!(parse_catquery(&cat_args(&["-cat=nonsense"])).is_err());
        assert!(parse_catquery(&cat_args(&["-ra=10"])).is_err(), "the pair goes together");
        assert!(parse_catquery(&cat_args(&["-obscode=AB"])).is_err(), "three letters");
        assert!(parse_catquery(&cat_args(&["-out="])).is_err());
    }
}
