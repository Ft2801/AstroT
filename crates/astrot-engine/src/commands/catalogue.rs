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

/// The most stars of one file: the brightest ones.
const CATQUERY_MOST: usize = 3000;

const CATQUERY_USAGE: &str = "catquery [limit_magnitude] [-cat=] [-ra=<deg>] [-dec=<deg>] [-radius=<deg>] [-obscode=] [-out=filename]";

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
        super::gaia_library::local_cone(ra, dec, radius, limit, CATQUERY_MOST)
    } else {
        astrot_net::cone_search(table, ra, dec, radius, limit, CATQUERY_MOST)
    }
    .map_err(|err| Error::param("catquery", format!("the catalogue query failed: {err}")))?;
    // The window leaves the name empty for the usual one.
    let target = e.resolve(if p.out.trim().is_empty() { "cat.csv" } else { &p.out });
    astrot_core::atomic::save(&target, astrot_net::to_csv(table, &rows))
        .map_err(|err| Error::param("catquery", format!("could not write {}: {err}", target.display())))?;
    messages.push(format!("{} stars written to {}", rows.len(), target.display()));
    if rows.len() >= CATQUERY_MOST {
        messages.push(format!(
            "The field may hold more stars: only the {CATQUERY_MOST} brightest are kept. Use a smaller radius or a brighter magnitude limit for all of them"
        ));
    }
    Ok(Outcome { messages, data: Some(json!({ "rows": rows.len() })) })
}

/// The cones of stars kept on the disk, one file each: the calibrations of a field ask the servers
/// once, whatever the tool and the session.
mod kept {
    use astrot_net::{Row, Table};
    use std::path::{Path, PathBuf};

    /// Centre, radius and magnitude limit of a cone.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct Cone {
        pub ra: f64,
        pub dec: f64,
        pub radius: f64,
        pub limit: f64,
    }

    impl Cone {
        fn separation(&self, ra: f64, dec: f64) -> f64 {
            let (d1, d2) = (self.dec.to_radians(), dec.to_radians());
            let half = |x: f64| (x / 2.0).sin().powi(2);
            let a = half(d2 - d1) + d1.cos() * d2.cos() * half((ra - self.ra).to_radians());
            2.0 * a.sqrt().min(1.0).asin().to_degrees()
        }

        fn holds(&self, other: &Self) -> bool {
            self.limit >= other.limit - 1e-6 && self.separation(other.ra, other.dec) + other.radius <= self.radius + 1e-6
        }

        fn file(&self, t: &Table) -> String {
            format!("stars_{}_{:.5}_{:.5}_{:.4}_{:.2}.csv", t.name.replace('_', "-"), self.ra, self.dec, self.radius, self.limit)
        }

        fn of_file(name: &str, t: &Table) -> Option<Self> {
            let rest = name.strip_prefix("stars_")?.strip_suffix(".csv")?.strip_prefix(&t.name.replace('_', "-"))?.strip_prefix('_')?;
            let v: Vec<f64> = rest.split('_').map(str::parse).collect::<Result<_, _>>().ok()?;
            let [ra, dec, radius, limit] = v[..] else { return None };
            Some(Self { ra, dec, radius, limit })
        }

        /// The stars of `rows` inside the cone.
        pub fn cut(&self, rows: Vec<Row>) -> Vec<Row> {
            rows.into_iter().filter(|r| r.mag.is_none_or(|m| m <= self.limit) && self.separation(r.ra, r.dec) <= self.radius).collect()
        }
    }

    /// The stars of a kept cone that holds this one.
    pub fn read(dir: &Path, t: &Table, cone: &Cone) -> Option<Vec<Row>> {
        let files = std::fs::read_dir(dir).ok()?.flatten();
        let found = files.filter(|f| f.file_name().to_str().and_then(|n| Cone::of_file(n, t)).is_some_and(|c| c.holds(cone)));
        let smallest = found.min_by_key(|f| f.metadata().map_or(u64::MAX, |m| m.len()))?;
        let rows = astrot_net::parse_csv(&std::fs::read_to_string(smallest.path()).ok()?).ok()?;
        Some(cone.cut(rows)).filter(|r| !r.is_empty())
    }

    pub fn write(dir: &Path, t: &Table, cone: &Cone, rows: &[Row]) -> std::io::Result<PathBuf> {
        let cell = |v: Option<f64>| v.map(|v| v.to_string()).unwrap_or_default();
        let mut text = String::from("name,ra,dec,mag,bmag,rpmag,pmra,pmdec,teff\n");
        for r in rows {
            let name = r.name.replace([',', '"', '\n'], " ");
            let cells = [r.mag, r.bmag, r.rpmag, r.pmra, r.pmdec, r.teff].map(cell).join(",");
            text.push_str(&format!("{name},{},{},{cells}\n", r.ra, r.dec));
        }
        std::fs::create_dir_all(dir)?;
        let path = dir.join(cone.file(t));
        // Whole or not at all: another window may read the folder now.
        let part = path.with_extension("part");
        std::fs::write(&part, text)?;
        std::fs::rename(&part, &path)?;
        Ok(path)
    }
}

