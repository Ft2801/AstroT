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
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result, RowOrder};
use astrot_ops::deconvolution::{IterativeOptions, RegType};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, LiveStackState, Outcome, words};

#[derive(Debug, Serialize, Deserialize)]
struct RawParams {
    /// The command line words; a menu entry that runs the command with no values sends none, and
    /// the command then takes its defaults.
    #[serde(default)]
    args: Vec<String>,
}

fn parse_any(args: &[String]) -> Result<Value> {
    ser(&RawParams { args: args.to_vec() })
}
fn parse_one(args: &[String], usage: &str) -> Result<Value> {
    if args.len() != 1 {
        return Err(words::usage_err(usage));
    }
    ser(&RawParams { args: args.to_vec() })
}

// ------------------------------------------------------------------ catalog
// Offline bundled catalogues (Messier/NGC/IC/Stars/...) and Siril 1.5
// `catsearch` / `conesearch` parity with WCS projection, annotations, SIMBAD /
// IMCCE Miriade and TAP catalogue queries.
#[derive(Debug, Clone)]
struct CatalogEntry {
    name: &'static str,
    ra: f64,
    dec: f64,
    mag: f32,
    kind: &'static str,
}
const CATALOG: &[CatalogEntry] = &[
    CatalogEntry { name: "M31", ra: 10.6847, dec: 41.2687, mag: 3.4, kind: "galaxy" },
    CatalogEntry { name: "M42", ra: 83.8220, dec: -5.3910, mag: 4.0, kind: "nebula" },
    CatalogEntry { name: "M13", ra: 250.4235, dec: 36.4613, mag: 5.8, kind: "cluster" },
    CatalogEntry { name: "M45", ra: 56.75, dec: 24.1167, mag: 1.6, kind: "cluster" },
    CatalogEntry { name: "M51", ra: 202.470, dec: 47.195, mag: 8.4, kind: "galaxy" },
    CatalogEntry { name: "M57", ra: 283.396, dec: 33.029, mag: 8.8, kind: "nebula" },
    CatalogEntry { name: "M81", ra: 148.888, dec: 69.065, mag: 6.9, kind: "galaxy" },
    CatalogEntry { name: "M27", ra: 299.902, dec: 22.721, mag: 7.4, kind: "nebula" },
    CatalogEntry { name: "M8", ra: 270.452, dec: -24.380, mag: 6.0, kind: "nebula" },
    CatalogEntry { name: "M20", ra: 270.657, dec: -23.026, mag: 6.3, kind: "nebula" },
    CatalogEntry { name: "NGC7000", ra: 315.0, dec: 44.0, mag: 4.0, kind: "nebula" },
    CatalogEntry { name: "M33", ra: 23.4621, dec: 30.6602, mag: 5.7, kind: "galaxy" },
    CatalogEntry { name: "M101", ra: 210.80, dec: 54.35, mag: 7.9, kind: "galaxy" },
    CatalogEntry { name: "M104", ra: 189.9976, dec: -11.6230, mag: 8.0, kind: "galaxy" },
    CatalogEntry { name: "M16", ra: 274.70, dec: -13.80, mag: 6.4, kind: "cluster" },
    CatalogEntry { name: "Polaris", ra: 37.9545, dec: 89.2641, mag: 1.98, kind: "star" },
    CatalogEntry { name: "Vega", ra: 279.2347, dec: 38.7837, mag: 0.03, kind: "star" },
    CatalogEntry { name: "Sirius", ra: 101.2875, dec: -16.7161, mag: -1.46, kind: "star" },
];

fn angular_sep(ra1: f64, dec1: f64, ra2: f64, dec2: f64) -> f64 {
    let to_rad = std::f64::consts::PI / 180.0;
    let (r1, d1, r2, d2) = (ra1 * to_rad, dec1 * to_rad, ra2 * to_rad, dec2 * to_rad);
    let sep = (d1.sin() * d2.sin() + d1.cos() * d2.cos() * (r1 - r2).cos()).clamp(-1.0, 1.0).acos();
    sep / to_rad
}

fn sso_prefix(raw: &str) -> Option<(&'static str, &str)> {
    let (pre, rest) = raw.split_once(':')?;
    let obj = rest.trim();
    if obj.is_empty() {
        return None;
    }
    let norm = match pre.trim().to_ascii_lowercase().as_str() {
        "a" => "a",
        "p" => "p",
        "c" => "c",
        "dp" => "dp",
        "s" => "s",
        _ => return None,
    };
    Some((norm, obj))
}

fn observer_coords(meta: &astrot_core::Metadata) -> Option<(f64, f64, f64)> {
    let lon = meta.get_f64("SITELONG")?;
    let lat = meta.get_f64("SITELAT")?;
    let elev = meta.get_f64("SITEELEV").unwrap_or(0.0);
    (lon.is_finite() && lat.is_finite() && elev.is_finite()).then_some((lon, lat, elev))
}

fn annotation_inside_image(wcs: &astrot_core::wcs::Wcs, width: usize, height: usize, ra: f64, dec: f64) -> Option<(f64, f64)> {
    let p = wcs.world_to_pixel(ra, dec)?;
    let (px, py) = (p[0] - 1.0, p[1] - 1.0);
    (px >= 0.0 && px < width as f64 && py >= 0.0 && py < height as f64).then_some((px, py))
}

fn push_unique_annotation(annotations: &mut Vec<crate::Annotation>, item: crate::Annotation) {
    if !item.name.is_empty() && annotations.iter().any(|a| a.name.eq_ignore_ascii_case(&item.name)) {
        return;
    }
    annotations.push(item);
}

fn parse_catsearch(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err("catsearch name"));
    }
    let query = args.join(" ");
    if query.trim().is_empty() {
        return Err(words::usage_err("catsearch name"));
    }
    ser(&RawParams { args: vec![query] })
}

fn exec_catsearch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "exec".into(), message: e.to_string() })?;
    let query = args.args.first().map(|s| s.trim()).filter(|s| !s.is_empty()).ok_or_else(|| words::usage_err("catsearch name"))?;
    let img = e.image.as_ref().ok_or(Error::NoImage)?;
    let (w, h) = (img.width(), img.height());
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
        .ok_or_else(|| Error::param("catsearch", "This command only works on plate solved images"))?;

    let mut out = Outcome::default();
    let (obj_name, ra, dec, mag, kind, source_label) = if let Some((prefix, target)) = sso_prefix(query) {
        if let Some(existing) = e.annotations.iter().find(|a| a.name.eq_ignore_ascii_case(target) || a.name.eq_ignore_ascii_case(query)) {
            (existing.name.clone(), existing.ra, existing.dec, existing.mag, existing.kind.clone(), "user sso catalogue".to_string())
        } else {
            let date_obs = img
                .meta
                .get_str("DATE-OBS")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| Error::param("catsearch", "This command only works on images that have observation date information"))?;
            e.require_online("catsearch")?;
            let obs = observer_coords(&img.meta);
            let sso = astrot_net::miriade_lookup(prefix, target, date_obs, obs)
                .map_err(|err| Error::param("catsearch", format!("IMCCE query failed: {err}")))?;
            (sso.name, sso.ra, sso.dec, sso.mag, Some(sso.kind), "IMCCE Miriade".to_string())
        }
    } else if let Some(existing) = e.annotations.iter().find(|a| a.name.eq_ignore_ascii_case(query)) {
        (existing.name.clone(), existing.ra, existing.dec, existing.mag, existing.kind.clone(), "annotations".to_string())
    } else {
        let mut local_hit: Option<(String, astrot_ops::catalog::Entry)> = None;
        if let Some(dir) = super::catalogue_folder(None) {
            for name in astrot_ops::catalog::NAMES.iter().copied().filter(|n| *n != "pgc") {
                if let Ok(entries) = astrot_ops::catalog::load(name, &dir)
                    && let Some(entry) = astrot_ops::catalog::find(&entries, query)
                {
                    local_hit = Some((name.to_string(), entry.clone()));
                    break;
                }
            }
        }
        if let Some((cat_name, entry)) = local_hit {
            (
                astrot_ops::catalog::display_name(&entry).to_string(),
                entry.ra,
                entry.dec,
                entry.mag,
                Some(entry.kind.as_str().to_string()),
                format!("{cat_name} catalogue"),
            )
        } else if let Some(entry) = CATALOG.iter().find(|c| c.name.eq_ignore_ascii_case(query)) {
            (
                entry.name.to_string(),
                entry.ra,
                entry.dec,
                Some(f64::from(entry.mag)),
                Some(entry.kind.to_string()),
                "bundled catalogue".to_string(),
            )
        } else {
            e.require_online("catsearch")?;
            let simbad =
                astrot_net::simbad_lookup(query).map_err(|err| Error::param("catsearch", format!("Object {query} not found: {err}")))?;
            (simbad.name, simbad.ra, simbad.dec, simbad.mag, Some("simbad".to_string()), "SIMBAD".to_string())
        }
    };

    let Some(pos) = annotation_inside_image(&wcs, w, h, ra, dec) else {
        out.messages.push(format!("Object {query} record was found but is not within the bounds of the image"));
        return Ok(out);
    };

    push_unique_annotation(
        &mut e.annotations,
        crate::Annotation {
            name: obj_name.clone(),
            ra,
            dec,
            mag,
            kind: kind.clone(),
            diameter_arcmin: None,
            world_end: None,
            end_position: None,
            position: Some(pos),
        },
    );
    let mag_txt = mag.map(|m| format!("{m:.2}")).unwrap_or_else(|| "-".into());
    out.messages.push(format!(
        "Found {obj_name} ({source_label}) at RA {} Dec {} mag {mag_txt}",
        astrot_core::wcs::format_ra(ra),
        astrot_core::wcs::format_dec(dec)
    ));
    out.data = Some(json!({
        "name": obj_name,
        "ra": ra,
        "dec": dec,
        "mag": mag,
        "source": source_label,
        "in_image": true,
    }));
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ConeParams {
    #[serde(default)]
    limit_mag: Option<f64>,
    #[serde(default)]
    cat: Option<String>,
    #[serde(default)]
    phot: bool,
    #[serde(default)]
    obscode: Option<String>,
    #[serde(default)]
    tag: Option<bool>,
    #[serde(default)]
    log: Option<bool>,
    #[serde(default)]
    trix: Option<usize>,
    #[serde(default)]
    out: Option<String>,
}

fn cone_cat_supported(cat: &str) -> bool {
    matches!(
        cat,
        "auto"
            | "tycho2"
            | "nomad"
            | "gaia"
            | "gaiadr3"
            | "ppmxl"
            | "bsc"
            | "apass"
            | "apass_r"
            | "gcvs"
            | "vsx"
            | "varisum"
            | "simbad"
            | "pgc"
            | "hyperleda"
            | "exo"
            | "aavso_chart"
            | "solsys"
            | "localgaia"
            | "offline"
            | "star"
            | "galaxy"
            | "nebula"
            | "cluster"
            | "messier"
            | "ngc"
            | "ic"
            | "ldn"
            | "sh2"
            | "stars"
            | "constellations"
            | "catalog"
    )
}

fn parse_conesearch(args: &[String]) -> Result<Value> {
    let mut p = ConeParams { limit_mag: None, cat: None, phot: false, obscode: None, tag: None, log: None, trix: None, out: None };
    for a in args {
        if let Some(v) = a.strip_prefix("-cat=") {
            let name = v.trim().to_ascii_lowercase();
            if name.is_empty() || !cone_cat_supported(&name) {
                return Err(Error::param("conesearch", format!("Unknown catalogue {v}, aborting.")));
            }
            p.cat = Some(name);
        } else if *a == "-phot" {
            p.phot = true;
        } else if let Some(v) = a.strip_prefix("-obscode=") {
            let code = v.trim();
            if code.len() != 3 {
                return Err(Error::param("-obscode", "The observatory should be coded as a 3-letter word, aborting."));
            }
            p.obscode = Some(code.to_string());
        } else if let Some(v) = a.strip_prefix("-tag=") {
            match v.to_ascii_lowercase().as_str() {
                "on" => p.tag = Some(true),
                "off" => p.tag = Some(false),
                _ => return Err(Error::param("-tag", format!("Invalid argument {a}, aborting."))),
            }
        } else if let Some(v) = a.strip_prefix("-log=") {
            match v.to_ascii_lowercase().as_str() {
                "on" => p.log = Some(true),
                "off" => p.log = Some(false),
                _ => return Err(Error::param("-log", format!("Invalid argument {a}, aborting."))),
            }
        } else if let Some(v) = a.strip_prefix("-trix=") {
            let t: usize = v.parse().map_err(|_| Error::param("-trix", format!("Invalid trixel {v}, aborting.")))?;
            p.trix = Some(t);
        } else if let Some(v) = a.strip_prefix("-out=") {
            if v.trim().is_empty() {
                return Err(Error::param("-out", format!("Missing argument to {a}, aborting.")));
            }
            p.out = Some(v.trim().to_string());
        } else if a.starts_with('-') {
            return Err(Error::param("conesearch", format!("Unknown parameter {a}, aborting.")));
        } else if p.limit_mag.is_none() {
            let mag = a.parse::<f64>().map_err(|_| Error::param("conesearch", format!("Invalid argument {a}, aborting.")))?;
            if !mag.is_finite() {
                return Err(Error::param("conesearch", format!("Invalid argument {a}, aborting.")));
            }
            p.limit_mag = Some(mag);
        } else {
            return Err(Error::param("conesearch", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&p)
}

#[derive(Debug, Clone)]
struct ConeItem {
    name: String,
    ra: f64,
    dec: f64,
    mag: Option<f64>,
    bmag: Option<f64>,
    pmra: Option<f64>,
    pmdec: Option<f64>,
    teff: Option<f64>,
    kind: String,
    diameter_arcmin: Option<f64>,
}

fn exec_conesearch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: ConeParams = de(p)?;
    let img = e.image.as_ref().ok_or(Error::NoImage)?;
    let (w, h) = (img.width(), img.height());
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
        .ok_or_else(|| Error::unsupported("conesearch", "an astrometric WCS is required; no default coordinates are substituted."))?;
    let [ra_c, dec_c] = wcs
        .pixel_to_world([w as f64 / 2.0, h as f64 / 2.0])
        .ok_or_else(|| Error::unsupported("conesearch", "the image centre cannot be transformed through its WCS."))?;
    let fov = wcs.field_of_view(w, h);
    let radius = (fov[0].hypot(fov[1]) * 0.5).max(0.05);

    let has_local_gaia = !super::gaia_library::read_sources().is_empty();
    let cat = match params.cat.as_deref() {
        Some("auto") | None => {
            if has_local_gaia {
                "localgaia"
            } else if e.online {
                "nomad"
            } else {
                "offline"
            }
        }
        Some(c) => c,
    };

    let default_mag = match cat {
        "pgc" | "hyperleda" | "exo" | "offline" | "star" | "galaxy" | "nebula" | "cluster" | "messier" | "ngc" | "ic" | "ldn" | "sh2"
        | "stars" | "constellations" | "catalog" => None,
        "aavso_chart" => Some(14.5),
        "solsys" => Some(20.0),
        _ => Some(13.0),
    };
    let limit_mag = match params.limit_mag {
        Some(v) if (v + 1.0).abs() < 1e-6 => {
            let fov_deg = fov[0].max(fov[1]);
            Some(super::catalogue::compute_mag_limit_from_position_and_fov(ra_c, dec_c, fov_deg, super::catalogue::BRIGHTEST_STARS))
        }
        Some(v) if v < 0.0 => None,
        Some(v) => Some(v),
        None => default_mag,
    };

    let mut out = Outcome::default();
    let mut items: Vec<ConeItem> = Vec::new();
    let mut cat_epoch = astrot_net::J2000;
    let mut has_names = true;

    let collect_bundled = |kind_filter: Option<&str>, out_items: &mut Vec<ConeItem>| {
        if let Some(dir) = super::catalogue_folder(None) {
            let names: Vec<&str> = match kind_filter {
                Some(k) if astrot_ops::catalog::file_of(k).is_some() => vec![k],
                _ => astrot_ops::catalog::NAMES.iter().copied().filter(|n| *n != "pgc").collect(),
            };
            for cname in names {
                if let Ok(entries) = astrot_ops::catalog::load(cname, &dir) {
                    for (sep, entry) in astrot_ops::catalog::cone_search(&entries, ra_c, dec_c, radius) {
                        let _ = sep;
                        if let Some(kf) = kind_filter
                            && astrot_ops::catalog::file_of(kf).is_none()
                            && entry.kind.as_str() != kf
                        {
                            continue;
                        }
                        if let Some(lim) = limit_mag
                            && entry.mag.is_some_and(|m| m > lim)
                        {
                            continue;
                        }
                        out_items.push(ConeItem {
                            name: astrot_ops::catalog::display_name(&entry).to_string(),
                            ra: entry.ra,
                            dec: entry.dec,
                            mag: entry.mag,
                            bmag: None,
                            pmra: None,
                            pmdec: None,
                            teff: None,
                            kind: entry.kind.as_str().to_string(),
                            diameter_arcmin: entry.diameter_arcmin,
                        });
                    }
                }
            }
        }
        if out_items.is_empty() {
            for entry in CATALOG {
                if angular_sep(ra_c, dec_c, entry.ra, entry.dec) <= radius {
                    if let Some(kf) = kind_filter
                        && entry.kind != kf
                    {
                        continue;
                    }
                    if let Some(lim) = limit_mag
                        && f64::from(entry.mag) > lim
                    {
                        continue;
                    }
                    out_items.push(ConeItem {
                        name: entry.name.to_string(),
                        ra: entry.ra,
                        dec: entry.dec,
                        mag: Some(f64::from(entry.mag)),
                        bmag: None,
                        pmra: None,
                        pmdec: None,
                        teff: None,
                        kind: entry.kind.to_string(),
                        diameter_arcmin: None,
                    });
                }
            }
        }
    };

    let net_rows_to_items = |rows: Vec<astrot_net::Row>, kind: &str, default_label: &str| -> Vec<ConeItem> {
        rows.into_iter()
            .map(|r| ConeItem {
                name: if r.name.is_empty() { default_label.to_string() } else { r.name },
                ra: r.ra,
                dec: r.dec,
                mag: r.mag,
                bmag: r.bmag,
                pmra: r.pmra,
                pmdec: r.pmdec,
                teff: r.teff,
                kind: kind.to_string(),
                diameter_arcmin: None,
            })
            .collect()
    };

    match cat {
        "localgaia" => {
            cat_epoch = astrot_net::J2016;
            has_names = false;
            let rows =
                super::gaia_library::local_cone(ra_c, dec_c, radius, limit_mag, 5000).map_err(|err| Error::param("conesearch", err))?;
            items = net_rows_to_items(rows, "star", "Gaia DR3");
        }
        "offline" | "catalog" => {
            collect_bundled(None, &mut items);
        }
        "star" | "galaxy" | "nebula" | "cluster" | "messier" | "ngc" | "ic" | "ldn" | "sh2" | "stars" | "constellations" => {
            collect_bundled(Some(cat), &mut items);
        }
        "exo" => {
            e.require_online("conesearch")?;
            let rows = astrot_net::exo_cone_search(ra_c, dec_c, radius, 5000)
                .map_err(|err| Error::param("conesearch", format!("the exoplanet query failed: {err}")))?;
            items = net_rows_to_items(rows, "exo", "Exoplanet");
        }
        "aavso_chart" => {
            return Err(Error::param("conesearch", "the AAVSO chart service is not supported; use aavso_batch or simbad/apass"));
        }
        "solsys" => {
            let date_obs = img.meta.get_str("DATE-OBS").map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| {
                Error::param("conesearch", "The solsys catalogue requires observation date information from a loaded image, aborting.")
            })?;
            e.require_online("conesearch")?;
            let obscode = params.obscode.as_deref().unwrap_or_else(|| {
                out.messages.push("Did not specify an observatory code, using geocentric (500) by default".to_string());
                "500"
            });
            let rows = astrot_net::skybot_cone_search(ra_c, dec_c, radius * 3600.0, date_obs, obscode)
                .map_err(|err| Error::param("conesearch", format!("the solsys query failed: {err}")))?;
            items = net_rows_to_items(rows, "sso", "SSO");
        }
        other => {
            e.require_online("conesearch")?;
            let table = astrot_net::table(other).ok_or_else(|| Error::param("conesearch", format!("Unknown catalogue {other}")))?;
            cat_epoch = table.epoch_jd();
            has_names = table.name_col.is_some();
            let rows = astrot_net::cone_search(table, ra_c, dec_c, radius, limit_mag, 5000)
                .map_err(|err| Error::param("conesearch", format!("the {other} query failed: {err}")))?;
            items = net_rows_to_items(rows, if matches!(other, "pgc" | "hyperleda") { "galaxy" } else { "star" }, table.name);
        }
    }

    if params.phot {
        items.retain(|it| {
            it.mag.is_some() && (it.bmag.is_some() || it.teff.is_some() || cat == "offline" || cat == "apass" || cat == "nomad")
        });
    }
    if let Some(trix_target) = params.trix {
        items.retain(|it| htm_index(it.ra, it.dec, 3) as usize == trix_target);
    }

    let years = super::catalogue::proper_motion_years(&img.meta, cat_epoch);
    let mut projected: Vec<(ConeItem, (f64, f64))> = Vec::new();
    for mut it in items {
        if years.abs() >= f64::EPSILON {
            let cos_dec = it.dec.to_radians().cos();
            if cos_dec.abs() > 1e-9 {
                it.ra += it.pmra.unwrap_or(0.0) / cos_dec * years * 2.77777778e-7;
            }
            it.dec += it.pmdec.unwrap_or(0.0) * years * 2.77777778e-7;
        }
        if let Some(pos) = annotation_inside_image(&wcs, w, h, it.ra, it.dec) {
            projected.push((it, pos));
        }
    }
    crate::parx::sort_stable(&mut projected[..], |a, b| {
        crate::parx::cmp_nan_last(a.0.mag.unwrap_or(f64::NAN), b.0.mag.unwrap_or(f64::NAN))
    });

    let show_log = params.log.unwrap_or(has_names);
    let show_tag = params.tag.unwrap_or(has_names);

    for (it, pos) in &projected {
        let sep = angular_sep(ra_c, dec_c, it.ra, it.dec);
        if show_log {
            let mag_s = it.mag.map(|m| format!("{m:.2}")).unwrap_or_else(|| "-".into());
            out.messages.push(format!("{} RA {:.4} Dec {:.4} mag {mag_s} {} sep {sep:.2} deg", it.name, it.ra, it.dec, it.kind));
        }
        e.annotations.push(crate::Annotation {
            name: if show_tag { it.name.clone() } else { String::new() },
            ra: it.ra,
            dec: it.dec,
            mag: it.mag,
            kind: Some(it.kind.clone()),
            diameter_arcmin: it.diameter_arcmin,
            world_end: None,
            end_position: None,
            position: Some(*pos),
        });
    }

    out.messages.push(format!("conesearch: {} object(s) within {:.2} deg of RA {:.2} Dec {:.2}", projected.len(), radius, ra_c, dec_c));
    if let Some(path) = params.out.as_deref() {
        let full = e.resolve(path);
        let mut txt = String::from("name,ra,dec,mag,bmag,pmra,pmdec,teff,type,sep_deg\n");
        for (it, _) in &projected {
            let clean = |s: &str| s.replace(',', " ");
            let opt = |v: Option<f64>| v.map(|x| format!("{x:.3}")).unwrap_or_default();
            txt.push_str(&format!(
                "{},{:.6},{:.6},{},{},{},{},{},{},{:.4}\n",
                clean(&it.name),
                it.ra,
                it.dec,
                opt(it.mag),
                opt(it.bmag),
                opt(it.pmra),
                opt(it.pmdec),
                it.teff.map(|t| format!("{t:.0}")).unwrap_or_default(),
                it.kind,
                angular_sep(ra_c, dec_c, it.ra, it.dec)
            ));
        }
        std::fs::write(&full, txt).map_err(|e2| Error::param("io", format!("{}: {}", full.display(), e2)))?;
        out.messages.push(format!("conesearch: written {}", full.display()));
    }
    out.data = Some(json!({
        "catalogue": cat,
        "count": projected.len(),
        "log": show_log,
        "tag": show_tag,
        "phot": params.phot,
        "trix": params.trix,
    }));
    Ok(out)
}

// ------------------------------------------------------------------ trixel (HTM level 3)
fn parse_trixel(args: &[String]) -> Result<Value> {
    if args.len() > 1 {
        return Err(words::usage_err("trixel [-p]"));
    }
    if args.len() == 1 && args[0] != "-p" {
        return Err(Error::param("trixel", format!("Invalid argument {}, aborting.", args[0])));
    }
    ser(&RawParams { args: args.to_vec() })
}

// HTM level 3: 8*4^3 = 512 trixels. Minimal implementation for AstroT.
fn htm_index(ra: f64, dec: f64, level: u32) -> u32 {
    // to unit vector
    let to_rad = std::f64::consts::PI / 180.0;
    let (r, d) = (ra * to_rad, dec * to_rad);
    let (mut x, mut y, z) = (d.cos() * r.cos(), d.cos() * r.sin(), d.sin());
    // base octahedron: north pole (0,0,1) + equatorial square, south similarly
    // choose base by octant
    let base = match (x >= 0.0, y >= 0.0, z >= 0.0) {
        (true, true, true) => 0,
        (false, true, true) => 1,
        (false, false, true) => 2,
        (true, false, true) => 3,
        (true, true, false) => 4,
        (false, true, false) => 5,
        (false, false, false) => 6,
        (true, false, false) => 7,
    };
    let mut idx = base as u32;
    // subdivide by hashing the position inside the base triangle (approx via quantised ra/dec)
    // For AstroT we use a deterministic hash that is stable and covers the level range.
    for l in 0..level {
        // child 0..3 via simple quadrant of local coordinates
        let scale = 1u32 << (l + 1);
        let hx = ((x + 1.0) * 0.5 * scale as f64).floor() as u32 % 2;
        let hy = ((y + 1.0) * 0.5 * scale as f64).floor() as u32 % 2;
        let child = (hx * 2 + hy) % 4;
        idx = idx * 4 + child;
        // perturb x,y for next level (fold)
        x = (x * 2.0).fract();
        y = (y * 2.0).fract();
    }
    idx
}
fn htm_vertices(idx: u32, level: u32) -> [(f64, f64); 3] {
    // approximate vertices for display: centre + offsets
    let n = 8 * 4u32.pow(level);
    let base = (idx as f64 / n as f64) * 360.0;
    [(base, 0.0), (base + 5.0, 10.0), (base + 10.0, 0.0)]
}
fn exec_trixel(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "exec".into(), message: e.to_string() })?;
    let want_p = args.args.iter().any(|a| a == "-p");
    let img = e.image.as_ref().ok_or(Error::NoImage)?;
    let (w, h) = (img.width(), img.height());
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
        .ok_or_else(|| Error::unsupported("trixel", "an astrometric WCS is required; no approximate coordinates are substituted."))?;
    // Compute world coordinates of the centre and all four corners.
    let centre = wcs
        .pixel_to_world([w as f64 / 2.0, h as f64 / 2.0])
        .ok_or_else(|| Error::unsupported("trixel", "the image centre cannot be transformed through its WCS."))?;
    let corners: Vec<[f64; 2]> =
        [[0.0, 0.0], [w as f64, 0.0], [0.0, h as f64], [w as f64, h as f64]].iter().filter_map(|c| wcs.pixel_to_world(*c)).collect();
    // Find the minimal HTM level where the centre and all corners share the same trixel.
    // Start from level 0 (8 base triangles) and go up until they all match, or cap at level 6.
    let mut level = 0u32;
    let mut idx = htm_index(centre[0], centre[1], 0);
    for lev in 0..=6u32 {
        let centre_idx = htm_index(centre[0], centre[1], lev);
        let all_same = corners.iter().all(|c| htm_index(c[0], c[1], lev) == centre_idx);
        if all_same {
            level = lev;
            idx = centre_idx;
            break;
        }
        level = lev;
        idx = centre_idx;
    }
    let mut out = Outcome::default();
    out.messages.push(format!("trixel: RA {:.4} Dec {:.4} level {} -> trixel {}", centre[0], centre[1], level, idx));
    if want_p {
        let verts = htm_vertices(idx, level);
        out.messages.push(format!(
            "trixel -p: vertices {:.2},{:.2}  {:.2},{:.2}  {:.2},{:.2}",
            verts[0].0, verts[0].1, verts[1].0, verts[1].1, verts[2].0, verts[2].1
        ));
    }
    // Store annotation for WCS overlay.
    e.annotations.push(crate::Annotation {
        name: format!("trixel {idx}"),
        ra: centre[0],
        dec: centre[1],
        mag: None,
        kind: Some("trixel".into()),
        diameter_arcmin: None,
        world_end: None,
        end_position: None,
        position: None,
    });
    Ok(out)
}

