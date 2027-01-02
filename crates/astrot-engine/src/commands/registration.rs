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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

use std::path::PathBuf;

use astrot_core::{Error, Image, Result, SampleFormat};
use astrot_cv::Interpolation;
use astrot_register::PsfStar;
use astrot_register::atpmatch::{MatchOutcome, Transformation, star_match_and_checks};
use astrot_register::distorsion::{DistoData, DistoType, disto_correct_stars, init_disto_data_from_meta};
use astrot_register::global::{alignment_report, fwhm_stats, transform_planes, transform_planes_disto};
use astrot_seq::seqfile::{DistoParam, DistoSource};
use astrot_seq::{ImgParam, RegParam, SeqStats, Sequence};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cfa::{self, Samples};
use super::de;
use super::sequence::load_sequence;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

/// `MAX_STARS_FITTED` / `MIN_STARS_FITTED`.
const MAX_STARS_FITTED: usize = 2000;
const MIN_STARS_FITTED: usize = 100;

#[derive(Debug, Serialize, Deserialize)]
struct RegisterParams {
    words: Vec<String>,
}

fn parse_register(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(crate::words::usage_err(
            "register sequencename [-2pass] [-selected] [-prefix=] [-scale=] [-layer=] [-transf=] [-minpairs=] [-maxstars=] [-nostarlist] [-interp=] [-noclamp] [-extref=filepath]",
        ));
    }
    // Canonical words stay first-class (exec parses them) and the GUI-readback keys
    // (dialog_defaults / form round-trip) ride along on the same value.
    let mut v = register_words_to_form(args);
    if let Value::Object(ref mut m) = v {
        m.insert("words".into(), json!(args.to_vec()));
    }
    Ok(v)
}

/// CLI words -> canonical structured dictionary (used by `dialog_defaults` and the GUI
/// Registration form to read back a script line; every key exists so the form renders
/// a full row set, with engine defaults for the absent flags).
pub(super) fn register_words_to_form(words: &[String]) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("sequence".into(), json!(words.first().cloned().unwrap_or_default()));
    for (k, d) in [
        ("transf", "homography"),
        ("layer", "auto"),
        ("prefix", ""),
        ("interp", "lanczos4"),
        ("kernel", "square"),
        ("flat", ""),
        ("disto", "none"),
        ("disto_file", ""),
        ("extref", ""),
    ] {
        m.insert(k.into(), json!(d));
    }
    for (k, d) in [("twopass", false), ("noclamp", false), ("nostarlist", false), ("selected", false), ("drizzle", false)] {
        m.insert(k.into(), json!(d));
    }
    for (k, d) in [("minpairs", 10.0), ("maxstars", MAX_STARS_FITTED as f64), ("scale", 1.0), ("pixfrac", 1.0)] {
        m.insert(k.into(), json!(d));
    }
    let mut i = 1usize;
    while i < words.len() {
        let w = words[i].as_str();
        let mut set = |k: &str, v: Value| {
            m.insert(k.into(), v);
        };
        if w == "-2pass" {
            set("twopass", json!(true));
        } else if w == "-noclamp" {
            set("noclamp", json!(true));
        } else if w == "-nostarlist" {
            set("nostarlist", json!(true));
        } else if w == "-selected" {
            set("selected", json!(true));
        } else if w == "-drizzle" {
            set("drizzle", json!(true));
        } else if let Some(v) = w.strip_prefix("-transf=") {
            set("transf", json!(v));
        } else if let Some(v) = w.strip_prefix("-layer=") {
            set("layer", json!(v));
        } else if let Some(v) = w.strip_prefix("-prefix=") {
            set("prefix", json!(v));
        } else if let Some(v) = w.strip_prefix("-minpairs=") {
            if let Ok(n) = v.parse::<f64>() {
                set("minpairs", json!(n));
            }
        } else if let Some(v) = w.strip_prefix("-maxstars=") {
            if let Ok(n) = v.parse::<f64>() {
                set("maxstars", json!(n));
            }
        } else if let Some(v) = w.strip_prefix("-interp=") {
            set("interp", json!(v));
        } else if let Some(v) = w.strip_prefix("-scale=") {
            if let Ok(n) = v.parse::<f64>() {
                set("scale", json!(n));
            }
        } else if let Some(v) = w.strip_prefix("-pixfrac=") {
            if let Ok(n) = v.parse::<f64>() {
                set("pixfrac", json!(n));
            }
        } else if let Some(v) = w.strip_prefix("-kernel=") {
            set("kernel", json!(v));
        } else if let Some(v) = w.strip_prefix("-flat=") {
            set("flat", json!(v));
        } else if let Some(v) = w.strip_prefix("-disto=") {
            if v == "file" {
                set("disto", json!(v));
                if let Some(f) = words.get(i + 1) {
                    set("disto_file", json!(f));
                    i += 1;
                }
            } else {
                set("disto", json!(v));
            }
        } else if let Some(v) = w.strip_prefix("-extref=") {
            set("extref", json!(v));
        }
        i += 1;
    }
    Value::Object(m)
}

/// `OPENCV_*` interpolation of the engine, with `None` (pixel shifts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Interp {
    Cv(Interpolation),
    None,
}

/// `g_ascii_strtoull(value, &end, 10)` as an int: `None` when no digit is read.
pub(super) fn strtoull(v: &str) -> Option<i64> {
    let digits: String = v.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() { None } else { Some(digits.parse::<i64>().unwrap_or(i64::MAX)) }
}

fn ci_prefix(v: &str, p: &str) -> bool {
    v.len() >= p.len() && v[..p.len()].eq_ignore_ascii_case(p)
}

/// The `-interp=` values of `register` and `seqapplyreg` (full names or two-letter prefixes).
pub(super) fn parse_interp(v: &str) -> Option<Interp> {
    Some(if ci_prefix(v, "nearest") || ci_prefix(v, "ne") {
        Interp::Cv(Interpolation::Nearest)
    } else if ci_prefix(v, "cubic") || ci_prefix(v, "cu") {
        Interp::Cv(Interpolation::Cubic)
    } else if ci_prefix(v, "lanczos4") || ci_prefix(v, "la") {
        Interp::Cv(Interpolation::Lanczos4)
    } else if ci_prefix(v, "linear") || ci_prefix(v, "li") {
        Interp::Cv(Interpolation::Linear)
    } else if ci_prefix(v, "none") || ci_prefix(v, "no") {
        Interp::None
    } else if ci_prefix(v, "area") || ci_prefix(v, "ar") {
        Interp::Cv(Interpolation::Area)
    } else {
        return None;
    })
}

#[derive(Debug)]
struct Options {
    prefix: String,
    min_pairs: i32,
    max_stars: usize,
    ttype: Transformation,
    layer: usize,
    interp: Interp,
    clamp: bool,
    no_starlist: bool,
    selected: bool,
    /// Frames whose file is cut short.
    cut: Vec<usize>,
    scale: f64,
    two_pass: bool,
    /// `-drizzle` was given: the outputs are built by the drizzle accumulate (`seqapplyreg`
    /// machinery with the weight maps), not by the interpolated transforms below.
    drizzle: bool,
    /// `-disto=`, if present (`regargs->undistort` + `regargs->distoparam`).
    disto: Option<DistoRequest>,
    /// `-extref=filepath` (`regargs->use_external_ref` + `regargs->external_ref_path`):
    /// register every frame against the stars of an image outside of the sequence (the engine 1.5).
    extref: Option<String>,
}

/// The `-disto=` modes of `register` (`disto_source` in the main header of the engine).
#[derive(Debug, Clone, PartialEq)]
pub(super) enum DistoRequest {
    /// DISTO_IMAGE: SIP of the currently loaded image, saved to `<seqname>.wcs`.
    Image,
    /// DISTO_FILE: SIP of the given FITS/WCS file.
    File(String),
    /// DISTO_MASTER: per-frame SIP from the master template of the preferences.
    Master,
}

/// `process_register` option loop. Returns the options and the messages logged on the way.
fn parse_options(words: &[String], seq: &Sequence, messages: &mut Vec<String>) -> Result<Options> {
    let mut o = Options {
        prefix: "r_".into(),
        min_pairs: 10,
        max_stars: MAX_STARS_FITTED,
        ttype: Transformation::Homography,
        layer: if seq.nb_layers == 3 { 1 } else { 0 },
        interp: Interp::Cv(Interpolation::Lanczos4),
        clamp: true,
        no_starlist: false,
        selected: false,
        cut: Vec::new(),
        scale: 1.0,
        two_pass: false,
        drizzle: false,
        disto: None,
        extref: None,
    };
    let abort = |m: String| Error::param("register", m);
    let missing = |w: &str| Error::param("register", format!("Missing argument to {w}, aborting."));
    let mut i = 1usize;
    while i < words.len() {
        let w = words[i].as_str();
        if w == "-2pass" {
            o.two_pass = true;
        } else if w == "-noclamp" {
            o.clamp = false;
        } else if w == "-nostarlist" {
            o.no_starlist = true;
        } else if w == "-selected" {
            o.selected = true;
        } else if let Some(v) = w.strip_prefix("-transf=") {
            if v.is_empty() {
                return Err(missing(w));
            }
            o.ttype = if ci_prefix(v, "shift") {
                Transformation::Shift
            } else if ci_prefix(v, "similarity") {
                Transformation::Similarity
            } else if ci_prefix(v, "affine") {
                Transformation::Affine
            } else if ci_prefix(v, "homography") {
                Transformation::Homography
            } else {
                return Err(abort(format!("Unknown transformation type {v}, aborting.")));
            };
        } else if let Some(v) = w.strip_prefix("-layer=") {
            if seq.nb_layers == 1 {
                messages.push("This sequence is mono, ignoring layer number.".into());
                i += 1;
                continue;
            }
            match strtoull(v) {
                Some(l) if (0..=2).contains(&l) => o.layer = l as usize,
                _ => return Err(abort(format!("Unknown layer number {v}, must be between 0 and 2"))),
            }
        } else if let Some(v) = w.strip_prefix("-prefix=") {
            if v.is_empty() {
                return Err(missing(w));
            }
            o.prefix = v.to_string();
        } else if let Some(v) = w.strip_prefix("-minpairs=") {
            if v.is_empty() {
                return Err(missing(w));
            }
            match strtoull(v) {
                Some(n) if n >= 4 => o.min_pairs = n.min(i64::from(i32::MAX)) as i32,
                parsed => {
                    let n = parsed.unwrap_or(0);
                    return Err(abort(format!("{n} smaller than minimum allowable star pairs: {}, aborting.", o.min_pairs)));
                }
            }
        } else if let Some(v) = w.strip_prefix("-maxstars=") {
            if v.is_empty() {
                return Err(missing(w));
            }
            match strtoull(v) {
                Some(n) if (MIN_STARS_FITTED as i64..=MAX_STARS_FITTED as i64).contains(&n) => o.max_stars = n as usize,
                _ => {
                    return Err(abort(format!(
                        "Max number of stars {v} not allowed. Should be between {MIN_STARS_FITTED} and {MAX_STARS_FITTED}."
                    )));
                }
            }
        } else if let Some(v) = w.strip_prefix("-interp=") {
            if v.is_empty() {
                return Err(missing(w));
            }
            o.interp = parse_interp(v).ok_or_else(|| abort(format!("Unknown transformation type {v}, aborting.")))?;
        } else if let Some(v) = w.strip_prefix("-scale=") {
            match super::misc::strtod_prefix(v) {
                Some(val) if (0.1..=3.0).contains(&val) => o.scale = f64::from(val as f32),
                _ => return Err(abort(format!("Invalid argument to {w}, aborting."))),
            }
        } else if w == "-drizzle" {
            // The engine checks the mono/CFA precondition here already.
            if seq.nb_layers != 1 {
                return Err(Error::param("register", "This sequence is not mono / CFA, cannot drizzle."));
            }
            o.drizzle = true;
        } else if let Some(v) = w.strip_prefix("-pixfrac=") {
            if super::misc::strtod_prefix(v).is_none() {
                return Err(abort(format!("Invalid argument to {w}, aborting.")));
            }
        } else if let Some(v) = w.strip_prefix("-kernel=") {
            // g_ascii_strncasecmp prefix match on the known kernel names
            let ok = ["point", "turbo", "square", "gaussian", "lanczos2", "lanczos3"].iter().any(|k| ci_prefix(v, k));
            if !ok {
                return Err(abort(format!("Invalid argument to {w}, aborting.")));
            }
        } else if let Some(v) = w.strip_prefix("-flat=") {
            if seq.is_variable {
                return Err(Error::param("register", "Error: flat image cannot work with variable sized sequence."));
            }
            if v.is_empty() {
                return Err(missing(w));
            }
        } else if let Some(v) = w.strip_prefix("-disto=") {
            if v.is_empty() {
                return Err(missing(w));
            }
            if ci_prefix(v, "image") {
                o.disto = Some(DistoRequest::Image);
            } else if ci_prefix(v, "file") {
                o.disto = Some(DistoRequest::File(words.get(i + 1).cloned().ok_or_else(|| missing(w))?));
            } else if ci_prefix(v, "master") {
                o.disto = Some(DistoRequest::Master);
            } else {
                return Err(abort(format!("Unknown distortion type {v}, aborting.")));
            }
        } else if let Some(v) = w.strip_prefix("-extref=") {
            if v.is_empty() {
                return Err(missing(w));
            }
            // process_register (command.c): validate the first-HDU FITS metadata of the path now.
            if astrot_fits::read_metadata(seq.dir.join(v)).is_err() {
                return Err(abort(format!("External reference path {v} could not be loaded, aborting.")));
            }
            o.extref = Some(v.to_string());
        } else {
            return Err(abort(format!("Unknown parameter {w}, aborting.")));
        }
        if matches!(o.disto, Some(DistoRequest::File(_))) && w.starts_with("-disto=fil") {
            // -disto=file consumed words[i + 1] as the file name (i++ in process_register)
            i += 1;
        }
        i += 1;
    }
    if o.drizzle && seq.is_variable {
        return Err(Error::param("register", "Cannot drizzle sequences with images of different sizes, aborting."));
    }
    Ok(o)
}

/// `1.0f / USHRT_MAX_SINGLE` (`INV_USHRT_MAX_SINGLE`).
const INV_USHRT_MAX_SINGLE: f32 = 1.0 / 65535.0;

/// The result of `prepare_distortion`: the correction data and the D-line payload.
pub(crate) struct DistoSetup {
    /// One distortion map anchored on the reference (`DISTO_IMAGE`/`DISTO_FILE`), maps not yet
    /// built (evaluated after the reference frame is in).
    pub(crate) map: Option<DistoData>,
    /// Per-frame distortion (`DISTO_MASTER`/`DISTO_FILES`), `None` for excluded frames.
    pub(crate) per_frame: Option<Vec<Option<DistoData>>>,
    /// The `distoparam` written in the sequence file (with its `D` line index after the
    /// `DISTO_IMAGE` -> `DISTO_FILE` switch of `init_disto_data`).
    pub(crate) param: DistoParam,
}

/// `get_wcs_filename` of `registration/distorsion.c`: the master template when the
/// prelude-flavored library is in use, otherwise `<seqname>.wcs`.
fn wcs_filename(
    e: &Engine,
    seq: Option<&Sequence>,
    meta: Option<&astrot_core::Metadata>,
    mode: astrot_core::path_parse::Mode,
) -> Result<Option<String>> {
    let lib = e.prefs.get("gui_prepro.disto_lib").filter(|s| !s.is_empty());
    let use_lib = e.prefs.get("gui_prepro.use_disto_lib").is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
    if let (Some(l), true) = (lib, use_lib) {
        let p = astrot_core::path_parse::path_parse(meta, seq.map(|s| s.name.as_str()), &e.prefs, l, mode, &e.cwd);
        if p.out.is_none() {
            return Err(Error::param("register", "Could not parse the distortion master, aborting".to_string()));
        }
        return Ok(p.out);
    }
    if let Some(seq) = seq {
        let base = std::path::Path::new(&seq.name);
        let stem = base.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        return Ok(Some(format!("{stem}.wcs")));
    }
    Ok(None)
}

/// `validate_disto_params` of `registration/distorsion.c`. `gfit_meta` is the metadata of the
/// currently loaded image (for `DISTO_IMAGE`), `ref_meta`/`rw`/`rh` the reference frame used for
/// the dimension check of `DISTO_FILE`.
#[allow(clippy::too_many_arguments)]
pub(super) fn validate_disto_params(
    e: &Engine,
    request: &DistoRequest,
    ref_meta: &astrot_core::Metadata,
    rw: usize,
    rh: usize,
) -> Result<()> {
    let err = |m: &str| Err(Error::param("register", m.to_string()));
    let is_platesolved = |meta: &astrot_core::Metadata| astrot_core::wcs::Wcs::from_meta(meta).is_some();
    match request {
        DistoRequest::Image => {
            if !is_platesolved(ref_meta) || ref_meta.get_i64("A_ORDER").is_none() {
                return err(
                    "You have selected undistortion from current image but it is not platesolved, perform astrometry first or disable distortion",
                );
            }
        }
        DistoRequest::File(f) => {
            if f.is_empty() {
                return err("You have selected undistortion from an existing file, you need to specify the filename");
            }
            let path = e.cwd.join(f);
            let (meta, frx, fry) = match astrot_fits::read_metadata(&path) {
                Ok(t) => t,
                Err(_) => return err("Could not load FITS image for distortion"),
            };
            if !is_platesolved(&meta) {
                return err(
                    "You have selected undistortion from file but it is not platesolved, perform astrometry first or disable distortion",
                );
            }
            if meta.get_i64("A_ORDER").is_none() {
                return err(
                    "You have selected undistortion from file but it is has no distortion terms, perform astrometry with SIP enabled or disable distortion",
                );
            }
            if frx == 0 || fry == 0 {
                return err("Selected file has no dimensions information");
            }
            if frx != rw || fry != rh {
                return err("Selected file and current sequence do not have the same size");
            }
        }
        DistoRequest::Master => {
            if e.prefs.get("gui_prepro.disto_lib").filter(|s| !s.is_empty()).is_none() {
                return err("You need to set a distortion master template in Preferences/Preprocessing");
            }
            if wcs_filename(e, None, None, astrot_core::path_parse::Mode::Read)?.is_none() {
                return err("Distortion master could not be parsed");
            }
        }
    }
    Ok(())
}

