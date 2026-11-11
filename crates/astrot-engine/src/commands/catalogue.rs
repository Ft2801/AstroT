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
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use std::path::{Path, PathBuf};

use astrot_core::{Error, Result};
use astrot_ops::catalog::{self, Entry};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SearchParams {
    catalog: String,
    name: Option<String>,
    ra: Option<f64>,
    dec: Option<f64>,
    radius: Option<f64>,
    mag: Option<f64>,
    max: usize,
    out: Option<String>,
    dir: Option<String>,
}

const USAGE: &str = "catalog_search -catalog=messier|ngc|ic|ldn|sh2|stars|constellations|constellationsnames|pgc|celestial|all \
[-name=text] [-ra=deg -dec=deg -radius=arcmin] [-mag=limit] [-max=50] [-out=file.csv] [-dir=data folder]";

/// The data folder that holds the bundled catalogues: `-dir`, the first data folder with
/// `messier.csv`, or the `data` folder of the working directory.
fn data_folder(explicit: Option<&str>) -> Option<PathBuf> {
    if let Some(dir) = explicit {
        return Some(PathBuf::from(dir));
    }
    astrot_core::datadir::find("messier.csv").and_then(|p| p.parent().map(Path::to_path_buf)).or_else(|| {
        let cwd = std::env::current_dir().ok()?.join("data");
        cwd.join("messier.csv").exists().then_some(cwd)
    })
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p =
        SearchParams { catalog: "all".into(), name: None, ra: None, dec: None, radius: None, mag: None, max: 50, out: None, dir: None };
    for a in args {
        if !a.starts_with('-') {
            return Err(words::usage_err(USAGE));
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "catalog" | "cat" => p.catalog = words::opt(args, key).unwrap_or("all").to_ascii_lowercase(),
            "name" => p.name = words::opt(args, "name").map(str::to_string),
            "ra" => p.ra = Some(words::num(words::opt(args, "ra").unwrap_or("0"), "ra")?),
            "dec" => p.dec = Some(words::num(words::opt(args, "dec").unwrap_or("0"), "dec")?),
            "radius" => p.radius = Some(words::num(words::opt(args, "radius").unwrap_or("0"), "radius")?),
            "mag" => p.mag = Some(words::num(words::opt(args, "mag").unwrap_or("0"), "mag")?),
            "max" => p.max = words::int(words::opt(args, "max").unwrap_or("50"), "max")?.clamp(1, 100_000) as usize,
            "out" => p.out = words::opt(args, "out").map(str::to_string),
            "dir" => p.dir = words::opt(args, "dir").map(str::to_string),
            _ => return Err(Error::param("catalog_search", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if p.name.is_none() && (p.ra.is_none() || p.dec.is_none()) {
        return Err(words::usage_err(USAGE));
    }
    if p.radius.is_some() && (p.ra.is_none() || p.dec.is_none()) {
        return Err(Error::param("catalog_search", "-radius needs -ra and -dec"));
    }
    if p.radius.unwrap_or(0.0) < 0.0 {
        return Err(Error::param("catalog_search", "-radius is a positive number of arcminutes"));
    }
    if !["all", "catalogue"].contains(&p.catalog.as_str()) && catalog::file_of(&p.catalog).is_none() {
        return Err(Error::param("catalog_search", format!("-catalog={}, it is one of all, {}", p.catalog, catalog::NAMES.join(", "))));
    }
    ser(&p)
}

fn selected(name: &str) -> Vec<&'static str> {
    if name == "all" {
        // The engine annotation set and the object list; `pgc.csv` is forty megabytes
        // and is only read when it is asked for, like the annotation menu of the suite.
        catalog::NAMES.iter().copied().filter(|n| *n != "pgc").collect()
    } else {
        catalog::NAMES.iter().copied().filter(|n| *n == name).collect()
    }
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SearchParams = de(v)?;
    let Some(dir) = data_folder(p.dir.as_deref()) else {
        return Err(Error::param("catalog_search", "the catalogues are not installed: pass -dir=<data folder> or bundle the data folder"));
    };
    let mut outcome = Outcome::default();
    let mut rows: Vec<(String, Entry)> = Vec::new();
    let mut loaded = 0usize;
    for name in selected(&p.catalog) {
        let entries = match catalog::load(name, &dir) {
            Ok(entries) => entries,
            Err(err) => {
                outcome.messages.push(format!("{name}: {err}"));
                continue;
            }
        };
        loaded += 1;
        let mut found: Vec<(f64, Entry)> = if let Some(query) = p.name.as_deref() {
            match catalog::find(&entries, query) {
                Some(entry) => vec![(0.0, entry.clone())],
                None => Vec::new(),
            }
        } else {
            let (ra, dec, radius) = (p.ra.unwrap_or(0.0), p.dec.unwrap_or(0.0), p.radius.unwrap_or(0.0) / 60.0);
            catalog::cone_search(&entries, ra, dec, radius)
        };
        found.retain(|(_, entry)| p.mag.map(|limit| entry.mag.map(|m| m <= limit).unwrap_or(true)).unwrap_or(true));
        found.truncate(p.max);
        for (_, entry) in found {
            rows.push((name.to_string(), entry));
        }
    }
    if rows.is_empty() {
        return Err(Error::param("catalog_search", format!("no object found in {loaded} catalogues for the search, nothing to report")));
    }
    for (catalogue, entry) in rows.iter().take(200) {
        let size = entry.diameter_arcmin.map(|d| format!("{d:.1}'")).unwrap_or_else(|| "-".into());
        let mag = entry.mag.map(|m| format!("{m:.2}")).unwrap_or_else(|| "-".into());
        let alias = if entry.alias.is_empty() { String::new() } else { format!("  ({})", entry.alias) };
        outcome
            .messages
            .push(format!("{}  RA {:.5}  Dec {:+.5}  mag {}  size {}  [{}]{alias}", entry.name, entry.ra, entry.dec, mag, size, catalogue));
    }
    if let Some(path) = p.out.as_deref() {
        let target = e.resolve(path);
        std::fs::write(&target, catalog::to_csv(&rows))
            .map_err(|err| Error::param("catalog_search", format!("could not write {}: {err}", target.display())))?;
        outcome.messages.push(format!("{} objects written to {}", rows.len(), target.display()));
    }
    outcome.messages.push(format!("{} objects found", rows.len()));
    Ok(outcome)
}

/// Online catalogue query: the TAP cone search of `astrot-net`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct QueryParams {
    catalog: String,
    ra: f64,
    dec: f64,
    radius: f64,
    limitmag: Option<f64>,
    max: usize,
    out: Option<String>,
}

const QUERY_USAGE: &str = "catalog_query -catalog=gaia|gaiadr3|apass|nomad|tycho2|bsc|ppmxl|gcvs|vsx|varisum|pgc|hyperleda|simbad -ra=deg -dec=deg [-radius=30] [-limitmag=] [-max=3000] [-out=file.csv]";

fn parse_query(args: &[String]) -> Result<Value> {
    let mut catalog = String::new();
    let mut ra = None;
    let mut dec = None;
    let mut p = QueryParams { catalog: String::new(), ra: 0.0, dec: 0.0, radius: 30.0, limitmag: None, max: 3000, out: None };
    for a in args {
        if !a.starts_with('-') {
            return Err(words::usage_err(QUERY_USAGE));
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "catalog" | "cat" => catalog = words::opt(args, key).unwrap_or("").to_ascii_lowercase(),
            "ra" => ra = Some(words::num(words::opt(args, "ra").unwrap_or("0"), "ra")?),
            "dec" => dec = Some(words::num(words::opt(args, "dec").unwrap_or("0"), "dec")?),
            "radius" => p.radius = words::num(words::opt(args, "radius").unwrap_or("30"), "radius")?,
            "limitmag" => p.limitmag = Some(words::num(words::opt(args, "limitmag").unwrap_or("0"), "limitmag")?),
            "max" => p.max = words::int(words::opt(args, "max").unwrap_or("3000"), "max")?.clamp(1, 100_000) as usize,
            "out" => p.out = words::opt(args, "out").map(str::to_string),
            _ => return Err(Error::param("catalog_query", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if astrot_net::table(&catalog).is_none() {
        let names: Vec<&str> = astrot_net::TABLES.iter().map(|t| t.name).collect();
        return Err(Error::param("catalog_query", format!("-catalog={catalog}, it is one of {}", names.join(", "))));
    }
    let (Some(ra), Some(dec)) = (ra, dec) else {
        return Err(words::usage_err(QUERY_USAGE));
    };
    if !(0.0..=360.0).contains(&ra) || !(-90.0..=90.0).contains(&dec) {
        return Err(Error::param("catalog_query", "the position is not on the sky"));
    }
    if !(0.001..=600.0).contains(&p.radius) {
        return Err(Error::param("catalog_query", "-radius runs from 0.001 to 600 arcminutes"));
    }
    p.catalog = catalog;
    p.ra = ra;
    p.dec = dec;
    ser(&p)
}

fn exec_query(e: &mut Engine, v: &Value) -> Result<Outcome> {
    e.require_online("catalog_query")?;
    let p: QueryParams = de(v)?;
    let table = astrot_net::table(&p.catalog).ok_or_else(|| Error::param("catalog_query", "the catalogue is not known"))?;
    let rows = astrot_net::cone_search(table, p.ra, p.dec, p.radius / 60.0, p.limitmag, p.max)
        .map_err(|err| Error::param("catalog_query", format!("the catalogue query failed: {err}")))?;
    if rows.is_empty() {
        return Err(Error::param("catalog_query", "the server answered with no object in the cone"));
    }
    let mut outcome = Outcome::default();
    for row in rows.iter().take(200) {
        let mag = row.mag.map(|m| format!("{m:.2}")).unwrap_or_else(|| "-".into());
        outcome.messages.push(format!("{}  RA {:.5}  Dec {:+.5}  mag {}", row.name, row.ra, row.dec, mag));
    }
    if let Some(path) = p.out.as_deref() {
        let target = e.resolve(path);
        std::fs::write(&target, astrot_net::to_csv(table, &rows))
            .map_err(|err| Error::param("catalog_query", format!("could not write {}: {err}", target.display())))?;
        outcome.messages.push(format!("{} stars written to {}", rows.len(), target.display()));
    }
    outcome.messages.push(format!("{} stars found in {} around RA {:.4} Dec {:+.4}", rows.len(), table.name, p.ra, p.dec));
    Ok(outcome)
}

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
    if let (Some(ra), Some(dec)) = (p.ra, p.dec) {
        if !(0.0..=360.0).contains(&ra) || !(-90.0..=90.0).contains(&dec) {
            return Err(Error::param("catquery", "the position is not on the sky, aborting."));
        }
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
const CATMAG_MIN_SNR: f64 = 3.0;

/// `compute_mag_limit_from_position_and_fov`: the brightest magnitude the frame can hold, from the
/// galactic extinction of its position and the area it covers.
///
/// The reference computes the position from the right ascension twice, which is a slip of the
/// call site in `catmag_mono_worker`; the formula asks for the declination, and the declination is
/// what it gets here.
pub(super) fn compute_mag_limit_from_position_and_fov(ra: f64, dec: f64, fov_degrees: f64, nstars: usize) -> f64 {
    const DEGTORAD: f64 = std::f64::consts::PI / 180.0;
    const RADTODEG: f64 = 180.0 / std::f64::consts::PI;
    let l0 = 122.9320 * DEGTORAD;
    let a0 = 192.8595 * DEGTORAD;
    let d0 = 27.1284 * DEGTORAD;
    let (ra, dec) = (ra * DEGTORAD, dec * DEGTORAD);
    let mut ml = (l0 - (dec.cos() * (ra - a0).sin()).atan2(dec.sin() * d0.cos() - dec.cos() * d0.sin() * (ra - a0).cos())) * RADTODEG;
    let mb = (dec.sin() * d0.sin() + dec.cos() * d0.cos() * (ra - a0).cos()).asin() * RADTODEG;
    if ml > 180.0 {
        ml -= 360.0;
    }
    // the area of the field, in square degrees
    let s = 2.0 * (1.0 - (0.5 * fov_degrees * DEGTORAD).cos()) * 180.0 * 180.0 / std::f64::consts::PI;
    let m0 = 11.68 + 2.66 * (mb.abs() * DEGTORAD).sin();
    let narrow = f64::from(u8::from(ml.abs() < 90.0));
    let a = 2.36 + (ml.abs() - 90.0) * 0.0073 * narrow;
    let b = 0.88 - (ml.abs() - 90.0) * 0.0065 * narrow;
    let slope = a + b * (mb.abs() * DEGTORAD).sin();
    let limit = m0 + slope * ((nstars as f64 / s).log10() - 2.0);
    limit.max(7.0)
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
    e.require_online("catmag")?;
    let table = astrot_net::table("gaia").ok_or_else(|| Error::param("catmag", "Failed to initialize the catalogue query"))?;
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
    let mut rows = astrot_net::cone_search(table, centre[0], centre[1], radius, Some(limit_mag), 5000)
        .map_err(|err| Error::param("catmag", format!("Failed to get stars from catalog: {err}")))?;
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
            name: "catalog_search",
            aliases: &["catalog_lookup"],
            usage: USAGE,
            summary: "Search the bundled offline catalogues (deep-sky and stellar lists) by name or around a position",
            origins: &[Origin::Engine, Origin::Toolkit],
            needs_image: false,
            records_history: false,
            parse,
            exec,
            params: &[],
        },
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
        CommandSpec {
            name: "catalog_query",
            aliases: &["online_catalog"],
            usage: QUERY_USAGE,
            summary: "Query SIMBAD, VizieR or Gaia through TAP around a position, with the columns of Pipeline's catalogue interface",
            origins: &[Origin::Engine, Origin::Toolkit],
            needs_image: false,
            records_history: false,
            parse: parse_query,
            exec: exec_query,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Engine {
        Engine::new()
    }

    fn data() -> String {
        format!("{}/../../data", env!("CARGO_MANIFEST_DIR"))
    }

    fn cat_args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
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

    #[test]
    fn search_by_name_and_write_the_csv() {
        let mut e = engine();
        let dir = std::env::temp_dir().join(format!("astrot-catsearch-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("found.csv");
        let line = format!("catalog_search -catalog=messier -name=M42 -out={} -dir={}", path.display(), data());
        let out = e.exec_line(&line).expect("the search");
        assert!(out.messages.iter().any(|m| m.starts_with("M42  RA 83.81817")), "{:?}", out.messages);
        let csv = std::fs::read_to_string(&path).expect("the csv");
        assert!(csv.starts_with("catalogue,name,alias,ra,dec,diameter,mag,kind"), "{csv}");
        assert!(csv.contains("messier,M42,"), "{csv}");
    }

    #[test]
    fn a_cone_search_uses_arcminutes_and_reports_the_nearest_first() {
        let mut e = engine();
        let line = format!("catalog_search -catalog=messier -ra=83.82208 -dec=-5.39111 -radius=360 -max=5 -dir={}", data());
        let out = e.exec_line(&line).expect("the search");
        assert!(out.messages[0].starts_with("M42"), "{:?}", out.messages);
        assert!(out.messages.iter().any(|m| m.contains("objects found")));
    }

    #[test]
    fn the_shipped_data_folder_is_found_from_the_environment_or_the_argument() {
        let p: SearchParams = serde_json::from_value(serde_json::json!({
            "catalog":"messier","name":"M42","ra":null,"dec":null,"radius":null,"mag":null,"max":50,"out":null,"dir":data()
        }))
        .expect("the parameters");
        let dir = data_folder(p.dir.as_deref()).expect("the data folder");
        assert!(dir.join("messier.csv").exists());
    }

    #[test]
    fn the_online_query_refuses_an_unknown_table_and_a_missing_position() {
        let mut e = engine();
        let err = e.exec_line("catalog_query -catalog=hubble -ra=10 -dec=20").expect_err("unknown");
        assert!(err.to_string().contains("it is one of"), "{err}");
        let err = e.exec_line("catalog_query -catalog=gaia -dec=20").expect_err("no ra");
        assert!(err.to_string().contains("catalog_query"), "{err}");
        let err = e.exec_line("catalog_query -catalog=gaia -ra=10 -dec=95").expect_err("off the sky");
        assert!(err.to_string().contains("not on the sky"), "{err}");
    }

    #[test]
    fn an_unknown_catalogue_is_refused_with_the_list() {
        let mut e = engine();
        let err = e.exec_line("catalog_search -catalog=hubble -name=M42").expect_err("unknown");
        assert!(err.to_string().contains("it is one of all"), "{err}");
    }

    #[test]
    fn a_search_without_a_name_or_a_position_is_refused() {
        let mut e = engine();
        let err = e.exec_line("catalog_search -catalog=messier").expect_err("no query");
        assert!(err.to_string().contains("catalog_search"), "{err}");
    }
}