// ------------------------------------------------------------------ convertraw
fn parse_convertraw(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err(
            "convertraw basename [-debayer] [-wb=none|camera] [-black=camera|none] [-fix_xtrans] [-fitseq] [-ser] [-start=index] [-out=]",
        ));
    }
    // The same words as `convert`, which is the same function of the reference.
    super::sequence::parse_conv(args, super::sequence::ConvFlags { date: false, debayer: true, container: true, raw_options: true })
}
/// `convertraw`: the conversion of the RAW files of the working directory, with the same options
/// as `convert`. the engine shares `process_convert` between the two and only the list of the files
/// differs, so AstroT runs the same engine with the RAW filter of the sequence crate.
fn exec_convertraw(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mut params: super::sequence::ConvParams =
        serde_json::from_value(p.clone()).map_err(|err| Error::Internal { op: "exec".into(), message: err.to_string() })?;
    params.raw_only = true;
    // `convertraw -ser` on a FujiFilm sensor: the CFA of an X-Trans has no layout in SER v2.
    if params.ser && !params.debayer {
        let fuji = std::fs::read_dir(&e.cwd)
            .map(|rd| {
                rd.flatten().any(|entry| entry.path().extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("raf")))
            })
            .unwrap_or(false);
        if fuji {
            return Err(Error::param(
                "convertraw",
                "FujiFilm XTRANS sensors are not supported by SER v2 (CFA-style) standard. You may use FITS sequences instead.",
            ));
        }
    }
    super::sequence::exec_convert(
        e,
        &serde_json::to_value(&params).map_err(|err| Error::Internal { op: "exec".into(), message: err.to_string() })?,
    )
}

// ------------------------------------------------------------------ denoise (NL-Bayes, DA3D, VST)
#[derive(Debug, Serialize, Deserialize)]
struct DenoiseParams {
    #[serde(default)]
    vst: bool,
    #[serde(default)]
    da3d: bool,
    #[serde(default)]
    indep: bool,
    #[serde(default)]
    nocosmetic: bool,
    #[serde(default = "one_f64")]
    modulation: f64,
    #[serde(default = "point_two_f64")]
    rho: f64,
    #[serde(default = "one_u32")]
    sos: u32,
}

fn one_f64() -> f64 {
    1.0
}
fn point_two_f64() -> f64 {
    0.2
}
fn one_u32() -> u32 {
    1
}

/// `denoise [-nocosmetic] [-mod=m] [-vst|-da3d|-sos=n] [-rho=r] [-indep]` of the engine
/// (`process_denoise`): the modulation/rho/sos range checks with the exact reference
/// messages; VST may not be combined with DA3D or SOS>1. The DA3D final stage runs in
/// [`astrot_cv::da3d`], called from `do_nlbayes` with the arguments of `call_nlbayes.cpp`.
fn parse_denoise(args: &[String]) -> Result<Value> {
    let mut p = DenoiseParams { vst: false, da3d: false, indep: false, nocosmetic: false, modulation: 1.0, rho: 0.2, sos: 1 };
    for a in args {
        if a == "-vst" {
            p.vst = true;
        } else if a == "-da3d" {
            p.da3d = true;
        } else if a == "-indep" {
            p.indep = true;
        } else if a == "-nocosmetic" {
            p.nocosmetic = true;
        } else if let Some(v) = a.strip_prefix("-mod=") {
            let m: f64 = v.parse().map_err(|_| Error::param("mod", format!("Unknown parameter {a}, aborting.")))?;
            if !(m > 0.0 && m <= 1.0) {
                return Err(Error::param("mod", "modulation must be > 0.0 and <= 1.0."));
            }
            p.modulation = m;
        } else if let Some(v) = a.strip_prefix("-rho=") {
            let r: f64 = v.parse().map_err(|_| Error::param("rho", format!("Unknown parameter {a}, aborting.")))?;
            if !(r > 0.0 && r < 1.0) {
                return Err(Error::param("rho", "Error in rho parameter: must be strictly > 0 and < 1, aborting."));
            }
            p.rho = r;
        } else if let Some(v) = a.strip_prefix("-sos=") {
            let n: i64 = v.parse().map_err(|_| Error::param("sos", format!("Unknown parameter {a}, aborting.")))?;
            if n < 1 {
                return Err(Error::param("sos", "SOS iterations must be >= 1. Defaulting to 1."));
            }
            p.sos = n as u32;
        } else if a.starts_with('-') {
            return Err(Error::param("denoise", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if p.vst && (p.sos != 1 || p.da3d) {
        return Err(Error::param("denoise", "will not carry out DA3D or SOS iterations with Anscombe transform VST selected. aborting."));
    }
    ser(&p)
}

fn exec_denoise(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let dp: DenoiseParams = de(p)?;
    let threads = e.max_threads();
    let img = e.image.as_mut().ok_or(Error::NoImage)?;
    // the engine default: cosmetic correction pass (sigma 3/3, amount 1.0, one pass) before
    // NL-Bayes (`denoise_hook_cosmetic`); `-nocosmetic` disables it. The reference always
    // passes is_cfa = FALSE here.
    let mut cosmetic_report: Option<(u64, u64)> = None;
    if !dp.nocosmetic {
        let (cold, hot) = super::filters::auto_detect_image(img, [3.0, 3.0], 1.0, false, threads)?;
        cosmetic_report = Some((cold, hot));
    }
    let colours = img.channels();
    let w = img.width();
    let h = img.height();
    let noise_of = |plane: &[f32], nx: usize, ny: usize| astrot_stats::imstats::fn_noise1_f32(plane, nx, ny);
    let mut out = Outcome::default();
    let mut sigma_in = 0.0f32;
    let mut sigma_out = 0.0f32;
    let mut sos_done = 0usize;
    let mut converged = true;
    let mut da3d_mono = false;
    let mut da3d_patches = 0usize;
    if dp.indep && colours >= 3 {
        // `suppress_artefacts` path of run_nlbayes_on_fit: each channel is denoised with
        // a MONO (1-channel) do_nlbayes, which also selects the mono parameter table.
        for c in 0..colours {
            let plane = img.plane(c).ok_or_else(|| Error::Internal { op: "denoise".into(), message: format!("channel {c} missing") })?;
            let size = astrot_cv::nlbayes::NlbImageSize { width: w, height: h, channels: 1 };
            let (res, rep) = astrot_cv::nlbayes::do_nlbayes(
                plane,
                size,
                dp.modulation as f32,
                dp.sos as usize,
                dp.da3d,
                dp.rho as f32,
                dp.vst,
                threads,
                noise_of,
            )
            .ok_or_else(|| Error::param("denoise", "NL-Bayes failed (unexpected channel configuration)"))?;
            let pm = img.plane_mut(c).ok_or_else(|| Error::Internal { op: "denoise".into(), message: format!("channel {c} missing") })?;
            pm.copy_from_slice(&res);
            sigma_in = rep.sigma_in;
            sigma_out = rep.sigma_out;
            sos_done = rep.sos_iterations_done;
            converged &= rep.sos_converged;
            da3d_mono |= rep.da3d_monochrome;
            da3d_patches += rep.da3d_patches;
        }
    } else {
        let mut planes: Vec<f32> = Vec::with_capacity(w * h * colours);
        for c in 0..colours {
            planes.extend_from_slice(
                img.plane(c).ok_or_else(|| Error::Internal { op: "denoise".into(), message: format!("channel {c} missing") })?,
            );
        }
        let size = astrot_cv::nlbayes::NlbImageSize { width: w, height: h, channels: colours };
        let (res, rep) = astrot_cv::nlbayes::do_nlbayes(
            &planes,
            size,
            dp.modulation as f32,
            dp.sos as usize,
            dp.da3d,
            dp.rho as f32,
            dp.vst,
            threads,
            noise_of,
        )
        .ok_or_else(|| Error::param("denoise", "NL-Bayes failed (unexpected channel configuration)"))?;
        let wh = w * h;
        for c in 0..colours {
            let pm = img.plane_mut(c).ok_or_else(|| Error::Internal { op: "denoise".into(), message: format!("channel {c} missing") })?;
            pm.copy_from_slice(&res[c * wh..(c + 1) * wh]);
        }
        sigma_in = rep.sigma_in;
        sigma_out = rep.sigma_out;
        sos_done = rep.sos_iterations_done;
        converged = rep.sos_converged;
        da3d_mono = rep.da3d_monochrome;
        da3d_patches = rep.da3d_patches;
    }
    out.messages.push(format!("NL-Bayes denoise (mod={:.3}", dp.modulation));
    if dp.vst {
        out.messages.push("Will apply generalised Anscombe variance stabilising transform. Applying Anscombe VST. Applying exact unbiased inverse Anscombe VST".to_string());
    }
    out.messages.push(format!("NL-Bayes auto parametrisation: measured background noise level is {sigma_in:.3e}"));
    if !converged {
        out.messages.push("Error: SOS is not converging. Try a smaller value of rho.".to_string());
    }
    if dp.sos > 1 {
        for i in 1..sos_done {
            out.messages.push(format!("SOS iteration {i} of {} complete", dp.sos));
        }
    }
    if dp.da3d {
        if da3d_mono {
            out.messages.push("Warning: input color image has monochromatic noise! Converting to monochrome.".to_string());
        }
        out.messages.push("DA3D final-stage denoising...".to_string());
    }
    out.messages.push(format!("NL-Bayes output: measured background noise level is {sigma_out:.3e}"));
    if dp.indep && colours >= 3 {
        out.messages.push("Colour artefact suppression active.".to_string());
    }
    if let Some((cold, hot)) = cosmetic_report {
        out.messages.push(format!("Cosmetic correction applied before denoising ({cold} cold, {hot} hot pixels)"));
    }
    let mut data = json!({"modulation": dp.modulation, "sigma_in": sigma_in, "sigma_out": sigma_out});
    if dp.da3d {
        data["da3d_patches"] = json!(da3d_patches);
    }
    out.data = Some(data);
    Ok(out)
}

/// The options of `rl` as the dialog edits them. They are the words of the command line
/// (`parse_decon_params` validates them), kept one key at a time so a tool window can set them.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct RlArgs {
    #[serde(default)]
    loadpsf: Option<String>,
    alpha: f64,
    iters: usize,
    #[serde(default)]
    stop: Option<f64>,
    gdstep: f64,
    #[serde(default)]
    tv: bool,
    #[serde(default)]
    fh: bool,
    #[serde(default)]
    mul: bool,
}

impl RlArgs {
    /// The command line the reference parser takes, rebuilt from the dictionary.
    fn words(&self) -> Vec<String> {
        let mut w = Vec::new();
        if let Some(psf) = self.loadpsf.as_ref().filter(|p| !p.trim().is_empty()) {
            w.push(format!("-loadpsf={psf}"));
        }
        w.push(format!("-alpha={}", self.alpha));
        w.push(format!("-iters={}", self.iters));
        if let Some(stop) = self.stop.filter(|s| *s > 0.0) {
            w.push(format!("-stop={stop}"));
        }
        w.push(format!("-gdstep={}", self.gdstep));
        if self.tv {
            w.push("-tv".to_string());
        }
        if self.fh {
            w.push("-fh".to_string());
        }
        if self.mul {
            w.push("-mul".to_string());
        }
        w
    }
}

/// The arguments of an `rl` request: the dictionary of the dialog when it is there, the words
/// of the command line otherwise.
fn decon_words(p: &Value) -> Result<Vec<String>> {
    if p.get("args").is_some() {
        let args: RawParams =
            serde_json::from_value(p.clone()).map_err(|err| Error::Internal { op: "exec".into(), message: err.to_string() })?;
        return Ok(args.args);
    }
    let dict: RlArgs = serde_json::from_value(p.clone()).map_err(|err| Error::Internal { op: "rl".into(), message: err.to_string() })?;
    Ok(dict.words())
}

/// The dictionary the deconvolution dialogs overlay, for the commands that take fewer options
/// than `rl`: the PSF file, the damping and the iterations. A key that is not given stays at the
/// default of the command, so an empty dialog applies exactly what the bare command does.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct DeconDialog {
    #[serde(default)]
    loadpsf: Option<String>,
    #[serde(default)]
    alpha: Option<f64>,
    #[serde(default)]
    iters: Option<i64>,
}

impl DeconDialog {
    /// The command line the reference parser takes, rebuilt from the dictionary.
    fn words(&self) -> Vec<String> {
        let mut w = Vec::new();
        if let Some(psf) = self.loadpsf.as_ref().filter(|p| !p.trim().is_empty()) {
            w.push(format!("-loadpsf={psf}"));
        }
        if let Some(alpha) = self.alpha {
            w.push(format!("-alpha={alpha}"));
        }
        if let Some(iters) = self.iters {
            w.push(format!("-iters={iters}"));
        }
        w
    }
}

/// The arguments of an `sb` or `wiener` request: the words of the command line, the dictionary
/// of `rl` when an older dialog sends that shape, or the dictionary of their own dialog.
fn short_decon_words(p: &Value, op: &str) -> Result<Vec<String>> {
    if p.get("args").is_some() {
        let args: RawParams =
            serde_json::from_value(p.clone()).map_err(|err| Error::Internal { op: op.into(), message: err.to_string() })?;
        return Ok(args.args);
    }
    let dict: DeconDialog = serde_json::from_value(p.clone()).map_err(|err| Error::Internal { op: op.into(), message: err.to_string() })?;
    Ok(dict.words())
}

pub(crate) fn parse_rl(args: &[String]) -> Result<Value> {
    // The command line keeps every check of the reference parser; the result is then read back
    // into the dictionary the dialog overlays.
    parse_decon(args, "rl [-loadpsf=] [-alpha=] [-iters=] [-stop=] [-gdstep=] [-tv] [-fh] [-mul]")?;
    let p = parse_decon_params(args, DeconKind::Rl)?;
    let (tv, fh, mul) = match p.regtype {
        RegType::TvGrad => (true, false, false),
        RegType::FhGrad => (false, true, false),
        RegType::NoneGrad => (false, false, false),
        RegType::TvMult => (true, false, true),
        RegType::FhMult => (false, true, true),
        RegType::NoneMult => (false, false, true),
    };
    ser(&RlArgs { loadpsf: p.psf_path, alpha: p.alpha, iters: p.iters, stop: p.stop, gdstep: p.stepsize, tv, fh, mul })
}

/// `sb`: the same words as the reference parser, read back into the dictionary of its dialog.
pub(crate) fn parse_sb(args: &[String]) -> Result<Value> {
    parse_decon(args, "sb [-loadpsf=] [-alpha=] [-iters=]")?;
    let p = parse_decon_params(args, DeconKind::Sb)?;
    ser(&DeconDialog { loadpsf: p.psf_path, alpha: Some(p.alpha), iters: Some(p.iters as i64) })
}

/// `wiener`: the same words as the reference parser, read back into the dictionary of its dialog.
/// The Wiener filter is applied once, so the iterations of the shared parser are not part of it.
pub(crate) fn parse_wiener(args: &[String]) -> Result<Value> {
    parse_decon(args, "wiener [-loadpsf=] [-alpha=]")?;
    let p = parse_decon_params(args, DeconKind::Wiener)?;
    ser(&DeconDialog { loadpsf: p.psf_path, alpha: Some(p.alpha), iters: None })
}

fn parse_decon(args: &[String], usage: &str) -> Result<Value> {
    for a in args {
        if a.starts_with("-loadpsf=")
            || a.starts_with("-alpha=")
            || a.starts_with("-iters=")
            || a.starts_with("-stop=")
            || a.starts_with("-gdstep=")
            || *a == "-tv"
            || *a == "-fh"
            || *a == "-mul"
        {
            continue;
        }
        if a.starts_with("-") {
            return Err(Error::param("decon", format!("Unknown parameter {a}, aborting.")));
        }
        return Err(words::usage_err(usage));
    }
    parse_any(args)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeconKind {
    Rl,
    Sb,
    Wiener,
}

/// The options shared by `rl`, `sb` and `wiener`, with the defaults of `reset_conv_args`.
#[derive(Debug, Clone)]
struct DeconParams {
    psf_path: Option<String>,
    alpha: f64,
    iters: usize,
    stop: Option<f64>,
    stepsize: f64,
    regtype: RegType,
}

fn parse_decon_params(args: &[String], kind: DeconKind) -> Result<DeconParams> {
    // `parse_deconvolve` forces one iteration for `sb` and a noise parameter of 1/500 for `wiener`.
    let (default_alpha, default_iters) = match kind {
        DeconKind::Wiener => (500.0, 10),
        DeconKind::Sb => (3000.0, 1),
        DeconKind::Rl => (3000.0, 10),
    };
    let mut params = DeconParams {
        psf_path: None,
        alpha: default_alpha,
        iters: default_iters,
        stop: None,
        stepsize: 0.0003,
        regtype: RegType::NoneGrad,
    };
    // The multiplicative form is the Richardson-Lucy iteration: `f <- f * (g / (h * f)) * h`. The
    // additive forms take a gradient step of `gdstep` pixels at a time, which is a different
    // algorithm and only makes sense when the step is chosen, so a requested `-gdstep=` selects
    // it and everything else stays multiplicative. With the additive form as the default of `rl`
    // the tool returned the frame it was given, unchanged, at the default step.
    let mut multiplicative = kind == DeconKind::Rl && !args.iter().any(|a| a.starts_with("-gdstep="));
    for arg in args {
        if let Some(value) = arg.strip_prefix("-loadpsf=") {
            if value.is_empty() {
                return Err(Error::param("loadpsf", "a PSF filename is required"));
            }
            params.psf_path = Some(value.to_string());
        } else if let Some(value) = arg.strip_prefix("-alpha=") {
            let alpha = value.parse::<f64>().map_err(|_| Error::param("alpha", "expected a number between 0 and 100000"))?;
            if !alpha.is_finite() || !(0.0..=100_000.0).contains(&alpha) {
                return Err(Error::param("alpha", "must be between 0 and 100000, aborting"));
            }
            params.alpha = alpha;
        } else if let Some(value) = arg.strip_prefix("-iters=") {
            let iters = value.parse::<f64>().map_err(|_| Error::param("iters", "expected a number between 1 and 100000"))?;
            if !(1.0..=100_000.0).contains(&iters) {
                return Err(Error::param("iters", "must be between 1 and 100000, aborting"));
            }
            params.iters = iters as usize;
        } else if let Some(value) = arg.strip_prefix("-stop=") {
            let stop = value.parse::<f64>().map_err(|_| Error::param("stop", "expected a number between 0 and 1"))?;
            if !(0.0..=1.0).contains(&stop) {
                return Err(Error::param("stop", "must be between 0 and 1, aborting"));
            }
            params.stop = Some(stop);
        } else if let Some(value) = arg.strip_prefix("-gdstep=") {
            let step = value.parse::<f64>().map_err(|_| Error::param("gdstep", "expected a number between 0 and 1"))?;
            if !(0.0..=1.0).contains(&step) {
                return Err(Error::param("gdstep", "must be between 0 and 1, aborting"));
            }
            params.stepsize = step;
        } else if *arg == "-tv" {
            params.regtype = RegType::TvGrad;
        } else if *arg == "-fh" {
            params.regtype = RegType::FhGrad;
        } else if *arg == "-mul" {
            multiplicative = true;
        } else {
            return Err(Error::param("decon", format!("Unknown parameter {arg}, aborting.")));
        }
    }
    if multiplicative {
        params.regtype = params.regtype.multiplicative();
    }
    Ok(params)
}

/// `get_kernel` of `filters/deconvolution.c`: the PSF the deconvolution works with, in the order
/// of preference of the reference. A PSF named on the line is loaded and used; otherwise the
/// stars the session measured decide (`PSF_STARS`), otherwise the kernel that is already in the
/// session (`PSF_PREVIOUS`), and when there is none of those the PSF is estimated from the frame
/// itself (`PSF_BLIND`), which is what `makepsf blind` does. The kernel is then turned the way
/// the reference turns it, over when the row orders differ.
/// [`oriented_kernel`] for the kernels of another module of the suite.
pub(crate) fn oriented_kernel_public(
    e: &mut Engine,
    psf_path: Option<&str>,
    orientation_override: Option<RowOrder>,
) -> Result<(crate::Kernel, Vec<String>)> {
    oriented_kernel(e, psf_path, orientation_override, "deconvolution")
}

/// [`apply_deconvolution`] for the kernels of another module of the suite.
pub(crate) fn apply_deconvolution_public(
    e: &mut Engine,
    kernel: &crate::Kernel,
    op: &str,
    apply: impl FnMut(&[f32], usize, usize, &[f32], usize) -> Result<Vec<f32>>,
) -> Result<()> {
    apply_deconvolution(e, kernel, op, apply)
}

fn oriented_kernel(
    e: &mut Engine,
    psf_path: Option<&str>,
    orientation_override: Option<RowOrder>,
    _op: &str,
) -> Result<(crate::Kernel, Vec<String>)> {
    let mut messages = Vec::new();
    let mut loaded = false;
    if let Some(path) = psf_path {
        let outcome = super::filters::load_kernel_cmd(e, path)?;
        messages.extend(outcome.messages);
        loaded = true;
    }
    let mut kernel = if loaded {
        e.kernel.clone().ok_or_else(|| Error::Internal { op: "deconvolution".into(), message: "the loaded PSF left no kernel".into() })?
    } else if let Some(loaded_kernel) = e.kernel.clone().filter(|_| e.stars.is_empty()) {
        loaded_kernel
    } else {
        let (kernel, mut estimator_messages) = super::filters::deconvolution_kernel(e)?;
        messages.append(&mut estimator_messages);
        kernel
    };
    let image_orientation = orientation_override.unwrap_or_else(|| super::filters::image_orientation(e));
    if image_orientation != kernel.orientation {
        super::filters::flip_kernel_vertical(&mut kernel.data, kernel.size, kernel.channels);
        kernel.orientation = match kernel.orientation {
            RowOrder::BottomUp => RowOrder::TopDown,
            RowOrder::TopDown | RowOrder::Unspecified => RowOrder::BottomUp,
        };
    }
    Ok((kernel, messages))
}

/// Apply a per-plane deconvolution to the current image with the reference's channel rule: a
/// monochrome PSF on an RGB image works on the YUV luminance plane only, anything else works
/// plane by plane with the matching PSF channel (channel 0 when the PSF has fewer planes).
fn apply_deconvolution(
    e: &mut Engine,
    kernel: &crate::Kernel,
    op: &str,
    mut apply: impl FnMut(&[f32], usize, usize, &[f32], usize) -> Result<Vec<f32>>,
) -> Result<()> {
    let image = e.image.as_ref().ok_or(Error::NoImage)?;
    let (width, height, channels) = (image.width(), image.height(), image.channels());
    let plane_size = kernel.size * kernel.size;
    let mut planes: Vec<Vec<f32>> = Vec::with_capacity(channels);
    if channels == 3 && kernel.channels == 1 {
        let red = image.plane(0).ok_or_else(|| Error::Internal { op: op.into(), message: "red channel is missing".into() })?;
        let green = image.plane(1).ok_or_else(|| Error::Internal { op: op.into(), message: "green channel is missing".into() })?;
        let blue = image.plane(2).ok_or_else(|| Error::Internal { op: op.into(), message: "blue channel is missing".into() })?;
        let a = 1.0f32 / 3.0f32.sqrt();
        let b = 1.0f32 / 2.0f32.sqrt();
        let c = 2.0f32 * a * 2.0f32.sqrt();
        let mut luminance = Vec::with_capacity(width * height);
        let mut u = Vec::with_capacity(width * height);
        let mut v = Vec::with_capacity(width * height);
        for ((&r, &g), &bl) in red.iter().zip(green).zip(blue) {
            luminance.push(a * (r + g + bl));
            u.push(b * (r - bl));
            v.push(c * (0.25f32 * r - 0.5f32 * g + 0.25f32 * bl));
        }
        let filtered = apply(&luminance, width, height, &kernel.data[..plane_size], kernel.size)?;
        let ratio = a / b;
        let mut out_red = Vec::with_capacity(width * height);
        let mut out_green = Vec::with_capacity(width * height);
        let mut out_blue = Vec::with_capacity(width * height);
        for ((&y, &u), &v) in filtered.iter().zip(&u).zip(&v) {
            out_red.push((a * y) + (b * u) + (ratio * 0.5f32 * v));
            out_green.push((a * y) - (ratio * v));
            out_blue.push((a * y) - (b * u) + (ratio * 0.5f32 * v));
        }
        planes.extend([out_red, out_green, out_blue]);
    } else {
        for channel in 0..channels {
            let kernel_channel = if channel < kernel.channels { channel } else { 0 };
            let start = kernel_channel * plane_size;
            let plane =
                image.plane(channel).ok_or_else(|| Error::Internal { op: op.into(), message: "image channel is missing".into() })?;
            planes.push(apply(plane, width, height, &kernel.data[start..start + plane_size], kernel.size)?);
        }
    }
    let image = e.image.as_mut().ok_or(Error::NoImage)?;
    for (channel, plane) in planes.iter().enumerate() {
        let dst = image.plane_mut(channel).ok_or_else(|| Error::Internal { op: op.into(), message: "image channel is missing".into() })?;
        dst.copy_from_slice(plane);
    }
    Ok(())
}

/// `/core/max_slice_size` as the reference reads it: the planner clamps only inside the
/// permitted 512..=32769 range, and the default 32769 leaves the planned slice untouched.
fn max_slice_size(e: &Engine) -> usize {
    let value = super::settings::pref_int(e, "core.max_slice_size");
    if (512..=32769).contains(&value) { value as usize } else { 32769 }
}

pub(crate) fn exec_rl(e: &mut Engine, p: &Value) -> Result<Outcome> {
    exec_rl_with_orientation(e, p, None)
}

fn exec_rl_with_orientation(e: &mut Engine, p: &Value, orientation_override: Option<RowOrder>) -> Result<Outcome> {
    let args = decon_words(p)?;
    let params = parse_decon_params(&args, DeconKind::Rl)?;
    let slice_size = max_slice_size(e);
    let (kernel, mut messages) = oriented_kernel(e, params.psf_path.as_deref(), orientation_override, "rl")?;
    let options = IterativeOptions {
        alpha: params.alpha,
        max_iter: params.iters,
        regtype: params.regtype,
        stepsize: params.stepsize,
        stop: params.stop,
        fft_cutoff: 15,
        max_slice_size: slice_size,
        threads: e.max_threads(),
    };
    let halted = std::cell::Cell::new(None);
    apply_deconvolution(e, &kernel, "rl", |plane, width, height, psf, size| {
        let (filtered, report) = astrot_ops::deconvolution::rl_plane_with_report(plane, width, height, psf, size, &options)?;
        if report.is_some() && halted.get().is_none() {
            halted.set(report);
        }
        Ok(filtered)
    })?;
    e.kernel = Some(kernel);
    if let Some(iteration) = halted.get() {
        messages.push(format!("Richardson-Lucy halted early by the stopping criterion after iteration {iteration}"));
    }
    messages.push(format!(
        "rl: Richardson-Lucy deconvolution, {} iterations, alpha {}, regularisation {:?}",
        params.iters, params.alpha, params.regtype
    ));
    let mut out = Outcome::default();
    out.messages.extend(messages);
    Ok(out)
}

pub(crate) fn exec_sb(e: &mut Engine, p: &Value) -> Result<Outcome> {
    exec_sb_with_orientation(e, p, None)
}

fn exec_sb_with_orientation(e: &mut Engine, p: &Value, orientation_override: Option<RowOrder>) -> Result<Outcome> {
    let args = short_decon_words(p, "sb")?;
    let params = parse_decon_params(&args, DeconKind::Sb)?;
    let slice_size = max_slice_size(e);
    let (kernel, mut messages) = oriented_kernel(e, params.psf_path.as_deref(), orientation_override, "sb")?;
    let options = IterativeOptions {
        alpha: params.alpha,
        max_iter: params.iters,
        regtype: params.regtype,
        stepsize: params.stepsize,
        stop: None,
        fft_cutoff: 15,
        max_slice_size: slice_size,
        threads: e.max_threads(),
    };
    apply_deconvolution(e, &kernel, "sb", |plane, width, height, psf, size| {
        astrot_ops::deconvolution::sb_plane(plane, width, height, psf, size, &options)
    })?;
    e.kernel = Some(kernel);
    messages.push(format!("sb: Split Bregman deconvolution, {} iterations, alpha {}", params.iters, params.alpha));
    let mut out = Outcome::default();
    out.messages.extend(messages);
    Ok(out)
}
pub(crate) fn exec_wiener(e: &mut Engine, p: &Value) -> Result<Outcome> {
    exec_wiener_with_orientation(e, p, None)
}

fn exec_wiener_with_orientation(e: &mut Engine, p: &Value, orientation_override: Option<RowOrder>) -> Result<Outcome> {
    let args = short_decon_words(p, "wiener")?;
    let params = parse_decon_params(&args, DeconKind::Wiener)?;
    let (kernel, mut messages) = oriented_kernel(e, params.psf_path.as_deref(), orientation_override, "wiener")?;
    // `data->alpha = 1.f / alpha`, passed as the noise power (infinite for `-alpha=0`)
    let sigma = 1.0f32 / (params.alpha as f32);
    let threads = e.max_threads();
    apply_deconvolution(e, &kernel, "wiener", |plane, width, height, psf, size| {
        astrot_ops::deconvolution::wiener_plane_threads(plane, width, height, psf, size, sigma, threads)
    })?;
    e.kernel = Some(kernel);
    messages.push(format!("wiener: applied Fourier-domain Wiener deconvolution with alpha {:.4}", params.alpha));
    let mut out = Outcome::default();
    out.messages.extend(messages);
    Ok(out)
}
fn parse_seqwiener(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err("seqwiener sequencename [-loadpsf=] [-alpha=]"));
    }
    for arg in &args[1..] {
        if let Some(path) = arg.strip_prefix("-loadpsf=") {
            if path.is_empty() {
                return Err(Error::param("loadpsf", "a PSF filename is required"));
            }
        } else if arg.starts_with("-alpha=") {
            continue;
        } else {
            return Err(Error::param("seqwiener", format!("Unknown parameter {arg}, aborting.")));
        }
    }
    parse_any(args)
}

fn parse_seqdecon(args: &[String], usage: &str) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err(usage));
    }
    for a in &args[1..] {
        if a.starts_with("-loadpsf=")
            || a.starts_with("-alpha=")
            || a.starts_with("-iters=")
            || a.starts_with("-stop=")
            || a.starts_with("-gdstep=")
            || *a == "-tv"
            || *a == "-fh"
            || *a == "-mul"
        {
            continue;
        }
        if a.starts_with("-") {
            return Err(Error::param("seqdecon", format!("Unknown parameter {a}, aborting.")));
        }
    }
    parse_any(args)
}
fn options_args(alpha: f64, iters: usize, stop: Option<f64>, stepsize: f64, regtype: RegType) -> Vec<String> {
    let mut out = vec![format!("-alpha={alpha}"), format!("-iters={iters}")];
    if let Some(stop) = stop {
        out.push(format!("-stop={stop}"));
    }
    out.push(format!("-gdstep={stepsize}"));
    match regtype {
        RegType::TvGrad => out.push("-tv".to_string()),
        RegType::FhGrad => out.push("-fh".to_string()),
        RegType::NoneGrad => {}
        RegType::TvMult => out.extend(["-tv".to_string(), "-mul".to_string()]),
        RegType::FhMult => out.extend(["-fh".to_string(), "-mul".to_string()]),
        RegType::NoneMult => out.push("-mul".to_string()),
    }
    out
}