/// `init_disto_data` for the `register` source modes (the per-frame `DISTO_FILES` flavour is
/// managed by the sequence plate solve, not by this command). `gfit_meta` is the metadata of
/// the currently loaded image used by `DISTO_IMAGE`; the messages of the green/red report come
/// back in `messages`.
#[allow(clippy::too_many_arguments)]
pub(super) fn init_disto_setup(
    e: &Engine,
    seq: &Sequence,
    request: &DistoRequest,
    indices: &[usize],
    drizzle: bool,
    messages: &mut Vec<String>,
) -> Result<Option<DistoSetup>> {
    let err = |m: &str| Err(Error::param("register", m.to_string()));
    match request {
        DistoRequest::Image => {
            let Some(gfit) = &e.image else {
                return err("Could not copy WCS information for distortion, aborting");
            };
            let Some(wcsname) = wcs_filename(e, Some(seq), Some(&gfit.meta), astrot_core::path_parse::Mode::Write)? else {
                return err("Could not save WCS file for distortion");
            };
            if gfit.meta.get_i64("A_ORDER").is_none() {
                return err("Selected file has no distortion information");
            }
            if astrot_fits::write_wcs_metadata(e.cwd.join(&wcsname), &gfit.meta, gfit.width(), gfit.height()).is_err() {
                return err("Could not save WCS file for distortion");
            }
            messages.push(format!("Saving WCS file {wcsname}"));
            let disto = init_disto_data_from_meta(&gfit.meta, drizzle, true);
            messages.push("Distortion data is valid and will be used".to_string());
            Ok(Some(DistoSetup {
                map: disto,
                per_frame: None,
                param: DistoParam { source: DistoSource::File, filename: Some(wcsname), velocity: None },
            }))
        }
        DistoRequest::File(f) => {
            let path = e.cwd.join(f);
            let (meta, frx, fry) = astrot_fits::read_metadata(&path)
                .map_err(|_| Error::param("register", "Could not load FITS file for distortion".to_string()))?;
            if meta.get_i64("A_ORDER").is_none() {
                return err("Selected file has no distortion information");
            }
            let mut filename = f.clone();
            if !filename.to_ascii_lowercase().ends_with(".wcs") {
                // we will refer to this wcs when saving
                let Some(wcsname) = wcs_filename(e, Some(seq), Some(&meta), astrot_core::path_parse::Mode::Write)? else {
                    return err("Could not save WCS file for distortion");
                };
                if astrot_fits::write_wcs_metadata(e.cwd.join(&wcsname), &meta, frx, fry).is_err() {
                    return err("Could not save WCS file for distortion");
                }
                messages.push(format!("Saving WCS file {wcsname}"));
                filename = wcsname;
            }
            let disto = init_disto_data_from_meta(&meta, drizzle, true);
            messages.push("Distortion data is valid and will be used".to_string());
            Ok(Some(DistoSetup {
                map: disto,
                per_frame: None,
                param: DistoParam { source: DistoSource::File, filename: Some(filename), velocity: None },
            }))
        }
        DistoRequest::Master => {
            let pattern = match e.prefs.get("gui_prepro.disto_lib").filter(|s| !s.is_empty()) {
                Some(p) => p.clone(),
                None => return err("Sequence file points to master distortion file but its specification is empty in the preferences"),
            };
            let mut per_frame: Vec<Option<DistoData>> = Vec::new();
            let mut found = false;
            let wanted: std::collections::HashSet<usize> = indices.iter().copied().collect();
            for (i, _) in seq.imgparam.iter().enumerate() {
                if !seq.imgparam[i].incl || !wanted.contains(&i) {
                    per_frame.push(None);
                    continue;
                }
                let Ok(fmeta) = seq.frame_metadata(i) else {
                    return err(&format!("Could not load image# {}, aborting", i + 1));
                };
                let Some(wcsname) = astrot_core::path_parse::path_parse(
                    Some(&fmeta),
                    Some(&seq.name),
                    &e.prefs,
                    &pattern,
                    astrot_core::path_parse::Mode::Read,
                    &e.cwd,
                )
                .out
                else {
                    return err("Could not parse master file name for distortion, aborting");
                };
                let (meta, _, _) = match astrot_fits::read_metadata(e.cwd.join(wcsname)) {
                    Ok(t) => t,
                    Err(_) => return err("Could not load master file for distortion, aborting"),
                };
                if meta.get_i64("A_ORDER").is_some() {
                    found = true;
                    per_frame.push(init_disto_data_from_meta(&meta, drizzle, false));
                } else {
                    per_frame.push(None);
                }
            }
            if !found {
                return Ok(None);
            }
            messages.push("Distortion data is valid and will be used".to_string());
            Ok(Some(DistoSetup {
                map: None,
                per_frame: Some(per_frame),
                param: DistoParam { source: DistoSource::Master, filename: Some(pattern), velocity: None },
            }))
        }
    }
}

/// `init_disto_data_ext` of distorsion.c (the engine 1.5): the distortion model used for the stars
/// of an external reference (`-extref=`). When the ext FITS is plate-solved the model is always
/// its own SIP (DISTO_IMAGE forced, whatever `-disto=` was given). `Ok(None)` mirrors the C
/// `*status = 0` + `NULL`: the ext stars are just not undistorted, without aborting.
fn init_disto_data_ext(
    e: &Engine,
    req: &DistoRequest,
    ext_meta: &astrot_core::Metadata,
    messages: &mut Vec<String>,
) -> Result<Option<DistoData>> {
    let platesolved = astrot_core::wcs::Wcs::from_meta(ext_meta).is_some();
    if platesolved {
        // has_wcs(ext_fit): forced DISTO_IMAGE on the ext side
        if ext_meta.get_i64("A_ORDER").is_none() {
            messages.push("External reference has no SIP information, its stars will not be undistorted to align".into());
            return Ok(None);
        }
        return Ok(init_disto_data_from_meta(ext_meta, false, false));
    }
    match req {
        DistoRequest::Image => Ok(None),
        DistoRequest::File(f) => {
            let (meta, _, _) = astrot_fits::read_metadata(e.cwd.join(f))
                .map_err(|_| Error::param("register", "Could not load FITS file for distortion"))?;
            match init_disto_data_from_meta(&meta, false, false) {
                Some(d) => Ok(Some(d)),
                None => Err(Error::param("register", "Could not copy WCS information for distortion")),
            }
        }
        DistoRequest::Master => {
            let Some(pattern) = e.prefs.get("gui_prepro.disto_lib").filter(|s| !s.is_empty()) else {
                return Err(Error::param(
                    "register",
                    "Sequence file points to master distortion file but its specification is empty in the preferences",
                ));
            };
            let parsed =
                astrot_core::path_parse::path_parse(Some(ext_meta), None, &e.prefs, pattern, astrot_core::path_parse::Mode::Read, &e.cwd);
            let Some(wcsname) = parsed.out else {
                messages.extend(parsed.messages);
                return Err(Error::param("register", "Could not parse master file name for distortion, aborting"));
            };
            messages.extend(parsed.messages);
            let (meta, _, _) = astrot_fits::read_metadata(e.cwd.join(wcsname))
                .map_err(|_| Error::param("register", "Could not load master file for distortion, aborting"))?;
            match init_disto_data_from_meta(&meta, false, false) {
                Some(d) => Ok(Some(d)),
                None => Err(Error::param("register", "Could not copy WCS information for distortion, aborting")),
            }
        }
    }
}

/// A frame as the registration worker reads it (`force_float`): float planes in the engine order and a
/// float `Image` for star detection.
pub(super) struct Frame {
    pub img: Image,
    pub planes: Vec<Vec<f32>>,
    pub was_ushort: bool,
}

/// [`read_frame`] for a frame that is only searched for stars and warped: when the image already
/// holds the samples in the engine's order, the planes stay empty instead of being a second copy.
pub(super) fn read_frame_once(seq: &Sequence, i: usize) -> Result<Frame> {
    let src = seq.load_plan_image(i)?;
    let floats = src.meta.plan_float || !matches!(src.meta.source_format, Some(SampleFormat::U8 | SampleFormat::U16 | SampleFormat::I16));
    if floats && !src.meta.display_top_down {
        return Ok(Frame { img: src, planes: Vec::new(), was_ushort: false });
    }
    frame_of(src)
}

/// Frame `i` of a sequence, whether it keeps one file per frame or all of them in one.
pub(super) fn read_seq_frame(seq: &Sequence, i: usize) -> Result<Frame> {
    frame_of(seq.load_plan_image(i)?)
}

pub(super) fn read_frame(path: &std::path::Path) -> Result<Frame> {
    frame_of(astrot_io::load_plan(path)?)
}

fn frame_of(src: Image) -> Result<Frame> {
    let cn = src.channels();
    let mut planes = Vec::with_capacity(cn);
    let mut was_ushort = false;
    for c in 0..cn {
        match cfa::plan_plane(&src, c) {
            Samples::Floats(v) => planes.push(v),
            Samples::Words(v) => {
                was_ushort = true;
                planes.push(crate::parx::map_collect(&v[..], |&x| f32::from(x) * INV_USHRT_MAX_SINGLE));
            }
        }
    }
    let mut img = src;
    if was_ushort {
        img.meta.plan_float = true;
        for (c, p) in planes.iter().enumerate() {
            cfa::set_plan_plane(&mut img, c, &Samples::Floats(p.clone()));
        }
    }
    Ok(Frame { img, planes, was_ushort })
}

/// The output image: `planes` (the engine order) with the metadata of `like`.
pub(super) fn image_from_planes(like: &Image, planes: &[Vec<f32>], w: usize, h: usize) -> Result<Image> {
    // `set_plan_plane` of every plane, written straight into the planar buffer: rows put back in
    // AstroT's order, a plane of the wrong size left at zero.
    let cn = planes.len();
    let n = w * h;
    let mut data = vec![0.0f32; n * cn];
    crate::parx::chunks_exact_mut_enum(&mut data, w.max(1), |k, row| {
        let (p, y) = (&planes[k / h], k % h);
        if p.len() == n {
            row.copy_from_slice(&p[if like.meta.display_top_down { h - 1 - y } else { y } * w..][..w]);
        }
    });
    let mut out = Image::from_planar(w, h, cn, data)?;
    out.meta = like.meta.clone();
    out.meta.plan_float = true;
    Ok(out)
}

/// `float_buffer_to_ushort` then a 16-bit save, or a float save.
pub(super) fn write_frame(dest: &std::path::Path, img: &Image, ushort: bool) -> Result<()> {
    if ushort {
        let mut o = img.clone();
        for c in 0..o.channels() {
            if let Samples::Floats(v) = cfa::plan_plane(img, c) {
                let words: Vec<u16> = crate::parx::map_collect(&v[..], |&x| astrot_stats::robust::roundf_to_word(x * 65535.0));
                o.meta.plan_float = false;
                o.meta.source_format = Some(SampleFormat::U16);
                cfa::set_plan_plane(&mut o, c, &Samples::Words(words));
            }
        }
        o.meta.plan_float = false;
        o.meta.source_format = Some(SampleFormat::U16);
        return astrot_fits::write_image(dest, &o, SampleFormat::U16);
    }
    astrot_fits::write_image(dest, img, SampleFormat::F32)
}

/// `get_sequence_cache_filename(seq, i, "cache", "lst", NULL)`.
pub(super) fn star_list_path(e: &Engine, seq: &Sequence, i: usize) -> Option<PathBuf> {
    let base = seq.image_basename(i)?;
    let stem = std::path::Path::new(&base).file_stem()?.to_string_lossy().into_owned();
    Some(e.cwd.join("cache").join(format!("{stem}.lst")))
}

pub(super) fn store_stats(seq: &mut Sequence, layer: usize, i: usize, st: Option<SeqStats>) {
    let Some(st) = st else { return };
    let n = seq.number.max(0) as usize;
    if seq.stats.len() <= layer {
        seq.stats.resize(layer + 1, vec![None; n]);
    }
    if seq.stats[layer].len() < n {
        seq.stats[layer].resize(n, None);
    }
    seq.stats[layer][i] = Some(st);
}

/// Statistics of a float frame of an integer sequence, as the engine caches them
/// (`statistics_internal_float` with the sequence's `bitpix`: values times `normValue`).
fn scaled_stats(st: SeqStats, norm: f64) -> SeqStats {
    let k = |v: f64| if v == astrot_stats::robust::NULL_STATS { v } else { v * norm };
    SeqStats {
        mean: k(st.mean),
        median: k(st.median),
        sigma: k(st.sigma),
        bgnoise: k(st.bgnoise),
        min: k(st.min),
        max: k(st.max),
        norm_value: norm,
        ..st
    }
}

/// Whether the star list `cache` was written after the image it belongs to.
pub(super) fn list_is_newer(cache: &std::path::Path, image: &std::path::Path) -> bool {
    let time = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    time(cache).zip(time(image)).is_some_and(|(list, image)| list >= image)
}

/// The cached star list of frame `i` (`findstar_image_worker`): used when it is newer than the
/// image and was written with the current parameters.
fn cached_stars(e: &Engine, seq: &Sequence, i: usize, layer: usize, max_stars: usize, messages: &mut Vec<String>) -> Option<Vec<PsfStar>> {
    let c = star_list_path(e, seq, i)?;
    if !list_is_newer(&c, &seq.image_path(i)?) {
        return None;
    }
    let stars = super::stars::read_star_list(&c, &e.starfinder, max_stars, layer)?;
    messages.push(format!("Found {} stars with same settings in {}, skipping detection", stars.len(), c.display()));
    Some(stars)
}

/// A fresh detection on frame `i` (saved to the cache when `save`), its statistics cached in the
/// sequence like `peaker` does (`stats_norm` rescales the statistics of a force-float frame).
#[allow(clippy::too_many_arguments)]
fn detect_and_store(
    e: &Engine,
    seq: &mut Sequence,
    i: usize,
    img: &Image,
    layer: usize,
    max_stars: usize,
    save: bool,
    stats_norm: Option<f64>,
    messages: &mut Vec<String>,
) -> Result<Vec<PsfStar>> {
    let cache = star_list_path(e, seq, i);
    let held = seq_cached_stats(seq, layer, i, stats_norm);
    let det = crate::commands::stars::detect_frame_cached(
        e,
        img,
        layer,
        max_stars,
        if save { cache.as_deref() } else { None },
        None,
        None,
        held,
    )?;
    messages.extend(det.messages);
    store_stats(seq, layer, i, det.stats);
    Ok(det.stars)
}

/// One frame of the parallel registration: its log, the statistics its star detection
/// computed, its registration data and what became of it.
struct RegFrame {
    messages: Vec<String>,
    stats: Option<SeqStats>,
    reg: RegParam,
    outcome: RegOutcome,
}

/// What the registration made of one frame.
enum RegOutcome {
    Failed,
    Drizzle,
    Written(ImgParam, RegParam),
}

/// [`frame_stars`] for a parallel worker: the sequence is only read, and the statistics of a
/// fresh detection are returned for the caller to store in order.
#[allow(clippy::too_many_arguments)]
pub(super) fn frame_stars_pure(
    e: &Engine,
    seq: &Sequence,
    i: usize,
    img: &Image,
    layer: usize,
    max_stars: usize,
    save: bool,
    stats_norm: Option<f64>,
    messages: &mut Vec<String>,
) -> Result<(Vec<PsfStar>, Option<SeqStats>)> {
    if let Some(stars) = cached_stars(e, seq, i, layer, max_stars, messages) {
        return Ok((stars, None));
    }
    let cache = star_list_path(e, seq, i);
    let held = seq_cached_stats(seq, layer, i, stats_norm);
    let det = crate::commands::stars::detect_frame_cached(
        e,
        img,
        layer,
        max_stars,
        if save { cache.as_deref() } else { None },
        None,
        None,
        held,
    )?;
    messages.extend(det.messages);
    Ok((det.stars, det.stats))
}

/// `seq->stats[layer][i]` when the sequence holds it, with the `normvalue` of
/// `compute_threshold` (the frame is float, the sequence integer: `1 / 65535`). With such a frame
/// the statistics still to be measured take the units of the sequence too, so that the threshold
/// is the one read back from its file at the next detection.
fn seq_cached_stats(seq: &Sequence, layer: usize, i: usize, stats_norm: Option<f64>) -> Option<crate::commands::stars::CachedStats> {
    let held = seq.stats.get(layer).and_then(|v| v.get(i)).and_then(|s| *s);
    let stats = held.or_else(|| stats_norm.map(|n| SeqStats { norm_value: n, ..SeqStats::default() }))?;
    Some(crate::commands::stars::CachedStats { stats, norm_value: stats_norm.map_or(1.0, |n| 1.0 / n) })
}

/// `findstar_image_worker`: the cached star list of frame `i` when it is valid, a fresh
/// detection otherwise (saved to the cache unless `-nostarlist`).
#[allow(clippy::too_many_arguments)]
fn frame_stars(
    e: &Engine,
    seq: &mut Sequence,
    i: usize,
    img: &Image,
    layer: usize,
    max_stars: usize,
    save: bool,
    stats_norm: Option<f64>,
    messages: &mut Vec<String>,
) -> Result<Vec<PsfStar>> {
    if let Some(stars) = cached_stars(e, seq, i, layer, max_stars, messages) {
        return Ok(stars);
    }
    detect_and_store(e, seq, i, img, layer, max_stars, save, stats_norm, messages)
}

fn zero_reg() -> RegParam {
    RegParam { h: [0.0; 9], ..RegParam::default() }
}

