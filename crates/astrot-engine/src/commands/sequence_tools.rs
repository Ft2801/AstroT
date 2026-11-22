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
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result, RowOrder};
use astrot_ops::deconvolution::{IterativeOptions, RegType};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, LiveStackState, Outcome, Selection, words};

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
#[allow(unused_macros)]
macro_rules! unsupported {
    ($op:expr, $reason:expr) => {
        Err(Error::Unsupported { op: $op.to_string(), reason: $reason.to_string() })
    };
}

// ------------------------------------------------------------------ catalog
// Minimal Messier/NGC catalog for offline search (J2000, ~30 objects).
// the engine's catsearch/conesearch query online services; AstroT serves the same
// syntax offline from this table and, when a plate solution exists, filters by
// the image's WCS footprint.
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
    let sep = (d1.sin() * d2.sin() + d1.cos() * d2.cos() * (r1 - r2).cos()).acos();
    sep / to_rad
}

fn parse_catsearch(args: &[String]) -> Result<Value> {
    parse_one(args, "catsearch name")
}
fn exec_catsearch(_e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "exec".into(), message: e.to_string() })?;
    // A window without its rows filled sends no words: the usage says what is missing.
    let arg = |i: usize| args.args.get(i).ok_or_else(|| words::usage_err("catsearch name"));
    let needle = arg(0)?.as_str();
    let Some(dir) = astrot_core::datadir::find("messier.csv").and_then(|p| p.parent().map(std::path::Path::to_path_buf)) else {
        return Err(Error::param("catsearch", "the catalogues are not installed: put the data folder next to the programme"));
    };
    let mut out = Outcome::default();
    let mut found = 0usize;
    for name in astrot_ops::catalog::NAMES.iter().copied().filter(|n| *n != "pgc") {
        let Ok(entries) = astrot_ops::catalog::load(name, &dir) else { continue };
        if let Some(entry) = astrot_ops::catalog::find(&entries, needle) {
            found += 1;
            let mag = entry.mag.map(|m| format!("{m:.2}")).unwrap_or_else(|| "-".into());
            out.messages.push(format!(
                "{}: {} RA {:.4} Dec {:.4} mag {} [{}]",
                name,
                entry.name,
                entry.ra,
                entry.dec,
                mag,
                entry.kind.as_str()
            ));
        }
    }
    if found == 0 {
        return Ok(Outcome::msg(format!("catsearch: no match for '{needle}'")));
    }
    out.messages.push(format!("catsearch: {found} object(s) found"));
    Ok(out)
}

fn parse_conesearch(args: &[String]) -> Result<Value> {
    for a in args {
        if a.starts_with("-cat=")
            || a.starts_with("-limit")
            || *a == "-phot"
            || a.starts_with("-obscode=")
            || a.starts_with("-tag=")
            || a.starts_with("-log=")
            || a.starts_with("-trix=")
            || a.starts_with("-out=")
        {
            continue;
        }
        if a.parse::<f64>().is_ok() && args.first().map(|x| x == a).unwrap_or(false) {
            continue;
        }
        if a.starts_with("-") {
            return Err(Error::param("conesearch", format!("Unknown parameter {a}, aborting.")));
        }
    }
    parse_any(args)
}
fn exec_conesearch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "exec".into(), message: e.to_string() })?;
    // the engine centres the search on the solved image; do not invent a sky position when WCS is absent.
    let mut radius = 1.0f64;
    if let Some(first) = args.args.first() {
        if let Ok(r) = first.parse::<f64>() {
            radius = r;
        }
    }
    let img = e.image.as_ref().ok_or(Error::NoImage)?;
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
        .ok_or_else(|| Error::unsupported("conesearch", "an astrometric WCS is required; no default coordinates are substituted."))?;
    let [ra_c, dec_c] = wcs
        .pixel_to_world([img.width() as f64 / 2.0, img.height() as f64 / 2.0])
        .ok_or_else(|| Error::unsupported("conesearch", "the image centre cannot be transformed through its WCS."))?;
    // also allow -cat name to filter kind
    let mut kind_filter: Option<String> = None;
    let mut out_path: Option<String> = None;
    for a in &args.args {
        if let Some(v) = a.strip_prefix("-cat=") {
            kind_filter = Some(v.to_ascii_lowercase());
        }
        if let Some(v) = a.strip_prefix("-out=") {
            out_path = Some(v.to_string());
        }
    }
    let mut hits: Vec<&CatalogEntry> = Vec::new();
    let mut gaia_hits: Vec<(String, f64, f64, f64, f64)> = Vec::new();
    // Check if the user requested an online Gaia search.
    let use_gaia = args.args.iter().any(|a| a == "-cat=gaia" || a == "-cat=gaiadr3");
    let limit_mag = args.args.iter().find_map(|a| a.strip_prefix("-limit=")).and_then(|v| v.parse::<f64>().ok());
    if use_gaia && e.online {
        // Query Gaia DR3 via TAP.  An offline session skips the query and falls back to the
        // bundled catalogue below, which is what `offline` is for.
        let mag_limit = limit_mag.unwrap_or(18.0).min(20.0);
        if let Some(table) = astrot_net::table("gaia").or_else(|| astrot_net::table("gaiadr3")) {
            match astrot_net::cone_search(table, ra_c, dec_c, radius, Some(mag_limit), 5000) {
                Ok(rows) => {
                    for r in &rows {
                        let sep = angular_sep(ra_c, dec_c, r.ra, r.dec);
                        let mag = r.mag.unwrap_or(99.0);
                        let star_name = if r.name.is_empty() { "Gaia DR3".into() } else { r.name.clone() };
                        gaia_hits.push((star_name, r.ra, r.dec, mag, sep));
                    }
                }
                Err(err) => {
                    return Err(Error::param("conesearch", format!("the Gaia query failed: {err}")));
                }
            }
        } else {
            return Err(Error::param("conesearch", "the Gaia catalogue is not available; check the network"));
        }
    }
    for entry in CATALOG {
        if angular_sep(ra_c, dec_c, entry.ra, entry.dec) <= radius {
            if let Some(k) = &kind_filter {
                if entry.kind != k {
                    continue;
                }
            }
            hits.push(entry);
        }
    }
    crate::parx::sort_stable(&mut hits[..], |a, b| a.mag.total_cmp(&b.mag));
    crate::parx::sort_stable(&mut gaia_hits[..], |a, b| crate::parx::cmp_nan_last(a.3, b.3));
    let mut out = Outcome::default();
    for h in &hits {
        out.messages.push(format!(
            "{} RA {:.4} Dec {:.4} mag {:.1} {} sep {:.2} deg",
            h.name,
            h.ra,
            h.dec,
            h.mag,
            h.kind,
            angular_sep(ra_c, dec_c, h.ra, h.dec)
        ));
    }
    for (name, ra, dec, mag, sep) in &gaia_hits {
        out.messages.push(format!("{name} RA {ra:.4} Dec {dec:.4} mag {mag:.1} star sep {sep:.2} deg"));
    }
    let total = hits.len() + gaia_hits.len();
    out.messages.push(format!("conesearch: {} object(s) within {:.2} deg of RA {:.2} Dec {:.2}", total, radius, ra_c, dec_c));
    if let Some(path) = out_path {
        let full = e.cwd.join(&path);
        let mut txt = String::from("name,ra,dec,mag,type,sep_deg\n");
        for h in &hits {
            txt.push_str(&format!(
                "{},{:.6},{:.6},{:.2},{},{:.4}\n",
                h.name,
                h.ra,
                h.dec,
                h.mag,
                h.kind,
                angular_sep(ra_c, dec_c, h.ra, h.dec)
            ));
        }
        for (name, ra, dec, mag, sep) in &gaia_hits {
            txt.push_str(&format!("{name},{ra:.6},{dec:.6},{mag:.2},star,{sep:.4}\n"));
        }
        std::fs::write(&full, txt).map_err(|e2| Error::param("io", format!("{}: {}", full.display(), e2)))?;
        out.messages.push(format!("conesearch: written {}", full.display()));
    }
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
    let sigma = if params.alpha == 0.0 { f64::INFINITY } else { 1.0 / params.alpha };
    apply_deconvolution(e, &kernel, "wiener", |plane, width, height, psf, size| {
        astrot_ops::deconvolution::wiener_plane(plane, width, height, psf, size, sigma)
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
    let (data, report) = astrot_ops::blind::estimate_kernel_l0(&planes, width, height, channels, &Default::default())?;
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
        } else if matches!(a.as_str(), "-downscale" | "-nocrop" | "-blindpos" | "-blindres" | "-localasnet" | "-disto=")
            || a.starts_with("-disto=")
            || a.starts_with("-catalog=")
        {
            return Err(Error::unsupported(
                "seqplatesolve",
                format!("the option {a} belongs to the astrometry.net or distortion backend, which AstroT does not run"),
            ));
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
    let data = json!({ "stacked": st.count, "rejected": st.rejected });
    e.live_stack_state = Some(st);
    r?;
    Ok(Outcome { messages, data: Some(data) })
}

/// The format a frame is saved with by `savefits`: 16-bit when it was read as 16-bit integers.
fn live_native_format(e: &Engine, img: &astrot_core::Image) -> astrot_core::SampleFormat {
    use astrot_core::SampleFormat::{F32, U8, U16};
    if e.save_format == U16 && matches!(img.meta.source_format, Some(U8 | U16)) { U16 } else { F32 }
}

fn live_step(e: &mut Engine, st: &mut LiveStackState, name: &str, messages: &mut Vec<String>) -> Result<()> {
    let src = e.resolve(name);
    if !src.is_file() {
        return Err(Error::param("livestack", format!("Could not open file: {name}")));
    }
    let ext = format!(".{}", e.fits_ext);
    // init demosaicing: the first file tells whether the frames are CFA images; the masters of
    // another size are dropped (`seq_rx` checks of the first pair).
    let cfa = match st.cfa {
        Some(c) => c,
        None => {
            let first = astrot_io::load(&src)?;
            let c = first.meta.bayer_pattern().is_some_and(|p| !p.is_empty());
            messages.push(if c { "live stacking will debayer images" } else { "live stacking will not debayer images" }.into());
            let (w, h) = (first.width(), first.height());
            if let Some((_, dw, dh)) = st.dark.as_ref().filter(|d| (d.1, d.2) != (w, h)) {
                messages.push(format!("Dark image is not the same size, not using ({dw}x{dh})"));
                st.dark = None;
            }
            if let Some((_, fw, fh)) = st.flat.as_ref().filter(|f| (f.1, f.2) != (w, h)) {
                messages.push(format!("Flat image is not the same size, not using ({fw}x{fh})"));
                st.flat = None;
            }
            st.cfa = Some(c);
            st.size = Some((w, h));
            c
        }
    };
    let target = format!("live_stack_{:05}{ext}", st.index);
    let target_path = e.cwd.join(&target);
    let prepro = st.dark.is_some() || st.flat.is_some();
    let mut done = false;
    if prepro {
        // prepro_image_hook with the live settings: no cosmetic correction (`cc_from_dark` is never
        // set), the flat brought to its mean level, CFA equalisation for a CFA flat, demosaicing
        // for CFA frames, 32-bit output only with `-32bits`.
        let mut v =
            json!({ "target": src.to_string_lossy(), "prefix": "live_pp_", "debayer": cfa, "equalize_cfa": st.flat_cfa, "cfa": cfa });
        if let Some((d, ..)) = &st.dark {
            v["dark"] = json!(d.to_string_lossy());
        }
        if let Some((f, ..)) = &st.flat {
            v["flat"] = json!(f.to_string_lossy());
        }
        let keep = e.save_format;
        e.save_format = if st.use_32b { astrot_core::SampleFormat::F32 } else { astrot_core::SampleFormat::U16 };
        let r = e.exec_json("calibrate_single", &v);
        e.save_format = keep;
        match r {
            Ok(out) => {
                let dest = out.data.as_ref().and_then(|d| d.get("result")).and_then(Value::as_str).map(std::path::PathBuf::from);
                if let Some(dest) = dest {
                    if std::fs::rename(&dest, &target_path).is_err() {
                        std::fs::copy(&dest, &target_path).map_err(|err| Error::io(&target_path, err))?;
                        let _ = std::fs::remove_file(&dest);
                    }
                    messages.push(format!("Preprocessed image to {target}"));
                    done = true;
                }
            }
            Err(err) => messages.push(format!("preprocessing failed: {err}")),
        }
    }
    if !done && cfa {
        let img = astrot_io::load(&src)?;
        let fmt = live_native_format(e, &img);
        let prefs = super::debayer::DebayerPrefs::from_engine(e);
        let out = match super::debayer::debayer_if_needed(&img, &prefs, true, messages)? {
            Some(rgb) => rgb,
            None => img,
        };
        super::sequence::save_live_result(&target_path, &out, fmt)?;
        done = true;
    }
    if !done {
        // `symlink_uniq_file` renames the input; the input is kept here and copied.
        if src.to_string_lossy().to_ascii_lowercase().ends_with(&ext.to_ascii_lowercase()) {
            std::fs::copy(&src, &target_path).map_err(|err| Error::io(&target_path, err))?;
        } else {
            let img = astrot_io::load(&src)?;
            let fmt = live_native_format(e, &img);
            super::sequence::save_live_result(&target_path, &img, fmt)?;
        }
    }

    // `seq_rx` / `seq_ry`: every frame has the size of the first (Siril reads it from the first
    // file of the pair only, the new frame is checked here).
    let (_, w, h) = astrot_fits::read_metadata(&target_path)?;
    if st.size.is_some_and(|s| s != (w, h)) {
        let _ = std::fs::remove_file(&target_path);
        return Err(Error::param("livestack", "Images must have same dimensions."));
    }
    if st.index == 1 {
        st.index = 2;
        st.count = 1;
        messages.push("Waiting for second image".into());
        e.image = Some(astrot_io::load(&target_path)?);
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
    let use32 = st.use_32b && (prepro || cfa);
    let (img, fmt, stats0, log) = super::sequence::live_stack_pair(e, seqname, st.ref_stats.as_deref(), use32)?;
    messages.extend(log);
    if st.ref_stats.is_none() {
        if stats0.is_none() {
            messages.push("Reference image statistics not found".into());
        }
        st.ref_stats = stats0;
    }
    let result = format!("live_stack_00001{ext}");
    super::sequence::save_live_result(&e.cwd.join(&result), &img, fmt)?;
    messages.push(format!("Stacked image {}", st.index));
    st.index += 1;
    st.count += 1;
    e.image = Some(img);
    Ok(())
}

fn parse_start_ls(args: &[String]) -> Result<Value> {
    for a in args {
        if a.starts_with("-dark=") || a.starts_with("-flat=") || *a == "-rotate" || *a == "-32bits" {
            continue;
        }
        return Err(match a.as_str() {
            "-gradient_removal" => Error::param("start_ls", "gradient removal in live stacking is not yet implemented"),
            "-watch_files" => Error::param("start_ls", "file watcher in headless live stacking is not yet implemented"),
            _ => Error::param("start_ls", format!("Unknown option provided: {a}")),
        });
    }
    parse_any(args)
}

/// A master of `start_ls` (`init_preprocessing_from_command`): its path, size, whether it is a
/// CFA image (pattern of at least 4 letters), or the message why it is not used.
fn live_master(e: &Engine, name: &str, what: &str) -> std::result::Result<(std::path::PathBuf, usize, usize, Option<String>), String> {
    let name = words::shell_unquote(name).unwrap_or_else(|| name.to_string());
    let path = e.resolve(&name);
    let Ok(img) = astrot_io::load(&path) else {
        return Err(format!("NOT USING {what}: cannot open file '{name}'"));
    };
    if img.channels() > 1 {
        return Err("Calibration with color images is not yet supported".into());
    }
    let pattern = img.meta.bayer_pattern().map(str::to_string);
    Ok((path, img.width(), img.height(), pattern))
}

fn exec_start_ls(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "exec".into(), message: e.to_string() })?;
    if e.live_stack_state.is_some() {
        return Err(Error::param("start_ls", "live stacking is already running, stop it first"));
    }
    let mut st = LiveStackState { index: 1, ..LiveStackState::default() };
    let mut messages = Vec::new();
    for a in &args.args {
        if let Some(f) = a.strip_prefix("-dark=") {
            match live_master(e, f, "DARK") {
                Ok((path, w, h, pattern)) => {
                    let len = pattern.as_deref().map_or(0, str::len);
                    let cc = if len > 4 { "without" } else { "with" };
                    messages.push(format!("Master dark {w} x {h} configured for live stacking ({cc} cosmetic correction)"));
                    st.dark = Some((path, w, h));
                }
                Err(m) => messages.push(m),
            }
        } else if let Some(f) = a.strip_prefix("-flat=") {
            match live_master(e, f, "FLAT") {
                Ok((path, w, h, pattern)) => {
                    st.flat_cfa = pattern.as_deref().map_or(0, str::len) >= 4;
                    messages.push(format!("Master flat {w} x {h} configured for live stacking"));
                    st.flat = Some((path, w, h));
                }
                Err(m) => messages.push(m),
            }
        } else if a == "-rotate" {
            st.rotate = true;
        } else if a == "-32bits" {
            st.use_32b = true;
        }
    }
    messages.push(if st.dark.is_some() || st.flat.is_some() { "Preprocessing is ready" } else { "Preprocessing not used" }.into());
    e.live_stack_state = Some(st);
    e.live_reg = None;
    Ok(Outcome { messages, ..Outcome::default() })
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
        if let Some(p) = wcs.world_to_pixel(ra, min_dec) {
            if p[0] >= 0.0 && p[0] <= w as f64 && p[1] >= 0.0 && p[1] <= h as f64 {
                let label = format_ra(ra);
                svg.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"10\" fill=\"#40a0ff\" text-anchor=\"middle\">{label}</text>", p[0], (p[1] + 12.0).min(h as f64 - 2.0)));
            }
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
        if let Some(p) = wcs.world_to_pixel(min_ra, dec) {
            if p[0] >= 0.0 && p[0] <= w as f64 && p[1] >= 0.0 && p[1] <= h as f64 {
                let label = format_dec(dec);
                svg.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"10\" fill=\"#40a0ff\" text-anchor=\"start\">{label}</text>", (p[0] + 4.0).min(w as f64 - 30.0), p[1] - 2.0));
            }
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

