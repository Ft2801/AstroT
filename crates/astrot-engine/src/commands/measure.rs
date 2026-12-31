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

use astrot_core::{Error, Image, Result};
use astrot_ops::photometry as phot;
use astrot_register::sep;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::region::{Region, any_region};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The band of the frame, which picks the catalogue magnitude of the reference.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Band {
    // The window shows the bands in capitals.
    #[serde(alias = "L")]
    L,
    #[serde(alias = "R")]
    R,
    #[serde(alias = "G")]
    G,
    #[serde(alias = "B")]
    B,
}

impl Band {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "L" => Some(Band::L),
            "R" => Some(Band::R),
            "G" => Some(Band::G),
            "B" => Some(Band::B),
            _ => None,
        }
    }

    /// `_magkey_for_band`.
    fn mag_key(self) -> &'static str {
        match self {
            Band::L | Band::G => "Vmag",
            Band::R => "Rmag",
            Band::B => "Bmag",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Band::L => "L",
            Band::R => "R",
            Band::G => "G",
            Band::B => "B",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MeasureParams {
    band: Band,
    sigma: f64,
    clip: f64,
    sys: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<(f64, f64)>,
    #[serde(default, deserialize_with = "any_region")]
    region: Option<Region>,
    #[serde(default, deserialize_with = "any_rect")]
    bg: Option<Rect>,
    /// The side of the background box looked for when none is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bgbox: Option<usize>,
    /// The background boxes of the four quadrants are measured too.
    #[serde(default)]
    quadrants: bool,
    /// Keep the region in the library under this name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    save: Option<String>,
    /// Measure the region of this name of the library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    named: Option<String>,
    /// Take the region of this name out of the library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    forget: Option<String>,
    /// The file of the library, the one of the application when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    library: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pixscale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    out: Option<String>,
}

/// A rectangle as four numbers, as the text `x,y,w,h` of the window, or nothing.
fn any_rect<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<Rect>, D::Error> {
    use serde::de::Error as _;
    match Value::deserialize(d)? {
        Value::Null => Ok(None),
        Value::String(s) if s.trim().is_empty() => Ok(None),
        Value::String(s) => rect(&s, "the region").map(Some).map_err(D::Error::custom),
        Value::Array(a) if a.is_empty() => Ok(None),
        Value::Array(a) => {
            let n: Vec<usize> = a.iter().filter_map(Value::as_f64).map(|v| v.max(0.0) as usize).collect();
            match n[..] {
                [x, y, w, h] => Ok(Some((x, y, w, h))),
                _ => Err(D::Error::custom("a region takes x, y, width and height")),
            }
        }
        _ => Err(D::Error::custom("a region takes x, y, width and height")),
    }
}

fn pair(s: &str, name: &str) -> Result<(f64, f64)> {
    let (a, b) =
        s.split_once(',').ok_or_else(|| Error::param("magnitude_measure", format!("{name} takes two values separated by a comma")))?;
    let a = a.trim().parse::<f64>().map_err(|_| Error::param("magnitude_measure", format!("Bad number in {name}")))?;
    let b = b.trim().parse::<f64>().map_err(|_| Error::param("magnitude_measure", format!("Bad number in {name}")))?;
    Ok((a, b))
}

fn rect(s: &str, name: &str) -> Result<(usize, usize, usize, usize)> {
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 4 {
        return Err(Error::param("magnitude_measure", format!("{name} takes x, y, width and height separated by commas")));
    }
    let mut v = [0usize; 4];
    for (i, p) in parts.iter().enumerate() {
        v[i] = p.trim().parse::<usize>().map_err(|_| Error::param("magnitude_measure", format!("Bad number in {name}")))?;
    }
    Ok((v[0], v[1], v[2], v[3]))
}

fn parse_magnitude_measure(args: &[String]) -> Result<Value> {
    let mut p = MeasureParams {
        band: Band::L,
        sigma: 5.0,
        clip: 2.5,
        sys: 0.10,
        cat: Some("auto".into()),
        at: None,
        region: None,
        bg: None,
        bgbox: Some(50),
        quadrants: false,
        save: None,
        named: None,
        forget: None,
        library: None,
        pixscale: None,
        out: None,
    };
    if let Some(b) = words::opt(args, "band") {
        p.band = Band::parse(b).ok_or_else(|| Error::param("magnitude_measure", format!("Unknown band {b}, aborting.")))?;
    }
    if let Some(v) = words::opt(args, "sigma") {
        p.sigma = v.parse().map_err(|_| Error::param("magnitude_measure", "Bad value for -sigma"))?;
    }
    if let Some(v) = words::opt(args, "clip") {
        p.clip = v.parse().map_err(|_| Error::param("magnitude_measure", "Bad value for -clip"))?;
    }
    if let Some(v) = words::opt(args, "sys") {
        p.sys = v.parse().map_err(|_| Error::param("magnitude_measure", "Bad value for -sys"))?;
    }
    if let Some(v) = words::opt(args, "cat") {
        p.cat = Some(v.to_string());
    }
    if let Some(v) = words::opt(args, "at") {
        p.at = Some(pair(v, "-at")?);
    }
    if let Some(v) = words::opt(args, "region").filter(|v| !v.trim().is_empty()) {
        p.region = Region::parse("magnitude_measure", v)?;
    }
    if let Some(v) = words::opt(args, "bg").filter(|v| !v.trim().is_empty()) {
        p.bg = Some(rect(v, "-bg")?);
    }
    if let Some(v) = words::opt(args, "bgbox") {
        p.bgbox = Some(words::uint(v, "bgbox")? as usize);
    }
    p.quadrants = words::flag(args, "quadrants");
    let word = |k: &str| words::opt(args, k).map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
    (p.save, p.named, p.forget, p.library) = (word("save"), word("named"), word("forget"), word("library"));
    if let Some(v) = words::opt(args, "pixscale") {
        p.pixscale = Some(v.parse().map_err(|_| Error::param("magnitude_measure", "Bad value for -pixscale"))?);
    }
    if let Some(v) = words::opt(args, "out") {
        p.out = Some(v.to_string());
    }
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !matches!(
                key,
                "band"
                    | "sigma"
                    | "clip"
                    | "sys"
                    | "cat"
                    | "at"
                    | "region"
                    | "bg"
                    | "bgbox"
                    | "pixscale"
                    | "out"
                    | "quadrants"
                    | "save"
                    | "named"
                    | "forget"
                    | "library"
            ) {
                return Err(Error::param("magnitude_measure", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    if p.sigma <= 0.0 || p.clip <= 0.0 || p.sys < 0.0 {
        return Err(Error::param("magnitude_measure", "The thresholds must be positive, aborting."));
    }
    ser(&p)
}

/// The magnitudes of a catalogue star: B, V and R, and one without a band of its own.
#[derive(Debug, Clone, Copy, Default)]
struct CatalogStar {
    x: f64,
    y: f64,
    bmag: Option<f64>,
    vmag: Option<f64>,
    rmag: Option<f64>,
    mag: Option<f64>,
}

impl CatalogStar {
    /// `BAND_TO_MAGKEY`; the magnitude without a band stands for the one of the frame.
    fn of_band(&self, band: Band) -> Option<f64> {
        match band {
            Band::L | Band::G => self.vmag,
            Band::R => self.rmag,
            Band::B => self.bmag,
        }
        .or(self.mag)
    }

    /// The magnitudes of the red, green and blue channels.
    fn rgb(&self, band: Band) -> [Option<f64>; 3] {
        let own = |b: Band| if band == b || (band == Band::L && b == Band::G) { self.mag } else { None };
        [self.rmag.or(own(Band::R)), self.vmag.or(own(Band::G)), self.bmag.or(own(Band::B))]
    }
}

/// Reads the catalogue CSV: `x, y` in pixels or `ra, dec` in degrees, then the magnitudes by the
/// names of their columns (`vmag`, `bmag`, `rmag`, `mag`), a third column without a name being
/// `mag`. Any number of comment lines starts with `#`.
fn read_catalog(path: &std::path::Path, wcs: Option<&astrot_core::wcs::Wcs>) -> Result<Vec<CatalogStar>> {
    let text = astrot_core::textfile::read_table(path).map_err(|e| Error::io(path, e))?;
    let mut out = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let fields: Vec<&str> = line.split([',', '\t']).map(|f| f.trim().trim_matches('"')).collect();
        if names.is_empty() {
            let header = fields.iter().any(|f| f.parse::<f64>().is_err() && !f.is_empty());
            names =
                if header { fields.iter().map(|f| f.to_ascii_lowercase()).collect() } else { ["x", "y", "mag"].map(String::from).to_vec() };
            if header {
                continue;
            }
        }
        let get = |keys: &[&str]| {
            names
                .iter()
                .position(|n| keys.contains(&n.as_str()))
                .and_then(|i| fields.get(i))
                .and_then(|f| f.parse::<f64>().ok())
                .filter(|v| v.is_finite())
        };
        let mut star = CatalogStar {
            bmag: get(&["bmag", "b"]),
            vmag: get(&["vmag", "v"]),
            rmag: get(&["rmag", "r"]),
            mag: get(&["mag"]),
            ..CatalogStar::default()
        };
        if let (Some(ra), Some(dec)) = (get(&["ra", "ra_deg", "raj2000"]), get(&["dec", "dec_deg", "dej2000"])) {
            let Some(wcs) = wcs else {
                return Err(Error::param("magnitude_measure", "The catalogue holds sky coordinates and the image has no WCS, aborting."));
            };
            let Some([x, y]) = wcs.world_to_pixel(ra, dec) else { continue };
            // FITS pixels count from one
            (star.x, star.y) = (x - 1.0, y - 1.0);
        } else if let (Some(x), Some(y)) = (get(&["x"]), get(&["y"])) {
            (star.x, star.y) = (x, y);
        } else {
            continue;
        }
        out.push(star);
    }
    Ok(out)
}

/// The stars of the field with the magnitudes of two tables of one online catalogue: `bv` (V and
/// B) and `red` (R). APASS gives r' for R, SIMBAD what it holds.
fn fetch_online(e: &Engine, img: &Image, wcs: &astrot_core::wcs::Wcs, (bv, red, who): (&str, &str, &str)) -> Result<Vec<CatalogStar>> {
    e.require_online("magnitude_measure")?;
    let fail = |m: String| Error::param("magnitude_measure", m);
    let (w, h) = (img.width() as f64, img.height() as f64);
    // the centre and the corners of the reference, pixels from 0 on the frame held top down, as
    // pixels from 1 of the frame as it is held
    let at = |x: f64, y: f64| if img.meta.display_top_down { [x + 1.0, y + 1.0] } else { [x + 1.0, h - y] };
    let [ra, dec] = wcs.pixel_to_world(at(w / 2.0, h / 2.0)).ok_or_else(|| fail("the centre of the image has no sky position".into()))?;
    let mut radius: f64 = 0.0;
    for p in [at(0.0, 0.0), at(w, 0.0), at(0.0, h), at(w, h)] {
        if let Some([a, d]) = wcs.pixel_to_world(p) {
            radius = radius.max(separation(ra, dec, a, d));
        }
    }
    let ask = |name: &str| -> Result<Vec<astrot_net::Row>> {
        let table = astrot_net::table(name).ok_or_else(|| fail(format!("the catalogue {name} is not available")))?;
        // the row limits of the reference: 10000 rows of SIMBAD, 20000 of VizieR
        let limit = if who == "SIMBAD" { 10_000 } else { 20_000 };
        astrot_net::cone_search_exact(table, ra, dec, radius * 1.05, limit).map_err(|err| fail(format!("the {who} query failed: {err}")))
    };
    let bv = ask(bv)?;
    // the first row at each position
    let mut red_of = std::collections::HashMap::new();
    for r in ask(red).unwrap_or_default() {
        red_of.entry(sky_key(r.ra, r.dec)).or_insert(r.mag);
    }
    Ok(bv
        .iter()
        .filter_map(|row| {
            let [x, y] = wcs.world_to_pixel(row.ra, row.dec)?;
            let (x, y) = (x - 1.0, y - 1.0);
            // on the frame as the reference holds it, rows from the top
            let yr = if img.meta.display_top_down { y } else { h - 1.0 - y };
            if !(0.0..w).contains(&x) || !(0.0..h).contains(&yr) {
                return None;
            }
            let r = red_of.get(&sky_key(row.ra, row.dec)).copied().flatten();
            // SIMBAD keeps the objects with a spectral type, or with B and V to guess one; APASS
            // keeps every star, a star without a magnitude still takes part in the matching
            if who == "SIMBAD" {
                let sp = row.name.trim().to_uppercase();
                let typed = !sp.is_empty() && sp != "OBJECT" && !sp.starts_with("SN") && !sp.starts_with("KA");
                let guessed = match (row.bmag, row.mag) {
                    (Some(b), Some(v)) => (b - v) != 1.40,
                    _ => false,
                };
                if !typed && !guessed {
                    return None;
                }
            }
            Some(CatalogStar { x, y, bmag: row.bmag, vmag: row.mag, rmag: r, mag: None })
        })
        .collect())
}

/// A position as the key of a table; the two zeros are the same place.
fn sky_key(ra: f64, dec: f64) -> (u64, u64) {
    ((ra + 0.0).to_bits(), (dec + 0.0).to_bits())
}

const APASS: (&str, &str, &str) = ("apass", "apass_r", "APASS");
const SIMBAD: (&str, &str, &str) = ("simbad_bv", "simbad_r", "SIMBAD");

/// `_merge_gaia_xp_and_simbad_stars`: the stars of `more` that have none of `stars` within two
/// arc seconds are added.
fn merge_stars(stars: &mut Vec<CatalogStar>, more: Vec<CatalogStar>, wcs: &astrot_core::wcs::Wcs) {
    let near = 2.0 / wcs.pixel_scale()[0].abs().max(1e-6);
    let mut places = astrot_core::near::Grid::new(near.max(16.0));
    stars.iter().for_each(|s| places.push(s.x, s.y));
    for s in more {
        if !places.any(s.x, s.y, near, |i| (stars[i].x - s.x).hypot(stars[i].y - s.y) <= near) {
            stars.push(s);
        }
    }
}

/// `_fetch_local_gaia_stars_and_cache`: the stars of the field with a local Gaia XP spectrum, their
/// B, V and R from the spectrum.
fn gaia_stars(img: &Image, wcs: &astrot_core::wcs::Wcs) -> Vec<CatalogStar> {
    let (w, h) = (img.width() as f64, img.height() as f64);
    let all = super::spectral::load_xp_table();
    // `find_nearest_batch(coords, 5")`: the frame is sampled every min(H, W) / 200 pixels (rows
    // counted from the top, as the reference holds the frame) and every sample keeps the library
    // star nearest to it within five arc seconds
    let (wi, hi) = (img.width(), img.height());
    let step = (wi.min(hi) / 200).max(1);
    let mut by_dec: Vec<usize> = (0..all.len()).collect();
    by_dec.sort_by(|a, b| all[*a].dec.total_cmp(&all[*b].dec));
    let decs: Vec<f64> = by_dec.iter().map(|i| all[*i].dec).collect();
    let rows: Vec<usize> = (0..hi).step_by(step).collect();
    let picked: Vec<Vec<usize>> = crate::parx::tasks(&rows[..], |&yr| {
        let mut out = Vec::new();
        for xr in (0..wi).step_by(step) {
            let Some([ra, dec]) = wcs.pixel_to_world([xr as f64 + 1.0, (hi - yr) as f64]) else { continue };
            if !ra.is_finite() || !dec.is_finite() {
                continue;
            }
            let r = 5.0 / 3600.0;
            let lo = decs.partition_point(|d| *d < dec - r);
            let cosd = dec.to_radians().cos().abs().max(1e-6);
            let mut best: Option<(usize, f64)> = None;
            for &k in &by_dec[lo..] {
                let s = &all[k];
                if s.dec > dec + r {
                    break;
                }
                let sep = ((s.ra - ra) * cosd).hypot(s.dec - dec) * 3600.0;
                if best.is_none_or(|(bk, bs)| sep < bs || (sep == bs && k < bk)) {
                    best = Some((k, sep));
                }
            }
            if let Some((k, sep)) = best.filter(|(_, s)| *s <= 5.0) {
                let _ = sep;
                out.push(k);
            }
        }
        out
    });
    let mut chosen: Vec<usize> = picked.into_iter().flatten().collect();
    chosen.sort_unstable();
    chosen.dedup();
    let table: Vec<&astrot_ops::spcc_gaia::XpStar> = chosen.iter().map(|k| &all[*k]).collect();
    crate::parx::tasks(&table[..], |star| {
        let [x, y] = wcs.world_to_pixel(star.ra, star.dec)?;
        let (x, y) = (x - 1.0, y - 1.0);
        let yr = if img.meta.display_top_down { y } else { h - 1.0 - y };
        if !(0.0..w).contains(&x) || !(0.0..h).contains(&yr) {
            return None;
        }
        let [b, v, r] = star.johnson_bvr()?;
        Some(CatalogStar { x, y, bmag: Some(b), vmag: Some(v), rmag: Some(r), mag: None })
    })
    .into_iter()
    .flatten()
    .collect()
}

/// The angle between two directions, degrees.
fn separation(ra0: f64, dec0: f64, ra1: f64, dec1: f64) -> f64 {
    let (a0, d0, a1, d1) = (ra0.to_radians(), dec0.to_radians(), ra1.to_radians(), dec1.to_radians());
    let s = ((d1 - d0) / 2.0).sin().powi(2) + d0.cos() * d1.cos() * ((a1 - a0) / 2.0).sin().powi(2);
    2.0 * s.sqrt().min(1.0).asin().to_degrees()
}

/// `_match_starlist_to_sources`: the catalogue stars and the detections that are each other's
/// nearest, within `max_dist` pixels.
fn match_stars(catalog: &[CatalogStar], sources: &[sep::Source], max_dist: f64) -> Vec<(usize, usize)> {
    let nearest_cat: Vec<(usize, f64)> = crate::parx::tasks(sources, |s| {
        let (mut best, mut at) = (f64::INFINITY, 0usize);
        for (i, c) in catalog.iter().enumerate() {
            let (dx, dy) = (c.x - s.x, c.y - s.y);
            let d2 = dx * dx + dy * dy;
            if d2 < best {
                best = d2;
                at = i;
            }
        }
        (at, best)
    });
    let r2 = max_dist * max_dist;
    let found: Vec<Option<(usize, usize)>> = crate::parx::task_range(catalog.len(), |i| {
        let c = &catalog[i];
        if !c.x.is_finite() || !c.y.is_finite() {
            return None;
        }
        let (mut best, mut at) = (f64::INFINITY, 0usize);
        for (j, s) in sources.iter().enumerate() {
            let (dx, dy) = (s.x - c.x, s.y - c.y);
            let d2 = dx * dx + dy * dy;
            if d2 < best {
                best = d2;
                at = j;
            }
        }
        (best <= r2 && nearest_cat[at].0 == i && nearest_cat[at].1 <= r2).then_some((i, at))
    });
    found.into_iter().flatten().collect()
}

/// The samples of a rectangle of the planes, clipped to the frame.
fn rect_samples(planes: &[Vec<f32>], w: usize, h: usize, r: Rect) -> Vec<Vec<f32>> {
    let (x1, y1) = ((r.0 + r.2).min(w), (r.1 + r.3).min(h));
    planes.iter().map(|p| (r.1..y1).flat_map(|y| p[(y * w + r.0.min(w)).min(y * w + x1)..y * w + x1].iter().copied()).collect()).collect()
}

/// `_mask_sum`: in double for a mono frame, in single precision sample after sample for the
/// channels of a colour one (`sum(axis=0)` of single precision rows).
fn mask_sum(samples: &[Vec<f32>]) -> Vec<f64> {
    if let [one] = samples {
        return vec![astrot_cv::fops::pairwise_sum64(&one.iter().map(|v| f64::from(*v)).collect::<Vec<f64>>())];
    }
    samples.iter().map(|s| f64::from(s.iter().fold(0.0f32, |a, v| a + v))).collect()
}

/// The robust deviation of each channel: 1.4826 times the median distance to the median.
fn robust_sigma(samples: &[Vec<f32>]) -> Vec<f64> {
    let median = |mut v: Vec<f64>| {
        let n = v.len();
        match crate::parx::mid_pair_total64(&mut v[..]) {
            None => f64::NAN,
            Some((_, hi)) if n % 2 == 1 => hi,
            Some((lo, hi)) => (lo + hi) / 2.0,
        }
    };
    samples
        .iter()
        .map(|s| {
            let v: Vec<f64> = s.iter().map(|x| f64::from(*x)).collect();
            let m = median(v.clone());
            1.4826 * median(v.iter().map(|x| (x - m).abs()).collect())
        })
        .collect()
}

type Rect = (usize, usize, usize, usize);

/// A rectangle of the frame as it is held, on the rows top down.
fn turned(r: Rect, h: usize, bottom_up: bool) -> Rect {
    if bottom_up { (r.0, h.saturating_sub(r.1 + r.3), r.2, r.3) } else { r }
}

/// The regions kept in sky coordinates: name, shape and the corners (RA, Dec) of the outline.
fn read_library(path: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("regions").and_then(Value::as_array).cloned())
        .unwrap_or_default()
}

fn write_library(path: &std::path::Path, regions: &[Value]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    let text = serde_json::to_string_pretty(&json!({ "version": 1, "regions": regions }))
        .map_err(|e| Error::Internal { op: "magnitude_measure".into(), message: e.to_string() })?;
    astrot_core::atomic::save(path, text).map_err(|e| Error::io(path, e))
}

fn region_names(regions: &[Value]) -> Vec<String> {
    let mut n: Vec<String> = regions.iter().filter_map(|r| r["name"].as_str().map(str::to_string)).collect();
    n.sort();
    n
}

fn default_library() -> std::path::PathBuf {
    astrot_core::dirs::data_home().unwrap_or_else(std::env::temp_dir).join("AstroT").join("magnitude_regions.json")
}

/// The names of the regions the Magnitude Tool keeps.
pub fn kept_region_names() -> Vec<String> {
    region_names(&read_library(&default_library()))
}

fn library_path(e: &Engine, given: Option<&str>) -> std::path::PathBuf {
    given.map_or_else(default_library, |p| e.resolve(p))
}

/// `build_sky_region`: the outline of a region on the sky, the sides of a box cut in sixteen.
fn sky_region(name: &str, region: &Region, wcs: &astrot_core::wcs::Wcs) -> Result<Value> {
    let mut sky = Vec::new();
    for q in region.outline() {
        // the corners count from the edge of the first pixel, FITS from its centre as one
        let [ra, dec] = wcs
            .pixel_to_world([q[0] + 0.5, q[1] + 0.5])
            .ok_or_else(|| Error::param("magnitude_measure", "the region has no position on the sky"))?;
        sky.push([ra, dec]);
    }
    let kind = match region {
        Region::Box(_) => "box",
        Region::Ellipse(_) => "ellipse",
        Region::Path(_) => "freehand",
    };
    Ok(json!({ "name": name, "kind": kind, "sky_verts": sky, "pixscale_ref": wcs.pixel_scale()[0].abs() }))
}

/// `region_to_mask`: the outline of a kept region on this frame.
fn region_on_frame(entry: &Value, wcs: &astrot_core::wcs::Wcs) -> Option<Region> {
    let corners: Option<Vec<[f64; 2]>> = entry["sky_verts"]
        .as_array()?
        .iter()
        .map(|q| {
            let [x, y] = wcs.world_to_pixel(q[0].as_f64()?, q[1].as_f64()?)?;
            Some([x - 0.5, y - 0.5])
        })
        .collect();
    corners.filter(|c| c.len() >= 3).map(Region::Path)
}

/// `find_quadrant_backgrounds`: the darkest box of each quadrant, away from the one already taken.
fn quadrant_boxes(lum: &[f32], w: usize, h: usize, side: usize, taken: Rect) -> Vec<(&'static str, Rect)> {
    let (hw, hh) = (w / 2, h / 2);
    let keep = |x: usize, y: usize| {
        let near = |v: usize, at: usize, len: usize| v + side >= at && v < at + len + side;
        near(x, taken.0, taken.2) && near(y, taken.1, taken.3)
    };
    [
        ("top left", 0, 0, hw, hh),
        ("top right", hw, 0, w - hw, hh),
        ("bottom left", 0, hh, hw, h - hh),
        ("bottom right", hw, hh, w - hw, h - hh),
    ]
    .into_iter()
    .filter(|(_, _, _, qw, qh)| *qw > 2 * side && *qh > 2 * side)
    .map(|(name, qx, qy, qw, qh)| {
        let crop: Vec<f32> = crate::parx::collect_range(qw * qh, |k| {
            let (x, y) = (qx + k % qw, qy + k / qw);
            if keep(x, y) { f32::INFINITY } else { lum[y * w + x] }
        });
        let margin = 100usize.min((qw.min(qh) / 2).saturating_sub(side + 1));
        let (x, y, bw, bh) = astrot_color::color_ops::auto_rect_box(&crop, qw, qh, side, margin);
        (name, (qx + x.max(0) as usize, qy + y.max(0) as usize, bw.max(0) as usize, bh.max(0) as usize))
    })
    .collect()
}

fn exec_magnitude_measure(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let mut p: MeasureParams = de(v)?;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let bottom_up = !img.meta.display_top_down;
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta);
    let library = library_path(e, p.library.as_deref());
    let solved =
        || wcs.as_ref().ok_or_else(|| Error::param("magnitude_measure", "A region on the sky needs a plate solved image, aborting."));
    if let Some(name) = &p.forget {
        let mut all = read_library(&library);
        let before = all.len();
        all.retain(|r| r["name"].as_str() != Some(name));
        if all.len() == before {
            return Err(Error::param("magnitude_measure", format!("No region is called {name}.")));
        }
        write_library(&library, &all)?;
        return Ok(Outcome { messages: vec![format!("Region removed: {name}")], data: Some(json!({ "regions": region_names(&all) })) });
    }
    if let Some(name) = &p.named {
        let all = read_library(&library);
        let entry = all
            .iter()
            .find(|r| r["name"].as_str() == Some(name))
            .ok_or_else(|| Error::param("magnitude_measure", format!("No region is called {name}.")))?;
        let region = region_on_frame(entry, solved()?).filter(|r| !r.samples(w, h).is_empty());
        p.region = Some(region.ok_or_else(|| Error::param("magnitude_measure", format!("The region {name} is outside the frame.")))?);
    }
    let mut kept = None;
    if let Some(name) = &p.save {
        let region = p.region.as_ref().ok_or_else(|| Error::param("magnitude_measure", "Draw a region first."))?;
        let entry = sky_region(name, region, solved()?)?;
        let mut all = read_library(&library);
        all.retain(|r| r["name"].as_str() != Some(name));
        all.push(entry);
        write_library(&library, &all)?;
        kept = Some(format!("Region stored on the sky: {name}"));
    }
    let mono = img.channels() < 3;
    let mut messages: Vec<String> = kept.into_iter().collect();

    // the reference reads the frame top down
    let take = if mono { 1 } else { 3 };
    let planes: Vec<Vec<f32>> = img
        .planes()
        .take(take)
        .map(|pl| {
            if bottom_up {
                let mut out = vec![0.0f32; w * h];
                crate::parx::chunks_mut_enum(&mut out[..], w, |y, row| {
                    row.copy_from_slice(&pl[(h - 1 - y) * w..(h - y) * w]);
                });
                out
            } else {
                pl.to_vec()
            }
        })
        .collect();
    let gray: Vec<f32> =
        if mono { planes[0].clone() } else { crate::parx::collect_range(w * h, |i| (planes[0][i] + planes[1][i] + planes[2][i]) / 3.0) };

    // `_detect_sources`
    let bkg = sep::Background::new(&gray, w, h, None, sep::BackgroundOptions::default());
    let back = bkg.back();
    let sub: Vec<f32> = crate::parx::collect_range(w * h, |i| gray[i] - back[i]);
    sep::extract::reset_rand();
    let noise = sep::Noise::StdDev(f64::from(bkg.globalrms));
    let sources = sep::extract(&sub, w, h, p.sigma as f32, noise, &sep::ExtractOptions::default())
        .map_err(|err| Error::param("magnitude_measure", format!("the detection of the stars failed: {err:?}")))?;
    if sources.is_empty() {
        return Err(Error::param("magnitude_measure", "No star to measure, aborting."));
    }
    let fwhm = phot::estimate_fwhm(&crate::parx::map_collect(&sources[..], |s| f64::from(s.a)), p.clip);

    // the catalogue: a file, or the APASS stars of the field
    let mut catalog = match p.cat.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        None => Vec::new(),
        Some(name) if name.eq_ignore_ascii_case("apass") || name.eq_ignore_ascii_case("simbad") => {
            let source = if name.eq_ignore_ascii_case("apass") { APASS } else { SIMBAD };
            let wcs = wcs
                .as_ref()
                .ok_or_else(|| Error::param("magnitude_measure", "The stars of a catalogue need a plate solved image, aborting."))?;
            let stars = fetch_online(e, img, wcs, source)?;
            messages.push(format!("Catalogue: {} {} stars in the field", stars.len(), source.2));
            stars
        }
        Some(name) if name.eq_ignore_ascii_case("gaia") || name.eq_ignore_ascii_case("auto") => {
            let wcs = wcs
                .as_ref()
                .ok_or_else(|| Error::param("magnitude_measure", "The stars of a catalogue need a plate solved image, aborting."))?;
            let mut stars = gaia_stars(img, wcs);
            messages.push(format!("Catalogue: {} Gaia XP stars in the field", stars.len()));
            if name.eq_ignore_ascii_case("auto") {
                // SIMBAD completes the spectra, APASS is asked when the list stays short
                let mut failed = None;
                for source in [SIMBAD, APASS] {
                    if source.2 == "APASS" && stars.len() >= 20 {
                        break;
                    }
                    match fetch_online(e, img, wcs, source) {
                        Ok(more) => {
                            messages.push(format!("Catalogue: {} {} stars in the field", more.len(), source.2));
                            merge_stars(&mut stars, more, wcs);
                        }
                        Err(err) => {
                            messages.push(err.to_string());
                            failed = Some(err);
                        }
                    }
                }
                if let Some(err) = failed.filter(|_| stars.is_empty()) {
                    return Err(err);
                }
            }
            if stars.is_empty() {
                return Err(Error::param(
                    "magnitude_measure",
                    "no Gaia XP spectrum in the field: download it with Gaia Local Library, \"Download the XP spectra\" on",
                ));
            }
            stars
        }
        Some(file) => {
            let path = e.resolve(file);
            let stars = read_catalog(&path, wcs.as_ref())?;
            messages.push(format!("Catalogue: {} stars from {}", stars.len(), path.display()));
            stars
        }
    };
    if bottom_up {
        for c in &mut catalog {
            c.y = h as f64 - 1.0 - c.y;
        }
    }
    let mut matches = Vec::new();
    if !catalog.is_empty() {
        for r in [3.0, 6.0, 12.0, 24.0] {
            matches = match_stars(&catalog, &sources, r);
            if matches.len() >= 16 {
                break;
            }
        }
        if matches.is_empty() {
            return Err(Error::param("magnitude_measure", "No catalog stars matched the detected ones, aborting."));
        }
        messages.push(format!("{} of {} catalogue stars matched", matches.len(), catalog.len()));
        if matches.len() < 12 || (catalog.len() >= 20 && (matches.len() as f64) < 0.15 * catalog.len() as f64) {
            messages.push("Low match rate between the catalogue and the stars: check the solution of the image.".to_string());
        }
    }
    // the stars measured: the matched ones, every detection without a catalogue
    let at: Vec<usize> = if catalog.is_empty() { (0..sources.len()).collect() } else { matches.iter().map(|m| m.1).collect() };
    let stars: Vec<phot::Source> = at
        .iter()
        .map(|j| phot::Source { x: sources[*j].x, y: sources[*j].y, a: f64::from(sources[*j].a), b: f64::from(sources[*j].b) })
        .collect();
    let xs: Vec<f64> = stars.iter().map(|s| s.x).collect();
    let ys: Vec<f64> = stars.iter().map(|s| s.y).collect();
    let (r_ap, r_in, r_out) = phot::per_star_radii(&stars);
    let (crowd, n_crowded, n_total) = phot::crowding_fraction(&xs, &ys, &r_out);
    if crowd >= 0.25 && n_total >= 10 {
        messages.push(format!("Dense field: {n_crowded} of {n_total} stars have a neighbor inside their background annulus."));
    }

    // the zero points
    let refs: Vec<&[f32]> = planes.iter().map(Vec::as_slice).collect();
    let zps: Vec<phot::ZeroPoint> = if catalog.is_empty() {
        Vec::new()
    } else if mono {
        let mags: Vec<Option<f64>> = matches.iter().map(|m| catalog[m.0].of_band(p.band)).collect();
        vec![phot::compute_zero_points_mono(&stars, &mags, refs[0], w, h, p.clip)]
    } else {
        let mags: Vec<[Option<f64>; 3]> = matches.iter().map(|m| catalog[m.0].rgb(p.band)).collect();
        phot::compute_zero_points_rgb(&stars, &mags, [refs[0], refs[1], refs[2]], w, h, p.clip).to_vec()
    };
    let labels: &[&str] = if mono { &[p.band.label()] } else { &["R", "G", "B"] };
    for (z, name) in zps.iter().zip(labels) {
        match z.zp {
            Some(value) => messages.push(format!(
                "Zero point ({name}): {value:.4} from {} of {} stars, std {:.4}",
                z.n,
                z.used,
                z.std.unwrap_or(f64::NAN)
            )),
            None => messages.push(format!("Zero point ({name}): no star with a magnitude")),
        }
    }
    // the channel of the band of the window
    let main = if mono {
        0
    } else {
        match p.band {
            Band::R => 0,
            Band::L | Band::G => 1,
            Band::B => 2,
        }
    };
    let zp_of = |c: usize| zps.get(c).and_then(|z| z.zp);
    let back_y = |y: f64| if bottom_up { h as f64 - 1.0 - y } else { y };

    // the photometry of every star
    let fluxes: Vec<Vec<f64>> = refs.iter().map(|pl| phot::aperture_photometry_mono(pl, w, h, &xs, &ys, &r_ap, &r_in, &r_out)).collect();
    let mut table = String::from("x,y,flux,mag\n");
    for i in 0..stars.len() {
        let mag = phot::mag_from_flux(fluxes[main][i], zp_of(main));
        table.push_str(&format!(
            "{:.3},{:.3},{:.6},{}\n",
            xs[i],
            back_y(ys[i]),
            fluxes[main][i],
            mag.map(|m| format!("{m:.4}")).unwrap_or_default()
        ));
    }

    // the object (`measure_object_region`)
    let mut object = Value::Null;
    let mut last = None;
    if let Some(r) =
        p.region.clone().or_else(|| p.at.map(|(x, y)| Region::Box([x.round().max(0.0) as i64, y.round().max(0.0) as i64, 1, 1])))
    {
        let inside = if bottom_up { r.turned(h) } else { r.clone() }.samples(w, h);
        let obj: Vec<Vec<f32>> = planes.iter().map(|pl| inside.iter().map(|&i| pl[i]).collect()).collect();
        let area = obj[0].len();
        if area == 0 {
            return Err(Error::param("magnitude_measure", "The object region is empty, aborting."));
        }
        let bg_rect = match p.bg {
            Some(b) => turned(b, h, bottom_up),
            None => {
                let lum_planes: Vec<&[f32]> = if mono { vec![refs[0]; 3] } else { refs.clone() };
                let lum = astrot_color::color_ops::auto_rect_luminance(&lum_planes);
                let (x, y, bw, bh) = astrot_color::color_ops::auto_rect_box(&lum, w, h, p.bgbox.unwrap_or(50), 100);
                (x.max(0) as usize, y.max(0) as usize, bw.max(0) as usize, bh.max(0) as usize)
            }
        };
        let bg = rect_samples(&planes, w, h, bg_rect);
        let bg_area = bg[0].len();
        if bg_area < 25 {
            return Err(Error::param("magnitude_measure", "Background region is missing or too small."));
        }
        let (sum, bg_sum, sigma) = (mask_sum(&obj), mask_sum(&bg), robust_sigma(&bg));
        let scale = area as f64 / bg_area as f64;
        let net: Vec<f64> = sum.iter().zip(&bg_sum).map(|(s, b)| s - b * scale).collect();
        let flux_err: Vec<f64> = sigma.iter().map(|s| s * (area as f64).sqrt()).collect();
        let pixscale = p.pixscale.or_else(|| wcs.as_ref().map(|w| w.pixel_scale()[0].abs()));
        let area_asec2 = pixscale.map(|s| area as f64 * s * s);
        let pix_asec2 = pixscale.map(|s| s * s);
        let mag: Vec<Option<f64>> = (0..take).map(|c| phot::mag_from_flux(net[c], zp_of(c))).collect();
        let err: Vec<Option<f64>> =
            (0..take).map(|c| phot::mag_err_from_flux(net[c], flux_err[c], zps.get(c).and_then(|z| z.sem))).collect();
        let total: Vec<Option<f64>> = err.iter().map(|e| phot::combine_err(*e, p.sys).map(|t| 3.0 * t)).collect();
        let mu: Vec<Option<f64>> = (0..take).map(|c| area_asec2.and_then(|a| phot::mu_from_flux(net[c], a, zp_of(c)))).collect();
        let mu_bg: Vec<Option<f64>> =
            (0..take).map(|c| pix_asec2.and_then(|a| phot::mu_from_flux(bg_sum[c] / bg_area as f64, a, zp_of(c)))).collect();
        // the Bortle class comes from the green channel of a colour frame
        let sky = if mono { mu_bg[0] } else { mu_bg[1] };
        let bortle = if narrowband_like(img) { None } else { phot::bortle_from_sqm(sky) };
        let one = |v: Option<f64>| v.map_or("N/A".to_string(), |v| format!("{v:.3}"));
        messages.push(format!("Object area: {area} px, background area: {bg_area} px"));
        for (c, name) in labels.iter().enumerate() {
            messages.push(format!("Object magnitude ({name}): {} +/- {} (3 sigma)", one(mag[c]), one(total[c])));
        }
        if pixscale.is_some() {
            for (c, name) in labels.iter().enumerate() {
                messages.push(format!("Surface brightness ({name}): {}, background {} mag/arcsec2", one(mu[c]), one(mu_bg[c])));
            }
        }
        if let Some(b) = bortle {
            messages.push(format!("Estimated Bortle: {} (mu {:.2})", b.label, sky.unwrap_or(f64::NAN)));
        }
        // how far the surface brightness depends on where the background is taken
        let mut robustness = Value::Null;
        if p.quadrants
            && let Some(area_asec2) = area_asec2
        {
            let lum_planes: Vec<&[f32]> = if mono { vec![refs[0]; 3] } else { refs.clone() };
            let lum = astrot_color::color_ops::auto_rect_luminance(&lum_planes);
            let side = p.bgbox.unwrap_or(50);
            let mut rows = vec![("primary", bg_rect)];
            rows.extend(quadrant_boxes(&lum, w, h, side, bg_rect));
            let of = |rect: Rect| -> Vec<Option<f64>> {
                let bg = rect_samples(&planes, w, h, rect);
                let (n, sums) = (bg[0].len(), mask_sum(&bg));
                let scale = area as f64 / (n as f64).max(1.0);
                (0..take).map(|c| phot::mu_from_flux(sum[c] - sums[c] * scale, area_asec2, zp_of(c))).collect()
            };
            let values: Vec<(&str, Rect, Vec<Option<f64>>)> = rows.into_iter().map(|(n, r)| (n, r, of(r))).collect();
            let primary = values[0].2[main];
            for (name, _, v) in &values {
                let drift = match (v[main], primary) {
                    (Some(a), Some(b)) if *name != "primary" => format!(" ({:+.3})", a - b),
                    _ => String::new(),
                };
                messages.push(format!("Background {name}: surface brightness {}{drift}", one(v[main])));
            }
            let seen: Vec<f64> = values.iter().filter_map(|v| v.2[main]).collect();
            let spread = seen.iter().copied().fold(f64::NEG_INFINITY, f64::max) - seen.iter().copied().fold(f64::INFINITY, f64::min);
            if seen.len() >= 2 {
                messages.push(format!("Spread over the backgrounds: {spread:.3} mag"));
            }
            robustness = json!({
                "spread": if seen.len() >= 2 { Some(spread) } else { None },
                "rows": values.iter().map(|(n, r, v)| json!({
                    "name": n, "box": [r.0, turned(*r, h, bottom_up).1, r.2, r.3], "surface_brightnesses": v, "surface_brightness": v[main],
                })).collect::<Vec<_>>(),
            });
        }
        // `_record_measurement`: the flux-weighted centroid of the region on the sky, the time and
        // the airmass of the header, the filter card, and a check star of similar brightness
        let mean: Vec<f64> =
            (0..area).map(|k| obj.iter().take(3).map(|pl| f64::from(pl[k])).sum::<f64>() / obj.len().min(3) as f64).collect();
        let floor = mean.iter().copied().fold(f64::INFINITY, f64::min);
        let weights: Vec<f64> = mean.iter().map(|v| v - floor).collect();
        let wsum: f64 = weights.iter().sum();
        let (mut cx, mut cy) = (0.0, 0.0);
        for (k, &i) in inside.iter().enumerate() {
            let wk = if wsum > 0.0 && wsum.is_finite() { weights[k] / wsum } else { 1.0 / area as f64 };
            cx += (i % w) as f64 * wk;
            cy += (i / w) as f64 * wk;
        }
        let radec = wcs.as_ref().and_then(|wc| wc.pixel_to_world([cx + 1.0, back_y(cy) + 1.0]));
        let filter_raw = ["FILTER", "FILTER1", "FILT", "FILTNAME", "INSFLNAM"].iter().find_map(|k| img.meta.get_str(k).map(str::to_string));
        let (f_code, f_conf) = filter_raw.as_deref().map_or((None, "none"), super::aavso_batch::filter_to_aavso);
        let target_mag = if mono { mag[0] } else { mag[1] };
        let check = wcs.as_ref().and_then(|wc| {
            let scale = wc.pixel_scale()[0].abs() * 3600.0;
            let cands: Vec<&CatalogStar> =
                catalog.iter().filter(|s| s.vmag.is_some_and(f64::is_finite) && (s.x - cx).hypot(s.y - cy) * scale >= 10.0).collect();
            let by_v = |a: &&&CatalogStar, b: &&&CatalogStar| a.vmag.unwrap_or(f64::MAX).total_cmp(&b.vmag.unwrap_or(f64::MAX));
            let chosen = match target_mag {
                Some(t) => [Some(1.0), Some(2.0), Some(3.0), None].iter().find_map(|win| {
                    cands.iter().filter(|s| win.is_none_or(|wv| (s.vmag.unwrap_or(f64::MAX) - t).abs() <= wv)).min_by(by_v)
                }),
                None => cands.iter().min_by(by_v),
            }?;
            let [ra, _] = wc.pixel_to_world([chosen.x + 1.0, back_y(chosen.y) + 1.0])?;
            Some(json!({
                "name": format!("RA{ra:.4}"),
                "vmag": chosen.vmag,
                "kmags": { "R": chosen.rmag, "G": chosen.vmag, "B": chosen.bmag },
            }))
        });
        let names: &[&str] = if mono { &["L"] } else { &["R", "G", "B"] };
        let by_name = |v: &[Option<f64>]| names.iter().zip(v).map(|(n, m)| ((*n).to_string(), json!(m))).collect::<serde_json::Map<_, _>>();
        last = Some(json!({
            "mode": if mono { "mono" } else { "rgb" },
            "mags": by_name(&mag),
            "merrs": by_name(&err),
            "ra": radec.map(|r| r[0]),
            "dec": radec.map(|r| r[1]),
            "jd": super::aavso_batch::obs_jd(&img.meta),
            "amass": radec.and_then(|r| super::aavso_batch::airmass(&img.meta, r[0], r[1])),
            "filter_raw": filter_raw,
            "filter_aavso": f_code,
            "filter_conf": f_conf,
            "check": check,
        }));
        object = json!({
            "aavso": last,
            "robustness": robustness,
            "region": r.text(),
            "background": [bg_rect.0, turned(bg_rect, h, bottom_up).1, bg_rect.2, bg_rect.3],
            "flux": net,
            "flux_err": flux_err,
            "area_px": area,
            "pixscale_arcsec": pixscale,
            "area_arcsec2": area_asec2,
            "mag": mag[main],
            "mags": mag,
            "mag_err_stat": err,
            "mag_err_3sigma": total,
            "surface_brightness": mu[main],
            "surface_brightnesses": mu,
            "sky_surface_brightness": mu_bg[main],
            "sky_surface_brightnesses": mu_bg,
            "bortle": bortle.map(|b| b.bortle),
            "bortle_label": bortle.map(|b| b.label),
        });
    }
    if let Some(out) = p.out.as_deref().map(str::trim).filter(|o| !o.is_empty()) {
        let path = e.resolve(out);
        astrot_io::export::write_bytes(&path, table.as_bytes())?;
        messages.push(format!("Table written: {}", path.display()));
    }
    let z = zps.get(main);
    if last.is_some() {
        e.aavso_last = last;
    }
    Ok(Outcome {
        messages,
        data: Some(json!({
            "band": p.band.label(),
            "magkey": p.band.mag_key(),
            "stars": stars.len(),
            "detected": sources.len(),
            "zero_point": zp_of(main),
            "zero_points": zps.iter().map(|z| z.zp).collect::<Vec<_>>(),
            "zp_n": z.map(|z| z.n),
            "zp_std": z.and_then(|z| z.std),
            "zp_sem": z.and_then(|z| z.sem),
            "zp_used": z.map(|z| z.used),
            "crowding": [crowd, n_crowded as f64, n_total as f64],
            "fwhm": fwhm,
            "object": object,
            "regions": region_names(&read_library(&library)),
            "table": table,
        })),
    })
}