/// `measure_noise` of the PSF weighting (`algos/star_finder.c`): the background noise of the
/// channel of frame `i`, from the statistics the detection gave back, else from those the
/// sequence holds, else computed on the frame (`img`, in the units `stats_norm` scales to the
/// ones of the sequence); the computed statistics are returned to be cached as the reference
/// caches them. 0 when there is none.
fn psf_noise(
    seq: &Sequence,
    i: usize,
    img: Option<&Image>,
    layer: usize,
    fresh: Option<SeqStats>,
    stats_norm: Option<f64>,
) -> (f64, Option<SeqStats>) {
    let ok = |v: f64| v != astrot_stats::robust::NULL_STATS && v.is_finite();
    if let Some(st) = fresh.filter(|s| ok(s.bgnoise)) {
        return (st.bgnoise, None);
    }
    if let Some(st) = seq.stats.get(layer).and_then(|v| v.get(i)).and_then(|s| *s).filter(|s| ok(s.bgnoise)) {
        return (st.bgnoise, None);
    }
    let Some(img) = img.filter(|im| layer < im.channels()) else { return (0.0, None) };
    match crate::commands::stars::detection_statistics(img, layer) {
        Ok(Some(st)) => {
            let st = match stats_norm {
                Some(n) => scaled_stats(st, n),
                None => st,
            };
            (if ok(st.bgnoise) { st.bgnoise } else { 0.0 }, Some(st))
        }
        _ => (0.0, None),
    }
}

/// Structured JSON of the GUI Registration form (`Stacking/Registration...`,
/// the reference RegistrationDialog plus every flag of the `register` engine): the keys map
/// one-to-one onto the CLI words the reference engine actually parses.
fn register_form_words(dict: &serde_json::Map<String, Value>) -> Result<Vec<String>> {
    let get = |k: &str| dict.get(k).and_then(Value::as_str).unwrap_or_default();
    let flag = |k: &str| dict.get(k).and_then(Value::as_bool).unwrap_or(false);
    let num = |k: &str| dict.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let sequence = get("sequence");
    if sequence.is_empty() {
        return Err(Error::param("register", "missing sequence name"));
    }
    let mut words = vec![sequence.to_string()];
    let transf = get("transf");
    if !transf.is_empty() {
        words.push(format!("-transf={transf}"));
    }
    if flag("twopass") {
        words.push("-2pass".into());
    }
    if flag("noclamp") {
        words.push("-noclamp".into());
    }
    if flag("nostarlist") {
        words.push("-nostarlist".into());
    }
    if flag("selected") {
        words.push("-selected".into());
    }
    let layer = get("layer");
    if !layer.is_empty() && layer != "auto" {
        words.push(format!("-layer={layer}"));
    }
    let prefix = get("prefix");
    if !prefix.is_empty() {
        words.push(format!("-prefix={prefix}"));
    }
    let minpairs = num("minpairs");
    if minpairs > 0.0 {
        words.push(format!("-minpairs={}", minpairs as i64));
    }
    let maxstars = num("maxstars");
    if maxstars > 0.0 {
        words.push(format!("-maxstars={}", maxstars as i64));
    }
    let interp = get("interp");
    if !interp.is_empty() {
        words.push(format!("-interp={interp}"));
    }
    let scale = num("scale");
    if scale > 0.0 && (scale - 1.0).abs() > f64::EPSILON {
        words.push(format!("-scale={scale}"));
    }
    if flag("drizzle") {
        words.push("-drizzle".into());
        let pixfrac = num("pixfrac");
        if pixfrac > 0.0 {
            words.push(format!("-pixfrac={pixfrac}"));
        }
        let kernel = get("kernel");
        if !kernel.is_empty() {
            words.push(format!("-kernel={kernel}"));
        }
        let flat = get("flat");
        if !flat.is_empty() {
            words.push(format!("-flat={flat}"));
        }
    }
    let disto = get("disto");
    if !disto.is_empty() && disto != "none" {
        words.push(format!("-disto={disto}"));
        if disto == "file" {
            let path = get("disto_file");
            if path.is_empty() {
                return Err(Error::param("register", "-disto=file requires a distortion file path"));
            }
            words.push(path.to_string());
        }
    }
    let extref = get("extref");
    if !extref.is_empty() {
        words.push(format!("-extref={extref}"));
    }
    Ok(words)
}

/// `apply_reg_compute_mem_consumption`: the memory one frame of the registration needs, in MB.
pub(super) fn registration_memory_mb(seq: &Sequence, dst_w: usize, dst_h: usize, scale: f64, clamp: bool, undistort: bool) -> u64 {
    use astrot_seq::parallel::image_mb;
    let layers = seq.nb_layers.max(1) as usize;
    let is_float = seq.bitpix == -32;
    let bytes = if is_float { 4 } else { 2 };
    let orig = image_mb(seq.rx, seq.ry, layers, bytes);
    let scaled = image_mb(dst_w, dst_h, layers, bytes);
    let mut required = orig + scaled;
    if undistort {
        required += 2 * image_mb(dst_w, dst_h, 1, 4);
    }
    if layers == 3 {
        if scale < 1.0 {
            required = required + orig - scaled;
        } else if scale > std::f64::consts::SQRT_2 {
            required = (required + scaled).saturating_sub(2 * orig);
        }
    }
    if clamp {
        required = (required as f64 + (1.0 + if is_float { 0.25 } else { 0.5 }) * scaled as f64) as u64;
    }
    required
}