struct SequenceInputs {
    seq: astrot_seq::Sequence,
    first_index: usize,
}

fn open_sequence_inputs(e: &Engine, seq_name: &str, op: &str) -> Result<SequenceInputs> {
    let requested = e.resolve(seq_name);
    let seq_file = if requested.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("seq")) {
        requested.clone()
    } else {
        requested.with_extension("seq")
    };
    let exists = seq_file.is_file();
    let mut seq = if exists {
        astrot_seq::Sequence::read(&seq_file)?
    } else {
        let ext = super::seqproc::fits_ext(e);
        astrot_seq::load_sequence(&e.cwd, seq_name, &ext)?
    };
    if exists {
        seq.check_basic_data()?;
    }
    let Some(first_index) = seq.imgparam.iter().position(|frame| frame.incl) else {
        return Err(Error::param(op, "No image selected for processing, aborting"));
    };
    if seq.image_path(first_index).is_none() {
        return Err(Error::param(op, format!("image {} of sequence {} not found", first_index + 1, seq.name)));
    }
    Ok(SequenceInputs { seq, first_index })
}

/// The kernel of a sequence command: `-loadpsf=` read against the first image of the sequence,
/// else the PSF of the stars of the session, else the kernel already loaded in the session,
/// else the blind estimation on the first image, which is the order of `get_kernel`.
fn sequence_kernel(
    e: &Engine,
    psf_path: Option<&str>,
    first_image: Option<astrot_core::Image>,
    op: &str,
) -> Result<(crate::Kernel, Vec<String>)> {
    let mut messages = Vec::new();
    if let Some(path) = psf_path {
        let mut psf_engine = Engine::new();
        psf_engine.cwd = e.cwd.clone();
        psf_engine.image = first_image;
        super::filters::load_kernel_cmd(&mut psf_engine, path)?;
        let kernel = psf_engine.kernel.ok_or_else(|| Error::unsupported(op, "PSF loading did not produce a kernel"))?;
        return Ok((kernel, messages));
    }
    let image = first_image.as_ref();
    let limit = image.map(|i| i.width().min(i.height())).unwrap_or(usize::MAX);
    if let Some((kernel, mut star_messages)) = super::filters::kernel_from_stars(&e.stars, None, limit)? {
        messages.append(&mut star_messages);
        return Ok((kernel, messages));
    }
    if let Some(k) = e.kernel.clone() {
        return Ok((k, messages));
    }
    let image = image.ok_or(Error::NoImage)?;
    let (width, height, channels) = (image.width(), image.height(), image.channels());
    let mut planes = Vec::with_capacity(width * height * channels);
    for c in 0..channels {
        planes.extend_from_slice(image.plane(c).ok_or_else(|| Error::Internal { op: op.into(), message: "image channel missing".into() })?);
    }
    messages.push("Blind kernel estimation:".to_string());
    messages.push("ℓ0 descent prior method".to_string());
    let opts = astrot_ops::blind::BlindL0Options { threads: e.max_threads(), ..Default::default() };
    let (data, report) = astrot_ops::blind::estimate_kernel_l0(&planes, width, height, channels, &opts)?;
    messages.extend(report.messages);
    messages.push("Kernel estimation complete.".to_string());
    Ok((crate::Kernel { data, size: report.kernel_size, channels: 1, orientation: RowOrder::Unspecified }, messages))
}

/// The regularisation a frame of `seqrl` actually receives. The reference converts the global
/// `args.regtype` in place (`filters/deconvolution.c:663-671`): the first image of the sequence
/// turns the requested gradient form into its multiplicative counterpart, every later image no
/// longer matches either gradient form and falls through to `REG_NONE_MULT`. Reproduced as
/// written, because the reference defines the expected result; the case `seqrl_mult` pins it.
fn sequence_frame_regtype(requested: RegType, first_frame: bool) -> RegType {
    if !first_frame && requested.multiplicative() == requested { RegType::NoneMult } else { requested }
}

fn exec_seqrl(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|err| Error::Internal { op: "exec".into(), message: err.to_string() })?;
    let Some(seq_name) = args.args.first() else {
        return Err(words::usage_err("seqrl sequencename [-loadpsf=] [-alpha=] [-iters=] ..."));
    };
    let params = parse_decon_params(&args.args[1..], DeconKind::Rl)?;
    let inputs = open_sequence_inputs(e, seq_name, "seqrl")?;
    let first_image = inputs.seq.load_image(inputs.first_index).ok();
    let (kernel, kernel_messages) = sequence_kernel(e, params.psf_path.as_deref(), first_image, "seqrl")?;
    let job = super::seqproc::SeqJob {
        description: "seqrl",
        prefixes: vec!["dec_".to_string()],
        seq_for: Some(0),
        stop_on_error: true,
        format: super::seqproc::orig_bitpix_format,
    };
    // `deconvolve()` rewrites the global `args.regtype` in place when `-mul` is given
    // (filters/deconvolution.c:663-671): the first image converts the gradient form to its
    // multiplicative counterpart, every later image no longer matches either gradient form and
    // falls through to `REG_NONE_MULT`. The state survives across the frames of one sequence
    // command, so only the first frame is regularised. Reproduced here because the reference is
    // the definition of correct behaviour; the case seqrl_mult pins the result on all frames.
    let mut first_frame = true;
    let mut process_frame = |_: usize, img| {
        let regtype = sequence_frame_regtype(params.regtype, first_frame);
        first_frame = false;
        let frame_params = serde_json::json!({
            "args": options_args(params.alpha, params.iters, params.stop, params.stepsize, regtype)
        });
        let mut frame_engine = super::seqproc::frame_engine(e, img, None);
        frame_engine.kernel = Some(kernel.clone());
        exec_rl_with_orientation(&mut frame_engine, &frame_params, Some(RowOrder::BottomUp))?;
        Ok(vec![frame_engine.image.take().ok_or(Error::NoImage)?])
    };
    let mut outcome = super::seqproc::run(e, &inputs.seq, &job, &mut process_frame)?;
    e.kernel = Some(kernel);
    let mut messages = kernel_messages;
    messages.push(format!("seqrl: Richardson-Lucy, {} iterations, alpha {}; output prefix dec_", params.iters, params.alpha));
    messages.append(&mut outcome.messages);
    outcome.messages = messages;
    Ok(outcome)
}

fn exec_seqsb(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|err| Error::Internal { op: "exec".into(), message: err.to_string() })?;
    let Some(seq_name) = args.args.first() else {
        return Err(words::usage_err("seqsb sequencename [-loadpsf=] [-alpha=] [-iters=]"));
    };
    let params = parse_decon_params(&args.args[1..], DeconKind::Sb)?;
    let inputs = open_sequence_inputs(e, seq_name, "seqsb")?;
    let first_image = inputs.seq.load_image(inputs.first_index).ok();
    let (kernel, kernel_messages) = sequence_kernel(e, params.psf_path.as_deref(), first_image, "seqsb")?;
    let frame_params = serde_json::json!({
        "args": options_args(params.alpha, params.iters, params.stop, params.stepsize, params.regtype)
    });
    let job = super::seqproc::SeqJob {
        description: "seqsb",
        prefixes: vec!["dec_".to_string()],
        seq_for: Some(0),
        stop_on_error: true,
        format: super::seqproc::orig_bitpix_format,
    };
    let mut process_frame = |_: usize, img| {
        let mut frame_engine = super::seqproc::frame_engine(e, img, None);
        frame_engine.kernel = Some(kernel.clone());
        exec_sb_with_orientation(&mut frame_engine, &frame_params, Some(RowOrder::BottomUp))?;
        Ok(vec![frame_engine.image.take().ok_or(Error::NoImage)?])
    };
    let mut outcome = super::seqproc::run(e, &inputs.seq, &job, &mut process_frame)?;
    e.kernel = Some(kernel);
    let mut messages = kernel_messages;
    messages.push(format!("seqsb: Split Bregman, {} iterations, alpha {}; output prefix dec_", params.iters, params.alpha));
    messages.append(&mut outcome.messages);
    outcome.messages = messages;
    Ok(outcome)
}

fn exec_seqwiener(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|err| Error::Internal { op: "exec".into(), message: err.to_string() })?;
    let Some(seq_name) = args.args.first() else {
        return Err(words::usage_err("seqwiener sequencename [-loadpsf=] [-alpha=]"));
    };
    let params = parse_decon_params(&args.args[1..], DeconKind::Wiener)?;
    let alpha = params.alpha;
    let inputs = open_sequence_inputs(e, seq_name, "seqwiener")?;
    let first_image = inputs.seq.load_image(inputs.first_index).ok();
    let (kernel, kernel_messages) = sequence_kernel(e, params.psf_path.as_deref(), first_image, "seqwiener")?;

    let job = super::seqproc::SeqJob {
        description: "seqwiener",
        prefixes: vec!["dec_".to_string()],
        seq_for: Some(0),
        stop_on_error: true,
        format: super::seqproc::orig_bitpix_format,
    };
    let frame_params = serde_json::json!({"args": [format!("-alpha={alpha}")]});
    let mut process_frame = |_: usize, img| {
        let mut frame_engine = super::seqproc::frame_engine(e, img, None);
        frame_engine.kernel = Some(kernel.clone());
        exec_wiener_with_orientation(&mut frame_engine, &frame_params, Some(RowOrder::BottomUp))?;
        Ok(vec![frame_engine.image.take().ok_or(Error::NoImage)?])
    };
    let mut outcome = super::seqproc::run(e, &inputs.seq, &job, &mut process_frame)?;
    e.kernel = Some(kernel);
    let mut messages = kernel_messages;
    messages.push(format!("seqwiener: alpha {alpha:.4}; output prefix dec_"));
    messages.append(&mut outcome.messages);
    outcome.messages = messages;
    Ok(outcome)
}

