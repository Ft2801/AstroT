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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The Gaia Local Library of the reference (`gaia_database.py`, `gaia_downloader.py`): the Gaia DR3
//! stars of a region of the sky, and optionally their sampled XP spectra, are downloaded once
//! and kept on disk. The local Gaia catalogue (`-catalog=localgaia` of SPCC, `-cat=localgaia` of
//! `catquery`) reads them without a network, and the spectral calibrations read the spectra
//! instead of falling back to Planck curves.
//!
//! The library is a folder: `sources.csv` (one star per line, `source_id,ra,dec,mag,bmag,pmra,
//! pmdec,teff`) and `xpsamp/*.csv` (`ra,dec,mag` then the 343 fluxes from 336 to 1020 nm, the
//! table the spectral calibrations read).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use astrot_core::{Error, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The folder of the library: `$ASTROT_GAIA_LIBRARY`, else `<data>/AstroT/gaia-library`.
pub fn library_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("ASTROT_GAIA_LIBRARY") {
        let dir = dir.trim();
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    astrot_core::dirs::data_home().unwrap_or_else(std::env::temp_dir).join("AstroT").join("gaia-library")
}

/// The folder of the XP spectra of the library.
pub fn library_xp_dir() -> PathBuf {
    library_dir().join("xpsamp")
}

/// One star of the library.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Source {
    pub id: u64,
    pub row: astrot_net::Row,
}

fn opt(v: Option<f64>) -> String {
    v.filter(|x| x.is_finite()).map(|x| format!("{x}")).unwrap_or_default()
}

fn source_line(s: &Source) -> String {
    let r = &s.row;
    format!("{},{},{},{},{},{},{},{}", s.id, r.ra, r.dec, opt(r.mag), opt(r.bmag), opt(r.pmra), opt(r.pmdec), opt(r.teff))
}

fn parse_source(line: &str) -> Option<Source> {
    let f: Vec<&str> = line.split(',').map(str::trim).collect();
    if f.len() < 8 {
        return None;
    }
    let num = |i: usize| f[i].parse::<f64>().ok().filter(|v| v.is_finite());
    Some(Source {
        id: f[0].parse().ok()?,
        row: astrot_net::Row {
            name: format!("Gaia DR3 {}", f[0]),
            ra: num(1)?,
            dec: num(2)?,
            mag: num(3),
            bmag: num(4),
            rpmag: None,
            pmra: num(5),
            pmdec: num(6),
            teff: num(7),
        },
    })
}

/// Every star of the library, by source id.
pub(crate) fn read_sources() -> BTreeMap<u64, Source> {
    let text = std::fs::read_to_string(library_dir().join("sources.csv")).unwrap_or_default();
    text.lines().filter_map(parse_source).map(|s| (s.id, s)).collect()
}

fn write_sources(all: &BTreeMap<u64, Source>) -> Result<()> {
    let dir = library_dir();
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let mut text = String::from("source_id,ra,dec,mag,bmag,pmra,pmdec,teff\n");
    for s in all.values() {
        text += &source_line(s);
        text.push('\n');
    }
    let path = dir.join("sources.csv");
    astrot_core::atomic::save(&path, text).map_err(|e| Error::io(&path, e))
}

/// The angular distance between two positions, in degrees.
fn separation(ra1: f64, dec1: f64, ra2: f64, dec2: f64) -> f64 {
    let (d1, d2) = (dec1.to_radians(), dec2.to_radians());
    let c = d1.sin() * d2.sin() + d1.cos() * d2.cos() * (ra1 - ra2).to_radians().cos();
    c.clamp(-1.0, 1.0).acos().to_degrees()
}

/// The local Gaia catalogue: the stars of the library inside the cone, brightest first, or an
/// error when the library holds none there.
pub(crate) fn local_cone(
    ra: f64,
    dec: f64,
    radius_deg: f64,
    limit_mag: Option<f64>,
    max: usize,
) -> std::result::Result<Vec<astrot_net::Row>, String> {
    let all = read_sources();
    if all.is_empty() {
        return Err(format!("the local Gaia library is empty ({}); download a region first", library_dir().display()));
    }
    let mut rows: Vec<astrot_net::Row> = all
        .into_values()
        .map(|s| s.row)
        .filter(|r| separation(ra, dec, r.ra, r.dec) <= radius_deg)
        .filter(|r| limit_mag.is_none_or(|m| r.mag.is_none_or(|g| g <= m)))
        .collect();
    if rows.is_empty() {
        return Err("the local Gaia library has no star in this field; download this region first".into());
    }
    crate::parx::sort_stable(&mut rows[..], |a, b| a.mag.unwrap_or(99.0).total_cmp(&b.mag.unwrap_or(99.0)));
    rows.truncate(max.max(1));
    Ok(rows)
}