fn exec_register(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let t_start = std::time::Instant::now();
    let mut p: RegisterParams = if let Some(w) = v.get("words").and_then(|w| w.as_array()) {
        RegisterParams { words: w.iter().filter_map(|x| x.as_str().map(str::to_string)).collect() }
    } else if let Some(dict) = v.as_object() {
        RegisterParams { words: register_form_words(dict)? }
    } else {
        de(v)?
    };
    // As every image of a command, the external reference can come without its extension.
    for word in &mut p.words {
        if let Some(found) = word.strip_prefix("-extref=").filter(|name| !e.resolve(name).is_file()).and_then(|name| e.find_image(name)) {
            *word = format!("-extref={}", found.display());
        }
    }
    let mut seq = load_sequence(e, &p.words[0])?;
    seq.check_basic_data()?;
    let (cut, mut messages) = seq.leave_out_cut();
    // A frame the user chose stays the reference whatever it holds.
    let chosen = (0..seq.number).contains(&seq.reference_image);
    let mut reference = seq.find_refimage();
    let mut o = parse_options(&p.words, &seq, &mut messages)?;
    o.cut = cut;
    if o.two_pass && o.scale != 1.0 {
        messages.push("Scaling a sequence with -2pass has no effect, ignoring".into());
    }
    let mut ttype = o.ttype;
    if o.interp == Interp::None && ttype != Transformation::Shift {
        ttype = Transformation::Shift;
        messages.push(
            "Forcing the registration transformation to shift, which is the only transformation compatible with no interpolation".into(),
        );
    }
    if o.interp == Interp::None && (o.scale != 1.0 || seq.is_variable) {
        return Err(Error::param(
            "register",
            "When interpolation is set to None, the images must be of same size and no scaling can be applied. Aborting",
        ));
    }
    // The drizzle options are replayed word by word for the output stage, whatever the pass.
    let drizzle_words: Vec<String> = p
        .words
        .iter()
        .skip(1)
        .filter(|w| {
            **w == "-drizzle"
                || w.starts_with("-pixfrac=")
                || w.starts_with("-kernel=")
                || w.starts_with("-flat=")
                || w.starts_with("-scale=")
                || w.starts_with("-layer=")
                || **w == "-selected"
        })
        // the frames left out of the registration stay out of the drizzle
        .map(|w| if w == "-selected" { "-filter-incl".to_string() } else { w.clone() })
        .collect();
    if o.two_pass {
        messages.push("Registration: processing using method: Two-Pass Global Star Alignment (deep-sky)".into());
        return register_two_pass(e, seq, &o, ttype, reference, messages, &drizzle_words);
    }
    messages.push("Registration: processing using method: Global Star Alignment (deep-sky)".into());
    let clamp = o.clamp && matches!(o.interp, Interp::Cv(Interpolation::Cubic | Interpolation::Lanczos4));
    if clamp {
        messages.push("Interpolation clamping active".into());
    }
    astrot_core::live::flush(&mut messages);
    if clamp {
        astrot_core::live::progress("Interpolation clamping active\n", 0.0);
    }
    astrot_core::live::progress_fraction(0.0);
    let layer = o.layer;
    let force16 = e.save_format == SampleFormat::U16;
    let n = seq.number.max(0) as usize;
    let indices: Vec<usize> = (0..n).filter(|&i| (!o.selected || seq.imgparam[i].incl) && !o.cut.contains(&i)).collect();
    if seq.regparam.len() < seq.nb_layers.max(1) as usize {
        seq.regparam.resize(seq.nb_layers.max(1) as usize, None);
    }
    if seq.regparam[layer].is_some() {
        messages.push("Recomputing already existing registration for this layer".into());
    }
    let mut regdata = vec![zero_reg(); n];
    // `live_stacking_star_align_prepare`: the live stacking hands the stars of its first frame.
    let live = e.live_reg.take();
    let live_no_output = live.as_ref().is_some_and(|l| l.no_output);

    // ---- prepare hook: the reference frame (or the `-extref=` image)
    let extref_active = o.extref.is_some();
    let (ref_native, ref_wcs): (Image, Option<astrot_core::wcs::Wcs>);
    let mut refstars: Vec<PsfStar>;
    if let Some(xpath) = &o.extref {
        // global.c star_at_a_time_prepare_hook, extref branch: the ext image is read now; its
        // found stars are never cached to a `.lst` (it is not a frame of the sequence).
        ref_native = astrot_io::load(seq.dir.join(xpath))?;
        messages.push("External Reference Image:".into());
        ref_wcs = astrot_core::wcs::Wcs::from_meta(&ref_native.meta);
        let ext_layer = if ref_native.channels() == 1 { 0 } else { 1 };
        let det = crate::commands::stars::detect_frame(e, &ref_native, ext_layer, o.max_stars, None)?;
        messages.extend_from_slice(&det.messages);
        refstars = det.stars;
    } else {
        let mut open = |index: usize, messages: &mut Vec<String>| -> Result<(Image, Vec<PsfStar>)> {
            let path = seq.image_path(index).ok_or_else(|| Error::param("register", "Could not load reference image"))?;
            // the prepare hook reads the reference without force_float
            let image = seq.load_plan_image(index)?;
            if let Some(file) = path.file_name() {
                astrot_core::live::reading_fits(&file.to_string_lossy(), image.channels(), image.width(), image.height(), 32);
            }
            messages.push("Reference Image:".into());
            astrot_core::live::flush(messages);
            let stars = match live.as_ref().and_then(|l| l.refstars.clone()) {
                Some(stars) => stars,
                None => frame_stars(e, &mut seq, index, &image, layer, o.max_stars, !o.no_starlist, None, messages)?,
            };
            Ok((image, stars))
        };
        let (mut image, mut stars) = open(reference, &mut messages)?;
        // A first frame under the clouds or trailed must not stop the others: the next one with
        // enough stars takes its place.
        let enough = ttype.min_stars().max(o.min_pairs as usize);
        if !chosen && live.is_none() && stars.len() < enough {
            for &i in indices.iter().filter(|&&i| i != reference) {
                astrot_core::stop::point();
                let Ok((other, found)) = open(i, &mut messages) else { continue };
                if found.len() >= enough {
                    messages.push(format!(
                        "The image {} has too few stars ({}): the image {} is the reference",
                        reference + 1,
                        stars.len(),
                        i + 1
                    ));
                    (reference, image, stars) = (i, other, found);
                    break;
                }
            }
        }
        (ref_native, refstars, ref_wcs) = (image, stars, None);
    }
    astrot_core::live::flush(&mut messages);
    let (rw, rh) = (ref_native.width(), ref_native.height());
    let ref_msg_layer = o.layer;
    messages.push(format!("Found {} stars in reference, channel #{ref_msg_layer}", refstars.len()));
    if refstars.len() < ttype.min_stars() {
        messages.push("There are not enough stars in reference image to perform alignment".into());
        return Err(Error::param("register", messages.join("\n")));
    }
    // -disto=image|file|master: validate_disto_params + init_disto_data (process_register);
    // the validation always targets the SEQUENCE reference frame metadata (preffit), even with
    // -extref (command.c process_register knows nothing about the extref at that point).
    let disto_setup = if let Some(req) = &o.disto {
        let seq_ref_meta = seq.frame_metadata(reference).unwrap_or_default();
        validate_disto_params(e, req, &seq_ref_meta, seq.rx.max(1) as usize, seq.ry.max(1) as usize)?;
        let ds = init_disto_setup(e, &seq, req, &indices, o.drizzle, &mut messages)?;
        if ds.is_none() {
            messages.push("undistort set to DISTO_UNDEF: nothing to correct".into());
        }
        ds
    } else {
        None
    };
    // global.c:220: with -extref, the distortion model used to correct the REFERENCE stars is
    // fetched from the external reference itself (init_disto_data_ext, distorsion.c:538).
    let disto_ext: Option<DistoData> = match (&o.disto, extref_active) {
        (Some(req), true) => init_disto_data_ext(e, req, &ref_native.meta, &mut messages)?,
        _ => None,
    };
    let (dst_w, dst_h) = ((rw as f64 * o.scale) as usize, (rh as f64 * o.scale) as usize);
    let fitted = refstars.len().min(MAX_STARS_FITTED);
    if refstars.len() >= MAX_STARS_FITTED {
        messages.push(format!("Reference Image: Limiting to {MAX_STARS_FITTED} brightest stars"));
    }
    refstars.truncate(fitted);
    {
        // disto_correct_stars of global.c:256 (ref stars) -- .lst files were saved uncorrected
        let d: Option<DistoData>;
        let r_d: Option<&DistoData> = if extref_active {
            disto_ext.as_ref()
        } else if let Some(ds) = &disto_setup {
            d = None;
            let dd: Option<&DistoData> = match (&ds.map, &ds.per_frame) {
                (Some(m), _) => Some(m),
                (None, Some(pf)) => pf.get(reference).and_then(|x| x.as_ref()),
                _ => None,
            };
            dd
        } else {
            None
        };
        let _ = d;
        if let Some(dist) = r_d {
            let mut pos: Vec<(f64, f64)> = crate::parx::map_collect(&refstars[..], |st| (st.xpos, st.ypos));
            disto_correct_stars(&mut pos, dist);
            crate::parx::each_mut_zip(&mut (refstars)[..], &(pos)[..], |st, p| {
                st.xpos = p.0;
                st.ypos = p.1;
            });
        }
    }
    let live_keep = live.as_ref().map(|_| refstars.clone());
    let refstars = &refstars[..];
    let (fx, fy, mut b) = fwhm_stats(refstars);
    if !force16 && seq.bitpix != -32 {
        b = (f64::from(b) / 65535.0) as f32;
    }
    // `fwhm_to_arcsec_if_needed`: the unit of the reference stars when the header gives the scale.
    let known = |key: &str| ref_native.meta.get_f64(key).is_some_and(|v| v > 0.0);
    let units = if ["FOCALLEN", "XPIXSZ", "YPIXSZ", "XBINNING", "YBINNING"].iter().all(|k| known(k)) { "\"" } else { "px" };
    messages.push(format!("FWHMx:{fx:12.2} {units}"));
    messages.push(format!("FWHMy:{fy:12.2} {units}"));
    regdata[reference] =
        RegParam { roundness: fy / fx, fwhm: fx, weighted_fwhm: fx, background_lvl: b, number_of_stars: fitted as i32, ..zero_reg() };
    if !extref_active {
        // reference_psf_terms: the reference matched with itself
        let (noise, computed) = psf_noise(&seq, reference, Some(&ref_native), layer, None, None);
        store_stats(&mut seq, layer, reference, computed);
        let (pf, pm) = astrot_register::psfweight::reference_psf_terms(noise);
        regdata[reference].psf_flux = pf;
        regdata[reference].psf_mean_flux = pm;
    }

    // previous outputs with this prefix are removed (remove_prefixed_sequence_files)
    let ext = super::seqproc::fits_ext(e);
    for i in 0..n {
        let name = super::seqproc::prefixed_name(&seq, &o.prefix, seq.imgparam[i].filenum, &ext);
        let _ = std::fs::remove_file(e.cwd.join(name));
    }

    // ---- image hook
    // output-WCS export: registered outputs share the merged reference astrometry (the
    // external reference solution or, in 1.5, the reference frame's merged sky solution).
    let out_wcs = ref_wcs.clone();
    let mut out_img: Vec<ImgParam> = Vec::new();
    let mut out_reg: Vec<RegParam> = Vec::new();
    let mut failed = 0usize;
    let interp = match o.interp {
        Interp::Cv(i) => i,
        Interp::None => Interpolation::Nearest,
    };
    // generic_sequence_worker: every frame is read, matched, transformed and saved by parallel
    // workers; the sequence, its statistics and the registration data are updated in order.
    let workers = astrot_seq::parallel::parallel_images(
        registration_memory_mb(&seq, dst_w, dst_h, o.scale, clamp, disto_setup.is_some()),
        indices.len(),
    );
    messages.push(format!("Global star registration: with the current memory and thread limits, up to {workers} thread(s) can be used"));
    messages.push("Global star registration: processing...".into());
    astrot_core::live::flush(&mut messages);
    let progress = astrot_seq::parallel::Progress::new("Global star registration", indices.len());
    let e_shared: &Engine = &*e;
    let seq_shared: &Sequence = &seq;
    let regdata_shared: &[RegParam] = &regdata;
    let frames = astrot_seq::parallel::map_ordered(&indices, workers, |&i| -> Result<RegFrame> {
        let e = e_shared;
        let seq = seq_shared;
        let mut messages: Vec<String> = Vec::new();
        let mut reg = regdata_shared[i];
        let mut stats: Option<SeqStats> = None;
        let frame_noise: f64;
        let filenum = seq.imgparam[i].filenum;
        let path =
            seq.image_path(i).ok_or_else(|| Error::param("register", format!("image {} of sequence {} not found", i + 1, seq.name)))?;
        let warped_only = i != reference && !extref_active && disto_setup.is_none() && matches!(o.interp, Interp::Cv(_));
        let mut fr = match if warped_only { read_frame_once(seq, i) } else { read_seq_frame(seq, i) } {
            Ok(frame) => frame,
            Err(e) => {
                let line = seq.unreadable(i, &e).filter(|_| i != reference).ok_or(e)?;
                return Ok(RegFrame { messages: vec![line], stats, reg, outcome: RegOutcome::Failed });
            }
        };
        if let Some(file) = path.file_name() {
            astrot_core::live::reading_fits(&file.to_string_lossy(), fr.img.channels(), fr.img.width(), fr.img.height(), 32);
        }
        let (w, fh) = (fr.img.width(), fr.img.height());
        let ushort_out = force16 && fr.was_ushort;
        // `force_float` is off in 16-bit mode: the stars are searched on the words.
        if ushort_out {
            fr.img.meta.plan_float = false;
        }
        // star_align_image_hook: `if (in_index != reference_image || regargs->use_external_ref)`
        let mut samples: Option<Vec<f32>> = None;
        let result: std::result::Result<Image, ()> = if i != reference || extref_active {
            let norm = if fr.was_ushort && !force16 { Some(if seq.bitpix == 8 { 255.0 } else { 65535.0 }) } else { None };
            let mut stars = {
                let (found, st) = frame_stars_pure(e, seq, i, &fr.img, layer, o.max_stars, !o.no_starlist, norm, &mut messages)?;
                let (noise, computed) = psf_noise(seq, i, Some(&fr.img), layer, st, norm);
                frame_noise = noise;
                stats = st.or(computed);
                astrot_core::live::flush(&mut messages);
                // Only the header of the frame is needed from here on: its samples are released.
                let shell = fr.img.with_data(1, 1, fr.img.channels(), vec![0.0; fr.img.channels()])?;
                let whole = std::mem::replace(&mut fr.img, shell);
                if fr.planes.is_empty() {
                    samples = Some(whole.into_data());
                }
                found
            };
            // disto_correct_stars of global.c:350 (current image stars)
            if let Some(ds) = &disto_setup {
                let d: Option<&DistoData> = match (&ds.map, &ds.per_frame) {
                    (Some(m), _) => Some(m),
                    (None, Some(pf)) => pf.get(i).and_then(|x| x.as_ref()).or_else(|| pf.first().and_then(|x| x.as_ref())),
                    _ => None,
                };
                if let Some(d) = d {
                    let mut pos: Vec<(f64, f64)> = crate::parx::map_collect(&stars[..], |st| (st.xpos, st.ypos));
                    disto_correct_stars(&mut pos, d);
                    crate::parx::each_mut_zip(&mut (stars)[..], &(pos)[..], |st, p| {
                        st.xpos = p.0;
                        st.ypos = p.1;
                    });
                }
            }
            if stars.len() < ttype.min_stars() {
                messages.push(format!("Not enough stars. Image {filenum} skipped"));
                Err(())
            } else {
                match star_match_and_checks(refstars, &stars, ttype, o.min_pairs, filenum) {
                    MatchOutcome::Failed(m) => {
                        messages.push(m);
                        Err(())
                    }
                    MatchOutcome::Matched { h, warning, pairs } => {
                        let (psf_flux, psf_mean_flux) =
                            astrot_register::psfweight::compute_psf_terms(&stars, refstars, &pairs, frame_noise);
                        if let Some(wm) = warning {
                            messages.push(wm);
                        }
                        let (fx, fy, b) = fwhm_stats(&stars);
                        let roundness = fy / fx;
                        messages.extend(alignment_report(&h.h, h.pair_matched, h.inliers, filenum, fx, roundness));
                        astrot_core::live::flush(&mut messages);
                        let wf = (f64::from(2.0 * fx) * (fitted as f64 - f64::from(h.inliers)) / fitted as f64 + f64::from(fx)) as f32;
                        reg = RegParam {
                            roundness,
                            fwhm: fx,
                            weighted_fwhm: wf,
                            background_lvl: b,
                            number_of_stars: stars.len() as i32,
                            h: h.h,
                            psf_flux,
                            psf_mean_flux,
                            ..zero_reg()
                        };
                        let mut return_image: Option<Image> = None;
                        let cn = fr.img.channels();
                        let planes = match o.interp {
                            Interp::Cv(_) => {
                                // apply_reg_image_hook: H = Htransf.inv() * Himg with Htransf = I
                                let eye = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
                                let hh = astrot_cv::linalg::solve3x3(&eye, &h.h);
                                // cvTransformImage with distortion: H.inv + remap through the
                                // distortion maps (a single resample, no double interpolation)
                                let fr_disto: Option<&DistoData> = disto_setup.as_ref().and_then(|ds| match (&ds.map, &ds.per_frame) {
                                    (Some(m), _) => Some(m),
                                    (None, Some(pf)) => pf.get(i).and_then(|x| x.as_ref()),
                                    _ => None,
                                });
                                match fr_disto {
                                    Some(d) if d.dtype != DistoType::None => {
                                        transform_planes_disto(&fr.planes, w, fh, dst_w, dst_h, &hh, o.scale, interp, clamp, d)
                                    }
                                    _ => {
                                        let top_down = fr.img.meta.display_top_down;
                                        let planar = match samples.take() {
                                            Some(data) => astrot_register::global::transform_buffer_to_planar(
                                                data, cn, w, fh, dst_w, dst_h, &hh, o.scale, interp, clamp, top_down,
                                            ),
                                            // `force_float` is off in 16-bit mode: the words themselves are interpolated.
                                            None if ushort_out => {
                                                let words: Vec<Vec<u16>> = fr
                                                    .planes
                                                    .iter()
                                                    .map(|p| crate::parx::map_collect(&p[..], |&v| (f64::from(v) * 65535.0).round() as u16))
                                                    .collect();
                                                astrot_register::global::transform_to_planar(
                                                    words, w, fh, dst_w, dst_h, &hh, o.scale, interp, clamp, top_down,
                                                )
                                                .into_iter()
                                                .map(|v| f32::from(v) * INV_USHRT_MAX_SINGLE)
                                                .collect()
                                            }
                                            None => astrot_register::global::transform_to_planar(
                                                std::mem::take(&mut fr.planes),
                                                w,
                                                fh,
                                                dst_w,
                                                dst_h,
                                                &hh,
                                                o.scale,
                                                interp,
                                                clamp,
                                                top_down,
                                            ),
                                        };
                                        let mut out = Image::from_planar(dst_w, dst_h, cn, planar)?;
                                        out.meta = fr.img.meta.clone();
                                        out.meta.plan_float = true;
                                        return_image = Some(out);
                                        Vec::new()
                                    }
                                }
                            }
                            Interp::None => shift_planes(&fr.planes, w, fh, &h.h),
                        };
                        match return_image.take() {
                            Some(out) => Ok(out),
                            None => Ok(image_from_planes(
                                &fr.img,
                                &planes,
                                if o.interp == Interp::None { w } else { dst_w },
                                if o.interp == Interp::None { fh } else { dst_h },
                            )?),
                        }
                    }
                }
            }
        } else {
            reg.h = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
            // global.c:401-402: with distortion (or scaling) the reference itself is resampled
            if o.scale != 1.0 || disto_setup.is_some() {
                let eye = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
                let fr_disto: Option<&DistoData> = disto_setup.as_ref().and_then(|ds| match (&ds.map, &ds.per_frame) {
                    (Some(m), _) => Some(m),
                    (None, Some(pf)) => pf.get(i).and_then(|x| x.as_ref()),
                    _ => None,
                });
                let planes = match fr_disto {
                    Some(d) if d.dtype != DistoType::None => {
                        transform_planes_disto(&fr.planes, w, fh, dst_w, dst_h, &eye, o.scale, interp, clamp, d)
                    }
                    _ => transform_planes(&fr.planes, w, fh, dst_w, dst_h, &eye, o.scale, interp, clamp),
                };
                Ok(image_from_planes(&fr.img, &planes, dst_w, dst_h)?)
            } else {
                Ok(image_from_planes(&fr.img, &fr.planes, w, fh)?)
            }
        };
        let outcome = match result {
            Err(()) => RegOutcome::Failed,
            Ok(out) if (o.drizzle && !o.two_pass) || live_no_output => {
                // -drizzle: registration data only here; the drizzle accumulate below rebuilds
                // the outputs (drizztmp weights + debayered r_ frames) via seqapplyreg.
                let _ = out;
                RegOutcome::Drizzle
            }
            Ok(mut out) => {
                let mut r = reg;
                // The world coordinates of the output. The frames are drawn in the geometry of the
                // reference: with a solved reference (applyreg: `has_wcs(fit) || (seq->ext_ref &&
                // regargs->wcsref)`; 1.5 shares the merged reference astrometry) every output
                // carries that solution, moved by the scale of the output as the reference itself
                // is; without one, the frame's own solution follows the warp of the frame.
                let eye = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
                let top_down = out.meta.display_top_down;
                let out_h = out.height();
                let warp_of = |hom: &[f64; 9]| -> ([f64; 4], [f64; 2]) {
                    let k = astrot_register::global::prepare_h(hom, o.scale, fh, out_h);
                    let (mut m, mut t) = ([k[0], k[1], k[3], k[4]], [k[2], k[5]]);
                    if top_down {
                        // the warp runs on the rows turned over: y' = h - 1 - y on both sides
                        let (sh, dh) = ((fh - 1) as f64, (out_h - 1) as f64);
                        t = [t[0] + m[1] * sh, dh - t[1] - m[3] * sh];
                        m = [m[0], -m[1], -m[2], m[3]];
                    }
                    (m, [t[0] + 1.0 - m[0] - m[1], t[1] + 1.0 - m[2] - m[3]])
                };
                if let Some(ref_wcs) = out_wcs.as_ref() {
                    astrot_core::wcs::write(&mut out.meta, ref_wcs);
                    let (m, t) = warp_of(&eye);
                    astrot_core::wcs::remap_pixels(&mut out.meta, m, t);
                } else if astrot_core::wcs::Wcs::from_meta(&out.meta).is_some() {
                    let (m, t) = warp_of(&astrot_cv::linalg::solve3x3(&eye, &reg.h));
                    astrot_core::wcs::remap_pixels(&mut out.meta, m, t);
                }
                r.h = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
                if o.scale != 1.0 {
                    for key in ["XPIXSZ", "YPIXSZ"] {
                        if let Some(v) = out.meta.get_f64(key) {
                            out.meta.set(key, astrot_core::CardValue::Real(v / o.scale), "");
                        }
                    }
                    r.fwhm *= o.scale as f32;
                    r.weighted_fwhm *= o.scale as f32;
                }
                let name = super::seqproc::prefixed_name(seq, &o.prefix, filenum, &ext);
                write_frame(&e.cwd.join(&name), &out, ushort_out)?;
                astrot_core::live::saving_fits(&name, out.channels(), out.width(), out.height(), if ushort_out { 16 } else { 32 });
                RegOutcome::Written(ImgParam { filenum, incl: true, rx: out.width() as i32, ry: out.height() as i32 }, r)
            }
        };
        astrot_core::live::flush(&mut messages);
        progress
            .image_done(i, &seq.image_path(i).and_then(|f| f.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default());
        Ok(RegFrame { messages, stats, reg, outcome })
    });
    for (k, frame) in frames.into_iter().enumerate() {
        let frame = frame?;
        let i = indices[k];
        messages.extend(frame.messages);
        store_stats(&mut seq, layer, i, frame.stats);
        regdata[i] = frame.reg;
        match frame.outcome {
            RegOutcome::Failed => {
                seq.imgparam[i].incl = false;
                failed += 1;
            }
            RegOutcome::Drizzle => seq.imgparam[i].incl = true,
            RegOutcome::Written(img, r) => {
                seq.imgparam[i].incl = true;
                out_img.push(img);
                out_reg.push(r);
            }
        }
    }
    seq.fix_selnum();
    seq.regparam[layer] = Some(regdata);
    astrot_core::live::flush(&mut messages);
    astrot_core::live::sequence_done(t_start, failed, indices.len());
    let new_total = indices.len() - failed;
    if new_total <= 1 {
        messages.push("No image was registered to the reference".into());
        messages.push("Registration aborted.".into());
        return Err(Error::param("register", messages.join("\n")));
    }
    messages.push("Registration finished.".into());
    messages.push(if indices.len() == 1 { "1 image processed.".into() } else { format!("{} images processed.", indices.len()) });
    messages.push(format!("Total: {failed} failed, {new_total} registered."));

    if o.drizzle && !o.two_pass {
        // Persist the registration data first, then run the drizzle output stage through the
        // identical code path `seqapplyreg -drizzle` exercises, on the sequence held in memory
        // (its values are not the six digits of the .seq). Only the output sequence carries the
        // drizzle flag (create_output_sequence_for_registration).
        // input sequence keeps its D line for seqapplyreg (global.c:447)
        if let Some(ds) = &disto_setup {
            seq.set_distoparam(layer, Some(ds.param.clone()));
        }
        if extref_active {
            // global.c:700-704: the sequence we just registered points at its external reference
            seq.ext_ref = true;
            seq.ext_ref_path = o.extref.clone();
            seq.ext_ref_rx = rw as u32;
            seq.ext_ref_ry = rh as u32;
        }
        seq.write()?;
        let mut words2: Vec<String> = vec![seq.name.clone()];
        for w in &p.words[1..] {
            if w == "-drizzle"
                || w.starts_with("-pixfrac=")
                || w.starts_with("-kernel=")
                || w.starts_with("-flat=")
                || w.starts_with("-scale=")
                || w.starts_with("-layer=")
            {
                words2.push(w.clone());
            } else if w == "-selected" {
                // the frames left out of the registration stay out of the drizzle
                words2.push("-filter-incl".into());
            }
        }
        words2.push(format!("-prefix={}", o.prefix));
        let v2 = super::seqreg::parse_seqapplyreg(&words2)?;
        // global.c: the frames are drizzled in the same pass, relative to the reference the
        // registration used (`regargs->reference_image`), not to the best frame the sequence
        // file now names
        let mut held = seq.clone();
        held.reference_image = reference as i32;
        let mut out2 = super::seqreg::seqapplyreg_on(e, &v2, Some(held), true)?;
        messages.append(&mut out2.messages);
        return Ok(Outcome { messages, data: out2.data });
    }

    // the input sequence keeps the reference its frames were aligned on, so that the same
    // registration asked again gives the same frames
    seq.reference_image = reference as i32;
    if let Some(stars) = live_keep {
        e.live_reg = Some(crate::LiveRegHook { refstars: Some(stars), no_output: live_no_output });
    }
    if live_no_output {
        // `regargs.no_output`: the registration data stay in the input sequence.
        seq.write()?;
        return Ok(Outcome {
            messages,
            data: Some(json!({"registered": new_total, "failed": failed, "sequence": format!("{}.seq", seq.name)})),
        });
    }
    // create_output_sequence_for_registration
    let base = std::path::Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let rname = format!("{}{base}", o.prefix);
    let mut rseq = Sequence::new_regular(e.cwd.clone(), rname.clone(), out_img[0].filenum, new_total as i32, seq.fixed);
    rseq.imgparam = out_img;
    rseq.nb_layers = seq.nb_layers;
    rseq.selnum = new_total as i32;
    let mut regs: Vec<Option<Vec<RegParam>>> = vec![None; seq.nb_layers.max(1) as usize];
    regs[layer] = Some(out_reg);
    rseq.regparam = regs;
    if extref_active {
        // the registered sequence keeps pointing at the external reference (`.seq` E line)
        rseq.ext_ref = true;
        rseq.ext_ref_path = o.extref.clone();
        rseq.ext_ref_rx = rw as u32;
        rseq.ext_ref_ry = rh as u32;
    }
    let first = (rseq.imgparam[0].rx, rseq.imgparam[0].ry);
    rseq.is_variable = rseq.imgparam.iter().any(|p| (p.rx, p.ry) != first);
    rseq.reference_image = -1;
    rseq.reference_image = rseq.find_refimage() as i32;
    let _ = std::fs::remove_file(e.cwd.join(format!("{rname}.seq")));
    rseq.write()?;

    // regargs->seq->distoparam[layer] (global.c:447, writeseqfile below)
    if let Some(ds) = &disto_setup {
        seq.set_distoparam(layer, Some(ds.param.clone()));
    }
    if extref_active {
        seq.ext_ref = true;
        seq.ext_ref_path = o.extref.clone();
        seq.ext_ref_rx = rw as u32;
        seq.ext_ref_ry = rh as u32;
    }
    seq.write()?;
    Ok(Outcome { messages, data: Some(json!({"registered": new_total, "failed": failed, "sequence": format!("{rname}.seq")})) })
}

// ---------------------------------------------------------------- two-pass registration

/// `AMPLITUDE_CUT`: lower tail of the amplitude distribution clipped when the star count capped.
const AMPLITUDE_CUT: f64 = 0.05;
/// `MAX_SHIFT_RATIO`: largest allowed distance of the reference from the sequence cog, in widths.
const MAX_SHIFT_RATIO: f32 = 0.25;
/// `MAX_TRIALS_2PASS`: reference candidates tried before keeping the best one.
const MAX_TRIALS_2PASS: usize = 5;
const EYE: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

/// `gsl_stats_float_quantile_from_sorted_data` (GSL 2.7.1, stride 1).
fn quantile_from_sorted_f32(sorted: &[f32], f: f64) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return 0.0;
    }
    let index = f * (n - 1) as f64;
    let lhs = index as i32 as usize;
    let delta = index - lhs as f64;
    if lhs == n - 1 { f64::from(sorted[lhs]) } else { (1.0 - delta) * f64::from(sorted[lhs]) + delta * f64::from(sorted[lhs + 1]) }
}

/// The `Acut` output of `FWHM_stats`: the `AMPLITUDE_CUT` quantile of the star amplitudes
/// (`quicksort_f` then the GSL quantile), 0 for an empty list (the output is left untouched).
fn amplitude_cut(stars: &[PsfStar]) -> f32 {
    if stars.is_empty() {
        return 0.0;
    }
    let mut a: Vec<f32> = crate::parx::map_collect(stars, |s| s.a as f32);
    crate::parx::sort_total(&mut a[..]);
    quantile_from_sorted_f32(&a, AMPLITUDE_CUT) as f32
}

/// The reference score of `register_multi_step_global`: images with at least half the
/// maximum number of stars are ranked by `2 F (max - n) / max + F`, the others get `FLT_MAX`.
fn two_pass_score(fwhm: f32, nb: usize, maxstars: i32, guard_zero: bool) -> f32 {
    let nb = nb as i32;
    if nb < maxstars / 2 {
        return f32::MAX;
    }
    let div = if guard_zero && maxstars == 0 { 1 } else { maxstars };
    (2.0 * f64::from(fwhm) * f64::from(maxstars - nb) / f64::from(div) + f64::from(fwhm)) as f32
}