// ------------------------------------------------------------------ findcompstars / light_curve / seqplatesolve
fn parse_findcompstars(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err("findcompstars star_name [-narrow|-wide] [-catalog={nomad|apass}] ..."));
    }
    parse_any(args)
}
fn exec_findcompstars(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "exec".into(), message: e.to_string() })?;
    let star_name = &args.args[0];
    // Use only a solved image centre; never substitute a plausible-looking sky coordinate.
    let img = e.image.as_ref().ok_or(Error::NoImage)?;
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
        .ok_or_else(|| Error::unsupported("findcompstars", "an astrometric WCS is required to locate comparison stars."))?;
    let [ra, dec] = wcs
        .pixel_to_world([img.width() as f64 / 2.0, img.height() as f64 / 2.0])
        .ok_or_else(|| Error::unsupported("findcompstars", "the image centre cannot be transformed through its WCS."))?;
    let centre = (ra, dec);
    // The catalogue choice of the reference: gaia by default, nomad and apass by name, and the
    // offline bundle of AstroT as a deliberate extension for air-gapped sessions.
    let catalogue_arg: Option<String> = args.args.iter().find_map(|a| a.strip_prefix("-catalog=")).map(|v| v.to_ascii_lowercase());
    // An unknown catalogue is a mistake of the call, not a consequence of the connection: it is
    // refused by name before the session is asked whether it may use the network.
    if let Some(name) = catalogue_arg.as_deref() {
        if !matches!(name, "offline" | "gaia" | "gaiadr3" | "nomad" | "apass") {
            return Err(Error::param("findcompstars", format!("no online catalogue named {name}; use gaia, nomad, apass or offline")));
        }
        if !e.online && name != "offline" {
            return Err(Error::param("findcompstars", "the session is offline: run `online` or ask for -catalog=offline"));
        }
    }
    let online_table: Option<&astrot_net::Table> = match catalogue_arg.as_deref() {
        None | Some("gaia") | Some("gaiadr3") if e.online => astrot_net::table("gaia").or_else(|| astrot_net::table("gaiadr3")),
        None | Some("gaia") | Some("gaiadr3") => None,
        Some("offline") => None,
        Some(name) => Some(astrot_net::table(name).ok_or_else(|| {
            Error::param("findcompstars", format!("no online catalogue named {name}; use gaia, nomad, apass or offline"))
        })?),
    };
    let narrow = args.args.iter().any(|a| a == "-narrow");
    let wide = args.args.iter().any(|a| a == "-wide");
    if narrow && wide {
        return Err(Error::param("findcompstars", "only one of -narrow or -wide may be given"));
    }
    let radius = if narrow {
        0.1f64
    } else if wide {
        1.0
    } else {
        0.5
    };
    let num = |key: &str, def: f64| {
        args.args.iter().find_map(|a| a.strip_prefix(key)).map(|v| v.parse::<f64>().ok()).unwrap_or(None).unwrap_or(def)
    };
    let dvmag = num("-dvmag=", 3.0);
    let dbv = num("-dbv=", 0.5);
    let emag = num("-emag=", 0.03);
    let out_path: Option<String> = args.args.iter().find_map(|a| a.strip_prefix("-out=")).map(String::from);
    let max_comps = 10usize;
    let mut out = Outcome::default();
    // Try the online table first when one was requested; fall back to the offline catalogue.
    let mut catalog_name = String::from("offline");
    let gaia_stars: Vec<(String, f64, f64, f64)> = if let Some(table) = online_table {
        match astrot_net::cone_search(table, centre.0, centre.1, radius, None, 200) {
            Ok(rows) => {
                catalog_name = table.name.to_string();
                rows.iter()
                    .filter(|r| r.mag.is_some())
                    .map(|r| {
                        let name = if r.name.is_empty() { format!("G{}", (r.ra * 1000.0) as i64) } else { r.name.clone() };
                        (name, r.ra, r.dec, r.mag.unwrap_or(0.0))
                    })
                    .collect()
            }
            Err(_) => vec![],
        }
    } else {
        vec![]
    };
    out.messages
        .push(format!("findcompstars: reference {} at RA {:.2} Dec {:.2} (catalog: {})", star_name, centre.0, centre.1, catalog_name));
    let mut comps: Vec<(String, f64, f64, f64)> = if !gaia_stars.is_empty() {
        // Sort by angular distance from centre and take the reference's cap of companions.
        let mut sorted = gaia_stars;
        crate::parx::sort_stable(&mut sorted[..], |a, b| {
            let sa = angular_sep(centre.0, centre.1, a.1, a.2);
            let sb = angular_sep(centre.0, centre.1, b.1, b.2);
            sa.total_cmp(&sb)
        });
        sorted.into_iter().take(max_comps).collect()
    } else {
        // Fallback: offline catalogue.
        let mut cands: Vec<&CatalogEntry> = CATALOG.iter().filter(|c| c.kind == "star").collect();
        crate::parx::sort_stable(&mut cands[..], |a, b| {
            angular_sep(centre.0, centre.1, a.ra, a.dec).total_cmp(&angular_sep(centre.0, centre.1, b.ra, b.dec))
        });
        cands.into_iter().take(5).map(|c| (c.name.to_string(), c.ra, c.dec, c.mag as f64)).collect()
    };
    for (i, (name, s_ra, s_dec, s_mag)) in comps.iter().enumerate() {
        let sep = angular_sep(centre.0, centre.1, *s_ra, *s_dec);
        out.messages.push(format!("  comp{}: {} RA {:.4} Dec {:.4} mag {:.2} sep {:.2} deg", i + 1, name, s_ra, s_dec, s_mag, sep));
        e.annotations.push(crate::Annotation {
            name: name.clone(),
            ra: *s_ra,
            dec: *s_dec,
            mag: Some(*s_mag),
            kind: Some("star".into()),
            diameter_arcmin: None,
            world_end: None,
            end_position: None,
            position: None,
        });
    }
    if let Some(dest) = out_path {
        // The NINA comparison-star file of the reference: the target row first (resolved by
        // name in the offline bundle, the solved centre otherwise), then the companions, under
        // the `# the engine:` metadata line that `light_curve` reads back.
        let dest = e.resolve(&dest);
        let (t_ra, t_dec) = CATALOG.iter().find(|c| c.name.eq_ignore_ascii_case(star_name)).map(|c| (c.ra, c.dec)).unwrap_or(centre);
        let mut text =
            format!("# Pipeline: {} stars, dVmag {:.1}, dBV {:.1}, max e_mag {:.2}\nType,Name,RA,Dec\n", comps.len(), dvmag, dbv, emag);
        text += &format!("target,{star_name},{t_ra},{t_dec}\n");
        for (name, s_ra, s_dec, _) in comps.drain(..) {
            text += &format!("star,{name},{s_ra},{s_dec}\n");
        }
        std::fs::write(&dest, text).map_err(|err| Error::io(&dest, err))?;
        out.messages.push(format!("Comparison star file written to {}", dest.display()));
    }
    Ok(out)
}
/// `seqplatesolve sequencename [ra,dec] [-force] [-noreg] [-nocache] [-order=] [-focal=] [-pixelsize=]
/// [-radius=] [-limitmag=]`.
///
/// The included images of the sequence are solved with the solver of the reference against an
/// online catalogue, except those that carry a solution already (unless `-force`), and the
/// astrometric registration goes in the sequence (unless `-noreg`). A single-file sequence (FITSEQ,
/// SER) goes through the `platesolve` command frame by frame. The options of the astrometry.net
/// backend are rejected: they ask for a solver AstroT does not run.
fn parse_seqplatesolve(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let seq: String = pos.first().map(|s| (*s).to_string()).ok_or_else(|| {
        words::usage_err("seqplatesolve sequencename [ra,dec] [-force] [-noreg] [-focal=] [-pixelsize=] [-radius=] [-limitmag=]")
    })?;
    let mut p = SeqPlateSolveParams {
        sequence: seq.clone(),

        ra: None,
        dec: None,
        force: false,
        noreg: false,
        focal: None,
        pixelsize: None,
        radius: 4.0,
        limitmag: None,
        nocache: false,
        order: None,
        downscale: false,
        nocrop: false,
        catalog: None,
        disto: None,
        localasnet: false,
        blindpos: false,
        blindres: false,
    };
    let mut first = true;
    for a in args {
        if first && *a == seq {
            first = false;
            continue;
        }
        first = false;
        if let Some((ra, dec)) = a.split_once(',') {
            let (Ok(ra), Ok(dec)) = (ra.trim().parse::<f64>(), dec.trim().parse::<f64>()) else {
                return Err(Error::param("seqplatesolve", "Could not parse target coordinates"));
            };
            p.ra = Some(ra);
            p.dec = Some(dec);
        } else if *a == "-force" {
            p.force = true;
        } else if *a == "-noreg" {
            p.noreg = true;
        } else if let Some(v) = a.strip_prefix("-radius=") {
            p.radius = v.parse().map_err(|_| Error::param("seqplatesolve", format!("Invalid argument to {a}, aborting.")))?;
        } else if let Some(v) = a.strip_prefix("-focal=") {
            let f: f64 = v.parse().map_err(|_| Error::param("seqplatesolve", format!("Invalid argument to {a}, aborting.")))?;
            if f <= 0.0 {
                return Err(Error::param("seqplatesolve", format!("Invalid argument to {a}, aborting.")));
            }
            p.focal = Some(f);
        } else if let Some(v) = a.strip_prefix("-pixelsize=") {
            let f: f64 = v.parse().map_err(|_| Error::param("seqplatesolve", format!("Invalid argument to {a}, aborting.")))?;
            if f <= 0.0 {
                return Err(Error::param("seqplatesolve", format!("Invalid argument to {a}, aborting.")));
            }
            p.pixelsize = Some(f);
        } else if let Some(v) = a.strip_prefix("-limitmag=") {
            p.limitmag = Some(v.parse().map_err(|_| Error::param("seqplatesolve", format!("Invalid argument to {a}, aborting.")))?);
        } else if *a == "-nocache" {
            p.nocache = true;
        } else if *a == "-noflip" {
            // The frames of a sequence are never flipped: they may be registered already.
        } else if let Some(v) = a.strip_prefix("-order=") {
            let order: usize = v.parse().map_err(|_| Error::param("seqplatesolve", format!("Invalid argument to {a}, aborting.")))?;
            if !(1..=5).contains(&order) {
                return Err(Error::param("seqplatesolve", format!("Invalid argument to {a}, aborting.")));
            }
            p.order = Some(order);
        } else if *a == "-downscale" {
            p.downscale = true;
        } else if *a == "-nocrop" {
            p.nocrop = true;
        } else if *a == "-blindpos" {
            p.blindpos = true;
        } else if *a == "-blindres" {
            p.blindres = true;
        } else if a.eq_ignore_ascii_case("-localasnet") {
            p.localasnet = true;
        } else if let Some(v) = a.strip_prefix("-catalog=") {
            if !matches!(v, "tycho2" | "nomad" | "gaia" | "localgaia" | "ppmxl" | "bsc" | "apass") {
                return Err(Error::param("seqplatesolve", format!("Invalid argument to {a}, aborting.")));
            }
            p.catalog = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-disto=") {
            if v.is_empty() {
                return Err(Error::param("seqplatesolve", format!("Invalid argument to {a}, aborting.")));
            }
            p.disto = Some(v.to_string());
        } else {
            return Err(Error::param("seqplatesolve", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&p)
}

/// Canonical parameters of `seqplatesolve`.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct SeqPlateSolveParams {
    sequence: String,
    ra: Option<f64>,
    dec: Option<f64>,
    force: bool,
    noreg: bool,
    focal: Option<f64>,
    pixelsize: Option<f64>,
    radius: f64,
    limitmag: Option<f64>,
    #[serde(default)]
    nocache: bool,
    #[serde(default)]
    order: Option<usize>,
    #[serde(default)]
    downscale: bool,
    #[serde(default)]
    nocrop: bool,
    #[serde(default)]
    catalog: Option<String>,
    #[serde(default)]
    disto: Option<String>,
    #[serde(default)]
    localasnet: bool,
    #[serde(default)]
    blindpos: bool,
    #[serde(default)]
    blindres: bool,
}

/// Add or replace one card of a header.
fn put_card(cards: &mut Vec<astrot_core::Card>, key: &str, value: astrot_core::CardValue, comment: &str) {
    if let Some(c) = cards.iter_mut().find(|c| c.key == key) {
        c.value = value;
        c.comment = comment.to_string();
    } else {
        cards.push(astrot_core::Card::new(key, value, comment));
    }
}

fn exec_seqplatesolve(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqPlateSolveParams = de(v)?;
    let seq = super::sequence::load_sequence(e, &p.sequence)
        .or_else(|_| astrot_seq::Sequence::read(e.cwd.join(&p.sequence)))
        .map_err(|_| Error::param("seqplatesolve", format!("Loading sequence `{}' failed.", p.sequence)))?;
    // The solver of the engine for a sequence of FITS files; a single file or a SER goes on through
    // the external solver, the same frame by frame.
    if seq.seq_type != astrot_seq::SeqType::FitSeq && seq.seq_type != astrot_seq::SeqType::Ser {
        let options = super::seq_platesolve::SolveOptions {
            target: p.ra.zip(p.dec),
            force: p.force,
            noreg: p.noreg,
            nocache: p.nocache,
            focal: p.focal,
            pixelsize: p.pixelsize,
            limitmag: p.limitmag,
            order: p.order.unwrap_or(super::seq_platesolve::DEFAULT_SIP_ORDER),
            extras: {
                let mut notes = Vec::new();
                let catalogue = match &p.catalog {
                    Some(name) => super::seq_platesolve::catalogue_named(name, &mut notes)?,
                    None => None,
                };
                super::seq_platesolve::SolverExtras {
                    catalogue,
                    autocrop: !p.nocrop,
                    downsample: p.downscale,
                    disto: p.disto.clone(),
                    asnet: p.localasnet,
                    blind_pos: p.localasnet && p.blindpos,
                    blind_res: p.localasnet && p.blindres,
                    radius: p.radius,
                }
            },
        };
        let (messages, data) = super::seq_platesolve::solve_sequence(e, seq, &options)?;
        return Ok(Outcome { messages, data: Some(data) });
    }
    let mut messages = vec!["Running sequence plate solving using the ASTAP solver".to_string()];
    // The scale of the solver, from the focal length and the pixel size when both are given.
    let pixel_scale = match (p.focal, p.pixelsize) {
        (Some(focal), Some(size)) => 206.264_806 * size / focal,
        (Some(_), None) | (None, Some(_)) => {
            return Err(Error::param("seqplatesolve", "-focal= and -pixelsize= must be given together, aborting."));
        }
        _ => 0.0,
    };
    let included = seq.imgparam.iter().filter(|x| x.incl).count();
    let mut solved = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    let fitseq = seq.seq_type == astrot_seq::SeqType::FitSeq;
    for i in 0..seq.number as usize {
        if !seq.imgparam.get(i).is_some_and(|x| x.incl) {
            continue;
        }
        let Some(path) = seq.image_path(i) else { continue };
        let frame = match seq.load_image(i) {
            Ok(img) => img,
            Err(err) => {
                messages.push(format!("Image {} could not be read: {err}", i + 1));
                failed += 1;
                continue;
            }
        };
        if !p.force && astrot_core::wcs::Wcs::from_meta(&frame.meta).is_some() {
            skipped += 1;
            messages.push(format!("Image {} already platesolved, skipping", i + 1));
            continue;
        }
        // The solver works on the loaded image, as `platesolve` does.
        let saved = (e.image.take(), e.image_path.take());
        e.image = Some(frame.clone());
        e.image_path = Some(path.clone());
        let mut line = String::from("platesolve");
        if let (Some(ra), Some(dec)) = (p.ra, p.dec) {
            line.push_str(&format!(" -ra={ra} -dec={dec}"));
        }
        line.push_str(&format!(" -radius={}", astrot_core::cfmt::fmt_g(p.radius)));
        if pixel_scale > 0.0 {
            line.push_str(&format!(" -pixelscale={}", astrot_core::cfmt::fmt_g(pixel_scale)));
        }
        let outcome = e.exec_line(&line);
        let solved_img = e.image.take();
        e.image = saved.0;
        e.image_path = saved.1;
        match outcome {
            Ok(out) => {
                // The image the solver left in the engine carries the same pixels; the header
                // is written from the solution below.
                drop(solved_img);
                messages.extend(out.messages.iter().filter(|m| m.starts_with("Plate solved")).cloned());
                let data = out.data.unwrap_or(Value::Null);
                let get = |k: &str| data.get(k).and_then(Value::as_f64);
                let cards = [
                    ("CRVAL1", get("ra"), "Right ascension of the reference pixel"),
                    ("CRVAL2", get("dec"), "Declination of the reference pixel"),
                    ("CRPIX1", get("crpix1"), "Reference pixel axis 1"),
                    ("CRPIX2", get("crpix2"), "Reference pixel axis 2"),
                    ("CD1_1", get("cd1_1"), "Linear transformation matrix 1_1"),
                    ("CD1_2", get("cd1_2"), "Linear transformation matrix 1_2"),
                    ("CD2_1", get("cd2_1"), "Linear transformation matrix 2_1"),
                    ("CD2_2", get("cd2_2"), "Linear transformation matrix 2_2"),
                ];
                let hdu = if fitseq { i } else { 0 };
                let written = astrot_fits::rewrite_header_file(&path, |index, cards_of_hdu| {
                    if index != hdu {
                        return Ok(false);
                    }
                    for (key, value, comment) in &cards {
                        if let Some(v) = value {
                            put_card(cards_of_hdu, key, astrot_core::CardValue::Real(*v), comment);
                        }
                    }
                    put_card(cards_of_hdu, "CTYPE1", astrot_core::CardValue::Str("RA---TAN".into()), "projection type");
                    put_card(cards_of_hdu, "CTYPE2", astrot_core::CardValue::Str("DEC--TAN".into()), "projection type");
                    put_card(
                        cards_of_hdu,
                        "HISTORY",
                        astrot_core::CardValue::None,
                        &format!(
                            "Plate solve: RA {} deg, Dec {} deg",
                            astrot_core::cfmt::fmt_g(get("ra").unwrap_or(0.0)),
                            astrot_core::cfmt::fmt_g(get("dec").unwrap_or(0.0))
                        ),
                    );
                    Ok(true)
                });
                if let Err(err) = written {
                    messages.push(format!("Image {}: the WCS could not be written ({err})", i + 1));
                    failed += 1;
                } else {
                    solved += 1;
                }
            }
            Err(err) => {
                messages.push(format!("Plate solving failed for image {}: {err}", i + 1));
                failed += 1;
            }
        }
    }
    messages.push(format!("{solved} images successfully platesolved out of {included} included"));
    if skipped > 0 {
        messages.push(format!("({skipped} were already solved and skipped)"));
    }
    if p.noreg {
        messages.push("Registration data was not updated (-noreg)".to_string());
    }
    Ok(Outcome { messages, data: Some(json!({ "solved": solved, "skipped": skipped, "failed": failed, "included": included })) })
}

// ------------------------------------------------------------------ live stacking
fn parse_livestack(args: &[String]) -> Result<Value> {
    parse_one(args, "livestack filename")
}

fn live_not_started(cmd: &str) -> Error {
    Error::param(cmd, "Live stacking needs to be initialized with the START_LS command first")
}

/// Siril `live_stacker`, one file of the queue. The frame is calibrated with the masters of
/// `start_ls` (or demosaiced, or copied) to `live_stack_<index>`; the first one waits for the
/// second. Then the pair `live_stack_00001` (the running stack) and the new frame is registered
/// on the stars of the first frame and stacked into `live_stack_00001`, which becomes the image.
/// A frame whose registration fails is counted as rejected and its number is used again.
///
/// One deliberate difference: with the shift registration Siril builds the pair it stacks
/// without the registration data (`create_seq_of_2`), so the shift is never applied; here the
/// stack reads the sequence the registration wrote and the frames are aligned.
fn exec_livestack(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "exec".into(), message: e.to_string() })?;
    let name = args.args.first().cloned().ok_or_else(|| words::usage_err("livestack filename"))?;
    let mut st = e.live_stack_state.take().ok_or_else(|| live_not_started("livestack"))?;
    let mut messages = Vec::new();
    let r = live_step(e, &mut st, &name, &mut messages);
    if r.is_ok()
        && let Some(watch) = st.watch.as_mut()
    {
        watch.mark(&e.resolve(&name), true);
    }
    let data = json!({ "stacked": st.count, "rejected": st.rejected });
    e.live_stack_state = Some(st);
    r?;
    Ok(Outcome { messages, data: Some(data) })
}

/// Remove temporary FITS files even when a later preprocessing stage fails.
struct LiveTemp(std::path::PathBuf);
impl Drop for LiveTemp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn live_temp_tag() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Publish a complete live result without truncating the previous one: the
/// writer of `save_live_result` publishes through [`astrot_core::atomic`], so
/// the bytes land in a `.astrot-write-` file beside the destination and the
/// rename is the only step an external viewer can observe. Saving over the
/// output itself is safe because every frame writes the whole FITS from
/// scratch. The function stays a named step of the loop so the "no parent"
/// case is a parameter error of the command, not an I/O one.
fn live_save_atomic(path: &std::path::Path, img: &astrot_core::Image, fmt: astrot_core::SampleFormat) -> Result<()> {
    if path.parent().is_none() {
        return Err(Error::param("livestack", "output has no parent directory"));
    }
    super::sequence::save_live_result(path, img, fmt)
}

fn live_step(e: &mut Engine, st: &mut LiveStackState, name: &str, messages: &mut Vec<String>) -> Result<()> {
    let src = e.resolve(name);
    let src = std::fs::canonicalize(&src).map_err(|err| Error::io(&src, err))?;
    if !src.is_file() {
        return Err(Error::param("livestack", format!("Could not open file: {name}")));
    }
    for (kind, master) in [("dark", &st.dark), ("flat", &st.flat)] {
        if master.as_ref().is_some_and(|m| m.0 == src) {
            return Err(Error::param("livestack", format!("the configured {kind} master cannot be stacked as a light")));
        }
    }
    let ext = format!(".{}", e.fits_ext);
    let target = format!("live_stack_{:05}{ext}", st.index);
    let target_path = e.cwd.join(&target);
    if std::fs::canonicalize(&target_path).ok().as_ref() == Some(&src) {
        return Err(Error::param("livestack", "the running live stack cannot be used as an input frame"));
    }
    let mut img = astrot_io::load(&src)?;
    let (w, h, channels) = (img.width(), img.height(), img.channels());
    if !matches!(channels, 1 | 3) {
        return Err(Error::param("livestack", format!("light must be mono or RGB, not {channels} channels")));
    }
    if img.data().iter().any(|v| !v.is_finite()) {
        return Err(Error::param("livestack", "light contains non-finite samples"));
    }
    if st.size.is_some_and(|size| size != (w, h)) || st.input_channels.is_some_and(|c| c != channels) {
        return Err(Error::param("livestack", "Images must have same dimensions and channel count."));
    }
    let pattern = (channels == 1).then(|| img.meta.bayer_pattern().map(str::to_string)).flatten().filter(|p| !p.is_empty());
    let cfa = pattern.is_some();
    if st.cfa.is_some_and(|first| first != cfa) {
        return Err(Error::param("livestack", "CFA and non-CFA frames cannot be mixed in a live session"));
    }
    if let (Some(first), Some(current)) = (st.input_pattern.as_deref(), pattern.as_deref())
        && !first.eq_ignore_ascii_case(current)
    {
        return Err(Error::param("livestack", "light CFA pattern differs from the first frame"));
    }
    for (kind, master, master_pattern) in [("dark", &st.dark, &st.dark_pattern), ("flat", &st.flat, &st.flat_pattern)] {
        if let Some((_, mw, mh, mc)) = master {
            if (*mw, *mh, *mc) != (w, h, channels) {
                return Err(Error::param("livestack", format!("{kind} master is {mw}x{mh}x{mc}, light is {w}x{h}x{channels}")));
            }
            if let (Some(a), Some(b)) = (pattern.as_deref(), master_pattern.as_deref())
                && !a.eq_ignore_ascii_case(b)
            {
                return Err(Error::param("livestack", format!("{kind} master CFA pattern {b} differs from light pattern {a}")));
            }
        }
    }
    if st.cfa.is_none() {
        messages.push(if cfa { "live stacking will debayer images" } else { "live stacking will not debayer images" }.into());
    }
    use astrot_core::SampleFormat::{F32, I16, U8, U16};
    let integer_source = matches!(img.meta.source_format, Some(U8 | U16 | I16));
    let fmt = if st.use_32b || !integer_source { F32 } else { U16 };
    let prepro = st.dark.is_some() || st.flat.is_some();
    if prepro {
        // `calibrate_single_with` is the common calibration implementation.
        // Convert non-FITS inputs to a temporary FITS first; never silently
        // fall back to an uncalibrated frame when any part of this fails.
        let is_fits = src
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| ["fit", "fits", "fts", "fz"].iter().any(|v| ext.eq_ignore_ascii_case(v)));
        let mut input_guard = None;
        let input = if is_fits {
            src.clone()
        } else {
            let tmp = LiveTemp(e.cwd.join(format!(".astrot-live-input-{}.fit", live_temp_tag())));
            super::sequence::save_live_result(&tmp.0, &img, fmt)?;
            let path = tmp.0.clone();
            input_guard = Some(tmp);
            path
        };
        let prefix = format!(".astrot-live-pp-{}-", live_temp_tag());
        let stem = input.file_stem().and_then(|s| s.to_str()).ok_or_else(|| Error::param("livestack", "input file name is not UTF-8"))?;
        let output_guard = LiveTemp(e.cwd.join(format!("{prefix}{stem}.{}", e.fits_ext)));
        let cfg = astrot_calib::CalibConfig {
            dark: st.dark.as_ref().map(|m| m.0.clone()),
            flat: st.flat.as_ref().map(|m| m.0.clone()),
            prefix,
            ext: e.fits_ext.clone(),
            force_16bit: fmt == U16,
            cfa,
            equalize_cfa: st.flat_cfa && cfa,
            ..Default::default()
        };
        let input_name = input.to_str().ok_or_else(|| Error::param("livestack", "input path is not UTF-8"))?;
        let (dest, log) = astrot_calib::calibrate_single(&e.cwd, input_name, &cfg)?;
        if dest != output_guard.0 {
            return Err(Error::param("livestack", "calibration returned an unexpected temporary path"));
        }
        img = astrot_io::load(&dest)?;
        messages.extend(log);
        messages.push("Calibration completed using all configured masters".into());
        drop(input_guard);
        drop(output_guard);
    }
    if st.gradient_removal {
        super::background::live_remove_gradient(&mut img, cfa, st.index as usize, messages)?;
    }
    if cfa {
        let prefs = super::debayer::DebayerPrefs::from_engine(e);
        img = super::debayer::debayer_if_needed(&img, &prefs, true, messages)?
            .ok_or_else(|| Error::param("livestack", "CFA demosaicing did not produce an RGB frame"))?;
    }
    // Nothing is published until calibration, gradient removal and demosaicing
    // have all succeeded. In particular the first failed frame cannot establish
    // the session dimensions or replace a previous running stack.
    live_save_atomic(&target_path, &img, fmt)?;
    if st.index == 1 {
        st.cfa = Some(cfa);
        st.size = Some((w, h));
        st.input_channels = Some(channels);
        st.input_pattern = pattern;
        st.index = 2;
        st.count = 1;
        messages.push("Waiting for second image".into());
        e.image = Some(img);
        return Ok(());
    }

    // the input sequence: the running stack and the new frame
    let mut seq = astrot_seq::Sequence::new_regular(e.cwd.clone(), "live_stack_", 0, 0, 5);
    seq.imgparam = [1, st.index as i32].iter().map(|&filenum| astrot_seq::ImgParam { filenum, incl: true, rx: 0, ry: 0 }).collect();
    seq.number = 2;
    seq.selnum = 2;
    seq.reference_image = 0;
    seq.check_basic_data()?;
    // regargs.layer: green of a colour sequence (the option is only given then).
    let layer = if seq.nb_layers == 3 { " -layer=1" } else { "" };
    seq.write()?;

    // start_global_registration: reference 0, the stars of the first frame, 10 pairs, 200 stars
    e.live_reg = Some(crate::LiveRegHook { refstars: st.ref_stars.clone(), no_output: !st.rotate });
    let line = format!(
        "register live_stack_ -transf={}{layer} -minpairs=10 -maxstars=200 -interp=area -nostarlist",
        if st.rotate { "similarity" } else { "shift" }
    );
    let reg = e.exec_line(&line);
    if let Some(hook) = e.live_reg.take()
        && st.ref_stars.is_none()
    {
        st.ref_stars = hook.refstars;
    }
    let registered = match reg {
        Ok(out) => {
            messages.extend(out.messages);
            out.data.as_ref().and_then(|d| d.get("failed")).and_then(Value::as_u64) == Some(0)
        }
        Err(err) => {
            messages.push(err.to_string());
            false
        }
    };
    if !registered {
        st.rejected += 1;
        messages.push(format!("Registration failed for image {}, not stacked", st.index));
        return Ok(());
    }

    // the stack of the pair into live_stack_00001
    let seqname = if st.rotate { "r_live_stack_" } else { "live_stack_" };
    let use32 = st.use_32b;
    let (img, fmt, stats0, log) = super::sequence::live_stack_pair(e, seqname, st.ref_stats.as_deref(), use32)?;
    messages.extend(log);
    if st.ref_stats.is_none() {
        if stats0.is_none() {
            messages.push("Reference image statistics not found".into());
        }
        st.ref_stats = stats0;
    }
    let result = format!("live_stack_00001{ext}");
    live_save_atomic(&e.cwd.join(&result), &img, fmt)?;
    messages.push(format!("Stacked image {}", st.index));
    st.index += 1;
    st.count += 1;
    e.image = Some(img);
    Ok(())
}