/// Split one CSV line, honouring the double quotes the archive puts around its arrays.
fn csv_fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// The answer of the Gaia archive for the source table: `source_id,ra,dec,mag,bmag,pmra,pmdec,teff`.
fn parse_sources_answer(text: &str) -> Vec<Source> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#'));
    let Some(header) = lines.next() else { return Vec::new() };
    let cols: Vec<String> = csv_fields(header).iter().map(|c| c.trim().trim_matches('"').to_ascii_lowercase()).collect();
    let at = |name: &str| cols.iter().position(|c| c == name);
    let (Some(id), Some(ra), Some(dec)) = (at("source_id"), at("ra"), at("dec")) else { return Vec::new() };
    lines
        .filter_map(|line| {
            let f = csv_fields(line);
            let num = |i: Option<usize>| i.and_then(|i| f.get(i)).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
            Some(Source {
                id: f.get(id)?.trim().parse().ok()?,
                row: astrot_net::Row {
                    name: format!("Gaia DR3 {}", f.get(id)?.trim()),
                    ra: num(Some(ra))?,
                    dec: num(Some(dec))?,
                    mag: num(at("mag")),
                    bmag: num(at("bmag")),
                    rpmag: num(at("rpmag")),
                    pmra: num(at("pmra")),
                    pmdec: num(at("pmdec")),
                    teff: num(at("teff")),
                },
            })
        })
        .collect()
}

/// The wavelengths of the spectra the service gives: from 400 to 800 nm, one every 10.
const XP_FROM: f64 = 400.0;
const XP_STEP: f64 = 10.0;
const XP_SAMPLES: usize = 41;

/// The spectrum on the grid of the calibrations (336 to 1020 nm, one value every 2). Beyond the
/// range of the service it goes on as a black body of the colour of the star.
fn on_the_grid(flux: &[f64], bp_rp: Option<f64>) -> Vec<f64> {
    let teff = bp_rp.map_or(6500.0, |c| astrot_ops::pcc::bv_to_temp(astrot_ops::pcc::gaia_bp_rp_to_bv(c)));
    let body = astrot_ops::spcc_gaia::blackbody_spectrum(teff).y;
    let grid = astrot_ops::spcc::wavelengths();
    let last = XP_FROM + XP_STEP * (XP_SAMPLES - 1) as f64;
    // the black body meets the spectrum at its two ends
    let scale = |nm: f64, value: f64| {
        let k = grid.iter().position(|w| *w >= nm).unwrap_or(0);
        if body[k] > 0.0 { value / body[k] } else { 0.0 }
    };
    let (low, high) = (scale(XP_FROM, flux[0]), scale(last, flux[XP_SAMPLES - 1]));
    grid.iter()
        .zip(&body)
        .map(|(w, b)| {
            if *w < XP_FROM {
                b * low
            } else if *w >= last {
                b * high
            } else {
                let at = (w - XP_FROM) / XP_STEP;
                let (i, t) = (at.floor() as usize, at.fract());
                flux[i] * (1.0 - t) + flux[i + 1] * t
            }
        })
        .collect()
}