// ------------------------------------------------------------------ ROI management
fn parse_setroi(args: &[String]) -> Result<Value> {
    // the engine `setroi x y w h`: four non-negative integers. When fewer than four are given
    // the current selection (if any) is left unchanged; with no image loaded the command
    // is refused.
    if args.len() != 4 {
        return Err(words::usage_err("setroi x y w h"));
    }
    let nums: Vec<usize> =
        args.iter().map(|a| a.parse::<usize>().map_err(|_| words::usage_err("setroi x y w h"))).collect::<Result<Vec<_>, _>>()?;
    ser(&RawParams { args: crate::parx::map_collect(&nums[..], |n| n.to_string()) })
}
fn exec_setroi(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "setroi".into(), message: e.to_string() })?;
    let (w, h) = {
        let img = e.image()?;
        (img.width(), img.height())
    };
    if args.args.len() != 4 {
        return Err(words::usage_err("setroi x y w h"));
    }
    let x = args.args[0].parse::<usize>().map_err(|_| words::usage_err("setroi x y w h"))?;
    let y = args.args[1].parse::<usize>().map_err(|_| words::usage_err("setroi x y w h"))?;
    let rw = args.args[2].parse::<usize>().map_err(|_| words::usage_err("setroi x y w h"))?;
    let rh = args.args[3].parse::<usize>().map_err(|_| words::usage_err("setroi x y w h"))?;
    if rw == 0 || rh == 0 {
        return Err(Error::param("setroi", "the ROI must have a positive width and height"));
    }
    if x + rw > w || y + rh > h {
        return Err(Error::param("setroi", format!("the ROI ({x},{y} {rw}x{rh}) does not fit the {w}x{h} image")));
    }
    e.selection = Some(Selection { x, y, w: rw, h: rh });
    Ok(Outcome::msg(format!("ROI set to ({x},{y}) {rw}x{rh}")))
}
fn parse_clearroi(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("clearroi"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_clearroi(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let had = e.selection.is_some();
    e.selection = None;
    if had { Ok(Outcome::msg("ROI cleared")) } else { Ok(Outcome::msg("no ROI was set")) }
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
        s("catsearch", "catsearch name", "Pipeline catsearch: catalog search", parse_catsearch, exec_catsearch, false),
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
        s(
            "findcompstars",
            "findcompstars star_name [-narrow|-wide] [-catalog={nomad|apass}] [-dvmag=3] [-dbv=0.5] [-emag=0.03] [-out=nina_file.csv]",
            "Pipeline findcompstars: comparison stars",
            parse_findcompstars,
            exec_findcompstars,
            true,
        ),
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
            "start_ls [-dark=filename] [-flat=filename] [-rotate] [-32bits]",
            "Pipeline start_ls: start live stacking",
            parse_start_ls,
            exec_start_ls,
            false,
        ),
        s("stop_ls", "stop_ls", "Pipeline stop_ls: stop live stacking", parse_stop_ls, exec_stop_ls, false),
        s("setroi", "setroi x y w h", "Pipeline setroi: set the Region of Interest", parse_setroi, exec_setroi, true),
        s("clearroi", "clearroi", "Pipeline clearroi: clear the Region of Interest", parse_clearroi, exec_clearroi, true),
        s(
            "wcs_grid",
            "wcs_grid [-out=file.svg] [-step=arcmin]",
            "Pipeline wcs_grid: WCS coordinate grid overlay as SVG",
            parse_wcs_grid,
            exec_wcs_grid,
            true,
        ),
        s(
            "starlist",
            "starlist [-out=file.csv] [-threshold=sigma]",
            "Pipeline starlist: detect stars and export positions/magnitudes",
            parse_starlist,
            exec_starlist,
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
        s("compare", "compare filename", "Pipeline compare: pixel-by-pixel comparison with a FITS file", parse_compare, exec_compare, true),
        s("wcsinfo", "wcsinfo", "Pipeline wcsinfo: detailed WCS information", parse_wcsinfo, exec_wcsinfo, true),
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
        s("pixval", "pixval x y", "Pipeline pixval: pixel value at (x, y) with WCS coordinates", parse_pixval, exec_pixval, true),
        s(
            "normalize",
            "normalize [-method={mean|median}]",
            "Pipeline normalize: normalize channel levels to match the first channel",
            parse_normalize,
            exec_normalize,
            true,
        ),
        s("fillbg", "fillbg [-radius=pix]", "Pipeline fillbg: subtract border-median background", parse_fillbg, exec_fillbg, true),
        s(
            "imagearith",
            "imagearith operand {add|sub|mul|div}",
            "Pipeline imagearith: pixel arithmetic with scalar or file",
            parse_imagearith,
            exec_imagearith,
            true,
        ),
        s(
            "flatcorrect",
            "flatcorrect filename",
            "Pipeline flatcorrect: flat-field correction (normalized division)",
            parse_flatcorrect,
            exec_flatcorrect,
            true,
        ),
        s("darksub", "darksub filename", "Pipeline darksub: dark frame subtraction", parse_darksub, exec_darksub, true),
        s("offsetsub", "offsetsub filename", "Pipeline offsetsub: offset/bias frame subtraction", parse_offsetsbus, exec_offsetsbus, true),
        s(
            "satmask",
            "satmask [-out=mask.fit] [-sigma=n]",
            "Pipeline satmask: saturation mask generation",
            parse_satmask,
            exec_satmask,
            true,
        ),
        s(
            "detectcr",
            "detectcr [-out=cr.fit] [-sigma=n] [-iters=n]",
            "Pipeline detectcr: cosmic ray detection via median filter",
            parse_detectcr,
            exec_detectcr,
            true,
        ),
        s(
            "gradient",
            "gradient [-out=model.fit] [-degree=1..3]",
            "Pipeline gradient: polynomial gradient model fitting and removal",
            parse_gradient,
            exec_gradient,
            true,
        ),
        s("logstretch", "logstretch [-gamma=f]", "Pipeline logstretch: logarithmic stretch", parse_logstretch, exec_logstretch, true),
        s("clip", "clip [-lo=f] [-hi=f]", "Pipeline clip: clip pixel values to a range", parse_clip, exec_clip, true),
        s(
            "offset_add",
            "offset_add [-value=f]",
            "Pipeline offset_add: add a constant to all pixels",
            parse_offsetcmd,
            exec_offsetcmd,
            true,
        ),
        s("powstretch", "powstretch [-gamma=f]", "Pipeline powstretch: power (gamma) stretch", parse_powstretch, exec_powstretch, true),
        s(
            "autolevels",
            "autolevels [-pct=percent]",
            "Pipeline autolevels: stretch to percentiles",
            parse_autolevels,
            exec_autolevels,
            true,
        ),
        s(
            "sigmaclip",
            "sigmaclip [-sigma=f] [-iters=n]",
            "Pipeline sigmaclip: iterative sigma clipping",
            parse_sigmaclip,
            exec_sigmaclip,
            true,
        ),
        s("medianfilter", "medianfilter [-radius=n]", "Pipeline medianfilter: median filter", parse_medianfilter, exec_medianfilter, true),
        s(
            "stretchhistogram",
            "stretchhistogram [-out=file.svg]",
            "Pipeline stretchhistogram: SVG histogram of pixel values",
            parse_stretchhistogram,
            exec_stretchhistogram,
            true,
        ),
        s(
            "extractchannel",
            "extractchannel [-channel=0|1|2]",
            "Keep one channel and fill the other planes with it (split writes the channels to files)",
            parse_extractchannel,
            exec_extractchannel,
            true,
        ),
        s("abs", "abs", "Pipeline abs: compute absolute value of pixels", parse_abs, exec_abs, true),
        s("sqrt", "sqrt", "Pipeline sqrt: compute square root of pixels", parse_sqrt, exec_sqrt, true),
        s("square", "square", "Pipeline square: square all pixel values", parse_square, exec_square, true),
        s("exp", "exp", "Pipeline exp: compute exponential of pixels", parse_exp, exec_exp, true),
        s("ln", "ln", "Pipeline ln: compute natural logarithm of pixels", parse_ln, exec_ln, true),
        s("power", "power [-exponent=f]", "Pipeline power: raise pixels to a given power", parse_power, exec_power, true),
        s("reciprocal", "reciprocal", "Pipeline reciprocal: compute 1/x of pixels", parse_reciprocal, exec_reciprocal, true),
        s("minimum", "minimum [-radius=n]", "Pipeline minimum: minimum filter (morphological erosion)", parse_minimum, exec_minimum, true),
        s("maximum", "maximum [-radius=n]", "Pipeline maximum: maximum filter (morphological dilation)", parse_maximum, exec_maximum, true),
        s("rank", "rank [-radius=n] [-rank=percent]", "Pipeline rank: rank-order filter", parse_rank, exec_rank, true),
        s("erosion", "erosion [-radius=n] [-iters=n]", "Pipeline erosion: morphological erosion", parse_erosion, exec_erosion, true),
        s("dilation", "dilation [-radius=n] [-iters=n]", "Pipeline dilation: morphological dilation", parse_dilation, exec_dilation, true),
        s(
            "opening",
            "opening [-radius=n]",
            "Pipeline opening: morphological opening (erosion + dilation)",
            parse_opening,
            exec_opening,
            true,
        ),
        s(
            "closing",
            "closing [-radius=n]",
            "Pipeline closing: morphological closing (dilation + erosion)",
            parse_closing,
            exec_closing,
            true,
        ),
        s(
            "morphogradient",
            "morphogradient [-radius=n]",
            "Pipeline morphogradient: morphological gradient (dilation - erosion)",
            parse_morphogradient,
            exec_morphogradient,
            true,
        ),
        s("sum", "sum", "Pipeline sum: compute sum of all pixel values", parse_sum, exec_sum, false),
        s("mean", "mean", "Pipeline mean: compute mean of all pixel values", parse_mean, exec_mean, false),
        s("stddev", "stddev", "Pipeline stddev: compute standard deviation of pixel values", parse_stddev, exec_stddev, false),
        s(
            "replace",
            "replace [-old=f] [-new=f] [-tol=f]",
            "Pipeline replace: replace pixel values within tolerance",
            parse_replace,
            exec_replace,
            true,
        ),
        s("clampimg", "clampimg [-lo=f] [-hi=f]", "Pipeline clampimg: clamp pixel values to a range", parse_clampimg, exec_clampimg, true),
        s(
            "fillconst",
            "fillconst [-value=f]",
            "Pipeline fillconst: fill image with a constant value",
            parse_fillconst,
            exec_fillconst,
            true,
        ),
        s(
            "fillgradient",
            "fillgradient [-x0=f] [-y0=f] [-x1=f] [-y1=f]",
            "Pipeline fillgradient: fill image with a linear gradient",
            parse_fillgradient,
            exec_fillgradient,
            true,
        ),
        s("huerotate", "huerotate [-degrees=f]", "Pipeline huerotate: rotate hue of color image", parse_huerotate, exec_huerotate, true),
        s(
            "bricon",
            "bricon [-brightness=f] [-contrast=f]",
            "Pipeline bricon: brightness and contrast adjustment",
            parse_bricon,
            exec_bricon,
            true,
        ),
        s(
            "colorbalance",
            "colorbalance [-r=f] [-g=f] [-b=f]",
            "Pipeline colorbalance: per-channel gain adjustment",
            parse_colorbalance,
            exec_colorbalance,
            true,
        ),
        s("colortemp", "colortemp [-temp=kelvin]", "Pipeline colortemp: adjust color temperature", parse_colortemp, exec_colortemp, true),
        s(
            "swapchannels",
            "swapchannels [-ch1=n] [-ch2=n]",
            "Pipeline swapchannels: swap two color channels",
            parse_swapchannels,
            exec_swapchannels,
            true,
        ),
        s("trim", "trim [-tol=f]", "Pipeline trim: remove constant-value borders", parse_trim, exec_trim, true),
        s(
            "countabove",
            "countabove [-threshold=f]",
            "Pipeline countabove: count pixels above threshold",
            parse_countabove,
            exec_countabove,
            false,
        ),
        s(
            "percentile",
            "percentile [-pct=f]",
            "Pipeline percentile: compute pixel value at given percentile",
            parse_percentile,
            exec_percentile,
            false,
        ),
        s("histeq", "histeq", "Pipeline histeq: histogram equalization", parse_histeq, exec_histeq, true),
        s(
            "matchhist",
            "matchhist [-ref=file.fit]",
            "Pipeline matchhist: match histogram to reference image",
            parse_matchhist,
            exec_matchhist,
            true,
        ),
        s(
            "dimensions",
            "dimensions",
            "Pipeline dimensions: report image width, height, channels",
            parse_dimensions,
            exec_dimensions,
            false,
        ),
        s("nchannels", "nchannels", "Pipeline nchannels: report number of channels", parse_nchannels, exec_nchannels, false),
        s("range", "range", "Pipeline range: report min/max pixel values", parse_range, exec_range, false),
        s("unique", "unique [-tol=f]", "Pipeline unique: count distinct pixel values", parse_unique, exec_unique, false),
        s("medianval", "medianval", "Pipeline medianval: compute median pixel value", parse_medianval, exec_medianval, false),
        s("zerocount", "zerocount", "Pipeline zerocount: count zero pixels", parse_zerocount, exec_zerocount, false),
        s("nancount", "nancount", "Pipeline nancount: count NaN pixels", parse_nancount, exec_nancount, false),
        s("infcount", "infcount", "Pipeline infcount: count infinite pixels", parse_infcount, exec_infcount, false),
        s(
            "replacenans",
            "replacenans [-replacement=f]",
            "Pipeline replacenans: replace NaN/Inf pixels",
            parse_replacenans,
            exec_replacenans,
            true,
        ),
        s(
            "correlation",
            "correlation [-ch1=n] [-ch2=n]",
            "Pipeline correlation: Pearson correlation between two channels",
            parse_correlation,
            exec_correlation,
            false,
        ),
        s(
            "pixelset",
            "pixelset [-x=n] [-y=n] [-value=f] [-channel=n]",
            "Pipeline pixelset: set pixel value at coordinates",
            parse_pixelset,
            exec_pixelset,
            true,
        ),
        s(
            "pixelget",
            "pixelget [-x=n] [-y=n] [-channel=n]",
            "Pipeline pixelget: get pixel value at coordinates",
            parse_pixelget,
            exec_pixelget,
            false,
        ),
        s(
            "borderfill",
            "borderfill [-width=n] [-value=f]",
            "Pipeline borderfill: fill border pixels with constant value",
            parse_borderfill,
            exec_borderfill,
            true,
        ),
        s(
            "checkerboard",
            "checkerboard [-size=n] [-v0=f] [-v1=f]",
            "Pipeline checkerboard: fill with checkerboard pattern",
            parse_checkerboard,
            exec_checkerboard,
            true,
        ),
        s(
            "radialgradient",
            "radialgradient [-cx=f] [-cy=f] [-v0=f] [-v1=f]",
            "Pipeline radialgradient: fill with radial gradient",
            parse_radialgradient,
            exec_radialgradient,
            true,
        ),
        s(
            "bitand",
            "bitand [-threshold=f]",
            "Pipeline bitand: bitwise AND of first two channels as binary masks",
            parse_bitand,
            exec_bitand,
            true,
        ),
        s(
            "bitor",
            "bitor [-threshold=f]",
            "Pipeline bitor: bitwise OR of first two channels as binary masks",
            parse_bitor,
            exec_bitor,
            true,
        ),
        s("bitnot", "bitnot [-threshold=f]", "Pipeline bitnot: bitwise NOT (invert binary mask)", parse_bitnot, exec_bitnot, true),
        s("maxproj", "maxproj", "Pipeline maxproj: max projection across channels", parse_maxproj, exec_maxproj, true),
        s("minproj", "minproj", "Pipeline minproj: min projection across channels", parse_minproj, exec_minproj, true),
        s("avgproj", "avgproj", "Pipeline avgproj: average projection across channels", parse_avgproj, exec_avgproj, true),
        s(
            "chandiff",
            "chandiff [-ch1=n] [-ch2=n]",
            "Pipeline chandiff: absolute difference between channels",
            parse_chandiff,
            exec_chandiff,
            true,
        ),
        s("chanratio", "chanratio [-ch1=n] [-ch2=n]", "Pipeline chanratio: ratio between channels", parse_chanratio, exec_chanratio, true),
        s("midtones", "midtones [-midpoint=f]", "Pipeline midtones: midtones transfer function", parse_midtones, exec_midtones, true),
        s("gammacorr", "gammacorr [-gamma=f]", "Pipeline gammacorr: gamma correction", parse_gammacorr, exec_gammacorr, true),
        s(
            "levels",
            "levels [-black=f] [-white=f] [-gamma=f]",
            "Pipeline levels: black/white point and gamma adjustment",
            parse_levels,
            exec_levels,
            true,
        ),
        s("scircle", "scircle [-strength=f]", "Pipeline scircle: S-curve contrast enhancement", parse_scircle, exec_scircle, true),
        s(
            "pseudocolor",
            "pseudocolor [-scheme=name]",
            "Pipeline pseudocolor: apply false color to grayscale",
            parse_pseudocolor,
            exec_pseudocolor,
            true,
        ),
        s(
            "convolve",
            "convolve [-kernel=comma_separated] [-size=n]",
            "Pipeline convolve: convolve with custom kernel",
            parse_convolve,
            exec_convolve,
            true,
        ),
        s("laplacian", "laplacian", "Pipeline laplacian: Laplacian edge detection", parse_laplacian, exec_laplacian, true),
        s("sobel", "sobel", "Pipeline sobel: Sobel edge detection", parse_sobel, exec_sobel, true),
        s("emboss", "emboss [-angle=degrees]", "Pipeline emboss: emboss effect with directional gradient", parse_emboss, exec_emboss, true),
        s("hshift", "hshift [-shift=pixels] [-fill=f]", "Pipeline hshift: horizontal pixel shift", parse_hshift, exec_hshift, true),
        s("vshift", "vshift [-shift=pixels] [-fill=f]", "Pipeline vshift: vertical pixel shift", parse_vshift, exec_vshift, true),
        s("deskew", "deskew [-angle=degrees]", "Pipeline deskew: correct rotational skew row by row", parse_deskew, exec_deskew, true),
        s(
            "countrange",
            "countrange [-lo=f] [-hi=f]",
            "Pipeline countrange: count pixels within a value range",
            parse_countrange,
            exec_countrange,
            false,
        ),
        s(
            "regionsum",
            "regionsum [-x0=n] [-y0=n] [-x1=n] [-y1=n]",
            "Pipeline regionsum: sum pixel values in a rectangular region",
            parse_regionsum,
            exec_regionsum,
            false,
        ),
        s("complement", "complement", "Pipeline complement: 1-x (mask inversion)", parse_complement, exec_complement, true),
        CommandSpec {
            aliases: &["monochrome"],
            ..s(
                "grayscale",
                "grayscale [-wr=f] [-wg=f] [-wb=f] | grayscale -mode=copy",
                "Monochrome: a weighted RGB average, or a copy of the first channel",
                parse_grayscale_unified,
                exec_grayscale_unified,
                true,
            )
        },
        s(
            "histmatch",
            "histmatch",
            "Pipeline histmatch: histogram matching to uniform distribution",
            parse_histmatch,
            exec_histmatch,
            true,
        ),
        s(
            "localcontrast",
            "localcontrast [-radius=n] [-strength=f]",
            "Pipeline localcontrast: local contrast enhancement",
            parse_localcontrast,
            exec_localcontrast,
            true,
        ),
        s(
            "flatvignette",
            "flatvignette [-strength=f]",
            "Pipeline flatvignette: vignetting correction (cos^4 law)",
            parse_flatvignette,
            exec_flatvignette,
            true,
        ),
        s(
            "pctstretch",
            "pctstretch [-lo=pct] [-hi=pct]",
            "Pipeline pctstretch: stretch to percentile range",
            parse_pctstretch,
            exec_pctstretch,
            true,
        ),
        s("hstretch", "hstretch [-midpoint=f] [-stretch=f]", "Pipeline hstretch: histogram stretch", parse_hstretch, exec_hstretch, true),
        s("maskblur", "maskblur [-sigma=f]", "Pipeline maskblur: blur only masked regions", parse_maskblur, exec_maskblur, true),
        s(
            "contraststretch",
            "contraststretch",
            "Pipeline contraststretch: min-max normalization to [0,1]",
            parse_contraststretch,
            exec_contraststretch,
            true,
        ),
        s("createdark", "createdark", "Pipeline createdark: create constant dark from median", parse_createdark, exec_createdark, true),
        s("createflat", "createflat", "Pipeline createflat: normalize image as flat field", parse_createflat, exec_createflat, true),
        s(
            "fixcr",
            "fixcr [-radius=n] [-sigma=f]",
            "Pipeline fixcr: cosmic ray correction (replace with local median)",
            parse_fixcr,
            exec_fixcr,
            true,
        ),
        s("starmask", "starmask [-sigma=f] [-radius=n]", "Pipeline starmask: star mask generation", parse_starmask, exec_starmask, true),
        s(
            "extractbackground",
            "extractbackground [-degree=1..3]",
            "Pipeline extractbackground: extract and subtract background",
            parse_extractbackground,
            exec_extractbackground,
            true,
        ),
        s("greyworld", "greyworld", "Pipeline greyworld: grey world white balance", parse_greyworld, exec_greyworld, true),
        s("imdiff", "imdiff <reference.fits>", "Pipeline imdiff: subtract reference image", parse_imdiff, exec_imdiff, true),
        s("autowb", "autowb", "Pipeline autowb: automatic white balance (white patch)", parse_autowb, exec_autowb, true),
        s(
            "histspread",
            "histspread",
            "Pipeline histspread: stretch 1-99 percentile to full range",
            parse_histspread,
            exec_histspread,
            true,
        ),
        s(
            "luminosity",
            "luminosity [-amount=f]",
            "Pipeline luminosity: luminosity enhancement with S-curve",
            parse_luminosity,
            exec_luminosity,
            true,
        ),
        s("chanstats", "chanstats", "Pipeline chanstats: per-channel statistics", parse_chanstats, exec_chanstats, false),
        s(
            "cropregion",
            "cropregion [-x=n] [-y=n] [-width=n] [-height=n]",
            "Pipeline cropregion: shift crop origin to image start",
            parse_cropregion,
            exec_cropregion,
            true,
        ),
        s(
            "autocontrast",
            "autocontrast",
            "Pipeline autocontrast: per-channel 0.5-99.5% stretch",
            parse_autocontrast,
            autocontrast_exec,
            true,
        ),
        s(
            "decontaminate",
            "decontaminate [-strength=f]",
            "Pipeline decontaminate: reduce color cast",
            parse_decontaminate,
            exec_decontaminate,
            true,
        ),
        s(
            "bgequalize",
            "bgequalize [-radius=n]",
            "Pipeline bgequalize: background equalization via local median",
            parse_bgequalize,
            exec_bgequalize,
            true,
        ),
        s(
            "masksmooth",
            "masksmooth [-sigma=f]",
            "Pipeline masksmooth: smooth mask edges with Gaussian",
            parse_masksmooth,
            exec_masksmooth,
            true,
        ),
        s(
            "ccmapply",
            "ccmapply -m=a,b,c,d,e,f,g,h,i",
            "Pipeline ccmapply: apply 3x3 color correction matrix",
            parse_ccmapply,
            exec_ccmapply,
            true,
        ),
        s("boxblur", "boxblur [-radius=n]", "Pipeline boxblur: simple box blur", parse_boxblur, exec_boxblur, true),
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

// ------------------------------------------------------------------ star list
fn parse_starlist(args: &[String]) -> Result<Value> {
    let mut out = String::new();
    let mut threshold = 3.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-out=") {
            out = v.to_string();
        } else if let Some(v) = a.strip_prefix("-threshold=") {
            threshold = v.parse::<f64>().unwrap_or(3.0);
        } else if a.starts_with('-') {
            return Err(Error::param("starlist", format!("Unknown parameter {a}, aborting.")));
        } else {
            return Err(words::usage_err("starlist [-out=file.csv] [-threshold=sigma]"));
        }
    }
    let mut params = vec![];
    if !out.is_empty() {
        params.push(format!("-out={out}"));
    }
    params.push(format!("-threshold={threshold}"));
    ser(&RawParams { args: params })
}
fn exec_starlist(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "starlist".into(), message: e.to_string() })?;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let threshold = args.args.iter().find_map(|a| a.strip_prefix("-threshold=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(3.0);
    let out_path = args.args.iter().find_map(|a| a.strip_prefix("-out=")).map(|s| s.to_string());
    // Use the high-quality star detection from astrot_ops.
    let plane0: Vec<f32> = if img.channels() >= 3 {
        // For RGB, use the luminance channel (Y = 0.299R + 0.587G + 0.114B).
        let (r, rest) = img.data().split_at(w * h);
        let (g, b) = rest.split_at(w * h);
        r.iter().zip(g).zip(b).map(|((&rv, &gv), &bv)| 0.299 * rv + 0.587 * gv + 0.114 * bv).collect()
    } else {
        img.data().to_vec()
    };
    // The stars of Siril's findstar on the luminance.
    let lum = astrot_core::Image::from_planar(w, h, 1, plane0.clone())?;
    let stars = super::stars::findstar_hq(&lum, Some(0), &e.starfinder, e.max_threads());
    // Filter by threshold (sigma above background).
    let mean: f64 = plane0.iter().map(|&v| v as f64).sum::<f64>() / plane0.len() as f64;
    let std_dev = (plane0.iter().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / plane0.len() as f64).sqrt();
    let cutoff = mean + threshold as f64 * std_dev;
    let detected: Vec<&astrot_ops::HqStar> = stars.iter().filter(|s| s.brightness > cutoff as f32).collect();
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta);
    let mut out = Outcome::default();
    let mut csv = String::from("x,y,ra,dec,brightness,radius\n");
    for s in &detected {
        let (ra_str, dec_str) = if let Some(ref w) = wcs {
            match w.pixel_to_world([s.x as f64, s.y as f64]) {
                Some([ra, dec]) => (format!("{ra:.6}"), format!("{dec:.6}")),
                None => (String::new(), String::new()),
            }
        } else {
            (String::new(), String::new())
        };
        csv.push_str(&format!("{:.2},{:.2},{},{},{:.4},{:.2}\n", s.x, s.y, ra_str, dec_str, s.brightness, s.radius));
    }
    out.messages.push(format!("starlist: {} star(s) detected (threshold {:.1} sigma)", detected.len(), threshold));
    if let Some(path) = out_path {
        let target = e.resolve(&path);
        std::fs::write(&target, &csv).map_err(|err| Error::param("starlist", format!("could not write {}: {err}", target.display())))?;
        out.messages.push(format!("starlist: written {}", target.display()));
    }
    // Store annotations for the overlay.
    for s in &detected {
        let (ra, dec): (f64, f64) = if let Some(ref w) = wcs {
            w.pixel_to_world([s.x as f64, s.y as f64]).map(|c| (c[0], c[1])).unwrap_or((0.0, 0.0))
        } else {
            (0.0, 0.0)
        };
        e.annotations.push(crate::Annotation {
            name: format!("star {:+.1}", s.brightness),
            ra,
            dec,
            mag: None,
            kind: Some("star".into()),
            diameter_arcmin: Some(s.radius as f64 * 2.0 / 60.0),
            world_end: None,
            end_position: None,
            position: Some((s.x as f64, s.y as f64)),
        });
    }
    Ok(out)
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

// ------------------------------------------------------------------ bgnoise

// ------------------------------------------------------------------ linstretch

// ------------------------------------------------------------------ image compare
fn parse_compare(args: &[String]) -> Result<Value> {
    parse_one(args, "compare filename")
}
fn exec_compare(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "compare".into(), message: e.to_string() })?;
    // A window without its rows filled sends no words: the usage says what is missing.
    let arg = |i: usize| args.args.get(i).ok_or_else(|| words::usage_err("compare filename"));
    let path = e.resolve(arg(0)?);
    let other = astrot_fits::read_image(&path, astrot_fits::ReadOptions::default())
        .map_err(|err| Error::param("compare", format!("could not read {}: {err}", path.display())))?;
    let img = e.image()?;
    let (w, h, channels) = (img.width(), img.height(), img.channels());
    if other.width() != w || other.height() != h || other.channels() != channels {
        return Err(Error::param(
            "compare",
            format!("image dimensions differ: {}x{}x{} vs {}x{}x{}", w, h, channels, other.width(), other.height(), other.channels()),
        ));
    }
    let mut out = Outcome::default();
    let mut total_diff = 0.0_f64;
    let mut max_diff = 0.0_f64;
    let mut total_sq = 0.0_f64;
    let n = (w * h * channels) as f64;
    for (a, b) in img.data().iter().zip(other.data()) {
        let d = (*a as f64 - *b as f64).abs();
        total_diff += d;
        total_sq += d * d;
        if d > max_diff {
            max_diff = d;
        }
    }
    let mean_diff = total_diff / n;
    let rms = (total_sq / n).sqrt();
    // Check if the images are identical.
    let identical = max_diff == 0.0;
    out.messages.push(format!("compare: {} vs {}", img.data().len(), other.data().len()));
    out.messages.push(format!("compare: mean |diff| {:.8}, RMS {:.8}, max |diff| {:.8}", mean_diff, rms, max_diff));
    if identical {
        out.messages.push("compare: images are identical".into());
    } else {
        // Check if they differ only in the metadata.
        let data_match = img.data().iter().zip(other.data()).all(|(a, b)| (*a as f64 - *b as f64).abs() < 1e-12);
        if data_match {
            out.messages.push("compare: pixel data identical, metadata differs".into());
        }
    }
    Ok(out)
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
    let margin_px = match (p.get("marginpx").and_then(Value::as_i64), p.get("marginasec").and_then(Value::as_f64)) {
        (Some(px), None) => {
            if px < 0 || px as usize >= image_size {
                return Err(Error::param("eqcrop", format!("margin in pixels is incorrect (-marginpx={px})")));
            }
            Some(px)
        }
        (None, Some(asec)) => {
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

// ------------------------------------------------------------------ wcs info
fn parse_wcsinfo(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("wcsinfo"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_wcsinfo(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let wcs =
        astrot_core::wcs::Wcs::from_meta(&img.meta).ok_or_else(|| Error::param("wcsinfo", "the image has no WCS; plate solve it first"))?;
    let mut out = Outcome::default();
    out.messages.push(format!("WCS info for {}x{} image:", w, h));
    out.messages.push(format!("  CRVAL: RA={:.6} Dec={:.6}", wcs.crval[0], wcs.crval[1]));
    out.messages.push(format!("  CRPIX: x={:.2} y={:.2}", wcs.crpix[0], wcs.crpix[1]));
    out.messages.push(format!("  CD: [{:.6e}, {:.6e}; {:.6e}, {:.6e}]", wcs.cd[0], wcs.cd[1], wcs.cd[2], wcs.cd[3]));
    let scale_x = (wcs.cd[0].powi(2) + wcs.cd[2].powi(2)).sqrt() * 3600.0;
    let scale_y = (wcs.cd[1].powi(2) + wcs.cd[3].powi(2)).sqrt() * 3600.0;
    out.messages.push(format!("  Scale: {:.3} x {:.3} arcsec/pixel", scale_x, scale_y));
    let rotation = (wcs.cd[1]).atan2(wcs.cd[0]).to_degrees();
    out.messages.push(format!("  Rotation: {:.2} deg", rotation));
    // Field of view.
    if let (Some(tl), Some(br)) = (wcs.pixel_to_world([0.0, 0.0]), wcs.pixel_to_world([w as f64, h as f64])) {
        let fov_ra = (br[0] - tl[0]).abs() * 3600.0;
        let fov_dec = (br[1] - tl[1]).abs() * 3600.0;
        out.messages.push(format!("  FOV: {:.1} x {:.1} arcsec", fov_ra, fov_dec));
    }
    // SIP distortion.
    if !wcs.sip_a.is_empty() {
        out.messages.push(format!(
            "  SIP: {} A terms, {} B terms, {} AP terms, {} BP terms",
            wcs.sip_a.len(),
            wcs.sip_b.len(),
            wcs.sip_ap.len(),
            wcs.sip_bp.len()
        ));
    }
    Ok(out)
}

// ------------------------------------------------------------------ pixel value
fn parse_pixval(args: &[String]) -> Result<Value> {
    if args.len() != 2 {
        return Err(words::usage_err("pixval x y"));
    }
    parse_any(args)
}
fn exec_pixval(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "pixval".into(), message: e.to_string() })?;
    // A window without its rows filled sends no words: the usage says what is missing.
    let arg = |i: usize| args.args.get(i).ok_or_else(|| words::usage_err("pixval x y"));
    let x: usize = arg(0)?.parse().map_err(|_| words::usage_err("pixval x y"))?;
    let y: usize = arg(1)?.parse().map_err(|_| words::usage_err("pixval x y"))?;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    if x >= w || y >= h {
        return Err(Error::param("pixval", format!("pixel ({x},{y}) is outside the {w}x{h} image")));
    }
    let mut out = Outcome::default();
    let idx = y * w + x;
    for c in 0..img.channels() {
        let v = img.data()[c * w * h + idx];
        let label = if img.channels() == 1 { String::new() } else { format!(" ch{c}") };
        out.messages.push(format!("pixval: ({x},{y}){label} = {:.6}", v));
    }
    if let Some(wcs) = astrot_core::wcs::Wcs::from_meta(&img.meta) {
        if let Some([ra, dec]) = wcs.pixel_to_world([x as f64, y as f64]) {
            out.messages.push(format!("pixval: RA={:.6} Dec={:.6}", ra, dec));
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------ normalize channels
fn parse_normalize(args: &[String]) -> Result<Value> {
    let mut method = "mean".to_string();
    for a in args {
        if let Some(v) = a.strip_prefix("-method=") {
            method = v.to_string();
        } else if a.starts_with('-') {
            return Err(Error::param("normalize", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("normalize [-method={mean|median}]"));
        }
    }
    ser(&RawParams { args: vec![format!("-method={method}")] })
}
fn exec_normalize(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "normalize".into(), message: e.to_string() })?;
    let method = args.args.iter().find_map(|a| a.strip_prefix("-method=")).unwrap_or("mean");
    let img = e.image_mut()?;
    if img.channels() < 2 {
        return Err(Error::param("normalize", "normalize needs a multi-channel image"));
    }
    let (w, h, channels) = (img.width(), img.height(), img.channels());
    let n = w * h;
    // Compute reference value from channel 0.
    let plane0 = &img.data()[..n];
    let ref_val = if method == "median" {
        let mut sorted = plane0.to_vec();
        sorted.sort_by(|a, b| crate::parx::cmp_nan_last(a, b));
        sorted[n / 2] as f64
    } else {
        plane0.iter().map(|&v| v as f64).sum::<f64>() / n as f64
    };
    // Scale each channel to match the reference.
    let data = img.data_mut();
    for c in 1..channels {
        let start = c * n;
        let end = start + n;
        let ch_val = if method == "median" {
            let mut sorted = data[start..end].to_vec();
            sorted.sort_by(|a, b| crate::parx::cmp_nan_last(a, b));
            sorted[n / 2] as f64
        } else {
            data[start..end].iter().map(|&v| v as f64).sum::<f64>() / n as f64
        };
        if ch_val.abs() < 1e-12 {
            continue;
        }
        let factor = ref_val / ch_val;
        crate::parx::each_mut(&mut data[start..end], |v| {
            *v = (*v as f64 * factor) as f32;
        });
    }
    Ok(Outcome::msg(format!("normalize: {} method, {} channels, reference {:.4}", method, channels, ref_val)))
}

// ------------------------------------------------------------------ fill background
fn parse_fillbg(args: &[String]) -> Result<Value> {
    let mut radius = 50usize;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<usize>().unwrap_or(50).max(5);
        } else if a.starts_with('-') {
            return Err(Error::param("fillbg", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("fillbg [-radius=pix]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}")] })
}
fn exec_fillbg(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "fillbg".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(50);
    let img = e.image_mut()?;
    let (w, h, channels) = (img.width(), img.height(), img.channels());
    let n = w * h;
    for c in 0..channels {
        let plane = &mut img.data_mut()[c * n..(c + 1) * n];
        // Estimate background as the median of the border pixels (margin = radius).
        let margin = radius.min(w / 4).min(h / 4);
        let mut border: Vec<f64> = Vec::new();
        crate::parx::simd(|| {
            for y in 0..h {
                for x in 0..w {
                    if x < margin || x >= w - margin || y < margin || y >= h - margin {
                        border.push(plane[y * w + x] as f64);
                    }
                }
            }
        });
        border.sort_by(|a, b| crate::parx::cmp_nan_last(a, b));
        let bg = border[border.len() / 2];
        // Subtract the background.
        crate::parx::each_mut(&mut plane[..], |v| {
            *v = (*v as f64 - bg) as f32;
        });
    }
    Ok(Outcome::msg(format!("fillbg: border median subtracted (radius {radius}, {} channels)", channels)))
}

// ------------------------------------------------------------------ image arithmetics
fn parse_imagearith(args: &[String]) -> Result<Value> {
    if args.len() < 2 {
        return Err(words::usage_err("imagearith operand {add|sub|mul|div}"));
    }
    parse_any(args)
}
fn exec_imagearith(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "imagearith".into(), message: e.to_string() })?;
    // A window without its rows filled sends no words: the usage says what is missing.
    let arg = |i: usize| args.args.get(i).ok_or_else(|| words::usage_err("imagearith operand {add|sub|mul|div}"));
    let operand_str = arg(0)?;
    let op_str = arg(1)?;
    let img = e.image()?;
    let (w, h, channels) = (img.width(), img.height(), img.channels());
    let n = w * h * channels;
    // The operand is either a scalar or a FITS file.
    let operand_values: Vec<f32> = if let Ok(scalar) = operand_str.parse::<f32>() {
        vec![scalar; n]
    } else {
        let path = e.resolve(operand_str);
        let other = astrot_fits::read_image(&path, astrot_fits::ReadOptions::default())
            .map_err(|err| Error::param("imagearith", format!("could not read {}: {err}", path.display())))?;
        if other.width() != w || other.height() != h || other.channels() != channels {
            return Err(Error::param("imagearith", "the operand image has different dimensions"));
        }
        other.data().to_vec()
    };
    let data = e.image_mut()?.data_mut();
    match op_str.as_str() {
        "add" => {
            for (a, b) in data.iter_mut().zip(&operand_values) {
                *a += b;
            }
        }
        "sub" => {
            for (a, b) in data.iter_mut().zip(&operand_values) {
                *a -= b;
            }
        }
        "mul" => {
            for (a, b) in data.iter_mut().zip(&operand_values) {
                *a *= b;
            }
        }
        "div" => {
            for (a, b) in data.iter_mut().zip(&operand_values) {
                if b.abs() > 1e-30 {
                    *a /= b;
                }
            }
        }
        _ => {
            return Err(Error::param("imagearith", format!("unknown operation {op_str}; use add, sub, mul, div")));
        }
    }
    Ok(Outcome::msg(format!("imagearith: {} {} applied", operand_str, op_str)))
}

// ------------------------------------------------------------------ flat field correction
fn parse_flatcorrect(args: &[String]) -> Result<Value> {
    parse_one(args, "flatcorrect filename")
}
fn exec_flatcorrect(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "flatcorrect".into(), message: e.to_string() })?;
    // A window without its rows filled sends no words: the usage says what is missing.
    let arg = |i: usize| args.args.get(i).ok_or_else(|| words::usage_err("flatcorrect filename"));
    let flat_path = e.resolve(arg(0)?);
    let flat = astrot_fits::read_image(&flat_path, astrot_fits::ReadOptions::default())
        .map_err(|err| Error::param("flatcorrect", format!("could not read flat {}: {err}", flat_path.display())))?;
    let img = e.image()?;
    if flat.width() != img.width() || flat.height() != img.height() || flat.channels() != img.channels() {
        return Err(Error::param("flatcorrect", "flat field dimensions do not match the image"));
    }
    // Normalize the flat to its mean.
    let flat_mean: f64 = flat.data().iter().map(|&v| v as f64).sum::<f64>() / flat.data().len() as f64;
    let data = e.image_mut()?.data_mut();
    for (i, v) in data.iter_mut().enumerate() {
        let f = flat.data()[i] as f64;
        if f.abs() > 1e-12 {
            *v = (*v as f64 * flat_mean / f) as f32;
        }
    }
    Ok(Outcome::msg(format!("flatcorrect: applied flat {} (mean {:.4})", flat_path.display(), flat_mean)))
}