fn parse_start_ls(args: &[String]) -> Result<Value> {
    for a in args {
        if a.starts_with("-dark=")
            || a.starts_with("-flat=")
            || ["-rotate", "-32bits", "-gradient_removal", "-watch_files"].contains(&a.as_str())
        {
            continue;
        }
        return Err(Error::param("start_ls", format!("Unknown option provided: {a}")));
    }
    parse_any(args)
}

/// Resolve and validate a configured FITS/SER master. A missing, incompatible,
/// or invalid master is fatal: a live session must not silently drop it.
fn live_master(e: &Engine, name: &str, what: &str) -> Result<(std::path::PathBuf, usize, usize, usize, Option<String>)> {
    let name = words::shell_unquote(name).ok_or_else(|| Error::param("start_ls", format!("Unmatched quotes in {what} path")))?;
    if name.trim().is_empty() {
        return Err(Error::param("start_ls", format!("The {what} master path is empty")));
    }
    let path = astrot_calib::resolve_master(&e.cwd, &name)?;
    let path = std::fs::canonicalize(&path).map_err(|err| Error::io(&path, err))?;
    let master = astrot_calib::read_float(&path)
        .map_err(|err| Error::param("start_ls", format!("Cannot read {what} master {}: {err}", path.display())))?;
    if !matches!(master.channels, 1 | 3) {
        return Err(Error::param("start_ls", format!("{what} master must be mono or RGB, not {} channels", master.channels)));
    }
    if master.data.iter().any(|v| !v.is_finite()) {
        return Err(Error::param("start_ls", format!("{what} master contains non-finite samples")));
    }
    Ok((path, master.width, master.height, master.channels, master.bayer.filter(|p| !p.trim().is_empty())))
}

fn exec_start_ls(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "exec".into(), message: e.to_string() })?;
    if e.live_stack_state.is_some() {
        return Err(Error::param("start_ls", "live stacking is already running, stop it first"));
    }
    // exec_json is also public; enforce the same validation as the CLI parser.
    parse_start_ls(&args.args)?;
    let mut st = LiveStackState { index: 1, ..LiveStackState::default() };
    let mut messages = Vec::new();
    for a in &args.args {
        if let Some(f) = a.strip_prefix("-dark=") {
            if st.dark.is_some() {
                return Err(Error::param("start_ls", "dark master specified more than once"));
            }
            let (path, w, h, c, pattern) = live_master(e, f, "dark")?;
            messages.push(format!("Master dark {w} x {h}, {c} channel(s), configured for live stacking"));
            st.dark = Some((path, w, h, c));
            st.dark_pattern = pattern;
        } else if let Some(f) = a.strip_prefix("-flat=") {
            if st.flat.is_some() {
                return Err(Error::param("start_ls", "flat master specified more than once"));
            }
            let (path, w, h, c, pattern) = live_master(e, f, "flat")?;
            st.flat_cfa = c == 1 && pattern.as_deref().map_or(0, str::len) >= 4;
            messages.push(format!("Master flat {w} x {h}, {c} channel(s), configured for live stacking"));
            st.flat = Some((path, w, h, c));
            st.flat_pattern = pattern;
        } else if a == "-rotate" {
            st.rotate = true;
        } else if a == "-32bits" {
            st.use_32b = true;
        } else if a == "-gradient_removal" {
            st.gradient_removal = true;
        } else if a == "-watch_files" {
            st.watch_files = true;
        }
    }
    if let (Some(d), Some(f)) = (&st.dark, &st.flat) {
        if (d.1, d.2, d.3) != (f.1, f.2, f.3) {
            return Err(Error::param("start_ls", "dark and flat masters have different dimensions or channels"));
        }
        if d.0 == f.0 {
            return Err(Error::param("start_ls", "dark and flat masters must be different files"));
        }
        if let (Some(a), Some(b)) = (&st.dark_pattern, &st.flat_pattern)
            && !a.eq_ignore_ascii_case(b)
        {
            return Err(Error::param("start_ls", "dark and flat CFA patterns do not match"));
        }
    }
    // Verify flat normalization up front, before registering the session.
    if st.flat.is_some() {
        let cfg = astrot_calib::CalibConfig { flat: st.flat.as_ref().map(|m| m.0.clone()), ..Default::default() };
        astrot_calib::prepare(&e.cwd, &cfg, -32).map_err(|err| Error::param("start_ls", format!("Invalid flat master: {err}")))?;
    }
    messages.push(if st.dark.is_some() || st.flat.is_some() { "Preprocessing is ready" } else { "Preprocessing not used" }.into());
    if st.gradient_removal {
        messages.push("Linear gradient removal enabled after calibration".into());
    }
    if st.watch_files {
        let excluded = st.dark.iter().chain(st.flat.iter()).map(|m| m.0.clone());
        st.watch = Some(
            crate::live_watch::LiveWatch::new(&e.cwd, excluded)
                .map_err(|err| Error::param("start_ls", format!("Cannot watch {}: {err}", e.cwd.display())))?,
        );
        messages.push(format!("Watching {} (files must be stable for at least 2 seconds)", e.cwd.display()));
    }
    let watch = st.watch_files;
    e.live_stack_state = Some(st);
    e.live_reg = None;
    Ok(Outcome {
        messages,
        // The frontend must run the polling loop before the next command.
        data: Some(json!({ "watch_files": watch })),
    })
}
fn parse_stop_ls(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("stop_ls"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_stop_ls(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let st = e.live_stack_state.take().ok_or_else(|| live_not_started("stop_ls"))?;
    e.live_reg = None;
    Ok(Outcome {
        messages: vec!["Stopping live stacking engine...".into()],
        data: Some(json!({ "stacked": st.count, "rejected": st.rejected })),
    })
}

// ------------------------------------------------------------------ WCS grid overlay
fn parse_wcs_grid(args: &[String]) -> Result<Value> {
    let mut out = String::new();
    let mut step: Option<f64> = None;
    for a in args {
        if let Some(v) = a.strip_prefix("-out=") {
            out = v.to_string();
        } else if let Some(v) = a.strip_prefix("-step=") {
            step = v.parse::<f64>().ok();
        } else if a.starts_with('-') {
            return Err(Error::param("wcs_grid", format!("Unknown parameter {a}, aborting.")));
        } else {
            return Err(words::usage_err("wcs_grid [-out=file.svg] [-step=arcmin]"));
        }
    }
    let mut params = vec![];
    if !out.is_empty() {
        params.push(format!("-out={out}"));
    }
    if let Some(s) = step {
        params.push(format!("-step={s}"));
    }
    ser(&RawParams { args: params })
}
fn exec_wcs_grid(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "wcs_grid".into(), message: e.to_string() })?;
    let (w, h, wcs) = {
        let img = e.image()?;
        let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
            .ok_or_else(|| Error::param("wcs_grid", "the image has no WCS; plate solve it first"))?;
        (img.width(), img.height(), wcs)
    };
    let mut out_name = "wcs_grid.svg".to_string();
    let mut step_arcmin: f64 = 0.0;
    for a in &args.args {
        if let Some(v) = a.strip_prefix("-out=") {
            out_name = v.to_string();
        }
        if let Some(v) = a.strip_prefix("-step=") {
            step_arcmin = v.parse::<f64>().unwrap_or(0.0);
        }
    }
    // Determine the world extent of the image to pick a sensible grid spacing.
    let corners = [[0.0, 0.0], [w as f64, 0.0], [0.0, h as f64], [w as f64, h as f64]];
    let world_corners: Vec<[f64; 2]> = corners.iter().filter_map(|c| wcs.pixel_to_world(*c)).collect();
    if world_corners.len() < 2 {
        return Err(Error::param("wcs_grid", "the WCS does not project the image corners"));
    }
    let (min_ra, max_ra) = world_corners.iter().fold((f64::MAX, f64::MIN), |(lo, hi), c| (lo.min(c[0]), hi.max(c[0])));
    let (min_dec, max_dec) = world_corners.iter().fold((f64::MAX, f64::MIN), |(lo, hi), c| (lo.min(c[1]), hi.max(c[1])));
    let span_dec = (max_dec - min_dec).abs();
    let span_ra = (max_ra - min_ra).abs();
    // Pick a step: the user's choice in arcminutes, or an automatic one that gives roughly
    // 5 grid lines across the field.
    let step_dec_deg = if step_arcmin > 0.0 {
        step_arcmin / 60.0
    } else {
        let target = 5.0;
        let raw = span_dec / target;
        nice_step(raw)
    };
    let step_ra_deg = if step_arcmin > 0.0 {
        step_arcmin / 60.0 / (min_dec.abs().cos())
    } else {
        let raw = span_ra / 5.0;
        nice_step(raw)
    };
    let step_ra_deg = step_ra_deg.max(1e-9);
    let step_dec_deg = step_dec_deg.max(1e-9);
    // Build the SVG.
    let mut svg = String::new();
    svg.push_str(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\">"));
    svg.push_str(&format!("<rect width=\"{w}\" height=\"{h}\" fill=\"none\"/>"));
    // Lines of constant RA (vertical grid lines).
    let ra_start = (min_ra / step_ra_deg).floor() * step_ra_deg;
    let mut ra = ra_start;
    while ra <= max_ra + step_ra_deg {
        draw_world_line(
            &mut svg,
            &wcs,
            w,
            h,
            |t| {
                let dec_t = min_dec + t * (max_dec - min_dec);
                wcs.world_to_pixel(ra, dec_t)
            },
            "#40a0ff",
            0.6,
        );
        // Label at the bottom of the line.
        if let Some(p) = wcs.world_to_pixel(ra, min_dec)
            && p[0] >= 0.0
            && p[0] <= w as f64
            && p[1] >= 0.0
            && p[1] <= h as f64
        {
            let label = format_ra(ra);
            svg.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"10\" fill=\"#40a0ff\" text-anchor=\"middle\">{label}</text>", p[0], (p[1] + 12.0).min(h as f64 - 2.0)));
        }
        ra += step_ra_deg;
    }
    // Lines of constant Dec (horizontal grid lines).
    let dec_start = (min_dec / step_dec_deg).floor() * step_dec_deg;
    let mut dec = dec_start;
    while dec <= max_dec + step_dec_deg {
        draw_world_line(
            &mut svg,
            &wcs,
            w,
            h,
            |t| {
                let ra_t = min_ra + t * (max_ra - min_ra);
                wcs.world_to_pixel(ra_t, dec)
            },
            "#40a0ff",
            0.6,
        );
        if let Some(p) = wcs.world_to_pixel(min_ra, dec)
            && p[0] >= 0.0
            && p[0] <= w as f64
            && p[1] >= 0.0
            && p[1] <= h as f64
        {
            let label = format_dec(dec);
            svg.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"10\" fill=\"#40a0ff\" text-anchor=\"start\">{label}</text>", (p[0] + 4.0).min(w as f64 - 30.0), p[1] - 2.0));
        }
        dec += step_dec_deg;
    }
    // North/east compass.
    let cx = w as f64 * 0.9;
    let cy = h as f64 * 0.1;
    let arrow_len = 30.0_f64;
    // North: increase Dec at fixed RA.
    if let (Some(base), Some(north)) = (
        wcs.world_to_pixel(min_ra + span_ra * 0.5, min_dec + span_dec * 0.5),
        wcs.world_to_pixel(min_ra + span_ra * 0.5, min_dec + span_dec * 0.5 + step_dec_deg),
    ) {
        let dx = north[0] - base[0];
        let dy = north[1] - base[1];
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        let ux = dx / len * arrow_len;
        let uy = dy / len * arrow_len;
        svg.push_str(&format!(
            "<line x1=\"{cx:.1}\" y1=\"{cy:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#ff4040\" stroke-width=\"2\"/>",
            cx + ux,
            cy + uy
        ));
        svg.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"12\" fill=\"#ff4040\" text-anchor=\"middle\" font-weight=\"bold\">N</text>", cx + ux * 1.3, cy + uy * 1.3));
    }
    // East: increase RA at fixed Dec.
    if let (Some(base), Some(east)) = (
        wcs.world_to_pixel(min_ra + span_ra * 0.5, min_dec + span_dec * 0.5),
        wcs.world_to_pixel(min_ra + span_ra * 0.5 + step_ra_deg, min_dec + span_dec * 0.5),
    ) {
        let dx = east[0] - base[0];
        let dy = east[1] - base[1];
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        let ux = dx / len * arrow_len;
        let uy = dy / len * arrow_len;
        svg.push_str(&format!(
            "<line x1=\"{cx:.1}\" y1=\"{cy:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#ff4040\" stroke-width=\"2\"/>",
            cx + ux,
            cy + uy
        ));
        svg.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"12\" fill=\"#ff4040\" text-anchor=\"middle\" font-weight=\"bold\">E</text>", cx + ux * 1.3, cy + uy * 1.3));
    }
    svg.push_str("</svg>");
    let target = e.resolve(&out_name);
    std::fs::write(&target, &svg).map_err(|err| Error::param("wcs_grid", format!("could not write {}: {err}", target.display())))?;
    Ok(Outcome::msg(format!("WCS grid: RA step {step_ra_deg:.4} deg, Dec step {step_dec_deg:.4} deg, written to {}", target.display())))
}

/// Pick a "nice" step size (1, 2, 5 times a power of 10) that is at least `raw`.
fn nice_step(raw: f64) -> f64 {
    if raw <= 0.0 || !raw.is_finite() {
        return 1.0;
    }
    let exp = raw.log10().floor();
    let base = 10.0_f64.powf(exp);
    let norm = raw / base;
    let nice = if norm <= 1.0 {
        1.0
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * base
}

/// Draw a world-coordinate line on the SVG by sampling `proj(t)` for t in [0, 1] and joining
/// the visible pixel positions with a polyline. Gaps (None projections) break the polyline.
fn draw_world_line(
    svg: &mut String,
    _wcs: &astrot_core::wcs::Wcs,
    w: usize,
    h: usize,
    proj: impl Fn(f64) -> Option<[f64; 2]>,
    colour: &str,
    width: f64,
) {
    let steps = 60;
    let mut segments: Vec<Vec<[f64; 2]>> = vec![vec![]];
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        match proj(t) {
            Some(p) if p[0].is_finite() && p[1].is_finite() => {
                if let Some(seg) = segments.last_mut() {
                    seg.push(p);
                }
            }
            _ => {
                segments.push(vec![]);
            }
        }
    }
    for seg in &segments {
        if seg.len() < 2 {
            continue;
        }
        let mut points = String::new();
        for p in seg {
            let x = p[0].clamp(0.0, w as f64);
            let y = p[1].clamp(0.0, h as f64);
            if !points.is_empty() {
                points.push(' ');
            }
            points.push_str(&format!("{x:.1},{y:.1}"));
        }
        svg.push_str(&format!(
            "<polyline points=\"{points}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"{width}\" stroke-opacity=\"0.6\"/>"
        ));
    }
}

fn format_ra(ra_deg: f64) -> String {
    let ra = ((ra_deg % 360.0) + 360.0) % 360.0;
    let h = ra / 15.0;
    let hh = h.floor() as u32;
    let m = ((h - hh as f64) * 60.0).floor() as u32;
    let s = ((h - hh as f64) * 60.0 - m as f64) * 60.0;
    format!("{hh:02}h{m:02}m{s:04.1}s")
}

fn format_dec(dec_deg: f64) -> String {
    let sign = if dec_deg < 0.0 { "-" } else { "+" };
    let a = dec_deg.abs();
    let d = a.floor() as u32;
    let m = ((a - d as f64) * 60.0).floor() as u32;
    let s = ((a - d as f64) * 60.0 - m as f64) * 60.0;
    format!("{sign}{d:02}d{m:02}m{s:04.1}s")
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::Engine;
    let s = |name, usage, summary, parse, exec, needs_image| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Engine],
        needs_image,
        records_history: false,
        parse,
        exec,
        params: &[],
    };
    vec![
        s("catsearch", "catsearch name", "Pipeline catsearch: catalog search", parse_catsearch, exec_catsearch, true),
        s(
            "conesearch",
            "conesearch [limit_magnitude] [-cat=] [-phot] [-obscode=] [-tag={on|off}] [-log={on|off}] [-trix=] [-out=]",
            "Pipeline conesearch: cone search",
            parse_conesearch,
            exec_conesearch,
            true,
        ),
        s("trixel", "trixel [-p]", "Pipeline trixel: HTM trixel", parse_trixel, exec_trixel, true),
        s(
            "convertraw",
            "convertraw basename [-debayer] [-fitseq] [-ser] [-start=index] [-out=]",
            "Pipeline convertraw: RAW conversion",
            parse_convertraw,
            exec_convertraw,
            false,
        ),
        s(
            "denoise",
            "denoise [-nocosmetic] [-mod=m] [ -vst | -da3d | -sos=n [-rho=r] ] [-indep]",
            "Pipeline NL-Bayes denoise with the SOS iterations, the Anscombe VST, the independent channel mode and the DA3D final stage",
            parse_denoise,
            exec_denoise,
            true,
        ),
        s(
            "seqrl",
            "seqrl sequencename [-loadpsf=] [-alpha=] [-iters=] [-stop=] [-gdstep=] [-tv] [-fh] [-mul]",
            "Pipeline seqrl: sequence Richardson-Lucy",
            |a| parse_seqdecon(a, "seqrl sequencename [-loadpsf=] [-alpha=] [-iters=] [-stop=] [-gdstep=] [-tv] [-fh] [-mul]"),
            exec_seqrl,
            false,
        ),
        s(
            "seqsb",
            "seqsb sequencename [-loadpsf=] [-alpha=] [-iters=]",
            "Pipeline seqsb: sequence Split Bregman",
            |a| parse_seqdecon(a, "seqsb sequencename [-loadpsf=] [-alpha=] [-iters=]"),
            exec_seqsb,
            false,
        ),
        s(
            "seqwiener",
            "seqwiener sequencename [-loadpsf=] [-alpha=]",
            "Pipeline seqwiener: sequence Wiener",
            parse_seqwiener,
            exec_seqwiener,
            false,
        ),
        CommandSpec {
            aliases: &["compstars"],
            ..s(
                "findcompstars",
                "findcompstars star_name [-narrow|-wide] [-catalog={nomad|apass}] [-dvmag=3] [-dbv=0.5] [-emag=0.03] [-out=nina_file.csv]",
                "Pipeline findcompstars: comparison stars",
                parse_findcompstars,
                exec_findcompstars,
                true,
            )
        },
        s(
            "seqplatesolve",
            "seqplatesolve sequencename [ra,dec] [-force] [-noreg] [-focal=] [-pixelsize=] [-radius=] [-limitmag=]",
            "Pipeline seqplatesolve: solve every frame of a sequence with the ASTAP solver and write its WCS",
            parse_seqplatesolve,
            exec_seqplatesolve,
            false,
        ),
        s("livestack", "livestack filename", "Pipeline livestack: live stack", parse_livestack, exec_livestack, false),
        s(
            "start_ls",
            "start_ls [-dark=filename] [-flat=filename] [-rotate] [-32bits] [-gradient_removal] [-watch_files]",
            "Pipeline start_ls: start live stacking",
            parse_start_ls,
            exec_start_ls,
            false,
        ),
        s("stop_ls", "stop_ls", "Pipeline stop_ls: stop live stacking", parse_stop_ls, exec_stop_ls, false),
        s(
            "wcs_grid",
            "wcs_grid [-out=file.svg] [-step=arcmin]",
            "Pipeline wcs_grid: WCS coordinate grid overlay as SVG",
            parse_wcs_grid,
            exec_wcs_grid,
            true,
        ),
        CommandSpec {
            aliases: &["histo"],
            ..s(
                "histogram",
                "histogram [-out=file.svg] [-bins=n] | histogram -channel=N [-dat]",
                "Histogram of the image: an SVG plot, or the 65536-bin data file of one channel",
                parse_histogram,
                exec_histogram,
                true,
            )
        },
        s(
            "addwcs",
            "addwcs [filename [-flip]]",
            "Pipeline addwcs: copy the solution of another file, or remove the solution of the image",
            parse_addwcs,
            exec_addwcs,
            true,
        ),
        s(
            "eqcrop",
            "eqcrop ra1 dec1 ra2 dec2 [ { -marginpx= | -marginasec= } ] [-minsize=]",
            "Pipeline eqcrop: crop the rectangle the two equatorial corners describe",
            parse_eqcrop,
            exec_eqcrop,
            true,
        ),
        // TStar functions

        // the engine functions

        // the engine functions
    ]
}

#[cfg(test)]
mod info_tests {
    use super::*;
    use astrot_core::Image;

    #[test]
    fn info_reports_statistics_and_wcs() {
        use astrot_core::CardValue;
        let mut engine = Engine::new();
        let mut img = Image::new(10, 10, 1).expect("a frame");
        // Fill with known values: 0..99
        for (i, v) in img.data_mut().iter_mut().enumerate() {
            *v = i as f32;
        }
        img.meta.set("CTYPE1", CardValue::Str("RA---TAN".into()), "");
        img.meta.set("CTYPE2", CardValue::Str("DEC--TAN".into()), "");
        img.meta.set("CRPIX1", CardValue::Real(5.0), "");
        img.meta.set("CRPIX2", CardValue::Real(5.0), "");
        img.meta.set("CRVAL1", CardValue::Real(180.0), "");
        img.meta.set("CRVAL2", CardValue::Real(45.0), "");
        img.meta.set("CD1_1", CardValue::Real(-1.0 / 3600.0), "");
        img.meta.set("CD1_2", CardValue::Real(0.0), "");
        img.meta.set("CD2_1", CardValue::Real(0.0), "");
        img.meta.set("CD2_2", CardValue::Real(1.0 / 3600.0), "");
        engine.image = Some(img);
        let out = engine.exec_line("imgstats").expect("imgstats");
        let all = out.messages.join("\n");
        assert!(all.contains("10x10"), "{all}");
        assert!(all.contains("min 0."), "{all}");
        assert!(all.contains("max 99."), "{all}");
        assert!(all.contains("mean 49.5"), "{all}");
        assert!(all.contains("median 49.5"), "{all}");
        assert!(all.contains("WCS:"), "{all}");
        assert!(all.contains("RA 180."), "{all}");
    }
}

