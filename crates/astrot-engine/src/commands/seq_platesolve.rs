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

//! The plate solving of a sequence with the solver of the engine (`astrometry_solver.c`): the
//! stars of each frame are matched with an online catalogue kept in a cache, the solution with its
//! SIP distortion goes in the header of the frame, and the astrometric registration in the
//! sequence.

use std::path::PathBuf;

use astrot_core::{Card, CardValue, Error, Image, Result};
use astrot_register::PsfStar;
use astrot_register::atpmatch::{Trans, catalog_star_match, inverse_on_grid, re_star_match};
use astrot_seq::seqfile::{DistoParam, DistoSource};
use astrot_seq::{RegParam, Sequence};

use super::astrometric::{AstroFraming, TanWcs, compute_hs_from_astrometry, decompose_cd};
use crate::Engine;

const DEGTORAD: f64 = std::f64::consts::PI / 180.0;
const RADTODEG: f64 = 180.0 / std::f64::consts::PI;
/// `RADCONV` of the engine.
const RADCONV: f64 = ((3600.0 * 180.0) / std::f64::consts::PI) / 1.0e3;
const RAD_TO_ASEC: f64 = 3600.0 * 180.0 / std::f64::consts::PI;
const ASEC_TO_DEG: f64 = 1.0 / 3600.0;
/// `BRIGHTEST_STARS`, `AT_MATCH_CATALOG_NBRIGHT`.
const BRIGHTEST_STARS: usize = 2000;
const CATALOG_NBRIGHT: i32 = 60;
const AT_MATCH_STARTN_LINEAR: usize = 6;
const CONV_TOLERANCE: f64 = 1.0e-2;
const TRANS_SANITY_CHECK: f64 = 0.1;
const MAX_TRIALS: usize = 5;
/// `percent_scale_range` and `sip_correction_order` of the preferences of the engine.
const PERCENT_SCALE_RANGE: f64 = 20.0;
pub(super) const DEFAULT_SIP_ORDER: usize = 3;
/// `VIZIER_TAP_QUERY`.
const VIZIER_TAP_QUERY: &str = "http://tapvizier.u-strasbg.fr/TAPVizieR/tap/sync?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY=SELECT+";

/// An online catalogue the solver chooses from: `cat_index`, its name, its code and columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Catalogue {
    index: i32,
    name: &'static str,
    code: &'static str,
    /// `(column, alias)`.
    columns: &'static [(&'static str, &'static str)],
    mag_column: &'static str,
}

const TYCHO2: Catalogue = Catalogue {
    index: 0,
    name: "TYCHO2",
    code: "%22I/259/tyc2%22",
    columns: &[("RAmdeg", "ra"), ("DEmdeg", "dec"), ("pmRA", "pmra"), ("pmDE", "pmdec"), ("VTmag", "mag"), ("BTmag", "bmag")],
    mag_column: "VTmag",
};
const NOMAD: Catalogue = Catalogue {
    index: 1,
    name: "NOMAD",
    code: "%22I/297/out%22",
    columns: &[("RAJ2000", "ra"), ("DEJ2000", "dec"), ("pmRA", "pmra"), ("pmDE", "pmdec"), ("Vmag", "mag"), ("Bmag", "bmag")],
    mag_column: "Vmag",
};
const GAIADR3: Catalogue = Catalogue {
    index: 2,
    name: "GAIA",
    code: "%22I/355/gaiadr3%22",
    columns: &[
        ("RAJ2000", "ra"),
        ("DEJ2000", "dec"),
        ("pmRA", "pmra"),
        ("pmDE", "pmdec"),
        ("Gmag", "mag"),
        ("BPmag", "bmag"),
        ("Teff", "teff"),
    ],
    mag_column: "Gmag",
};
const PPMXL: Catalogue = Catalogue {
    index: 3,
    name: "PPMXL",
    code: "%22I/317/sample%22",
    columns: &[("RAJ2000", "ra"), ("DEJ2000", "dec"), ("pmRA", "pmra"), ("pmDE", "pmdec"), ("Jmag", "mag")],
    mag_column: "Jmag",
};
const BSC: Catalogue = Catalogue {
    index: 4,
    name: "BSC",
    code: "%22V/50/catalog%22",
    columns: &[("RAJ2000", "ra"), ("DEJ2000", "dec"), ("pmRA", "pmra"), ("pmDE", "pmdec"), ("Vmag", "mag"), ("Name", "name")],
    mag_column: "Vmag",
};
const APASS: Catalogue = Catalogue {
    index: 5,
    name: "APASS",
    code: "%22II/336/apass9%22",
    columns: &[("RAJ2000", "ra"), ("DEJ2000", "dec"), ("Vmag", "mag"), ("Bmag", "bmag"), ("e_Vmag", "e_mag"), ("e_Bmag", "e_bmag")],
    mag_column: "Vmag",
};

/// `-catalog=` of `platesolve`: the catalogue it names, `None` for the automatic choice. The
/// local Gaia catalogue is not installed with AstroT, so `localgaia` reverts to the online Gaia
/// catalogue, as the reference does when it is unavailable.
pub(super) fn catalogue_named(name: &str, log: &mut Vec<String>) -> Result<Option<Catalogue>> {
    Ok(Some(match name {
        "tycho2" => TYCHO2,
        "nomad" => NOMAD,
        "gaia" => GAIADR3,
        "localgaia" => {
            log.push("Local Gaia catalog is unavailable, reverting to online Gaia catalog via Vizier".into());
            GAIADR3
        }
        "ppmxl" => PPMXL,
        "bsc" => BSC,
        "apass" => APASS,
        _ => return Err(Error::param("platesolve", format!("Invalid argument to -catalog={name}, aborting."))),
    }))
}

/// The options of the solver beyond the field (`struct astrometry_data`).
#[derive(Debug, Clone)]
pub(crate) struct SolverExtras {
    /// `-catalog=`: the catalogue, else the one of the limit magnitude.
    pub catalogue: Option<Catalogue>,
    /// The field of view is cropped to 5 degrees for the search (off with `-nocrop`).
    pub autocrop: bool,
    /// `-downscale`: the stars are searched on the image reduced by `DOWNSAMPLE_FACTOR`.
    pub downsample: bool,
    /// `-disto=`: the file the solution is saved to with its distortion.
    pub disto: Option<String>,
    /// `-localasnet`: the local astrometry.net solver, blind in position and in resolution with
    /// `-blindpos` and `-blindres`.
    pub asnet: bool,
    pub blind_pos: bool,
    pub blind_res: bool,
    /// `-radius=`: the search radius of astrometry.net, in degrees.
    pub radius: f64,
}

impl Default for SolverExtras {
    fn default() -> Self {
        Self {
            catalogue: None,
            autocrop: true,
            downsample: false,
            disto: None,
            asnet: false,
            blind_pos: false,
            blind_res: false,
            radius: 10.0,
        }
    }
}

/// `DOWNSAMPLE_FACTOR` of `-downscale`.
const DOWNSAMPLE_FACTOR: f64 = 0.25;

/// `get_fov_arcmin`: the diagonal of a frame of `rx` x `ry` pixels, in arc minutes.
fn fov_arcmin(scale: f64, rx: usize, ry: usize) -> f64 {
    scale * ((rx as u64 * rx as u64 + ry as u64 * ry as u64) as f64).sqrt() / 60.0
}

/// `process_plate_solver_input`: the field of view the search uses (cropped to 5 degrees unless
/// `-nocrop`) and the area of the frame its stars are searched in, `None` for the whole frame.
fn solve_area(scale: f64, rx: usize, ry: usize, autocrop: bool) -> (f64, Option<(usize, usize, usize, usize)>) {
    let fov = fov_arcmin(scale, rx, ry);
    let used = if autocrop { fov.min(300.0) } else { fov };
    let factor = if used < fov { used / fov } else { 1.0 };
    if factor == 1.0 {
        return (used, None);
    }
    let x = ((rx as f64 - rx as f64 * factor) / 2.0) as usize;
    let y = ((ry as f64 - ry as f64 * factor) / 2.0) as usize;
    (used, Some((x, y, (factor * rx as f64) as usize, (factor * ry as f64) as usize)))
}