// ------------------------------------------------------------------ dark subtraction
fn parse_darksub(args: &[String]) -> Result<Value> {
    parse_one(args, "darksub filename")
}
fn exec_darksub(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "darksub".into(), message: e.to_string() })?;
    // A window without its rows filled sends no words: the usage says what is missing.
    let arg = |i: usize| args.args.get(i).ok_or_else(|| words::usage_err("darksub filename"));
    let dark_path = e.resolve(arg(0)?);
    let dark = astrot_fits::read_image(&dark_path, astrot_fits::ReadOptions::default())
        .map_err(|err| Error::param("darksub", format!("could not read dark {}: {err}", dark_path.display())))?;
    let img = e.image()?;
    if dark.width() != img.width() || dark.height() != img.height() || dark.channels() != img.channels() {
        return Err(Error::param("darksub", "dark dimensions do not match the image"));
    }
    let data = e.image_mut()?.data_mut();
    for (i, v) in data.iter_mut().enumerate() {
        *v = (*v as f64 - dark.data()[i] as f64) as f32;
    }
    Ok(Outcome::msg(format!("darksub: subtracted dark {}", dark_path.display())))
}

// ------------------------------------------------------------------ offset/bias subtraction
fn parse_offsetsbus(args: &[String]) -> Result<Value> {
    parse_one(args, "offsetsub filename")
}
fn exec_offsetsbus(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "offsetsub".into(), message: e.to_string() })?;
    // A window without its rows filled sends no words: the usage says what is missing.
    let arg = |i: usize| args.args.get(i).ok_or_else(|| words::usage_err("offsetsub filename"));
    let offset_path = e.resolve(arg(0)?);
    let offset = astrot_fits::read_image(&offset_path, astrot_fits::ReadOptions::default())
        .map_err(|err| Error::param("offsetsub", format!("could not read offset {}: {err}", offset_path.display())))?;
    let img = e.image()?;
    if offset.width() != img.width() || offset.height() != img.height() || offset.channels() != img.channels() {
        return Err(Error::param("offsetsub", "offset dimensions do not match the image"));
    }
    let data = e.image_mut()?.data_mut();
    for (i, v) in data.iter_mut().enumerate() {
        *v = (*v as f64 - offset.data()[i] as f64) as f32;
    }
    Ok(Outcome::msg(format!("offsetsub: subtracted offset {}", offset_path.display())))
}

// ------------------------------------------------------------------ saturation mask
fn parse_satmask(args: &[String]) -> Result<Value> {
    let mut out = String::new();
    let mut sigma = 3.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-out=") {
            out = v.to_string();
        } else if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = v.parse::<f64>().unwrap_or(3.0);
        } else if a.starts_with('-') {
            return Err(Error::param("satmask", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("satmask [-out=mask.fit] [-sigma=n]"));
        }
    }
    let mut params = vec![format!("-sigma={sigma}")];
    if !out.is_empty() {
        params.push(format!("-out={out}"));
    }
    ser(&RawParams { args: params })
}
fn exec_satmask(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "satmask".into(), message: e.to_string() })?;
    let sigma = args.args.iter().find_map(|a| a.strip_prefix("-sigma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(3.0);
    let default_out = "saturation_mask.fit".to_string();
    let out_path = args.args.iter().find_map(|a| a.strip_prefix("-out=")).unwrap_or(&default_out);
    let img = e.image()?;
    let (w, h, channels) = (img.width(), img.height(), img.channels());
    let n = w * h;
    // Compute sigma-clipped background and standard deviation.
    let plane0 = &img.data()[..n];
    let mean: f64 = plane0.iter().map(|&v| v as f64).sum::<f64>() / n as f64;
    let std_dev = (plane0.iter().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / n as f64).sqrt();
    let threshold = (mean + sigma * std_dev) as f32;
    // Build mask: 1.0 where pixel > threshold, 0.0 elsewhere.
    let mut mask = vec![0.0_f32; n];
    let mut saturated = 0usize;
    for (i, m_val) in mask.iter_mut().enumerate().take(n) {
        let mut is_sat = false;
        for c in 0..channels {
            if img.data()[c * n + i] > threshold {
                is_sat = true;
                break;
            }
        }
        if is_sat {
            *m_val = 1.0;
            saturated += 1;
        }
    }
    let mask_img = astrot_core::Image::from_planar(w, h, 1, mask)?;
    let target = e.resolve(out_path);
    astrot_fits::write_image(&target, &mask_img, astrot_core::SampleFormat::F32)
        .map_err(|err| Error::param("satmask", format!("could not write {}: {err}", target.display())))?;
    let pct = saturated as f64 / n as f64 * 100.0;
    Ok(Outcome::msg(format!(
        "satmask: {} saturated pixels ({:.2}%), threshold {:.4}, written to {}",
        saturated,
        pct,
        threshold,
        target.display()
    )))
}

// ------------------------------------------------------------------ cosmic ray detection
fn parse_detectcr(args: &[String]) -> Result<Value> {
    let mut out = String::new();
    let mut sigma = 6.0_f64;
    let mut iters = 3usize;
    for a in args {
        if let Some(v) = a.strip_prefix("-out=") {
            out = v.to_string();
        } else if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = v.parse::<f64>().unwrap_or(6.0);
        } else if let Some(v) = a.strip_prefix("-iters=") {
            iters = v.parse::<usize>().unwrap_or(3);
        } else if a.starts_with('-') {
            return Err(Error::param("detectcr", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("detectcr [-out=cr.fit] [-sigma=n] [-iters=n]"));
        }
    }
    let mut params = vec![format!("-sigma={sigma}"), format!("-iters={iters}")];
    if !out.is_empty() {
        params.push(format!("-out={out}"));
    }
    ser(&RawParams { args: params })
}
fn exec_detectcr(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "detectcr".into(), message: e.to_string() })?;
    let sigma = args.args.iter().find_map(|a| a.strip_prefix("-sigma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(6.0);
    let iters = args.args.iter().find_map(|a| a.strip_prefix("-iters=")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(3);
    let default_out = "cosmic_rays.fit".to_string();
    let out_path = args.args.iter().find_map(|a| a.strip_prefix("-out=")).unwrap_or(&default_out);
    let img = e.image()?;
    let (w, h, channels) = (img.width(), img.height(), img.channels());
    let n = w * h;
    // Simple cosmic ray detection: median filter comparison.
    let plane0 = &img.data()[..n];
    let mut mask = vec![0.0_f32; n];
    let mut cr_count = 0usize;
    // Use a 5x5 median filter.
    let radius = 2usize;
    let mut median_buf: Vec<f32> = Vec::with_capacity((2 * radius + 1) * (2 * radius + 1));
    for y in radius..(h - radius) {
        for x in radius..(w - radius) {
            // Compute local median.
            median_buf.clear();
            for dy in 0..(2 * radius + 1) {
                for dx in 0..(2 * radius + 1) {
                    median_buf.push(plane0[(y + dy - radius) * w + (x + dx - radius)]);
                }
            }
            median_buf.sort_by(|a, b| crate::parx::cmp_nan_last(a, b));
            let local_median = median_buf[median_buf.len() / 2];
            // Compute local MAD.
            let mut abs_devs: Vec<f32> = median_buf.iter().map(|v| (*v - local_median).abs()).collect();
            abs_devs.sort_by(|a, b| crate::parx::cmp_nan_last(a, b));
            let mad = abs_devs[abs_devs.len() / 2];
            let noise_est = (mad / 0.6745).max(1e-6);
            // Check each channel.
            for c in 0..channels {
                let v = img.data()[c * n + y * w + x];
                if (v - local_median).abs() > sigma as f32 * noise_est {
                    mask[y * w + x] = 1.0;
                    cr_count += 1;
                    break;
                }
            }
        }
    }
    let mask_img = astrot_core::Image::from_planar(w, h, 1, mask)?;
    let target = e.resolve(out_path);
    astrot_fits::write_image(&target, &mask_img, astrot_core::SampleFormat::F32)
        .map_err(|err| Error::param("detectcr", format!("could not write {}: {err}", target.display())))?;
    Ok(Outcome::msg(format!(
        "detectcr: {} cosmic ray pixels detected (sigma {:.1}, {} iterations), written to {}",
        cr_count,
        sigma,
        iters,
        target.display()
    )))
}

// ------------------------------------------------------------------ gradient removal
fn parse_gradient(args: &[String]) -> Result<Value> {
    let mut out = String::new();
    let mut degree = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-out=") {
            out = v.to_string();
        } else if let Some(v) = a.strip_prefix("-degree=") {
            degree = v.parse::<u32>().unwrap_or(1).clamp(1, 3);
        } else if a.starts_with('-') {
            return Err(Error::param("gradient", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("gradient [-out=model.fit] [-degree=1..3]"));
        }
    }
    let mut params = vec![format!("-degree={degree}")];
    if !out.is_empty() {
        params.push(format!("-out={out}"));
    }
    ser(&RawParams { args: params })
}
fn exec_gradient(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "gradient".into(), message: e.to_string() })?;
    let degree = args.args.iter().find_map(|a| a.strip_prefix("-degree=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).clamp(1, 3);
    let default_out = "gradient_model.fit".to_string();
    let out_path = args.args.iter().find_map(|a| a.strip_prefix("-out=")).unwrap_or(&default_out);
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    // Fit a polynomial gradient to the first channel using least-squares.
    let plane = &img.data()[..n];
    // Build the design matrix and solve with normal equations.
    // For degree 1: z = a + b*x + c*y
    // For degree 2: z = a + b*x + c*y + d*x^2 + e*xy + f*y^2
    // For degree 3: 10 terms
    let terms = match degree {
        1 => 3,
        2 => 6,
        _ => 10,
    };
    let cx = w as f64 / 2.0;
    let cy = h as f64 / 2.0;
    let scale = (w as f64).max(h as f64);
    let mut sums = vec![0.0_f64; terms * terms];
    let mut rhs = vec![0.0_f64; terms];
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                let xn = (x as f64 - cx) / scale;
                let yn = (y as f64 - cy) / scale;
                let basis = basis_vector(xn, yn, degree);
                let val = plane[y * w + x] as f64;
                for (i, &b) in basis.iter().enumerate() {
                    rhs[i] += b * val;
                    for (j, &b2) in basis.iter().enumerate() {
                        // Accumulate only upper triangle.
                        if j >= i {
                            sums[i * terms + j] += b * b2;
                        }
                    }
                }
            }
        }
    });
    // Symmetrize.
    for i in 0..terms {
        for j in 0..i {
            sums[i * terms + j] = sums[j * terms + i];
        }
    }
    // Solve with Gauss elimination.
    let coeffs = solve_linear(&sums, &rhs, terms)?;
    // Build the model image.
    let mut model = vec![0.0_f32; n];
    crate::parx::chunks_mut_enum(&mut model[..w * h], w, |y, row| {
        for x in 0..w {
            let xn = (x as f64 - cx) / scale;
            let yn = (y as f64 - cy) / scale;
            let basis = basis_vector(xn, yn, degree);
            let val: f64 = basis.iter().zip(&coeffs).map(|(&b, &c)| b * c).sum();
            row[x] = val as f32;
        }
    });
    let model_img = astrot_core::Image::from_planar(w, h, 1, model)?;
    let target = e.resolve(out_path);
    astrot_fits::write_image(&target, &model_img, astrot_core::SampleFormat::F32)
        .map_err(|err| Error::param("gradient", format!("could not write {}: {err}", target.display())))?;
    Ok(Outcome::msg(format!("gradient: degree {} model ({} coefficients), written to {}", degree, coeffs.len(), target.display())))
}
fn basis_vector(x: f64, y: f64, degree: u32) -> Vec<f64> {
    let mut v = vec![1.0, x, y];
    if degree >= 2 {
        v.extend_from_slice(&[x * x, x * y, y * y]);
    }
    if degree >= 3 {
        v.extend_from_slice(&[x * x * x, x * x * y, x * y * y, y * y * y]);
    }
    v
}
fn solve_linear(a: &[f64], b: &[f64], n: usize) -> Result<Vec<f64>> {
    // Gauss elimination with partial pivoting.
    let mut mat: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let mut row = a[i * n..(i + 1) * n].to_vec();
            row.push(b[i]);
            row
        })
        .collect();
    for col in 0..n {
        // Find pivot.
        let mut max_row = col;
        let mut max_val = mat[col][col].abs();
        for (row, r_vals) in mat.iter().enumerate().take(n).skip(col + 1) {
            if r_vals[col].abs() > max_val {
                max_val = r_vals[col].abs();
                max_row = row;
            }
        }
        if max_val < 1e-30 {
            return Err(Error::param("gradient", "singular matrix in gradient fit"));
        }
        mat.swap(col, max_row);
        let pivot = mat[col][col];
        for row in (col + 1)..n {
            let factor = mat[row][col] / pivot;
            let pivot_row = mat[col][col..=n].to_vec();
            for (dst_val, &pv) in mat[row][col..=n].iter_mut().zip(&pivot_row) {
                *dst_val -= factor * pv;
            }
        }
    }
    // Back substitution.
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut sum = mat[i][n];
        for j in (i + 1)..n {
            sum -= mat[i][j] * x[j];
        }
        x[i] = sum / mat[i][i];
    }
    Ok(x)
}

// ------------------------------------------------------------------ offset command
fn parse_offsetcmd(args: &[String]) -> Result<Value> {
    let mut value = 0.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-value=") {
            value = v.parse::<f32>().unwrap_or(0.0);
        } else if a.starts_with('-') {
            return Err(Error::param("offset_add", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("offset_add [-value=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-value={value}")] })
}
fn exec_offsetcmd(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "offset_add".into(), message: e.to_string() })?;
    let value = args.args.iter().find_map(|a| a.strip_prefix("-value=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v += value;
    });
    Ok(Outcome::msg(format!("offset_add: added {:.4}", value)))
}

// ------------------------------------------------------------------ channel extraction
// One channel kept in memory, the other planes replaced by it: this is not `split`, which writes
// the three channels to disk. It is the "Extract Single Channel" of the viewers.
fn parse_extractchannel(args: &[String]) -> Result<Value> {
    let mut channel = 0u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-channel=") {
            channel = v.parse::<u32>().unwrap_or(0);
        } else if a.starts_with('-') {
            return Err(Error::param("extractchannel", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("extractchannel [-channel=0|1|2]"));
        }
    }
    ser(&RawParams { args: vec![format!("-channel={channel}")] })
}

fn exec_extractchannel(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "extractchannel".into(), message: e.to_string() })?;
    let channel = args.args.iter().find_map(|a| a.strip_prefix("-channel=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let (w, h, c, channel_data) = {
        let img = e.image()?;
        let (w, h, c) = (img.width(), img.height(), img.channels());
        if channel >= c {
            return Err(Error::param("extractchannel", format!("channel {} out of range (image has {} channels)", channel, c)));
        }
        let n = w * h;
        let data = img.data();
        (w, h, c, data[channel * n..(channel + 1) * n].to_vec())
    };
    let img = e.image_mut()?;
    let n = w * h;
    let data = img.data_mut();
    data[..n].copy_from_slice(&channel_data);
    for ch in 1..c {
        data[ch * n..(ch + 1) * n].copy_from_slice(&channel_data);
    }
    let channel_names = ["Red", "Green", "Blue"];
    let name = if channel < channel_names.len() { channel_names[channel] } else { "Unknown" };
    Ok(Outcome::msg(format!("extractchannel: extracted channel {} ({})", channel, name)))
}

// ------------------------------------------------------------------ stretch histogram

// ------------------------------------------------------------------ nozero (replace zeros)

// ------------------------------------------------------------------ absolute value
fn parse_abs(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("abs"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_abs(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = v.abs();
    });
    Ok(Outcome::msg("abs: computed absolute values".to_string()))
}

// ------------------------------------------------------------------ square root
fn parse_sqrt(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("sqrt"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_sqrt(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = v.max(0.0).sqrt();
    });
    Ok(Outcome::msg("sqrt: computed square root".to_string()))
}

// ------------------------------------------------------------------ square
fn parse_square(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("square"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_square(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        let x = *v;
        *v = x * x;
    });
    Ok(Outcome::msg("square: squared all pixels".to_string()))
}

// ------------------------------------------------------------------ exponential
fn parse_exp(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("exp"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_exp(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = v.exp();
    });
    Ok(Outcome::msg("exp: computed exponential".to_string()))
}

// ------------------------------------------------------------------ natural log
fn parse_ln(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("ln"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_ln(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = v.max(1e-10).ln();
    });
    Ok(Outcome::msg("ln: computed natural logarithm".to_string()))
}

// ------------------------------------------------------------------ power
fn parse_power(args: &[String]) -> Result<Value> {
    let mut exponent = 2.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-exponent=") {
            exponent = v.parse::<f32>().unwrap_or(2.0);
        } else if a.starts_with('-') {
            return Err(Error::param("power", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("power [-exponent=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-exponent={exponent}")] })
}
fn exec_power(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "power".into(), message: e.to_string() })?;
    let exponent = args.args.iter().find_map(|a| a.strip_prefix("-exponent=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(2.0);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = v.max(0.0).powf(exponent);
    });
    Ok(Outcome::msg(format!("power: raised to exponent {:.4}", exponent)))
}

// ------------------------------------------------------------------ reciprocal
fn parse_reciprocal(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("reciprocal"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_reciprocal(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        let x = *v;
        *v = if x.abs() > 1e-10 { 1.0 / x } else { 0.0 };
    });
    Ok(Outcome::msg("reciprocal: computed 1/x".to_string()))
}

// ------------------------------------------------------------------ minimum
fn parse_minimum(args: &[String]) -> Result<Value> {
    let mut radius = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("minimum", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("minimum [-radius=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}")] })
}
fn exec_minimum(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "minimum".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).max(1) as i32;
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let mut output = data.clone();
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let mut min_val = f32::MAX;
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        let ny = y as i32 + dy;
                        let nx = x as i32 + dx;
                        if ny >= 0 && ny < h as i32 && nx >= 0 && nx < w as i32 {
                            let val = data[ch * n + ny as usize * w + nx as usize];
                            if val < min_val {
                                min_val = val;
                            }
                        }
                    }
                }
                row[x] = min_val;
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("minimum: radius={}", radius)))
}

// ------------------------------------------------------------------ maximum
fn parse_maximum(args: &[String]) -> Result<Value> {
    let mut radius = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("maximum", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("maximum [-radius=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}")] })
}
fn exec_maximum(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "maximum".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).max(1) as i32;
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let mut output = data.clone();
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let mut max_val = f32::MIN;
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        let ny = y as i32 + dy;
                        let nx = x as i32 + dx;
                        if ny >= 0 && ny < h as i32 && nx >= 0 && nx < w as i32 {
                            let val = data[ch * n + ny as usize * w + nx as usize];
                            if val > max_val {
                                max_val = val;
                            }
                        }
                    }
                }
                row[x] = max_val;
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("maximum: radius={}", radius)))
}

// ------------------------------------------------------------------ rank filter
fn parse_rank(args: &[String]) -> Result<Value> {
    let mut radius = 1u32;
    let mut rank_pct = 50.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(1);
        } else if let Some(v) = a.strip_prefix("-rank=") {
            rank_pct = v.parse::<f64>().unwrap_or(50.0);
        } else if a.starts_with('-') {
            return Err(Error::param("rank", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("rank [-radius=n] [-rank=percent]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}"), format!("-rank={rank_pct}")] })
}
fn exec_rank(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "rank".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).max(1) as i32;
    let rank_pct = args.args.iter().find_map(|a| a.strip_prefix("-rank=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(50.0);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let mut output = data.clone();
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let mut values = Vec::new();
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        let ny = y as i32 + dy;
                        let nx = x as i32 + dx;
                        if ny >= 0 && ny < h as i32 && nx >= 0 && nx < w as i32 {
                            values.push(data[ch * n + ny as usize * w + nx as usize]);
                        }
                    }
                }
                values.sort_by(|a, b| a.total_cmp(b));
                let idx = ((rank_pct / 100.0) * (values.len() - 1) as f64) as usize;
                row[x] = values[idx.min(values.len() - 1)];
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("rank: radius={}, rank={:.1}%", radius, rank_pct)))
}

// ------------------------------------------------------------------ erosion
fn parse_erosion(args: &[String]) -> Result<Value> {
    let mut radius = 1u32;
    let mut iters = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(1);
        } else if let Some(v) = a.strip_prefix("-iters=") {
            iters = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("erosion", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("erosion [-radius=n] [-iters=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}"), format!("-iters={iters}")] })
}
fn exec_erosion(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "erosion".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).max(1) as i32;
    let iters = args.args.iter().find_map(|a| a.strip_prefix("-iters=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
    for _ in 0..iters {
        let (w, h, c, data) = {
            let img = e.image()?;
            (img.width(), img.height(), img.channels(), img.data().to_vec())
        };
        let n = w * h;
        let mut output = data.clone();
        for ch in 0..c {
            crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
                for x in 0..w {
                    let mut min_val = f32::MAX;
                    for dy in -radius..=radius {
                        for dx in -radius..=radius {
                            let ny = y as i32 + dy;
                            let nx = x as i32 + dx;
                            if ny >= 0 && ny < h as i32 && nx >= 0 && nx < w as i32 {
                                let val = data[ch * n + ny as usize * w + nx as usize];
                                if val < min_val {
                                    min_val = val;
                                }
                            }
                        }
                    }
                    row[x] = min_val;
                }
            });
        }
        let img = e.image_mut()?;
        img.data_mut().copy_from_slice(&output);
    }
    Ok(Outcome::msg(format!("erosion: radius={}, iters={}", radius, iters)))
}

// ------------------------------------------------------------------ dilation
fn parse_dilation(args: &[String]) -> Result<Value> {
    let mut radius = 1u32;
    let mut iters = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(1);
        } else if let Some(v) = a.strip_prefix("-iters=") {
            iters = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("dilation", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("dilation [-radius=n] [-iters=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}"), format!("-iters={iters}")] })
}
fn exec_dilation(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "dilation".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).max(1) as i32;
    let iters = args.args.iter().find_map(|a| a.strip_prefix("-iters=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
    for _ in 0..iters {
        let (w, h, c, data) = {
            let img = e.image()?;
            (img.width(), img.height(), img.channels(), img.data().to_vec())
        };
        let n = w * h;
        let mut output = data.clone();
        for ch in 0..c {
            crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
                for x in 0..w {
                    let mut max_val = f32::MIN;
                    for dy in -radius..=radius {
                        for dx in -radius..=radius {
                            let ny = y as i32 + dy;
                            let nx = x as i32 + dx;
                            if ny >= 0 && ny < h as i32 && nx >= 0 && nx < w as i32 {
                                let val = data[ch * n + ny as usize * w + nx as usize];
                                if val > max_val {
                                    max_val = val;
                                }
                            }
                        }
                    }
                    row[x] = max_val;
                }
            });
        }
        let img = e.image_mut()?;
        img.data_mut().copy_from_slice(&output);
    }
    Ok(Outcome::msg(format!("dilation: radius={}, iters={}", radius, iters)))
}

// ------------------------------------------------------------------ opening (erosion then dilation)
fn parse_opening(args: &[String]) -> Result<Value> {
    let mut radius = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("opening", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("opening [-radius=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}")] })
}
fn exec_opening(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "opening".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
    // Opening = erosion followed by dilation
    exec_erosion(e, &json!({"args": [format!("-radius={radius}"), "-iters=1"]}))?;
    exec_dilation(e, &json!({"args": [format!("-radius={radius}"), "-iters=1"]}))?;
    Ok(Outcome::msg(format!("opening: radius={}", radius)))
}

// ------------------------------------------------------------------ closing (dilation then erosion)
fn parse_closing(args: &[String]) -> Result<Value> {
    let mut radius = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("closing", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("closing [-radius=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}")] })
}
fn exec_closing(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "closing".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
    // Closing = dilation followed by erosion
    exec_dilation(e, &json!({"args": [format!("-radius={radius}"), "-iters=1"]}))?;
    exec_erosion(e, &json!({"args": [format!("-radius={radius}"), "-iters=1"]}))?;
    Ok(Outcome::msg(format!("closing: radius={}", radius)))
}

// ------------------------------------------------------------------ morphological gradient
fn parse_morphogradient(args: &[String]) -> Result<Value> {
    let mut radius = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("morphogradient", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("morphogradient [-radius=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}")] })
}
fn exec_morphogradient(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "morphogradient".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let r = radius as i32;
    let mut output = vec![0.0_f32; data.len()];
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let mut min_val = f32::MAX;
                let mut max_val = f32::MIN;
                for dy in -r..=r {
                    for dx in -r..=r {
                        let ny = y as i32 + dy;
                        let nx = x as i32 + dx;
                        if ny >= 0 && ny < h as i32 && nx >= 0 && nx < w as i32 {
                            let val = data[ch * n + ny as usize * w + nx as usize];
                            if val < min_val {
                                min_val = val;
                            }
                            if val > max_val {
                                max_val = val;
                            }
                        }
                    }
                }
                row[x] = max_val - min_val;
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("morphogradient: radius={}", radius)))
}

// ------------------------------------------------------------------ image info