/// `_is_narrowband_like`: a filter of hydrogen, oxygen or sulphur, or a narrowband token.
fn narrowband_like(img: &Image) -> bool {
    let mut probe = String::new();
    for key in ["FILTER", "FILTER1", "FILTER2", "FILTNAME", "OBJECT", "IMAGETYP"] {
        if let Some(v) = img.meta.card(key).and_then(|c| c.value.as_str()) {
            probe.push_str(v.trim().to_uppercase().as_str());
            probe.push(' ');
        }
    }
    [
        "HA",
        "H-A",
        "H\u{391}",
        "HALPHA",
        "H_ALPHA",
        "H-ALPHA",
        "OIII",
        "O3",
        "[OIII]",
        "O-III",
        "O_III",
        "SII",
        "S2",
        "[SII]",
        "S-II",
        "S_II",
        "HBETA",
        "H-BETA",
        "H_BETA",
        "NARROW",
        "NB",
        "DUOBAND",
        "TRIBAND",
        "QUADBAND",
        "L-ENHANCE",
        "L-EXTREME",
        "L-ULTIMATE",
        "ALP-T",
        "ALPT",
        "ALP",
        "ANTLIA",
    ]
    .iter()
    .any(|t| probe.contains(t))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "magnitude_measure",
        aliases: &["mag_measure", "photometry", "magtool"],
        usage: "magnitude_measure [-band=L|R|G|B] [-sigma=5] [-clip=2.5] [-sys=0.10] [-cat=auto|gaia|simbad|apass|stars.csv] [-at=x,y] [-region=x,y,w,h|ellipse:x,y,w,h|path:x,y;x,y;...] [-bg=x,y,w,h] [-bgbox=50] [-quadrants] [-save=name] [-named=name] [-forget=name] [-library=file] [-pixscale=arcsec] [-out=table.csv]",
        summary: "magnitude tool: aperture photometry of the stars, photometric zero point, integrated magnitude, surface brightness and Bortle class",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: false,
        parse: parse_magnitude_measure,
        exec: exec_magnitude_measure,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-mag-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A frame of five flat discs of known flux on a background of 0.010.
    fn frame() -> (Image, Vec<(f64, f64, f64)>) {
        let (w, h) = (96usize, 96usize);
        let stars = [(24.3, 24.7, 400.0), (70.2, 26.1, 250.0), (26.6, 72.4, 160.0), (72.5, 70.8, 90.0), (48.4, 48.4, 50.0)];
        // a little noise, so that the detection has a deviation to work with
        let mut data: Vec<f32> = (0..w * h).map(|i| 0.010 + (((i * 2_654_435_761) >> 9) % 101) as f32 * 1e-5).collect();
        for (cx, cy, flux) in stars {
            let density = flux / (std::f64::consts::PI * 4.0);
            for y in 0..h {
                for x in 0..w {
                    let d2 = (x as f64 - cx).powi(2) + (y as f64 - cy).powi(2);
                    if d2 <= 4.0 {
                        data[y * w + x] += density as f32;
                    }
                }
            }
        }
        (Image::from_planar(w, h, 1, data).expect("the frame"), stars.to_vec())
    }

    #[test]
    fn a_region_of_the_library_is_found_again_on_a_shifted_frame() {
        let dir = scratch("sky");
        let (mut img, _) = frame();
        for (k, v) in [
            ("CRVAL1", 83.8),
            ("CRVAL2", -5.4),
            ("CRPIX1", 48.5),
            ("CRPIX2", 48.5),
            ("CD1_1", -5e-4),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 5e-4),
        ] {
            img.meta.set(k, astrot_core::CardValue::Real(v), "");
        }
        for (k, v) in [("CTYPE1", "RA---TAN"), ("CTYPE2", "DEC--TAN")] {
            img.meta.set(k, astrot_core::CardValue::Str(v.into()), "");
        }
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(img.clone());
        let run = |e: &mut Engine, line: &str| e.exec_line(line).map(|o| o.data.unwrap_or(Value::Null));
        let d = run(&mut e, "magnitude_measure -cat= -region=40,40,20,16 -bg=2,2,10,10 -save=m42 -library=lib.json").expect("stored");
        assert_eq!(d["regions"], json!(["m42"]));
        assert_eq!(d["object"]["area_px"], json!(320));
        // the same field ten columns to the right and five rows up
        img.meta.set("CRPIX1", astrot_core::CardValue::Real(58.5), "");
        img.meta.set("CRPIX2", astrot_core::CardValue::Real(53.5), "");
        e.image = Some(img);
        let d = run(&mut e, "magnitude_measure -cat= -named=m42 -bg=2,2,10,10 -quadrants -bgbox=10 -library=lib.json").expect("measured");
        let area = d["object"]["area_px"].as_f64().unwrap();
        assert!((area - 320.0).abs() <= 20.0, "{area}");
        let text = d["object"]["region"].as_str().unwrap();
        let x: f64 = text.trim_start_matches("path:").split(',').next().unwrap().parse().unwrap();
        assert!((x - 50.0).abs() < 0.2, "{text}");
        assert!(run(&mut e, "magnitude_measure -named=nothing -library=lib.json").is_err());
        assert_eq!(run(&mut e, "magnitude_measure -forget=m42 -library=lib.json").expect("removed")["regions"], json!([]));
    }

    #[test]
    fn the_zero_point_and_the_magnitudes_come_from_the_catalogue() {
        let dir = scratch("zp");
        let (img, stars) = frame();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(img);
        // The catalogue carries the same flux the frame holds, so the zero point is 20.
        let mut cat = String::from("x,y,mag,a,b\n");
        for (x, y, flux) in &stars {
            let mag = -2.5 * flux.log10() + 20.0;
            cat.push_str(&format!("{x:.3},{y:.3},{mag:.6},0.5,0.5\n"));
        }
        std::fs::write(dir.join("cat.csv"), cat).expect("the catalogue");
        let out = e
            .exec_line("magnitude_measure -cat=cat.csv -region=46,46,5,5 -bg=4,4,12,12 -pixscale=1.5 -out=table.csv")
            .expect("the measurement runs");
        let data = out.data.clone().expect("the data");
        let zp = data["zero_point"].as_f64().expect("a zero point");
        assert!((zp - 20.0).abs() < 0.15, "{zp}");
        assert_eq!(data["stars"], 5);
        let object = &data["object"];
        // The brightest disc at 48,48 has 50 counts over four pixels of radius.
        let mag = object["mag"].as_f64().expect("a magnitude");
        assert!((mag - (-2.5 * 50.0_f64.log10() + 20.0)).abs() < 0.3, "{mag}");
        let mu = object["surface_brightness"].as_f64().expect("a surface brightness");
        assert!(mu > mag, "the surface brightness of one pixel is brighter than the integrated magnitude");
        assert!(object["bortle"].is_null() || object["bortle"].as_u64().is_some());
        let table = std::fs::read_to_string(dir.join("table.csv")).expect("the table");
        assert!(table.starts_with("x,y,flux,mag\n"), "{table}");
        assert_eq!(table.lines().count(), 6, "{table}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_command_refuses_what_it_cannot_do() {
        let dir = scratch("refuse");
        let (img, _) = frame();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(img);
        assert!(e.exec_line("magnitude_measure -band=Z").is_err());
        assert!(e.exec_line("magnitude_measure -sigma=0").is_err());
        assert!(e.exec_line("magnitude_measure -plot").is_err());
        assert!(e.exec_line("magnitude_measure -cat=missing.csv").is_err());
        assert!(e.exec_line("magnitude_measure -at=1").is_err());
        // A sky catalogue without a WCS is refused instead of being read as pixels.
        std::fs::write(dir.join("sky.csv"), "ra,dec,mag\n10.0,20.0,12.0\n").expect("the catalogue");
        let err = e.exec_line("magnitude_measure -cat=sky.csv").expect_err("no WCS");
        assert!(err.to_string().contains("no WCS"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