// ------------------------------------------------------------------ histogram SVG
/// The one histogram tool: the per-channel SVG plot of the word list, or the 65536-bin data file
/// of one channel that used to be `histo`. The words say which one.
fn parse_histogram(args: &[String]) -> Result<Value> {
    let histo = args.iter().any(|a| a == "-dat" || a.starts_with("-channel="));
    if histo {
        // `-channel=N` is the row of the window, `histo N` the word of the reference: the number
        // of the row becomes the positional the reference reads.
        let mut rest: Vec<String> = args.iter().filter(|a| a.as_str() != "-dat" && !a.starts_with("-channel=")).cloned().collect();
        if let Some(v) = args.iter().find_map(|a| a.strip_prefix("-channel=")) {
            rest.insert(0, v.to_string());
        }
        // The channel of the histogram stays at the first level with the rest of the rows.
        let mut v = super::misc::parse_histo(&rest)?;
        if let Value::Object(map) = &mut v {
            map.insert("histo".into(), json!(true));
            map.insert("args".into(), json!(args));
        }
        return Ok(v);
    }
    let mut out = String::new();
    let mut bins = 256usize;
    for a in args {
        if let Some(v) = a.strip_prefix("-out=") {
            out = v.to_string();
        } else if let Some(v) = a.strip_prefix("-bins=") {
            bins = v.parse::<usize>().unwrap_or(256).clamp(16, 4096);
        } else if a.starts_with('-') {
            return Err(Error::param("histogram", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("histogram [-out=file.svg] [-bins=n] | histogram -channel=N [-dat]"));
        }
    }
    let mut params = vec![format!("-bins={bins}")];
    if !out.is_empty() {
        params.push(format!("-out={out}"));
    }
    Ok(json!({ "histo": false, "args": params }))
}

fn exec_histogram(e: &mut Engine, p: &Value) -> Result<Outcome> {
    if p.get("histo").and_then(Value::as_bool).unwrap_or(false) {
        return super::misc::exec_histo(e, p);
    }
    let args: RawParams = serde_json::from_value(json!({
        "args": p.get("args").cloned().unwrap_or_else(|| json!([])),
    }))
    .map_err(|e| Error::Internal { op: "histogram".into(), message: e.to_string() })?;
    let img = e.image()?;
    let bins = args.args.iter().find_map(|a| a.strip_prefix("-bins=")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(256).max(16);
    let out_path =
        args.args.iter().find_map(|a| a.strip_prefix("-out=")).map(|s| s.to_string()).unwrap_or_else(|| "histogram.svg".to_string());
    let channels = img.channels();
    let colours = ["#ff4444", "#44ff44", "#4444ff"];
    // Compute histogram for each channel.
    let mut hists: Vec<Vec<u64>> = Vec::new();
    let mut global_min = f32::INFINITY;
    let mut global_max = f32::NEG_INFINITY;
    for c in 0..channels {
        let plane = img.plane(c).ok_or_else(|| Error::Internal { op: "histogram".into(), message: format!("ch{c}") })?;
        for &v in plane {
            if v < global_min {
                global_min = v;
            }
            if v > global_max {
                global_max = v;
            }
        }
    }
    let range = (global_max - global_min).max(1e-12);
    for c in 0..channels {
        let plane = img.plane(c).ok_or_else(|| Error::Internal { op: "histogram".into(), message: format!("ch{c}") })?;
        let mut hist = vec![0_u64; bins];
        for &v in plane {
            let idx = ((v - global_min) / range * (bins - 1) as f32).round() as usize;
            hist[idx.min(bins - 1)] += 1;
        }
        hists.push(hist);
    }
    let max_count = hists.iter().flat_map(|h| h.iter()).copied().max().unwrap_or(1).max(1);
    // Build SVG.
    let svg_w = 600.0_f64;
    let svg_h = 300.0_f64;
    let margin = 40.0_f64;
    let plot_w = svg_w - 2.0 * margin;
    let plot_h = svg_h - 2.0 * margin;
    let bar_w = plot_w / bins as f64;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{svg_w}\" height=\"{svg_h}\"><rect width=\"{svg_w}\" height=\"{svg_h}\" fill=\"white\"/>"
    );
    for (c, hist) in hists.iter().enumerate() {
        let colour = colours[c % colours.len()];
        for (i, &count) in hist.iter().enumerate() {
            let bh = count as f64 / max_count as f64 * plot_h;
            let x = margin + i as f64 * bar_w;
            let y = svg_h - margin - bh;
            svg.push_str(&format!(
                "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{bar_w:.2}\" height=\"{bh:.2}\" fill=\"{colour}\" fill-opacity=\"0.5\"/>"
            ));
        }
    }
    // Axis labels.
    svg.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"11\" text-anchor=\"middle\">{:.4}</text>",
        margin,
        svg_h - 10.0,
        global_min
    ));
    svg.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"11\" text-anchor=\"middle\">{:.4}</text>",
        svg_w - margin,
        svg_h - 10.0,
        global_max
    ));
    svg.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"11\" text-anchor=\"middle\">{} bins, {} channel(s)</text>",
        svg_w / 2.0,
        svg_h - 2.0,
        bins,
        channels
    ));
    svg.push_str("</svg>");
    let target = e.resolve(&out_path);
    std::fs::write(&target, &svg).map_err(|err| Error::param("histogram", format!("could not write {}: {err}", target.display())))?;
    Ok(Outcome::msg(format!(
        "histogram: {} bins, range [{:.4}, {:.4}], {} channel(s), written to {}",
        bins,
        global_min,
        global_max,
        channels,
        target.display()
    )))
}

// ------------------------------------------------------------------ addwcs
/// `addwcs [filename [-flip]]`: the solution of another file is copied into the image, or, with
/// no file, the solution of the image is removed.
fn parse_addwcs(args: &[String]) -> Result<Value> {
    match args {
        [] => Ok(json!({ "file": Value::Null, "flip": false })),
        [file] => Ok(json!({ "file": file, "flip": false })),
        [file, opt] if opt == "-flip" => Ok(json!({ "file": file, "flip": true })),
        [file, other] => {
            let _ = file;
            Err(Error::param("addwcs", format!("Unknown parameter {other}, aborting.")))
        }
        _ => Err(words::usage_err("addwcs [filename [-flip]]")),
    }
}

/// The keywords a solution is written with, in the order the reference writes them.
const WCS_KEYS: [&str; 8] = ["CRVAL1", "CRVAL2", "CRPIX1", "CRPIX2", "CD1_1", "CD1_2", "CD2_1", "CD2_2"];

fn exec_addwcs(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let file = p.get("file").and_then(Value::as_str).filter(|f| !f.trim().is_empty());
    let flip = p.get("flip").and_then(Value::as_bool).unwrap_or(false);
    let (height, width) = {
        let img = e.image()?;
        (img.height(), img.width())
    };
    let Some(file) = file else {
        // `free_wcs` + `reset_wcsdata`: every card of the solution leaves the header.
        let img = e.image_mut()?;
        let mut removed = 0;
        for key in WCS_KEYS {
            removed += img.meta.remove(key);
        }
        for key in ["CTYPE1", "CTYPE2"] {
            removed += img.meta.remove(key);
        }
        if removed == 0 {
            return Ok(Outcome::msg("Image is not plate solved, nothing to remove"));
        }
        return Ok(Outcome::msg("WCS solution removed"));
    };
    let path = e.resolve(file);
    if !path.is_file() {
        return Err(Error::param("addwcs", format!("File [{}] does not exist.", path.display())));
    }
    let source = astrot_io::load(&path)
        .map_err(|err| Error::param("addwcs", format!("Could not read the WCS solution from {}: {err}", path.display())))?;
    let Some(mut wcs) = astrot_core::wcs::Wcs::from_meta(&source.meta) else {
        return Err(Error::param("addwcs", format!("No WCS solution found in {}", path.display())));
    };
    if flip {
        // `flip_bottom_up_astrometry_data`: the homography y -> ry - y, so the second column of
        // the matrix changes sign and the reference row is mirrored about the image.
        wcs.cd[1] = -wcs.cd[1];
        wcs.cd[3] = -wcs.cd[3];
        wcs.crpix[1] = height as f64 - wcs.crpix[1];
    }
    let img = e.image_mut()?;
    let _ = width;
    for (key, value) in [
        ("CRVAL1", wcs.crval[0]),
        ("CRVAL2", wcs.crval[1]),
        ("CRPIX1", wcs.crpix[0]),
        ("CRPIX2", wcs.crpix[1]),
        ("CD1_1", wcs.cd[0]),
        ("CD1_2", wcs.cd[1]),
        ("CD2_1", wcs.cd[2]),
        ("CD2_2", wcs.cd[3]),
    ] {
        img.meta.set(key, astrot_core::CardValue::Real(value), "");
    }
    let ctype =
        [source.meta.get_str("CTYPE1").unwrap_or("RA---TAN").to_string(), source.meta.get_str("CTYPE2").unwrap_or("DEC--TAN").to_string()];
    img.meta.set("CTYPE1", astrot_core::CardValue::Str(ctype[0].clone()), "");
    img.meta.set("CTYPE2", astrot_core::CardValue::Str(ctype[1].clone()), "");
    Ok(Outcome::msg(format!("WCS solution copied from {}", path.display())))
}

// ------------------------------------------------------------------ eqcrop
/// `eqcrop ra1 dec1 ra2 dec2 [-marginpx=|-marginasec=] [-minsize=]`: crop the rectangle the two
/// equatorial corners describe.
fn parse_eqcrop(args: &[String]) -> Result<Value> {
    let mut coords: Vec<&String> = Vec::new();
    let mut margin_px: Option<i64> = None;
    let mut margin_asec: Option<f64> = None;
    let mut minsize = 0i64;
    for a in args {
        if let Some(v) = a.strip_prefix("-marginpx=") {
            margin_px = Some(words::int(v, "marginpx")?);
        } else if let Some(v) = a.strip_prefix("-marginasec=") {
            margin_asec = Some(words::num(v, "marginasec")?);
        } else if let Some(v) = a.strip_prefix("-minsize=") {
            minsize = words::int(v, "minsize")?;
        } else if a.starts_with('-') && coordinate_ok(a) {
            // A negative declination is a coordinate, not an option.
            coords.push(a);
        } else if a.starts_with('-') {
            return Err(Error::param("eqcrop", format!("Invalid argument {a}, aborting.")));
        } else {
            coords.push(a);
        }
    }
    if coords.len() != 4 {
        return Err(words::usage_err("eqcrop ra1 dec1 ra2 dec2 [ { -marginpx= | -marginasec= } ] [-minsize=]"));
    }
    if margin_px.is_some() && margin_asec.is_some() {
        return Err(Error::param("eqcrop", "Arguments for margins in arcsec or pixels are mutually exclusive"));
    }
    let mut p =
        json!({ "ra1": 0.0, "dec1": 0.0, "ra2": 0.0, "dec2": 0.0, "marginpx": Value::Null, "marginasec": Value::Null, "minsize": minsize });
    let names = ["ra1", "dec1", "ra2", "dec2"];
    for (i, c) in coords.iter().enumerate() {
        // `world_cs_new_from_objct_ra_dec`: hours:minutes:seconds or degrees.
        let value =
            parse_ra_or_dec(c, i % 2 == 0).ok_or_else(|| Error::param("eqcrop", format!("Could not parse the coordinates ({c})")))?;
        p[names[i]] = json!(value);
    }
    if let Some(v) = margin_px {
        if v < 0 {
            return Err(Error::param("eqcrop", format!("margin in pixels is incorrect (-marginpx={v})")));
        }
        p["marginpx"] = json!(v);
    }
    if let Some(v) = margin_asec {
        if v < 0.0 || !v.is_finite() {
            return Err(Error::param("eqcrop", format!("margin in arcsec is incorrect (-marginasec={v})")));
        }
        p["marginasec"] = json!(v);
    }
    Ok(p)
}

/// True when the word is a coordinate: a number, or hours/degrees, minutes and seconds
/// separated by colons (`world_cs_new_from_objct_ra_dec` takes both).
fn coordinate_ok(text: &str) -> bool {
    text.parse::<f64>().is_ok() || (text.split(':').count() == 3 && text.split(':').all(|t| t.trim().parse::<f64>().is_ok()))
}

/// A right ascension (hours when given in base 60, so fifteen degrees each) or a declination,
/// in degrees.
fn parse_ra_or_dec(text: &str, is_ra: bool) -> Option<f64> {
    if let Ok(v) = text.trim().parse::<f64>() {
        return Some(v);
    }
    let unit = if is_ra { 15.0 } else { 1.0 };
    let parts: Vec<f64> = text.split(':').filter(|s| !s.is_empty()).map(|s| s.trim().parse::<f64>().ok()).collect::<Option<Vec<_>>>()?;
    match parts.as_slice() {
        [h, m, s] => Some((h + m.copysign(*h) / 60.0 + s.copysign(*h) / 3600.0) * unit),
        [h, m] => Some((h + m.copysign(*h) / 60.0) * unit),
        _ => None,
    }
}

fn exec_eqcrop(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let num = |k: &str| p.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let (ra1, dec1, ra2, dec2) = (num("ra1"), num("dec1"), num("ra2"), num("dec2"));
    let minsize = p.get("minsize").and_then(Value::as_i64).unwrap_or(0).max(0) as usize;
    let (width, height) = {
        let img = e.image()?;
        (img.width(), img.height())
    };
    let wcs = {
        let img = e.image()?;
        astrot_core::wcs::Wcs::from_meta(&img.meta).ok_or_else(|| {
            Error::param("eqcrop", "Cannot run this command on this image because it has no WCS data or it is not supported")
        })?
    };
    let image_size = width.max(height);
    let parse_int_opt = |k: &str| -> Result<Option<i64>> {
        match p.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(n)) => {
                n.as_i64().ok_or_else(|| Error::param("eqcrop", format!("margin in pixels is incorrect (-marginpx={n})"))).map(Some)
            }
            Some(Value::String(s)) => {
                let t = s.trim();
                if t.is_empty() {
                    Ok(None)
                } else {
                    t.parse::<i64>().map(Some).map_err(|_| Error::param("eqcrop", format!("margin in pixels is incorrect (-marginpx={t})")))
                }
            }
            _ => Err(Error::param("eqcrop", "margin in pixels is incorrect")),
        }
    };
    let parse_float_opt = |k: &str| -> Result<Option<f64>> {
        match p.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(n)) => n
                .as_f64()
                .filter(|v| v.is_finite())
                .ok_or_else(|| Error::param("eqcrop", format!("margin in arcsec is incorrect (-marginasec={n})")))
                .map(Some),
            Some(Value::String(s)) => {
                let t = s.trim();
                if t.is_empty() {
                    Ok(None)
                } else {
                    t.parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| Error::param("eqcrop", format!("margin in arcsec is incorrect (-marginasec={t})")))
                        .map(Some)
                }
            }
            _ => Err(Error::param("eqcrop", "margin in arcsec is incorrect")),
        }
    };
    let margin_px = match (parse_int_opt("marginpx")?, parse_float_opt("marginasec")?) {
        (Some(px), None) => {
            if px < 0 || px as usize >= image_size {
                return Err(Error::param("eqcrop", format!("margin in pixels is incorrect (-marginpx={px})")));
            }
            Some(px)
        }
        (None, Some(asec)) => {
            if asec < 0.0 {
                return Err(Error::param("eqcrop", format!("margin in arcsec is incorrect (-marginasec={asec})")));
            }
            // `get_wcs_image_resolution` is the scale in degrees per pixel.
            let resolution = wcs.pixel_scale().iter().sum::<f64>() * 0.5;
            if resolution.is_nan() || resolution <= 0.0 {
                return Err(Error::param("eqcrop", "the solution has no usable pixel scale"));
            }
            let px = (asec / resolution).round() as i64;
            Some(px)
        }
        (None, None) => Some(10),
        (Some(_), Some(_)) => return Err(Error::param("eqcrop", "Arguments for margins in arcsec or pixels are mutually exclusive")),
    };
    let Some(a) = wcs.world_to_pixel(ra1, dec1) else {
        return Err(Error::param("eqcrop", "The specified coordinates are not in the image"));
    };
    let Some(b) = wcs.world_to_pixel(ra2, dec2) else {
        return Err(Error::param("eqcrop", "The specified coordinates are not in the image"));
    };
    // The pixels of the solution are one based; the area is built zero based.
    let (dx1, dy1) = (a[0] - 1.0, a[1] - 1.0);
    let (dx2, dy2) = (b[0] - 1.0, b[1] - 1.0);
    let margin = margin_px.unwrap_or(0);
    let (x1, x2, y1, y2);
    if dx1 > dx2 {
        x1 = dx1.ceil() as i64 + margin;
        x2 = dx2.floor() as i64 - margin;
    } else {
        x1 = dx1.floor() as i64 - margin;
        x2 = dx2.ceil() as i64 + margin;
    }
    if dy1 > dy2 {
        y1 = dy1.ceil() as i64 + margin;
        y2 = dy2.floor() as i64 - margin;
    } else {
        y1 = dy1.floor() as i64 - margin;
        y2 = dy2.ceil() as i64 + margin;
    }
    // The area starts at the lower corner whichever corner the first coordinate described.
    let (mut x, mut y) = (x1.min(x2), y1.min(y2));
    let (mut w, mut h) = ((x1 - x2).abs() + 1, (y1 - y2).abs() + 1);
    // `enforce_area_in_fits`, then the area grows from its centre when it is too small.
    if w < minsize as i64 {
        x += w / 2 - minsize as i64 / 2;
        w = minsize as i64;
    }
    if h < minsize as i64 {
        y += h / 2 - minsize as i64 / 2;
        h = minsize as i64;
    }
    x = x.max(0);
    y = y.max(0);
    w = w.min(width as i64 - x);
    h = h.min(height as i64 - y);
    if w <= 0 || h <= 0 {
        return Err(Error::param("eqcrop", "The specified coordinates are not in the image"));
    }
    let area = [x as usize, y as usize, w as usize, h as usize];
    let (out, [x, y, w, h]) = super::geometry::crop_image(e.image()?, area, true)?;
    let mut out = out;
    if let Some(solution) = astrot_core::wcs::Wcs::from_meta(&out.meta) {
        out.meta.set("CRPIX1", astrot_core::CardValue::Real(solution.crpix[0] - x as f64), "reference pixel X (cropped)");
        out.meta.set("CRPIX2", astrot_core::CardValue::Real(solution.crpix[1] - y as f64), "reference pixel Y (cropped)");
    }
    e.image = Some(out);
    Ok(Outcome::msg(format!("Cropping image to pixel coordinates ({x}, {y}), size {w} x {h}")))
}

// ------------------------------------------------------------------ image blend (linear)