/// `plate_solver`, step 1: the stars of the frame the solver matches, in the pixels of the whole
/// frame. With `-downscale` they are searched on the detection channel reduced by
/// `DOWNSAMPLE_FACTOR` (`cvResizeGaussian` with `OPENCV_AREA`) and brought back to the full
/// scale; the search area of a cropped field is cut out first.
pub(super) fn solver_stars(
    e: &Engine,
    img: &Image,
    area: Option<(usize, usize, usize, usize)>,
    downsample: bool,
    log: &mut Vec<String>,
) -> Result<Vec<PsfStar>> {
    let (rx, ry) = (img.width(), img.height());
    let layer = usize::from(img.channels() > 1);
    let (work, area, factor) = if downsample {
        log.push(format!("Down-sampling image for faster star detection by a factor {DOWNSAMPLE_FACTOR:.2}"));
        let (sw, sh) = ((DOWNSAMPLE_FACTOR * rx as f64).round() as usize, (DOWNSAMPLE_FACTOR * ry as f64).round() as usize);
        let plane = img.plane(layer).ok_or_else(|| Error::param("platesolve", "Failed to downsample image, aborting"))?;
        let mut small = astrot_cv::fops::resize_area_any(plane, rx, ry, sw.max(1), sh.max(1));
        if super::plan_ushort(img) {
            // the resize of a 16-bit image gives 16-bit values
            for v in &mut small {
                *v = (f64::from(*v) * 65535.0).round().clamp(0.0, 65535.0) as f32 / 65535.0;
            }
        }
        let mut s = img.with_data(sw.max(1), sh.max(1), 1, small)?;
        s.meta = img.meta.clone();
        let area = area.map(|(x, y, w, h)| {
            let k = |v: usize| (v as f64 * DOWNSAMPLE_FACTOR) as usize;
            (k(x), k(y), k(w), k(h))
        });
        (Some(s), area, rx as f64 / sw.max(1) as f64)
    } else {
        (None, area, 1.0)
    };
    let source = work.as_ref().unwrap_or(img);
    let layer = if work.is_some() { 0 } else { layer };
    let cut = match area {
        Some((x, y, w, h)) if w > 0 && h > 0 => {
            let (sw, cn) = (source.width(), source.channels());
            let mut data = Vec::with_capacity(w * h * cn);
            for c in 0..cn {
                let plane = source.plane(c).unwrap_or(&[]);
                for row in y..y + h {
                    data.extend_from_slice(&plane[row * sw + x..row * sw + x + w]);
                }
            }
            let mut s = source.with_data(w, h, cn, data)?;
            s.meta = source.meta.clone();
            Some((s, x, y))
        }
        _ => None,
    };
    let (target, ox, oy) = match &cut {
        Some((s, x, y)) => (s, *x as f64, *y as f64),
        None => (source, 0.0, 0.0),
    };
    let found = super::stars::detect_frame_sigma(e, target, layer, BRIGHTEST_STARS, None, None)?;
    log.extend(found.messages.iter().cloned());
    let mut stars = found.stars;
    for s in &mut stars {
        s.xpos = (s.xpos + ox) * factor;
        s.ypos = (s.ypos + oy) * factor;
    }
    Ok(stars)
}

/// Build the local solver request, applying the blind-position and blind-resolution options.
fn asnet_request<'a>(
    img: &Image,
    stem: &'a std::path::Path,
    scale: f64,
    centre: Option<(f64, f64)>,
    order: usize,
    extras: &SolverExtras,
) -> super::asnet::AsnetRequest<'a> {
    super::asnet::AsnetRequest {
        rx: img.width(),
        ry: img.height(),
        scale: if extras.blind_res { 0.0 } else { scale },
        centre: if extras.blind_pos { None } else { centre },
        radius: extras.radius,
        order,
        stem,
    }
}

/// The solution of an image by the local astrometry.net solver, as the cards and the centre the
/// other solver gives.
pub(super) fn asnet_outcome(
    e: &Engine,
    stars: &[PsfStar],
    req: &super::asnet::AsnetRequest<'_>,
    log: &mut Vec<String>,
) -> Result<Option<SolveOutcome>> {
    let Some(cards) = super::asnet::solve(e, stars, req, log)? else { return Ok(None) };
    let get = |k: &str| cards.iter().find(|c| c.key == k).and_then(|c| c.value.as_f64());
    let (Some(ra), Some(dec)) = (get("CRVAL1"), get("CRVAL2")) else { return Ok(None) };
    Ok(Some((cards.into_iter().map(|c| (c.key, c.value, c.comment)).collect(), ra, dec)))
}

/// The catalogue of a limit magnitude (`process_plate_solver_input`).
fn catalogue_for(limit: f64, fov_arcmin: f64) -> Catalogue {
    if limit <= 6.5 {
        BSC
    } else if limit <= 12.5 {
        TYCHO2
    } else if limit <= 17.0 || fov_arcmin > 180.0 {
        NOMAD
    } else {
        GAIADR3
    }
}

/// One star of a catalogue.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CatStar {
    ra: f64,
    dec: f64,
    mag: f64,
}

/// The cone of the catalogue a frame needs.
#[derive(Debug, Clone, PartialEq)]
struct Cone {
    catalogue: Catalogue,
    ra: f64,
    dec: f64,
    /// Radius in arc minutes.
    radius: f64,
    limit: f64,
}

impl Cone {
    /// `parse_remote_catalogue_filename`.
    fn file_name(&self) -> String {
        format!("cat_{:02}_{:.4}_{:.4}_{:.2}_{:.1}.csv", self.catalogue.index, self.ra, self.dec, self.radius, self.limit)
    }

    /// `catalog_conesearch_get_url`.
    fn url(&self) -> String {
        let columns: Vec<String> = crate::parx::map_collect(self.catalogue.columns, |(c, a)| format!("{c}+as+{a}"));
        format!(
            "{VIZIER_TAP_QUERY}{}+FROM+{}+WHERE+CONTAINS(POINT('ICRS',{},{}),CIRCLE('ICRS',{:08.4},{},{:3.2}))=1+AND+({}<={:3.1})",
            columns.join(","),
            self.catalogue.code,
            self.catalogue.columns[0].0,
            self.catalogue.columns[1].0,
            self.ra,
            // `%+08.4f`, its sign escaped: a bare `+` in a query string reads as a space
            format!("{:+08.4}", self.dec).replace('+', "%2B"),
            self.radius / 60.0,
            self.catalogue.mag_column,
            self.limit
        )
    }
}

pub(super) fn cache_folder() -> Option<PathBuf> {
    astrot_core::dirs::cache_home().map(|d| d.join("astrot").join("download_cache"))
}

/// The columns named in the first line of the file (`catalog_load_from_file`).
fn parse_catalogue(text: &str) -> Vec<CatStar> {
    let mut lines = text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty());
    let Some(header) = lines.next() else { return Vec::new() };
    let names: Vec<String> = header.split(',').map(|n| n.trim().trim_matches('"').to_ascii_lowercase()).collect();
    let col = |n: &str| names.iter().position(|c| c == n);
    let (Some(cr), Some(cd), Some(cm)) = (col("ra"), col("dec"), col("mag")) else { return Vec::new() };
    let mut stars = Vec::new();
    for line in lines {
        let f: Vec<&str> = line.split(',').collect();
        let get = |i: usize| f.get(i).and_then(|v| v.trim().parse::<f64>().ok());
        if let (Some(ra), Some(dec)) = (get(cr), get(cd)) {
            // `cat_item` keeps the magnitude in single precision too.
            stars.push(CatStar { ra, dec, mag: f64::from(get(cm).unwrap_or(0.0) as f32) });
        }
    }
    stars
}

/// Where the stars of a cone came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Reference,
    Mirror(&'static str),
    /// The stars of Gaia solve the field as well, and come from other servers.
    Gaia,
}

/// How long a server has before the next one is asked together with it, and how long it has in all.
const TOGETHER_AFTER: std::time::Duration = std::time::Duration::from_secs(4);
const ANSWER_WITHIN: std::time::Duration = std::time::Duration::from_secs(60);