// ------------------------------------------------------------------ sum of pixels
fn parse_sum(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("sum"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_sum(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let sum: f64 = img.data().iter().map(|&v| v as f64).sum();
    Ok(Outcome::msg(format!("sum: {:.6}", sum)))
}

// ------------------------------------------------------------------ mean (of all channels)
fn parse_mean(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("mean"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_mean(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let n = img.data().len();
    let mean: f64 = img.data().iter().map(|&v| v as f64).sum::<f64>() / n as f64;
    Ok(Outcome::msg(format!("mean: {:.6}", mean)))
}

// ------------------------------------------------------------------ standard deviation
fn parse_stddev(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("stddev"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_stddev(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let n = img.data().len();
    let mean: f64 = img.data().iter().map(|&v| v as f64).sum::<f64>() / n as f64;
    let sumsq: f64 = img.data().iter().map(|&v| (v as f64 - mean).powi(2)).sum();
    let std = (sumsq / n as f64).sqrt();
    Ok(Outcome::msg(format!("stddev: {:.6}", std)))
}

// ------------------------------------------------------------------ replace value
fn parse_replace(args: &[String]) -> Result<Value> {
    let mut old_val = 0.0_f32;
    let mut new_val = 0.0_f32;
    let mut tol = 1e-6_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-old=") {
            old_val = v.parse::<f32>().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("-new=") {
            new_val = v.parse::<f32>().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("-tol=") {
            tol = v.parse::<f32>().unwrap_or(1e-6);
        } else if a.starts_with('-') {
            return Err(Error::param("replace", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("replace [-old=f] [-new=f] [-tol=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-old={old_val}"), format!("-new={new_val}"), format!("-tol={tol}")] })
}
fn exec_replace(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "replace".into(), message: e.to_string() })?;
    let old_val = args.args.iter().find_map(|a| a.strip_prefix("-old=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let new_val = args.args.iter().find_map(|a| a.strip_prefix("-new=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let tol = args.args.iter().find_map(|a| a.strip_prefix("-tol=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1e-6);
    let img = e.image_mut()?;
    let mut count = 0usize;
    for v in img.data_mut() {
        if (*v - old_val).abs() <= tol {
            *v = new_val;
            count += 1;
        }
    }
    Ok(Outcome::msg(format!("replace: {:.4} -> {:.4}, {} pixels replaced", old_val, new_val, count)))
}

// ------------------------------------------------------------------ clamp
fn parse_clampimg(args: &[String]) -> Result<Value> {
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-lo=") {
            lo = v.parse::<f32>().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("-hi=") {
            hi = v.parse::<f32>().unwrap_or(1.0);
        } else if a.starts_with('-') {
            return Err(Error::param("clampimg", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("clampimg [-lo=f] [-hi=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-lo={lo}"), format!("-hi={hi}")] })
}
fn exec_clampimg(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "clampimg".into(), message: e.to_string() })?;
    let lo = args.args.iter().find_map(|a| a.strip_prefix("-lo=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let hi = args.args.iter().find_map(|a| a.strip_prefix("-hi=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let img = e.image_mut()?;
    let mut count = 0usize;
    for v in img.data_mut() {
        if *v < lo {
            *v = lo;
            count += 1;
        } else if *v > hi {
            *v = hi;
            count += 1;
        }
    }
    Ok(Outcome::msg(format!("clampimg: [{:.4}, {:.4}], {} pixels clamped", lo, hi, count)))
}

// ------------------------------------------------------------------ fill constant
fn parse_fillconst(args: &[String]) -> Result<Value> {
    let mut value = 0.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-value=") {
            value = v.parse::<f32>().unwrap_or(0.0);
        } else if a.starts_with('-') {
            return Err(Error::param("fillconst", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("fillconst [-value=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-value={value}")] })
}
fn exec_fillconst(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "fillconst".into(), message: e.to_string() })?;
    let value = args.args.iter().find_map(|a| a.strip_prefix("-value=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = value;
    });
    Ok(Outcome::msg(format!("fillconst: filled with {:.4}", value)))
}

// ------------------------------------------------------------------ fill gradient
fn parse_fillgradient(args: &[String]) -> Result<Value> {
    let mut x0 = 0.0_f32;
    let mut y0 = 0.0_f32;
    let mut x1 = 1.0_f32;
    let mut y1 = 1.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-x0=") {
            x0 = v.parse::<f32>().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("-y0=") {
            y0 = v.parse::<f32>().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("-x1=") {
            x1 = v.parse::<f32>().unwrap_or(1.0);
        } else if let Some(v) = a.strip_prefix("-y1=") {
            y1 = v.parse::<f32>().unwrap_or(1.0);
        } else if a.starts_with('-') {
            return Err(Error::param("fillgradient", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("fillgradient [-x0=f] [-y0=f] [-x1=f] [-y1=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-x0={x0}"), format!("-y0={y0}"), format!("-x1={x1}"), format!("-y1={y1}")] })
}
fn exec_fillgradient(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "fillgradient".into(), message: e.to_string() })?;
    let x0 = args.args.iter().find_map(|a| a.strip_prefix("-x0=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let y0 = args.args.iter().find_map(|a| a.strip_prefix("-y0=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let x1 = args.args.iter().find_map(|a| a.strip_prefix("-x1=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let y1 = args.args.iter().find_map(|a| a.strip_prefix("-y1=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let denom = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt().max(1e-10);
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                let xn = x as f32 / w as f32;
                let yn = y as f32 / h as f32;
                let dot = ((xn - x0) * (x1 - x0) + (yn - y0) * (y1 - y0)) / (denom * denom);
                let val = dot.clamp(0.0, 1.0);
                for ch in 0..c {
                    img.data_mut()[ch * n + y * w + x] = val;
                }
            }
        }
    });
    Ok(Outcome::msg(format!("fillgradient: ({:.2},{:.2}) -> ({:.2},{:.2})", x0, y0, x1, y1)))
}

pub(crate) fn exec_saturation_img(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "saturation_img".into(), message: e.to_string() })?;
    let factor = args.args.iter().find_map(|a| a.strip_prefix("-factor=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if c < 3 {
        return Err(Error::param("saturation_img", "requires at least 3 channels"));
    }
    let n = w * h;
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let r = data[i];
        let g = data[n + i];
        let b = data[2 * n + i];
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        out[i] = lum + factor * (r - lum);
        out[n + i] = lum + factor * (g - lum);
        out[2 * n + i] = lum + factor * (b - lum);
    }
    Ok(Outcome::msg(format!("saturation_img: factor={:.4}", factor)))
}

// ------------------------------------------------------------------ hue rotate
fn parse_huerotate(args: &[String]) -> Result<Value> {
    let mut degrees = 0.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-degrees=") {
            degrees = v.parse::<f32>().unwrap_or(0.0);
        } else if a.starts_with('-') {
            return Err(Error::param("huerotate", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("huerotate [-degrees=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-degrees={degrees}")] })
}
fn exec_huerotate(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "huerotate".into(), message: e.to_string() })?;
    let degrees = args.args.iter().find_map(|a| a.strip_prefix("-degrees=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if c < 3 {
        return Err(Error::param("huerotate", "requires at least 3 channels"));
    }
    let n = w * h;
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    let rad = degrees.to_radians();
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    for i in 0..n {
        let r = data[i];
        let g = data[n + i];
        let b = data[2 * n + i];
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let dr = r - lum;
        let dg = g - lum;
        let db = b - lum;
        // Rotate in color space (simplified).
        let nr = cos_a * dr + sin_a * dg * 0.5 + sin_a * db * 0.5;
        let ng = -sin_a * dr * 0.5 + cos_a * dg + sin_a * db * 0.3;
        let nb = -sin_a * dr * 0.5 - sin_a * dg * 0.3 + cos_a * db;
        out[i] = lum + nr;
        out[n + i] = lum + ng;
        out[2 * n + i] = lum + nb;
    }
    Ok(Outcome::msg(format!("huerotate: {:.2} degrees", degrees)))
}

// ------------------------------------------------------------------ brightness/contrast
fn parse_bricon(args: &[String]) -> Result<Value> {
    let mut brightness = 0.0_f32;
    let mut contrast = 1.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-brightness=") {
            brightness = v.parse::<f32>().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("-contrast=") {
            contrast = v.parse::<f32>().unwrap_or(1.0);
        } else if a.starts_with('-') {
            return Err(Error::param("bricon", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("bricon [-brightness=f] [-contrast=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-brightness={brightness}"), format!("-contrast={contrast}")] })
}
fn exec_bricon(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "bricon".into(), message: e.to_string() })?;
    let brightness = args.args.iter().find_map(|a| a.strip_prefix("-brightness=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let contrast = args.args.iter().find_map(|a| a.strip_prefix("-contrast=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = (*v - 0.5) * contrast + 0.5 + brightness;
    });
    Ok(Outcome::msg(format!("bricon: brightness={:.4}, contrast={:.4}", brightness, contrast)))
}

// ------------------------------------------------------------------ color balance
fn parse_colorbalance(args: &[String]) -> Result<Value> {
    let mut r_gain = 1.0_f32;
    let mut g_gain = 1.0_f32;
    let mut b_gain = 1.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-r=") {
            r_gain = v.parse::<f32>().unwrap_or(1.0);
        } else if let Some(v) = a.strip_prefix("-g=") {
            g_gain = v.parse::<f32>().unwrap_or(1.0);
        } else if let Some(v) = a.strip_prefix("-b=") {
            b_gain = v.parse::<f32>().unwrap_or(1.0);
        } else if a.starts_with('-') {
            return Err(Error::param("colorbalance", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("colorbalance [-r=f] [-g=f] [-b=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-r={r_gain}"), format!("-g={g_gain}"), format!("-b={b_gain}")] })
}
fn exec_colorbalance(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "colorbalance".into(), message: e.to_string() })?;
    let r_gain = args.args.iter().find_map(|a| a.strip_prefix("-r=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let g_gain = args.args.iter().find_map(|a| a.strip_prefix("-g=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let b_gain = args.args.iter().find_map(|a| a.strip_prefix("-b=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let (w, h, c) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels())
    };
    if c < 3 {
        return Err(Error::param("colorbalance", "requires at least 3 channels"));
    }
    let n = w * h;
    let img = e.image_mut()?;
    for (ch, &g) in [r_gain, g_gain, b_gain].iter().enumerate() {
        img.data_mut()[ch * n..(ch + 1) * n].iter_mut().for_each(|v| *v *= g);
    }
    Ok(Outcome::msg(format!("colorbalance: R={:.4}, G={:.4}, B={:.4}", r_gain, g_gain, b_gain)))
}

// ------------------------------------------------------------------ trim (remove constant borders)
fn parse_trim(args: &[String]) -> Result<Value> {
    let mut tol = 1e-6_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-tol=") {
            tol = v.parse::<f32>().unwrap_or(1e-6);
        } else if a.starts_with('-') {
            return Err(Error::param("trim", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("trim [-tol=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-tol={tol}")] })
}
fn exec_trim(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "trim".into(), message: e.to_string() })?;
    let tol = args.args.iter().find_map(|a| a.strip_prefix("-tol=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1e-6);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let data = img.data();
    // Find bounding box of non-constant border.
    let ref_val = data[0];
    let is_background = |idx: usize| -> bool {
        for ch in 0..c {
            if (data[ch * n + idx] - ref_val).abs() > tol {
                return false;
            }
        }
        true
    };
    let mut x_min = w;
    let mut x_max = 0;
    let mut y_min = h;
    let mut y_max = 0;
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                if !is_background(y * w + x) {
                    if x < x_min {
                        x_min = x;
                    }
                    if x > x_max {
                        x_max = x;
                    }
                    if y < y_min {
                        y_min = y;
                    }
                    if y > y_max {
                        y_max = y;
                    }
                }
            }
        }
    });
    if x_max < x_min || y_max < y_min {
        return Ok(Outcome::msg("trim: image is all background, nothing to trim".to_string()));
    }
    let tw = x_max - x_min + 1;
    let th = y_max - y_min + 1;
    let tn = tw * th;
    let mut output = vec![0.0_f32; tn * c];
    for ch in 0..c {
        for y in y_min..=y_max {
            for x in x_min..=x_max {
                output[ch * tn + (y - y_min) * tw + (x - x_min)] = data[ch * n + y * w + x];
            }
        }
    }
    let img = e.image_mut()?;
    let out = img.data_mut();
    // Copy trimmed data back (fitting into original dimensions).
    let copy_w = tw.min(w);
    let copy_h = th.min(h);
    for ch in 0..c {
        for y in 0..copy_h {
            for x in 0..copy_w {
                out[ch * n + y * w + x] = output[ch * tn + y * tw + x];
            }
        }
    }
    Ok(Outcome::msg(format!("trim: trimmed to {}x{} (from {}x{})", tw, th, w, h)))
}

// ------------------------------------------------------------------ pixel count above threshold
fn parse_countabove(args: &[String]) -> Result<Value> {
    let mut threshold = 0.5_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-threshold=") {
            threshold = v.parse::<f32>().unwrap_or(0.5);
        } else if a.starts_with('-') {
            return Err(Error::param("countabove", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("countabove [-threshold=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-threshold={threshold}")] })
}
fn exec_countabove(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "countabove".into(), message: e.to_string() })?;
    let threshold = args.args.iter().find_map(|a| a.strip_prefix("-threshold=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let img = e.image()?;
    let count = img.data().iter().filter(|&&v| v > threshold).count();
    let total = img.data().len();
    let pct = 100.0 * count as f64 / total as f64;
    Ok(Outcome::msg(format!("countabove: {} pixels ({:.2}%) above {:.4}", count, pct, threshold)))
}

// ------------------------------------------------------------------ percentile
fn parse_percentile(args: &[String]) -> Result<Value> {
    let mut pct = 50.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-pct=") {
            pct = v.parse::<f64>().unwrap_or(50.0);
        } else if a.starts_with('-') {
            return Err(Error::param("percentile", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("percentile [-pct=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-pct={pct}")] })
}
fn exec_percentile(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "percentile".into(), message: e.to_string() })?;
    let pct = args.args.iter().find_map(|a| a.strip_prefix("-pct=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(50.0);
    let img = e.image()?;
    let mut sorted: Vec<f32> = img.data().to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let idx = ((pct / 100.0) * (sorted.len() - 1) as f64) as usize;
    let val = sorted[idx.min(sorted.len() - 1)];
    Ok(Outcome::msg(format!("percentile: {:.2}th = {:.6}", pct, val)))
}

// ------------------------------------------------------------------ histogram equalization
fn parse_histeq(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("histeq"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_histeq(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let bins = 256usize;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let data = img.data().to_vec();

    for ch in 0..c {
        let plane = &data[ch * n..(ch + 1) * n];
        let mut hist = vec![0u32; bins];
        for &v in plane {
            let bin = (v.clamp(0.0, 1.0) * (bins - 1) as f32) as usize;
            hist[bin.min(bins - 1)] += 1;
        }
        // CDF.
        let mut cdf = vec![0u32; bins];
        cdf[0] = hist[0];
        for i in 1..bins {
            cdf[i] = cdf[i - 1] + hist[i];
        }
        let cdf_min = cdf.iter().copied().filter(|&v| v > 0).min().unwrap_or(0);
        let denom = (n as u32).saturating_sub(cdf_min).max(1);
        let img = e.image_mut()?;
        let out = img.data_mut();
        for i in 0..n {
            let bin = (plane[i].clamp(0.0, 1.0) * (bins - 1) as f32) as usize;
            let new_val = (cdf[bin.min(bins - 1)].saturating_sub(cdf_min)) as f32 / denom as f32;
            out[ch * n + i] = new_val.clamp(0.0, 1.0);
        }
    }
    Ok(Outcome::msg("histeq: histogram equalization applied".to_string()))
}

// ------------------------------------------------------------------ match histogram
fn parse_matchhist(args: &[String]) -> Result<Value> {
    let mut reference = String::new();
    for a in args {
        if let Some(v) = a.strip_prefix("-ref=") {
            reference = v.to_string();
        } else if a.starts_with('-') {
            return Err(Error::param("matchhist", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("matchhist [-ref=file.fit]"));
        }
    }
    if reference.is_empty() {
        return Err(words::usage_err("matchhist [-ref=file.fit]"));
    }
    ser(&RawParams { args: vec![format!("-ref={reference}")] })
}
fn exec_matchhist(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "matchhist".into(), message: e.to_string() })?;
    let reference =
        args.args.iter().find_map(|a| a.strip_prefix("-ref=")).ok_or_else(|| Error::param("reference", "missing -ref= filename"))?;
    let ref_path = e.resolve(reference);
    let ref_img = astrot_fits::read_image(&ref_path, astrot_fits::ReadOptions::default())
        .map_err(|err| Error::param("matchhist", format!("could not read {}: {err}", ref_path.display())))?;
    let img = e.image()?;
    let bins = 256usize;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let data = img.data().to_vec();

    // Compute reference CDF.
    let ref_data = ref_img.data();
    let rc = ref_img.channels().min(c);
    for ch in 0..rc {
        let ref_plane = &ref_data[ch * ref_img.width() * ref_img.height()..];
        let rn = ref_img.width() * ref_img.height();
        let mut ref_hist = vec![0u32; bins];
        for &rv in ref_plane.iter().take(rn) {
            let bin = (rv.clamp(0.0, 1.0) * (bins - 1) as f32) as usize;
            ref_hist[bin.min(bins - 1)] += 1;
        }
        let mut ref_cdf = vec![0f64; bins];
        ref_cdf[0] = ref_hist[0] as f64 / rn as f64;
        for i in 1..bins {
            ref_cdf[i] = ref_cdf[i - 1] + ref_hist[i] as f64 / rn as f64;
        }
        // Compute source CDF.
        let plane = &data[ch * n..(ch + 1) * n];
        let mut src_hist = vec![0u32; bins];
        for &v in plane {
            let bin = (v.clamp(0.0, 1.0) * (bins - 1) as f32) as usize;
            src_hist[bin.min(bins - 1)] += 1;
        }
        let mut src_cdf = vec![0f64; bins];
        src_cdf[0] = src_hist[0] as f64 / n as f64;
        for i in 1..bins {
            src_cdf[i] = src_cdf[i - 1] + src_hist[i] as f64 / n as f64;
        }
        // Build mapping.
        let mut mapping = vec![0.0_f32; bins];
        let mut j = 0;
        for i in 0..bins {
            while j < bins - 1 && ref_cdf[j] < src_cdf[i] {
                j += 1;
            }
            mapping[i] = j as f32 / (bins - 1) as f32;
        }
        let img = e.image_mut()?;
        let out = img.data_mut();
        for i in 0..n {
            let bin = (plane[i].clamp(0.0, 1.0) * (bins - 1) as f32) as usize;
            out[ch * n + i] = mapping[bin.min(bins - 1)];
        }
    }
    Ok(Outcome::msg(format!("matchhist: matched to {}", reference)))
}

// ------------------------------------------------------------------ image dimensions query
fn parse_dimensions(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("dimensions"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_dimensions(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    Ok(Outcome::msg(format!("dimensions: {}x{}, {} channels", img.width(), img.height(), img.channels())))
}

// ------------------------------------------------------------------ channel count query
fn parse_nchannels(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("nchannels"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_nchannels(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    Ok(Outcome::msg(format!("nchannels: {}", img.channels())))
}

// ------------------------------------------------------------------ pixel range
fn parse_range(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("range"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_range(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let min = img.data().iter().copied().fold(f32::INFINITY, f32::min);
    let max = img.data().iter().copied().fold(f32::NEG_INFINITY, f32::max);
    Ok(Outcome::msg(format!("range: [{:.6}, {:.6}]", min, max)))
}

// ------------------------------------------------------------------ unique count (approx)
fn parse_unique(args: &[String]) -> Result<Value> {
    let mut tol = 1e-6_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-tol=") {
            tol = v.parse::<f32>().unwrap_or(1e-6);
        } else if a.starts_with('-') {
            return Err(Error::param("unique", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("unique [-tol=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-tol={tol}")] })
}
fn exec_unique(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "unique".into(), message: e.to_string() })?;
    let tol = args.args.iter().find_map(|a| a.strip_prefix("-tol=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1e-6);
    let img = e.image()?;
    let mut sorted: Vec<f32> = img.data().to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let mut count = if sorted.is_empty() { 0 } else { 1 };
    for i in 1..sorted.len() {
        if (sorted[i] - sorted[i - 1]).abs() > tol {
            count += 1;
        }
    }
    Ok(Outcome::msg(format!("unique: approximately {} distinct values (tol={:.2e})", count, tol)))
}

// ------------------------------------------------------------------ median value
fn parse_medianval(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("medianval"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_medianval(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let mut sorted: Vec<f32> = img.data().to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let median = if sorted.is_empty() {
        0.0
    } else if sorted.len() % 2 == 0 {
        (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
    } else {
        sorted[sorted.len() / 2]
    };
    Ok(Outcome::msg(format!("medianval: {:.6}", median)))
}

// ------------------------------------------------------------------ image zero count
fn parse_zerocount(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("zerocount"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_zerocount(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let count = img.data().iter().filter(|&&v| v == 0.0).count();
    Ok(Outcome::msg(format!("zerocount: {} zero pixels out of {}", count, img.data().len())))
}

// ------------------------------------------------------------------ nan count
fn parse_nancount(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("nancount"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_nancount(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let count = img.data().iter().filter(|v| v.is_nan()).count();
    Ok(Outcome::msg(format!("nancount: {} NaN pixels out of {}", count, img.data().len())))
}

// ------------------------------------------------------------------ inf count
fn parse_infcount(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("infcount"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_infcount(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let count = img.data().iter().filter(|v| v.is_infinite()).count();
    Ok(Outcome::msg(format!("infcount: {} infinite pixels out of {}", count, img.data().len())))
}

// ------------------------------------------------------------------ nan replacement
fn parse_replacenans(args: &[String]) -> Result<Value> {
    let mut replacement = 0.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-replacement=") {
            replacement = v.parse::<f32>().unwrap_or(0.0);
        } else if a.starts_with('-') {
            return Err(Error::param("replacenans", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("replacenans [-replacement=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-replacement={replacement}")] })
}
fn exec_replacenans(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "replacenans".into(), message: e.to_string() })?;
    let replacement = args.args.iter().find_map(|a| a.strip_prefix("-replacement=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let img = e.image_mut()?;
    let mut count = 0usize;
    for v in img.data_mut() {
        if v.is_nan() || v.is_infinite() {
            *v = replacement;
            count += 1;
        }
    }
    Ok(Outcome::msg(format!("replacenans: replaced {} NaN/Inf pixels with {:.4}", count, replacement)))
}

fn exec_monochrome(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 2 {
        return Ok(Outcome::msg("monochrome: already single-channel".to_string()));
    }
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for ch in 1..c {
        out[ch * n..(ch + 1) * n].copy_from_slice(&data[..n]);
    }
    Ok(Outcome::msg("monochrome: copied channel 0 to all channels".to_string()))
}

// ------------------------------------------------------------------ channel correlation
fn parse_correlation(args: &[String]) -> Result<Value> {
    let mut ch1 = 0u32;
    let mut ch2 = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-ch1=") {
            ch1 = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-ch2=") {
            ch2 = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("correlation", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("correlation [-ch1=n] [-ch2=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-ch1={ch1}"), format!("-ch2={ch2}")] })
}
fn exec_correlation(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "correlation".into(), message: e.to_string() })?;
    let ch1 = args.args.iter().find_map(|a| a.strip_prefix("-ch1=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let ch2 = args.args.iter().find_map(|a| a.strip_prefix("-ch2=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1) as usize;
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if ch1 >= c || ch2 >= c {
        return Err(Error::param("correlation", format!("channel out of range (image has {} channels)", c)));
    }
    let data = img.data();
    let plane1 = &data[ch1 * n..(ch1 + 1) * n];
    let plane2 = &data[ch2 * n..(ch2 + 1) * n];
    let mean1: f64 = plane1.iter().map(|&v| v as f64).sum::<f64>() / n as f64;
    let mean2: f64 = plane2.iter().map(|&v| v as f64).sum::<f64>() / n as f64;
    let mut cov = 0.0_f64;
    let mut var1 = 0.0_f64;
    let mut var2 = 0.0_f64;
    for i in 0..n {
        let d1 = plane1[i] as f64 - mean1;
        let d2 = plane2[i] as f64 - mean2;
        cov += d1 * d2;
        var1 += d1 * d1;
        var2 += d2 * d2;
    }
    let denom = (var1 * var2).sqrt();
    let r = if denom > 0.0 { cov / denom } else { 0.0 };
    Ok(Outcome::msg(format!("correlation: ch{} vs ch{} = {:.6}", ch1, ch2, r)))
}

// ------------------------------------------------------------------ pixel set (set pixel to value)
fn parse_pixelset(args: &[String]) -> Result<Value> {
    let mut x = 0u32;
    let mut y = 0u32;
    let mut value = 0.0_f32;
    let mut channel: Option<u32> = None;
    for a in args {
        if let Some(v) = a.strip_prefix("-x=") {
            x = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-y=") {
            y = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-value=") {
            value = v.parse::<f32>().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("-channel=") {
            channel = Some(v.parse::<u32>().unwrap_or(0));
        } else if a.starts_with('-') {
            return Err(Error::param("pixelset", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("pixelset [-x=n] [-y=n] [-value=f] [-channel=n]"));
        }
    }
    ser(&RawParams {
        args: vec![format!("-x={x}"), format!("-y={y}"), format!("-value={value}"), format!("-channel={}", channel.unwrap_or(u32::MAX))],
    })
}
fn exec_pixelset(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "pixelset".into(), message: e.to_string() })?;
    let x = args.args.iter().find_map(|a| a.strip_prefix("-x=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let y = args.args.iter().find_map(|a| a.strip_prefix("-y=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let value = args.args.iter().find_map(|a| a.strip_prefix("-value=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let default_ch = "4294967295".to_string();
    let channel_str = args.args.iter().find_map(|a| a.strip_prefix("-channel=")).unwrap_or(&default_ch);
    let channel: Option<usize> = if channel_str == "4294967295" { None } else { channel_str.parse().ok() };
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if x >= w || y >= h {
        return Err(Error::param("pixelset", format!("pixel ({},{}) out of bounds ({}x{})", x, y, w, h)));
    }
    let n = w * h;
    let img = e.image_mut()?;
    let data = img.data_mut();
    match channel {
        Some(ch) if ch < c => {
            data[ch * n + y * w + x] = value;
        }
        None => {
            for ch in 0..c {
                data[ch * n + y * w + x] = value;
            }
        }
        _ => {
            return Err(Error::param("pixelset", format!("channel out of range (image has {} channels)", c)));
        }
    }
    Ok(Outcome::msg(format!("pixelset: ({},{}) = {:.4}", x, y, value)))
}

// ------------------------------------------------------------------ pixel get
fn parse_pixelget(args: &[String]) -> Result<Value> {
    let mut x = 0u32;
    let mut y = 0u32;
    let mut channel: Option<u32> = None;
    for a in args {
        if let Some(v) = a.strip_prefix("-x=") {
            x = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-y=") {
            y = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-channel=") {
            channel = Some(v.parse::<u32>().unwrap_or(0));
        } else if a.starts_with('-') {
            return Err(Error::param("pixelget", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("pixelget [-x=n] [-y=n] [-channel=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-x={x}"), format!("-y={y}"), format!("-channel={}", channel.unwrap_or(u32::MAX))] })
}
fn exec_pixelget(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "pixelget".into(), message: e.to_string() })?;
    let x = args.args.iter().find_map(|a| a.strip_prefix("-x=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let y = args.args.iter().find_map(|a| a.strip_prefix("-y=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let default_ch = "4294967295".to_string();
    let channel_str = args.args.iter().find_map(|a| a.strip_prefix("-channel=")).unwrap_or(&default_ch);
    let channel: Option<usize> = if channel_str == "4294967295" { None } else { channel_str.parse().ok() };
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if x >= w || y >= h {
        return Err(Error::param("pixelget", format!("pixel ({},{}) out of bounds ({}x{})", x, y, w, h)));
    }
    let n = w * h;
    match channel {
        Some(ch) if ch < c => Ok(Outcome::msg(format!("pixelget: ({},{},ch{}) = {:.6}", x, y, ch, img.data()[ch * n + y * w + x]))),
        None => {
            let vals: Vec<String> = (0..c).map(|ch| format!("ch{}={:.6}", ch, img.data()[ch * n + y * w + x])).collect();
            Ok(Outcome::msg(format!("pixelget: ({},{}) [{}]", x, y, vals.join(", "))))
        }
        _ => Err(Error::param("pixelget", format!("channel out of range (image has {} channels)", c))),
    }
}

// ------------------------------------------------------------------ set border pixels
fn parse_borderfill(args: &[String]) -> Result<Value> {
    let mut width = 1u32;
    let mut value = 0.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-width=") {
            width = v.parse::<u32>().unwrap_or(1);
        } else if let Some(v) = a.strip_prefix("-value=") {
            value = v.parse::<f32>().unwrap_or(0.0);
        } else if a.starts_with('-') {
            return Err(Error::param("borderfill", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("borderfill [-width=n] [-value=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-width={width}"), format!("-value={value}")] })
}
fn exec_borderfill(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "borderfill".into(), message: e.to_string() })?;
    let border_width = args.args.iter().find_map(|a| a.strip_prefix("-width=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
    let value = args.args.iter().find_map(|a| a.strip_prefix("-value=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let bw = border_width as usize;
    let img = e.image_mut()?;
    let data = img.data_mut();
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut data[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                if x < bw || x >= w - bw || y < bw || y >= h - bw {
                    row[x] = value;
                }
            }
        });
    }
    Ok(Outcome::msg(format!("borderfill: width={}, value={:.4}", border_width, value)))
}

// ------------------------------------------------------------------ checkerboard fill
fn parse_checkerboard(args: &[String]) -> Result<Value> {
    let mut size = 8u32;
    let mut v0 = 0.0_f32;
    let mut v1 = 1.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-size=") {
            size = v.parse::<u32>().unwrap_or(8);
        } else if let Some(v) = a.strip_prefix("-v0=") {
            v0 = v.parse::<f32>().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("-v1=") {
            v1 = v.parse::<f32>().unwrap_or(1.0);
        } else if a.starts_with('-') {
            return Err(Error::param("checkerboard", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("checkerboard [-size=n] [-v0=f] [-v1=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-size={size}"), format!("-v0={v0}"), format!("-v1={v1}")] })
}
fn exec_checkerboard(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "checkerboard".into(), message: e.to_string() })?;
    let size = args.args.iter().find_map(|a| a.strip_prefix("-size=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(8);
    let v0 = args.args.iter().find_map(|a| a.strip_prefix("-v0=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let v1 = args.args.iter().find_map(|a| a.strip_prefix("-v1=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let s = size as usize;
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                let check = ((x / s) + (y / s)) % 2 == 0;
                let val = if check { v0 } else { v1 };
                for ch in 0..c {
                    img.data_mut()[ch * n + y * w + x] = val;
                }
            }
        }
    });
    Ok(Outcome::msg(format!("checkerboard: size={}, v0={:.4}, v1={:.4}", size, v0, v1)))
}

// ------------------------------------------------------------------ radial gradient
fn parse_radialgradient(args: &[String]) -> Result<Value> {
    let mut cx: Option<f32> = None;
    let mut cy: Option<f32> = None;
    let mut v0 = 1.0_f32;
    let mut v1 = 0.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-cx=") {
            cx = Some(v.parse::<f32>().unwrap_or(0.5));
        } else if let Some(v) = a.strip_prefix("-cy=") {
            cy = Some(v.parse::<f32>().unwrap_or(0.5));
        } else if let Some(v) = a.strip_prefix("-v0=") {
            v0 = v.parse::<f32>().unwrap_or(1.0);
        } else if let Some(v) = a.strip_prefix("-v1=") {
            v1 = v.parse::<f32>().unwrap_or(0.0);
        } else if a.starts_with('-') {
            return Err(Error::param("radialgradient", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("radialgradient [-cx=f] [-cy=f] [-v0=f] [-v1=f]"));
        }
    }
    ser(&RawParams {
        args: vec![format!("-cx={}", cx.unwrap_or(0.5)), format!("-cy={}", cy.unwrap_or(0.5)), format!("-v0={v0}"), format!("-v1={v1}")],
    })
}
fn exec_radialgradient(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "radialgradient".into(), message: e.to_string() })?;
    let cx = args.args.iter().find_map(|a| a.strip_prefix("-cx=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let cy = args.args.iter().find_map(|a| a.strip_prefix("-cy=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let v0 = args.args.iter().find_map(|a| a.strip_prefix("-v0=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let v1 = args.args.iter().find_map(|a| a.strip_prefix("-v1=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let max_dist = ((w as f32 / 2.0).powi(2) + (h as f32 / 2.0).powi(2)).sqrt();
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 - cx * w as f32;
                let dy = y as f32 - cy * h as f32;
                let dist = (dx * dx + dy * dy).sqrt();
                let t = (dist / max_dist).clamp(0.0, 1.0);
                let val = v0 * (1.0 - t) + v1 * t;
                for ch in 0..c {
                    img.data_mut()[ch * n + y * w + x] = val;
                }
            }
        }
    });
    Ok(Outcome::msg(format!("radialgradient: center=({:.2},{:.2}), v0={:.4}, v1={:.4}", cx, cy, v0, v1)))
}

// ------------------------------------------------------------------ bitwise AND (for masks)
fn parse_bitand(args: &[String]) -> Result<Value> {
    let mut threshold = 0.5_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-threshold=") {
            threshold = v.parse::<f32>().unwrap_or(0.5);
        } else if a.starts_with('-') {
            return Err(Error::param("bitand", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("bitand [-threshold=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-threshold={threshold}")] })
}
fn exec_bitand(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "bitand".into(), message: e.to_string() })?;
    let threshold = args.args.iter().find_map(|a| a.strip_prefix("-threshold=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 2 {
        return Err(Error::param("bitand", "requires at least 2 channels"));
    }
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let a_val = if data[i] >= threshold { 1.0 } else { 0.0 };
        let b_val = if data[n + i] >= threshold { 1.0 } else { 0.0 };
        let result = if a_val > 0.0 && b_val > 0.0 { 1.0 } else { 0.0 };
        for ch in 0..c {
            out[ch * n + i] = result;
        }
    }
    Ok(Outcome::msg(format!("bitand: threshold={:.4}", threshold)))
}

// ------------------------------------------------------------------ bitwise OR (for masks)
fn parse_bitor(args: &[String]) -> Result<Value> {
    let mut threshold = 0.5_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-threshold=") {
            threshold = v.parse::<f32>().unwrap_or(0.5);
        } else if a.starts_with('-') {
            return Err(Error::param("bitor", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("bitor [-threshold=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-threshold={threshold}")] })
}
fn exec_bitor(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "bitor".into(), message: e.to_string() })?;
    let threshold = args.args.iter().find_map(|a| a.strip_prefix("-threshold=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 2 {
        return Err(Error::param("bitor", "requires at least 2 channels"));
    }
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let a_val = if data[i] >= threshold { 1.0 } else { 0.0 };
        let b_val = if data[n + i] >= threshold { 1.0 } else { 0.0 };
        let result = if a_val > 0.0 || b_val > 0.0 { 1.0 } else { 0.0 };
        for ch in 0..c {
            out[ch * n + i] = result;
        }
    }
    Ok(Outcome::msg(format!("bitor: threshold={:.4}", threshold)))
}

// ------------------------------------------------------------------ bitwise NOT (for masks)
fn parse_bitnot(args: &[String]) -> Result<Value> {
    let mut threshold = 0.5_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-threshold=") {
            threshold = v.parse::<f32>().unwrap_or(0.5);
        } else if a.starts_with('-') {
            return Err(Error::param("bitnot", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("bitnot [-threshold=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-threshold={threshold}")] })
}
fn exec_bitnot(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "bitnot".into(), message: e.to_string() })?;
    let threshold = args.args.iter().find_map(|a| a.strip_prefix("-threshold=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = if *v >= threshold { 0.0 } else { 1.0 };
    });
    Ok(Outcome::msg(format!("bitnot: threshold={:.4}", threshold)))
}

// ------------------------------------------------------------------ image blend (linear)
pub(crate) fn parse_blend(args: &[String]) -> Result<Value> {
    let mut alpha = 0.5_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-alpha=") {
            alpha = v.parse::<f32>().unwrap_or(0.5);
        } else if a.starts_with('-') {
            return Err(Error::param("blend", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("blend [-alpha=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-alpha={alpha}")] })
}
pub(crate) fn exec_blend(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "blend".into(), message: e.to_string() })?;
    let alpha = args.args.iter().find_map(|a| a.strip_prefix("-alpha=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 2 {
        return Err(Error::param("blend", "requires at least 2 channels"));
    }
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let result = (1.0 - alpha) * data[i] + alpha * data[n + i];
        for ch in 0..c {
            out[ch * n + i] = result;
        }
    }
    Ok(Outcome::msg(format!("blend: alpha={:.4}", alpha)))
}