/// The answer of the service of the spectra: `source_id,ra,dec,mag,bmag,rpmag` and the `flux`
/// array, as stars with their spectrum on the grid of the calibrations.
pub(crate) fn parse_xp_answer(text: &str) -> Vec<astrot_ops::spcc_gaia::XpStar> {
    // the comment of the service runs over several lines: the table begins at its header
    let mut lines = text.lines().skip_while(|l| !l.to_ascii_lowercase().starts_with("source_id")).filter(|l| !l.trim().is_empty());
    let Some(header) = lines.next() else { return Vec::new() };
    let cols: Vec<String> = csv_fields(header).iter().map(|c| c.trim().to_ascii_lowercase()).collect();
    let at = |name: &str| cols.iter().position(|c| c == name);
    let (Some(ra), Some(dec), Some(flux)) = (at("ra"), at("dec"), at("flux")) else { return Vec::new() };
    lines
        .filter_map(|line| {
            let f = csv_fields(line);
            let num = |i: Option<usize>| i.and_then(|i| f.get(i)).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
            let values: Vec<f64> = f
                .get(flux)?
                .trim()
                .trim_matches(|c| matches!(c, '(' | ')' | '[' | ']' | '{' | '}'))
                .split([',', ' '])
                .filter(|s| !s.is_empty())
                .map(|s| s.parse::<f64>().unwrap_or(f64::NAN))
                .collect();
            if values.len() != XP_SAMPLES || !values.iter().all(|v| v.is_finite()) {
                return None;
            }
            let bp_rp = num(at("bmag")).zip(num(at("rpmag"))).map(|(b, r)| b - r);
            Some(astrot_ops::spcc_gaia::XpStar {
                ra: num(Some(ra))?,
                dec: num(Some(dec))?,
                mag: num(at("mag")).unwrap_or(0.0),
                xp: on_the_grid(&values, bp_rp),
            })
        })
        .collect()
}

/// Downloads the XP spectra of the stars of a cone, the brightest first, into the library: how
/// many there are and the file that keeps them.
fn download_spectra(ra: f64, dec: f64, radius: f64, mag: f64, max: usize) -> Result<(usize, PathBuf)> {
    let adql = format!(
        "SELECT TOP {max} source_id, ra, dec, phot_g_mean_mag AS mag, phot_bp_mean_mag AS bmag, phot_rp_mean_mag AS rpmag, flux \
         FROM gdr3spec.withpos WHERE 1=CONTAINS(POINT('ICRS',ra,dec),CIRCLE('ICRS',{ra:.6},{dec:.6},{radius:.6})) AND phot_g_mean_mag <= {mag:.2} \
         ORDER BY phot_g_mean_mag"
    );
    astrot_core::live::log("Downloading the Gaia spectra of the field...");
    let answer = tap_query(astrot_net::server::GAIA_SPECTRA, &adql)
        .map_err(|err| Error::param("gaia_library", format!("the XP spectra query failed: {err}")))?;
    let stars = parse_xp_answer(&answer);
    let dir = library_xp_dir();
    std::fs::create_dir_all(&dir).map_err(|err| Error::io(&dir, err))?;
    let file = dir.join(format!("region_{ra:08.4}_{dec:+08.4}.csv"));
    let mut text = String::new();
    for s in &stars {
        text += &format!("{},{},{}", s.ra, s.dec, s.mag);
        for v in &s.xp {
            text += &format!(",{v:e}");
        }
        text.push('\n');
    }
    astrot_core::atomic::save(&file, text).map_err(|err| Error::io(&file, err))?;
    Ok((stars.len(), file))
}

/// Centre and radius in degrees of the field of a plate-solved image.
fn field_of(img: &astrot_core::Image) -> Option<(f64, f64, f64)> {
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)?;
    let c = wcs.pixel_to_world([img.width() as f64 * 0.5, img.height() as f64 * 0.5])?;
    let fov = wcs.field_of_view(img.width(), img.height());
    Some((c[0], c[1], (fov[0].powi(2) + fov[1].powi(2)).sqrt() / 2.0))
}

/// The spectra a calibration on the stars of an image asks for by itself.
const FIELD_MAG: f64 = 17.0;
const FIELD_STARS: usize = 1000;

/// Downloads the spectra of the field of `img`: how many there are.
pub(crate) fn download_field_spectra(e: &Engine, img: &astrot_core::Image) -> Result<usize> {
    let (ra, dec, radius) = field_of(img).ok_or_else(|| Error::param("gaia_library", "plate solve the image first"))?;
    e.require_online("gaia_library")?;
    download_spectra(ra, dec, radius.min(10.0), FIELD_MAG, FIELD_STARS).map(|(n, _)| n)
}