/// The table of the cone from the server of the reference, from a mirror of `VizieR`, which
/// carries the same tables, or from Gaia: they are asked together, a few seconds apart, and the
/// first answer is taken.
fn download_cone(cone: &Cone, log: &mut Vec<String>) -> std::result::Result<(String, Origin), String> {
    astrot_core::live::flush(log);
    let mut sources = Vec::new();
    // A server that failed a few minutes ago is left aside.
    if astrot_net::primary_unreachable() {
        log.push("URL retrieval failed. the server did not answer a few minutes ago".to_string());
        log.push("Trying the mirrors of VizieR".to_string());
        astrot_core::live::flush(log);
    } else {
        let url = cone.url();
        sources.push(astrot_net::Source::new(&url.clone(), move || {
            let answer = astrot_net::fetch(&url, ANSWER_WITHIN);
            astrot_net::primary_answered(answer.is_ok());
            answer.map(|body| (body, Origin::Reference))
        }));
    }
    let mirror_cone = astrot_net::MirrorCone {
        source: cone.catalogue.code.trim_start_matches("%22").trim_end_matches("%22"),
        columns: cone.catalogue.columns,
        mag_column: cone.catalogue.mag_column,
        limit: Some(cone.limit),
        ra: cone.ra,
        dec: cone.dec,
        radius_arcmin: cone.radius,
    };
    sources.push(astrot_net::Source::new("VizieR", move || {
        astrot_net::fetch_from_mirrors(&mirror_cone, ANSWER_WITHIN).map(|(body, mirror)| (body, Origin::Mirror(mirror)))
    }));
    let (ra, dec, radius, limit) = (cone.ra, cone.dec, cone.radius / 60.0, cone.limit);
    sources
        .push(astrot_net::Source::new("Gaia DR3", move || astrot_net::gaia_stars(ra, dec, radius, limit).map(|body| (body, Origin::Gaia))));
    astrot_net::first_answer(sources, TOGETHER_AFTER).inspect_err(|err| {
        log.push(format!(
            "Error: unable to retrieve the remote catalog from the server at {}. This is not a bug: it means the server is not available.",
            cone.url()
        ));
        log.push(err.clone());
        astrot_core::live::flush(log);
    })
}

/// `download_catalog`, `catalog_conesearch` and `sort_cat_items_by_mag`: the stars of the cone,
/// the brightest first, and the lines of the log. The file is downloaded only once.
fn cone_stars(online: bool, cone: &Cone, log: &mut Vec<String>) -> Option<Vec<CatStar>> {
    let dir = cache_folder();
    let path = dir.as_ref().map(|d| d.join(cone.file_name()));
    // The stars of Gaia have a file of their own, so the catalogue asked is looked for again when
    // its server is back.
    let spare = dir.as_ref().map(|d| d.join(format!("gaia_{}", cone.file_name())));
    // an answer without stars, as a server in trouble gives, is asked for again
    let read =
        |p: &Option<PathBuf>| p.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).filter(|text| !parse_catalogue(text).is_empty());
    let mut from = cone.catalogue.name;
    let text = if let Some(text) = read(&path) {
        log.push(format!("Using already downloaded catalog {}", cone.catalogue.name));
        text
    } else if let Some(text) = read(&spare).filter(|_| !online || astrot_net::primary_unreachable()) {
        from = GAIADR3.name;
        log.push("Using already downloaded catalog GAIA".to_string());
        text
    } else {
        if !online {
            log.push("Offline: cannot download catalog".to_string());
            return None;
        }
        log.push("Contacting server".to_string());
        astrot_core::live::flush(log);
        let answer = match download_cone(cone, log) {
            Ok(answer) => answer,
            // Every server is asked again after a pause when none of them answers.
            Err(_) => astrot_net::patiently(|| download_cone(cone, log)).ok()?,
        };
        let (body, file) = match answer {
            (body, Origin::Gaia) => {
                from = GAIADR3.name;
                (body, &spare)
            }
            (body, source) => {
                if let Origin::Mirror(mirror) = source {
                    log.push(format!("Catalog {} downloaded from {mirror}", cone.catalogue.name));
                }
                (body, &path)
            }
        };
        if let (Some(d), Some(p)) = (&dir, file)
            && !parse_catalogue(&body).is_empty()
        {
            let _ = std::fs::create_dir_all(d);
            let _ = astrot_core::atomic::save(p, &body);
        }
        body
    };
    let mut stars = parse_catalogue(&text);
    if stars.is_empty() {
        return None;
    }
    astrot_core::qsort::qsort(&mut stars, |a, b| crate::parx::cmp_nan_last(a.mag, b.mag));
    log.push(format!("Fetched {} stars from {} catalog", stars.len(), from));
    Some(stars)
}

/// How far the centre of a frame may be from that of its group, as a share of its radius.
const GROUP_REACH: f64 = 1.0;

/// The cones that hold those of the frames, for the frames that look at about the same field: the
/// catalogue is then asked once for all of them, and not once for each. A cone no other frame
/// shares is left out.
fn group_cones(cones: &[Cone]) -> Vec<Cone> {
    let mut groups: Vec<(Cone, usize, usize)> = Vec::new();
    for (i, c) in cones.iter().enumerate() {
        let near = |first: &Cone| {
            first.catalogue == c.catalogue
                && (first.radius - c.radius).abs() <= 0.01 * first.radius
                && separation((first.ra, first.dec), (c.ra, c.dec)) * 60.0 <= GROUP_REACH * first.radius
        };
        match groups.iter_mut().find(|g| near(&cones[g.1])) {
            Some((g, _, n)) => {
                let reach = separation((g.ra, g.dec), (c.ra, c.dec)) * 60.0 + c.radius;
                // A little wider than needed: the numbers of the query are rounded.
                g.radius = g.radius.max(reach + 1.0);
                g.limit = g.limit.max(c.limit + 0.1);
                *n += 1;
            }
            None => groups.push((c.clone(), i, 1)),
        }
    }
    groups.into_iter().filter(|g| g.2 > 1).map(|g| g.0).collect()
}

/// The stars of `cone` among those of a wider one that holds it, in the same order.
fn stars_within(cone: &Cone, wide: &Cone, stars: &[CatStar]) -> Option<Vec<CatStar>> {
    let away = separation((cone.ra, cone.dec), (wide.ra, wide.dec)) * 60.0;
    if wide.catalogue != cone.catalogue || away + cone.radius > wide.radius || cone.limit > wide.limit {
        return None;
    }
    let inside = |s: &&CatStar| s.mag <= cone.limit && separation((s.ra, s.dec), (cone.ra, cone.dec)) * 60.0 <= cone.radius;
    Some(stars.iter().filter(inside).copied().collect())
}

/// `compute_mag_limit_from_position_and_fov`.
pub(super) fn limit_magnitude(ra: f64, dec: f64, fov_degrees: f64, nstars: usize) -> f64 {
    let l0 = 122.9320 * DEGTORAD;
    let a0 = 192.8595 * DEGTORAD;
    let d0 = 27.1284 * DEGTORAD;
    let (ra, dec) = (ra * DEGTORAD, dec * DEGTORAD);
    let mut ml = (l0 - (dec.cos() * (ra - a0).sin()).atan2(dec.sin() * d0.cos() - dec.cos() * d0.sin() * (ra - a0).cos())) * RADTODEG;
    let mb = (dec.sin() * d0.sin() + dec.cos() * d0.cos() * (ra - a0).cos()).asin() * RADTODEG;
    if ml > 180.0 {
        ml -= 360.0;
    }
    let s = 2.0 * (1.0 - (0.5 * fov_degrees * DEGTORAD).cos()) * 180.0 * 180.0 / std::f64::consts::PI;
    let m0 = 11.68 + 2.66 * (mb.abs() * DEGTORAD).sin();
    let near = if ml.abs() < 90.0 { 1.0 } else { 0.0 };
    let a = 2.36 + (ml.abs() - 90.0) * 0.0073 * near;
    let b = 0.88 - (ml.abs() - 90.0) * 0.0065 * near;
    let slope = a + b * (mb.abs() * DEGTORAD).sin();
    let limit = m0 + slope * (f64::from(((nstars as f32) as f64 / s) as f32).log10() as f32 as f64 - 2.0);
    limit.max(7.0)
}

/// `catalog_project_gnomonic` and `convert_cat_to_psf_stars`: arc seconds on the tangent
/// plane of `(ra0, dec0)`.
fn project(stars: &[CatStar], ra0: f64, dec0: f64) -> Vec<PsfStar> {
    let d0 = dec0 * DEGTORAD;
    let (sindec0, cosdec0) = (d0.sin(), d0.cos());
    stars
        .iter()
        .map(|s| {
            let dec = s.dec * DEGTORAD;
            let delta_ra = (s.ra - ra0) * DEGTORAD;
            let xx = dec.cos() * delta_ra.sin();
            let yy = sindec0 * dec.sin() + cosdec0 * dec.cos() * delta_ra.cos();
            let xi = xx / yy;
            let xx = cosdec0 * dec.sin() - sindec0 * dec.cos() * delta_ra.cos();
            let eta = xx / yy;
            // `cat_item` keeps the image coordinates in single precision.
            star_at(f64::from((xi * RAD_TO_ASEC) as f32), f64::from((eta * RAD_TO_ASEC) as f32), s.mag)
        })
        .collect()
}