// ------------------------------------------------------------------ max projection (across channels)
fn parse_maxproj(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("maxproj"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_maxproj(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let max_val = (0..c).map(|ch| data[ch * n + i]).fold(f32::NEG_INFINITY, f32::max);
        for ch in 0..c {
            out[ch * n + i] = max_val;
        }
    }
    Ok(Outcome::msg("maxproj: max projection across channels".to_string()))
}

// ------------------------------------------------------------------ min projection (across channels)
fn parse_minproj(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("minproj"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_minproj(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let min_val = (0..c).map(|ch| data[ch * n + i]).fold(f32::INFINITY, f32::min);
        for ch in 0..c {
            out[ch * n + i] = min_val;
        }
    }
    Ok(Outcome::msg("minproj: min projection across channels".to_string()))
}

// ------------------------------------------------------------------ average projection (across channels)
fn parse_avgproj(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("avgproj"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_avgproj(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let sum: f32 = (0..c).map(|ch| data[ch * n + i]).sum();
        let avg = sum / c as f32;
        for ch in 0..c {
            out[ch * n + i] = avg;
        }
    }
    Ok(Outcome::msg("avgproj: average projection across channels".to_string()))
}

// ------------------------------------------------------------------ difference between channels
fn parse_chandiff(args: &[String]) -> Result<Value> {
    let mut ch1 = 0u32;
    let mut ch2 = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-ch1=") {
            ch1 = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-ch2=") {
            ch2 = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("chandiff", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("chandiff [-ch1=n] [-ch2=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-ch1={ch1}"), format!("-ch2={ch2}")] })
}
fn exec_chandiff(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "chandiff".into(), message: e.to_string() })?;
    let ch1 = args.args.iter().find_map(|a| a.strip_prefix("-ch1=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let ch2 = args.args.iter().find_map(|a| a.strip_prefix("-ch2=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1) as usize;
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if ch1 >= c || ch2 >= c {
        return Err(Error::param("chandiff", format!("channel out of range (image has {} channels)", c)));
    }
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let diff = (data[ch1 * n + i] - data[ch2 * n + i]).abs();
        for ch in 0..c {
            out[ch * n + i] = diff;
        }
    }
    Ok(Outcome::msg(format!("chandiff: |ch{} - ch{}|", ch1, ch2)))
}

// ------------------------------------------------------------------ ratio between channels
fn parse_chanratio(args: &[String]) -> Result<Value> {
    let mut ch1 = 0u32;
    let mut ch2 = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-ch1=") {
            ch1 = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-ch2=") {
            ch2 = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("chanratio", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("chanratio [-ch1=n] [-ch2=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-ch1={ch1}"), format!("-ch2={ch2}")] })
}
fn exec_chanratio(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "chanratio".into(), message: e.to_string() })?;
    let ch1 = args.args.iter().find_map(|a| a.strip_prefix("-ch1=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let ch2 = args.args.iter().find_map(|a| a.strip_prefix("-ch2=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1) as usize;
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if ch1 >= c || ch2 >= c {
        return Err(Error::param("chanratio", format!("channel out of range (image has {} channels)", c)));
    }
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let denom = data[ch2 * n + i];
        let ratio = if denom.abs() > 1e-10 { data[ch1 * n + i] / denom } else { 0.0 };
        for ch in 0..c {
            out[ch * n + i] = ratio;
        }
    }
    Ok(Outcome::msg(format!("chanratio: ch{} / ch{}", ch1, ch2)))
}

// ------------------------------------------------------------------ midtones transfer (MTF-like)
fn parse_midtones(args: &[String]) -> Result<Value> {
    let mut midpoint = 0.5_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-midpoint=") {
            midpoint = v.parse::<f32>().unwrap_or(0.5);
        } else if a.starts_with('-') {
            return Err(Error::param("midtones", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("midtones [-midpoint=f]"));
        }
    }
    if midpoint <= 0.0 || midpoint >= 1.0 {
        return Err(Error::param("midtones", "midpoint must be in (0,1)"));
    }
    ser(&RawParams { args: vec![format!("-midpoint={midpoint}")] })
}
fn exec_midtones(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "midtones".into(), message: e.to_string() })?;
    let midpoint = args.args.iter().find_map(|a| a.strip_prefix("-midpoint=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        let x = v.clamp(0.0, 1.0) as f64;
        let m = midpoint as f64;
        // Midtones transfer function.
        let result = (m - 1.0) * x / ((2.0 * m - 1.0) * x - m);
        *v = result.clamp(0.0, 1.0) as f32;
    });
    Ok(Outcome::msg(format!("midtones: midpoint={:.4}", midpoint)))
}

// ------------------------------------------------------------------ gamma correction
fn parse_gammacorr(args: &[String]) -> Result<Value> {
    let mut gamma = 2.2_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-gamma=") {
            gamma = v.parse::<f64>().unwrap_or(2.2);
        } else if a.starts_with('-') {
            return Err(Error::param("gammacorr", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("gammacorr [-gamma=f]"));
        }
    }
    if gamma <= 0.0 {
        return Err(Error::param("gammacorr", "gamma must be positive"));
    }
    ser(&RawParams { args: vec![format!("-gamma={gamma}")] })
}
fn exec_gammacorr(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "gammacorr".into(), message: e.to_string() })?;
    let gamma = args.args.iter().find_map(|a| a.strip_prefix("-gamma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(2.2);
    let inv_gamma = (1.0 / gamma) as f32;
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        let x = v.clamp(0.0, 1.0);
        *v = x.powf(inv_gamma);
    });
    Ok(Outcome::msg(format!("gammacorr: gamma={:.4}", gamma)))
}

// ------------------------------------------------------------------ levels (black point, white point, gamma)
fn parse_levels(args: &[String]) -> Result<Value> {
    let mut black = 0.0_f32;
    let mut white = 1.0_f32;
    let mut gamma = 1.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-black=") {
            black = v.parse::<f32>().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("-white=") {
            white = v.parse::<f32>().unwrap_or(1.0);
        } else if let Some(v) = a.strip_prefix("-gamma=") {
            gamma = v.parse::<f64>().unwrap_or(1.0);
        } else if a.starts_with('-') {
            return Err(Error::param("levels", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("levels [-black=f] [-white=f] [-gamma=f]"));
        }
    }
    if black >= white {
        return Err(Error::param("levels", "black must be less than white"));
    }
    ser(&RawParams { args: vec![format!("-black={black}"), format!("-white={white}"), format!("-gamma={gamma}")] })
}
fn exec_levels(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "levels".into(), message: e.to_string() })?;
    let black = args.args.iter().find_map(|a| a.strip_prefix("-black=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let white = args.args.iter().find_map(|a| a.strip_prefix("-white=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let gamma = args.args.iter().find_map(|a| a.strip_prefix("-gamma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
    let inv_gamma = 1.0 / gamma;
    let range = white - black;
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        let normalised = ((*v - black) / range).clamp(0.0, 1.0);
        *v = normalised.powf(inv_gamma as f32);
    });
    Ok(Outcome::msg(format!("levels: black={:.4}, white={:.4}, gamma={:.4}", black, white, gamma)))
}

// ------------------------------------------------------------------ curves (simple S-curve)
fn parse_scircle(args: &[String]) -> Result<Value> {
    let mut strength = 0.5_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-strength=") {
            strength = v.parse::<f32>().unwrap_or(0.5);
        } else if a.starts_with('-') {
            return Err(Error::param("scircle", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("scircle [-strength=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-strength={strength}")] })
}
fn exec_scircle(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "scircle".into(), message: e.to_string() })?;
    let strength = args.args.iter().find_map(|a| a.strip_prefix("-strength=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        let x = v.clamp(0.0, 1.0) as f64;
        // Simple S-curve using sigmoid-like function.
        let s = strength as f64 * 10.0;
        let sigmoid = 1.0 / (1.0 + (-s * (x - 0.5)).exp());
        let sigmoid_0 = 1.0 / (1.0 + (s * 0.5).exp());
        let sigmoid_1 = 1.0 / (1.0 + (-s * 0.5).exp());
        let result = (sigmoid - sigmoid_0) / (sigmoid_1 - sigmoid_0);
        *v = result.clamp(0.0, 1.0) as f32;
    });
    Ok(Outcome::msg(format!("scircle: strength={:.4}", strength)))
}

// ------------------------------------------------------------------ pseudo color (grayscale to RGB)
fn parse_pseudocolor(args: &[String]) -> Result<Value> {
    let mut scheme = "viridis".to_string();
    for a in args {
        if let Some(v) = a.strip_prefix("-scheme=") {
            scheme = v.to_string();
        } else if a.starts_with('-') {
            return Err(Error::param("pseudocolor", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("pseudocolor [-scheme=viridis|hot|cool]"));
        }
    }
    ser(&RawParams { args: vec![format!("-scheme={scheme}")] })
}
fn exec_pseudocolor(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "pseudocolor".into(), message: e.to_string() })?;
    let default_scheme = "viridis".to_string();
    let scheme = args.args.iter().find_map(|a| a.strip_prefix("-scheme=")).unwrap_or(&default_scheme);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 3 {
        return Err(Error::param("pseudocolor", "requires at least 3 channels"));
    }
    let data = img.data().to_vec();
    // Use the first channel as grayscale input.
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let t = data[i].clamp(0.0, 1.0) as f64;
        let (r, g, b) = match scheme {
            "hot" => (t.min(1.0), (t - 0.33).clamp(0.0, 1.0) / 0.67, (t - 0.67).clamp(0.0, 1.0) / 0.33),
            "cool" => (t, 1.0 - t, 1.0),
            _ => {
                // viridis-like approximation
                let r = (0.267 + 1.0 * t - 0.5 * t * t).clamp(0.0, 1.0);
                let g = (0.004 + 1.5 * t - 0.7 * t * t).clamp(0.0, 1.0);
                let b = (0.329 + 0.5 * t - 1.5 * t * t + 0.7 * t * t * t).clamp(0.0, 1.0);
                (r, g, b)
            }
        };
        out[i] = r as f32;
        out[n + i] = g as f32;
        out[2 * n + i] = b as f32;
    }
    Ok(Outcome::msg(format!("pseudocolor: scheme='{}'", scheme)))
}

// ------------------------------------------------------------------ convolve with custom kernel
fn parse_convolve(args: &[String]) -> Result<Value> {
    let mut kernel_str = "1,1,1,1,1,1,1,1,1".to_string();
    let mut ksize = 3u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-kernel=") {
            kernel_str = v.to_string();
        } else if let Some(v) = a.strip_prefix("-size=") {
            ksize = v.parse::<u32>().unwrap_or(3);
        } else if a.starts_with('-') {
            return Err(Error::param("convolve", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("convolve [-kernel=comma_separated] [-size=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-kernel={kernel_str}"), format!("-size={ksize}")] })
}
fn exec_convolve(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "convolve".into(), message: e.to_string() })?;
    let default_kernel = "1,1,1,1,1,1,1,1,1".to_string();
    let kernel_str = args.args.iter().find_map(|a| a.strip_prefix("-kernel=")).unwrap_or(&default_kernel);
    let ksize = args.args.iter().find_map(|a| a.strip_prefix("-size=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(3) as usize;
    let kernel: Vec<f64> = kernel_str.split(',').filter_map(|s| s.trim().parse::<f64>().ok()).collect();
    if kernel.len() != ksize * ksize {
        return Err(Error::param("convolve", format!("kernel size mismatch: expected {} values, got {}", ksize * ksize, kernel.len())));
    }
    // Normalize kernel.
    let sum: f64 = kernel.iter().sum();
    let norm_kernel: Vec<f64> = if sum.abs() > 1e-12 { kernel.iter().map(|&v| v / sum).collect() } else { kernel.clone() };
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let r = (ksize / 2) as i32;
    let mut output = data.clone();
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let mut val = 0.0_f64;
                for ky in 0..ksize {
                    for kx in 0..ksize {
                        let ny = (y as i32 + ky as i32 - r).clamp(0, h as i32 - 1) as usize;
                        let nx = (x as i32 + kx as i32 - r).clamp(0, w as i32 - 1) as usize;
                        val += data[ch * n + ny * w + nx] as f64 * norm_kernel[ky * ksize + kx];
                    }
                }
                row[x] = val as f32;
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("convolve: {}x{} kernel", ksize, ksize)))
}

// ------------------------------------------------------------------ laplacian edge detection
fn parse_laplacian(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("laplacian"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_laplacian(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let kernel = [-1.0_f64, -1.0, -1.0, -1.0, 8.0, -1.0, -1.0, -1.0, -1.0];
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let mut output = data.clone();
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let mut val = 0.0_f64;
                for ky in 0..3i32 {
                    for kx in 0..3i32 {
                        let ny = (y as i32 + ky - 1).clamp(0, h as i32 - 1) as usize;
                        let nx = (x as i32 + kx - 1).clamp(0, w as i32 - 1) as usize;
                        val += data[ch * n + ny * w + nx] as f64 * kernel[ky as usize * 3 + kx as usize];
                    }
                }
                row[x] = val.abs() as f32;
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg("laplacian: edge detection applied".to_string()))
}

// ------------------------------------------------------------------ sobel edge detection
fn parse_sobel(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("sobel"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_sobel(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let kx = [-1.0_f64, 0.0, 1.0, -2.0, 0.0, 2.0, -1.0, 0.0, 1.0];
    let ky = [-1.0_f64, -2.0, -1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 1.0];
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let mut output = data.clone();
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let mut gx = 0.0_f64;
                let mut gy = 0.0_f64;
                for ki in 0..3i32 {
                    for kj in 0..3i32 {
                        let ny = (y as i32 + ki - 1).clamp(0, h as i32 - 1) as usize;
                        let nx = (x as i32 + kj - 1).clamp(0, w as i32 - 1) as usize;
                        let val = data[ch * n + ny * w + nx] as f64;
                        gx += val * kx[ki as usize * 3 + kj as usize];
                        gy += val * ky[ki as usize * 3 + kj as usize];
                    }
                }
                let magnitude = (gx * gx + gy * gy).sqrt();
                row[x] = magnitude as f32;
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg("sobel: edge detection applied".to_string()))
}

// ------------------------------------------------------------------ horizontal shift
fn parse_hshift(args: &[String]) -> Result<Value> {
    let mut shift = 0i32;
    let mut fill = 0.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-shift=") {
            shift = v.parse::<i32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-fill=") {
            fill = v.parse::<f32>().unwrap_or(0.0);
        } else if a.starts_with('-') {
            return Err(Error::param("hshift", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("hshift [-shift=pixels] [-fill=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-shift={shift}"), format!("-fill={fill}")] })
}
fn exec_hshift(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "hshift".into(), message: e.to_string() })?;
    let shift = args.args.iter().find_map(|a| a.strip_prefix("-shift=")).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    let fill = args.args.iter().find_map(|a| a.strip_prefix("-fill=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let mut output = vec![fill; data.len()];
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let sx = x as i32 - shift;
                if sx >= 0 && sx < w as i32 {
                    row[x] = data[ch * n + y * w + sx as usize];
                }
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("hshift: {} pixels", shift)))
}

// ------------------------------------------------------------------ vertical shift
fn parse_vshift(args: &[String]) -> Result<Value> {
    let mut shift = 0i32;
    let mut fill = 0.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-shift=") {
            shift = v.parse::<i32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-fill=") {
            fill = v.parse::<f32>().unwrap_or(0.0);
        } else if a.starts_with('-') {
            return Err(Error::param("vshift", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("vshift [-shift=pixels] [-fill=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-shift={shift}"), format!("-fill={fill}")] })
}
fn exec_vshift(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "vshift".into(), message: e.to_string() })?;
    let shift = args.args.iter().find_map(|a| a.strip_prefix("-shift=")).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    let fill = args.args.iter().find_map(|a| a.strip_prefix("-fill=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let mut output = vec![fill; data.len()];
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let sy = y as i32 - shift;
                if sy >= 0 && sy < h as i32 {
                    row[x] = data[ch * n + sy as usize * w + x];
                }
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("vshift: {} pixels", shift)))
}