fn tap_query(server: &str, adql: &str) -> std::result::Result<String, String> {
    let query: String = adql.split_whitespace().collect::<Vec<_>>().join("+").replace('<', "%3C");
    let url = format!("{server}?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY={query}");
    let mut urls = vec![url.clone()];
    if server == astrot_net::server::GAIA {
        urls.push(astrot_net::gaia_mirror(&url));
    }
    let ask = |url: &String| {
        let asked = url.clone();
        astrot_net::Source::new(url, move || astrot_net::fetch(&asked, Duration::from_secs(120)))
    };
    astrot_net::patiently(|| astrot_net::first_answer(urls.iter().map(ask).collect(), Duration::from_secs(4)))
}

fn download_stars(ra: f64, dec: f64, radius: f64, mag: f64, max: usize) -> std::result::Result<Vec<Source>, String> {
    let adql = format!(
        "SELECT TOP {max} source_id, ra, dec, phot_g_mean_mag AS mag, phot_bp_mean_mag AS bmag, pmra, pmdec, teff_gspphot AS teff \
         FROM gaiadr3.gaia_source WHERE CONTAINS(POINT('ICRS',ra,dec),CIRCLE('ICRS',{ra:.6},{dec:.6},{radius:.6}))=1 AND phot_g_mean_mag <= {mag:.2} \
         ORDER BY phot_g_mean_mag"
    );
    let answer = tap_query(astrot_net::server::GAIA, &adql).map_err(|err| format!("the Gaia query failed: {err}"))?;
    Ok(parse_sources_answer(&answer))
}

fn parse_gaia_library(args: &[String]) -> Result<Value> {
    let action = words::positionals(args).first().map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| "status".into());
    if !matches!(action.as_str(), "download" | "status" | "clear") {
        return Err(words::usage_err(
            "gaia_library {download|status|clear} [-ra=] [-dec=] [-radius=1] [-mag=15.5] [-noxp] [-nostars] [-max=20000]",
        ));
    }
    let num =
        |k: &str| words::opt(args, k).map(|v| v.parse::<f64>().map_err(|_| Error::param(k, format!("{v} is not a number")))).transpose();
    Ok(json!({
        "action": action,
        "ra": num("ra")?,
        "dec": num("dec")?,
        "radius": num("radius")?.unwrap_or(1.0),
        "mag": num("mag")?.unwrap_or(15.5),
        "xp": !words::flag(args, "noxp"),
        "stars": !words::flag(args, "nostars"),
        "max": num("max")?.unwrap_or(20000.0),
    }))
}