fn star_at(x: f64, y: f64, mag: f64) -> PsfStar {
    PsfStar {
        profile: astrot_register::psf::Profile::Gaussian,
        b: 0.0,
        a: 0.0,
        x0: x,
        y0: y,
        beta: 0.0,
        sx: 0.0,
        sy: 0.0,
        fwhmx: 0.0,
        fwhmy: 0.0,
        angle: 0.0,
        mag,
        rmse: 0.0,
        xpos: x,
        ypos: y,
        layer: 0,
        sat: 0.0,
        r: 0,
        has_saturated: false,
        fwhmx_arcsec: 0.0,
        fwhmy_arcsec: 0.0,
        ra: 0.0,
        dec: 0.0,
    }
}

/// `apply_match` at the centre of the frame: the sky position of the constant terms.
fn apply_match_centre(ra: f64, dec: f64, t: &Trans) -> (f64, f64) {
    let r_dec = dec * DEGTORAD;
    let delta_ra = (t.x[0] / 3600.0) * DEGTORAD;
    let delta_dec = (t.y[0] / 3600.0) * DEGTORAD;
    let z = r_dec.cos() - delta_dec * r_dec.sin();
    let zz = delta_ra.atan2(z) * RADTODEG;
    let mut alpha = zz + ra;
    let mut delta =
        ((r_dec.sin() + delta_dec * r_dec.cos()) / (1.0 + delta_ra * delta_ra + delta_dec * delta_dec).sqrt()).asin() * RADTODEG;
    if alpha < 0.0 {
        alpha += 360.0;
    }
    if alpha >= 360.0 {
        alpha -= 360.0;
    }
    if delta == 90.0 {
        delta -= 1.0e-8;
    }
    (alpha, delta)
}

fn centre_offset(t: &Trans) -> f64 {
    (t.x[0] * t.x[0] + t.y[0] * t.y[0]).sqrt()
}

/// `match_catalog`: the transformation of the frame and the sky position of its centre.
fn match_catalog(stars: &[PsfStar], cat: &[CatStar], centre: (f64, f64), scale: f64, order: usize) -> Option<(Trans, f64, f64)> {
    let a = 1.0 + (PERCENT_SCALE_RANGE / 100.0);
    let b = 1.0 - (PERCENT_SCALE_RANGE / 100.0);
    let scale_min = 1.0 / (scale * a);
    let scale_max = 1.0 / (scale * b);
    let (mut ra0, mut dec0) = centre;
    let mut cstars = project(cat, ra0, dec0);
    let mut found = catalog_star_match(stars, &cstars, CATALOG_NBRIGHT, scale_min, scale_max)?;
    let t = &found.trans;
    // check_affine_TRANS_sanity and check_affine_TRANS_scale
    let (var1, var2) = (t.x[1].abs() - t.y[2].abs(), t.y[1].abs() - t.x[2].abs());
    if var1.abs() >= TRANS_SANITY_CHECK || var2.abs() >= TRANS_SANITY_CHECK {
        return None;
    }
    let resolution = (t.x[1].abs() * t.x[1].abs() + t.y[1].abs() * t.y[1].abs()).sqrt();
    if !(resolution <= 1.0 / scale_min && resolution >= 1.0 / scale_max) {
        return None;
    }
    let mut conv = centre_offset(&found.trans);
    let mut trial = 0;
    while conv > CONV_TOLERANCE && trial < MAX_TRIALS {
        (ra0, dec0) = apply_match_centre(ra0, dec0, &found.trans);
        cstars = project(cat, ra0, dec0);
        if !found.recalc_with(&cstars) {
            return None;
        }
        conv = centre_offset(&found.trans);
        trial += 1;
    }
    let mut trans = found.trans;
    if order > 1 {
        // Updating the solution to the higher order; it stays linear when that fails.
        let (mut ra1, mut dec1) = (ra0, dec0);
        let mut newtrans = trans;
        newtrans.order = order;
        let mut ok = re_star_match(stars, &cstars, &mut newtrans);
        if ok {
            conv = centre_offset(&newtrans);
            trial = 0;
            while conv > CONV_TOLERANCE && trial < MAX_TRIALS && ok {
                (ra1, dec1) = apply_match_centre(ra1, dec1, &newtrans);
                cstars = project(cat, ra1, dec1);
                newtrans.x[0] = 0.0;
                newtrans.y[0] = 0.0;
                ok = re_star_match(stars, &cstars, &mut newtrans);
                conv = centre_offset(&newtrans);
                trial += 1;
            }
        }
        if ok {
            trans = newtrans;
            ra0 = ra1;
            dec0 = dec1;
        }
    }
    Some((trans, ra0, dec0))
}

/// A number as the header keeps it: `%.15G`.
fn stored(v: f64) -> f64 {
    format!("{v:.14e}").parse().unwrap_or(v)
}

/// The solution of a frame, in the cards `save_wcs_keywords` writes.
fn solution_cards(t: &Trans, ra: f64, dec: f64, rx: usize, ry: usize) -> Vec<(String, CardValue, String)> {
    let mut trans = *t;
    let cd = [t.x[1] * ASEC_TO_DEG, t.x[2] * ASEC_TO_DEG, t.y[1] * ASEC_TO_DEG, t.y[2] * ASEC_TO_DEG];
    let (cdelt, pc) = decompose_cd(&cd);
    let crpix = [rx as f64 * 0.5 + 0.5, ry as f64 * 0.5 + 0.5];
    let sip = trans.order > 1;
    let mut cards: Vec<(String, CardValue, String)> = Vec::new();
    let mut real = |k: &str, v: f64, c: &str| cards.push((k.to_string(), CardValue::Real(stored(v)), c.to_string()));
    real("EQUINOX", 2000.0, "Equatorial equinox");
    real("CRPIX1", crpix[0], "Axis1 reference pixel");
    real("CRPIX2", crpix[1], "Axis2 reference pixel");
    real("CRVAL1", ra, "[deg]  Axis1 reference value");
    real("CRVAL2", dec, "[deg]  Axis2 reference value");
    real("LONPOLE", 180.0, "Native longitude of celestial pole");
    real("CDELT1", cdelt[0], "[deg]  X pixel size");
    real("CDELT2", cdelt[1], "[deg]  Y pixel size");
    real("PC1_1", pc[0], "Linear transformation matrix (1, 1)");
    real("PC1_2", pc[1], "Linear transformation matrix (1, 2)");
    real("PC2_1", pc[2], "Linear transformation matrix (2, 1)");
    real("PC2_2", pc[3], "Linear transformation matrix (2, 2)");
    let suffix = if sip { "-SIP" } else { "" };
    let comment = if sip { "TAN (gnomic) projection + SIP distortions" } else { "TAN (gnomic) projection" };
    let mut head = vec![
        ("CTYPE1".to_string(), CardValue::Str(format!("RA---TAN{suffix}")), comment.to_string()),
        ("CTYPE2".to_string(), CardValue::Str(format!("DEC--TAN{suffix}")), comment.to_string()),
        ("CUNIT1".to_string(), CardValue::Str("deg".into()), "Unit of coordinates".to_string()),
        ("CUNIT2".to_string(), CardValue::Str("deg".into()), "Unit of coordinates".to_string()),
    ];
    head.append(&mut cards);
    let mut cards = head;
    if !sip {
        return cards;
    }
    // add_disto_to_wcslib
    trans.x[0] = 0.0;
    trans.y[0] = 0.0;
    let det = trans.x[1] * trans.y[2] - trans.y[1] * trans.x[2];
    let invdet = 1.0 / det;
    let cd_inv = [[invdet * trans.y[2], -invdet * trans.x[2]], [-invdet * trans.y[1], invdet * trans.x[1]]];
    let Some(rev) = inverse_on_grid(&trans, cd_inv, rx, ry) else {
        // SOLVE_LINONLY
        for (_, v, c) in cards.iter_mut().take(2) {
            if let CardValue::Str(s) = v {
                *s = s.trim_end_matches("-SIP").to_string();
            }
            *c = "TAN (gnomic) projection".to_string();
        }
        return cards;
    };
    let order = trans.order;
    let term = |p: usize, q: usize| -> usize {
        let degree = p + q;
        degree * (degree + 1) / 2 + q
    };
    let mv = |v0: f64, v1: f64| -> (f64, f64) {
        let mut r0 = 0.0;
        r0 += cd_inv[0][0] * v0;
        r0 += cd_inv[0][1] * v1;
        let mut r1 = 0.0;
        r1 += cd_inv[1][0] * v0;
        r1 += cd_inv[1][1] * v1;
        (r0, r1)
    };
    let (mut a, mut b, mut ap, mut bp) = ([0.0f64; 21], [0.0f64; 21], [0.0f64; 21], [0.0f64; 21]);
    for k in 3..(order + 1) * (order + 2) / 2 {
        (a[k], b[k]) = mv(trans.x[k], trans.y[k]);
    }
    ap[..(order + 1) * (order + 2) / 2].copy_from_slice(&rev.x[..(order + 1) * (order + 2) / 2]);
    bp[..(order + 1) * (order + 2) / 2].copy_from_slice(&rev.y[..(order + 1) * (order + 2) / 2]);
    ap[1] = rev.x[1] - 1.0;
    bp[2] = rev.y[2] - 1.0;
    for (name, values, what) in [
        ("A", &a, "SIP polynomial degree, axis 1, pixel-to-sky"),
        ("B", &b, "SIP polynomial degree, axis 2, pixel-to-sky"),
        ("AP", &ap, "SIP polynomial degree, axis 1, sky-to-pixel"),
        ("BP", &bp, "SIP polynomial degree, axis 2, sky-to-pixel"),
    ] {
        cards.push((format!("{name}_ORDER"), CardValue::Int(order as i64), what.to_string()));
        for degree in 0..=order {
            for p in (0..=degree).rev() {
                let q = degree - p;
                cards.push((format!("{name}_{p}_{q}"), CardValue::Real(stored(values[term(p, q)])), String::new()));
            }
        }
    }
    cards
}