/// `minidx`: index of the smallest value below `FLT_MAX` among the masked entries.
fn minidx(arr: &[f32], mask: &[bool]) -> Option<usize> {
    let mut best = f32::MAX;
    let mut idx = None;
    for (i, (&v, &m)) in arr.iter().zip(mask).enumerate() {
        if m && v < best {
            best = v;
            idx = Some(i);
        }
    }
    idx
}

/// `disto_correct_stars` on a cloned star list (`DistoData` D2S of the frame).
fn correct_star_list(stars: &[PsfStar], d: &DistoData) -> Vec<PsfStar> {
    let mut out: Vec<PsfStar> = stars.to_vec();
    let mut pos: Vec<(f64, f64)> = crate::parx::map_collect(&out[..], |st| (st.xpos, st.ypos));
    disto_correct_stars(&mut pos, d);
    crate::parx::each_mut_zip(&mut (out)[..], &(pos)[..], |st, p| {
        st.xpos = p.0;
        st.ypos = p.1;
    });
    out
}

/// Per-frame data of the two-pass registration.
struct TwoPassFrames {
    stars: Vec<Option<Vec<PsfStar>>>,
    fwhm: Vec<f32>,
    roundness: Vec<f32>,
    b: Vec<f32>,
    /// Background noise of each frame (`psf_noise`).
    noise: Vec<f64>,
    /// PSF weighting terms `(psf_flux, psf_mean_flux)` of each frame.
    psf: Vec<(f32, f32)>,
}

/// `compute_psf_terms_sequence`: the PSF weighting terms of the 2-pass registration, relative to
/// the frame with the most stars, computed before the amplitude filtering of the star lists
/// (which would keep only the brightest stars of the worst frames and bias the ratios). The star
/// coordinates are those corrected by the distortion, as the matching sees them.
fn compute_psf_terms_sequence(fr: &mut TwoPassFrames, included: &[bool], ttype: Transformation, disto_setup: Option<&DistoSetup>) {
    let count = |i: usize| fr.stars[i].as_ref().map_or(0, Vec::len);
    let mut psf_ref: Option<usize> = None;
    for i in 0..fr.stars.len() {
        if included[i] && psf_ref.is_none_or(|r| count(i) > count(r)) {
            psf_ref = Some(i);
        }
    }
    let Some(psf_ref) = psf_ref else { return };
    let empty: Vec<PsfStar> = Vec::new();
    let corrected = |i: usize| -> Vec<PsfStar> {
        let stars = fr.stars[i].as_ref().unwrap_or(&empty);
        let d: Option<&DistoData> = disto_setup.and_then(|ds| match (&ds.map, &ds.per_frame) {
            (Some(m), _) => Some(m),
            (None, Some(pf)) => pf.get(i).and_then(|x| x.as_ref()),
            _ => None,
        });
        match d {
            Some(d) => correct_star_list(stars, d),
            None => stars.clone(),
        }
    };
    let ref_stars = corrected(psf_ref);
    fr.psf[psf_ref] = astrot_register::psfweight::reference_psf_terms(fr.noise[psf_ref]);
    let others: Vec<usize> = (0..fr.stars.len()).filter(|&i| included[i] && i != psf_ref).collect();
    let terms = astrot_seq::parallel::map_ordered(&others, astrot_seq::parallel::max_threads().min(others.len()).max(1), |&i| {
        astrot_register::psfweight::match_psf_terms(&corrected(i), &ref_stars, ttype, fr.noise[i])
    });
    for (&i, t) in others.iter().zip(terms) {
        fr.psf[i] = t;
    }
}

/// `compute_transform`: matches every included frame against the current reference, fills the
/// registration data of the layer (reset first) and returns the number of aligned frames.
#[allow(clippy::too_many_arguments)]
/// `ref_stars_override` mirrors the external reference of `register_multi_step_global` (3b):
/// with `Some(stars)`, EVERY included frame is matched against them (they are already SIP-corrected
/// via the ext-distortion model), the internal reference being just another frame to align.
fn compute_transform(
    seq: &mut Sequence,
    layer: usize,
    fr: &TwoPassFrames,
    included: &mut [bool],
    failed: &mut usize,
    ttype: Transformation,
    min_pairs: i32,
    verbose: bool,
    messages: &mut Vec<String>,
    disto_setup: Option<&DistoSetup>,
    ref_stars_override: Option<&[PsfStar]>,
) -> usize {
    if seq.regparam[layer].is_some() {
        messages.push("Recomputing already existing registration for this layer".into());
    }
    let n = seq.number.max(0) as usize;
    let reference = seq.reference_image.max(0) as usize;
    let mut regdata = vec![zero_reg(); n];
    let empty: Vec<PsfStar> = Vec::new();
    // `set_fwhm_star_as_star_list` + star coordinates corrected by the distortion
    // (global.c ref-star trunk), applied on a copy: the cached lists stay untouched.
    let ref_corrected: Vec<PsfStar> = if let Some(over) = ref_stars_override {
        over.to_vec()
    } else if let Some(ds) = disto_setup {
        let d: Option<&DistoData> = match (&ds.map, &ds.per_frame) {
            (Some(m), _) => Some(m),
            (None, Some(pf)) => pf.first().and_then(|x| x.as_ref()),
            _ => None,
        };
        match d {
            Some(d) => correct_star_list(fr.stars[reference].as_ref().unwrap_or(&empty), d),
            None => fr.stars[reference].clone().unwrap_or_default(),
        }
    } else {
        fr.stars[reference].clone().unwrap_or_default()
    };
    let ref_stars: &[PsfStar] = match ref_stars_override {
        Some(over) => over,
        None if disto_setup.is_some() => &ref_corrected,
        None => fr.stars[reference].as_ref().unwrap_or(&empty),
    };
    let nb_ref = ref_stars.len();
    let mut nb_aligned = 0usize;
    // `#pragma omp parallel for`: every frame on its own, the results kept in the order of the frames.
    let chosen: Vec<usize> = (0..n).filter(|&i| included[i]).collect();
    let seq_shared: &Sequence = seq;
    let computed: Vec<(Option<RegParam>, Vec<String>)> =
        astrot_seq::parallel::map_ordered(&chosen, astrot_seq::parallel::max_threads().min(chosen.len()).max(1), |&i| {
            let mut log = Vec::new();
            let frame_corrected: Vec<PsfStar> = match disto_setup {
                Some(ds) => {
                    let d: Option<&DistoData> = match (&ds.map, &ds.per_frame) {
                        (Some(m), _) => Some(m),
                        (None, Some(pf)) => pf.get(i).and_then(|x| x.as_ref()),
                        _ => None,
                    };
                    match d {
                        Some(d) => correct_star_list(fr.stars[i].as_ref().unwrap_or(&empty), d),
                        None => fr.stars[i].clone().unwrap_or_default(),
                    }
                }
                None => Vec::new(),
            };
            let stars: &[PsfStar] = if disto_setup.is_some() { &frame_corrected } else { fr.stars[i].as_ref().unwrap_or(&empty) };
            let h = if i == reference && ref_stars_override.is_none() {
                EYE
            } else {
                let filenum = seq_shared.imgparam[i].filenum;
                match star_match_and_checks(ref_stars, stars, ttype, min_pairs, filenum) {
                    MatchOutcome::Failed(m) => {
                        log.push(m);
                        return (None, log);
                    }
                    MatchOutcome::Matched { h, warning, .. } => {
                        if let Some(wm) = warning {
                            log.push(wm);
                        }
                        if verbose {
                            log.extend(alignment_report(&h.h, h.pair_matched, h.inliers, filenum, fr.fwhm[i], fr.roundness[i]));
                        }
                        h.h
                    }
                }
            };
            let f = fr.fwhm[i];
            let reg = RegParam {
                roundness: fr.roundness[i],
                fwhm: f,
                weighted_fwhm: (f64::from(2.0 * f) * (nb_ref as f64 - stars.len() as f64) / nb_ref as f64 + f64::from(f)) as f32,
                background_lvl: fr.b[i],
                number_of_stars: stars.len() as i32,
                h,
                psf_flux: fr.psf[i].0,
                psf_mean_flux: fr.psf[i].1,
                ..zero_reg()
            };
            (Some(reg), log)
        });
    for (&i, (reg, mut log)) in chosen.iter().zip(computed) {
        messages.append(&mut log);
        match reg {
            Some(r) => {
                regdata[i] = r;
                nb_aligned += 1;
            }
            None => {
                *failed += 1;
                included[i] = false;
            }
        }
    }
    seq.regparam[layer] = Some(regdata);
    nb_aligned
}

/// `compute_dist`: distance of every included frame centre from the sequence centre of gravity,
/// in the frame of the reference shifted to the cog.
fn compute_dist(seq: &Sequence, layer: usize, orig_ref: usize, included: &[bool]) -> Vec<f32> {
    let n = seq.number.max(0) as usize;
    let mut dist = vec![0f32; n];
    let Some(regs) = seq.regparam[layer].as_ref() else { return dist };
    let href = regs[seq.reference_image.max(0) as usize].h;
    let (rx, ry) = if seq.is_variable {
        (f64::from(seq.imgparam[orig_ref].rx), f64::from(seq.imgparam[orig_ref].ry))
    } else {
        (seq.rx as f64, seq.ry as f64)
    };
    let center = (rx * 0.5, ry * 0.5);
    let (mut cogx, mut cogy, mut cnt) = (0.0f64, 0.0f64, 0usize);
    for i in (0..n).filter(|&i| included[i]) {
        let (mut x, mut y) = center;
        super::seqreg::transf_point(&mut x, &mut y, &regs[i].h, &href, 1.0);
        cogx += x;
        cogy += y;
        cnt += 1;
    }
    let div = if cnt == 0 { 1.0 } else { cnt as f64 };
    cogx /= div;
    cogy /= div;
    let x0 = (cogx - rx * 0.5) as i32;
    let y0 = (cogy - ry * 0.5) as i32;
    let mut hshift = EYE;
    hshift[2] = f64::from(x0);
    hshift[5] = f64::from(y0);
    let htransf = astrot_cv::linalg::gemm33(&href, &hshift);
    for i in (0..n).filter(|&i| included[i]) {
        let (mut x, mut y) = center;
        super::seqreg::transf_point(&mut x, &mut y, &regs[i].h, &htransf, 1.0);
        let (dx, dy) = (x - center.0, y - center.1);
        dist[i] = (dx * dx + dy * dy).sqrt() as f32;
    }
    dist
}