/// One download at a time: a calibration started while the stars of its field are on their way waits
/// for them instead of asking again.
static DOWNLOAD: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The `max` brightest stars of a cone down to `limit`: from the disk when a kept cone holds them,
/// from the servers otherwise.
pub(super) fn stars_of_cone(
    online: bool,
    t: &'static astrot_net::Table,
    centre: [f64; 2],
    radius: f64,
    limit: f64,
    max: usize,
) -> std::result::Result<Vec<astrot_net::Row>, String> {
    // The query carries two decimals of the radius and one of the limit.
    let round = |v: f64, k: f64| (v * k).round() / k;
    let cone = kept::Cone { ra: centre[0], dec: centre[1], radius: round(radius, 100.0).max(0.01), limit: round(limit, 10.0) };
    let dir = super::seq_platesolve::cache_folder();
    let kept = || dir.as_ref().and_then(|d| kept::read(d, t, &cone));
    let brightest = |mut rows: Vec<astrot_net::Row>| {
        let mag = |r: &astrot_net::Row| r.mag.unwrap_or(f64::INFINITY);
        rows.sort_by(|a, b| mag(a).total_cmp(&mag(b)));
        rows.truncate(max.max(1));
        rows
    };
    let from_disk = |rows: Vec<astrot_net::Row>| {
        astrot_core::live::log(&format!("Using already downloaded catalogue {}", t.name));
        brightest(rows)
    };
    if let Some(rows) = kept() {
        return Ok(from_disk(rows));
    }
    if !online {
        return Err("the session is offline: run `online` to allow the network".to_string());
    }
    let _one = loop {
        match DOWNLOAD.try_lock() {
            Ok(guard) => break guard,
            Err(std::sync::TryLockError::Poisoned(p)) => break p.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                astrot_core::stop::point();
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    };
    if let Some(rows) = kept() {
        return Ok(from_disk(rows));
    }
    // A little wider than asked: a new plate solution moves the centre by a few arcseconds.
    let wide = kept::Cone { radius: cone.radius + 0.02, ..cone };
    let rows = astrot_net::cone_search(t, wide.ra, wide.dec, wide.radius, Some(wide.limit), usize::MAX)?;
    if let Some(d) = dir.as_ref().filter(|_| !rows.is_empty() && rows.len() < 300_000) {
        let _ = kept::write(d, t, &wide, &rows);
    }
    Ok(brightest(cone.cut(rows)))
}

/// `BRIGHTEST_STARS`, the star count the solver and the photometry aim for.
pub(super) const BRIGHTEST_STARS: usize = 2000;

/// `catalog_project_with_WCS` with `use_proper_motion`: the Julian years from the epoch of a
/// catalogue to the DATE-OBS of the image (the start of the exposure), over which its stars move
/// by their proper motions; 0 when the image has no date, and then no star moves.
pub(super) fn proper_motion_years(meta: &astrot_core::Metadata, epoch_jd: f64) -> f64 {
    meta.get_str("DATE-OBS").and_then(super::aavso_batch::julian).map_or(0.0, |jd| (jd - epoch_jd) / 365.25)
}

/// `compute_mag_limit_from_position_and_fov`: the brightest magnitude the frame can hold, from the
/// galactic extinction of its position and the area it covers.
pub(super) fn compute_mag_limit_from_position_and_fov(ra: f64, dec: f64, fov_degrees: f64, nstars: usize) -> f64 {
    // one implementation: the one of the plate solver, `log10f` in single precision as the reference
    super::seq_platesolve::limit_magnitude(ra, dec, fov_degrees, nstars)
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "catquery",
        aliases: &[],
        usage: CATQUERY_USAGE,
        summary: "Query a catalogue around a position and save the result to a CSV file",
        origins: &[Origin::Engine],
        needs_image: false,
        records_history: false,
        parse: parse_catquery,
        exec: exec_catquery,
        params: &[],
    }]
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

#[cfg(test)]
mod kept_tests {
    use super::kept::{Cone, read, write};

    #[test]
    fn a_kept_cone_gives_the_smaller_ones_inside_it() {
        let dir = std::env::temp_dir().join(format!("astrot-kept-{}", std::process::id()));
        let dir = dir.as_path();
        let t = astrot_net::table("gaia").expect("the table");
        let star = |ra: f64, mag: f64| {
            let mut rows = astrot_net::parse_csv(&format!("ra,dec,mag,bmag,rpmag\n{ra},10.5,{mag},9.25,8.125\n")).expect("a star");
            rows.remove(0)
        };
        let rows = vec![star(100.0, 9.0), star(100.9, 10.0), star(100.1, 14.0)];
        write(dir, t, &Cone { ra: 100.0, dec: 10.5, radius: 1.0, limit: 14.5 }, &rows).expect("the file");
        let small = Cone { ra: 100.01, dec: 10.5, radius: 0.5, limit: 13.0 };
        assert_eq!(read(dir, t, &small), Some(vec![rows[0].clone()]), "the faint and the far star are left out");
        assert_eq!(read(dir, t, &Cone { limit: 15.0, ..small }), None, "too faint for the file");
        assert_eq!(read(dir, t, &Cone { ra: 101.0, ..small }), None, "past its edge");
        assert_eq!(read(dir, astrot_net::table("gaiadr3").expect("the other table"), &small), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