/// `world_cs_alpha_format` and `world_cs_delta_format` of the header strings.
fn hms_dms(ra: f64, dec: f64) -> (String, String) {
    let hours = (ra % 360.0 + 360.0) % 360.0 / 15.0;
    let h = hours.floor();
    let rest = (hours - h) * 60.0;
    let m = rest.floor();
    let s = (rest - m) * 60.0;
    let sign = if dec < 0.0 { '-' } else { '+' };
    let d = dec.abs();
    let dd = d.floor();
    let rest = (d - dd) * 60.0;
    let dm = rest.floor();
    let ds = (rest - dm) * 60.0;
    (format!("{h:02.0} {m:02.0} {s:06.3}"), format!("{sign}{dd:02.0} {dm:02.0} {ds:06.3}"))
}

fn put(cards: &mut Vec<Card>, key: &str, value: CardValue, comment: &str) {
    if let Some(c) = cards.iter_mut().find(|c| c.key == key) {
        c.value = value;
        c.comment = comment.to_string();
    } else {
        cards.push(Card::new(key, value, comment));
    }
}

/// `get_eqs_from_header`.
fn centre_from_header(meta: &astrot_core::Metadata) -> Option<(f64, f64)> {
    // OBJCTRA and OBJCTDEC are read as sexagesimal, else as decimal degrees (as the reference,
    // `parse_deg_string`)
    let hms = |v: &str| -> Option<f64> {
        let f: Vec<f64> = v.split([' ', ':']).filter_map(|p| p.parse().ok()).collect();
        if f.len() == 3 {
            return Some((f[0] + f[1] / 60.0 + f[2] / 3600.0) * 15.0);
        }
        v.trim().parse::<f64>().ok()
    };
    let dms = |v: &str| -> Option<f64> {
        let f: Vec<f64> = v.split([' ', ':']).filter_map(|p| p.parse().ok()).collect();
        if f.len() != 3 {
            return v.trim().parse::<f64>().ok();
        }
        let d = f[0].abs() + f[1] / 60.0 + f[2] / 3600.0;
        Some(if v.trim_start().starts_with('-') { -d } else { d })
    };
    if let (Some(ra), Some(dec)) = (meta.get_str("OBJCTRA"), meta.get_str("OBJCTDEC"))
        && let (Some(a), Some(d)) = (hms(ra.trim()), dms(dec.trim()))
    {
        return Some((a, d));
    }
    if let Some(w) = TanWcs::from_meta(meta)
        && (w.crval[0] != 0.0 || w.crval[1] != 0.0)
    {
        return Some((w.crval[0], w.crval[1]));
    }
    if let (Some(ra), Some(dec)) = (meta.get_f64("RA"), meta.get_f64("DEC")) {
        return Some((ra, dec));
    }
    None
}

/// The solution of one image by the engine's plate solver, the path `platesolve` takes: the limit
/// magnitude of the field (`compute_mag_limit_from_position_and_fov`), the catalogue that limit
/// and field call for, the cone downloaded once and kept in the cache (with the mirrors when the
/// server does not answer), the brightest stars of the frame matched on its gnomonic projection.
/// Returns the header cards of the solution with its centre, or `None` when the frame did not solve.
/// `process_plate_solver_input`: the diagonal of the frame, in arc minutes.
fn field_arcmin(img: &Image, scale: f64) -> f64 {
    let (rx, ry) = (img.width(), img.height());
    let radius = scale * ((rx as u64 * rx as u64 + ry as u64 * ry as u64) as f64).sqrt();
    (radius / 60.0).min(300.0)
}

/// The limit magnitude the solver chooses for the frame (`compute_mag_limit_from_position_and_fov`).
pub(super) fn automatic_limit(img: &Image, centre: (f64, f64), scale: f64) -> f64 {
    limit_magnitude(centre.0, centre.1, field_arcmin(img, scale) / 60.0, BRIGHTEST_STARS)
}

/// What a solve of one frame gives: the WCS cards it writes, then the two numbers of its report.
pub(super) type SolveOutcome = (Vec<(String, CardValue, String)>, f64, f64);

/// The search parameters of the single-image plate solver.
#[derive(Debug, Clone, Copy)]
pub(super) struct SingleSolve<'a> {
    pub centre: (f64, f64),
    pub scale: f64,
    pub limitmag: Option<f64>,
    pub order: usize,
    pub extras: &'a SolverExtras,
    pub stem: &'a std::path::Path,
    /// How far from the centre the field is searched when it is not there, in degrees.
    pub search: f64,
}

pub(super) fn solve_single(e: &Engine, img: &Image, request: &SingleSolve<'_>, log: &mut Vec<String>) -> Result<Option<SolveOutcome>> {
    let SingleSolve { centre, scale, limitmag, order, extras, stem, search } = *request;
    let (rx, ry) = (img.width(), img.height());
    let (fov, area) = solve_area(scale, rx, ry, extras.autocrop && !extras.asnet);
    let mut stars = solver_stars(e, img, area, extras.downsample, log)?;
    if stars.len() < AT_MATCH_STARTN_LINEAR {
        log.push(format!("Not enough stars found in the image ({})", stars.len()));
        return Ok(None);
    }
    log.push(format!("Using {} detected stars from image.", stars.len()));
    if extras.asnet {
        log.push(format!("Plate solving image with astrometry.net for a field of view of {:.2} degrees", fov / 60.0));
        let req = asnet_request(img, stem, scale, Some(centre), order, extras);
        return asnet_outcome(e, &stars, &req, log);
    }
    let limit = limitmag.unwrap_or_else(|| limit_magnitude(centre.0, centre.1, fov / 60.0, BRIGHTEST_STARS));
    let catalogue = extras.catalogue.unwrap_or_else(|| catalogue_for(limit, fov));
    let cone = Cone { catalogue, ra: centre.0, dec: centre.1, radius: fov * 0.5, limit };
    log.push(format!(
        "Plate solving image from online {} for a field of view of {:.2} degrees, using a limit magnitude of {limit:.2}",
        cone.catalogue.name,
        fov / 60.0
    ));
    let Some(cat) = cone_stars(e.online, &cone, log) else {
        return Err(Error::param("platesolve", format!("the catalog {} could not be downloaded", cone.catalogue.name)));
    };
    log.push(format!("{} catalog stars around the center", cat.len()));
    // plate_solver: the stars around the centre of the frame, y upwards
    let (x0, y0) = (rx as f64 * 0.5, ry as f64 * 0.5);
    for s in &mut stars {
        s.xpos -= x0;
        s.ypos = y0 - s.ypos;
    }
    let mut found = match_catalog(&stars, &cat, (cone.ra, cone.dec), scale, order);
    if found.is_none() && search > 0.0 {
        found = search_around(e.online, &stars, &cone, search, (scale, order), log);
    }
    Ok(found.map(|(trans, ra, dec)| (solution_cards(&trans, ra, dec, rx, ry), ra, dec)))
}