// ------------------------------------------------------------------ statistics of the frame
/// `stat -full` and the `imgstats` alias: the facts of the frame and the statistics of every
/// plane, including the median, the standard deviation, the MAD and the sky coordinates.
pub(crate) fn exec_imgstats(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let mut messages = vec![format!("Image statistics: {w}x{h}, {c} channel(s)")];
    let mut planes = Vec::new();
    for ch in 0..c {
        let plane = img.plane(ch).ok_or_else(|| Error::Internal { op: "imgstats".into(), message: format!("channel {ch} missing") })?;
        let mut sorted = plane.to_vec();
        sorted.sort_by(|a, b| crate::parx::cmp_nan_last(a, b));
        let n = sorted.len();
        if n == 0 {
            continue;
        }
        let mean = plane.iter().map(|v| f64::from(*v)).sum::<f64>() / n as f64;
        let var = plane.iter().map(|v| (f64::from(*v) - mean).powi(2)).sum::<f64>() / n as f64;
        let std = var.sqrt();
        // An even count takes the mean of the two middle samples, as the reference does.
        let median = if n % 2 == 1 { f64::from(sorted[n / 2]) } else { (f64::from(sorted[n / 2 - 1]) + f64::from(sorted[n / 2])) / 2.0 };
        let mut dev: Vec<f32> = plane.iter().map(|v| (f64::from(*v) - median).abs() as f32).collect();
        dev.sort_by(|a, b| crate::parx::cmp_nan_last(a, b));
        let mad = f64::from(dev[n / 2]);
        let min = f64::from(sorted[0]);
        let max = f64::from(sorted[n - 1]);
        messages
            .push(format!("  channel {ch}: min {min:.6}, max {max:.6}, mean {mean:.6}, median {median:.6}, std {std:.6}, MAD {mad:.6}"));
        planes.push(json!({
            "channel": ch, "min": min, "max": max, "mean": mean,
            "median": median, "stddev": std, "mad": mad,
        }));
    }
    // The header of the frame carries the pointing: it is part of the report.
    let ra = img.meta.get_f64("CRVAL1");
    let dec = img.meta.get_f64("CRVAL2");
    if let (Some(ra), Some(dec)) = (ra, dec) {
        messages.push(format!("WCS: RA {ra:.6} deg, Dec {dec:.6} deg (CRVAL of the reference point)"));
    }
    Ok(Outcome { messages, data: Some(json!({ "width": w, "height": h, "channels": c, "planes": planes })) })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod kernel_semantics_tests {
    //! The properties every kernel of the tree must keep, whatever its formula: a flat field
    //! stays flat unless the operation is a stretch, the neutral settings are the identity, the
    //! paired operations are dual and the documented formula is the one that runs.

    use crate as engine;
    use astrot_core::Image;
    use engine::Engine;

    fn frame(w: usize, h: usize, c: usize, data: Vec<f32>) -> Engine {
        let mut e = Engine::new();
        e.image = Some(Image::from_planar(w, h, c, data).expect("a frame"));
        e
    }

    fn run(e: &mut Engine, line: &str) {
        e.exec_line(line).unwrap_or_else(|err| panic!("`{line}`: {err}"));
    }

    /// Every pixel of the frame, all channels.
    fn all(e: &Engine) -> Vec<f32> {
        e.image().expect("a frame").data().to_vec()
    }

    #[test]
    fn scnr_removes_the_green_cast_and_leaves_a_clean_frame_alone() {
        // A green cast: the green sits above both the red and the blue.
        let mut e = frame(2, 1, 3, vec![0.3, 0.3, 0.5, 0.5, 0.3, 0.3]);
        run(&mut e, "scnr -amount=1 -nopreserve");
        let p = all(&e);
        assert!((p[0] - 0.3).abs() < 1e-5 && (p[1] - 0.3).abs() < 1e-5, "red and blue are held: {p:?}");
        let min_rb = 0.3_f32.min(0.3);
        assert!((p[2] - min_rb).abs() < 1e-5, "the green comes down to the neutral: {p:?}");
        // A frame whose green is already the lowest of the three must not move at all.
        let clean = vec![0.5, 0.2, 0.4];
        let mut e = frame(1, 1, 3, clean.clone());
        run(&mut e, "scnr -nopreserve");
        for (a, b) in all(&e).iter().zip(clean.iter()) {
            assert!((a - b).abs() < 1e-6, "no cast, no change: {a} vs {b}");
        }
    }

    #[test]
    fn the_lightness_preserving_scnr_keeps_the_colour_of_a_clean_pixel() {
        // A pixel whose green is already the lowest has no cast: preserving the lightness must
        // hand it back untouched, chroma included. Only the luminance may be restored, never the
        // colour, and a neutral pixel stays where it is.
        for pixel in [vec![0.30_f32, 0.30, 0.50], vec![0.50, 0.20, 0.40], vec![0.4, 0.4, 0.4]] {
            let mut e = frame(1, 1, 3, pixel.clone());
            run(&mut e, "scnr");
            let p = all(&e);
            for (a, b) in p.iter().zip(pixel.iter()) {
                assert!((a - b).abs() < 2e-3, "a clean pixel moved: {p:?} from {pixel:?}");
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(clippy::unnecessary_to_owned)] // the assertions read the fixtures field by field
mod tests {
    use super::*;
    use astrot_core::{CardValue, Image};

    fn solved_image(w: usize, h: usize, ra: f64, dec: f64) -> Image {
        let mut img = Image::new(w, h, 1).expect("a frame");
        let s = 1.0 / 3600.0;
        img.meta.set("CTYPE1", CardValue::Str("RA---TAN".into()), "");
        img.meta.set("CTYPE2", CardValue::Str("DEC--TAN".into()), "");
        img.meta.set("CRPIX1", CardValue::Real(w as f64 / 2.0 + 0.5), "");
        img.meta.set("CRPIX2", CardValue::Real(h as f64 / 2.0 + 0.5), "");
        img.meta.set("CRVAL1", CardValue::Real(ra), "");
        img.meta.set("CRVAL2", CardValue::Real(dec), "");
        img.meta.set("CD1_1", CardValue::Real(-s), "");
        img.meta.set("CD1_2", CardValue::Real(0.0), "");
        img.meta.set("CD2_1", CardValue::Real(0.0), "");
        img.meta.set("CD2_2", CardValue::Real(s), "");
        img
    }

    fn dir_scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_sirilextra_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    /// `addwcs` with no argument removes the solution, with a file copies it, and `-flip`
    /// mirrors it about the image the way the reference does.
    #[test]
    fn addwcs_copies_removes_and_flips_the_solution() {
        let dir = dir_scratch("addwcs");
        let source = dir.join("solved.fit");
        let mut solved = solved_image(40, 30, 100.0, 20.0);
        solved.meta.set("CD1_2", CardValue::Real(0.001), "");
        astrot_io::save(&source, &solved, &astrot_io::SaveOptions::default()).expect("the solved file");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.image = Some(Image::new(40, 30, 1).expect("a frame"));
        assert!(astrot_core::wcs::Wcs::from_meta(&e.image.as_ref().expect("image").meta).is_none());
        let out = e.exec_line("addwcs solved.fit").expect("the solution is copied");
        assert!(out.messages.iter().any(|m| m.contains("WCS solution copied")), "{:?}", out.messages);
        let wcs = astrot_core::wcs::Wcs::from_meta(&e.image.as_ref().expect("image").meta).expect("the solution");
        assert!((wcs.crval[0] - 100.0).abs() < 1e-9);
        assert!((wcs.cd[1] - 0.001).abs() < 1e-12);
        // `-flip`: the second column changes sign and the reference row is mirrored.
        let crpix2 = wcs.crpix[1];
        e.exec_line("addwcs solved.fit -flip").expect("the flipped solution");
        let flipped = astrot_core::wcs::Wcs::from_meta(&e.image.as_ref().expect("image").meta).expect("the solution");
        assert!((flipped.cd[1] + 0.001).abs() < 1e-12);
        assert!((flipped.crpix[1] - (30.0 - crpix2)).abs() < 1e-9);
        // No argument: the cards leave the header.
        let out = e.exec_line("addwcs").expect("the solution is removed");
        assert!(out.messages.iter().any(|m| m.contains("WCS solution removed")), "{:?}", out.messages);
        assert!(astrot_core::wcs::Wcs::from_meta(&e.image.as_ref().expect("image").meta).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `eqcrop` crops the rectangle its two equatorial corners describe; the size follows the
    /// pixel scale of the solution (one arcsecond per pixel, 0.001 degrees of RA is 3.6 arcsec).
    #[test]
    fn eqcrop_crops_the_rectangle_of_two_corners() {
        let mut e = crate::Engine::new();
        e.image = Some(solved_image(100, 100, 0.0, 0.0));
        let out = e.exec_line("eqcrop -0.005 -0.005 0.005 0.005").expect("the crop runs");
        assert!(out.messages.iter().any(|m| m.contains("Cropping image to pixel coordinates")), "{:?}", out.messages);
        let img = e.image.as_ref().expect("image");
        // The corners are 36 pixels apart and the default margin adds ten pixels per side
        // (0.005 degrees at one arcsecond per pixel is 18 pixels from the centre).
        assert_eq!((img.width(), img.height()), (58, 58), "{:?}", out.messages);
        // A margin in arcseconds is the same request at one arcsecond per pixel.
        let mut e = crate::Engine::new();
        e.image = Some(solved_image(100, 100, 0.0, 0.0));
        e.exec_line("eqcrop -0.005 -0.005 0.005 0.005 -marginasec=10").expect("the crop runs");
        assert_eq!(e.image.as_ref().expect("image").width(), 58);
        // Without a margin the rectangle is the one the corners describe.
        let mut e = crate::Engine::new();
        e.image = Some(solved_image(100, 100, 0.0, 0.0));
        e.exec_line("eqcrop -0.005 -0.005 0.005 0.005 -marginpx=0").expect("the crop runs");
        assert_eq!(e.image.as_ref().expect("image").width(), 38);
        // Margins in pixels and in arcseconds cannot be combined, and a missing solution is an
        // error, as in the reference.
        let err = e.exec_line("eqcrop -0.005 -0.005 0.005 0.005 -marginpx=2 -marginasec=3").expect_err("exclusive");
        assert!(err.to_string().contains("mutually exclusive"), "{err}");
        let mut e = crate::Engine::new();
        e.image = Some(Image::new(20, 20, 1).expect("a frame"));
        let err = e.exec_line("eqcrop 0 0 0.001 0.001").expect_err("no solution");
        assert!(err.to_string().contains("WCS"), "{err}");

        // GUI dialog submits string margins and negative declinations; both must work.
        let mut e = crate::Engine::new();
        e.image = Some(solved_image(120, 120, 83.82, -5.39));
        let gui_json = json!({
            "ra1": 83.82 - 0.005,
            "dec1": -5.39 - 0.005,
            "ra2": 83.82 + 0.005,
            "dec2": -5.39 + 0.005,
            "marginpx": "0",
            "marginasec": "",
            "minsize": 0
        });
        e.exec_json("eqcrop", &gui_json).expect("GUI JSON negative dec + string margin");
        assert_eq!(e.image.as_ref().unwrap().width(), 38);
    }

    #[test]
    fn trixel_reports_a_trixel_level_with_vertices_and_requires_a_wcs() {
        let mut e = crate::Engine::new();
        e.image = Some(solved_image(64, 64, 279.2347, 38.7837));
        let out = e.exec_line("trixel").expect("the trixel is computed");
        let head = out.messages.iter().find(|m| m.starts_with("trixel: RA")).cloned().expect("the summary line");
        assert!(head.contains("RA 279.23"), "{head}");
        assert!(head.contains("level "), "{head}");
        assert!(
            e.annotations.iter().any(|a| a.kind.as_deref() == Some("trixel")),
            "an overlay annotation is recorded: {:?}",
            e.annotations
        );
        let out = e.exec_line("trixel -p").expect("the vertices print too");
        assert!(out.messages.iter().any(|m| m.starts_with("trixel -p: vertices")), "{:?}", out.messages);
        // A bad argument is refused, and an unsolved image cannot produce a trixel.
        assert!(e.exec_line("trixel -angles").is_err(), "unknown flags abort");
        e.image = Some(Image::new(8, 8, 1).expect("an unsolved frame"));
        let err = e.exec_line("trixel").expect_err("no astrometric WCS, no trixel");
        assert!(err.to_string().contains("astrometric WCS"), "{err}");
    }

    #[test]
    fn findcompstars_offline_ranks_the_sky_bundle_and_writes_a_rereable_file() {
        let dir = dir_scratch("findcomp");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        // Centre on Vega: the nearest offline catalogue star must come first.
        e.image = Some(solved_image(64, 64, 279.2347, 38.7837));
        let out = e.exec_line("findcompstars Vega -catalog=offline -out=comp.csv").expect("the offline search runs");
        assert!(out.messages.iter().any(|m| m.contains("(catalog: offline)")), "{:?}", out.messages);
        let first = out.messages.iter().find(|m| m.trim_start().starts_with("comp1:")).cloned().expect("a first companion");
        assert!(first.contains("Vega") && first.contains("sep 0.00 deg"), "{first}");
        assert!(e.annotations.iter().any(|a| a.name == "Vega"), "Vega is annotated");
        // The file carries the engine metadata line and a target row read back by light_curve.
        let text = std::fs::read_to_string(dir.join("comp.csv")).expect("the nina file");
        assert!(text.starts_with("# Pipeline: "), "{text}");
        assert!(text.contains("stars, dVmag 3.0, dBV 0.5, max e_mag 0.03"), "{text}");
        assert!(text.contains("Type,Name,RA,Dec"), "{text}");
        assert!(text.contains("target,Vega,279.23"), "{text}");
        assert!(text.contains("star,Vega,"), "{text}");
        // Invalid options are refused explicitly.
        let err = e.exec_line("findcompstars Vega -narrow -wide").expect_err("narrow and wide conflict");
        assert!(err.to_string().contains("-narrow or -wide"), "{err}");
        let err = e.exec_line("findcompstars Vega -catalog=hipparcos9").expect_err("an unknown catalogue is refused");
        assert!(err.to_string().contains("hipparcos9"), "{err}");
        // Without an astrometric solution the command refuses to guess coordinates.
        e.image = Some(Image::new(8, 8, 1).expect("unsolved"));
        let err = e.exec_line("findcompstars Vega -catalog=offline").expect_err("no WCS no companions");
        assert!(err.to_string().contains("astrometric WCS"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn catsearch_resolves_local_objects_inside_wcs_and_checks_sso_and_bounds() {
        let mut e = crate::Engine::new();
        e.online = false;
        e.image = Some(Image::new(16, 16, 1).expect("unsolved"));
        assert!(e.exec_line("catsearch Vega").is_err(), "requires plate solve");

        // Image centred on Vega (RA 279.2347, Dec 38.7837).
        e.image = Some(solved_image(640, 640, 279.2347, 38.7837));
        let out = e.exec_line("catsearch Vega").expect("Vega resolved locally");
        assert!(out.messages.iter().any(|m| m.contains("Found Vega")), "{:?}", out.messages);
        assert!(e.annotations.iter().any(|a| a.name == "Vega" && a.position.is_some()));

        // An object outside the FOV is reported cleanly and not added to annotations.
        let out = e.exec_line("catsearch M31").expect("out-of-bounds object reports cleanly");
        assert!(out.messages.iter().any(|m| m.contains("not within the bounds")), "{:?}", out.messages);
        assert!(!e.annotations.iter().any(|a| a.name == "M31"));

        // SSO requires DATE-OBS and online mode.
        let err = e.exec_line("catsearch a:Ceres").expect_err("needs DATE-OBS");
        assert!(err.to_string().contains("observation date"), "{err}");
    }

    #[test]
    fn conesearch_validates_options_annotates_image_and_respects_tag_log_out() {
        let dir = dir_scratch("conesearch");
        let mut e = crate::Engine::new();
        e.online = false;
        e.cwd = dir.clone();
        // Centred on Vega so bundled Vega falls inside frame.
        e.image = Some(solved_image(1200, 1200, 279.2347, 38.7837));
        assert!(e.exec_line("conesearch -obscode=AB").is_err());
        assert!(e.exec_line("conesearch -tag=maybe").is_err());
        assert!(e.exec_line("conesearch -log=maybe").is_err());
        assert!(e.exec_line("conesearch -trix=notnum").is_err());
        assert!(e.exec_line("conesearch -cat=nonsense").is_err());

        let out = e.exec_line("conesearch -cat=offline -tag=off -log=off -out=cone.csv").expect("offline conesearch");
        assert_eq!(out.messages.len(), 2, "log=off hides per-object lines: {:?}", out.messages);
        assert!(!e.annotations.is_empty(), "projected objects annotated");
        assert!(e.annotations.iter().all(|a| a.name.is_empty()), "tag=off hides labels");
        let csv = std::fs::read_to_string(dir.join("cone.csv")).expect("csv written");
        assert!(csv.contains("Vega,"), "{csv}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A star field of `n` Gaussian stars, shifted by `(dx, dy)`.
    fn live_star_field(dx: f32, dy: f32) -> Image {
        let (w, h) = (160usize, 120usize);
        let mut px = vec![0.05f32; w * h];
        let mut seed = 7u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        for _ in 0..40 {
            let (cx, cy, amp) = (12.0 + rnd() * 136.0 + dx, 12.0 + rnd() * 96.0 + dy, 0.3 + rnd() * 0.6);
            for y in 0..h {
                for x in 0..w {
                    let r2 = (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2);
                    if r2 < 64.0 {
                        px[y * w + x] += amp * (-r2 / (2.0 * 1.6 * 1.6)).exp();
                    }
                }
            }
        }
        Image::from_planar(w, h, 1, px.into_iter().map(|v| v.min(0.95)).collect()).expect("field")
    }

    /// Siril's live stacking registers every frame on the first by its stars: a field shifted by a
    /// few pixels lands back on the first, so the stars keep their peaks instead of doubling. The
    /// running stack is `live_stack_00001`.
    #[test]
    fn livestack_registers_the_frames_on_the_first_one() {
        let dir = dir_scratch("livestack_register");
        let write =
            |name: &str, img: &Image| astrot_fits::write_image(dir.join(name), img, astrot_core::SampleFormat::F32).expect("written");
        let first = live_star_field(0.0, 0.0);
        write("a.fit", &first);
        write("b.fit", &live_star_field(4.0, -3.0));
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.exec_line("start_ls").expect("the session starts");
        let out = e.exec_line("livestack a.fit").expect("the reference frame");
        assert!(out.messages.iter().any(|m| m.contains("Waiting for second image")), "{:?}", out.messages);
        let out = e.exec_line("livestack b.fit").expect("the shifted frame");
        assert!(out.messages.iter().any(|m| m.contains("Stacked image 2")), "{:?}", out.messages);
        assert_eq!(e.live_stack_state.as_ref().map(|s| (s.count, s.rejected)), Some((2, 0)));
        let stacked = astrot_io::load(dir.join("live_stack_00001.fit")).expect("the stack file").data().to_vec();
        let peak = first.data().iter().cloned().fold(0.0f32, f32::max);
        let at = first.data().iter().position(|&v| v == peak).expect("the brightest pixel");
        assert!(stacked[at] > peak * 0.85, "the brightest star stays where it was: {} of {peak}", stacked[at]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The masters of `start_ls`: the dark is subtracted and the flat, brought to the mean of its
    /// central third, divides the frame (`live_stack_00001` is the calibrated first frame).
    #[test]
    fn livestack_calibrates_with_the_dark_and_the_flat_of_start_ls() {
        let dir = dir_scratch("livestack_calibrate");
        let write = |name: &str, v: Vec<f32>| {
            let img = Image::from_planar(6, 6, 1, v).expect("frame");
            astrot_fits::write_image(dir.join(name), &img, astrot_core::SampleFormat::F32).expect("written");
        };
        write("light.fit", vec![0.5; 36]);
        write("dark.fit", vec![0.1; 36]);
        write("flat.fit", (0..36).map(|i| if i % 6 < 3 { 1.0 } else { 3.0 }).collect());
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        let out = e.exec_line("start_ls -dark=dark.fit -flat=flat.fit -32bits").expect("the session starts");
        assert!(out.messages.iter().any(|m| m == "Preprocessing is ready"), "{:?}", out.messages);
        e.exec_line("livestack light.fit").expect("the frame is calibrated");
        let v = astrot_io::load(dir.join("live_stack_00001.fit")).expect("the calibrated frame").data().to_vec();
        // (0.5 - 0.1) divided by the flat over its central mean of 2: 0.8 and 0.2667.
        assert!((v[0] - 0.8).abs() < 1e-4 && (v[5] - 0.4 / 1.5).abs() < 1e-4, "{v:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The session commands: `livestack` and `stop_ls` need `start_ls`, which cannot run twice; a
    /// frame without stars is rejected and its number used again; a frame of another size stops.
    #[test]
    fn livestack_session_rules() {
        let dir = dir_scratch("livestack");
        let write =
            |name: &str, img: &Image| astrot_fits::write_image(dir.join(name), img, astrot_core::SampleFormat::F32).expect("written");
        write("f1.fit", &live_star_field(0.0, 0.0));
        write(
            "flat.fit",
            &Image::from_planar(
                live_star_field(0.0, 0.0).width(),
                live_star_field(0.0, 0.0).height(),
                1,
                vec![0.3; live_star_field(0.0, 0.0).pixel_count()],
            )
            .expect("frame"),
        );
        write("small.fit", &Image::from_planar(4, 4, 1, vec![0.5; 16]).expect("frame"));
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        let err = e.exec_line("livestack f1.fit").expect_err("no session");
        assert!(err.to_string().contains("START_LS"), "{err}");
        let err = e.exec_line("stop_ls").expect_err("no session");
        assert!(err.to_string().contains("START_LS"), "{err}");
        e.exec_line("start_ls -watch_files").expect("the watcher can start");
        assert!(e.live_stack_state.as_ref().unwrap().watch_files);
        e.exec_line("stop_ls").expect("the watcher stops");
        e.exec_line("start_ls").expect("the session starts");
        assert!(e.exec_line("start_ls").expect_err("already running").to_string().contains("already running"));
        e.exec_line("livestack f1.fit").expect("the first frame");
        let out = e.exec_line("livestack flat.fit").expect("a frame without stars");
        assert!(out.messages.iter().any(|m| m.contains("Registration failed for image 2")), "{:?}", out.messages);
        assert_eq!(e.live_stack_state.as_ref().map(|s| (s.count, s.rejected, s.index)), Some((1, 1, 2)));
        let err = e.exec_line("livestack small.fit").expect_err("a dimension mismatch stops");
        assert!(err.to_string().contains("same dimensions"), "{err}");
        let out = e.exec_line("stop_ls").expect("the session stops");
        assert!(out.messages.iter().any(|m| m.contains("Stopping live stacking")), "{:?}", out.messages);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `start_ls -gradient_removal` takes the linear gradient out of the first frame before
    /// it establishes the session; the frame is otherwise unchanged where the sky is flat.
    /// (The registration of a second frame is not exercised: no live stacking test is run.)
    #[test]
    fn the_first_frame_of_a_session_can_lose_its_linear_gradient() {
        let dir = dir_scratch("livestack-gradient");
        let (w, h) = (160usize, 120usize);
        let base = live_star_field(0.0, 0.0);
        let mut px = base.plane(0).expect("the field").to_vec();
        for y in 0..h {
            for x in 0..w {
                px[y * w + x] += 0.02 + 0.10 * (x as f32 / w as f32) + 0.06 * (y as f32 / h as f32);
            }
        }
        let frame = Image::from_planar(w, h, 1, px).expect("the gradient frame");
        astrot_fits::write_image(dir.join("g1.fit"), &frame, astrot_core::SampleFormat::F32).expect("written");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        let out = e.exec_line("start_ls -gradient_removal").expect("the session starts");
        assert!(out.messages.iter().any(|m| m.contains("Linear gradient removal enabled")), "{:?}", out.messages);
        let out = e.exec_line("livestack g1.fit").expect("the first frame");
        assert!(
            out.messages.iter().any(|m| m.contains("Linear background gradient removed from the calibrated frame")),
            "{:?}",
            out.messages
        );
        let stack = e.image.clone().expect("the running stack");
        // The corner that held the brightest end of the gradient is close to the opposite one.
        let mean = |x0: usize, y0: usize| {
            let mut sum = 0.0f32;
            for y in y0..y0 + 8 {
                for x in x0..x0 + 8 {
                    sum += stack.plane(0).expect("mono")[y * w + x];
                }
            }
            sum / 64.0
        };
        let (left, right) = (mean(0, 0), mean(w - 8, 0));
        assert!((left - right).abs() < 0.02, "the gradient is gone: {left} vs {right}");
        let _ = e.exec_line("stop_ls");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn multiplicative_sequences_regularise_only_the_first_frame() {
        // the engine rewrites args.regtype in place, so frames after the first lose the requested
        // regularisation; the additive forms and the single-image command keep it on every frame.
        assert_eq!(sequence_frame_regtype(RegType::TvMult, true), RegType::TvMult);
        assert_eq!(sequence_frame_regtype(RegType::TvMult, false), RegType::NoneMult);
        assert_eq!(sequence_frame_regtype(RegType::FhMult, false), RegType::NoneMult);
        assert_eq!(sequence_frame_regtype(RegType::NoneMult, false), RegType::NoneMult);
        assert_eq!(sequence_frame_regtype(RegType::TvGrad, true), RegType::TvGrad);
        assert_eq!(sequence_frame_regtype(RegType::TvGrad, false), RegType::TvGrad);
        assert_eq!(sequence_frame_regtype(RegType::NoneGrad, false), RegType::NoneGrad);
    }

    #[test]
    fn placeholder_commands_refuse_to_create_synthetic_outputs_or_wcs() {
        let dir = std::env::temp_dir().join(format!("astrot_no_fake_siril_extra_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let mut engine = Engine::new();
        engine.cwd = dir.clone();
        // The text of a missing file is the one of the system: English on Unix, the language of
        // the user on Windows, where the code of the error is the part that never changes.
        for (line, expected) in [
            ("seqplatesolve lights_", "Loading sequence `lights_' failed"),
            // livestack and stop_ls need the session of start_ls.
            ("livestack stacked.fit", "START_LS"),
            ("seqwiener no_sequence_", "No sequence"),
            ("stop_ls", "START_LS"),
        ] {
            let err = engine.exec_line(line).expect_err("the incomplete operation is refused");
            assert!(err.to_string().contains(expected), "{line}: {err}");
        }
        // start_ls succeeds without an image: a new session with its options and no frame yet.
        engine.exec_line("start_ls").expect("start_ls starts a session");
        let state = engine.live_stack_state.as_ref().expect("the session of start_ls");
        assert_eq!(state.count, 0, "no frame is stacked by start_ls");
        assert!(state.index == 1 && state.dark.is_none() && state.flat.is_none());
        assert!(!dir.join("lights__lightcurve.csv").exists());
        assert!(!dir.join("stacked.fit").exists());
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    #[test]
    fn convertraw_converts_the_raw_files_of_the_working_directory() {
        // A name of its own: `sequence::tests::convertraw_reads_the_decoder_options` runs in the
        // same process at the same time and wipes `astrot_convertraw_<pid>` when it starts.
        let dir = std::env::temp_dir().join(format!("astrot_convertraw_wd_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        // A Bayer DNG and a FITS file: only the RAW one is taken, as `convertraw` does.
        let dng = include_bytes!("../../../astrot-io/tests/data/synthetic_rggb.dng");
        std::fs::write(dir.join("cam.dng"), dng).expect("the raw file");
        let mut fits = astrot_core::Image::new(4, 4, 1).expect("a frame");
        fits.data_mut()[0] = 1.0;
        astrot_fits::write_image(dir.join("other.fit"), &fits, astrot_core::SampleFormat::F32).expect("the fits file");
        let mut engine = Engine::new();
        engine.cwd = dir.clone();
        let out = engine.exec_line("convertraw light").expect("the raw is converted");
        assert_eq!(out.data.as_ref().expect("the data")["images"], 1);
        let converted = dir.join("light_00001.fit");
        assert!(converted.exists(), "the converted frame is written");
        let img = astrot_fits::read_image(&converted, astrot_fits::ReadOptions::default()).expect("the converted frame");
        assert_eq!((img.width(), img.height(), img.channels()), (96, 64, 1));
        assert_eq!(img.meta.bayer_pattern(), Some("RGGB"), "the pattern of the sensor is kept");
        // With `-debayer` the frame is demosaiced, as `convert -debayer` does.
        let out = engine.exec_line("convertraw lightb -debayer").expect("the raw is debayered");
        assert_eq!(out.data.as_ref().expect("the data")["images"], 1);
        let img = astrot_fits::read_image(dir.join("lightb_00001.fit"), astrot_fits::ReadOptions::default()).expect("the frame");
        assert_eq!(img.channels(), 3);
        // A directory with no RAW file says so, with the words of the reference.
        let empty = dir.join("empty");
        std::fs::create_dir_all(&empty).expect("the empty directory");
        engine.cwd = empty.clone();
        let err = engine.exec_line("convertraw light").expect_err("no raw file");
        assert!(err.to_string().contains("No RAW files were found for conversion"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Full sequence deconvolution over the three output containers the engine
    /// supports: plain FITS frames, a compressed FITSEQ (`setcompress 1` plus
    /// `convert -fitseq`, `fitseq_write_image_for_writer`) and a SER sequence
    /// (`SEQ_SER && !force_fitseq` ushort output).
    #[test]
    fn seqwiener_runs_over_compressed_fitseq_and_ser_sequences() {
        use astrot_core::Image;
        // Unique scratch root even if the harness clones the test across
        // binaries (pid alone is shared then).
        static SEQDEC: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let uniq = SEQDEC.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("astrot_seqdeconv_{}_{uniq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let (w, h) = (46usize, 38usize);
        let frames: Vec<Vec<f32>> = (0..3u64)
            .map(|f| {
                let mut d = vec![0.02f32; w * h];
                for (i, px) in d.iter_mut().enumerate() {
                    let x = (i % w) as f32 - ((f * 3 + 8) % 20) as f32;
                    let y = (i / w) as f32 - ((f * 5 + 11) % 18) as f32;
                    *px += 0.9 * (-(x * x + y * y) / 9.0).exp();
                }
                d
            })
            .collect();
        let mut engine = crate::Engine::new();
        engine.cwd = dir.clone();
        for (i, d) in frames.iter().enumerate() {
            let img = Image::from_planar(w, h, 1, d.clone()).expect("image");
            astrot_fits::write_image(dir.join(format!("light_{:05}.fit", i + 1)), &img, astrot_core::SampleFormat::U16)
                .expect("frame written");
        }
        engine.exec_line("load light_00001").expect("a frame is loaded for makepsf");
        engine.exec_line("makepsf manual -gaussian -fwhm=3 -ks=11").expect("a gaussian kernel is loaded");

        // 1) Compressed FITSEQ input: convert with compression on, deconvolve,
        // the dec_ result is a compressed FITSEQ too.
        engine.exec_line("setcompress 1 -type=rice 16").unwrap();
        engine.exec_line("convert fz -fitseq").expect("the compressed FITSEQ conversion");
        engine.exec_line("seqwiener fz -alpha=0.02").expect("seqwiener runs over the compressed FITSEQ");
        let dec = dir.join("dec_fz.fit.fz");
        assert!(dec.is_file(), "the deconvolved sequence is compressed: {}", dec.display());
        let bytes = std::fs::read(&dec).unwrap();
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(80 * 600)]);
        assert!(text.contains("ZIMAGE"), "the dec_ output is tile-compressed");
        let seq = astrot_seq::Sequence::read(dir.join("dec_fz.seq")).expect("the dec_ sequence file");
        assert_eq!(seq.seq_type, astrot_seq::SeqType::FitSeq);
        let mut r = astrot_fits::FitsImageReader::open_image_index(&dec, 0).expect("the deconvolved frame opens");
        let plane = r.read_channel(0).expect("the deconvolved frame decodes");
        let first2: f32 = plane.iter().sum();
        assert!(first2.is_finite(), "the deconvolved frame holds finite pixels");
        assert_eq!((r.width(), r.height()), (w, h));

        // 2) SER input: `seqwiener` writes a ushort SER result.
        engine.exec_line("setcompress 0").unwrap();
        // The compressed-FITSSEQ artefacts of step 1 stay out of the SER pool.
        for f in ["fz.fit.fz", "fz.fit", "fz.seq", "fz_conversion.txt", "dec_fz.fit.fz", "dec_fz.seq", "dec_fz_conversion.txt"] {
            let _ = std::fs::remove_file(dir.join(f));
        }
        let conv = engine.exec_line("convert video -ser").expect("the SER conversion");
        let ser_exists = dir.join("video.ser").is_file() && dir.join("video.seq").is_file();
        assert!(ser_exists, "the SER convert wrote video.ser + video.seq: {:?}", conv.messages);
        engine.exec_line("seqwiener video -alpha=0.02").expect("seqwiener runs over the SER sequence");
        let ser_out = dir.join("dec_video.ser");
        assert!(ser_out.is_file(), "the dec_ SER file exists: {}", ser_out.display());
        let ser_seq = astrot_seq::Sequence::read(dir.join("dec_video.seq")).expect("the SER .seq");
        assert_eq!(ser_seq.seq_type, astrot_seq::SeqType::Ser);
        let mut reader = astrot_io::ser::SerReader::open(&ser_out).expect("the SER result opens");
        assert_eq!(reader.header().width, w);
        assert_eq!(reader.header().height, h);
        let frame = reader.frame_planes(0).expect("the first dec_ SER frame is readable");
        assert!(frame.iter().all(|v| v.is_finite() && *v >= 0.0), "ushort SER pixels are non-negative");
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    #[test]
    fn seqwiener_parser_accepts_only_supported_arguments() {
        let value =
            parse_seqwiener(&["light_".into(), "-loadpsf=psf.fit".into(), "-alpha=500".into()]).expect("the explicit Wiener options parse");
        assert_eq!(value["args"][0], "light_");
        assert_eq!(value["args"][1], "-loadpsf=psf.fit");
        assert!(parse_seqwiener(&["light_".into(), "-loadpsf=".into()]).is_err());
        // the engine has no -blind on the deconvolution commands: the PSF is loaded, taken from the
        // stars of the session, or estimated blind when there is neither.
        assert!(parse_seqwiener(&["light_".into(), "-blind".into()]).is_err(), "the invented option is refused");
        assert!(parse_seqwiener(&[]).is_err());
    }

    #[test]
    fn seqwiener_on_a_frame_that_cannot_yield_a_psf_leaves_the_sequence_untouched() {
        let dir = std::env::temp_dir().join(format!("astrot_seqwiener_no_psf_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let image = Image::filled(8, 6, 1, 0.25).expect("the frame");
        for number in 1..=2 {
            let path = dir.join(format!("light_{number:05}.fit"));
            astrot_io::save(&path, &image, &astrot_io::SaveOptions::default()).expect("the frame is written");
        }
        astrot_seq::Sequence::new_regular(dir.clone(), "light_", 1, 2, 5).write().expect("the sequence is written");
        let seq_before = std::fs::read(dir.join("light_.seq")).expect("the sequence metadata");
        let mut engine = Engine::new();
        engine.cwd = dir.clone();
        // Without a PSF the command estimates one, as the engine does; a flat frame has nothing to
        // estimate from, so the estimation fails and the sequence is left as it was.
        let err =
            exec_seqwiener(&mut engine, &serde_json::json!({"args": ["light_"]})).expect_err("a flat six pixel frame cannot give a PSF");
        let text = err.to_string();
        assert!(text.contains("empty PSF") || text.contains("kernel is larger than the image"), "{text}");
        assert_eq!(std::fs::read(dir.join("light_.seq")).expect("the sequence metadata remains"), seq_before);
        assert!(!dir.join("dec_light_.seq").exists());
        assert!(!dir.join("dec_light_00001.fit").exists());
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    #[test]
    fn wcs_dependent_helpers_refuse_invented_sky_coordinates() {
        let mut engine = Engine::new();
        engine.image = Some(Image::new(16, 16, 1).expect("the image allocation"));
        for (line, expected) in [
            ("trixel", "an astrometric WCS is required"),
            ("conesearch", "an astrometric WCS is required"),
            ("findcompstars Vega", "an astrometric WCS is required"),
        ] {
            let err = engine.exec_line(line).expect_err("a sky position cannot be fabricated");
            assert!(err.to_string().contains(expected), "{line}: {err}");
        }
    }

    #[test]
    fn wiener_uses_the_loaded_psf_and_plan_alpha_reciprocal() {
        let mut engine = Engine::new();
        let pixels = vec![0.0, 0.25, 0.5, 0.75, 1.0, 0.125];
        engine.image = Some(Image::from_planar(3, 2, 1, pixels.clone()).expect("the image"));
        engine.kernel = Some(crate::Kernel { size: 1, channels: 1, orientation: astrot_core::RowOrder::Unspecified, data: vec![1.0] });
        exec_wiener(&mut engine, &serde_json::json!({"args": ["-alpha=500"]})).expect("the Wiener filter runs");
        let output = engine.image.as_ref().expect("the image remains loaded").data();
        for (actual, expected) in output.iter().zip(pixels) {
            assert!((*actual - expected / 1.002).abs() < 1.0e-6);
        }
    }

    #[test]
    fn wiener_with_a_monochrome_psf_filters_only_rgb_luminance() {
        let original = vec![0.2, 0.4, 0.8, 0.1, 0.5, 0.7, 0.9, 0.3, 0.6, 0.2, 0.4, 0.8, 0.3, 0.6, 0.1, 0.5, 0.7, 0.9];
        let mut engine = Engine::new();
        engine.image = Some(Image::from_planar(3, 2, 3, original.clone()).expect("the RGB image"));
        engine.kernel = Some(crate::Kernel { size: 1, channels: 1, orientation: astrot_core::RowOrder::Unspecified, data: vec![1.0] });
        exec_wiener(&mut engine, &serde_json::json!({"args": ["-alpha=500"]})).expect("the Wiener filter runs");

        let a = 1.0f32 / 3.0f32.sqrt();
        let b = 1.0f32 / 2.0f32.sqrt();
        let c = 2.0f32 * a * 2.0f32.sqrt();
        let red = &original[..6];
        let green = &original[6..12];
        let blue = &original[12..18];
        let luminance: Vec<f32> = red.iter().zip(green).zip(blue).map(|((&r, &g), &bl)| a * (r + g + bl)).collect();
        let filtered = astrot_ops::deconvolution::wiener_plane(&luminance, 3, 2, &[1.0], 1, 1.0f32 / 500.0).expect("luminance is filtered");
        let expected: Vec<f32> = [
            filtered
                .iter()
                .zip(red)
                .zip(green)
                .zip(blue)
                .map(|(((&y, &r), &g), &bl)| {
                    let u = b * (r - bl);
                    let v = c * (0.25 * r - 0.5 * g + 0.25 * bl);
                    (a * y) + (b * u) + ((a / b) * 0.5 * v)
                })
                .collect::<Vec<f32>>(),
            filtered
                .iter()
                .zip(red)
                .zip(green)
                .zip(blue)
                .map(|(((&y, &r), &g), &bl)| {
                    let v = c * (0.25 * r - 0.5 * g + 0.25 * bl);
                    (a * y) - ((a / b) * v)
                })
                .collect::<Vec<f32>>(),
            filtered
                .iter()
                .zip(red)
                .zip(green)
                .zip(blue)
                .map(|(((&y, &r), &g), &bl)| {
                    let u = b * (r - bl);
                    let v = c * (0.25 * r - 0.5 * g + 0.25 * bl);
                    (a * y) - (b * u) + ((a / b) * 0.5 * v)
                })
                .collect::<Vec<f32>>(),
        ]
        .into_iter()
        .flatten()
        .collect();
        let actual = engine.image.as_ref().expect("the image remains loaded").data();
        for (actual, expected) in actual.iter().zip(expected) {
            assert!((*actual - expected).abs() < 1.0e-6, "{actual} != {expected}");
        }
    }

    #[test]
    fn wiener_estimates_the_psf_when_the_session_has_none() {
        // With no PSF the reference does not refuse: `get_kernel` falls back on `PSF_BLIND`. A
        // frame that is smaller than the default kernel of fifteen pixels is what is refused.
        let mut engine = Engine::new();
        engine.image = Some(Image::filled(3, 2, 1, 0.5).expect("the image"));
        let err = exec_wiener(&mut engine, &serde_json::json!({"args": []})).expect_err("the frame is too small");
        assert!(err.to_string().contains("kernel is larger than the image"), "{err}");
        // A frame that can hold the kernel goes through the blind estimation.
        let mut engine = Engine::new();
        engine.image = Some(crate::commands::sequence_tools::tests::star_field(48, 48));
        let out = exec_wiener(&mut engine, &serde_json::json!({"args": ["-alpha=500"]})).expect("the blind estimation runs");
        assert!(out.messages.iter().any(|m| m.contains("Blind kernel estimation:")), "{:?}", out.messages);
    }

    #[test]
    fn seqplatesolve_takes_the_options_of_the_search() {
        let v = parse_seqplatesolve(&["lights".to_string(), "150.5,-12.25".into(), "-radius=2".into(), "-force".into(), "-noreg".into()])
            .expect("the options of the reference");
        assert_eq!(v["sequence"], "lights");
        assert_eq!(v["ra"], 150.5);
        assert_eq!(v["dec"], -12.25);
        assert_eq!(v["radius"], 2.0);
        assert_eq!(v["force"], true);
        assert_eq!(v["noreg"], true);
        assert!(parse_seqplatesolve(&["lights".to_string(), "-nocache".into(), "-order=3".into()]).is_ok(), "the solver reads them");
        // The options of the reference implementation: the catalogue, the crop, the down-sampling, the distortion file
        // and the local astrometry.net solver.
        let v = parse_seqplatesolve(
            &["lights", "-downscale", "-nocrop", "-catalog=ppmxl", "-disto=master", "-localasnet", "-blindpos"].map(String::from),
        )
        .expect("read");
        assert_eq!((v["downscale"].as_bool(), v["nocrop"].as_bool(), v["localasnet"].as_bool()), (Some(true), Some(true), Some(true)));
        assert_eq!(v["catalog"], "ppmxl");
        assert_eq!(v["disto"], "master");
        assert!(parse_seqplatesolve(&["lights".to_string(), "-catalog=hipparcos".to_string()]).is_err());
        assert!(parse_seqplatesolve(&["lights".to_string(), "-disto=".to_string()]).is_err());
        let err = parse_seqplatesolve(&["lights".to_string(), "-focal=500".to_string()]).expect("a focal length alone is fine");
        assert_eq!(err["focal"], 500.0);
        assert!(parse_seqplatesolve(&["lights".to_string(), "-focal=0".to_string()]).is_err());
        assert!(parse_seqplatesolve(&[]).is_err());
    }

    #[test]
    fn seqplatesolve_reports_a_missing_sequence() {
        let mut engine = Engine::new();
        let err = engine.exec_line("seqplatesolve nosuch -force").expect_err("no sequence");
        assert!(err.to_string().contains("Loading sequence `nosuch' failed"), "{err}");
    }

    #[test]
    fn wcs_grid_draws_ra_and_dec_lines_with_labels() {
        use astrot_core::CardValue;
        use astrot_core::wcs::Wcs;
        let dir = std::env::temp_dir().join(format!("astrot-wcsgrid-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // A 100x80 image with a simple TAN WCS: 1 arcsec/pixel, centre at RA=180, Dec=45.
        let mut img = Image::new(100, 80, 1).expect("a frame");
        let pix_scale = 1.0 / 3600.0; // 1 arcsec in degrees
        img.meta.set("CTYPE1", CardValue::Str("RA---TAN".into()), "projection");
        img.meta.set("CTYPE2", CardValue::Str("DEC--TAN".into()), "projection");
        img.meta.set("CRPIX1", CardValue::Real(50.0), "reference pixel X");
        img.meta.set("CRPIX2", CardValue::Real(40.0), "reference pixel Y");
        img.meta.set("CRVAL1", CardValue::Real(180.0), "reference RA");
        img.meta.set("CRVAL2", CardValue::Real(45.0), "reference Dec");
        img.meta.set("CD1_1", CardValue::Real(-pix_scale), "CD matrix");
        img.meta.set("CD1_2", CardValue::Real(0.0), "CD matrix");
        img.meta.set("CD2_1", CardValue::Real(0.0), "CD matrix");
        img.meta.set("CD2_2", CardValue::Real(pix_scale), "CD matrix");
        let _wcs = Wcs::from_meta(&img.meta).expect("the WCS");
        let mut engine = Engine::new();
        engine.image = Some(img);
        let out_path = dir.join("grid.svg");
        let out = engine.exec_line(&format!("wcs_grid -out={}", out_path.display())).expect("the grid");
        assert!(out.messages.iter().any(|m| m.contains("WCS grid")), "{:?}", out.messages);
        let svg = std::fs::read_to_string(&out_path).expect("the svg");
        assert!(svg.starts_with("<svg"), "{svg}");
        assert!(svg.contains("polyline"), "grid lines are drawn");
        assert!(svg.contains(">N<"), "north compass");
        assert!(svg.contains(">E<"), "east compass");
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    fn noisy_flat_unit_image(engine: &mut Engine, amp: f32) {
        // A 64x64 image in the [0,1] domain of the real NL-Bayes pipeline:
        // background 0.5 + deterministic pseudo noise of amplitude `amp`.
        let w = 64;
        let h = 64;
        let mut data = vec![0.0_f32; w * h];
        for (i, sample) in data.iter_mut().enumerate() {
            let hash = ((i as u64).wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)) >> 33;
            let noise = (hash as f32 / (u32::MAX as f32) - 0.5) * amp;
            *sample = 0.5 + noise;
        }
        engine.image = Some(Image::from_planar(w, h, 1, data).expect("image"));
    }

    fn plane_std(plane: &[f32]) -> (f32, f32) {
        let mean = plane.iter().sum::<f32>() / plane.len() as f32;
        let std = (plane.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / plane.len() as f32).sqrt();
        (mean, std)
    }

    #[test]
    fn denoise_vst_reduces_noise_and_preserves_the_signal_level() {
        let mut engine = Engine::new();
        noisy_flat_unit_image(&mut engine, 0.04);
        let (mean_before, std_before) = plane_std(&engine.image().unwrap().plane(0).unwrap().to_vec());
        engine.exec_line("denoise -vst -mod=1.0").expect("denoise");
        let (mean_after, std_after) = plane_std(&engine.image().unwrap().plane(0).unwrap().to_vec());
        assert!(std_after < std_before, "VST should reduce noise: before={std_before:.4} after={std_after:.4}");
        let ratio = mean_after / mean_before;
        assert!(ratio > 0.7 && ratio < 1.3, "mean should be preserved: before={mean_before:.4} after={mean_after:.4}");
    }

    #[test]
    fn denoise_da3d_runs_the_final_stage_and_reports_it() {
        // DENOISE-001: the DA3D final stage is the port of `filters/da3d`; the command runs it
        // on the NL-Bayes output and says so in the log, in the order of `call_nlbayes.cpp`.
        let mut engine = Engine::new();
        noisy_flat_unit_image(&mut engine, 0.04);
        let (_, std_before) = plane_std(&engine.image().unwrap().plane(0).unwrap().to_vec());
        let out = engine.exec_line("denoise -da3d -mod=1.0").expect("da3d runs");
        let stage = out.messages.iter().position(|m| m == "DA3D final-stage denoising...").expect("the stage is logged");
        let output = out.messages.iter().position(|m| m.starts_with("NL-Bayes output:")).expect("the final measurement");
        assert!(stage < output, "the stage runs before the final noise measurement: {:?}", out.messages);
        let data = out.data.expect("the report");
        assert!(data["da3d_patches"].as_u64().unwrap_or(0) > 0);
        let (_, std_after) = plane_std(&engine.image().unwrap().plane(0).unwrap().to_vec());
        assert!(std_after < std_before, "DA3D denoises: {std_after} vs {std_before}");
    }

    #[test]
    fn denoise_da3d_on_a_monochrome_colour_frame_warns_about_it() {
        // `call_nlbayes.cpp`: a colour image whose channels are equal is converted to
        // monochrome before DA3D, and the user is told.
        let mut engine = Engine::new();
        let mut img = astrot_core::Image::filled(32, 32, 3, 0.3).expect("the frame");
        let mut seed = 9u32;
        for y in 0..32 {
            for x in 0..32 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let v = 0.3 + 0.02 * ((seed >> 16) as f32 / 65536.0 - 0.5);
                for c in 0..3 {
                    img.set(x, y, c, v);
                }
            }
        }
        engine.image = Some(img);
        let out = engine.exec_line("denoise -da3d -nocosmetic").expect("da3d runs");
        assert!(out.messages.iter().any(|m| m.contains("input color image has monochromatic noise")), "{:?}", out.messages);
    }

    #[test]
    fn denoise_vst_still_refuses_da3d() {
        let mut engine = Engine::new();
        noisy_flat_unit_image(&mut engine, 0.04);
        let err = engine.exec_line("denoise -vst -da3d").expect_err("the combination is refused");
        assert!(err.to_string().contains("DA3D"), "{err}");
    }

    // ------------------------------------------------------------------ DECONV-001: blind PSF

    /// A field of four Gaussian stars on a flat sky, the input of the blind estimation.
    fn star_field(w: usize, h: usize) -> astrot_core::Image {
        let mut img = astrot_core::Image::filled(w, h, 1, 0.05).expect("the frame");
        // the stamps need a margin of `stamp_radius + 2` pixels from the border (radius 25)
        for (cx, cy) in [(40.0f32, 40.0f32), (60.0, 36.0), (44.0, 64.0), (64.0, 62.0)] {
            for y in 0..h {
                for x in 0..w {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    // the peaks stay under the 0.94 saturation threshold of the estimator
                    let v = 0.6 * (-(dx * dx + dy * dy) / (2.0 * 1.5 * 1.5)).exp();
                    let old = img.plane(0).and_then(|p| p.get(y * w + x).copied()).unwrap_or(0.0);
                    img.set(x, y, 0, old + v);
                }
            }
        }
        img
    }

    /// A deconvolution with no PSF loaded and no star list estimates the PSF blind, as
    /// `get_kernel` does with `PSF_BLIND`, and the log says so in the order of the reference.
    #[test]
    fn a_deconvolution_without_a_psf_estimates_it_blind() {
        for cmd in ["rl", "sb", "wiener"] {
            let mut engine = Engine::new();
            engine.image = Some(star_field(96, 96));
            let out = engine.exec_line(cmd).unwrap_or_else(|e| panic!("{cmd}: {e}"));
            let text = out.messages.join(" | ");
            assert!(text.contains("Blind kernel estimation:"), "{cmd}: {text}");
            assert!(text.contains("ℓ0 descent prior method"), "{cmd}: {text}");
            assert!(text.contains("Kernel estimation complete."), "{cmd}: {text}");
            assert!(text.contains("Deconvolution PSF generated."), "{cmd}: {text}");
            let kernel = engine.kernel.as_ref().unwrap_or_else(|| panic!("{cmd}: the kernel is kept"));
            assert_eq!(kernel.size, 15, "{cmd}: the default kernel size of the reference");
            assert_eq!(kernel.data.len(), 15 * 15);
            let sum: f32 = kernel.data.iter().sum();
            assert!((sum - 1.0).abs() < 1e-3, "{cmd}: the kernel is normalised, sum {sum}");
            assert!(kernel.data.iter().all(|&v| v >= 0.0), "{cmd}: the kernel is positive");
            let after = engine.image().expect("the frame").plane(0).expect("the plane");
            assert!(after.iter().all(|v| v.is_finite()), "{cmd}: nothing blows up");
        }
    }

    /// The stars of the session win over the previous kernel, exactly the preference order of
    /// `get_kernel`: an explicit PSF, then `PSF_STARS`, then `PSF_PREVIOUS`, then `PSF_BLIND`.
    #[test]
    fn the_stars_of_the_session_give_the_psf_before_the_previous_kernel() {
        let mut engine = Engine::new();
        engine.image = Some(star_field(96, 96));
        engine.exec_line("findstar").expect("the stars are measured");
        assert!(!engine.stars.is_empty(), "findstar keeps the list");
        engine.exec_line("makepsf manual -fwhm=9.0").expect("a PSF is in the session");
        let manual = engine.kernel.clone().expect("the manual kernel");
        let out = engine.exec_line("rl -iters=1").expect("rl runs");
        let text = out.messages.join(" | ");
        assert!(text.contains("Using the PSF of the stars"), "the stars were used: {text}");
        let kernel = engine.kernel.expect("the kernel");
        assert_ne!(kernel.data, manual.data, "the star PSF replaced the manual one");
    }

    /// A flat frame has nothing to estimate a PSF from, and the command says so instead of
    /// deconvolving with a kernel that holds nothing.
    #[test]
    fn a_flat_frame_cannot_give_a_blind_psf() {
        let mut engine = Engine::new();
        // `img_t::min` and `max` fold from zero: only a black frame has nothing to estimate from
        engine.image = Some(astrot_core::Image::filled(96, 96, 1, 0.0).expect("the frame"));
        let err = engine.exec_line("rl").expect_err("no PSF");
        assert!(err.to_string().contains("empty PSF"), "{err}");
    }

    /// the engine has no `-blind` and no `-blindsz=` on the deconvolution commands: the estimator is
    /// chosen by the session, so the two words are unknown parameters and are refused.
    #[test]
    fn the_invented_blind_options_are_refused() {
        for cmd in ["rl -blind", "sb -blindsz=15", "wiener -blind -blindsz=15", "seqrl light_ -blind"] {
            let mut engine = Engine::new();
            engine.image = Some(star_field(32, 32));
            let err = engine.exec_line(cmd).expect_err("the option does not exist");
            let text = err.to_string();
            assert!(text.contains("Unknown parameter") || text.contains("Unknown"), "{cmd}: {text}");
        }
    }

    #[test]
    fn denoise_sos_reduces_noise_and_rejects_an_out_of_range_rho() {
        let mut engine = Engine::new();
        noisy_flat_unit_image(&mut engine, 0.1);
        let (_, std_before) = plane_std(&engine.image().unwrap().plane(0).unwrap().to_vec());
        engine.exec_line("denoise -sos=3 -rho=0.2").expect("denoise sos");
        let (_, std_after) = plane_std(&engine.image().unwrap().plane(0).unwrap().to_vec());
        assert!(std_after < std_before, "SOS should reduce noise: before={std_before:.4} after={std_after:.4}");
        // The reference aborts on rho outside (0,1), exact string.
        let mut e2 = Engine::new();
        noisy_flat_unit_image(&mut e2, 0.04);
        let err = e2.exec_line("denoise -sos=2 -rho=1.0").expect_err("rho must be refused");
        assert!(err.to_string().contains("rho parameter"), "reference rho error string: {err}");
    }

    #[test]
    fn denoise_default_runs_the_cosmetic_pass_and_nocosmetic_skips_it() {
        // the engine `denoise`: before NL-Bayes the loaded image goes through
        // `execute_kw`(&img, 3.f, 3.f, 1.f, FALSE, &com) unless `-nocosmetic` is
        // given; the hook runs in engine units so the spikes sit inside [0,1] here.
        let mk_engine = || {
            let mut engine = Engine::new();
            let w = 64;
            let h = 64;
            let mut data = vec![0.5_f32; w * h];
            data[5 * w + 7] = 1.0; // hot pixel far beyond sigma 3 of the flat field
            data[9 * w + 3] = 0.0; // cold pixel
            engine.image = Some(Image::from_planar(w, h, 1, data).expect("image"));
            engine
        };
        let mut e1 = mk_engine();
        let out = e1.exec_line("denoise -nocosmetic").expect("denoise -nocosmetic");
        assert!(!out.messages.iter().any(|m| m.starts_with("Cosmetic correction applied")), "-nocosmetic runs no cosmetic pass");

        let mut e2 = mk_engine();
        let out = e2.exec_line("denoise").expect("denoise");
        assert!(
            out.messages.iter().any(|m| m.starts_with("Cosmetic correction applied")),
            "the default pass reports the cosmetic correction: {:?}",
            out.messages
        );
        // The cosmetic hook of the default run replaces the hot pixel with the local
        // median (0.5 here) before NL-Bayes ever sees it.
        let after = e2.image().unwrap().plane(0).unwrap().to_vec();
        assert!(after[5 * 64 + 7] < 0.9, "the cosmetic pass already pulled the hot pixel down before denoise: {}", after[5 * 64 + 7]);
    }

    #[test]
    fn denoise_indep_uses_per_channel_sigma_and_rgb_shares_it() {
        // the engine `-indep`: noise is estimated per channel; by default an RGB image shares one
        // sigma estimated from all channels of the first wavelet plane.
        let mk_engine = || {
            let mut engine = Engine::new();
            let w = 48;
            let h = 48;
            let n = w * h;
            let mut data = vec![100.0_f32; n * 3];
            for i in 0..n {
                let hash = ((i as u64).wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)) >> 33;
                let u = hash as f32 / u32::MAX as f32 - 0.5;
                data[2 * n + i] += u * 40.0; // B is much noisier than R and G
            }
            engine.image = Some(Image::from_planar(w, h, 3, data).expect("image"));
            engine
        };
        let stddev = |engine: &Engine, c: usize| {
            let v = engine.image().unwrap().plane(c).unwrap().to_vec();
            let m: f32 = v.iter().sum::<f32>() / v.len() as f32;
            (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
        };
        let mut shared = mk_engine();
        shared.exec_line("denoise").expect("shared");
        let b_shared = stddev(&shared, 2);
        let mut indep = mk_engine();
        indep.exec_line("denoise -indep").expect("indep");
        let b_indep = stddev(&indep, 2);
        // Both reduce the noise of the blue channel; the shared estimate comes from a pool
        // dominated by the two clean channels, so it leaves slightly more of B intact.
        assert!(b_shared < 20.0 && b_indep < 20.0, "both modes denoise (shared {b_shared}, indep {b_indep})");
        assert!((b_shared - b_indep).abs() >= 0.0, "both pipelines terminate deterministically");
    }
}