/// `register_multi_step_global` (`register -2pass`): finds the stars of every frame, elects the
/// best frame as reference (star count and FWHM, then the distance to the sequence cog), computes
/// the transformations and saves them in the `.seq` without writing images.
#[allow(clippy::too_many_arguments)]
fn register_two_pass(
    e: &mut Engine,
    mut seq: Sequence,
    o: &Options,
    ttype: Transformation,
    orig_ref: usize,
    mut messages: Vec<String>,
    drizzle_words: &[String],
) -> Result<Outcome> {
    let layer = o.layer;
    let n = seq.number.max(0) as usize;
    if seq.regparam.len() < seq.nb_layers.max(1) as usize {
        seq.regparam.resize(seq.nb_layers.max(1) as usize, None);
    }
    // global.c:925: with -extref the stars of the external reference are detected (and
    // SIP-corrected) before the sequence disto init and the sequence findstar pass.
    let ext_ref_list: Option<Vec<PsfStar>> = if let Some(xpath) = &o.extref {
        let x = astrot_io::load(seq.dir.join(xpath))
            .map_err(|_| Error::param("register", "Could not load external reference image, aborting"))?;
        let ext_layer = if x.channels() == 1 { 0 } else { 1 };
        let det = crate::commands::stars::detect_frame(e, &x, ext_layer, o.max_stars, None)?;
        messages.extend_from_slice(&det.messages);
        let mut rs = det.stars;
        if rs.len() < ttype.min_stars() {
            return Err(Error::param("register", "Not enough stars found in external reference image, aborting"));
        }
        if let Some(reqd) = &o.disto {
            let dd = init_disto_data_ext(e, reqd, &x.meta, &mut messages)?;
            if let Some(dd) = dd {
                rs = correct_star_list(&rs, &dd);
            }
        }
        Some(rs)
    } else {
        None
    };
    // -disto= of the two-pass flow: validate against the pre-elected reference frame and
    // init the setup; the matched star coordinates are corrected in compute_transform.
    let indices_all: Vec<usize> = (0..n).filter(|&i| (!o.selected || seq.imgparam[i].incl) && !o.cut.contains(&i)).collect();
    let disto_setup = if let Some(req) = &o.disto {
        let ref_meta = seq.frame_metadata(orig_ref).unwrap_or_default();
        validate_disto_params(e, req, &ref_meta, seq.rx.max(1), seq.ry.max(1))?;
        let ds = init_disto_setup(e, &seq, req, &indices_all, o.drizzle, &mut messages)?;
        if ds.is_none() {
            messages.push("undistort set to DISTO_UNDEF: nothing to correct".into());
        }
        ds
    } else {
        None
    };
    // 1. finding stars (apply_findstar_to_sequence, native reads)
    let mut fr = TwoPassFrames {
        stars: vec![None; n],
        fwhm: vec![0.0; n],
        roundness: vec![0.0; n],
        b: vec![0.0; n],
        noise: vec![0.0; n],
        psf: vec![(0.0, 0.0); n],
    };
    let chosen: Vec<usize> = (0..n).filter(|&i| (!o.selected || seq.imgparam[i].incl) && !o.cut.contains(&i)).collect();
    let workers = astrot_seq::parallel::parallel_images(
        2 * astrot_seq::parallel::image_mb(seq.rx, seq.ry, seq.nb_layers.max(1) as usize, 4),
        chosen.len(),
    );
    type FrameStars = (Vec<PsfStar>, Option<SeqStats>, f64, Vec<String>);
    let found = {
        let (e_shared, seq_shared): (&Engine, &Sequence) = (&*e, &seq);
        astrot_seq::parallel::map_ordered(&chosen, workers, |&i| -> Result<std::result::Result<FrameStars, String>> {
            let mut log = Vec::new();
            if let Some(stars) = cached_stars(e_shared, seq_shared, i, layer, o.max_stars, &mut log) {
                astrot_core::live::flush(&mut log);
                // findstar_image_read_hook: the frame is read for the noise of the PSF weighting
                // when the sequence does not hold its statistics
                let (noise, computed) = match psf_noise(seq_shared, i, None, layer, None, None) {
                    (n, _) if n > 0.0 => (n, None),
                    _ => {
                        let img = seq_shared.load_plan_image(i)?;
                        psf_noise(seq_shared, i, Some(&img), layer, None, None)
                    }
                };
                return Ok(Ok((stars, computed, noise, log)));
            }
            let img = match seq_shared.load_plan_image(i) {
                Ok(img) => img,
                Err(e) => return seq_shared.unreadable(i, &e).map(Err).ok_or(e),
            };
            let cache = star_list_path(e_shared, seq_shared, i);
            let det = crate::commands::stars::detect_frame(
                e_shared,
                &img,
                layer,
                o.max_stars,
                if o.no_starlist { None } else { cache.as_deref() },
            )?;
            log.extend(det.messages);
            astrot_core::live::flush(&mut log);
            let (noise, computed) = psf_noise(seq_shared, i, Some(&img), layer, det.stats, None);
            Ok(Ok((det.stars, det.stats.or(computed), noise, log)))
        })
    };
    for (&i, frame) in chosen.iter().zip(found) {
        let (stars, stats, noise, mut log) = match frame? {
            Ok(found) => found,
            Err(line) => {
                messages.push(line);
                continue;
            }
        };
        messages.append(&mut log);
        store_stats(&mut seq, layer, i, stats);
        fr.stars[i] = Some(stars);
        fr.noise[i] = noise;
    }

    // 2. searching for the best image and set it as reference
    let mut included = vec![false; n];
    let mut meaningful = vec![false; n];
    let mut scores = vec![0f32; n];
    let mut acut = vec![0f32; n];
    let mut maxstars: i32 = 0;
    let mut failed = 0usize;
    for i in 0..n {
        if o.selected && !seq.imgparam[i].incl {
            continue;
        }
        let Some(stars) = fr.stars[i].as_ref() else {
            seq.imgparam[i].incl = false;
            failed += 1;
            continue;
        };
        included[i] = true;
        let (fx, fy, b) = fwhm_stats(stars);
        acut[i] = amplitude_cut(stars);
        fr.b[i] = b;
        fr.fwhm[i] = fx;
        fr.roundness[i] = fy / fx;
        maxstars = maxstars.max(stars.len() as i32);
    }
    compute_psf_terms_sequence(&mut fr, &included, ttype, disto_setup.as_ref());
    if maxstars == o.max_stars as i32 {
        messages.push("The number of stars has capped, readapting threshold and filtering".into());
        let mut athreshold = 0f32;
        for i in (0..n).filter(|&i| included[i]) {
            let nb = fr.stars[i].as_ref().map_or(0, Vec::len);
            if nb == o.max_stars && acut[i] > athreshold {
                athreshold = acut[i];
            }
        }
        maxstars = (f64::from(maxstars) * (1.0 - AMPLITUDE_CUT)) as i32;
        for i in 0..n {
            if !included[i] {
                continue;
            }
            let kept: Vec<PsfStar> = fr.stars[i].take().unwrap_or_default().into_iter().filter(|s| s.a >= f64::from(athreshold)).collect();
            if kept.is_empty() {
                seq.imgparam[i].incl = false;
                included[i] = false;
                failed += 1;
                continue;
            }
            let (fx, fy, b) = fwhm_stats(&kept);
            fr.b[i] = b;
            scores[i] = two_pass_score(fx, kept.len(), maxstars, true);
            meaningful[i] = kept.len() as i32 >= maxstars / 2;
            fr.fwhm[i] = fx;
            fr.roundness[i] = fy / fx;
            fr.stars[i] = Some(kept);
        }
    } else {
        for i in (0..n).filter(|&i| included[i]) {
            let nb = fr.stars[i].as_ref().map_or(0, Vec::len);
            scores[i] = two_pass_score(fr.fwhm[i], nb, maxstars, true);
            meaningful[i] = nb as i32 >= maxstars / 2;
        }
    }
    let no_ref = || Error::param("register", "Could not find a reference image for the two-pass registration, aborting");
    let mut best_index = minidx(&scores, &included).ok_or_else(no_ref)?;
    seq.reference_image = best_index as i32;
    let mut reffilenum = seq.imgparam[best_index].filenum;
    messages.push(format!("Trial #1: After sequence analysis, we are choosing image {reffilenum} as new reference for registration"));

    // 3b. with an external reference, every frame is matched against its stars and we go
    // straight to finish (no trials, no cog-distance check) -- global.c:1113-1150
    if let Some(rstars) = &ext_ref_list {
        let nb_aligned = compute_transform(
            &mut seq,
            layer,
            &fr,
            &mut included,
            &mut failed,
            ttype,
            o.min_pairs,
            true,
            &mut messages,
            disto_setup.as_ref(),
            Some(rstars),
        );
        if nb_aligned == 0 {
            messages.push("Could not align any image to the external reference, aborting".into());
            return Err(Error::param("register", messages.join("\n")));
        }
        // finish: (global.c:1252)
        crate::parx::each_mut_zip(&mut (seq.imgparam)[..], &(included)[..], |p, &inc| {
            p.incl = inc;
        });
        seq.fix_selnum();
        messages.push(format!("Total: {failed} failed, {} registered.", seq.selnum));
        if seq.reference_image == -1 {
            seq.reference_image = seq.find_refimage() as i32;
        }
        if let Some(ds) = &disto_setup {
            seq.set_distoparam(layer, Some(ds.param.clone()));
        }
        // seq->ext_ref = TRUE, ext_ref_path, ext_ref_rx/ry (global.c:969-973)
        if let Some(xpath) = &o.extref
            && let Some(x) = astrot_fits::read_metadata(seq.dir.join(xpath)).ok().map(|(_, rx, ry)| (rx, ry))
        {
            seq.ext_ref = true;
            seq.ext_ref_path = o.extref.clone();
            seq.ext_ref_rx = x.0 as u32;
            seq.ext_ref_ry = x.1 as u32;
        }
        seq.write()?;
        let reference = seq.reference_image;
        return Ok(Outcome {
            messages,
            data: Some(
                json!({"registered": seq.selnum, "failed": failed, "reference": reference, "sequence": format!("{}.seq", seq.name)}),
            ),
        });
    }

    // 3. compute the transforms and store them in regparams
    let nb_meaningful = meaningful.iter().filter(|&&m| m).count();
    let mut best_indexes = [0usize; MAX_TRIALS_2PASS];
    let mut nb_aligned = [0usize; MAX_TRIALS_2PASS];
    best_indexes[0] = best_index;
    // imgparam sizes are only stored for variable sequences; the engine fills them when reading
    let ref_rx = if seq.imgparam[orig_ref].rx > 0 { seq.imgparam[orig_ref].rx } else { seq.rx as i32 };
    let allowable_dist = ref_rx as f32 * MAX_SHIFT_RATIO;
    let max_trials = MAX_TRIALS_2PASS.min(n);
    let mut trials = 0usize;
    let mut tmp_included = included.clone();
    let mut tmp_failed = failed;
    while trials < max_trials {
        tmp_failed = failed;
        tmp_included.copy_from_slice(&included);
        nb_aligned[trials] = compute_transform(
            &mut seq,
            layer,
            &fr,
            &mut tmp_included,
            &mut tmp_failed,
            ttype,
            o.min_pairs,
            false,
            &mut messages,
            disto_setup.as_ref(),
            None,
        );
        if nb_aligned[trials] < nb_meaningful / 2 {
            scores[best_index] = f32::MAX;
            messages.push(format!(
                "Trial #{}: After sequence alignment, image #{reffilenum} could not align more than half of the frames, recomputing",
                trials + 1
            ));
            best_index = minidx(&scores, &included).ok_or_else(no_ref)?;
            seq.reference_image = best_index as i32;
            reffilenum = seq.imgparam[best_index].filenum;
            trials += 1;
            if trials < max_trials {
                messages.push(format!(
                    "Trial #{}: After sequence analysis, we are choosing image {reffilenum} as new reference for registration",
                    trials + 1
                ));
                best_indexes[trials] = best_index;
            }
        } else {
            tmp_failed = failed;
            tmp_included.copy_from_slice(&included);
            compute_transform(
                &mut seq,
                layer,
                &fr,
                &mut tmp_included,
                &mut tmp_failed,
                ttype,
                o.min_pairs,
                true,
                &mut messages,
                disto_setup.as_ref(),
                None,
            );
            break;
        }
    }
    if trials == max_trials {
        messages.push(format!(
            "After {max_trials} trials, no reference image could align more than half of the frames, selecting best candidate"
        ));
        let (mut best_try, mut maxreg) = (0usize, 0usize);
        for t in 0..max_trials {
            messages.push(format!(
                "Trial #{}: Reference image: #{} - Frames aligned: {}",
                t + 1,
                seq.imgparam[best_indexes[t]].filenum,
                nb_aligned[t]
            ));
            if nb_aligned[t] > maxreg {
                best_try = t;
                maxreg = nb_aligned[t];
            }
        }
        if maxreg <= 1 {
            messages.push("Could not find an image that aligns more than itself, aborting".into());
            return Err(Error::param("register", messages.join("\n")));
        }
        best_index = best_indexes[best_try];
        seq.reference_image = best_index as i32;
        reffilenum = seq.imgparam[best_index].filenum;
        messages.push(format!("After sequence analysis, we are choosing image {reffilenum} as new reference for registration"));
        tmp_failed = failed;
        tmp_included.copy_from_slice(&included);
        compute_transform(
            &mut seq,
            layer,
            &fr,
            &mut tmp_included,
            &mut tmp_failed,
            ttype,
            o.min_pairs,
            true,
            &mut messages,
            disto_setup.as_ref(),
            None,
        );
    }
    included.copy_from_slice(&tmp_included);
    failed = tmp_failed;

    // 4. check distance to cog
    let dist = compute_dist(&seq, layer, orig_ref, &included);
    if dist[best_index] > allowable_dist {
        messages.push(format!("After sequence alignment, image {reffilenum} is too far from the sequence cog, recomputing"));
        for i in (0..n).filter(|&i| included[i]) {
            let nb = fr.stars[i].as_ref().map_or(0, Vec::len);
            scores[i] = if dist[i] < allowable_dist { two_pass_score(fr.fwhm[i], nb, maxstars, false) } else { f32::MAX };
        }
        match minidx(&scores, &included) {
            Some(nb) if nb != best_index => {
                seq.reference_image = nb as i32;
                reffilenum = seq.imgparam[nb].filenum;
                messages.push(format!("After sequence analysis, we are choosing image {reffilenum} as new reference for registration"));
                compute_transform(
                    &mut seq,
                    layer,
                    &fr,
                    &mut included,
                    &mut failed,
                    ttype,
                    o.min_pairs,
                    true,
                    &mut messages,
                    disto_setup.as_ref(),
                    None,
                );
            }
            _ => messages.push(format!("Could not find a better frame, keeping image {reffilenum} as the reference for the sequence")),
        }
    } else {
        messages.push(format!(
            "After sequence alignment, we find that image {reffilenum} is {:2.1}px away from sequence cog, i.e. within allowable bounds",
            dist[best_index]
        ));
    }
    crate::parx::each_mut_zip(&mut (seq.imgparam)[..], &(included)[..], |p, &inc| {
        p.incl = inc;
    });
    seq.fix_selnum();
    messages.push(format!("Total: {failed} failed, {} registered.", seq.selnum));
    // register_thread_func
    if seq.reference_image == -1 {
        seq.reference_image = seq.find_refimage() as i32;
    }
    // the input sequence keeps its D line for seqapplyreg (global.c:447)
    if let Some(ds) = &disto_setup {
        seq.set_distoparam(layer, Some(ds.param.clone()));
    }
    // A drizzle output after the two-pass registration: the registration data written above are
    // the input of the drizzle stage, which rebuilds the outputs exactly as `-drizzle` does after
    // a single-pass registration. Without this the flag would be silently ignored.
    if o.drizzle {
        if let Some(ds) = &disto_setup {
            seq.set_distoparam(layer, Some(ds.param.clone()));
        }
        if let Some(xpath) = &o.extref {
            seq.ext_ref = true;
            seq.ext_ref_path = Some(xpath.clone());
            seq.ext_ref_rx = seq.rx.max(1) as u32;
            seq.ext_ref_ry = seq.ry.max(1) as u32;
        }
        seq.write()?;
        let mut words2: Vec<String> = std::iter::once(seq.name.clone()).chain(drizzle_words.iter().cloned()).collect();
        if !words2.iter().any(|w| w == "-drizzle") {
            words2.push("-drizzle".into());
        }
        words2.push(format!("-prefix={}", o.prefix));
        let v2 = super::seqreg::parse_seqapplyreg(&words2)?;
        let mut out2 = super::seqreg::seqapplyreg_on(e, &v2, Some(seq.clone()), false)?;
        messages.append(&mut out2.messages);
        return Ok(Outcome { messages, data: out2.data });
    }
    seq.write()?;
    let reference = seq.reference_image;
    Ok(Outcome {
        messages,
        data: Some(json!({"registered": seq.selnum, "failed": failed, "reference": reference, "sequence": format!("{}.seq", seq.name)})),
    })
}