/// How many stars of a field the search around the centre uses.
const SEARCH_STARS: usize = 400;

/// The distance between two positions, in degrees.
pub(super) fn separation(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (d1, d2) = (a.1 * DEGTORAD, b.1 * DEGTORAD);
    let half = |v: f64| (v * 0.5).sin().powi(2);
    2.0 * (half(d1 - d2) + d1.cos() * d2.cos() * half((a.0 - b.0) * DEGTORAD)).clamp(0.0, 1.0).sqrt().asin() * RADTODEG
}

/// The centres to try around `centre`, up to `radius` degrees from it and `step` apart, the
/// nearest first and without the centre itself.
fn centres_around(centre: (f64, f64), radius: f64, step: f64) -> Vec<(f64, f64)> {
    let n = (radius / step).ceil() as i32;
    let mut out = Vec::new();
    for j in -n..=n {
        for i in -n..=n {
            let dec = centre.1 + f64::from(j) * step;
            if (i, j) == (0, 0) || dec.abs() >= 90.0 {
                continue;
            }
            let ra = (centre.0 + f64::from(i) * step / (dec * DEGTORAD).cos().max(0.01)).rem_euclid(360.0);
            let d = separation(centre, (ra, dec));
            if d <= radius + step * 0.5 {
                out.push((d, (ra, dec)));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, c)| c).collect()
}

/// The field looked for around the given centre, as a mount can write a pointing that is a few
/// degrees off: the bright stars of the whole region are downloaded once, then the frame is
/// matched on one overlapping field after the other, the nearest first. The field that answers is
/// solved again on all the stars around its true centre.
fn search_around(
    online: bool,
    stars: &[PsfStar],
    cone: &Cone,
    search: f64,
    (scale, order): (f64, usize),
    log: &mut Vec<String>,
) -> Option<(Trans, f64, f64)> {
    let field = cone.radius / 60.0;
    // Past ten fields the region holds more stars than a server gives in one answer.
    let search = search.min(field * 10.0);
    log.push(format!("No match at the given center: searching up to {search:.1} degrees around it"));
    astrot_core::live::flush(log);
    let limit = limit_magnitude(cone.ra, cone.dec, 2.0 * field, SEARCH_STARS).min(cone.limit);
    let bright = Cone { catalogue: catalogue_for(limit, 120.0 * field), radius: (search + field) * 60.0, limit, ..cone.clone() };
    let region = cone_stars(online, &bright, log)?;
    let near = |centre: (f64, f64), radius: f64| -> Vec<CatStar> {
        region.iter().filter(|s| (s.dec - centre.1).abs() <= radius && separation(centre, (s.ra, s.dec)) <= radius).copied().collect()
    };
    let centres = centres_around((cone.ra, cone.dec), search, field * 0.6);
    for batch in centres.chunks(16) {
        let tried = crate::parx::tasks(batch, |&centre| {
            let cat = near(centre, field);
            if cat.len() < AT_MATCH_STARTN_LINEAR { None } else { match_catalog(stars, &cat, centre, scale, 1) }
        });
        if let Some((trans, ra, dec)) = tried.into_iter().flatten().next() {
            log.push(format!("Field found {:.2} degrees from the given center", separation((cone.ra, cone.dec), (ra, dec))));
            let whole = cone_stars(online, &Cone { ra, dec, ..cone.clone() }, log);
            return whole.and_then(|cat| match_catalog(stars, &cat, (ra, dec), scale, order)).or(Some((trans, ra, dec)));
        }
    }
    None
}

/// What `seqplatesolve` was asked.
#[derive(Debug, Clone)]
pub(super) struct SolveOptions {
    pub target: Option<(f64, f64)>,
    pub force: bool,
    pub noreg: bool,
    pub nocache: bool,
    pub focal: Option<f64>,
    pub pixelsize: Option<f64>,
    pub limitmag: Option<f64>,
    pub order: usize,
    pub extras: SolverExtras,
}

/// What a frame leaves.
struct SolvedFrame {
    index: usize,
    reg: Option<RegParam>,
    wcs: Option<TanWcs>,
    solved: bool,
    skipped: bool,
    stats: Option<astrot_seq::SeqStats>,
}

/// `start_sequence_astrometry` on a sequence of FITS files.
pub(super) fn solve_sequence(e: &mut Engine, mut seq: Sequence, o: &SolveOptions) -> Result<(Vec<String>, serde_json::Value)> {
    let mut messages: Vec<String> = Vec::new();
    let reference = if seq.reference_image >= 0 { seq.reference_image as usize } else { seq.find_refimage() };
    let ref_path = seq
        .image_path(reference)
        .ok_or_else(|| Error::param("seqplatesolve", format!("image {} of sequence {} not found", reference + 1, seq.name)))?;
    let (ref_meta, _, _) = astrot_fits::read_metadata(&ref_path)?;
    let pixel_of = |m: &astrot_core::Metadata| m.get_f64("XPIXSZ").unwrap_or(0.0).max(m.get_f64("YPIXSZ").unwrap_or(0.0));
    let forced_centre = o.target;
    let centre = match forced_centre.or_else(|| centre_from_header(&ref_meta)) {
        Some(c) => {
            if forced_centre.is_none() {
                messages.push(format!("Using target coordinate from image header: {:.6}, {:.6}", c.0, c.1));
            }
            c
        }
        None => {
            return Err(Error::param(
                "seqplatesolve",
                "Cannot plate solve, no target coordinates passed and image header doesn't contain any either",
            ));
        }
    };
    let ref_pixel = match o.pixelsize {
        Some(p) => {
            messages.push(format!("Using provided pixel size: {p:.2}"));
            p
        }
        None => {
            let p = pixel_of(&ref_meta);
            if p <= 0.0 {
                return Err(Error::param("seqplatesolve", "Pixel size not found in image or in settings, cannot proceed"));
            }
            messages.push(format!("Using pixel size from image: {p:.2}"));
            p
        }
    };
    let ref_focal = match o.focal {
        Some(f) => {
            messages.push(format!("Using provided focal length: {f:.2}"));
            f
        }
        None => {
            let f = ref_meta.get_f64("FOCALLEN").unwrap_or(0.0);
            if f <= 0.0 {
                return Err(Error::param("seqplatesolve", "Focal length not found in image or in settings, cannot proceed"));
            }
            messages.push(format!("Using focal length from image: {f:.2}"));
            f
        }
    };
    // process_plate_solver_input of one frame.
    let cone_of = |centre: (f64, f64), pixel: f64, focal: f64, rx: usize, ry: usize| -> (Cone, f64) {
        let scale = RADCONV / focal * pixel;
        let (fov, _) = solve_area(scale, rx, ry, o.extras.autocrop);
        let limit = o.limitmag.unwrap_or_else(|| limit_magnitude(centre.0, centre.1, fov / 60.0, BRIGHTEST_STARS));
        let catalogue = o.extras.catalogue.unwrap_or_else(|| catalogue_for(limit, fov));
        (Cone { catalogue, ra: centre.0, dec: centre.1, radius: fov * 0.5, limit }, scale)
    };
    let layers = seq.nb_layers.max(1) as usize;
    let layer = if layers == 1 { 0 } else { 1 };
    let (rx0, ry0) = (seq.rx, seq.ry);
    let (ref_cone, _) = cone_of(centre, ref_pixel, ref_focal, rx0, ry0);
    let indices: Vec<usize> = (0..seq.imgparam.len()).filter(|&i| seq.imgparam[i].incl).collect();
    let workers = astrot_seq::parallel::parallel_images(2 * astrot_seq::parallel::image_mb(rx0, ry0, layers, 4), indices.len());
    messages.push(format!("plate solving: with the current memory and thread limits, up to {workers} thread(s) can be used"));
    let t_start = std::time::Instant::now();
    let online = e.online;
    // Without -nocache the catalogue of the reference serves every frame; astrometry.net needs none.
    let nocache = o.nocache || o.extras.asnet;
    let shared_catalogue: Option<Vec<CatStar>> = if nocache { None } else { cone_stars(online, &ref_cone, &mut messages) };
    if !nocache && shared_catalogue.is_none() {
        return Err(Error::param("seqplatesolve", messages.join("\n")));
    }
    if o.extras.asnet {
        messages.push("Running sequence plate solving using astrometry.net".to_string());
    } else {
        messages.push(format!("Running sequence plate solving using the {} catalog", ref_cone.catalogue.name));
    }
    // astrometry_image_hook: with -nocache the frame gives its own centre, pixel and focal.
    let own_field = |meta: &astrot_core::Metadata| {
        let or_else = |v: f64, other: f64| if v > 0.0 { v } else { other };
        (
            forced_centre.or_else(|| centre_from_header(meta)).unwrap_or(centre),
            o.pixelsize.unwrap_or_else(|| or_else(pixel_of(meta), ref_pixel)),
            o.focal.unwrap_or_else(|| or_else(meta.get_f64("FOCALLEN").unwrap_or(0.0), ref_focal)),
        )
    };
    let mut fields: Vec<(Cone, Vec<CatStar>)> = Vec::new();
    if o.nocache && !o.extras.asnet {
        let cones: Vec<Cone> = indices
            .iter()
            .filter_map(|&i| {
                let (meta, rx, ry) = astrot_fits::read_metadata(&seq.image_path(i)?).ok()?;
                if !o.force && TanWcs::from_meta(&meta).is_some() {
                    return None;
                }
                let (c, pixel, focal) = own_field(&meta);
                Some(cone_of(c, pixel, focal, rx, ry).0)
            })
            .collect();
        let asked = crate::parx::tasks(&group_cones(&cones), |wide| {
            let mut log = Vec::new();
            let stars = cone_stars(online, wide, &mut log);
            astrot_core::live::flush(&mut log);
            (wide.clone(), stars, log)
        });
        for (wide, stars, mut log) in asked {
            messages.append(&mut log);
            fields.extend(stars.map(|stars| (wide, stars)));
        }
    }
    messages.push("plate solving: processing...".to_string());
    astrot_core::live::flush(&mut messages);
    let update_reg = !o.noreg;
    let progress = astrot_seq::parallel::Progress::new("plate solving", indices.len());
    let frames = {
        let e_shared: &Engine = &*e;
        let seq_shared: &Sequence = &seq;
        let shared = shared_catalogue.as_deref();
        astrot_seq::parallel::map_ordered(&indices, workers, |&i| -> Result<(SolvedFrame, Vec<String>)> {
            let mut log: Vec<String> = Vec::new();
            let path = seq_shared.image_path(i).ok_or_else(|| Error::param("seqplatesolve", format!("image {} not found", i + 1)))?;
            let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let done = |log: &mut Vec<String>| {
                astrot_core::live::flush(log);
                progress.image_done(i, &file);
            };
            let img: Image = astrot_io::load_plan(&path)?;
            let (rx, ry) = (img.width(), img.height());
            astrot_core::live::reading_fits(&file, img.channels(), rx, ry, 32);
            let own_wcs = TanWcs::from_meta(&img.meta);
            let mut out = SolvedFrame { index: i, reg: None, wcs: None, solved: false, skipped: false, stats: None };
            if !o.force && own_wcs.is_some() && !update_reg {
                out.skipped = true;
                out.solved = true;
                log.push(format!("Image {} already platesolved, skipping", i + 1));
                done(&mut log);
                return Ok((out, log));
            }
            let (cat_centre, pixel, focal) = if o.nocache { own_field(&img.meta) } else { (centre, ref_pixel, ref_focal) };
            let (cone, scale) = cone_of(cat_centre, pixel, focal, rx, ry);
            let (mut stars, stats) =
                super::registration::frame_stars_pure(e_shared, seq_shared, i, &img, layer, BRIGHTEST_STARS, true, None, &mut log)?;
            out.stats = stats;
            astrot_core::live::flush(&mut log);
            if update_reg && !stars.is_empty() {
                let (fx, fy, b) = astrot_register::global::fwhm_stats(&stars);
                let b = if seq_shared.bitpix != -32 { (f64::from(b) / 65535.0) as f32 } else { b };
                out.reg = Some(RegParam {
                    psf_flux: 0.0,
                    psf_mean_flux: 0.0,
                    roundness: fy / fx,
                    fwhm: fx,
                    weighted_fwhm: fx,
                    background_lvl: b,
                    number_of_stars: stars.len() as i32,
                    quality: 0.0,
                    h: [0.0; 9],
                });
            }
            if stars.is_empty() {
                log.push(format!("Image {}: no stars found", i + 1));
                done(&mut log);
                return Err(Error::param("seqplatesolve", format!("Image {}: no stars found", i + 1)));
            }
            if !o.force && own_wcs.is_some() {
                out.wcs = own_wcs;
                out.skipped = true;
                out.solved = true;
                log.push(format!("Image {} already platesolved, skipping", i + 1));
                done(&mut log);
                return Ok((out, log));
            }
            let root = file.strip_suffix(".fit").unwrap_or(&file).to_string();
            // -downscale and the crop of a wide field search the stars of the solve anew
            let (_, area) = solve_area(scale, rx, ry, o.extras.autocrop && !o.extras.asnet);
            if o.extras.downsample || area.is_some() {
                stars = solver_stars(e_shared, &img, area, o.extras.downsample, &mut log)?;
            }
            let solution: Option<SolveOutcome> = if o.extras.asnet {
                if stars.len() < AT_MATCH_STARTN_LINEAR {
                    None
                } else {
                    let req = asnet_request(&img, &path, scale, Some(cat_centre), o.order, &o.extras);
                    asnet_outcome(e_shared, &stars, &req, &mut log)?
                }
            } else {
                let own_cat;
                let cat: Option<&[CatStar]> = match shared {
                    Some(c) => Some(c),
                    None => {
                        own_cat = fields
                            .iter()
                            .find_map(|(wide, stars)| stars_within(&cone, wide, stars))
                            .or_else(|| cone_stars(online, &cone, &mut log));
                        astrot_core::live::flush(&mut log);
                        own_cat.as_deref()
                    }
                };
                // plate_solver: the stars around the centre of the frame, y upwards.
                let (x0, y0) = (rx as f64 * 0.5, ry as f64 * 0.5);
                for s in &mut stars {
                    s.xpos -= x0;
                    s.ypos = y0 - s.ypos;
                }
                if stars.len() < AT_MATCH_STARTN_LINEAR {
                    None
                } else {
                    cat.and_then(|c| match_catalog(&stars, c, (cone.ra, cone.dec), scale, o.order))
                        .map(|(trans, ra, dec)| (solution_cards(&trans, ra, dec, rx, ry), ra, dec))
                }
            };
            let Some((cards, ra, dec)) = solution else {
                log.push(format!("Image {root} did not solve"));
                astrot_core::live::flush(&mut log);
                return Ok((out, log));
            };
            // The header goes to the file: the pixels do not change.
            let cdelt = cards.iter().find(|c| c.0 == "CDELT1").and_then(|c| c.1.as_f64()).unwrap_or(0.0);
            let cdelt2 = cards.iter().find(|c| c.0 == "CDELT2").and_then(|c| c.1.as_f64()).unwrap_or(0.0);
            let resolution = (cdelt.abs() + cdelt2.abs()) * 0.5 * 3600.0;
            let focal_out = RADCONV * pixel / resolution;
            let (objctra, objctdec) = hms_dms(ra, dec);
            astrot_fits::rewrite_header_file(&path, |index, hdu| {
                if index != 0 {
                    return Ok(false);
                }
                hdu.retain(|c| {
                    !matches!(c.key.as_str(), "CD1_1" | "CD1_2" | "CD2_1" | "CD2_2")
                        && !c.key.starts_with("A_")
                        && !c.key.starts_with("B_")
                        && !c.key.starts_with("AP_")
                        && !c.key.starts_with("BP_")
                });
                put(hdu, "FOCALLEN", CardValue::Real(stored(focal_out)), "[mm]  Focal length");
                put(hdu, "XPIXSZ", CardValue::Real(stored(pixel)), "[um] Pixel X axis size");
                put(hdu, "YPIXSZ", CardValue::Real(stored(pixel)), "[um] Pixel Y axis size");
                put(hdu, "OBJCTRA", CardValue::Str(objctra.clone()), "[H M S] Image center Right Ascension");
                put(hdu, "OBJCTDEC", CardValue::Str(objctdec.clone()), "[D M S] Image center Declination");
                put(hdu, "RA", CardValue::Real(stored(ra)), "[deg] Image center Right Ascension");
                put(hdu, "DEC", CardValue::Real(stored(dec)), "[deg] Image center Declination");
                for (k, v, c) in &cards {
                    put(hdu, k, v.clone(), c);
                }
                if !cards.iter().any(|c| c.0 == "PLTSOLVD") {
                    put(hdu, "PLTSOLVD", CardValue::Logical(true), "Internal solver");
                }
                Ok(true)
            })?;
            log.push(format!("Saving FITS: file {file}, {} layer(s), {rx}x{ry} pixels, 32 bits", img.channels()));
            log.push(format!("Image {file} platesolved and updated"));
            if update_reg {
                let (meta, _, _) = astrot_fits::read_metadata(&path)?;
                out.wcs = TanWcs::from_meta(&meta);
            }
            out.solved = true;
            done(&mut log);
            Ok((out, log))
        })
    };
    let (mut solved, mut skipped, mut failed) = (0usize, 0usize, 0usize);
    let mut regs: Vec<RegParam> = vec![RegParam { h: [0.0; 9], ..RegParam::default() }; seq.imgparam.len()];
    let mut solutions: Vec<Option<TanWcs>> = vec![None; seq.imgparam.len()];
    for f in frames {
        let (f, mut log) = match f {
            Ok(v) => v,
            Err(err) => {
                failed += 1;
                messages.push(err.to_string());
                continue;
            }
        };
        messages.append(&mut log);
        if let Some(r) = f.reg {
            regs[f.index] = r;
        }
        if f.solved {
            solved += 1;
        } else {
            failed += 1;
        }
        if f.skipped {
            skipped += 1;
        }
        if update_reg {
            seq.imgparam[f.index].incl = f.solved;
        }
        solutions[f.index] = f.wcs;
        super::registration::store_stats(&mut seq, layer, f.index, f.stats);
    }
    astrot_core::live::sequence_done(t_start, failed, indices.len());
    messages.push(format!("{solved} images successfully platesolved out of {} included", indices.len()));
    // generic_sequence_worker: when no frame made it the command fails, and the script with it.
    if solved == 0 && !indices.is_empty() {
        // the outcome first, then how it went
        messages.rotate_right(1);
        return Err(Error::param(
            "seqplatesolve",
            messages.join(
                "
",
            ),
        ));
    }
    if skipped > 0 {
        messages.push(format!("({skipped} were already solved and skipped)"));
    }
    if update_reg {
        messages.push("Computing astrometric registration...".to_string());
        let mut refindex = reference;
        if !seq.imgparam.get(refindex).is_some_and(|p| p.incl) {
            messages.push("Reference image was not platesolved, changing reference".to_string());
            seq.reference_image = -1;
            refindex = seq.find_refimage();
        }
        let size = |_: usize| (rx0, ry0);
        if let Some(reg) = compute_hs_from_astrometry(&solutions, &size, refindex, AstroFraming::Current) {
            messages.extend(reg.log);
            crate::parx::each_mut_zip(&mut (regs)[..], &(reg.h)[..], |r, h| {
                if let Some(h) = h {
                    r.h = *h;
                }
            });
        }
        seq.reference_image = refindex as i32;
        seq.regparam[layer] = Some(regs);
        seq.set_distoparam(layer, Some(DistoParam { source: DistoSource::Files, filename: None, velocity: None }));
    }
    seq.fix_selnum();
    seq.write()?;
    Ok((messages, serde_json::json!({ "solved": solved, "skipped": skipped, "failed": failed, "included": indices.len() })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_names_and_query_are_those_of_the_engine() {
        let cone = Cone { catalogue: NOMAD, ra: 271.5292, dec: -24.3044, radius: 73.21, limit: 12.9 };
        assert_eq!(cone.file_name(), "cat_01_271.5292_-24.3044_73.21_12.9.csv");
        assert!(cone.url().ends_with("SELECT+RAJ2000+as+ra,DEJ2000+as+dec,pmRA+as+pmra,pmDE+as+pmdec,Vmag+as+mag,Bmag+as+bmag+FROM+%22I/297/out%22+WHERE+CONTAINS(POINT('ICRS',RAJ2000,DEJ2000),CIRCLE('ICRS',271.5292,-24.3044,1.22))=1+AND+(Vmag<=12.9)"));
    }

    /// The frames of a mosaic ask the catalogue once for each part of the sky, and each finds there
    /// the stars its own request would have given.
    #[test]
    fn the_frames_of_one_field_share_the_catalogue() {
        let cone = |ra: f64, dec: f64, limit: f64| Cone { catalogue: NOMAD, ra, dec, radius: 60.0, limit };
        let cones = [cone(290.0, 23.0, 12.0), cone(290.3, 23.2, 12.1), cone(289.8, 22.9, 11.9), cone(300.0, 23.0, 12.0)];
        let groups = group_cones(&cones);
        assert_eq!(groups.len(), 1, "the frame alone in its field asks for itself");
        let stars: Vec<CatStar> = (0..40_000)
            .map(|i| CatStar {
                ra: 287.0 + f64::from(i % 200) * 0.03,
                dec: 20.0 + f64::from(i / 200) * 0.03,
                mag: 10.0 + f64::from(i % 31) * 0.1,
            })
            .collect();
        let inside = |c: &Cone, from: &[CatStar]| -> Vec<CatStar> {
            let near = |s: &&CatStar| s.mag <= c.limit && separation((s.ra, s.dec), (c.ra, c.dec)) * 60.0 <= c.radius;
            from.iter().filter(near).copied().collect()
        };
        let wide = inside(&groups[0], &stars);
        assert!(wide.len() < stars.len());
        for c in &cones[..3] {
            let own = inside(c, &stars);
            assert!(!own.is_empty());
            assert_eq!(stars_within(c, &groups[0], &wide), Some(own));
        }
        assert_eq!(stars_within(&cones[3], &groups[0], &wide), None);
    }

    #[test]
    fn the_catalogue_is_read_by_the_names_of_its_columns() {
        let stars = parse_catalogue("ra,dec,pmra,pmdec,mag,bmag\n10.5,-20.25,1,2,8.5,9\n11,-21,,,7,\n");
        assert_eq!(stars, vec![CatStar { ra: 10.5, dec: -20.25, mag: 8.5 }, CatStar { ra: 11.0, dec: -21.0, mag: 7.0 }]);
    }

    #[test]
    fn a_header_gives_the_centre_in_the_order_of_the_engine() {
        let mut m = astrot_core::Metadata::default();
        m.set("RA", CardValue::Real(271.5), "");
        m.set("DEC", CardValue::Real(-24.25), "");
        assert_eq!(centre_from_header(&m), Some((271.5, -24.25)));
        m.set("OBJCTRA", CardValue::Str("18 04 28.872".into()), "");
        m.set("OBJCTDEC", CardValue::Str("-24 18 37.716".into()), "");
        let (ra, dec) = centre_from_header(&m).unwrap();
        assert!((ra - 271.1203).abs() < 1e-3 && (dec + 24.31048).abs() < 1e-3, "{ra} {dec}");
    }

    #[test]
    fn the_limit_magnitude_of_this_field_is_the_one_in_the_cache_names() {
        let limit = limit_magnitude(271.5292, -24.3044, 2.44, BRIGHTEST_STARS);
        assert_eq!(format!("{limit:.1}"), "12.9");
    }

    #[test]
    fn the_centres_of_the_search_cover_the_region_from_the_nearest() {
        let centre = (359.5, 60.0);
        let list = centres_around(centre, 3.0, 0.6);
        let far: Vec<f64> = list.iter().map(|c| separation(centre, *c)).collect();
        assert!(far.windows(2).all(|w| w[0] <= w[1]) && far[0] > 0.1 && *far.last().unwrap() <= 3.31, "{far:?}");
        // Every point of the region is within one step of a centre, across the zero of the RA too.
        for (dra, ddec) in [(2.0, 0.0), (-4.0, 1.5), (0.0, -2.9), (5.0, -1.0)] {
            let p = ((centre.0 + dra).rem_euclid(360.0), centre.1 + ddec);
            assert!(list.iter().any(|c| separation(*c, p) < 0.6), "{p:?}");
        }
    }
}