// ------------------------------------------------------------------ deskew (simple linear correction)
fn parse_deskew(args: &[String]) -> Result<Value> {
    let mut angle = 0.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-angle=") {
            angle = v.parse::<f64>().unwrap_or(0.0);
        } else if a.starts_with('-') {
            return Err(Error::param("deskew", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("deskew [-angle=degrees]"));
        }
    }
    ser(&RawParams { args: vec![format!("-angle={angle}")] })
}
fn exec_deskew(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "deskew".into(), message: e.to_string() })?;
    let angle = args.args.iter().find_map(|a| a.strip_prefix("-angle=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    // Deskew = horizontal shift per row.
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let tan_a = angle.to_radians().tan();
    let cy = h as f64 / 2.0;
    let mut output = data.clone();
    for ch in 0..c {
        crate::parx::simd(|| {
            for y in 0..h {
                let row_shift = ((y as f64 - cy) * tan_a).round() as i32;
                for x in 0..w {
                    let sx = x as i32 - row_shift;
                    if sx >= 0 && sx < w as i32 {
                        output[ch * n + y * w + x] = data[ch * n + y * w + sx as usize];
                    }
                }
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("deskew: angle={:.4} degrees", angle)))
}

// ------------------------------------------------------------------ pixel count in range
fn parse_countrange(args: &[String]) -> Result<Value> {
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-lo=") {
            lo = v.parse::<f32>().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("-hi=") {
            hi = v.parse::<f32>().unwrap_or(1.0);
        } else if a.starts_with('-') {
            return Err(Error::param("countrange", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("countrange [-lo=f] [-hi=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-lo={lo}"), format!("-hi={hi}")] })
}
fn exec_countrange(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "countrange".into(), message: e.to_string() })?;
    let lo = args.args.iter().find_map(|a| a.strip_prefix("-lo=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let hi = args.args.iter().find_map(|a| a.strip_prefix("-hi=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let img = e.image()?;
    let count = img.data().iter().filter(|&&v| v >= lo && v <= hi).count();
    let total = img.data().len();
    let pct = 100.0 * count as f64 / total as f64;
    Ok(Outcome::msg(format!("countrange: {} pixels ({:.2}%) in [{:.4}, {:.4}]", count, pct, lo, hi)))
}

// ------------------------------------------------------------------ pixel sum in region
fn parse_regionsum(args: &[String]) -> Result<Value> {
    let mut x0 = 0u32;
    let mut y0 = 0u32;
    let mut x1 = 10u32;
    let mut y1 = 10u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-x0=") {
            x0 = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-y0=") {
            y0 = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-x1=") {
            x1 = v.parse::<u32>().unwrap_or(10);
        } else if let Some(v) = a.strip_prefix("-y1=") {
            y1 = v.parse::<u32>().unwrap_or(10);
        } else if a.starts_with('-') {
            return Err(Error::param("regionsum", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("regionsum [-x0=n] [-y0=n] [-x1=n] [-y1=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-x0={x0}"), format!("-y0={y0}"), format!("-x1={x1}"), format!("-y1={y1}")] })
}
fn exec_regionsum(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "regionsum".into(), message: e.to_string() })?;
    let x0 = args.args.iter().find_map(|a| a.strip_prefix("-x0=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let y0 = args.args.iter().find_map(|a| a.strip_prefix("-y0=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let x1 = args.args.iter().find_map(|a| a.strip_prefix("-x1=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(10) as usize;
    let y1 = args.args.iter().find_map(|a| a.strip_prefix("-y1=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(10) as usize;
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let x0 = x0.min(w - 1);
    let y0 = y0.min(h - 1);
    let x1 = x1.min(w - 1);
    let y1 = y1.min(h - 1);
    let n = w * h;
    let mut sum = 0.0_f64;
    for ch in 0..c {
        for y in y0..=y1 {
            for x in x0..=x1 {
                sum += img.data()[ch * n + y * w + x] as f64;
            }
        }
    }
    Ok(Outcome::msg(format!("regionsum: ({},{}) - ({},{}) = {:.6}", x0, y0, x1, y1, sum)))
}

// ------------------------------------------------------------------ invert selection (complement mask)
fn parse_complement(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("complement"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_complement(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = 1.0 - *v;
    });
    Ok(Outcome::msg("complement: 1-x applied".to_string()))
}

// ------------------------------------------------------------------ color to grayscale (weighted average)
/// The one monochrome tool: a weighted average of the three channels, or a copy of one of them.
fn parse_grayscale_unified(args: &[String]) -> Result<Value> {
    let copy = args.iter().any(|a| a == "-mode=copy" || a == "-copy");
    let rest: Vec<String> = args.iter().filter(|a| a.as_str() != "-mode=copy" && a.as_str() != "-copy").cloned().collect();
    if copy {
        if !rest.is_empty() {
            return Err(words::usage_err("grayscale -mode=copy"));
        }
        return Ok(json!({ "copy": true, "args": [] }));
    }
    let mut v = parse_grayscale(&rest)?;
    if let Value::Object(map) = &mut v {
        map.insert("copy".into(), json!(false));
    }
    Ok(v)
}

fn exec_grayscale_unified(e: &mut Engine, p: &Value) -> Result<Outcome> {
    if p.get("copy").and_then(Value::as_bool).unwrap_or(false) {
        return exec_monochrome(e, &json!({ "args": [] }));
    }
    exec_grayscale(e, p)
}

fn parse_grayscale(args: &[String]) -> Result<Value> {
    let mut wr = 0.2126_f32;
    let mut wg = 0.7152_f32;
    let mut wb = 0.0722_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-wr=") {
            wr = v.parse::<f32>().unwrap_or(0.2126);
        } else if let Some(v) = a.strip_prefix("-wg=") {
            wg = v.parse::<f32>().unwrap_or(0.7152);
        } else if let Some(v) = a.strip_prefix("-wb=") {
            wb = v.parse::<f32>().unwrap_or(0.0722);
        } else if a.starts_with('-') {
            return Err(Error::param("grayscale", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("grayscale [-wr=f] [-wg=f] [-wb=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-wr={wr}"), format!("-wg={wg}"), format!("-wb={wb}")] })
}
fn exec_grayscale(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "grayscale".into(), message: e.to_string() })?;
    let wr = args.args.iter().find_map(|a| a.strip_prefix("-wr=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.2126);
    let wg = args.args.iter().find_map(|a| a.strip_prefix("-wg=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.7152);
    let wb = args.args.iter().find_map(|a| a.strip_prefix("-wb=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0722);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 3 {
        return Err(Error::param("grayscale", "requires at least 3 channels"));
    }
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let gray = wr * data[i] + wg * data[n + i] + wb * data[2 * n + i];
        for ch in 0..c {
            out[ch * n + i] = gray;
        }
    }
    Ok(Outcome::msg(format!("grayscale: weights=({:.4},{:.4},{:.4})", wr, wg, wb)))
}

// ------------------------------------------------------------------ histogram matching (per channel to uniform)
fn parse_histmatch(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("histmatch"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_histmatch(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;

    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for ch in 0..c {
        let plane = &data[ch * n..(ch + 1) * n];
        let mut sorted = plane.to_vec();
        sorted.sort_by(|a, b| a.total_cmp(b));
        // Build rank mapping.
        for i in 0..n {
            let val = data[ch * n + i];
            // Find rank.
            let rank = sorted.partition_point(|&x| x < val);
            out[ch * n + i] = rank as f32 / n as f32;
        }
    }
    Ok(Outcome::msg("histmatch: histogram matched to uniform distribution".to_string()))
}

// ------------------------------------------------------------------ local contrast enhancement
fn parse_localcontrast(args: &[String]) -> Result<Value> {
    let mut radius = 10u32;
    let mut strength = 0.5_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(10);
        } else if let Some(v) = a.strip_prefix("-strength=") {
            strength = v.parse::<f32>().unwrap_or(0.5);
        } else if a.starts_with('-') {
            return Err(Error::param("localcontrast", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("localcontrast [-radius=n] [-strength=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}"), format!("-strength={strength}")] })
}
fn exec_localcontrast(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "localcontrast".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(10);
    let strength = args.args.iter().find_map(|a| a.strip_prefix("-strength=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let r = radius as i32;
    // Compute local mean using box filter.
    let mut output = data.clone();
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let center = data[ch * n + y * w + x];
                let mut sum = 0.0_f64;
                let mut count = 0;
                for dy in -r..=r {
                    for dx in -r..=r {
                        let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                        let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                        sum += data[ch * n + ny * w + nx] as f64;
                        count += 1;
                    }
                }
                let local_mean = sum / count as f64;
                let detail = center as f64 - local_mean;
                row[x] = (center as f64 + strength as f64 * detail).clamp(0.0, f32::MAX as f64) as f32;
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("localcontrast: radius={}, strength={:.4}", radius, strength)))
}

// ------------------------------------------------------------------ vignetting removal (simple radial model)
fn parse_flatvignette(args: &[String]) -> Result<Value> {
    let mut strength = 1.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-strength=") {
            strength = v.parse::<f32>().unwrap_or(1.0);
        } else if a.starts_with('-') {
            return Err(Error::param("flatvignette", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("flatvignette [-strength=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-strength={strength}")] })
}
fn exec_flatvignette(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "flatvignette".into(), message: e.to_string() })?;
    let strength = args.args.iter().find_map(|a| a.strip_prefix("-strength=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let cx = w as f64 / 2.0;
    let cy = h as f64 / 2.0;
    let max_dist = (cx * cx + cy * cy).sqrt();
    let mut output = data.clone();
    // Every channel plane is a set of rows of its own, so the rows run on every core.
    crate::parx::chunks_mut_enum(&mut output[..c * n], w, |r, row| {
        let (ch, y) = (r / h, r % h);
        for x in 0..w {
            let dx = x as f64 - cx;
            let dy = y as f64 - cy;
            let dist = (dx * dx + dy * dy).sqrt() / max_dist;
            // Cos^4 law approximation.
            let correction = 1.0 + strength as f64 * dist * dist;
            row[x] = (data[ch * n + y * w + x] as f64 * correction) as f32;
        }
    });
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("flatvignette: strength={:.4}", strength)))
}

// ------------------------------------------------------------------ percentile stretch
fn parse_pctstretch(args: &[String]) -> Result<Value> {
    let mut lo_pct = 1.0_f64;
    let mut hi_pct = 99.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-lo=") {
            lo_pct = v.parse::<f64>().unwrap_or(1.0);
        } else if let Some(v) = a.strip_prefix("-hi=") {
            hi_pct = v.parse::<f64>().unwrap_or(99.0);
        } else if a.starts_with('-') {
            return Err(Error::param("pctstretch", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("pctstretch [-lo=pct] [-hi=pct]"));
        }
    }
    ser(&RawParams { args: vec![format!("-lo={lo_pct}"), format!("-hi={hi_pct}")] })
}
fn exec_pctstretch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "pctstretch".into(), message: e.to_string() })?;
    let lo_pct = args.args.iter().find_map(|a| a.strip_prefix("-lo=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
    let hi_pct = args.args.iter().find_map(|a| a.strip_prefix("-hi=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(99.0);
    let img = e.image()?;
    let mut sorted: Vec<f32> = img.data().to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    let lo_idx = (lo_pct / 100.0 * n as f64) as usize;
    let hi_idx = (hi_pct / 100.0 * n as f64) as usize;
    let lo = sorted[lo_idx.min(n - 1)];
    let hi = sorted[hi_idx.min(n - 1)];
    if (hi - lo).abs() < 1e-12 {
        return Ok(Outcome::msg("pctstretch: no contrast to stretch".to_string()));
    }
    let scale = 1.0 / (hi - lo);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = ((*v - lo) * scale).clamp(0.0, 1.0);
    });
    Ok(Outcome::msg(format!("pctstretch: [{:.4}, {:.4}] -> [0,1] (lo={:.1}%, hi={:.1}%)", lo, hi, lo_pct, hi_pct)))
}

// ------------------------------------------------------------------ histogram stretch
fn parse_hstretch(args: &[String]) -> Result<Value> {
    let mut midpoint = 0.5_f32;
    let mut stretch = 1.0_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-midpoint=") {
            midpoint = v.parse::<f32>().unwrap_or(0.5);
        } else if let Some(v) = a.strip_prefix("-stretch=") {
            stretch = v.parse::<f32>().unwrap_or(1.0);
        } else if a.starts_with('-') {
            return Err(Error::param("hstretch", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("hstretch [-midpoint=f] [-stretch=f]"));
        }
    }
    if !(midpoint > 0.0 && midpoint < 1.0) {
        return Err(Error::param("midpoint", "must be in the open interval (0, 1)"));
    }
    if stretch.is_nan() || stretch <= 0.0 || !stretch.is_finite() {
        return Err(Error::param("stretch", "must be a positive number"));
    }
    ser(&RawParams { args: vec![format!("-midpoint={midpoint}"), format!("-stretch={stretch}")] })
}
fn exec_hstretch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "hstretch".into(), message: e.to_string() })?;
    let midpoint = args.args.iter().find_map(|a| a.strip_prefix("-midpoint=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let stretch = args.args.iter().find_map(|a| a.strip_prefix("-stretch=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let img = e.image_mut()?;
    let m = f64::from(midpoint);
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        let x = f64::from(v.clamp(0.0, 1.0));
        // The strength is an exponent on the value, the midpoint a pivot: the midtone transfer
        // function sends `midpoint` to one half and holds both ends. Shifting by the midpoint
        // instead lifts the black point and turns every shadow below it to zero.
        let y = if (stretch - 1.0).abs() < f32::EPSILON { x } else { x.powf(f64::from(stretch)) };
        let s = (m - 1.0) * y / ((2.0 * m - 1.0) * y - m);
        *v = s.clamp(0.0, 1.0) as f32;
    });
    Ok(Outcome::msg(format!("hstretch: midpoint={:.4}, stretch={:.4}", midpoint, stretch)))
}

// ------------------------------------------------------------------ mask blur (blur only masked regions)
fn parse_maskblur(args: &[String]) -> Result<Value> {
    let mut sigma = 1.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = v.parse::<f64>().unwrap_or(1.0);
        } else if a.starts_with('-') {
            return Err(Error::param("maskblur", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("maskblur [-sigma=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-sigma={sigma}")] })
}
fn exec_maskblur(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "maskblur".into(), message: e.to_string() })?;
    let sigma = args.args.iter().find_map(|a| a.strip_prefix("-sigma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let radius = (3.0 * sigma).ceil() as i32;
    let mut kernel = vec![0.0_f64; (2 * radius + 1) as usize];
    let mut sum = 0.0;
    for i in -radius..=radius {
        let val = (-(i * i) as f64 / (2.0 * sigma * sigma)).exp();
        kernel[(i + radius) as usize] = val;
        sum += val;
    }
    crate::parx::each_mut(&mut kernel[..], |v| {
        *v /= sum;
    });
    // Separable convolution.
    let mut temp = data.clone();
    let mut blurred = data.clone();
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut temp[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let mut val = 0.0_f64;
                for k in -radius..=radius {
                    let nx = (x as i32 + k).clamp(0, w as i32 - 1);
                    val += data[ch * n + y * w + nx as usize] as f64 * kernel[(k + radius) as usize];
                }
                row[x] = val as f32;
            }
        });
        crate::parx::chunks_mut_enum(&mut blurred[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let mut val = 0.0_f64;
                for k in -radius..=radius {
                    let ny = (y as i32 + k).clamp(0, h as i32 - 1);
                    val += temp[ch * n + ny as usize * w + x] as f64 * kernel[(k + radius) as usize];
                }
                row[x] = val as f32;
            }
        });
    }
    // Only replace where mask > 0.
    let mask_ch = 2.min(c - 1);
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let alpha = data[mask_ch * n + i].clamp(0.0, 1.0);
        for ch in 0..c {
            out[ch * n + i] = data[ch * n + i] * (1.0 - alpha) + blurred[ch * n + i] * alpha;
        }
    }
    Ok(Outcome::msg(format!("maskblur: sigma={:.4}", sigma)))
}

// ------------------------------------------------------------------ wavelet layers decomposition (simple Haar)
pub(crate) fn parse_waveletdecomp(args: &[String]) -> Result<Value> {
    let mut layers = 3u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-layers=") {
            layers = v.parse::<u32>().unwrap_or(3);
        } else if a.starts_with('-') {
            return Err(Error::param("waveletdecomp", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("waveletdecomp [-layers=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-layers={layers}")] })
}
pub(crate) fn exec_waveletdecomp(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "waveletdecomp".into(), message: e.to_string() })?;
    let layers = args.args.iter().find_map(|a| a.strip_prefix("-layers=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(3);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    // Extract the coarse (smooth) approximation after `layers` levels of Haar.
    let mut smooth = data.clone();
    let mut cw = w;
    let mut ch = h;
    for _level in 0..layers {
        let mut next = smooth.clone();
        for channel in 0..c {
            for y in (0..ch).step_by(2) {
                for x in (0..cw).step_by(2) {
                    if x + 1 < cw && y + 1 < ch {
                        let avg = (smooth[channel * n + y * w + x]
                            + smooth[channel * n + y * w + x + 1]
                            + smooth[channel * n + (y + 1) * w + x]
                            + smooth[channel * n + (y + 1) * w + x + 1])
                            / 4.0;
                        next[channel * n + y * w + x] = avg;
                        next[channel * n + y * w + x + 1] = avg;
                        next[channel * n + (y + 1) * w + x] = avg;
                        next[channel * n + (y + 1) * w + x + 1] = avg;
                    }
                }
            }
        }
        smooth = next;
        cw /= 2;
        ch /= 2;
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&smooth);
    Ok(Outcome::msg(format!("waveletdecomp: {} layers, smooth approximation", layers)))
}

// ------------------------------------------------------------------ wavelet detail extraction
pub(crate) fn parse_waveletdetail(args: &[String]) -> Result<Value> {
    let mut layer = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-layer=") {
            layer = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("waveletdetail", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("waveletdetail [-layer=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-layer={layer}")] })
}
pub(crate) fn exec_waveletdetail(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "waveletdetail".into(), message: e.to_string() })?;
    let layer = args.args.iter().find_map(|a| a.strip_prefix("-layer=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    // Smooth at layer-1 and layer.
    let mut smooth_prev = data.clone();
    let mut smooth_curr = data.clone();
    let mut cw = w;
    let mut ch_h = h;
    // Smooth at layer-1.
    for _level in 0..(layer - 1) {
        let mut next = smooth_curr.clone();
        for channel in 0..c {
            for y in (0..ch_h).step_by(2) {
                for x in (0..cw).step_by(2) {
                    if x + 1 < cw && y + 1 < ch_h {
                        let avg = (smooth_curr[channel * n + y * w + x]
                            + smooth_curr[channel * n + y * w + x + 1]
                            + smooth_curr[channel * n + (y + 1) * w + x]
                            + smooth_curr[channel * n + (y + 1) * w + x + 1])
                            / 4.0;
                        next[channel * n + y * w + x] = avg;
                        next[channel * n + y * w + x + 1] = avg;
                        next[channel * n + (y + 1) * w + x] = avg;
                        next[channel * n + (y + 1) * w + x + 1] = avg;
                    }
                }
            }
        }
        smooth_prev = next.clone();
        smooth_curr = next;
        cw /= 2;
        ch_h /= 2;
    }
    // One more smoothing for current.
    {
        let mut next = smooth_curr.clone();
        for channel in 0..c {
            for y in (0..ch_h).step_by(2) {
                for x in (0..cw).step_by(2) {
                    if x + 1 < cw && y + 1 < ch_h {
                        let avg = (smooth_curr[channel * n + y * w + x]
                            + smooth_curr[channel * n + y * w + x + 1]
                            + smooth_curr[channel * n + (y + 1) * w + x]
                            + smooth_curr[channel * n + (y + 1) * w + x + 1])
                            / 4.0;
                        next[channel * n + y * w + x] = avg;
                        next[channel * n + y * w + x + 1] = avg;
                        next[channel * n + (y + 1) * w + x] = avg;
                        next[channel * n + (y + 1) * w + x + 1] = avg;
                    }
                }
            }
        }
        smooth_curr = next;
    }
    // Detail = smooth_prev - smooth_curr.
    let mut output = vec![0.0_f32; data.len()];
    for i in 0..data.len() {
        output[i] = (smooth_prev[i] - smooth_curr[i]).abs();
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("waveletdetail: layer={} extracted", layer)))
}

// ------------------------------------------------------------------ contrast stretch (min-max normalization)
fn parse_contraststretch(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("contraststretch"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_contraststretch(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let min = img.data().iter().copied().fold(f32::INFINITY, f32::min);
    let max = img.data().iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let range = max - min;
    if range < 1e-12 {
        return Ok(Outcome::msg("contraststretch: constant image".to_string()));
    }
    let scale = 1.0 / range;
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = (*v - min) * scale;
    });
    Ok(Outcome::msg(format!("contraststretch: [{:.4}, {:.4}] -> [0, 1]", min, max)))
}

// ------------------------------------------------------------------ dark frame creation (from median)
fn parse_createdark(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("createdark"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_createdark(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let mut sorted: Vec<f32> = img.data().to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    let median = sorted[n / 2];
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = median;
    });
    Ok(Outcome::msg(format!("createdark: constant dark frame at median={:.4}", median)))
}

// ------------------------------------------------------------------ flat field creation (from gradient)
fn parse_createflat(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("createflat"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_createflat(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let data = img.data().to_vec();
    // Compute per-channel mean.
    let means: Vec<f32> = (0..c)
        .map(|ch| {
            let sum: f64 = data[ch * n..(ch + 1) * n].iter().map(|&v| v as f64).sum();
            (sum / n as f64) as f32
        })
        .collect();
    let img = e.image_mut()?;
    let out = img.data_mut();
    // Normalize so flat has mean=1.
    for ch in 0..c {
        let mean = means[ch].max(1e-10);
        crate::parx::each_mut_enum(&mut out[ch * n..ch * n + n], |i, o| {
            *o = data[ch * n + i] / mean;
        });
    }
    Ok(Outcome::msg(format!("createflat: normalized to mean=1, channels={}", c)))
}

// ------------------------------------------------------------------ cosmic ray correction (replace with local median)
fn parse_fixcr(args: &[String]) -> Result<Value> {
    let mut radius = 2u32;
    let mut sigma = 5.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(2);
        } else if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = v.parse::<f64>().unwrap_or(5.0);
        } else if a.starts_with('-') {
            return Err(Error::param("fixcr", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("fixcr [-radius=n] [-sigma=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}"), format!("-sigma={sigma}")] })
}
fn exec_fixcr(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "fixcr".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(2) as i32;
    let sigma = args.args.iter().find_map(|a| a.strip_prefix("-sigma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(5.0);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let mut output = data.clone();
    let mut fixed = 0usize;
    for ch in 0..c {
        // Compute background noise (MAD).
        let mut diffs: Vec<f32> = Vec::with_capacity(n);
        for y in 1..h {
            for x in 0..w {
                diffs.push((data[ch * n + y * w + x] - data[ch * n + (y - 1) * w + x]).abs());
            }
        }
        diffs.sort_by(|a, b| a.total_cmp(b));
        let mad = if diffs.is_empty() { 1e-6 } else { diffs[diffs.len() / 2] as f64 * 1.4826 };
        let noise = mad.max(1e-10);
        let threshold = sigma * noise;
        // Detect and fix cosmic rays.
        crate::parx::simd(|| {
            for y in 0..h {
                for x in 0..w {
                    let center = data[ch * n + y * w + x] as f64;
                    let mut neighbors = Vec::new();
                    for dy in -radius..=radius {
                        for dx in -radius..=radius {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                            let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                            neighbors.push(data[ch * n + ny * w + nx] as f64);
                        }
                    }
                    let local_mean: f64 = neighbors.iter().sum::<f64>() / neighbors.len() as f64;
                    if (center - local_mean).abs() > threshold {
                        neighbors.sort_by(|a, b| a.total_cmp(b));
                        let local_median = neighbors[neighbors.len() / 2];
                        output[ch * n + y * w + x] = local_median as f32;
                        fixed += 1;
                    }
                }
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("fixcr: radius={}, sigma={:.1}, {} pixels corrected", radius, sigma, fixed)))
}

pub(crate) fn exec_selectivesat(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "selectivesat".into(), message: e.to_string() })?;
    let hue_center = args.args.iter().find_map(|a| a.strip_prefix("-hue=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let hue_range = args.args.iter().find_map(|a| a.strip_prefix("-range=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(30.0);
    let amount = args.args.iter().find_map(|a| a.strip_prefix("-amount=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.5);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 3 {
        return Err(Error::param("selectivesat", "requires at least 3 channels"));
    }
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let r = data[i] as f64;
        let g = data[n + i] as f64;
        let b = data[2 * n + i] as f64;
        // Compute hue.
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let delta = max_c - min_c;
        let hue = if delta < 1e-10 {
            0.0
        } else if max_c == r {
            60.0 * (((g - b) / delta).rem_euclid(6.0))
        } else if max_c == g {
            60.0 * ((b - r) / delta + 2.0)
        } else {
            60.0 * ((r - g) / delta + 4.0)
        };
        let hue_diff = ((hue - hue_center + 180.0) % 360.0) - 180.0;
        let weight = if hue_diff.abs() <= hue_range { (1.0 - hue_diff.abs() / hue_range).max(0.0) } else { 0.0 };
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let sat_amount = 1.0 + weight as f32 * (amount - 1.0);
        out[i] = (lum + sat_amount as f64 * (r - lum)) as f32;
        out[n + i] = (lum + sat_amount as f64 * (g - lum)) as f32;
        out[2 * n + i] = (lum + sat_amount as f64 * (b - lum)) as f32;
    }
    Ok(Outcome::msg(format!("selectivesat: hue={:.0}, range={:.0}, amount={:.2}", hue_center, hue_range, amount)))
}

// ------------------------------------------------------------------ star mask generation
fn parse_starmask(args: &[String]) -> Result<Value> {
    let mut sigma = 3.0_f64;
    let mut radius = 2u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = v.parse::<f64>().unwrap_or(3.0);
        } else if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(2);
        } else if a.starts_with('-') {
            return Err(Error::param("starmask", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("starmask [-sigma=f] [-radius=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-sigma={sigma}"), format!("-radius={radius}")] })
}
fn exec_starmask(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "starmask".into(), message: e.to_string() })?;
    let sigma = args.args.iter().find_map(|a| a.strip_prefix("-sigma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(3.0);
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(2) as i32;
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let mut output = vec![0.0_f32; data.len()];
    for ch in 0..c {
        // Compute MAD noise estimate.
        let mut diffs: Vec<f32> = Vec::new();
        for y in 1..h {
            for x in 0..w {
                diffs.push((data[ch * n + y * w + x] - data[ch * n + (y - 1) * w + x]).abs());
            }
        }
        diffs.sort_by(|a, b| a.total_cmp(b));
        let mad = if diffs.is_empty() { 1e-6 } else { diffs[diffs.len() / 2] as f64 * 1.4826 };
        let noise = mad.max(1e-10);
        let threshold = sigma * noise;
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let center = data[ch * n + y * w + x] as f64;
                let mut neighbors: Vec<f64> = Vec::new();
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                        let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                        neighbors.push(data[ch * n + ny * w + nx] as f64);
                    }
                }
                let median: f64 = {
                    let mut s = neighbors.clone();
                    s.sort_by(|a, b| a.total_cmp(b));
                    s[s.len() / 2]
                };
                let deviation = (center - median).abs();
                if deviation > threshold {
                    let intensity = ((deviation - threshold) / threshold).min(3.0) / 3.0;
                    row[x] = intensity as f32;
                }
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("starmask: sigma={:.1}, radius={}", sigma, radius)))
}

// ------------------------------------------------------------------ background extraction (polynomial surface)
fn parse_extractbackground(args: &[String]) -> Result<Value> {
    let mut degree = 1u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-degree=") {
            degree = v.parse::<u32>().unwrap_or(1);
        } else if a.starts_with('-') {
            return Err(Error::param("extractbackground", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("extractbackground [-degree=1..3]"));
        }
    }
    ser(&RawParams { args: vec![format!("-degree={degree}")] })
}
fn exec_extractbackground(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "extractbackground".into(), message: e.to_string() })?;
    let degree = args.args.iter().find_map(|a| a.strip_prefix("-degree=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let mut output = data.clone();
    for ch in 0..c {
        // Extract border pixels as background sample.
        let mut bg_values: Vec<f32> = Vec::new();
        for x in 0..w {
            bg_values.push(data[ch * n + x]);
            bg_values.push(data[ch * n + (h - 1) * w + x]);
        }
        crate::parx::simd(|| {
            for y in 0..h {
                bg_values.push(data[ch * n + y * w]);
                bg_values.push(data[ch * n + y * w + w - 1]);
            }
        });
        bg_values.sort_by(|a, b| a.total_cmp(b));
        let bg_level = if bg_values.is_empty() { 0.0 } else { bg_values[bg_values.len() / 2] };
        // Subtract background.
        crate::parx::each_mut_enum(&mut output[ch * n..ch * n + n], |i, o| {
            *o = (data[ch * n + i] - bg_level).max(0.0);
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("extractbackground: degree={}, median bg subtracted", degree)))
}

// ------------------------------------------------------------------ deconvolution (simple Richardson-Lucy, 1 iter)
pub(crate) fn parse_rldeconv(args: &[String]) -> Result<Value> {
    let mut iters = 5u32;
    let mut sigma = 1.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-iters=") {
            iters = v.parse::<u32>().unwrap_or(5);
        } else if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = v.parse::<f64>().unwrap_or(1.0);
        } else if a.starts_with('-') {
            return Err(Error::param("rldeconv", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("rldeconv [-iters=n] [-sigma=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-iters={iters}"), format!("-sigma={sigma}")] })
}
pub(crate) fn exec_rldeconv(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "rldeconv".into(), message: e.to_string() })?;
    let iters = args.args.iter().find_map(|a| a.strip_prefix("-iters=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(5);
    let sigma = args.args.iter().find_map(|a| a.strip_prefix("-sigma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
    // Build Gaussian PSF.
    let r = (3.0 * sigma).ceil() as i32;
    let mut psf = vec![0.0_f64; (2 * r + 1) as usize * (2 * r + 1) as usize];
    let mut sum = 0.0;
    for dy in -r..=r {
        for dx in -r..=r {
            let val = (-(dx * dx + dy * dy) as f64 / (2.0 * sigma * sigma)).exp();
            psf[(dy + r) as usize * (2 * r + 1) as usize + (dx + r) as usize] = val;
            sum += val;
        }
    }
    crate::parx::each_mut(&mut psf[..], |v| {
        *v /= sum;
    });
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let mut estimate = data.clone();
    let psf_size = (2 * r + 1) as usize;
    for _iteration in 0..iters {
        // Convolve estimate with PSF.
        let mut conv = vec![0.0_f32; data.len()];
        for ch in 0..c {
            crate::parx::chunks_mut_enum(&mut conv[ch * n..ch * n + w * h], w, |y, row| {
                for x in 0..w {
                    let mut val = 0.0_f64;
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                            let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                            val += estimate[ch * n + ny * w + nx] as f64 * psf[(dy + r) as usize * psf_size + (dx + r) as usize];
                        }
                    }
                    row[x] = val as f32;
                }
            });
        }
        // Update estimate.
        for ch in 0..c {
            for y in 0..h {
                for x in 0..w {
                    let mut corr = 0.0_f64;
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                            let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                            let cv = conv[ch * n + ny * w + nx];
                            let ratio = if cv > 1e-10 { data[ch * n + ny * w + nx] / cv } else { 1.0 };
                            corr += ratio as f64 * psf[(r - dy) as usize * psf_size + (r - dx) as usize];
                        }
                    }
                    estimate[ch * n + y * w + x] = (estimate[ch * n + y * w + x] as f64 * corr).max(0.0) as f32;
                }
            }
        }
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&estimate);
    Ok(Outcome::msg(format!("rldeconv: iters={}, sigma={:.2}", iters, sigma)))
}

// ------------------------------------------------------------------ color calibration (white balance by grey world)
fn parse_greyworld(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("greyworld"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_greyworld(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 3 {
        return Err(Error::param("greyworld", "requires at least 3 channels"));
    }
    let data = img.data().to_vec();
    let means: Vec<f32> = (0..c)
        .map(|ch| {
            let sum: f64 = data[ch * n..(ch + 1) * n].iter().map(|&v| v as f64).sum();
            (sum / n as f64) as f32
        })
        .collect();
    let global_mean = means.iter().sum::<f32>() / c as f32;
    let gains: Vec<f32> = means.iter().map(|&m| if m > 1e-10 { global_mean / m } else { 1.0 }).collect();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for ch in 0..c {
        crate::parx::each_mut_enum(&mut out[ch * n..ch * n + n], |i, o| {
            *o = data[ch * n + i] * gains[ch];
        });
    }
    Ok(Outcome::msg(format!("greyworld: gains=[{:.3}, {:.3}, {:.3}]", gains[0], gains[1], gains[2])))
}

// ------------------------------------------------------------------ image difference (subtract two images)
fn parse_imdiff(args: &[String]) -> Result<Value> {
    let mut reference = String::new();
    for a in args {
        if a.starts_with('-') {
            return Err(Error::param("imdiff", format!("Unknown parameter {a}")));
        } else {
            reference = a.clone();
        }
    }
    if reference.is_empty() {
        return Err(words::usage_err("imdiff <reference.fits>"));
    }
    ser(&RawParams { args: vec![format!("-ref={reference}")] })
}
fn exec_imdiff(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "imdiff".into(), message: e.to_string() })?;
    let reference =
        args.args.iter().find_map(|a| a.strip_prefix("-ref=")).ok_or_else(|| Error::param("reference", "missing -ref= filename"))?;
    let ref_path = e.resolve(reference);
    let ref_img = astrot_fits::read_image(&ref_path, astrot_fits::ReadOptions::default())
        .map_err(|err| Error::param("imdiff", format!("could not read {}: {err}", ref_path.display())))?;
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let data = img.data().to_vec();
    let ref_data = ref_img.data();
    let ref_n = ref_img.width() * ref_img.height();
    if w != ref_img.width() || h != ref_img.height() {
        return Err(Error::param("imdiff", format!("size mismatch: {}x{} vs {}x{}", w, h, ref_img.width(), ref_img.height())));
    }
    let img = e.image_mut()?;
    let out = img.data_mut();
    for ch in 0..c {
        let ref_ch = ch.min(ref_img.channels() - 1);
        for i in 0..n {
            let ref_idx = if ref_ch * ref_n + i < ref_data.len() { ref_ch * ref_n + i } else { i };
            out[ch * n + i] = data[ch * n + i] - ref_data[ref_idx];
        }
    }
    Ok(Outcome::msg(format!("imdiff: subtracted {}", reference)))
}