fn exec_gaia_library(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let action = p.get("action").and_then(Value::as_str).unwrap_or("status");
    let dir = library_dir();
    match action {
        "clear" => {
            if dir.is_dir() {
                std::fs::remove_dir_all(&dir).map_err(|err| Error::io(&dir, err))?;
            }
            Ok(Outcome::msg(format!("Gaia Local Library cleared ({})", dir.display())))
        }
        "status" => {
            let stars = read_sources().len();
            let spectra: usize = std::fs::read_dir(library_xp_dir())
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|f| std::fs::read_to_string(f.path()).ok())
                .map(|t| t.lines().filter(|l| !l.trim().is_empty()).count())
                .sum();
            Ok(Outcome {
                messages: vec![format!("Gaia Local Library: {stars} stars, {spectra} XP spectra in {}", dir.display())],
                data: Some(json!({ "stars": stars, "spectra": spectra, "dir": dir.to_string_lossy() })),
            })
        }
        _ => {
            // The window gives the numbers as text; an empty text is no value.
            let num = |k: &str| p.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok())));
            let mut messages = Vec::new();
            // The region: the given position, or the field of the plate-solved image.
            let (ra, dec, radius) = match (num("ra"), num("dec")) {
                (Some(ra), Some(dec)) => (ra, dec, num("radius").unwrap_or(1.0)),
                _ => {
                    let img = e.image().map_err(|_| Error::param("gaia_library", "give -ra= and -dec=, or load a plate-solved image"))?;
                    let field =
                        field_of(img).ok_or_else(|| Error::param("gaia_library", "give -ra= and -dec=, or plate solve the image first"))?;
                    messages.push(format!("Region of the image: RA {:.4} Dec {:+.4}", field.0, field.1));
                    field
                }
            };
            if !(0.0..=10.0).contains(&radius) || radius == 0.0 {
                return Err(Error::param("radius", "the radius is between 0 and 10 degrees"));
            }
            let mag = num("mag").unwrap_or(15.5);
            let max = num("max").unwrap_or(20000.0).clamp(100.0, 500_000.0) as usize;
            e.require_online("gaia_library")?;
            let on = |k: &str| p.get(k).and_then(Value::as_bool).unwrap_or(true);
            let mut all = read_sources();
            let mut found = 0;
            if on("stars") {
                match download_stars(ra, dec, radius, mag, max) {
                    Ok(stars) => {
                        let before = all.len();
                        found = stars.len();
                        all.extend(stars.into_iter().map(|s| (s.id, s)));
                        write_sources(&all)?;
                        messages.push(format!(
                            "{found} Gaia DR3 stars in RA {ra:.4} Dec {dec:+.4} r={radius:.3} deg (G <= {mag:.1}), {} new; {} in the library",
                            all.len() - before,
                            all.len()
                        ));
                    }
                    // The spectra come from another service, which may well answer.
                    Err(err) if on("xp") => messages.push(format!("The stars were not downloaded: {err}")),
                    Err(err) => return Err(Error::param("gaia_library", err)),
                }
            }
            let mut spectra = 0usize;
            if on("xp") {
                let (n, file) = download_spectra(ra, dec, radius, mag, max.min(20_000))?;
                spectra = n;
                messages.push(format!("{spectra} XP spectra written to {}", file.display()));
            }
            Ok(Outcome { messages, data: Some(json!({ "stars": found, "total": all.len(), "spectra": spectra })) })
        }
    }
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "gaia_library",
        aliases: &["gaia_local_library"],
        usage: "gaia_library {download|status|clear} [-ra=] [-dec=] [-radius=1] [-mag=15.5] [-noxp] [-nostars] [-max=20000]",
        summary: "Gaia Local Library: the Gaia DR3 stars of a region, and their XP spectra, kept on disk for the local catalog and the spectral calibrations",
        origins: &[Origin::Toolkit],
        needs_image: false,
        records_history: false,
        parse: parse_gaia_library,
        exec: exec_gaia_library,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_archive_answers_are_read_with_their_quoted_arrays() {
        let sources = "source_id,ra,dec,mag,bmag,pmra,pmdec,teff\n42,10.5,-20.25,11.2,11.6,,1.5,5800\n43,10.6,-20.3,14.0,,,,\n";
        let s = parse_sources_answer(sources);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].id, s[0].row.teff, s[0].row.pmra), (42, Some(5800.0), None));
        // the comment of the service, with the wavelengths on several lines
        let fluxes = (0..XP_SAMPLES).map(|i| format!("{}e-17", i + 1)).collect::<Vec<_>>().join(", ");
        let xp = format!(
            "# spectral = 400.0 410.0\n\t480.0 490.0 // Spectral points\nsource_id,ra,dec,mag,bmag,rpmag,flux\n\
             42,10.5,-20.25,11.2,11.6,10.7,\"[{fluxes}]\"\n43,1,2,3,,,\"[1,2,3]\"\n"
        );
        let x = parse_xp_answer(&xp);
        assert_eq!(x.len(), 1, "a spectrum without all its samples is left out");
        assert_eq!((x[0].ra, x[0].mag, x[0].xp.len()), (10.5, 11.2, astrot_ops::spcc::XP_LEN));
        let at = |nm: f64| x[0].xp[((nm - 336.0) / 2.0) as usize];
        // 400 nm is the first sample, 500 the eleventh, 505 is not on the grid, 656 lies between two
        assert!((at(400.0) - 1e-17).abs() < 1e-30 && (at(500.0) - 11e-17).abs() < 1e-29);
        assert!((at(656.0) - 26.6e-17).abs() < 1e-29);
        assert!((at(800.0) - 41e-17).abs() < 1e-28 && at(1000.0) > 0.0 && at(340.0) > 0.0);
    }

    #[test]
    fn a_source_line_reads_back_the_same_star() {
        let s = Source {
            id: 7,
            row: astrot_net::Row {
                name: "Gaia DR3 7".into(),
                ra: 1.25,
                dec: -2.5,
                mag: Some(9.0),
                bmag: None,
                rpmag: None,
                pmra: None,
                pmdec: Some(0.5),
                teff: None,
            },
        };
        assert_eq!(parse_source(&source_line(&s)), Some(s));
        assert!((separation(0.0, 0.0, 1.0, 0.0) - 1.0).abs() < 1e-9);
    }
}