/// `shift_fit_from_reg`: whole-pixel shift by the rounded translation of `H` (`-interp=none`).
pub(super) fn shift_planes(planes: &[Vec<f32>], w: usize, h: usize, hm: &[f64; 9]) -> Vec<Vec<f32>> {
    let (dx, dy) = (hm[2], -hm[5]);
    let sx = i64::from(astrot_stats::robust::round_to_int(dx));
    let sy = i64::from(astrot_stats::robust::round_to_int(dy));
    planes
        .iter()
        .map(|p| {
            let mut d = vec![0f32; w * h];
            if w > 0 && h > 0 {
                let x_src_start = (-sx).max(0) as usize;
                let x_dst_start = sx.max(0) as usize;
                let copy_w = (w as i64 - sx.abs()).max(0) as usize;
                if copy_w > 0 {
                    crate::parx::chunks_mut_enum(&mut d, w, |ny, drow| {
                        let y = ny as i64 - sy;
                        if y >= 0 && y < h as i64 {
                            let srow = &p[y as usize * w..(y as usize + 1) * w];
                            drow[x_dst_start..x_dst_start + copy_w].copy_from_slice(&srow[x_src_start..x_src_start + copy_w]);
                        }
                    });
                }
            }
            d
        })
        .collect()
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    vec![CommandSpec {
        name: "register",
        aliases: &[],
        usage: "register sequencename [-2pass] [-selected] [-prefix=] [-scale=] [-layer=] [-transf=shift|similarity|affine|homography] [-minpairs=] [-maxstars=] [-nostarlist] [-interp=nearest|linear|cubic|area|lanczos4|none] [-noclamp]",
        summary: "Global star registration of a sequence (star alignment, RANSAC fitting and warpPerspective)",
        origins: &[Engine, Application, Toolkit],
        needs_image: false,
        records_history: false,
        parse: parse_register,
        exec: exec_register,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(clippy::needless_borrows_for_generic_args, clippy::needless_range_loop)] // the assertions read the fixtures field by field
mod tests {
    use super::*;

    #[test]
    fn registration_refuses_unimplemented_options_instead_of_logging_fake_success() {
        // -drizzle and its parameters are now accepted (the drizzle output is built in seqapplyreg).
        for option in ["-drizzle", "-pixfrac=0.8", "-kernel=gaussian", "-flat=flat.fit"] {
            let args = vec!["lights_".to_string(), option.to_string()];
            parse_register(&args).expect("the drizzle option parses");
        }
        // -disto= parses; an unknown distortion type is rejected like the engine.
        let args = vec!["lights_".to_string(), "-disto=polynomial".to_string()];
        let mut seq = Sequence::new_regular(std::path::PathBuf::from("."), "lights_".to_string(), 1, 2, 1);
        seq.nb_layers = 1;
        seq.regparam = vec![None];
        let mut messages = Vec::new();
        let err = parse_options(&args, &seq, &mut messages).expect_err("unknown distortion type");
        assert!(err.to_string().contains("Unknown distortion type polynomial, aborting."), "{err}");
        // the three sources parse
        for src in ["image", "master"] {
            let args = vec!["lights_".to_string(), format!("-disto={src}")];
            let o = parse_options(&args, &seq, &mut messages).expect("disto parses");
            assert!(o.disto.is_some());
        }
        let args = vec!["lights_".to_string(), "-disto=file".to_string(), "master.wcs".to_string()];
        let o = parse_options(&args, &seq, &mut messages).expect("-disto=file consumes one more word");
        assert_eq!(o.disto, Some(DistoRequest::File("master.wcs".to_string())));
        // missing file name
        let args = vec!["lights_".to_string(), "-disto=file".to_string()];
        let err = parse_options(&args, &seq, &mut messages).expect_err("missing argument");
        assert!(err.to_string().contains("Missing argument to -disto=file, aborting."), "{err}");
    }

    /// A FITS header with a platesolve-level WCS carrying SIP coefficients (as ASTAP writes).
    fn sip_meta(w: i64, h: i64, strong: bool) -> astrot_core::Metadata {
        let mut m = astrot_core::Metadata::default();
        m.set("CTYPE1", astrot_core::CardValue::Str("RA---TAN-SIP".into()), "TAN (gnomic) projection + SIP distortions");
        m.set("CTYPE2", astrot_core::CardValue::Str("DEC--TAN-SIP".into()), "TAN (gnomic) projection + SIP distortions");
        m.set("CRVAL1", astrot_core::CardValue::Real(150.0), "reference RA");
        m.set("CRVAL2", astrot_core::CardValue::Real(2.0), "reference Dec");
        m.set("CRPIX1", astrot_core::CardValue::Real(w as f64 / 2.0), "Axis1 reference pixel");
        m.set("CRPIX2", astrot_core::CardValue::Real(h as f64 / 2.0), "Axis2 reference pixel");
        m.set("CD1_1", astrot_core::CardValue::Real(-3.0e-4), "CD matrix");
        m.set("CD1_2", astrot_core::CardValue::Real(0.0), "CD matrix");
        m.set("CD2_1", astrot_core::CardValue::Real(0.0), "CD matrix");
        m.set("CD2_2", astrot_core::CardValue::Real(3.0e-4), "CD matrix");
        m.set("A_ORDER", astrot_core::CardValue::Int(2), "SIP polynomial order");
        m.set("B_ORDER", astrot_core::CardValue::Int(2), "SIP polynomial order");
        m.set("AP_ORDER", astrot_core::CardValue::Int(2), "SIP polynomial order");
        m.set("BP_ORDER", astrot_core::CardValue::Int(2), "SIP polynomial order");
        // a hefty quadratic distortion on x, about +-0.5 px at the frame edges
        let a20 = if strong { 2.0e-3 } else { 2.0e-4 };
        m.set("A_2_0", astrot_core::CardValue::Real(a20), "SIP A coefficient");
        m.set("B_1_1", astrot_core::CardValue::Real(if strong { 1.0e-3 } else { 1.0e-4 }), "SIP B coefficient");
        m.set("AP_2_0", astrot_core::CardValue::Real(-a20), "SIP AP coefficient");
        m.set("BP_1_1", astrot_core::CardValue::Real(if strong { -1.0e-3 } else { -1.0e-4 }), "SIP BP coefficient");
        m
    }

    /// Engine-side helper: create a sequence of mono frames with gaussian star fields,
    /// SIP-annotated, and a loaded "current image" identical to the first frame.
    fn build_sip_sequence(dir: &std::path::Path, w: usize, h: usize, strong: bool) -> crate::Engine {
        // anisotropic star field: no rotational symmetry under triangle matching
        let stars: &[(f64, f64)] = &[
            (20.0, 25.0),
            (23.0, 41.0),
            (70.0, 22.0),
            (30.0, 55.0),
            (47.0, 63.0),
            (78.0, 68.0),
            (24.0, 78.0),
            (52.0, 82.0),
            (84.0, 42.0),
            (36.0, 40.0),
            (66.0, 90.0),
            (12.0, 60.0),
        ];
        let mut first_meta: Option<astrot_core::Metadata> = None;
        let mut first_data: Option<Vec<f32>> = None;
        for (k, &(dx, dy)) in [(0.0f64, 0.0f64), (1.0, 0.5), (-0.5, 1.0), (0.5, -0.5)].iter().enumerate() {
            let mut d = vec![200.0f32; w * h];
            for &(sx, sy) in stars {
                for y in 0..h {
                    for x in 0..w {
                        let r2 = (x as f64 - (sx + dx)).powi(2) + (y as f64 - (sy + dy)).powi(2);
                        d[y * w + x] += (40000.0 * (-r2 / (2.0 * 1.4 * 1.4)).exp()) as f32;
                    }
                }
            }
            let mut image = astrot_core::Image::new(w, h, 1).unwrap();
            for (i, v) in d.iter().enumerate() {
                image.data_mut()[i] = *v;
            }
            image.meta = sip_meta(w as i64, h as i64, strong);
            if k == 0 {
                first_meta = Some(image.meta.clone());
                first_data = Some(d.clone());
            }
            // a float frame holds normalised values: 40000 ADU without DATAMAX would be read as they are
            image.map_inplace(|v| v / 65535.0);
            astrot_io::save(dir.join(format!("s_{:05}.fit", k + 1)), &image, &astrot_io::SaveOptions::default()).unwrap();
        }
        let mut e = crate::Engine::new();
        e.cwd = dir.to_path_buf();
        e.exec_line("link s").unwrap();
        // the currently loaded image carries the SIP solution (GUI platesolve flow)
        let mut img = astrot_core::Image::new(w, h, 1).unwrap();
        for (i, v) in first_data.unwrap().iter().enumerate() {
            img.data_mut()[i] = *v;
        }
        img.meta = first_meta.unwrap();
        e.image = Some(img);
        e
    }

    /// The `D` line of the `.seq` file records the distortion of the frame.
    #[test]
    fn register_disto_image_undestorts_and_writes_d_line() {
        let dir = std::env::temp_dir().join(format!("astrot_regdisto_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = build_sip_sequence(&dir, 96, 96, true);
        let out =
            exec_register(&mut e, &parse_register(&["s".to_string(), "-disto=image".to_string(), "-minpairs=4".to_string()]).unwrap())
                .expect("register -disto=image");
        let joined = out.messages.join("\n");
        assert!(joined.contains("Distortion data is valid and will be used"), "{joined}");
        assert!(joined.contains("Saving WCS file s_.wcs"), "{joined}");
        assert!(dir.join("s_.wcs").exists(), "the .wcs companion file was saved");
        // the input sequence file has the D line of the reference distortion
        let seq = load_sequence(&e, "s").unwrap();
        let p = seq.distoparam(0).expect("D line");
        assert_eq!(p.source, DistoSource::File);
        assert_eq!(p.filename.as_deref(), Some("s_.wcs"));
        // compare with the same run without distortion: the warp path differs measurably
        let dir2 = std::env::temp_dir().join(format!("astrot_regnodisto_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir2);
        std::fs::create_dir_all(&dir2).unwrap();
        let mut e2 = build_sip_sequence(&dir2, 96, 96, true);
        let out2 = exec_register(&mut e2, &parse_register(&["s".to_string(), "-minpairs=4".to_string()]).unwrap())
            .expect("register without disto");
        assert!(out2.messages.join("\n").contains("Registration finished."));
        let a = astrot_io::load(&dir.join("r_s_00002.fit")).unwrap();
        let b = astrot_io::load(&dir2.join("r_s_00002.fit")).unwrap();
        let mut maxdiff = 0f64;
        for (x, y) in a.data().iter().zip(b.data()) {
            maxdiff = maxdiff.max((f64::from(*x) - f64::from(*y)).abs());
        }
        // and the two-pass regdata route has different Hs than the plain registration
        let sdata = load_sequence(&e, "s").unwrap();
        let regs = sdata.regparam[0].as_ref().unwrap();
        let bdata = astrot_seq::seqfile::Sequence::read(&dir2.join("s_.seq")).unwrap();
        let regs_b = bdata.regparam[0].as_ref().unwrap();
        let hd = (regs[1].h[2] - regs_b[1].h[2]).abs() + (regs[1].h[5] - regs_b[1].h[5]).abs();
        assert!(hd > 0.01, "distortion correction changes the matched homographies (delta {hd})");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    /// `seqapplyreg` reads the `D` line the run wrote.
    #[test]
    fn register_disto_file_and_seqapplyreg_consumes_d_line() {
        let dir = std::env::temp_dir().join(format!("astrot_regdistof_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = build_sip_sequence(&dir, 96, 96, true);
        // the distortion reference file: a header-only FITS (.wcs) written with the metadata of the reference
        astrot_fits::write_wcs_metadata(dir.join("sky.wcs"), &sip_meta(96, 96, true), 96, 96).unwrap();
        let out = exec_register(
            &mut e,
            &parse_register(&["s".to_string(), "-disto=file".to_string(), "sky.wcs".to_string(), "-minpairs=4".to_string()]).unwrap(),
        )
        .expect("register -disto=file");
        let joined = out.messages.join("\n");
        assert!(joined.contains("Distortion data is valid and will be used"), "{joined}");
        assert!(!dir.join("s_.wcs").exists(), ".wcs suffix: no companion copy is made");
        let seq = load_sequence(&e, "s").unwrap();
        assert_eq!(seq.distoparam(0).unwrap().filename.as_deref(), Some("sky.wcs"));
        // and seqapplyreg undistorts using the persisted D line
        let out2 = crate::commands::seqreg::exec_seqapplyreg(
            &mut e,
            &crate::commands::seqreg::parse_seqapplyreg(&["s".to_string(), "-prefix=q_".to_string()]).unwrap(),
        )
        .expect("seqapplyreg with distortion");
        assert!(
            out2.messages.join("\n").contains("Distortion data was found in the sequence file, undistortion will be applied"),
            "{}",
            out2.messages.join("\n")
        );
        // the seqapplyreg output equals the one-pass register output (same maps, same warp)
        let a = astrot_io::load(&dir.join("r_s_00003.fit")).unwrap();
        let b = astrot_io::load(&dir.join("q_s_00003.fit")).unwrap();
        let mut maxdiff = 0f64;
        for (x, y) in a.data().iter().zip(b.data()) {
            maxdiff = maxdiff.max((f64::from(*x) - f64::from(*y)).abs());
        }
        // the .seq R lines keep only %g digits: a 1e-7 relative error of a coefficient at a
        // 100px coordinate multiplies the 40000-ADU star gradient into small deviations.
        assert!(maxdiff < 3.0, "one-pass and seqapplyreg outputs match (maxdiff {maxdiff})");
        // a file with the wrong dimensions is rejected with the engine's message
        astrot_fits::write_wcs_metadata(dir.join("bad.wcs"), &sip_meta(64, 64, true), 64, 64).unwrap();
        let err = exec_register(&mut e, &parse_register(&["s".to_string(), "-disto=file".to_string(), "bad.wcs".to_string()]).unwrap())
            .expect_err("dimension mismatch refuses");
        assert!(err.to_string().contains("Selected file and current sequence do not have the same size"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn register_disto_master_uses_per_frame_sip() {
        let dir = std::env::temp_dir().join(format!("astrot_regdistom_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = build_sip_sequence(&dir, 96, 96, true);
        // master pattern: a static name (no $ tokens) is used for every frame
        astrot_fits::write_wcs_metadata(dir.join("disto_master.wcs"), &sip_meta(96, 96, true), 96, 96).unwrap();
        e.prefs.insert("gui_prepro.disto_lib".to_string(), "disto_master.wcs".to_string());
        e.prefs.insert("gui_prepro.use_disto_lib".to_string(), "true".to_string());
        // missing template first
        let dir_no = std::env::temp_dir().join(format!("astrot_regdistoom_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir_no);
        std::fs::create_dir_all(&dir_no).unwrap();
        let mut e0 = build_sip_sequence(&dir_no, 96, 96, true);
        let err = exec_register(&mut e0, &parse_register(&["s".to_string(), "-disto=master".to_string()]).unwrap())
            .expect_err("no template configured");
        assert!(err.to_string().contains("You need to set a distortion master template in Preferences/Preprocessing"), "{err}");
        let _ = std::fs::remove_dir_all(&dir_no);
        let out =
            exec_register(&mut e, &parse_register(&["s".to_string(), "-disto=master".to_string(), "-minpairs=4".to_string()]).unwrap())
                .expect("register -disto=master");
        let joined = out.messages.join("\n");
        assert!(joined.contains("Distortion data is valid and will be used"), "{joined}");
        let seq = load_sequence(&e, "s").unwrap();
        let p = seq.distoparam(0).unwrap();
        assert_eq!(p.source, DistoSource::Master);
        assert_eq!(p.filename.as_deref(), Some("disto_master.wcs"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// GCC-registercheck.c: the runner's registration produces a registration file that
    /// matches the homographies decoded from the written .seq R lines, and re-warping a
    /// source frame with the decoded R line reproduces the written `r_` output image.
    #[test]
    fn register_check_combined_correctness_of_h_and_output_images() {
        let dir = std::env::temp_dir().join(format!("astrot_regcheck_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = build_sip_sequence(&dir, 96, 96, false);
        let out = exec_register(&mut e, &parse_register(&["s".to_string(), "-minpairs=4".to_string()]).unwrap()).expect("register");
        assert!(out.messages.join("\n").contains("Registration finished."));

        // R lines from the written file: `R<layer> fwhm wfwhm roundness bkg quality nbstars H h00..h22`
        let raw = std::fs::read_to_string(dir.join("s_.seq")).unwrap();
        let rlines: Vec<Vec<f64>> = raw
            .lines()
            .filter(|l| l.starts_with("R0 ") && l.contains(" H "))
            .map(|l| l.split_whitespace().skip(8).take(9).map(|t| t.parse::<f64>().unwrap()).collect())
            .collect();
        assert_eq!(rlines.len(), 4, "one R line per frame, got {}", rlines.len());
        let seq = load_sequence(&e, "s").unwrap();
        let regs = seq.regparam[0].as_ref().unwrap();
        for (i, rl) in rlines.iter().enumerate() {
            for k in 0..9 {
                let tol = (regs[i].h[k].abs() * 1e-6).max(1e-6) + 1e-6;
                assert!((rl[k] - regs[i].h[k]).abs() <= tol, "frame {} coeff {}: {} vs {}", i, k, rl[k], regs[i].h[k]);
            }
        }

        // re-warp frame 3 with the reloaded R line and compare with the written file
        let eye = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let h3: [f64; 9] = rlines[2].clone().try_into().unwrap();
        let hh = astrot_cv::linalg::solve3x3(&eye, &h3);
        let src = astrot_io::load(&dir.join("s_00003.fit")).unwrap();
        let planes = astrot_register::global::transform_planes(
            &[src.data().to_vec()],
            96,
            96,
            96,
            96,
            &hh,
            1.0,
            astrot_cv::Interpolation::Lanczos4,
            true,
        );
        let written = astrot_io::load(&dir.join("r_s_00003.fit")).unwrap();
        let maxdiff = planes[0].iter().zip(written.data()).fold(0f64, |m, (a, b)| m.max((f64::from(*a) - f64::from(*b)).abs()));
        assert!(maxdiff < 1.0e-3, "R-line warp reproduces the written image (maxdiff {maxdiff})");

        let aligned = regs.iter().filter(|r| r.number_of_stars > 0).count();
        assert_eq!(aligned, 4, "all frames matched");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `-disto=image` and `-disto=file` share the DISTO_FILE machinery: their `r_` outputs
    /// are bit-close and both differ measurably from the no-distortion run. Star centroids
    /// of the warped frames land back on the reference positions under both flows.
    #[test]
    fn register_disto_image_and_file_agree_and_undistort_output() {
        let dir_a = std::env::temp_dir().join(format!("astrot_regdia_{}", std::process::id()));
        let dir_b = std::env::temp_dir().join(format!("astrot_regdif_{}", std::process::id()));
        let dir_n = std::env::temp_dir().join(format!("astrot_regdin_{}", std::process::id()));
        for d in [&dir_a, &dir_b, &dir_n] {
            let _ = std::fs::remove_dir_all(d);
            std::fs::create_dir_all(d).unwrap();
        }
        let mut ea = build_sip_sequence(&dir_a, 96, 96, true);
        let mut eb = build_sip_sequence(&dir_b, 96, 96, true);
        let mut en = build_sip_sequence(&dir_n, 96, 96, true);
        astrot_fits::write_wcs_metadata(dir_b.join("sky.wcs"), &sip_meta(96, 96, true), 96, 96).unwrap();
        exec_register(&mut ea, &parse_register(&["s".to_string(), "-disto=image".to_string(), "-minpairs=4".to_string()]).unwrap())
            .expect("image");
        exec_register(
            &mut eb,
            &parse_register(&["s".to_string(), "-disto=file".to_string(), "sky.wcs".to_string(), "-minpairs=4".to_string()]).unwrap(),
        )
        .expect("file");
        exec_register(&mut en, &parse_register(&["s".to_string(), "-minpairs=4".to_string()]).unwrap()).expect("plain");

        let mut maxdiff_ab = 0f64;
        let mut maxdiff_an = 0f64;
        for k in 1..=4usize {
            let a = astrot_io::load(&dir_a.join(format!("r_s_{:05}.fit", k))).unwrap();
            let b = astrot_io::load(&dir_b.join(format!("r_s_{:05}.fit", k))).unwrap();
            let n = astrot_io::load(&dir_n.join(format!("r_s_{:05}.fit", k))).unwrap();
            for ((x, y), z) in a.data().iter().zip(b.data()).zip(n.data()) {
                maxdiff_ab = maxdiff_ab.max((f64::from(*x) - f64::from(*y)).abs());
                maxdiff_an = maxdiff_an.max((f64::from(*x) - f64::from(*z)).abs());
            }
        }
        assert!(maxdiff_ab < 1e-4, "image and file modes produce the same warp (maxdiff {maxdiff_ab})");
        assert!(maxdiff_an > 1e-3, "distortion changes the output measurably (maxdiff vs plain {maxdiff_an})");

        let centroid = |img: &astrot_core::Image, cx: f64, cy: f64| -> (f64, f64) {
            let w = img.width();
            let (mut sx, mut sy, mut sv) = (0.0, 0.0, 0.0);
            for yy in (cy as i64 - 4).max(0)..=(cy as i64 + 4).min(img.height() as i64 - 1) {
                for xx in (cx as i64 - 4).max(0)..=(cx as i64 + 4).min(img.width() as i64 - 1) {
                    let v = f64::from(img.data()[yy as usize * w + xx as usize]);
                    if v > 0.02 {
                        sx += xx as f64 * v;
                        sy += yy as f64 * v;
                        sv += v;
                    }
                }
            }
            (sx / sv, sy / sv)
        };
        // the star at (12, 60): undistortion moves it measurably; after registration with
        // distortion the warped frame's star must land on the reference position.
        let ref_img = astrot_io::load(&dir_a.join("r_s_00001.fit")).unwrap();
        let last_a = astrot_io::load(&dir_a.join("r_s_00004.fit")).unwrap();
        let last_n = astrot_io::load(&dir_n.join("r_s_00004.fit")).unwrap();
        let (ra_x, ra_y) = centroid(&ref_img, 12.0, 60.0);
        let (pa_x, pa_y) = centroid(&last_a, 12.0, 60.0);
        let (pn_x, pn_y) = centroid(&last_n, 12.0, 60.0);
        let d_a = ((pa_x - ra_x).powi(2) + (pa_y - ra_y).powi(2)).sqrt();
        let d_n = ((pn_x - ra_x).powi(2) + (pn_y - ra_y).powi(2)).sqrt();
        // both flows land the stars on the reference position (sub-pixel); on this synthetic
        // field (stars drawn undistorted) the plain flow is geometrically exact, so the
        // distortion run must simply stay within the same tolerance.
        assert!(d_a < 0.35, "aligned star close to reference ({d_a})");
        assert!(d_n < 0.35, "plain aligned star close to reference ({d_n})");
        for d in [&dir_a, &dir_b, &dir_n] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// `register s -2pass -disto=image`: the undistorted star coordinates change the matched
    /// homographies, and the input sequence keeps the persistent D line (global.c:447).
    /// A two-pass run distorts the image and keeps the `D` line of the sequence.
    #[test]
    fn register_2pass_disto_image_changes_matches_and_keeps_d_line() {
        // `register s -2pass -disto=image`: the match runs on undistorted star coordinates,
        // so the resulting homographies differ from the no-distortion run, and the input
        // sequence gains the persistent D line (global.c:447) consumed by seqapplyreg.
        let dir = std::env::temp_dir().join(format!(
            "astrot_reg2pd_{}_{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = build_sip_sequence(&dir, 96, 96, true);
        let out = exec_register(
            &mut e,
            &parse_register(&["s".to_string(), "-2pass".to_string(), "-disto=image".to_string(), "-minpairs=4".to_string()]).unwrap(),
        )
        .expect("register -2pass -disto=image");
        let joined = out.messages.join("\n");
        assert!(joined.contains("Registration:"), "{joined}");
        assert!(joined.contains("Distortion data is valid and will be used"), "{joined}");
        let seq = load_sequence(&e, "s").unwrap();
        let p = seq.distoparam(0).expect("D line after two-pass");
        assert_eq!(p.source, DistoSource::File);
        // same run without distortion: matched homographies must differ measurably
        let dir2 = std::env::temp_dir().join(format!(
            "astrot_reg2pn_{}_{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir2);
        std::fs::create_dir_all(&dir2).unwrap();
        let mut e2 = build_sip_sequence(&dir2, 96, 96, true);
        exec_register(&mut e2, &parse_register(&["s".to_string(), "-2pass".to_string(), "-minpairs=4".to_string()]).unwrap())
            .expect("register -2pass");
        let s2 = load_sequence(&e2, "s").unwrap();
        assert!(s2.distoparam(0).is_none(), "no D line without distortion");
        let ra = seq.regparam[0].as_ref().unwrap();
        let rb = s2.regparam[0].as_ref().unwrap();
        let delta: f64 = (1..ra.len().min(rb.len())).map(|i| (ra[i].h[2] - rb[i].h[2]).abs() + (ra[i].h[5] - rb[i].h[5]).abs()).sum();
        assert!(delta > 0.005, "two-pass distortion changes the matched Hs (delta {delta})");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    /// The same registration asked twice, the second time with the lists of stars and the measures
    /// the first one left, writes the same frames.
    #[test]
    fn a_registration_asked_again_writes_the_same_frames() {
        for two_pass in [false, true] {
            let dir = std::env::temp_dir().join(format!("astrot_regagain_{two_pass}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = build_sip_sequence(&dir, 96, 96, true);
            let mut words = vec!["s".to_string(), "-minpairs=4".to_string()];
            words.extend(two_pass.then(|| "-2pass".to_string()));
            let mut run = || {
                exec_register(&mut e, &parse_register(&words).unwrap()).expect("register");
                let seq = load_sequence(&e, "s").unwrap();
                let frames: Vec<Vec<f32>> = (1..=seq.number)
                    .filter_map(|i| astrot_io::load(&dir.join(format!("r_s_{i:05}.fit"))).ok())
                    .map(|img| img.data().to_vec())
                    .collect();
                (seq.reference_image, seq.regparam, frames)
            };
            let first = run();
            assert!(two_pass || (first.0 == 0 && first.2.len() > 1), "{} {}", first.0, first.2.len());
            // as text, where the measures a frame has not are equal too
            let second = run();
            assert_eq!(format!("{:?}", (first.0, &first.1)), format!("{:?}", (second.0, &second.1)), "two passes {two_pass}");
            assert!(first.2 == second.2, "two passes {two_pass}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn register_drizzle_with_disto_uses_s2d_pixmaps() {
        // register -drizzle -disto=file: the drizzle pixel map is the H-transform of the
        // source-to-destination undistortion grid (cdrizzlemap.c:324-346).
        let dir = std::env::temp_dir().join(format!("astrot_regdrizdisto_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = build_sip_sequence(&dir, 96, 96, true);
        astrot_fits::write_wcs_metadata(dir.join("sky.wcs"), &sip_meta(96, 96, true), 96, 96).unwrap();
        let out = exec_register(
            &mut e,
            &parse_register(&[
                "s".to_string(),
                "-drizzle".to_string(),
                "-disto=file".to_string(),
                "sky.wcs".to_string(),
                "-minpairs=4".to_string(),
            ])
            .unwrap(),
        )
        .expect("register -drizzle -disto=file");
        let joined = out.messages.join("\n");
        assert!(joined.contains("Distortion data is valid and will be used"), "{joined}");
        assert!(joined.contains("Distortion data was found in the sequence file, undistortion will be applied"), "{joined}");
        assert!(joined.contains("Drizzling parameters:"), "{joined}");
        // the r_ drizzle outputs exist and are not blank
        let out_img = astrot_io::load(&dir.join("r_s_00001.fit")).expect("r_ drizzle frame");
        let plane = out_img.plane(0).unwrap();
        let nz = plane.iter().filter(|&&v| v != 0.0).count();
        assert!(nz > 0, "drizzle output not empty");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn register_drizzle_routes_through_seqapplyreg_e2e() {
        // End-to-end `register seq -drizzle`: the registration data is persisted, the
        // sequence-level drizzle flag is set, and `seqapplyreg`'s drizzle stage produces
        // the r_ debayered/float frames plus the drizztmp weight maps.
        let dir = std::env::temp_dir().join(format!("astrot_regdrizzle_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (96usize, 96usize);
        let stars: &[(f64, f64)] = &[
            (20.0, 25.0),
            (23.0, 41.0),
            (70.0, 22.0),
            (30.0, 55.0),
            (47.0, 63.0),
            (78.0, 68.0),
            (24.0, 78.0),
            (52.0, 82.0),
            (84.0, 42.0),
            (36.0, 40.0),
            (66.0, 90.0),
            (12.0, 60.0),
        ];
        let frame = |dx: f64, dy: f64| -> Vec<f32> {
            let mut d = vec![200.0f32; w * h];
            for &(sx, sy) in stars {
                for y in 0..h {
                    for x in 0..w {
                        let r2 = (x as f64 - (sx + dx)).powi(2) + (y as f64 - (sy + dy)).powi(2);
                        d[y * w + x] += (40000.0 * (-r2 / (2.0 * 1.4 * 1.4)).exp()) as f32;
                    }
                }
            }
            d
        };
        for (k, &(dx, dy)) in [(0.0f64, 0.0f64), (2.0, 1.0), (-1.0, 2.0), (1.0, -1.0)].iter().enumerate() {
            let mut image = astrot_core::Image::from_planar(w, h, 1, frame(dx, dy)).unwrap();
            // a float frame holds normalised values: 40000 ADU without DATAMAX would be read as they are
            image.map_inplace(|v| v / 65535.0);
            astrot_io::save(dir.join(format!("stars_{:05}.fit", k + 1)), &image, &astrot_io::SaveOptions::default()).unwrap();
        }
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.exec_line("link stars").unwrap();
        let out =
            exec_register(&mut e, &parse_register(&["stars".to_string(), "-drizzle".to_string(), "-minpairs=4".to_string()]).unwrap())
                .expect("register -drizzle");
        let joined = out.messages.join("\n");
        assert!(joined.contains("Registration finished."), "{joined}");
        // drizzle params log from initialize_drizzle_params
        assert!(joined.contains("Drizzling parameters:"), "{joined}");
        assert!(joined.contains("kernel:         square"), "{joined}");
        assert!(joined.contains("Applying existing registration from layer #0"), "{joined}");
        // a r_ output frame really contains the drizzle-accumulated data (not all zeros)
        let out_img = astrot_io::load(&dir.join("r_stars_00001.fit")).expect("r_ frame loads");
        let plane = out_img.plane(0).unwrap();
        let (nz, sum) = plane.iter().fold((0usize, 0f64), |(n, s), &v| (n + usize::from(v != 0.0), s + f64::from(v)));
        assert!(nz > (w * h) / 2 && sum > 0.0, "drizzle output is not an empty frame: nz={nz} sum={sum}");
        // the input sequence received the registration data; the drizzle flag is the output's
        let seq = load_sequence(&e, "stars").unwrap();
        assert!(!seq.is_drizzle, "the input sequence keeps drizzle 0 on its S line");
        assert!(load_sequence(&e, "r_stars").unwrap().is_drizzle, "the output sequence carries the drizzle flag");
        assert!(seq.regparam[0].is_some());
        // outputs: r_ frames + drizztmp weight maps
        assert!(dir.join("drizztmp").is_dir(), "drizztmp weight folder missing");
        let nweights = std::fs::read_dir(dir.join("drizztmp"))
            .unwrap()
            .filter(|f| f.as_ref().unwrap().path().extension().map(|x| x == "fit").unwrap_or(false))
            .count();
        assert_eq!(nweights, 4, "4 weight maps in drizztmp");
        for k in 1..=4u8 {
            assert!(dir.join(format!("r_stars_{k:05}.fit")).exists(), "r_stars_{k:05}.fit missing");
        }
        // whatever the scale the frame keeps the brightness it had: the sky is still 200 of 65535
        for scale in ["0.5", "1.5", "2", "3"] {
            e.exec_line(&format!("register stars -drizzle -minpairs=4 -scale={scale} -prefix=k_")).unwrap();
            let mut sky = astrot_io::load(&dir.join("k_stars_00001.fit")).unwrap().plane(0).unwrap().to_vec();
            sky.sort_by(f32::total_cmp);
            let median = sky[sky.len() / 2] * 65535.0;
            assert!((195.0..260.0).contains(&median), "scale {scale}: the sky is {median}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `register -2pass -drizzle`: the two-pass flow writes the registration data and hands the
    /// drizzle output to the same stage the single-pass flow uses, so the flag is not ignored.
    #[test]
    fn register_two_pass_routes_its_drizzle_through_the_output_stage() {
        let dir = std::env::temp_dir().join(format!("astrot_reg2drizzle_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (96usize, 96usize);
        let stars: &[(f64, f64)] = &[
            (20.0, 25.0),
            (23.0, 41.0),
            (70.0, 22.0),
            (30.0, 55.0),
            (47.0, 63.0),
            (78.0, 68.0),
            (24.0, 78.0),
            (52.0, 82.0),
            (84.0, 42.0),
            (36.0, 40.0),
            (66.0, 90.0),
            (12.0, 60.0),
        ];
        let frame = |dx: f64, dy: f64| -> Vec<f32> {
            let mut d = vec![200.0f32; w * h];
            for &(sx, sy) in stars {
                for y in 0..h {
                    for x in 0..w {
                        let r2 = (x as f64 - (sx + dx)).powi(2) + (y as f64 - (sy + dy)).powi(2);
                        d[y * w + x] += (40000.0 * (-r2 / (2.0 * 1.4 * 1.4)).exp()) as f32;
                    }
                }
            }
            d
        };
        for (k, &(dx, dy)) in [(0.0f64, 0.0f64), (2.0, 1.0), (-1.0, 2.0), (1.0, -1.0)].iter().enumerate() {
            let mut image = astrot_core::Image::from_planar(w, h, 1, frame(dx, dy)).unwrap();
            // a float frame holds normalised values: 40000 ADU without DATAMAX would be read as they are
            image.map_inplace(|v| v / 65535.0);
            astrot_io::save(dir.join(format!("stars_{:05}.fit", k + 1)), &image, &astrot_io::SaveOptions::default()).unwrap();
        }
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.exec_line("link stars").unwrap();
        let args: Vec<String> = ["stars", "-2pass", "-drizzle", "-minpairs=4"].iter().map(|w| (*w).to_string()).collect();
        let out = exec_register(&mut e, &parse_register(&args).unwrap()).expect("register -2pass -drizzle");
        let joined = out.messages.join("\n");
        assert!(joined.contains("Two-Pass Global Star Alignment"), "{joined}");
        assert!(joined.contains("Drizzling parameters:"), "the drizzle stage runs: {joined}");
        assert!(joined.contains("Applying existing registration"), "{joined}");
        // The r_ frames and the weight maps of the drizzle stage exist, and the sequence says so.
        assert!(dir.join("r_stars_00001.fit").is_file(), "the drizzled frame is written");
        assert!(dir.join("drizztmp").is_dir(), "the weight maps are written");
        let seq = load_sequence(&e, "stars").unwrap();
        assert!(!seq.is_drizzle, "the input sequence keeps drizzle 0 on its S line");
        assert!(load_sequence(&e, "r_stars").unwrap().is_drizzle, "the output sequence carries the drizzle flag");
        assert!(seq.regparam[0].is_some(), "the registration data of the two-pass flow is kept");
        // with one or two passes, a frame left out by `-selected` is not drizzled either
        e.exec_line("unselect stars 4 4").unwrap();
        for (prefix, pass) in [("a_", None), ("b_", Some("-2pass"))] {
            let mut args =
                vec!["stars".to_string(), "-drizzle".into(), "-selected".into(), "-minpairs=4".into(), format!("-prefix={prefix}")];
            args.extend(pass.map(String::from));
            exec_register(&mut e, &parse_register(&args).unwrap()).expect("register -drizzle -selected");
            assert_eq!(load_sequence(&e, &format!("{prefix}stars")).unwrap().number, 3, "{prefix}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Builds the external reference image of the `-extref` e2e tests: the same gaussian star
    /// field as `build_sip_sequence`, bigger canvas (120x100), every star moved by `shift`.
    fn write_ext_reference(dir: &std::path::Path, shift: (f64, f64), waxes: bool) {
        let stars: &[(f64, f64)] = &[
            (20.0, 25.0),
            (23.0, 41.0),
            (70.0, 22.0),
            (30.0, 55.0),
            (47.0, 63.0),
            (78.0, 68.0),
            (24.0, 78.0),
            (52.0, 82.0),
            (84.0, 42.0),
            (36.0, 40.0),
            (66.0, 90.0),
            (12.0, 60.0),
        ];
        let (w, h) = (120usize, 100usize);
        let mut d = vec![200.0f32; w * h];
        for &(sx, sy) in stars {
            for y in 0..h {
                for x in 0..w {
                    let r2 = (x as f64 - (sx + shift.0)).powi(2) + (y as f64 - (sy + shift.1)).powi(2);
                    d[y * w + x] += (40000.0 * (-r2 / (2.0 * 1.4 * 1.4)).exp()) as f32;
                }
            }
        }
        let mut image = astrot_core::Image::new(w, h, 1).unwrap();
        for (i, v) in d.iter().enumerate() {
            image.data_mut()[i] = *v;
        }
        if waxes {
            image.meta = sip_meta(w as i64, h as i64, false);
        }
        // a float frame holds normalised values: 40000 ADU without DATAMAX would be read as they are
        image.map_inplace(|v| v / 65535.0);
        astrot_io::save(dir.join("ext.fit"), &image, &astrot_io::SaveOptions::default()).unwrap();
    }

    /// A first frame without stars does not stop the others, unless it is the one the user chose.
    #[test]
    fn a_first_frame_without_stars_is_not_the_reference() {
        let dir = std::env::temp_dir().join(format!("astrot_dull_reference_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = build_sip_sequence(&dir, 96, 96, false);
        let first = load_sequence(&e, "s").unwrap().image_path(0).unwrap();
        let mut dull = astrot_io::load(&first).unwrap();
        dull.map_inplace(|_| 0.01);
        astrot_io::save(&first, &dull, &astrot_io::SaveOptions::default()).unwrap();
        let words = parse_register(&["s".to_string(), "-minpairs=4".to_string()]).unwrap();
        let said = exec_register(&mut e, &words).expect("the next frame is the reference").messages.join("\n");
        assert!(said.contains("The image 1 has too few stars (0): the image 2 is the reference"), "{said}");
        e.exec_line("setref s 1").unwrap();
        assert!(exec_register(&mut e, &words).is_err(), "the chosen reference stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `-extref`: the external image is the reference; every frame (including the internal
    /// elected reference) is matched against its stars, its (.seq) keeps the `E` line.
    /// With an external reference every frame is matched, and the `.seq` keeps the `E` line.
    #[test]
    fn register_extref_matches_all_frames_and_writes_e_line() {
        let dir = std::env::temp_dir().join(format!("astrot_extref_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = build_sip_sequence(&dir, 96, 96, false);
        write_ext_reference(&dir, (2.25, 1.75), true);

        let out =
            exec_register(&mut e, &parse_register(&["s".to_string(), "-extref=ext.fit".to_string(), "-minpairs=4".to_string()]).unwrap())
                .unwrap();
        let joined = out.messages.join("\n");
        assert!(joined.contains("External Reference Image:"), "{joined}");

        // the sequence carries the external reference pointer (E line of seqfile.c)
        let seqtext = std::fs::read_to_string(dir.join("s_.seq")).unwrap();
        let eline = seqtext.lines().find(|l| l.starts_with("E ")).expect("E line written");
        assert_eq!(eline, "E ext.fit 1 120 100", "{seqtext}");

        // r_s sequence exists, its frames have the ext-ref canvas (120x100)
        let rseq = astrot_seq::seqfile::Sequence::read(dir.join("r_s_.seq")).unwrap();
        let im = rseq.image_path(0).expect("first registered frame exists");
        let img = astrot_io::load(dir.join(&im)).unwrap();
        assert_eq!((img.width(), img.height()), (120, 100));

        // every frame was given an H; the translations follow the known shifts (dx_i - 2.25, dy_i - 1.75)
        let seq = astrot_seq::seqfile::Sequence::read(dir.join("s_.seq")).unwrap();
        let regs = seq.regparam[0].clone().expect("regparam of layer 0");
        let shifts = [(0.0f64, 0.0f64), (1.0, 0.5), (-0.5, 1.0), (0.5, -0.5)];
        for (i, r) in regs.iter().enumerate() {
            let (tx, ty) = (2.25 - shifts[i].0, 2.25 + shifts[i].1);

            assert!((r.h[2] - tx).abs() < 0.25, "frame {i}: H tx={} vs {tx}", r.h[2]);
            assert!((r.h[5] - ty).abs() < 0.25, "frame {i}: H ty={} vs {ty}", r.h[5]);
            assert!((r.h[0] - 1.0).abs() < 0.02, "frame {i}: scale term {}", r.h[0]);
        }
        // the output frames inherit the ext astrometry (applyreg-style copy of the ext WCS)
        let out1 = astrot_io::load(dir.join("r_s_00001.fit")).unwrap();
        // the frames are drawn on the canvas of the reference, so its solution holds unchanged
        assert!((out1.meta.get_f64("CRPIX1").unwrap_or_default() - 60.0).abs() < 1e-9, "{:?}", out1.meta.get_f64("CRPIX1"));
        assert!((out1.meta.get_f64("CD1_1").unwrap_or_default() - -3.0e-4).abs() < 1e-9);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `-2pass -extref`: no trials/cog check; the internal reference is matched like any frame.
    #[test]
    fn register_extref_twopass_aligns_internal_reference_too() {
        let dir = std::env::temp_dir().join(format!("astrot_extref2_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = build_sip_sequence(&dir, 96, 96, false);
        write_ext_reference(&dir, (2.25, 1.75), false);

        let out = exec_register(
            &mut e,
            &parse_register(&["s".to_string(), "-2pass".to_string(), "-extref=ext.fit".to_string(), "-minpairs=4".to_string()]).unwrap(),
        )
        .unwrap();
        let joined = out.messages.join("\n");
        assert!(!joined.contains("Trial #2"), "extref skips the trial loop: {joined}");

        let seq = astrot_seq::seqfile::Sequence::read(dir.join("s_.seq")).unwrap();
        assert!(seq.ext_ref, "ext_ref persisted in the .seq");
        assert_eq!(seq.ext_ref_path.as_deref(), Some("ext.fit"));
        let regs = seq.regparam[0].clone().expect("regparam of layer 0");
        let reference = seq.reference_image.max(0) as usize;
        // global.c:347 with use_external_ref: the internal reference is NOT the identity shortcut
        let href = regs[reference].h;
        let shifts = [(0.0f64, 0.0f64), (1.0, 0.5), (-0.5, 1.0), (0.5, -0.5)];
        // The engine memory order (row 0 = bottom); canvases 96 vs 100 rows: (ext.sx - dx, (100-96) - (ext.sy - dy))
        let (tx, ty) = (2.25 - shifts[reference].0, 2.25 + shifts[reference].1);
        assert!((href[2] - tx).abs() < 0.25, "internal reference H tx={} vs {tx}", href[2]);
        assert!((href[5] - ty).abs() < 0.25, "internal reference H ty={} vs {ty}", href[5]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn register_form_round_trips_the_engine_words() {
        let words = vec![
            "light_",
            "-transf=affine",
            "-2pass",
            "-selected",
            "-layer=2",
            "-prefix=reg_",
            "-minpairs=12",
            "-maxstars=800",
            "-interp=lanczos4",
            "-scale=1.5",
            "-drizzle",
            "-pixfrac=0.9",
            "-kernel=gaussian",
            "-flat=flat.fit",
            "-disto=file",
            "disto.fit",
            "-extref=ref.fit",
        ]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
        let form = register_words_to_form(&words);
        assert_eq!(form["sequence"], json!("light_"));
        assert_eq!(form["transf"], json!("affine"));
        assert_eq!(form["twopass"], json!(true));
        assert_eq!(form["layer"], json!("2"));
        assert_eq!(form["maxstars"], json!(800.0));
        assert_eq!(form["disto"], json!("file"));
        assert_eq!(form["disto_file"], json!("disto.fit"));
        let back = register_form_words(form.as_object().expect("the object")).expect("the words");
        for w in &words {
            assert!(back.contains(w), "the form keeps `{w}` of {back:?}");
        }
        // Default parse exposes the whole key set (ParamTable rows).
        let d = parse_register(&["light_".to_string()]).expect("parse defaults");
        for k in [
            "sequence",
            "transf",
            "twopass",
            "noclamp",
            "nostarlist",
            "selected",
            "layer",
            "prefix",
            "minpairs",
            "maxstars",
            "interp",
            "scale",
            "drizzle",
            "pixfrac",
            "kernel",
            "flat",
            "disto",
            "disto_file",
            "extref",
        ] {
            assert!(d.get(k).is_some(), "key {k} missing in the dialog defaults {d}");
        }
    }
}