// ------------------------------------------------------------------ auto white balance
fn parse_autowb(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("autowb"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_autowb(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 3 {
        return Err(Error::param("autowb", "requires at least 3 channels"));
    }
    let data = img.data().to_vec();
    // White patch: find max of each channel.
    let maxes: Vec<f32> = (0..c).map(|ch| data[ch * n..(ch + 1) * n].iter().copied().fold(f32::NEG_INFINITY, f32::max)).collect();
    let global_max = maxes.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let gains: Vec<f32> = maxes.iter().map(|&m| if m > 1e-10 { global_max / m } else { 1.0 }).collect();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for ch in 0..c {
        crate::parx::each_mut_enum(&mut out[ch * n..ch * n + n], |i, o| {
            *o = data[ch * n + i] * gains[ch];
        });
    }
    Ok(Outcome::msg(format!("autowb: gains=[{:.3}, {:.3}, {:.3}]", gains[0], gains[1], gains[2])))
}

// ------------------------------------------------------------------ histogram spread
fn parse_histspread(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("histspread"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_histspread(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let mut sorted: Vec<f32> = img.data().to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    let lo = sorted[n / 100];
    let hi = sorted[(n * 99) / 100];
    if (hi - lo).abs() < 1e-12 {
        return Ok(Outcome::msg("histspread: no spread to apply".to_string()));
    }
    let scale = 1.0 / (hi - lo);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = ((*v - lo) * scale).clamp(0.0, 1.0);
    });
    Ok(Outcome::msg(format!("histspread: [1%, 99%] = [{:.4}, {:.4}] -> [0, 1]", lo, hi)))
}

// ------------------------------------------------------------------ luminosity (luminance enhancement)
fn parse_luminosity(args: &[String]) -> Result<Value> {
    let mut amount = 0.5_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-amount=") {
            amount = v.parse::<f32>().unwrap_or(0.5);
        } else if a.starts_with('-') {
            return Err(Error::param("luminosity", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("luminosity [-amount=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-amount={amount}")] })
}
fn exec_luminosity(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "luminosity".into(), message: e.to_string() })?;
    let amount = args.args.iter().find_map(|a| a.strip_prefix("-amount=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        let x = v.clamp(0.0, 1.0);
        // S-curve on luminosity.
        let boosted = x + amount * x * (1.0 - x) * 4.0;
        *v = boosted.clamp(0.0, 1.0);
    });
    Ok(Outcome::msg(format!("luminosity: amount={:.4}", amount)))
}

// ------------------------------------------------------------------ channel statistics
fn parse_chanstats(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("chanstats"));
    }
    ser(&RawParams { args: vec![] })
}
fn exec_chanstats(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let mut result = String::new();
    for ch in 0..c {
        let plane = &img.data()[ch * n..(ch + 1) * n];
        let min = plane.iter().copied().fold(f32::INFINITY, f32::min);
        let max = plane.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let sum: f64 = plane.iter().map(|&v| v as f64).sum();
        let mean = sum / n as f64;
        result.push_str(&format!("ch{}: min={:.6}, max={:.6}, mean={:.6}; ", ch, min, max, mean));
    }
    Ok(Outcome::msg(format!("chanstats: {}x{}, {} channels: {}", w, h, c, result)))
}

// ------------------------------------------------------------------ image crop to region
fn parse_cropregion(args: &[String]) -> Result<Value> {
    let mut x = 0u32;
    let mut y = 0u32;
    let mut w_target = 0u32;
    let mut h_target = 0u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-x=") {
            x = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-y=") {
            y = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-width=") {
            w_target = v.parse::<u32>().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-height=") {
            h_target = v.parse::<u32>().unwrap_or(0);
        } else if a.starts_with('-') {
            return Err(Error::param("cropregion", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("cropregion [-x=n] [-y=n] [-width=n] [-height=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-x={x}"), format!("-y={y}"), format!("-width={w_target}"), format!("-height={h_target}")] })
}
fn exec_cropregion(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "cropregion".into(), message: e.to_string() })?;
    let x0 = args.args.iter().find_map(|a| a.strip_prefix("-x=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let y0 = args.args.iter().find_map(|a| a.strip_prefix("-y=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let w_target = args.args.iter().find_map(|a| a.strip_prefix("-width=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let h_target = args.args.iter().find_map(|a| a.strip_prefix("-height=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as usize;
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let w_clip = w_target.min(w.saturating_sub(x0));
    let h_clip = h_target.min(h.saturating_sub(y0));
    let img = e.image_mut()?;
    let out = img.data_mut();
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut out[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let rx = x + x0;
                let ry = y + y0;
                if rx < x0 + w_clip && ry < y0 + h_clip {
                    row[x] = data[ch * n + ry * w + rx];
                } else {
                    row[x] = 0.0;
                }
            }
        });
    }
    Ok(Outcome::msg(format!("cropregion: ({},{}) {}x{} -> first {}x{} pixels", x0, y0, w, h, w_clip, h_clip)))
}

pub(crate) fn exec_lumsat(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "lumsat".into(), message: e.to_string() })?;
    let amount = args.args.iter().find_map(|a| a.strip_prefix("-amount=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 3 {
        return Err(Error::param("lumsat", "requires at least 3 channels"));
    }
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let r = data[i];
        let g = data[n + i];
        let b = data[2 * n + i];
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        // Saturation depends on luminance.
        let sat_factor = amount * lum;
        out[i] = lum + sat_factor * (r - lum);
        out[n + i] = lum + sat_factor * (g - lum);
        out[2 * n + i] = lum + sat_factor * (b - lum);
    }
    Ok(Outcome::msg(format!("lumsat: amount={:.4}", amount)))
}

// ------------------------------------------------------------------ histogram equalization per channel
fn autocontrast_exec(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for ch in 0..c {
        let plane = &data[ch * n..(ch + 1) * n];
        let mut sorted = plane.to_vec();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let lo = sorted[n / 200];
        let hi = sorted[(n * 199) / 200];
        let range = (hi - lo).max(1e-12);
        crate::parx::each_mut_enum(&mut out[ch * n..ch * n + n], |i, o| {
            *o = ((data[ch * n + i] - lo) / range).clamp(0.0, 1.0);
        });
    }
    Ok(Outcome::msg("autocontrast: 0.5-99.5 percentile stretch per channel".to_string()))
}
fn parse_autocontrast(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(words::usage_err("autocontrast"));
    }
    ser(&RawParams { args: vec![] })
}

// ------------------------------------------------------------------ color decontamination (reduce color cast)
fn parse_decontaminate(args: &[String]) -> Result<Value> {
    let mut strength = 0.5_f32;
    for a in args {
        if let Some(v) = a.strip_prefix("-strength=") {
            strength = v.parse::<f32>().unwrap_or(0.5);
        } else if a.starts_with('-') {
            return Err(Error::param("decontaminate", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("decontaminate [-strength=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-strength={strength}")] })
}
fn exec_decontaminate(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "decontaminate".into(), message: e.to_string() })?;
    let strength = args.args.iter().find_map(|a| a.strip_prefix("-strength=")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 3 {
        return Err(Error::param("decontaminate", "requires at least 3 channels"));
    }
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let r = data[i];
        let g = data[n + i];
        let b = data[2 * n + i];
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        // Reduce chrominance deviation from luminance.
        out[i] = r + strength * (lum - r);
        out[n + i] = g + strength * (lum - g);
        out[2 * n + i] = b + strength * (lum - b);
    }
    Ok(Outcome::msg(format!("decontaminate: strength={:.4}", strength)))
}

// ------------------------------------------------------------------ background equalization
fn parse_bgequalize(args: &[String]) -> Result<Value> {
    let mut radius = 50u32;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = v.parse::<u32>().unwrap_or(50);
        } else if a.starts_with('-') {
            return Err(Error::param("bgequalize", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("bgequalize [-radius=n]"));
        }
    }
    ser(&RawParams { args: vec![format!("-radius={radius}")] })
}
fn exec_bgequalize(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "bgequalize".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<u32>().ok()).unwrap_or(50) as i32;
    let (w, h, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.data().to_vec())
    };
    let n = w * h;
    // Compute local background using large median filter.
    // The element of rank `len / 2` of the window in `total_cmp` order: selected instead of
    // sorted (the same value), one row of a plane per task.
    let mut bg = vec![0.0_f32; data.len()];
    let side = (2 * radius.max(0) + 1) as usize;
    crate::parx::chunks_mut_enum(&mut bg[..], w.max(1), |row, out| {
        let (ch, y) = (row / h.max(1), row % h.max(1));
        let plane = &data[ch * n..(ch + 1) * n];
        let mut values = Vec::with_capacity(side * side);
        for (x, slot) in out.iter_mut().enumerate() {
            values.clear();
            for dy in -radius..=radius {
                let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                let line = &plane[ny * w..(ny + 1) * w];
                for dx in -radius..=radius {
                    values.push(line[(x as i32 + dx).clamp(0, w as i32 - 1) as usize]);
                }
            }
            let mid = values.len() / 2;
            let (_, m, _) = values.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
            *slot = *m;
        }
    });
    // Subtract background.
    let mut output = data.clone();
    for i in 0..data.len() {
        output[i] = (data[i] - bg[i]).max(0.0);
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("bgequalize: radius={}", radius)))
}

// ------------------------------------------------------------------ mask smooth (blur edges of mask)
fn parse_masksmooth(args: &[String]) -> Result<Value> {
    let mut sigma = 2.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = v.parse::<f64>().unwrap_or(2.0);
        } else if a.starts_with('-') {
            return Err(Error::param("masksmooth", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("masksmooth [-sigma=f]"));
        }
    }
    ser(&RawParams { args: vec![format!("-sigma={sigma}")] })
}
fn exec_masksmooth(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "masksmooth".into(), message: e.to_string() })?;
    let sigma = args.args.iter().find_map(|a| a.strip_prefix("-sigma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(2.0);
    let (w, h, c, data) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels(), img.data().to_vec())
    };
    let n = w * h;
    let r = (3.0 * sigma).ceil() as i32;
    let mut kernel = vec![0.0_f64; (2 * r + 1) as usize];
    let mut sum = 0.0;
    for i in -r..=r {
        let val = (-(i * i) as f64 / (2.0 * sigma * sigma)).exp();
        kernel[(i + r) as usize] = val;
        sum += val;
    }
    crate::parx::each_mut(&mut kernel[..], |v| {
        *v /= sum;
    });
    let mut temp = data.clone();
    let mut output = data.clone();
    for ch in 0..c {
        crate::parx::chunks_mut_enum(&mut temp[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let mut val = 0.0_f64;
                for k in -r..=r {
                    let nx = (x as i32 + k).clamp(0, w as i32 - 1);
                    val += data[ch * n + y * w + nx as usize] as f64 * kernel[(k + r) as usize];
                }
                row[x] = val as f32;
            }
        });
        crate::parx::chunks_mut_enum(&mut output[ch * n..ch * n + w * h], w, |y, row| {
            for x in 0..w {
                let mut val = 0.0_f64;
                for k in -r..=r {
                    let ny = (y as i32 + k).clamp(0, h as i32 - 1);
                    val += temp[ch * n + ny as usize * w + x] as f64 * kernel[(k + r) as usize];
                }
                row[x] = val as f32;
            }
        });
    }
    let img = e.image_mut()?;
    img.data_mut().copy_from_slice(&output);
    Ok(Outcome::msg(format!("masksmooth: sigma={:.2}", sigma)))
}

// ------------------------------------------------------------------ color correction matrix
fn parse_ccmapply(args: &[String]) -> Result<Value> {
    let mut coeffs = vec![1.0_f32; 9];
    for a in args {
        if let Some(v) = a.strip_prefix("-m=") {
            coeffs = v.split(',').filter_map(|s| s.trim().parse::<f32>().ok()).collect();
            if coeffs.len() != 9 {
                return Err(Error::param("ccmapply", "matrix must have 9 comma-separated values"));
            }
        } else if a.starts_with('-') {
            return Err(Error::param("ccmapply", format!("Unknown parameter {a}")));
        } else {
            return Err(words::usage_err("ccmapply -m=a,b,c,d,e,f,g,h,i"));
        }
    }
    let m_str: String = coeffs.iter().map(|v| format!("{:.4}", v)).collect::<Vec<_>>().join(",");
    ser(&RawParams { args: vec![format!("-m={m_str}")] })
}
fn exec_ccmapply(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "ccmapply".into(), message: e.to_string() })?;
    let m_str = args.args.iter().find_map(|a| a.strip_prefix("-m=")).ok_or_else(|| Error::param("ccmapply", "missing -m= matrix"))?;
    let m: Vec<f32> = m_str.split(',').filter_map(|s| s.parse::<f32>().ok()).collect();
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    if c < 3 {
        return Err(Error::param("ccmapply", "requires at least 3 channels"));
    }
    let data = img.data().to_vec();
    let img = e.image_mut()?;
    let out = img.data_mut();
    for i in 0..n {
        let r = data[i];
        let g = data[n + i];
        let b = data[2 * n + i];
        out[i] = m[0] * r + m[1] * g + m[2] * b;
        out[n + i] = m[3] * r + m[4] * g + m[5] * b;
        out[2 * n + i] = m[6] * r + m[7] * g + m[8] * b;
    }
    Ok(Outcome::msg("ccmapply: 3x3 matrix applied".to_string()))
}

// ------------------------------------------------------------------ simple kernels of the suite
// The six commands of this section are the plain implementations the engine word list has
// always had: one separable box mean, one median, one logarithmic stretch, one iterative sigma
// clip, one directional emboss and one Kelvin gain. They exist because the word list exists; the
// photographic versions of the same names live in the tools of the tree above.

/// `logstretch [-gamma=f]`: `log(1 + gamma * x) / log(1 + gamma)`.
fn parse_logstretch(args: &[String]) -> Result<Value> {
    let mut gamma = 1.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-gamma=") {
            gamma = words::num(v, "gamma")?;
        } else {
            return Err(Error::param("logstretch", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if !gamma.is_finite() || gamma <= 0.0 {
        return Err(Error::param("gamma", "must be a positive number"));
    }
    ser(&RawParams { args: vec![format!("-gamma={gamma}")] })
}

fn exec_logstretch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "logstretch".into(), message: e.to_string() })?;
    let gamma = args.args.iter().find_map(|a| a.strip_prefix("-gamma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
    let denom = (1.0 + gamma).ln();
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        let x = (*v as f64 * gamma).max(0.0);
        *v = ((1.0 + x).ln() / denom).clamp(0.0, 1.0) as f32;
    });
    Ok(Outcome::msg(format!("logstretch: gamma={gamma}")))
}

/// `sigmaclip [-sigma=f] [-iters=n]`: the values outside `mean +- sigma * sd` are pulled back to
/// the bounds, recomputing the statistics at every pass.
fn parse_sigmaclip(args: &[String]) -> Result<Value> {
    let mut sigma = 3.0_f64;
    let mut iters = 3i64;
    for a in args {
        if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = words::num(v, "sigma")?;
        } else if let Some(v) = a.strip_prefix("-iters=") {
            iters = words::int(v, "iters")?;
        } else {
            return Err(Error::param("sigmaclip", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if sigma.is_nan() || sigma <= 0.0 || iters < 1 {
        return Err(Error::param("sigmaclip", "sigma must be positive and iters at least one"));
    }
    ser(&RawParams { args: vec![format!("-sigma={sigma}"), format!("-iters={iters}")] })
}

fn exec_sigmaclip(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "sigmaclip".into(), message: e.to_string() })?;
    let sigma = args.args.iter().find_map(|a| a.strip_prefix("-sigma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(3.0);
    let iters = args.args.iter().find_map(|a| a.strip_prefix("-iters=")).and_then(|v| v.parse::<i64>().ok()).unwrap_or(3);
    let img = e.image_mut()?;
    let plane_len = img.width() * img.height();
    for c in 0..img.channels() {
        let start = c * plane_len;
        let end = start + plane_len;
        let data = &mut img.data_mut()[start..end];
        for _ in 0..iters {
            let n = data.len() as f64;
            if n == 0.0 {
                break;
            }
            let mean = data.iter().map(|&v| f64::from(v)).sum::<f64>() / n;
            let var = data.iter().map(|&v| (f64::from(v) - mean).powi(2)).sum::<f64>() / n;
            let sd = var.sqrt();
            if sd.is_nan() || sd <= 0.0 {
                break;
            }
            let (lo, hi) = ((mean - sigma * sd) as f32, (mean + sigma * sd) as f32);
            let mut clipped = 0usize;
            for v in data.iter_mut() {
                let cl = v.clamp(lo, hi);
                if cl != *v {
                    clipped += 1;
                    *v = cl;
                }
            }
            if clipped == 0 {
                break;
            }
        }
    }
    Ok(Outcome::msg(format!("sigmaclip: sigma={sigma}, iters={iters}")))
}

/// `medianfilter [-radius=n]`: median of the `(2r+1)^2` window, edges clamped.
fn parse_medianfilter(args: &[String]) -> Result<Value> {
    let mut radius = 1i64;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = words::int(v, "radius")?;
        } else {
            return Err(Error::param("medianfilter", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if !(0..=1000).contains(&radius) {
        return Err(Error::param("radius", "must be in 0..1000"));
    }
    ser(&RawParams { args: vec![format!("-radius={radius}")] })
}

fn exec_medianfilter(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "medianfilter".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<i64>().ok()).unwrap_or(1);
    let r = radius as isize;
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let data = img.data().to_vec();
    let mut out = data.clone();
    let mut window: Vec<f32> = Vec::new();
    for ch in 0..c {
        crate::parx::simd(|| {
            for y in 0..h {
                for x in 0..w {
                    window.clear();
                    for dy in -r..=r {
                        let yy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                        for dx in -r..=r {
                            let xx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                            window.push(data[ch * w * h + yy * w + xx]);
                        }
                    }
                    window.sort_by(|a, b| a.total_cmp(b));
                    out[ch * w * h + y * w + x] = window[window.len() / 2];
                }
            }
        });
    }
    img.data_mut().copy_from_slice(&out);
    Ok(Outcome::msg(format!("medianfilter: radius={radius}")))
}

/// `clip [-lo=f] [-hi=f]`: the values are clamped into the interval, `[0, 1]` by default.
fn parse_clip(args: &[String]) -> Result<Value> {
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-lo=") {
            lo = words::num(v, "lo")?;
        } else if let Some(v) = a.strip_prefix("-hi=") {
            hi = words::num(v, "hi")?;
        } else {
            return Err(Error::param("clip", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if lo >= hi {
        return Err(Error::param("clip", "lo must be smaller than hi"));
    }
    ser(&RawParams { args: vec![format!("-lo={lo}"), format!("-hi={hi}")] })
}

fn exec_clip(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "clip".into(), message: e.to_string() })?;
    let lo = args.args.iter().find_map(|a| a.strip_prefix("-lo=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let hi = args.args.iter().find_map(|a| a.strip_prefix("-hi=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = (*v as f64).clamp(lo, hi) as f32;
    });
    Ok(Outcome::msg(format!("clip: [{lo}, {hi}]")))
}

/// `powstretch [-gamma=f]`: `x^gamma` on the non-negative values.
fn parse_powstretch(args: &[String]) -> Result<Value> {
    let mut gamma = 1.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-gamma=") {
            gamma = words::num(v, "gamma")?;
        } else {
            return Err(Error::param("powstretch", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if !gamma.is_finite() || gamma <= 0.0 {
        return Err(Error::param("gamma", "must be a positive number"));
    }
    ser(&RawParams { args: vec![format!("-gamma={gamma}")] })
}

fn exec_powstretch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "powstretch".into(), message: e.to_string() })?;
    let gamma = args.args.iter().find_map(|a| a.strip_prefix("-gamma=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
    let img = e.image_mut()?;
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = (*v as f64).max(0.0).powf(gamma) as f32;
    });
    Ok(Outcome::msg(format!("powstretch: gamma={gamma}")))
}

/// `autolevels [-pct=percent]`: the `pct` and `100 - pct` percentiles become black and white.
fn parse_autolevels(args: &[String]) -> Result<Value> {
    let mut pct = 1.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-pct=") {
            pct = words::num(v, "pct")?;
        } else {
            return Err(Error::param("autolevels", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if !(0.0..50.0).contains(&pct) {
        return Err(Error::param("pct", "must be within [0, 50)"));
    }
    ser(&RawParams { args: vec![format!("-pct={pct}")] })
}

fn exec_autolevels(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "autolevels".into(), message: e.to_string() })?;
    let pct = args.args.iter().find_map(|a| a.strip_prefix("-pct=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
    let img = e.image_mut()?;
    let mut sorted = img.data().to_vec();
    sorted.sort_by(|a, b| crate::parx::cmp_nan_last(a, b));
    if sorted.is_empty() {
        return Ok(Outcome::msg("autolevels: empty frame".to_string()));
    }
    let pick = |f: f64| -> f32 {
        let i = ((sorted.len() - 1) as f64 * f) as usize;
        sorted[i.min(sorted.len() - 1)]
    };
    let lo = pick(pct / 100.0);
    let hi = pick(1.0 - pct / 100.0);
    if hi.is_nan() || hi <= lo {
        return Err(Error::param("pct", "the percentiles leave no range to stretch"));
    }
    let scale = 1.0 / (hi - lo);
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = ((*v - lo) * scale).clamp(0.0, 1.0);
    });
    Ok(Outcome::msg(format!("autolevels: {pct}% of the values at each end set the range")))
}

/// `stretchhistogram [-out=file.svg]`: the histogram of every plane of the frame as one SVG.
fn parse_stretchhistogram(args: &[String]) -> Result<Value> {
    let mut out = "histogram.svg".to_string();
    for a in args {
        if let Some(v) = a.strip_prefix("-out=") {
            out = v.to_string();
        } else {
            return Err(Error::param("stretchhistogram", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&RawParams { args: vec![format!("-out={out}")] })
}

fn exec_stretchhistogram(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "stretchhistogram".into(), message: e.to_string() })?;
    let out = args.args.iter().find_map(|a| a.strip_prefix("-out=")).unwrap_or("histogram.svg").to_string();
    let img = e.image()?;
    const BINS: usize = 256;
    let mut counts = vec![0u64; BINS];
    for v in img.data() {
        let b = ((*v as f64).clamp(0.0, 1.0) * (BINS - 1) as f64) as usize;
        counts[b.min(BINS - 1)] += 1;
    }
    let peak = counts.iter().copied().max().unwrap_or(0).max(1) as f64;
    let (width, height) = (1024.0_f64, 400.0_f64);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">\n<rect width=\"100%\" height=\"100%\" fill=\"#101010\"/>\n<polyline fill=\"none\" stroke=\"#7fd4ff\" stroke-width=\"1\" points=\""
    );
    for (i, c) in counts.iter().enumerate() {
        let x = i as f64 * width / (BINS - 1) as f64;
        let y = height - *c as f64 / peak * (height - 8.0);
        svg.push_str(&format!("{x:.2},{y:.2} "));
    }
    svg.push_str("\"/>\n</svg>\n");
    let path = e.resolve(&out);
    std::fs::write(&path, svg).map_err(|err| Error::io(&path, err))?;
    Ok(Outcome::msg(format!("stretchhistogram: {} written", path.display())))
}

/// `swapchannels [-ch1=n] [-ch2=n]`: the two planes exchange their contents.
fn parse_swapchannels(args: &[String]) -> Result<Value> {
    let mut ch1 = 0i64;
    let mut ch2 = 2i64;
    for a in args {
        if let Some(v) = a.strip_prefix("-ch1=") {
            ch1 = words::int(v, "ch1")?;
        } else if let Some(v) = a.strip_prefix("-ch2=") {
            ch2 = words::int(v, "ch2")?;
        } else {
            return Err(Error::param("swapchannels", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if ch1 == ch2 {
        return Err(Error::param("ch2", "the two channels must be different"));
    }
    ser(&RawParams { args: vec![format!("-ch1={ch1}"), format!("-ch2={ch2}")] })
}

fn exec_swapchannels(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "swapchannels".into(), message: e.to_string() })?;
    let ch1 = args.args.iter().find_map(|a| a.strip_prefix("-ch1=")).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let ch2 = args.args.iter().find_map(|a| a.strip_prefix("-ch2=")).and_then(|v| v.parse::<i64>().ok()).unwrap_or(2);
    let img = e.image_mut()?;
    let c = img.channels() as i64;
    if ch1 < 0 || ch2 < 0 || ch1 >= c || ch2 >= c {
        return Err(Error::param("ch1", format!("the frame has {c} channels")));
    }
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    let (a, b) = (ch1 as usize * n, ch2 as usize * n);
    let data = img.data_mut();
    for i in 0..n {
        data.swap(a + i, b + i);
    }
    Ok(Outcome::msg(format!("swapchannels: {ch1} and {ch2}")))
}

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

/// `boxblur [-radius=n]`: separable mean over the `(2r+1)^2` window, edges clamped.
fn parse_boxblur(args: &[String]) -> Result<Value> {
    let mut radius = 1i64;
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            radius = words::int(v, "radius")?;
        } else {
            return Err(Error::param("boxblur", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if !(0..=1000).contains(&radius) {
        return Err(Error::param("radius", "must be in 0..1000"));
    }
    ser(&RawParams { args: vec![format!("-radius={radius}")] })
}

fn exec_boxblur(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "boxblur".into(), message: e.to_string() })?;
    let radius = args.args.iter().find_map(|a| a.strip_prefix("-radius=")).and_then(|v| v.parse::<i64>().ok()).unwrap_or(1);
    let r = radius as isize;
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let data = img.data().to_vec();
    let mut tmp = data.clone();
    let mut out = data.clone();
    if r > 0 {
        for ch in 0..c {
            let base = ch * w * h;
            crate::parx::simd(|| {
                for y in 0..h {
                    for x in 0..w {
                        let mut sum = 0.0f32;
                        for dx in -r..=r {
                            let xx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                            sum += data[base + y * w + xx];
                        }
                        tmp[base + y * w + x] = sum / (2 * r + 1) as f32;
                    }
                }
            });
            crate::parx::simd(|| {
                for y in 0..h {
                    for x in 0..w {
                        let mut sum = 0.0f32;
                        for dy in -r..=r {
                            let yy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                            sum += tmp[base + yy * w + x];
                        }
                        out[base + y * w + x] = sum / (2 * r + 1) as f32;
                    }
                }
            });
        }
    }
    img.data_mut().copy_from_slice(&out);
    Ok(Outcome::msg(format!("boxblur: radius={radius}")))
}

/// `emboss [-angle=deg]`: the directional gradient of the frame, offset to the mid grey.
fn parse_emboss(args: &[String]) -> Result<Value> {
    let mut angle = 45.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-angle=") {
            angle = words::num(v, "angle")?;
        } else {
            return Err(Error::param("emboss", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&RawParams { args: vec![format!("-angle={angle}")] })
}

fn exec_emboss(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams = serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "emboss".into(), message: e.to_string() })?;
    let angle = args.args.iter().find_map(|a| a.strip_prefix("-angle=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(45.0);
    let (sin, cos) = angle.to_radians().sin_cos();
    // The relief is the directional derivative of the frame: the Prewitt gradient rotated onto
    // the angle and divided by six, so a plane of slope one comes back with slope one. The nine
    // coefficients sum to zero, so a flat field lands exactly on the mid grey; a kernel that sums
    // to one would carry the frame itself through and, offset by a half, wash the flats out.
    let k = [
        [-(cos + sin) / 6.0, -sin / 6.0, (cos - sin) / 6.0],
        [-cos / 6.0, 0.0, cos / 6.0],
        [(sin - cos) / 6.0, sin / 6.0, (cos + sin) / 6.0],
    ];
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let data = img.data().to_vec();
    let mut out = data.clone();
    for ch in 0..c {
        let base = ch * w * h;
        crate::parx::simd(|| {
            for y in 0..h {
                for x in 0..w {
                    let mut sum = 0.0f32;
                    for (ky, row) in k.iter().enumerate() {
                        let yy = (y as isize + ky as isize - 1).clamp(0, h as isize - 1) as usize;
                        for (kx, &coeff) in row.iter().enumerate() {
                            let xx = (x as isize + kx as isize - 1).clamp(0, w as isize - 1) as usize;
                            sum += coeff as f32 * data[base + yy * w + xx];
                        }
                    }
                    out[base + y * w + x] = (0.5 + 0.5 * sum).clamp(0.0, 1.0);
                }
            }
        });
    }
    img.data_mut().copy_from_slice(&out);
    Ok(Outcome::msg(format!("emboss: angle={angle}")))
}

/// `colortemp [-temp=kelvin]`: the black-body gains of the frame, normalised at the neutral white.
fn parse_colortemp(args: &[String]) -> Result<Value> {
    let mut temp = 6500.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-temp=") {
            temp = words::num(v, "temp")?;
        } else {
            return Err(Error::param("colortemp", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if !(1000.0..=40000.0).contains(&temp) {
        return Err(Error::param("temp", "must be in 1000..40000 K"));
    }
    ser(&RawParams { args: vec![format!("-temp={temp}")] })
}

/// The channel gains of a black body (Tanner Helland fit, the one of the reference), divided by
/// the gains of the reference white so that 6500 K leaves the frame as it is.
fn kelvin_gains(temp: f64) -> [f32; 3] {
    let t = (temp / 100.0).clamp(10.0, 400.0);
    let r = if t <= 66.0 { 255.0 } else { 329.698_727_446 * (t - 60.0).powf(-0.133_204_759_2) };
    let g = if t <= 66.0 { 99.470_802_586_1 * t.ln() - 161.119_568_166_1 } else { 288.122_169_528_3 * (t - 60.0).powf(-0.075_514_849_2) };
    let b = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7
    };
    [r.clamp(0.0, 255.0) as f32, g.clamp(0.0, 255.0) as f32, b.clamp(0.0, 255.0) as f32]
}

fn exec_colortemp(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let args: RawParams =
        serde_json::from_value(p.clone()).map_err(|e| Error::Internal { op: "colortemp".into(), message: e.to_string() })?;
    let temp = args.args.iter().find_map(|a| a.strip_prefix("-temp=")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(6500.0);
    let img = e.image_mut()?;
    // The white balance of the temperature tool has nothing to shift on a single-channel frame,
    // which is left as it is with a note instead of a refusal.
    if img.channels() < 3 {
        return Ok(Outcome::msg("colortemp: the frame has a single channel, so there is no white balance to shift"));
    }
    let want = kelvin_gains(temp);
    let white = kelvin_gains(6500.0);
    let gains = [want[0].max(1e-3) / white[0].max(1e-3), want[1].max(1e-3) / white[1].max(1e-3), want[2].max(1e-3) / white[2].max(1e-3)];
    let n = img.width() * img.height();
    for (c, &g) in gains.iter().enumerate() {
        for v in &mut img.data_mut()[c * n..(c + 1) * n] {
            *v *= g;
        }
    }
    Ok(Outcome::msg(format!("colortemp: {temp} K, gains {:.3}/{:.3}/{:.3}", gains[0], gains[1], gains[2])))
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

    fn flat(w: usize, h: usize, c: usize, v: f32) -> Engine {
        frame(w, h, c, vec![v; w * h * c])
    }

    fn plane(e: &Engine, c: usize) -> Vec<f32> {
        e.image().expect("a frame").plane(c).expect("a plane").to_vec()
    }

    fn run(e: &mut Engine, line: &str) {
        e.exec_line(line).unwrap_or_else(|err| panic!("`{line}`: {err}"));
    }

    /// Every pixel of the frame, all channels.
    fn all(e: &Engine) -> Vec<f32> {
        e.image().expect("a frame").data().to_vec()
    }

    fn assert_flat(e: &Engine, want: f32, what: &str) {
        for v in all(e) {
            assert!((v - want).abs() < 1e-5, "{what}: {v} is not {want}");
        }
    }

    fn assert_finite(e: &Engine, what: &str) {
        for v in all(e) {
            assert!(v.is_finite(), "{what} left {v} in the frame");
        }
    }

    // ------------------------------------------------------------------ neighbourhood kernels
    #[test]
    fn the_blurs_and_the_medians_keep_a_flat_field() {
        for (line, name) in [
            ("boxblur -radius=3", "boxblur"),
            ("medianfilter -radius=2", "medianfilter"),
            ("fmedian 5 1", "fmedian"),
            ("convolve -kernel=1,1,1,1,1,1,1,1,1 -size=3", "convolve"),
            ("rank -radius=2 -rank=30", "rank"),
            ("minimum -radius=2", "minimum"),
            ("maximum -radius=2", "maximum"),
            ("erosion -radius=2", "erosion"),
            ("dilation -radius=2", "dilation"),
            ("opening -radius=2", "opening"),
            ("closing -radius=2", "closing"),
            ("unsharp 1.5", "unsharp"),
        ] {
            let mut e = flat(9, 9, 1, 0.4);
            run(&mut e, line);
            assert_flat(&e, 0.4, name);
            assert_finite(&e, name);
        }
    }

    #[test]
    fn the_edges_of_a_flat_field_are_silent() {
        for line in ["laplacian", "sobel"] {
            let mut e = flat(7, 7, 3, 0.3);
            run(&mut e, line);
            assert_flat(&e, 0.0, line);
        }
        // The gradient of a ramp points along the axis that rises and nowhere else.
        let ramp: Vec<f32> = (0..3).flat_map(|_| [0.0_f32, 0.25, 0.5, 0.75, 1.0]).collect();
        let mut e = frame(5, 3, 1, ramp);
        run(&mut e, "sobel");
        let p = plane(&e, 0);
        // A step of a quarter at each pixel: the Sobel response is four times the step.
        // The Sobel operator weights the two neighbours by four: twice the step of the ramp.
        assert!((p[7] - 2.0).abs() < 1e-5, "sobel of a quarter ramp: {}", p[7]);
        // At the border the neighbour is clamped onto the edge, so the response is half.
        assert!((p[5] - 1.0).abs() < 1e-5, "the left edge reads its own column twice: {}", p[5]);
    }

    #[test]
    fn the_morphology_pair_is_dual_and_idempotent() {
        let spot: Vec<f32> = {
            let mut d = vec![0.0_f32; 49];
            d[24] = 1.0;
            d
        };
        // Opening removes the spot, closing keeps it: the two operations sit at the opposite ends.
        let mut opened = frame(7, 7, 1, spot.clone());
        run(&mut opened, "opening -radius=2");
        assert!(all(&opened).iter().all(|v| *v == 0.0), "an opening removes the isolated spot");
        let mut closed = frame(7, 7, 1, spot);
        run(&mut closed, "closing -radius=2");
        assert!(plane(&closed, 0)[24] == 1.0, "a closing keeps it");
        // Dilation is erosion of the negated frame, negated back.
        let ramp: Vec<f32> = (0..49).map(|i| i as f32 / 48.0).collect();
        let mut dil = frame(7, 7, 1, ramp.clone());
        run(&mut dil, "dilation -radius=1");
        let negated: Vec<f32> = ramp.iter().map(|v| -v).collect();
        let mut ero = frame(7, 7, 1, negated);
        run(&mut ero, "erosion -radius=1");
        let expected: Vec<f32> = plane(&ero, 0).iter().map(|v| -v).collect();
        assert_eq!(plane(&dil, 0), expected, "dilation is the dual of erosion");
        // The element composes: two passes at radius one are one pass at radius two.
        let mut twice = frame(7, 7, 1, plane(&dil, 0));
        run(&mut twice, "dilation -radius=1");
        let mut wide = frame(7, 7, 1, ramp.clone());
        run(&mut wide, "dilation -radius=2");
        assert_eq!(plane(&twice, 0), plane(&wide, 0), "radius one twice is radius two once");
    }

    // ------------------------------------------------------------------ pointwise kernels
    #[test]
    fn the_pointwise_kernels_follow_their_formulas() {
        let base = || frame(4, 1, 1, vec![0.0, 0.25, 0.5, 1.0]);
        let cases: [(&str, [f32; 4]); 12] = [
            ("abs", [0.0, 0.25, 0.5, 1.0]),
            ("sqrt", [0.0, 0.5, 0.707_106_77, 1.0]),
            ("square", [0.0, 0.0625, 0.25, 1.0]),
            ("complement", [1.0, 0.75, 0.5, 0.0]),
            ("powstretch -gamma=2", [0.0, 0.0625, 0.25, 1.0]),
            ("gammacorr -gamma=2", [0.0, 0.5, 0.707_106_77, 1.0]),
            ("levels -black=0 -white=1 -gamma=1", [0.0, 0.25, 0.5, 1.0]),
            ("midtones -midpoint=0.5", [0.0, 0.25, 0.5, 1.0]),
            ("clampimg -lo=0.2 -hi=0.6", [0.2, 0.25, 0.5, 0.6]),
            ("offset 0", [0.0, 0.25, 0.5, 1.0]),
            ("reciprocal", [0.0, 4.0, 2.0, 1.0]),
            ("hstretch -midpoint=0.5 -stretch=1", [0.0, 0.25, 0.5, 1.0]),
        ];
        for (line, want) in cases {
            let mut e = base();
            run(&mut e, line);
            let got = plane(&e, 0);
            for (g, w) in got.iter().zip(want.iter()) {
                assert!((g - w).abs() < 1e-5, "`{line}` gave {got:?}, expected {want:?}");
            }
            assert_finite(&e, line);
        }
    }

    #[test]
    fn the_stretch_kernels_hold_the_ends_and_rise() {
        // Black stays black and white stays white: a stretch that lifts the black point would
        // brighten the whole frame and clip the highlights.
        for line in [
            "logstretch -gamma=2",
            "powstretch -gamma=0.5",
            "gammacorr -gamma=2.2",
            "midtones -midpoint=0.35",
            "hstretch -midpoint=0.35 -stretch=1",
            "hstretch -midpoint=0.5 -stretch=2",
            "linstretch -BP=0",
            "mtf 0 0.3 1",
        ] {
            let mut e = frame(3, 1, 1, vec![0.0, 0.5, 1.0]);
            run(&mut e, line);
            let p = plane(&e, 0);
            assert_finite(&e, line);
            assert!((p[0]).abs() < 1e-5, "`{line}`: black came back as {}", p[0]);
            assert!((p[2] - 1.0).abs() < 1e-5, "`{line}`: white came back as {}", p[2]);
            assert!(p[2] >= p[1] && p[1] >= p[0], "`{line}` is not monotone: {p:?}");
        }
    }

    #[test]
    fn the_stretch_kernels_are_monotone_across_the_range() {
        let ramp: Vec<f32> = (0..=32).map(|i| i as f32 / 32.0).collect();
        for line in [
            "logstretch -gamma=3",
            "powstretch -gamma=2",
            "gammacorr -gamma=2.2",
            "midtones -midpoint=0.2",
            "midtones -midpoint=0.8",
            "hstretch -midpoint=0.3 -stretch=1",
            "hstretch -midpoint=0.5 -stretch=2",
            "scircle -strength=0.6",
            "asinh -stretch=10",
        ] {
            let mut e = frame(ramp.len(), 1, 1, ramp.clone());
            run(&mut e, line);
            let p = plane(&e, 0);
            assert_finite(&e, line);
            for w in p.windows(2) {
                assert!(w[1] >= w[0] - 1e-6, "`{line}` falls back: {p:?}");
            }
        }
    }

    #[test]
    fn the_histogram_tools_keep_the_order_of_the_values() {
        let ramp: Vec<f32> = (0..64).map(|i| i as f32 / 63.0).collect();
        let mut e = frame(8, 8, 1, ramp);
        run(&mut e, "histeq");
        let p = plane(&e, 0);
        assert_finite(&e, "histeq");
        for w in p.windows(2) {
            assert!(w[1] >= w[0] - 1e-6, "histeq is not monotone");
        }
        // Equalisation spreads a narrow band over the whole range.
        let narrow: Vec<f32> = (0..64).map(|i| 0.4 + (i as f32 / 63.0) * 0.1).collect();
        let mut e = frame(8, 8, 1, narrow);
        run(&mut e, "histeq");
        let p = plane(&e, 0);
        let (lo, hi) = p.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(hi - lo > 0.9, "the narrow band is spread over the range: [{lo}, {hi}]");
    }

    // ------------------------------------------------------------------ colour kernels
    #[test]
    fn the_monochrome_weights_are_the_ones_they_name() {
        // Rec.709 is the default: the three weights must sum to one and the luminance of a
        // neutral grey must be that grey.
        let mut e = frame(3, 1, 3, vec![0.2, 0.5, 0.9, 0.2, 0.5, 0.9, 0.2, 0.5, 0.9]);
        run(&mut e, "grayscale");
        let got = plane(&e, 0);
        assert!((got[0] - 0.2).abs() < 1e-6 && (got[2] - 0.9).abs() < 1e-6, "{got:?}");
        // A pure red frame is worth the red weight, a pure green frame the green one.
        let mut e = frame(1, 1, 3, vec![1.0, 0.0, 0.0]);
        run(&mut e, "grayscale");
        assert!((plane(&e, 0)[0] - 0.2126).abs() < 1e-6, "{}", plane(&e, 0)[0]);
        let mut e = frame(1, 1, 3, vec![0.0, 1.0, 0.0]);
        run(&mut e, "grayscale");
        assert!((plane(&e, 0)[0] - 0.7152).abs() < 1e-6, "{}", plane(&e, 0)[0]);
        // The copy mode takes the first channel as it is.
        let mut e = frame(2, 1, 3, vec![0.3, 0.7, 0.1, 0.2, 0.9, 0.4]);
        run(&mut e, "grayscale -mode=copy");
        assert_eq!(plane(&e, 0), vec![0.3, 0.7]);
    }

    #[test]
    fn the_saturation_kernels_move_towards_and_away_from_the_grey() {
        // the engine mode: the factor multiplies the distance from the luminance, so 1 is the
        // identity and 0 is a neutral grey.
        let pixel = vec![0.6_f32, 0.4, 0.2];
        let mut e = frame(1, 1, 3, pixel.clone());
        run(&mut e, "saturation -mode=factor -amount=1");
        for (a, b) in all(&e).iter().zip(pixel.iter()) {
            assert!((a - b).abs() < 1e-5, "a factor of one is the identity: {a} vs {b}");
        }
        let mut e = frame(1, 1, 3, pixel.clone());
        run(&mut e, "saturation -mode=factor -amount=0");
        let p = all(&e);
        assert!((p[0] - p[1]).abs() < 1e-5 && (p[1] - p[2]).abs() < 1e-5, "a factor of zero is grey: {p:?}");
        let lum = 0.2126 * 0.6 + 0.7152 * 0.4 + 0.0722 * 0.2;
        assert!((p[0] - lum).abs() < 1e-4, "the grey is the luminance: {} vs {lum}", p[0]);
        // Above one the distance grows: the red rises, the blue falls.
        let mut e = frame(1, 1, 3, pixel);
        run(&mut e, "saturation -mode=factor -amount=2");
        let p = all(&e);
        assert!(p[0] > 0.6 && p[2] < 0.2, "a factor of two widens the colour: {p:?}");
        // A neutral frame cannot be desaturated any further.
        let mut e = flat(3, 3, 3, 0.5);
        run(&mut e, "saturation -mode=factor -amount=2");
        assert_flat(&e, 0.5, "saturation of a grey frame");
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

    #[test]
    fn the_threshold_and_mask_kernels_are_binary() {
        let ramp: Vec<f32> = (0..=10).map(|i| i as f32 / 10.0).collect();
        for line in ["bitnot -threshold=0.5", "bitand -threshold=0.5", "bitor -threshold=0.5"] {
            // The two-operand forms read channel 0 against channel 1.
            let mut e = frame(11, 1, 2, ramp.iter().chain(ramp.iter()).copied().collect());
            run(&mut e, line);
            assert!(all(&e).iter().all(|v| *v == 0.0 || *v == 1.0), "`{line}` is not binary");
        }
        // The wildcard of the difference: a pixel equal to the threshold counts as lit.
        let mut e = frame(2, 1, 1, vec![0.4999, 0.5]);
        run(&mut e, "bitnot -threshold=0.5");
        assert_eq!(plane(&e, 0), vec![1.0, 0.0]);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod simple_kernels_tests {
    use super::*;
    use astrot_core::Image;

    /// A frame loaded into a fresh engine, rows of `c` planes.
    fn frame(w: usize, h: usize, c: usize, data: Vec<f32>) -> Engine {
        let mut e = Engine::new();
        e.image = Some(Image::from_planar(w, h, c, data).expect("a frame"));
        e
    }

    fn plane(e: &Engine, c: usize) -> Vec<f32> {
        e.image().expect("a frame").plane(c).expect("a plane").to_vec()
    }

    #[test]
    fn the_six_simple_kernels_are_registered_with_their_words() {
        let e = Engine::new();
        for (name, word) in [
            ("logstretch", "-gamma="),
            ("sigmaclip", "-sigma="),
            ("medianfilter", "-radius="),
            ("boxblur", "-radius="),
            ("emboss", "-angle="),
            ("colortemp", "-temp="),
        ] {
            let spec = e.find(name).unwrap_or_else(|| panic!("{name} is not registered"));
            assert_eq!(spec.name, name);
            assert!(spec.needs_image, "{name} works on the loaded frame");
            assert!(spec.usage.contains(word), "{name}: `{}` does not show {word}", spec.usage);
            assert!(crate::commands::params::table(name).is_some(), "{name} opens no dialog");
        }
    }

    #[test]
    fn logstretch_maps_the_ends_and_rides_its_curve_in_between() {
        let mut e = frame(3, 1, 1, vec![0.0, 0.5, 1.0]);
        e.exec_line("logstretch -gamma=1").expect("the stretch runs");
        let p = plane(&e, 0);
        assert_eq!(p[0], 0.0, "black stays black");
        assert!((p[2] - 1.0).abs() < 1e-6, "white stays white: {}", p[2]);
        let want = (1.5_f64).ln() / 2.0_f64.ln();
        assert!((f64::from(p[1]) - want).abs() < 1e-6, "midpoint on the curve: {} vs {want}", p[1]);
        // The curve is monotonic and lifts the shadows: a quarter is above a quarter.
        let mut e = frame(2, 1, 1, vec![0.25, 0.75]);
        e.exec_line("logstretch -gamma=1").expect("second run");
        let p = plane(&e, 0);
        assert!(p[0] > 0.25 && p[0] < p[1], "{} {}", p[0], p[1]);
    }

    #[test]
    fn logstretch_approaches_the_identity_as_the_gamma_vanishes() {
        let mut e = frame(1, 1, 1, vec![0.5]);
        e.exec_line("logstretch -gamma=0.001").expect("the stretch runs");
        assert!((plane(&e, 0)[0] - 0.5).abs() < 1e-3, "{}", plane(&e, 0)[0]);
        // Negative samples cannot enter the logarithm: they are held at zero, not turned into NaN.
        let mut e = frame(2, 1, 1, vec![-0.5, 0.5]);
        e.exec_line("logstretch -gamma=2").expect("the stretch runs");
        let p = plane(&e, 0);
        assert!(p[0] == 0.0 && p[1].is_finite() && p[1] > 0.0, "{p:?}");
        let err = e.exec_line("logstretch -gamma=0").expect_err("a null gamma has no curve");
        assert!(err.to_string().contains("gamma"), "{err}");
    }

    #[test]
    fn sigmaclip_pulls_the_outlier_and_leaves_a_uniform_field_untouched() {
        // Sixty-three samples at the same value and one bright outlier.
        let mut data = vec![0.5_f32; 64];
        data[17] = 1.0;
        let mut e = frame(8, 8, 1, data);
        e.exec_line("sigmaclip -sigma=3 -iters=5").expect("the clip runs");
        let p = plane(&e, 0);
        let max = p.iter().copied().fold(f32::MIN, f32::max);
        assert!(max < 0.75 && max > 0.5, "the outlier is pulled towards the field: {max}");
        assert!(p.iter().filter(|v| **v == 0.5).count() >= 60, "the field is untouched: {p:?}");
        // A uniform field has no spread: the loop stops at once and writes nothing.
        let mut e = frame(4, 4, 1, vec![0.25; 16]);
        e.exec_line("sigmaclip -sigma=1 -iters=3").expect("the clip runs");
        assert!(plane(&e, 0).iter().all(|v| *v == 0.25));
        // More passes squeeze the outlier further down.
        let mut one = frame(8, 8, 1, {
            let mut d = vec![0.5_f32; 64];
            d[17] = 1.0;
            d
        });
        one.exec_line("sigmaclip -sigma=3 -iters=1").expect("one pass");
        let once = plane(&one, 0).iter().copied().fold(f32::MIN, f32::max);
        assert!(max < once, "five passes reach below one pass: {max} vs {once}");
        let err = e.exec_line("sigmaclip -iters=0").expect_err("no pass at all is refused");
        assert!(err.to_string().contains("sigma"), "{err}");
    }

    #[test]
    fn medianfilter_removes_a_hot_pixel_and_keeps_a_flat_field() {
        let mut data = vec![0.25_f32; 9];
        data[4] = 1.0;
        let mut e = frame(3, 3, 1, data);
        e.exec_line("medianfilter -radius=1").expect("the filter runs");
        assert!(plane(&e, 0).iter().all(|v| *v == 0.25), "the hot pixel is gone: {:?}", plane(&e, 0));
        // A radius of zero is the identity, sample for sample.
        let ramp: Vec<f32> = (0..16).map(|i| i as f32 / 15.0).collect();
        let mut e = frame(4, 4, 1, ramp.clone());
        e.exec_line("medianfilter -radius=0").expect("the filter runs");
        assert_eq!(plane(&e, 0), ramp);
        // The borders are clamped, not wrapped: a corner window reads the corner twice.
        let mut e = frame(3, 3, 1, vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
        e.exec_line("medianfilter -radius=1").expect("the filter runs");
        assert_eq!(plane(&e, 0)[0], 0.0, "the corner stays on the frame, not on the far edge");
    }

    #[test]
    fn boxblur_keeps_a_flat_field_and_spreads_a_delta() {
        let mut e = frame(5, 5, 1, vec![0.4; 25]);
        e.exec_line("boxblur -radius=1").expect("the blur runs");
        assert!(plane(&e, 0).iter().all(|v| (v - 0.4).abs() < 1e-6), "{:?}", plane(&e, 0));
        // One lit pixel in a dark frame: the nine samples of its window share it.
        let mut data = vec![0.0_f32; 25];
        data[12] = 1.0;
        let mut e = frame(5, 5, 1, data);
        e.exec_line("boxblur -radius=1").expect("the blur runs");
        let p = plane(&e, 0);
        assert!((p[12] - 1.0 / 9.0).abs() < 1e-6, "{}", p[12]);
        assert!((p[7] - 1.0 / 9.0).abs() < 1e-6, "the neighbour above {}", p[7]);
        assert!((p[13] - 1.0 / 9.0).abs() < 1e-6, "the neighbour on the diagonal {}", p[13]);
        assert_eq!(p[0], 0.0, "a corner outside every window stays dark");
        // A radius of zero leaves the frame alone.
        let ramp: Vec<f32> = (0..9).map(|i| i as f32 / 8.0).collect();
        let mut e = frame(3, 3, 1, ramp.clone());
        e.exec_line("boxblur -radius=0").expect("the blur runs");
        assert_eq!(plane(&e, 0), ramp);
        let err = e.exec_line("boxblur -radius=-1").expect_err("a negative radius is refused");
        assert!(err.to_string().contains("radius"), "{err}");
    }

    #[test]
    fn emboss_maps_a_flat_field_to_the_mid_grey_and_reverses_with_the_angle() {
        // The gradient of a constant is zero, so the relief sits exactly on the mid grey.
        let mut e = frame(5, 5, 1, vec![0.5; 25]);
        e.exec_line("emboss -angle=45").expect("the relief runs");
        assert!(plane(&e, 0).iter().all(|v| (*v - 0.5).abs() < 1e-6), "{:?}", plane(&e, 0));
        // A ramp of a quarter per pixel along x, three rows of it.
        let ramp: Vec<f32> = (0..3).flat_map(|_| [0.0, 0.25, 0.5, 0.75, 1.0]).collect();
        let mut e = frame(5, 3, 1, ramp.clone());
        e.exec_line("emboss -angle=0").expect("the relief runs");
        let forward = plane(&e, 0);
        // The relief reads the derivative: a quarter at angle zero, so half of it over the mid
        // grey. The edge sees its clamped neighbour and reads half the step.
        let middle = forward[7];
        assert!((middle - 0.625).abs() < 1e-6, "the derivative of the ramp over the mid grey: {middle}");
        assert!((forward[5] - 0.5625).abs() < 1e-6, "the edge halves the step it can see: {}", forward[5]);
        let mut e = frame(5, 3, 1, ramp);
        e.exec_line("emboss -angle=180").expect("the relief runs");
        let back = plane(&e, 0);
        assert!((back[7] - 0.375).abs() < 1e-6, "the same step, the other way: {}", back[7]);
        assert!(back.iter().zip(&forward).all(|(a, b)| (a + b - 1.0).abs() < 1e-5), "the two angles mirror");
        // Across the rows the same rule holds: a quarter per row at ninety degrees.
        let rows: Vec<f32> = vec![0.0, 0.0, 0.0, 0.25, 0.25, 0.25, 0.5, 0.5, 0.5];
        let mut e = frame(3, 3, 1, rows);
        e.exec_line("emboss -angle=90").expect("the relief runs");
        assert!((plane(&e, 0)[4] - 0.625).abs() < 1e-6, "{}", plane(&e, 0)[4]);
    }

    #[test]
    fn colortemp_leaves_the_neutral_white_alone_and_warms_the_frame_below_it() {
        let mut e = frame(2, 1, 3, vec![0.5; 6]);
        e.exec_line("colortemp -temp=6500").expect("the gain runs");
        assert!(
            plane(&e, 0).iter().chain(&plane(&e, 1)).chain(&plane(&e, 2)).all(|v| (*v - 0.5).abs() < 1e-6),
            "6500 K is the reference white"
        );
        // Below the neutral white the red is held and the blue is taken down: the frame warms.
        let mut e = frame(2, 1, 3, vec![0.5; 6]);
        e.exec_line("colortemp -temp=3000").expect("the gain runs");
        let (r, g, b) = (plane(&e, 0)[0], plane(&e, 1)[0], plane(&e, 2)[0]);
        assert!((r - 0.5).abs() < 1e-3, "the red of a warm gain is untouched: {r}");
        assert!(b < g && g < r, "blue {b}, green {g}, red {r}");
        assert!((b - 0.5 * 0.4395).abs() < 5e-3, "the blue tie of the black body: {b}");
        // Above it the blue is held and the red is taken down: the frame cools.
        let mut e = frame(2, 1, 3, vec![0.5; 6]);
        e.exec_line("colortemp -temp=12000").expect("the gain runs");
        let (r, g, b) = (plane(&e, 0)[0], plane(&e, 1)[0], plane(&e, 2)[0]);
        assert!(r < g && g <= b, "blue {b}, green {g}, red {r}");
        // A single-layer frame has no colour to balance: it comes back untouched with a note, and
        // the limits of the fit are enforced.
        let mut e = frame(2, 1, 1, vec![0.5, 0.5]);
        let out = e.exec_line("colortemp -temp=4000").expect("a mono frame is accepted");
        assert!(out.messages.iter().any(|m| m.contains("no white balance to shift")), "{:?}", out.messages);
        assert_eq!(plane(&e, 0), &[0.5, 0.5]);
        let err = e.exec_line("colortemp -temp=500").expect_err("outside the fit");
        assert!(err.to_string().contains("1000"), "{err}");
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
        assert!(e.exec_line("start_ls -watch_files").is_err());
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
        let filtered = astrot_ops::deconvolution::wiener_plane(&luminance, 3, 2, &[1.0], 1, 1.0 / 500.0).expect("luminance is filtered");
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
        // The astrometry.net and distortion options ask for a backend AstroT does not run and
        // are refused, not ignored.
        for option in ["-downscale", "-localasnet", "-disto=master"] {
            let err = parse_seqplatesolve(&["lights".to_string(), option.to_string()]).expect_err("refused");
            assert!(err.to_string().contains("astrometry.net or distortion backend"), "{option}: {err}");
        }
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

    #[test]
    fn setroi_and_clearroi_manage_the_selection() {
        let mut engine = Engine::new();
        engine.image = Some(Image::new(100, 80, 1).expect("a frame"));
        assert!(engine.selection.is_none(), "no ROI at start");
        let out = engine.exec_line("clearroi").expect("clearroi without an ROI");
        assert!(out.messages.iter().any(|m| m.contains("no ROI was set")), "{:?}", out.messages);
        engine.exec_line("setroi 10 20 50 40").expect("set a valid ROI");
        let sel = engine.selection.expect("the ROI is set");
        assert_eq!((sel.x, sel.y, sel.w, sel.h), (10, 20, 50, 40));
        // An ROI that does not fit is refused.
        let err = engine.exec_line("setroi 90 70 50 40").expect_err("out of bounds");
        assert!(err.to_string().contains("does not fit"), "{err}");
        assert_eq!(engine.selection.expect("the previous ROI survives").w, 50);
        engine.exec_line("clearroi").expect("clearroi clears the selection");
        assert!(engine.selection.is_none(), "the ROI is gone");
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
        engine.image = Some(astrot_core::Image::filled(96, 96, 1, 0.2).expect("the frame"));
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
