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

use astrot_core::{Error, Image, Result};
use astrot_cv::Interpolation;
use astrot_cv::linalg::{gemm33, solve3x3};
use astrot_ops::drizzle::{CfaPattern, DrizzleKernel, DrizzleParams as DrizzleAlgParams, drizzle_frame, map_image_coordinates_h};
use astrot_register::distorsion::{DistoData, DistoType, init_disto_data_from_meta, init_disto_map};
use astrot_register::global::transform_planes_disto;
use astrot_seq::filter::{Criterion, FilterConfig, convert, parse_filter_arg};
use astrot_seq::seqfile::DistoSource;
use astrot_seq::{ImgParam, RegParam, Sequence};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::registration::{Interp, image_from_planes, read_frame, read_seq_frame, shift_planes, star_list_path, write_frame};
use super::sequence::load_sequence;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

const EYE: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct WordsParams {
    words: Vec<String>,
}

/// The parameters of `seqapplyreg`: the argument words of the command line, or the structured
/// fields of the window, which [`ApplyRegParams::args`] turns into the same words.
#[derive(Debug, Default, Deserialize, Serialize)]
pub(crate) struct ApplyRegParams {
    #[serde(default)]
    pub(crate) words: Vec<String>,
    /// Sequence to apply the registration of.
    #[serde(default)]
    seq: Option<String>,
    #[serde(default)]
    prefix: Option<String>,
    #[serde(default)]
    scale: Option<f64>,
    #[serde(default)]
    layer: Option<i64>,
    #[serde(default)]
    framing: Option<String>,
    #[serde(default)]
    interp: Option<String>,
    #[serde(default)]
    noclamp: Option<bool>,
    #[serde(default)]
    drizzle: Option<bool>,
    #[serde(default)]
    pixfrac: Option<f64>,
    #[serde(default)]
    kernel: Option<String>,
    #[serde(default)]
    flat: Option<String>,
    /// Filter rows of the window: the value of `-filter-<name>=`, `50%` and `1k` included.
    #[serde(default)]
    filter_fwhm: Option<String>,
    #[serde(default)]
    filter_round: Option<String>,
    #[serde(default)]
    filter_quality: Option<String>,
    #[serde(default)]
    filter_background: Option<String>,
    #[serde(default)]
    filter_nbstars: Option<String>,
    #[serde(default)]
    filter_incl: Option<bool>,
}

impl ApplyRegParams {
    /// Fills the structured fields from the argument words, without validating them (the exec
    /// pass does, with the messages of the reference): the canonical JSON the window opens on
    /// carries both the words of the command line and the rows of the dialog.
    fn from_words(args: &[String]) -> Self {
        let mut p = Self::default();
        for w in args {
            if let Some(v) = w.strip_prefix("-prefix=") {
                p.prefix = Some(v.to_string());
            } else if let Some(v) = w.strip_prefix("-scale=") {
                p.scale = super::misc::strtod_prefix(v);
            } else if let Some(v) = w.strip_prefix("-layer=") {
                p.layer = super::registration::strtoull(v);
            } else if let Some(v) = w.strip_prefix("-framing=") {
                p.framing = Some(v.to_string());
            } else if let Some(v) = w.strip_prefix("-interp=") {
                p.interp = Some(v.to_string());
            } else if w == "-noclamp" {
                p.noclamp = Some(true);
            } else if w == "-drizzle" {
                p.drizzle = Some(true);
            } else if let Some(v) = w.strip_prefix("-pixfrac=") {
                p.pixfrac = super::misc::strtod_prefix(v);
            } else if let Some(v) = w.strip_prefix("-kernel=") {
                p.kernel = Some(v.to_string());
            } else if let Some(v) = w.strip_prefix("-flat=") {
                p.flat = Some(v.to_string());
            } else if let Some(v) = w.strip_prefix("-filter-fwhm=") {
                p.filter_fwhm = Some(v.to_string());
            } else if let Some(v) = w.strip_prefix("-filter-round=").or_else(|| w.strip_prefix("-filter-roundness=")) {
                p.filter_round = Some(v.to_string());
            } else if let Some(v) = w.strip_prefix("-filter-quality=").or_else(|| w.strip_prefix("-filter-qual=")) {
                p.filter_quality = Some(v.to_string());
            } else if let Some(v) = w.strip_prefix("-filter-background=").or_else(|| w.strip_prefix("-filter-bkg=")) {
                p.filter_background = Some(v.to_string());
            } else if let Some(v) = w.strip_prefix("-filter-nbstars=") {
                p.filter_nbstars = Some(v.to_string());
            } else if w == "-filter-incl" {
                p.filter_incl = Some(true);
            } else if !w.starts_with('-') && p.seq.is_none() {
                p.seq = Some(w.to_string());
            }
        }
        p
    }

    /// The argument words of the command, built from the words themselves when the caller gave
    /// them (the command line) and from the structured fields of the window otherwise.
    fn args(&self) -> Vec<String> {
        if !self.words.is_empty() {
            return self.words.clone();
        }
        let mut w: Vec<String> = Vec::new();
        if let Some(seq) = self.seq.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            w.push(seq.to_string());
        }
        if let Some(v) = self.prefix.as_deref().filter(|v| !v.is_empty()) {
            w.push(format!("-prefix={v}"));
        }
        if let Some(v) = self.scale {
            w.push(format!("-scale={v}"));
        }
        // Below zero in the window: the layer that holds the registration.
        if let Some(v) = self.layer.filter(|l| *l >= 0) {
            w.push(format!("-layer={v}"));
        }
        if let Some(v) = self.framing.as_deref().filter(|v| !v.is_empty()) {
            w.push(format!("-framing={v}"));
        }
        if let Some(v) = self.interp.as_deref().filter(|v| !v.is_empty()) {
            w.push(format!("-interp={v}"));
        }
        if self.noclamp == Some(true) {
            w.push("-noclamp".into());
        }
        for (key, value) in [
            ("-filter-fwhm", &self.filter_fwhm),
            ("-filter-round", &self.filter_round),
            ("-filter-quality", &self.filter_quality),
            ("-filter-bkg", &self.filter_background),
            ("-filter-nbstars", &self.filter_nbstars),
        ] {
            if let Some(v) = value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
                w.push(format!("{key}={v}"));
            }
        }
        if self.filter_incl == Some(true) {
            w.push("-filter-incl".into());
        }
        if self.drizzle == Some(true) {
            w.push("-drizzle".into());
        }
        if let Some(v) = self.pixfrac {
            w.push(format!("-pixfrac={v}"));
        }
        if let Some(v) = self.kernel.as_deref().filter(|v| !v.is_empty()) {
            w.push(format!("-kernel={v}"));
        }
        if let Some(v) = self.flat.as_deref().filter(|v| !v.is_empty()) {
            w.push(format!("-flat={v}"));
        }
        w
    }
}

/// Parse the drizzle options from the command words, returning the parameters if drizzle
/// is requested, or `None` when `-drizzle` is not given.
/// The `-drizzle` options of `register` / `seqapplyreg` in the engine
/// (`core/command.c`): params + the optional master flat path used as the initial
/// pixel weight map.
struct DrizzleSelection {
    params: DrizzleAlgParams,
    flat_path: Option<String>,
}

fn parse_drizzle_options(words: &[String]) -> Result<Option<DrizzleSelection>> {
    let has_drizzle = words.iter().any(|w| w == "-drizzle");
    if !has_drizzle {
        return Ok(None);
    }
    let mut params = DrizzleAlgParams::default();
    let mut flat_path = None;
    for arg in &words[1..] {
        if let Some(value) = arg.strip_prefix("-pixfrac=") {
            // the engine rejects only unparseable values (g_ascii_strtod end == arg).
            match super::misc::strtod_prefix(value) {
                Some(v) => params.pixfrac = v as f32,
                None => return Err(Error::param("seqapplyreg", format!("Invalid argument to {arg}, aborting."))),
            }
        } else if let Some(value) = arg.strip_prefix("-kernel=") {
            params.kernel = DrizzleKernel::parse_cli(value)
                .ok_or_else(|| Error::param("seqapplyreg", format!("Invalid argument to {arg}, aborting.")))?;
        } else if let Some(value) = arg.strip_prefix("-scale=") {
            // validation is done by the outer parser (range [0.1, 3.0]).
            match super::misc::strtod_prefix(value) {
                Some(v) => params.scale = v as f32,
                None => return Err(Error::param("seqapplyreg", format!("Invalid argument to {arg}, aborting."))),
            }
        } else if let Some(path) = arg.strip_prefix("-flat=") {
            if flat_path.is_some() {
                return Err(Error::param("seqapplyreg", "Error: flat image already set. Aborting."));
            }
            if path.is_empty() {
                return Err(Error::param("seqapplyreg", "Error: no master flat specified in the preprocessing tab."));
            }
            flat_path = Some(path.to_string());
        }
    }
    Ok(Some(DrizzleSelection { params, flat_path }))
}

pub(crate) fn parse_seqapplyreg(args: &[String]) -> Result<Value> {
    parse_drizzle_options(args)?;
    if args.is_empty() {
        return Err(Error::param("sequence", "a sequence name is required"));
    }
    // Both forms: the words the command line runs and the rows the window opens on.
    let p = ApplyRegParams { words: args.to_vec(), ..ApplyRegParams::from_words(args) };
    let mut v = ser(&p)?;
    if let Some(map) = v.as_object_mut() {
        map.insert("seq".into(), json!(p.seq));
        map.insert("prefix".into(), json!(p.prefix));
        map.insert("scale".into(), json!(p.scale));
        map.insert("layer".into(), json!(p.layer));
        map.insert("framing".into(), json!(p.framing));
        map.insert("interp".into(), json!(p.interp));
        map.insert("noclamp".into(), json!(p.noclamp.unwrap_or(false)));
        map.insert("drizzle".into(), json!(p.drizzle.unwrap_or(false)));
        map.insert("pixfrac".into(), json!(p.pixfrac));
        map.insert("kernel".into(), json!(p.kernel));
        map.insert("flat".into(), json!(p.flat));
        map.insert("filter_fwhm".into(), json!(p.filter_fwhm));
        map.insert("filter_round".into(), json!(p.filter_round));
        map.insert("filter_quality".into(), json!(p.filter_quality));
        map.insert("filter_background".into(), json!(p.filter_background));
        map.insert("filter_nbstars".into(), json!(p.filter_nbstars));
        map.insert("filter_incl".into(), json!(p.filter_incl.unwrap_or(false)));
    }
    Ok(v)
}

/// `seqfindstar` parser: the words of the command line and the rows of the window.
fn parse_seqfindstar(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(Error::param("sequence", "a sequence name is required"));
    }
    let mut p = SeqFindstarParams { words: args.to_vec(), ..SeqFindstarParams::default() };
    for w in args {
        if let Some(v) = w.strip_prefix("-layer=") {
            p.layer = super::registration::strtoull(v);
        } else if let Some(v) = w.strip_prefix("-maxstars=") {
            p.maxstars = super::registration::strtoull(v);
        } else if !w.starts_with('-') && p.seq.is_none() {
            p.seq = Some(w.clone());
        }
    }
    let mut v = ser(&p)?;
    if let Some(map) = v.as_object_mut() {
        map.insert("seq".into(), json!(p.seq));
        map.insert("layer".into(), json!(p.layer));
        map.insert("maxstars".into(), json!(p.maxstars));
    }
    Ok(v)
}

// ---------------------------------------------------------------- seqfindstar

/// The parameters of `seqfindstar`: the argument words of the command line, or the structured
/// fields of the window, which [`SeqFindstarParams::args`] turns into the same words.
#[derive(Debug, Default, Deserialize, Serialize)]
struct SeqFindstarParams {
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    seq: Option<String>,
    #[serde(default)]
    layer: Option<i64>,
    #[serde(default)]
    maxstars: Option<i64>,
}

impl SeqFindstarParams {
    fn args(&self) -> Vec<String> {
        if !self.words.is_empty() {
            return self.words.clone();
        }
        let mut w: Vec<String> = Vec::new();
        if let Some(seq) = self.seq.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            w.push(seq.to_string());
        }
        if let Some(l) = self.layer {
            w.push(format!("-layer={l}"));
        }
        if let Some(n) = self.maxstars.filter(|n| *n >= 100) {
            w.push(format!("-maxstars={n}"));
        }
        w
    }
}

fn exec_seqfindstar(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let params: SeqFindstarParams = de(v)?;
    let words = params.args();
    let Some(first) = words.first().cloned() else {
        return Err(Error::param("seqfindstar", "a sequence name is required"));
    };
    let p = WordsParams { words };
    let mut seq = load_sequence(e, &first)?;
    let mut messages = Vec::new();
    let mut layer = if seq.nb_layers > 1 { 1usize } else { 0 };
    let mut max_stars = 0usize;
    let mut out_given = false;
    for cur in &p.words[1..] {
        if let Some(v) = cur.strip_prefix("-out=") {
            if v.is_empty() {
                return Err(Error::param("-out", format!("Missing argument to {cur}, aborting.")));
            }
            // parse_findstar creates the directory before the option is discarded
            if let Some(dir) = std::path::Path::new(v).parent().filter(|d| !d.as_os_str().is_empty()) {
                let dir = e.cwd.join(dir);
                std::fs::create_dir_all(&dir).map_err(|err| Error::io(&dir, err))?;
            }
            out_given = true;
        } else if let Some(v) = cur.strip_prefix("-layer=") {
            if seq.nb_layers == 1 {
                messages.push("This sequence is mono, ignoring layer number.".into());
                continue;
            }
            match super::registration::strtoull(v) {
                Some(l) if (0..=2).contains(&l) => layer = l as usize,
                _ => return Err(Error::param("-layer", format!("Unknown layer number {v}, must be between 0 and 2"))),
            }
        } else if let Some(v) = cur.strip_prefix("-maxstars=") {
            if v.is_empty() {
                return Err(Error::param("-maxstars", format!("Missing argument to {cur}, aborting.")));
            }
            match super::registration::strtoull(v) {
                Some(n) if (100..=2000).contains(&n) => max_stars = n as usize,
                _ => {
                    return Err(Error::param("-maxstars", format!("Max number of stars {v} not allowed. Should be between 100 and 2000.")));
                }
            }
        } else {
            return Err(Error::param("seqfindstar", format!("Unknown parameter {cur}, aborting.")));
        }
    }
    if out_given {
        messages.push("Option -out= is not available for sequences, ignoring".into());
    }
    messages.extend(seq.leave_out_cut().1);
    let reference = seq.find_refimage();
    let header = seq.image_path(reference).is_some().then(|| seq.frame_header(reference)).transpose()?;
    if let Some((meta, size)) = &header
        && super::stars::is_cfa_header(meta, size[2])
    {
        messages.push(
            "Warning: sequence contains undebayered CFA images. Star detection may produce results for this sequence but will not perform optimally and star parameters may be inaccurate."
                .into(),
        );
    }
    // Saving equatorial coordinates is possible when the reference is plate solved and, for the
    // frames that carry no solution of their own, when the registration homographies are there.
    let reference_wcs = header.as_ref().and_then(|(meta, _)| astrot_core::wcs::Wcs::from_meta(meta));
    let reference_h = seq
        .regparam
        .get(layer)
        .and_then(|regs| regs.as_ref())
        .and_then(|regs| regs.get(reference))
        .map(|r| r.h)
        .filter(|h| guess_transform_from_h(h) != -2);
    let n = seq.number.max(0) as usize;
    // generic_sequence_worker: the frames are searched by parallel workers, the log kept in order.
    let chosen: Vec<usize> = (0..n).filter(|&i| seq.imgparam[i].incl).collect();
    let processed = chosen.len();
    let workers = astrot_seq::parallel::parallel_images(
        2 * astrot_seq::parallel::image_mb(seq.rx, seq.ry, seq.nb_layers.max(1) as usize, 4),
        chosen.len(),
    );
    let found = astrot_seq::parallel::map_ordered(&chosen, workers, |&i| -> Result<(usize, Vec<String>)> {
        let cache = star_list_path(e, &seq, i);
        if let Some(c) = cache.as_ref()
            && seq.image_path(i).is_some_and(|image| super::registration::list_is_newer(c, &image))
            && let Some(stars) = super::stars::read_star_list(c, &e.starfinder, max_stars, layer)
        {
            return Ok((
                stars.len(),
                vec![format!("Found {} stars with same settings in {}, skipping detection", stars.len(), c.display())],
            ));
        }
        let img = seq.load_plan_image(i)?;
        // The frame's own solution comes first; without one, its homography carries the stars
        // onto the reference and the reference's solution names them.
        let own = astrot_core::wcs::Wcs::from_meta(&img.meta);
        let eq = match own {
            Some(wcs) => Some(super::stars::Equatorial { wcs, transform: None, height: img.height() }),
            None => reference_wcs.as_ref().and_then(|wcs| {
                let h = seq
                    .regparam
                    .get(layer)
                    .and_then(|regs| regs.as_ref())
                    .and_then(|regs| regs.get(i))
                    .map(|r| r.h)
                    .filter(|h| guess_transform_from_h(h) > -2)?;
                let h_ref = reference_h?;
                Some(super::stars::Equatorial { wcs: wcs.clone(), transform: Some((h, h_ref)), height: img.height() })
            }),
        };
        let mut det = super::stars::detect_frame_equatorial(e, &img, layer, max_stars, cache.as_deref(), None, eq.as_ref())?;
        astrot_core::live::flush(&mut det.messages);
        Ok((det.stars.len(), det.messages))
    });
    let mut total_stars = 0usize;
    for frame in found {
        let (count, mut log) = frame?;
        total_stars += count;
        messages.append(&mut log);
    }
    Ok(Outcome { messages, data: Some(json!({"frames": processed, "stars": total_stars, "layer": layer})) })
}

// ---------------------------------------------------------------- seqapplyreg

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Framing {
    Current,
    Max,
    Min,
    Cog,
}

/// `transformation_type` values (the engine order: identity -1, shift 0 ... homography 3).
pub(crate) fn guess_transform_from_h(h: &[f64; 9]) -> i32 {
    astrot_seq::seqfile::guess_transform_from_h(h)
}

/// `cv::determinant` of a 3x3 matrix.
fn det3(m: &[f64; 9]) -> f64 {
    m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6]) + m[2] * (m[3] * m[7] - m[4] * m[6])
}

/// `gemm(A, b)` for a 3x3 by 3x1 product (column branch of OpenCV's small-matrix `gemmImpl`).
fn gemm31(a: &[f64; 9], b: &[f64; 3]) -> [f64; 3] {
    let mut d = [0f64; 3];
    for (i, di) in d.iter_mut().enumerate() {
        let t = a[i * 3 + 2].mul_add(b[2], a[i * 3].mul_add(b[0], a[i * 3 + 1] * b[1]));
        *di = t.mul_add(1.0, 0.0);
    }
    d
}

/// `cvTransfPoint(x, y, Href, Himg, scale)`: `Himg^-1 * Href * (x, y, 1)`, then scaled.
pub(super) fn transf_point(x: &mut f64, y: &mut f64, href: &[f64; 9], himg: &[f64; 9], scale: f64) {
    if det3(himg) == 0.0 {
        return;
    }
    let m = solve3x3(himg, href);
    let mut d = gemm31(&m, &[*x, *y, 1.0]);
    if scale != 1.0 {
        let s = [scale, 0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, 1.0];
        d = gemm31(&s, &d);
    }
    *x = d[0] / d[2];
    *y = d[1] / d[2];
}

fn corners(rx: usize, ry: usize) -> [(f64, f64); 4] {
    let (w, h) = (rx as f64 - 1.0, ry as f64 - 1.0);
    [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
}

struct FramingResult {
    htransf: [f64; 9],
    w: i32,
    h: i32,
}

/// The card keys of a WCS solution (`free_wcs` of the C: `fit->keywords.wcslib`): copying an
/// external reference's astrometry onto a frame must first drop the frame's own set, so the two
/// solutions never mix (e.g. CD against PC matrices).
fn is_wcs_key(k: &str) -> bool {
    matches!(
        k,
        "WCSAXES"
            | "WCSNAME"
            | "CTYPE1"
            | "CTYPE2"
            | "CUNIT1"
            | "CUNIT2"
            | "CRVAL1"
            | "CRVAL2"
            | "CRPIX1"
            | "CRPIX2"
            | "CDELT1"
            | "CDELT2"
            | "CROTA1"
            | "CROTA2"
            | "CD1_1"
            | "CD1_2"
            | "CD2_1"
            | "CD2_2"
            | "PC1_1"
            | "PC1_2"
            | "PC2_1"
            | "PC2_2"
            | "LONPOLE"
            | "LATPOLE"
            | "EQUINOX"
            | "RADESYS"
            | "RADECSYS"
            | "A_ORDER"
            | "B_ORDER"
            | "AP_ORDER"
            | "BP_ORDER"
    ) || k.starts_with("A_")
        || k.starts_with("B_")
        || k.starts_with("AP_")
        || k.starts_with("BP_")
}

/// `wcs_deepcopy(regargs->wcsref)` of applyreg.c:427: the (WCS cards of the) external reference.
fn ext_wcs_cards(meta: &astrot_core::Metadata) -> Vec<(String, astrot_core::CardValue, String)> {
    meta.cards.iter().filter(|c| is_wcs_key(&c.key)).map(|c| (c.key.clone(), c.value.clone(), c.comment.clone())).collect()
}

#[allow(clippy::too_many_arguments)]
fn compute_framing(
    seq: &Sequence,
    regs: &[RegParam],
    crit: &Criterion,
    framing: Framing,
    href: &[f64; 9],
    reference: usize,
    scale: f32,
    messages: &mut Vec<String>,
) -> std::result::Result<FramingResult, ()> {
    let size = |i: usize| -> (usize, usize) {
        if seq.is_variable { (seq.imgparam[i].rx.max(0) as usize, seq.imgparam[i].ry.max(0) as usize) } else { (seq.rx, seq.ry) }
    };
    // applyreg.c:110: `regargs->use_external_ref ? external_ref_rx : ...` -- the reference frame
    // of the framing IS the external reference when the sequence points to one.
    let (rx, ry) = if seq.ext_ref { (seq.ext_ref_rx as usize, seq.ext_ref_ry as usize) } else { size(reference) };
    let n = seq.number.max(0) as usize;
    let mut hshift = EYE;
    let (mut rx0, mut ry0) = (rx as i32, ry as i32);
    let mut ok = true;
    let transformed = |i: usize, h: &[f64; 9]| -> [(f64, f64); 4] {
        let (w, hh) = size(i);
        let mut pts = corners(w, hh);
        crate::parx::each_mut(&mut (pts)[..], |p| {
            transf_point(&mut p.0, &mut p.1, &regs[i].h, h, 1.0);
        });
        pts
    };
    let sorted = |pts: &[(f64, f64); 4]| {
        let mut xs = [pts[0].0, pts[1].0, pts[2].0, pts[3].0];
        let mut ys = [pts[0].1, pts[1].1, pts[2].1, pts[3].1];
        crate::parx::sort_total64(&mut xs[..]);
        crate::parx::sort_total64(&mut ys[..]);
        (xs, ys)
    };
    let overlap_check = |i: usize, h: &[f64; 9], messages: &mut Vec<String>| -> bool {
        let (xs, ys) = sorted(&transformed(i, h));
        if xs[3] < 0.0 || xs[0] > rx as f64 || ys[3] < 0.0 || ys[0] > ry as f64 {
            messages.push(format!("Image {} has no overlap with the reference", i + 1));
            return false;
        }
        true
    };
    match framing {
        Framing::Current => {
            for i in (0..n).filter(|&i| crit.accepts(seq, i)) {
                ok &= overlap_check(i, href, messages);
            }
        }
        Framing::Max => {
            let (mut xmin, mut xmax, mut ymin, mut ymax) = (f64::MAX, -f64::MAX, f64::MAX, -f64::MAX);
            for i in (0..n).filter(|&i| crit.accepts(seq, i)) {
                for (x, y) in transformed(i, href) {
                    xmin = xmin.min(x);
                    ymin = ymin.min(y);
                    xmax = xmax.max(x);
                    ymax = ymax.max(y);
                }
            }
            rx0 = xmax as i32 - xmin as i32 + 1;
            ry0 = ymax as i32 - ymin as i32 + 1;
            hshift[2] = f64::from(xmin as i32);
            hshift[5] = f64::from(ymin as i32);
        }
        Framing::Min => {
            let (mut xmin, mut xmax, mut ymin, mut ymax) = (-f64::MAX, f64::MAX, -f64::MAX, f64::MAX);
            for i in (0..n).filter(|&i| crit.accepts(seq, i)) {
                let (xs, ys) = sorted(&transformed(i, href));
                if xmin < xs[1] {
                    xmin = xs[1];
                }
                if ymin < ys[1] {
                    ymin = ys[1];
                }
                if xmax > xs[2] {
                    xmax = xs[2];
                }
                if ymax > ys[2] {
                    ymax = ys[2];
                }
            }
            rx0 = xmax as i32 - xmin as i32 + 1;
            ry0 = ymax as i32 - ymin as i32 + 1;
            if rx0 < 0 || ry0 < 0 {
                messages.push("The intersection of all images is null or negative".into());
                ok = false;
            }
            hshift[2] = f64::from(xmin as i32);
            hshift[5] = f64::from(ymin as i32);
        }
        Framing::Cog => {
            let (mut cogx, mut cogy, mut cnt) = (0.0f64, 0.0f64, 0usize);
            for i in (0..n).filter(|&i| crit.accepts(seq, i)) {
                let (w, hh) = size(i);
                let (mut cx, mut cy) = (w as f64 * 0.5, hh as f64 * 0.5);
                transf_point(&mut cx, &mut cy, &regs[i].h, href, 1.0);
                cogx += cx;
                cogy += cy;
                cnt += 1;
            }
            if cnt == 0 {
                return Err(());
            }
            cogx /= cnt as f64;
            cogy /= cnt as f64;
            let x0 = (cogx - rx as f64 * 0.5 - 0.5) as i32;
            let y0 = (cogy - ry as f64 * 0.5 - 0.5) as i32;
            messages.push(format!("Framing: Shift from reference origin: {x0}, {y0}"));
            hshift[2] = f64::from(x0);
            hshift[5] = f64::from(y0);
            let new_href = gemm33(href, &hshift);
            for i in (0..n).filter(|&i| crit.accepts(seq, i)) {
                ok &= overlap_check(i, &new_href, messages);
            }
        }
    }
    let htransf = gemm33(href, &hshift);
    let (w, h) = if scale != 1.0 { (((rx0 as f32) * scale).round() as i32, ((ry0 as f32) * scale).round() as i32) } else { (rx0, ry0) };
    if ok { Ok(FramingResult { htransf, w, h }) } else { Err(()) }
}

/// `map_image_coordinates_h` (cdrizzlemap.c:306-363): the pixel map of a frame, through its
/// distortion first when it has one (the S2D-undistorted grid, then `H`).
fn drizzle_pixmap(
    w: usize,
    h: usize,
    hh: &[f64; 9],
    dw: usize,
    dh: usize,
    scale: f32,
    fr_disto: Option<&DistoData>,
) -> astrot_ops::drizzle::ImgMap {
    match fr_disto {
        Some(d) if d.dtype != DistoType::None => {
            let (mut xm, mut ym): (Vec<f32>, Vec<f32>);
            let mut d2 = d.clone();
            if !(d.dtype == DistoType::MapS2D && d.xmap.is_some()) {
                d2.dtype = DistoType::S2D;
                init_disto_map(w, h, &mut d2);
            }
            let dm = if d.dtype == DistoType::MapS2D && d.xmap.is_some() { d } else { &d2 };
            xm = dm.xmap.clone().unwrap_or_else(|| {
                let mut v = vec![0.0f32; w * h];
                crate::parx::chunks_mut_enum(&mut v[..], w, |_, row| {
                    for (x, o) in row.iter_mut().enumerate() {
                        *o = x as f32;
                    }
                });
                v
            });
            ym = dm.ymap.clone().unwrap_or_else(|| {
                let mut v = vec![0.0f32; w * h];
                crate::parx::chunks_mut_enum(&mut v[..], w, |y, row| row.fill(y as f32));
                v
            });
            let hp = astrot_register::global::prepare_h(hh, f64::from(scale), h, dh);
            let harr: [f32; 9] = [
                hp[0] as f32,
                hp[1] as f32,
                hp[2] as f32,
                hp[3] as f32,
                hp[4] as f32,
                hp[5] as f32,
                hp[6] as f32,
                hp[7] as f32,
                hp[8] as f32,
            ];
            crate::parx::each_mut_zip_mut(&mut xm[..w * h], &mut ym[..w * h], |xm, ym| {
                let (x0, y0) = (*xm, *ym);
                let z = (1.0 / f64::from(x0 * harr[6] + y0 * harr[7] + harr[8])) as f32;
                *xm = (x0 * harr[0] + y0 * harr[1] + harr[2]) * z;
                *ym = (x0 * harr[3] + y0 * harr[4] + harr[5]) * z;
            });
            astrot_ops::drizzle::ImgMap { rx: w as i32, ry: h as i32, xmap: xm, ymap: ym }
        }
        _ => map_image_coordinates_h(w as i32, h as i32, hh, dw as i32, dh as i32, f64::from(scale)),
    }
}

/// `compute_max_drizzle_weights` (applyreg.c:896-1097): a frame of ones (the whole reference
/// with patches at the corners and the centre when there is distortion, else a tile of
/// `extent` pixels) drizzled through the identity, with the flat as a tiny weight map; the
/// largest hit count of each output channel. The weights saved per frame are divided by it.
fn compute_max_drizzle_weights(
    params: &DrizzleAlgParams,
    cfa: Option<&CfaPattern>,
    flat: Option<(&[f32], usize, usize)>,
    disto: Option<&DistoData>,
    ref_size: (usize, usize),
    messages: &mut Vec<String>,
) -> Result<[f32; 3]> {
    let cfadim = cfa.map_or(0, |c| c.dim);
    let patch_size_in = 20usize.max(cfadim) * 2;
    let extent = if params.scale >= 1.0 { patch_size_in } else { (patch_size_in as f32 / params.scale) as usize };
    let with_disto = disto.is_some_and(|d| d.dtype != DistoType::None);
    let (src_rx, src_ry) = if with_disto { ref_size } else { (extent, extent) };
    let mut buffer = vec![0.0f32; src_rx * src_ry];
    if with_disto {
        for y in 0..extent.min(src_ry) {
            for x in 0..extent.min(src_rx) {
                buffer[y * src_rx + x] = 1.0;
                buffer[y * src_rx + (src_rx - extent + x)] = 1.0;
                buffer[(src_ry - extent + y) * src_rx + x] = 1.0;
                buffer[(src_ry - extent + y) * src_rx + (src_rx - extent + x)] = 1.0;
            }
        }
        let (cx, cy) = (src_rx as i64 / 2 - extent as i64, src_ry as i64 / 2 - extent as i64);
        for y in 0..2 * extent as i64 {
            let yy = cy + y;
            if yy < 0 || yy >= src_ry as i64 {
                continue;
            }
            for x in 0..2 * extent as i64 {
                let xx = cx + x;
                if xx < 0 || xx >= src_rx as i64 {
                    continue;
                }
                buffer[yy as usize * src_rx + xx as usize] = 1.0;
            }
        }
    } else {
        buffer.iter_mut().for_each(|v| *v = 1.0);
    }
    // `(int)(src_rx * driz->scale)`
    let dst_rx = (src_rx as f32 * params.scale) as usize;
    let dst_ry = (src_ry as f32 * params.scale) as usize;
    let pixmap = drizzle_pixmap(src_rx, src_ry, &EYE, dst_rx, dst_ry, params.scale, if with_disto { disto } else { None });
    // the flat: the whole frame with distortion, else a tiny flat of its maxima
    let tiny: Vec<f32>;
    let weights: Option<&[f32]> = match flat {
        Some((f, _, _)) if with_disto => Some(f),
        Some((f, fw, fh)) => {
            let mut buf = vec![0.0f32; src_rx * src_ry];
            match cfa {
                None => {
                    let m = crate::parx::extremes(f).1;
                    // `!(m > 1e-3)` of the reference: a NaN statistic is invalid too
                    #[allow(clippy::neg_cmp_op_on_partial_ord)]
                    if !(m > 1e-3) {
                        messages.push("Drizzle: Statistics for drizzle flat on layer 0 is invalid.".into());
                        return Err(Error::param("seqapplyreg", "Could not init drizzle"));
                    }
                    buf.iter_mut().for_each(|v| *v = m);
                }
                Some(c) => {
                    // statistics(-(c + 1)): the maximum of each CFA channel of the flat
                    let higher = |a: [f32; 3], b: [f32; 3]| [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])];
                    let max = crate::parx::blocks(&f[..fw * fh], |first, part| {
                        let mut max = [f32::NEG_INFINITY; 3];
                        for (i, v) in part.iter().enumerate() {
                            let ch = astrot_ops::drizzle::fc(((first + i) / fw) as i32, ((first + i) % fw) as i32, c) as usize;
                            max[ch] = max[ch].max(*v);
                        }
                        max
                    })
                    .into_iter()
                    .fold([f32::NEG_INFINITY; 3], higher);
                    for (k, m) in max.iter().enumerate() {
                        // a NaN statistic is invalid too, as in the reference
                        #[allow(clippy::neg_cmp_op_on_partial_ord)]
                        if !(*m > 1e-3) {
                            messages.push(format!("Drizzle: Statistics for drizzle flat on layer {} is invalid.", k as i64 - 1));
                            return Err(Error::param("seqapplyreg", "Could not init drizzle"));
                        }
                    }
                    // flatbuf[i * src_rx + j] = max[FC_array(j, i)]
                    for i in 0..extent {
                        for j in 0..extent {
                            buf[i * src_rx + j] = max[astrot_ops::drizzle::fc(j as i32, i as i32, c) as usize];
                        }
                    }
                }
            }
            tiny = buf;
            Some(&tiny)
        }
        None => None,
    };
    let res = drizzle_frame(&buffer, src_rx as i32, src_ry as i32, weights, &pixmap, params, dst_rx as i32, dst_ry as i32, cfa)
        .map_err(|err| Error::param("seqapplyreg", format!("Could not init drizzle: {err}")))?;
    let n = res.rx as usize * res.ry as usize;
    let mut max = [1.0f32; 3];
    for c in 0..res.channels {
        let m = crate::parx::extremes(&res.counts[c * n..(c + 1) * n]).1;
        if m <= 1e-3 {
            messages.push(format!("Max drizzle weight for layer {c} is invalid."));
            return Err(Error::param("seqapplyreg", "Could not init drizzle"));
        }
        messages.push(format!("Max drizzle weight for layer {c}: {:.6}", m));
        max[c] = m;
    }
    Ok(max)
}

/// its own output size.
fn compute_hmax(himg: &[f64; 9], href: &[f64; 9], rx: usize, ry: usize, scale: f64) -> ([f64; 9], [f64; 9], usize, usize) {
    let (mut xmin, mut xmax, mut ymin, mut ymax) = (f64::MAX, -f64::MAX, f64::MAX, -f64::MAX);
    for (mut x, mut y) in corners(rx, ry) {
        transf_point(&mut x, &mut y, himg, href, scale);
        xmin = xmin.min(x);
        ymin = ymin.min(y);
        xmax = xmax.max(x);
        ymax = ymax.max(y);
    }
    let w = (xmax as i32 - xmin as i32 + 1).max(1) as usize;
    let h = (ymax as i32 - ymin as i32 + 1).max(1) as usize;
    let mut hs = EYE;
    hs[2] = xmin.round();
    hs[5] = ymin.round();
    let hh = solve3x3(href, himg);
    let mut hcorr = EYE;
    hcorr[2] = -hs[2] / scale;
    hcorr[5] = -hs[5] / scale;
    (gemm33(&hcorr, &hh), hs, w, h)
}

pub(crate) fn exec_seqapplyreg(e: &mut Engine, v: &Value) -> Result<Outcome> {
    seqapplyreg_on(e, v, None, false)
}

/// `seqapplyreg` on the sequence of the words, or on `held` when the caller already has it in
/// memory (the drizzle stage of `register`, which keeps its registration data unrounded).
/// With `global`, the output stage of a single-pass `register` (global.c): the reference of
/// the output sequence and of the input one is then the best frame (`sequence_find_refimage`
/// on the new registration data), not the frame the outputs are aligned on.
pub(crate) fn seqapplyreg_on(e: &mut Engine, v: &Value, held: Option<Sequence>, global: bool) -> Result<Outcome> {
    let params: ApplyRegParams = de(v)?;
    let words = params.args();
    let Some(first) = words.first() else {
        return Err(Error::param("seqapplyreg", "a sequence name is required"));
    };
    let t_start = std::time::Instant::now();
    let mut seq = match held {
        Some(s) => s,
        None => load_sequence(e, first)?,
    };
    astrot_core::live::progress("Registration: Applying existing data", 0.0);
    let p = WordsParams { words };
    let drizzle_sel = parse_drizzle_options(&p.words)?;
    let (cut, mut messages) = seq.leave_out_cut();
    // the engine CLI checks for -drizzle (`core/command.c`, `register` parsing).
    if drizzle_sel.is_some() {
        if seq.nb_layers != 1 {
            messages.push("This sequence is not mono / CFA, cannot drizzle.".into());
            return Err(Error::param("seqapplyreg", messages.join("\n")));
        }
        if seq.is_variable {
            messages.push("Cannot drizzle sequences with images of different sizes, aborting.".into());
            return Err(Error::param("seqapplyreg", messages.join("\n")));
        }
    }
    let Some(first_layer) = seq.registration_layer() else {
        return Err(Error::param("seqapplyreg", "No registration data exists for this sequence, aborting"));
    };
    let mut layer = first_layer;
    let mut reference = seq.find_refimage();
    let mut prefix = "r_".to_string();
    let mut interp = Interp::Cv(Interpolation::Lanczos4);
    let mut clamp = true;
    let mut framing = Framing::Current;
    let mut scale = 1.0f32;
    let mut fcfg = FilterConfig::default();
    for cur in &p.words[1..] {
        let cur = cur.as_str();
        if let Some(v) = cur.strip_prefix("-scale=") {
            match super::misc::strtod_prefix(v) {
                Some(x) if (0.1..=3.0).contains(&x) => scale = x as f32,
                _ => return Err(Error::param("-scale", format!("Invalid argument to {cur}, aborting."))),
            }
        } else if let Some(v) = cur.strip_prefix("-prefix=") {
            if v.is_empty() {
                return Err(Error::param("-prefix", format!("Missing argument to {cur}, aborting.")));
            }
            prefix = v.to_string();
        } else if cur == "-noclamp" {
            clamp = false;
        } else if let Some(v) = cur.strip_prefix("-interp=") {
            if v.is_empty() {
                return Err(Error::param("-interp", format!("Missing argument to {cur}, aborting.")));
            }
            interp = super::registration::parse_interp(v)
                .ok_or_else(|| Error::param("-interp", format!("Unknown transformation type {v}, aborting.")))?;
        } else if let Some(v) = cur.strip_prefix("-framing=") {
            if v.is_empty() {
                return Err(Error::param("-framing", format!("Missing argument to {cur}, aborting.")));
            }
            let l = v.to_ascii_lowercase();
            framing = if l.starts_with("current") {
                Framing::Current
            } else if l.starts_with("min") {
                Framing::Min
            } else if l.starts_with("max") {
                Framing::Max
            } else if l.starts_with("cog") {
                Framing::Cog
            } else {
                return Err(Error::param("-framing", format!("Unknown framing type {v}, aborting.")));
            };
        } else if let Some(v) = cur.strip_prefix("-layer=") {
            if seq.nb_layers == 1 {
                messages.push("This sequence is mono, ignoring layer number.".into());
                continue;
            }
            let Some(l2) = super::registration::strtoull(v) else {
                return Err(Error::param("-layer", format!("Unknown layer number {v}, must be between 0 and 2")));
            };
            if seq.regparam.get(l2 as usize).is_none_or(Option::is_none) {
                messages.push(format!("Registration data does not exist for layer #{l2}, will use layer #{layer} instead."));
                continue;
            }
            layer = l2 as usize;
        } else if cur == "-drizzle" || cur.starts_with("-pixfrac=") || cur.starts_with("-kernel=") || cur.starts_with("-flat=") {
            // drizzle options are consumed (and validated) by parse_drizzle_options above
        } else if let Some(r) = parse_filter_arg(cur, &mut fcfg) {
            if let Some(m) = r {
                messages.push(m);
            }
        } else {
            return Err(Error::param("seqapplyreg", format!("Unknown parameter {cur}, aborting.")));
        }
    }
    if matches!(interp, Interp::None | Interp::Cv(Interpolation::Area | Interpolation::Linear | Interpolation::Nearest)) {
        clamp = false;
    }
    if clamp && drizzle_sel.is_none() {
        // With drizzle there is no interpolation: dobox does the resampling instead.
        messages.push("Interpolation clamping active".into());
    }
    // The lines logged before the failure go to the log, the error is the reason alone.
    let fail = |mut messages: Vec<String>, m: &str| -> Result<Outcome> {
        astrot_core::live::flush(&mut messages);
        Err(Error::param("seqapplyreg", m.to_string()))
    };

    // ---- register_apply_reg
    let mut crit = match convert(&fcfg, &seq, &mut messages) {
        Ok(c) => c,
        Err(m) => return fail(messages, &m),
    };
    messages.push(crit.describe(&seq));
    // check_before_applyreg
    let n = seq.number.max(0) as usize;
    let mut regs: Vec<RegParam> = seq.regparam[layer].clone().unwrap_or_default();
    let seq_ref = if seq.reference_image >= 0 { seq.reference_image as usize } else { seq.find_refimage() };
    if guess_transform_from_h(&regs[seq_ref].h) == -2 {
        return fail(messages, "The reference image has a null matrix and was not previously aligned, choose another one, aborting");
    }
    let (mut tmin, mut tmax) = (3, -3);
    let mut sel_changed = false;
    for (i, r) in regs.iter().enumerate().take(n) {
        let t = guess_transform_from_h(&r.h);
        tmax = tmax.max(t);
        tmin = tmin.min(t);
        if t == -2 {
            seq.imgparam[i].incl = false;
            sel_changed = true;
        }
    }
    if sel_changed {
        seq.fix_selnum();
    }
    let is_drizzle = drizzle_sel.is_some();
    if tmax > 0 && interp == Interp::None && !is_drizzle {
        return fail(
            messages,
            &format!(
                "Applying registration computed with higher degree of freedom ({}) than shift is not allowed when interpolation is set to none, aborting",
                (tmax + 1) * 2
            ),
        );
    }
    if !is_drizzle && interp == Interp::None && (scale != 1.0 || matches!(framing, Framing::Max | Framing::Min)) {
        return fail(
            messages,
            "Applying registration with changes in output image size is not allowed when interpolation is set to none , aborting",
        );
    }
    if !is_drizzle && interp == Interp::None && seq.is_variable {
        return fail(
            messages,
            "Applying registration on images with different sizes when interpolation is set to none is not allowed, aborting",
        );
    }
    if tmax == -1 {
        return fail(messages, "Existing registration data is a set of identity matrices, no transformation would be applied, aborting");
    }
    if tmax == -2 || seq.selnum <= 1 {
        return fail(messages, "Existing registration data is a set of null matrices, no transformation would be applied, aborting");
    }
    if tmin == -2 {
        messages.push("Some images were not registered, excluding them".into());
        fcfg.included = true;
        crit = match convert(&fcfg, &seq, &mut messages) {
            Ok(c) => c,
            Err(m) => return fail(messages, &m),
        };
    }
    if framing == Framing::Cog && seq.is_variable {
        return fail(messages, "Framing method \"cog\" requires all images to be of same size, aborting");
    }
    if !crit.accepts(&seq, seq_ref) {
        if framing == Framing::Current {
            messages.push("Reference image is not included in the filtered list, aborting".into());
            return fail(messages, "This is not compatible with framing mode \"current\", change reference image");
        }
        if let Some(i) = (0..n).find(|&i| crit.accepts(&seq, i)) {
            reference = i;
        }
        messages.push(format!("Reference image is not included in the filtered list, using image #{} instead", reference + 1));
    }
    // applyreg.c:1183-1203: a plate solved sequence is registered again from the solutions of the
    // frames kept (`collect_sequence_astrometry` and `compute_Hs_from_astrometry`).
    let mut astro_wcsref: Option<super::astrometric::TanWcs> = None;
    let astrometric = seq.distoparam(layer).is_some_and(|d| d.source == DistoSource::Files);
    if astrometric {
        let mut solutions: Vec<Option<super::astrometric::TanWcs>> = vec![None; n];
        let mut unselected = false;
        for (i, solution) in solutions.iter_mut().enumerate() {
            if !crit.accepts(&seq, i) {
                continue;
            }
            let meta = seq
                .frame_metadata(i)
                .map_err(|_| Error::param("seqapplyreg", format!("Could not load image {} from sequence {}", i + 1, seq.name)))?;
            *solution = super::astrometric::TanWcs::from_meta(&meta);
            if solution.is_none() {
                messages.push(format!("Image {} has not been plate-solved, unselecting", i + 1));
                seq.imgparam[i].incl = false;
                unselected = true;
            }
        }
        if unselected {
            seq.fix_selnum();
            fcfg.included = true;
            crit = match convert(&fcfg, &seq, &mut messages) {
                Ok(c) => c,
                Err(m) => return fail(messages, &m),
            };
        }
        let astro_framing = match framing {
            Framing::Current => super::astrometric::AstroFraming::Current,
            Framing::Max => super::astrometric::AstroFraming::Max,
            _ => super::astrometric::AstroFraming::Mean,
        };
        let frame_size = |i: usize| -> (usize, usize) {
            if seq.is_variable { (seq.imgparam[i].rx.max(0) as usize, seq.imgparam[i].ry.max(0) as usize) } else { (seq.rx, seq.ry) }
        };
        let Some(reg) = super::astrometric::compute_hs_from_astrometry(&solutions, &frame_size, reference, astro_framing) else {
            return fail(messages, "Could not compute the astrometric registration, aborting");
        };
        messages.extend(reg.log);
        crate::parx::each_mut_zip(&mut (regs)[..], &(reg.h)[..], |r, h| {
            if let Some(h) = h {
                r.h = *h;
            }
        });
        astro_wcsref = Some(reg.wcsref);
        // The matrices of the mosaic stay in the sequence.
        seq.regparam[layer] = Some(regs.clone());
        seq.reference_image = reference as i32;
        seq.write()?;
    }
    let mut indices = crit.indices(&seq);
    indices.retain(|i| !cut.contains(i));
    // applyreg.c:1211-1237: on an ext_ref sequence the H matrices are absolute (wrt the ext
    // reference): Htransf is the identity. If the ext file cannot be read back, seqapplyreg
    // falls back on the internal reference image and the sequence forgets its ext_ref.
    // compute_Hs_from_astrometry: the matrices are already relative to the output frame.
    let mut href = if astrometric { EYE } else { regs[reference].h };
    let mut ext_ref_wcs: Vec<(String, astrot_core::CardValue, String)> = Vec::new();
    if seq.ext_ref {
        match seq.ext_ref_path.as_deref().map(|p| astrot_fits::read_metadata(e.cwd.join(p))) {
            Some(Ok((meta, _, _))) => {
                // dimensions for the framing come from the .seq itself (ext_ref_rx/ry)
                href = EYE;
                if astrot_core::wcs::Wcs::from_meta(&meta).is_some() {
                    // `has_wcs(&ext_fit)`: the outputs inherit this astrometry (applyreg.c:1217)
                    ext_ref_wcs = ext_wcs_cards(&meta);
                }
            }
            _ => {
                messages.push(format!("Could not load external reference from {}, ignoring", seq.ext_ref_path.as_deref().unwrap_or("")));
                seq.ext_ref = false;
                seq.ext_ref_path = None;
            }
        }
    }

    // check_applyreg_output
    let Ok(fr) = compute_framing(&seq, &regs, &crit, framing, &href, reference, scale, &mut messages) else {
        return fail(messages, "Unselect the images generating the error or change framing method to max");
    };
    if fr.w.max(fr.h) > 32767 {
        messages.push("Images will be larger than what can be displayed for now.".into());
        messages.push("Tune scale ratio to get max dimension smaller than 32767 pixels.".into());
    }
    let (rx0, ry0) = if seq.is_variable {
        (f64::from(seq.imgparam[reference].rx), f64::from(seq.imgparam[reference].ry))
    } else {
        (seq.rx as f64, seq.ry as f64)
    };
    if f64::from(fr.w) < rx0 * 0.1 || f64::from(fr.h) < ry0 * 0.1 {
        messages.push("The output sequence is too small compared to reference image (too much rotation or little overlap?)".into());
        return fail(messages, "You should change framing method, aborting");
    }

    // apply_reg_prepare_hook
    messages.push(format!("Applying existing registration from layer #{layer} to transform the images"));
    // initialize_drizzle_params: log, flat weight map and compiled CFA pattern.
    let mut driz_flat: Option<Vec<f32>> = None;
    let mut driz_cfa: Option<CfaPattern> = None;
    if let Some(sel) = &drizzle_sel {
        for line in astrot_ops::drizzle::drizzle_params_log(&sel.params) {
            messages.push(line);
        }
        // -flat=<file>: read the master flat (32-bit float after load).
        if let Some(flat_path) = &sel.flat_path {
            let fp = {
                let cand = std::path::PathBuf::from(flat_path);
                if cand.is_absolute() { cand } else { e.cwd.join(cand) }
            };
            match astrot_io::load(&fp) {
                Err(err) => return fail(messages, &format!("NOT USING FLAT: cannot open the file ({err})")),
                Ok(flat) => {
                    if flat.channels() != seq.nb_layers.max(1) as usize {
                        return fail(messages, "NOT USING FLAT: number of channels is different");
                    }
                    if flat.width() != seq.rx || flat.height() != seq.ry {
                        return fail(messages, "NOT USING FLAT: image dimensions are different");
                    }
                    let fr = read_frame(&fp)?;
                    driz_flat = Some(fr.planes.into_iter().next().unwrap_or_default());
                    messages.push("Master flat read for use as initial pixel weight".into());
                }
            }
        }
        // CFA of the reference image: mono images declared with a Bayer pattern get
        // drizzle-debayered (3 output channels); X-Trans patterns are refused.
        if seq.image_path(reference).is_some() {
            let (meta, size) = seq.frame_header(reference)?;
            if size[2] == 1 && meta.bayer_pattern().is_some() {
                // get_compiled_pattern: the pattern of the header adjusted to the row order
                // (a bottom-up frame swaps the rows) and to the Bayer offsets
                match super::cfa::bayer_of_header(&meta, size[1]) {
                    Some(b) => {
                        let mut pattern = [0u8; 36];
                        pattern[..4].copy_from_slice(&b.compiled());
                        driz_cfa = Some(CfaPattern { pattern, dim: 2 });
                    }
                    None => return fail(messages, "Cannot use drizzle on non-bayer sensors, aborting."),
                }
            }
        }
    } else if seq.image_path(reference).is_some() {
        let (meta, size) = seq.frame_header(reference)?;
        if super::stars::is_cfa_header(&meta, size[2]) {
            messages.push("Applying interpolation on a sequence opened as CFA is a bad idea.".into());
        }
    }
    // layer_has_distortion of applyreg.c:1183: the D line of the input .seq enables undistortion.
    let distoparam = seq.distoparam(layer);
    // init_disto_data of applyreg.c:1253
    let mut disto_setup: Option<super::registration::DistoSetup> = None;
    if let Some(dp) = &distoparam {
        if dp.source != DistoSource::Undef {
            messages.push("Distortion data was found in the sequence file, undistortion will be applied".to_string());
        }
        let drizzle = drizzle_sel.is_some();
        match dp.source {
            DistoSource::Undef => {}
            DistoSource::Image | DistoSource::File | DistoSource::FileComet => {
                // init_disto_data DISTO_FILE trunk (DISTO_IMAGE is stored as FILE + a saved .wcs)
                if let Some(f) = &dp.filename {
                    let path = e.cwd.join(f);
                    let (meta, _, _) = astrot_fits::read_metadata(&path)
                        .map_err(|_| Error::param("seqapplyreg", "Could not load FITS file for distortion".to_string()))?;
                    if meta.get_i64("A_ORDER").is_none() {
                        messages.push("Selected file has no distortion information".to_string());
                    } else {
                        disto_setup = Some(super::registration::DistoSetup {
                            map: init_disto_data_from_meta(&meta, drizzle, true),
                            per_frame: None,
                            param: dp.clone(),
                        });
                        messages.push("Distortion data is valid and will be used".to_string());
                    }
                }
                // DISTO_FILE_COMET without filename: no undistortion data (WCS reframe only)
            }
            DistoSource::Master => {
                // as init_disto_setup of register: per-frame masters, one fits per included frame.
                // The D line may carry an empty filename: applyreg.c then falls back on the
                // prepro preferences (use_disto_lib must be enabled, disto_lib must be set).
                let from_prefs = dp.filename.as_deref().is_none_or(str::is_empty);
                let use_lib = e.prefs.get("gui_prepro.use_disto_lib").is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
                let pattern: Option<String> = if from_prefs {
                    if !use_lib {
                        messages.push("undistort set to DISTO_UNDEF: nothing to correct".to_string());
                        None
                    } else {
                        match e.prefs.get("gui_prepro.disto_lib").filter(|s| !s.is_empty()) {
                            Some(lib) => Some(lib.clone()),
                            None => {
                                return fail(
                                    messages,
                                    "Sequence file points to master distorsion file but its specification is empty in the preferences",
                                );
                            }
                        }
                    }
                } else {
                    dp.filename.clone()
                };
                let mut per_frame: Vec<Option<DistoData>> = Vec::new();
                if let Some(pattern) = pattern {
                    let mut found = false;
                    let wanted: std::collections::HashSet<usize> = indices.iter().copied().collect();
                    for i in 0..n {
                        if !wanted.contains(&i) {
                            per_frame.push(None);
                            continue;
                        }
                        let fmeta = seq
                            .frame_metadata(i)
                            .map_err(|_| Error::param("seqapplyreg", format!("Could not load image# {}, aborting", i + 1)))?;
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
                            return fail(messages, "Could not parse master file name for distortion, aborting");
                        };
                        let (meta, _, _) = match astrot_fits::read_metadata(e.cwd.join(wcsname)) {
                            Ok(t) => t,
                            Err(_) => return fail(messages, "Could not load master file for distortion, aborting"),
                        };
                        if meta.get_i64("A_ORDER").is_some() {
                            found = true;
                            per_frame.push(init_disto_data_from_meta(&meta, drizzle, false));
                        } else {
                            per_frame.push(None);
                        }
                    }
                    if found {
                        disto_setup = Some(super::registration::DistoSetup { map: None, per_frame: Some(per_frame), param: dp.clone() });
                        messages.push("Distortion data is valid and will be used".to_string());
                    } else {
                        messages.push("undistort set to DISTO_UNDEF: nothing to correct".to_string());
                    }
                }
            }
            DistoSource::Files => {
                // DISTO_FILES: the SIP keywords of every frame itself (sequence plate solve)
                let mut per_frame: Vec<Option<DistoData>> = Vec::new();
                let mut found = false;
                for i in 0..n {
                    let meta = seq
                        .frame_metadata(i)
                        .map_err(|_| Error::param("seqapplyreg", format!("image {} of sequence {} not found", i + 1, seq.name)))?;
                    if meta.get_i64("A_ORDER").is_some() {
                        found = true;
                        per_frame.push(init_disto_data_from_meta(&meta, drizzle, false));
                    } else {
                        per_frame.push(None);
                    }
                }
                if found {
                    disto_setup = Some(super::registration::DistoSetup { map: None, per_frame: Some(per_frame), param: dp.clone() });
                    messages.push("Distortion data is valid and will be used".to_string());
                } else {
                    messages.push("undistort set to DISTO_UNDEF: nothing to correct".to_string());
                }
            }
        }
    }
    // initialize_drizzle_params: the largest weight of each channel, unless the weights are
    // saved in 32 bits (`drizz_weight_match_bitpix` and a float or 16-bit-forced sequence)
    let match_bitpix = super::settings::pref_bool(e, "drizz_weight_match_bitpix");
    let force16_pref = e.save_format == astrot_core::SampleFormat::U16;
    let mut max_weight = [1.0f32; 3];
    if let Some(sel) = &drizzle_sel
        && !(match_bitpix && !force16_pref)
    {
        let rdisto: Option<&DistoData> = disto_setup.as_ref().and_then(|ds| match (&ds.map, &ds.per_frame) {
            (Some(m), _) => Some(m),
            (None, Some(pf)) => pf.get(reference).and_then(|x| x.as_ref()),
            _ => None,
        });
        let flat = driz_flat.as_deref().map(|f| (f, seq.rx, seq.ry));
        max_weight = compute_max_drizzle_weights(&sel.params, driz_cfa.as_ref(), flat, rdisto, (seq.rx, seq.ry), &mut messages)?;
    }
    // could not init the map as apply_reg_prepare_hook does (drizzle uses the per-frame maps)
    let disto_setup = disto_setup.map(|mut ds| {
        if ds.map.is_some()
            && drizzle_sel.is_none()
            && let Some(m) = ds.map.as_mut()
            && !init_disto_map(seq.rx.max(1) as usize, seq.ry.max(1) as usize, m)
        {
            messages.push("Could not init distortion mapping".to_string());
        }
        ds
    });
    // DISTO_FILE_COMET: the reference date from the reference frame (applyreg.c:1290-1300)
    let comet_ref_date: Option<f64> = if distoparam.as_ref().is_some_and(|dp| dp.source == DistoSource::FileComet) {
        match seq.frame_metadata(reference) {
            Ok(meta) => meta
                .get_str("DATE-OBS")
                .and_then(|d| astrot_stack::dates::parse_fits_date(d.trim().trim_matches('\'')))
                .map(|dt| astrot_stack::dates::julian(&dt) * 86400.0),
            Err(_) => None,
        }
    } else {
        None
    };

    // Weight cache folder, like the engine's drizztmp, created only when drizzling.
    if drizzle_sel.is_some() {
        let drizz_dir = e.cwd.join("drizztmp");
        if !drizz_dir.exists() {
            std::fs::create_dir_all(&drizz_dir)
                .map_err(|e2| Error::param("seqapplyreg", format!("Cannot create the drizzle weight folder: {e2}")))?;
        }
    }
    let ext = super::seqproc::fits_ext(e);
    for i in 0..n {
        let name = super::seqproc::prefixed_name(&seq, &prefix, seq.imgparam[i].filenum, &ext);
        let _ = std::fs::remove_file(e.cwd.join(name));
    }

    // apply_reg_image_hook
    let force16 = e.save_format == astrot_core::SampleFormat::U16;
    let cv_interp = match interp {
        Interp::Cv(i) => i,
        Interp::None => Interpolation::Nearest,
    };
    let mut out_img: Vec<ImgParam> = Vec::new();
    let mut out_reg: Vec<RegParam> = Vec::new();
    let mut failed = 0usize;
    let mut new_ref_index: i32 = -1;
    // generic_sequence_worker: the frames are transformed by parallel workers, as many as the memory
    // allows. A drizzle has its map of the coordinates (two numbers a pixel) and its weights as well.
    let (out_w, out_h) = (fr.w.max(1) as usize, fr.h.max(1) as usize);
    let workers = if drizzle_sel.is_some() {
        use astrot_seq::parallel::image_mb;
        let layers = if driz_cfa.is_some() { 3 } else { seq.nb_layers.max(1) as usize };
        let required = image_mb(seq.rx, seq.ry, 2 * layers + 2, 4) + 6 * image_mb(out_w, out_h, layers, 4);
        astrot_seq::parallel::parallel_images(required, indices.len())
    } else {
        let required = super::registration::registration_memory_mb(
            &seq,
            out_w.min(seq.rx),
            out_h.min(seq.ry),
            f64::from(scale),
            clamp,
            disto_setup.is_some(),
        );
        astrot_seq::parallel::parallel_images(required, indices.len())
    };
    messages.push(format!("Apply registration: with the current memory and thread limits, up to {workers} thread(s) can be used"));
    messages.push("Apply registration: processing...".to_string());
    astrot_core::live::flush(&mut messages);
    let progress = astrot_seq::parallel::Progress::new("Apply registration", indices.len());
    let numbered: Vec<(usize, usize)> = indices.iter().copied().enumerate().collect();
    let e_shared: &Engine = &*e;
    let seq_shared: &Sequence = &seq;
    let regs_shared: &[RegParam] = &regs;
    let frames = astrot_seq::parallel::map_ordered(&numbered, workers, |&(_out_index, i)| -> Result<Option<(ImgParam, RegParam)>> {
        let e = e_shared;
        let seq = seq_shared;
        let regs = regs_shared;
        let himg = regs[i].h;
        if guess_transform_from_h(&himg) == -2 {
            return Ok(None);
        }
        let path =
            seq.image_path(i).ok_or_else(|| Error::param("seqapplyreg", format!("image {} of sequence {} not found", i + 1, seq.name)))?;
        let warped_only = drizzle_sel.is_none() && disto_setup.is_none() && matches!(interp, Interp::Cv(_));
        let mut frm = if warped_only { super::registration::read_frame_once(seq, i)? } else { read_seq_frame(seq, i)? };
        let (w, h) = (frm.img.width(), frm.img.height());
        let file_of = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        astrot_core::live::reading_fits(&file_of(&path), frm.img.channels(), w, h, 32);
        // Only the header of the frame is needed from here on: its samples are released, or warped as
        // they are when no plane was taken out of them.
        let cn = frm.img.channels();
        let shell = frm.img.with_data(1, 1, cn, vec![0.0; cn])?;
        let whole = std::mem::replace(&mut frm.img, shell);
        let samples = if frm.planes.is_empty() { Some(whole.into_data()) } else { None };
        let (hh, hs, dw, dh) = if framing == Framing::Max {
            compute_hmax(&himg, &fr.htransf, w, h, f64::from(scale))
        } else {
            (solve3x3(&fr.htransf, &himg), EYE, fr.w.max(1) as usize, fr.h.max(1) as usize)
        };
        // apply_reg_image_hook:409-413: the distortion of the frame (shared map or per-frame)
        let fr_disto: Option<&DistoData> = disto_setup.as_ref().and_then(|ds| match (&ds.map, &ds.per_frame) {
            (Some(m), _) => Some(m),
            (None, Some(pf)) => pf.get(i).and_then(|x| x.as_ref()),
            _ => None,
        });
        let (mut out, ow, oh) = if let Some(sel) = &drizzle_sel {
            // apply_reg_image_hook, drizzle path: per-frame dobox instead of warpPerspective.
            // map_image_coordinates_h of cdrizzlemap.c:324-346: with distortion the source grid
            // is the S2D-undistorted one first, then H is applied on top of it.
            let pixmap = drizzle_pixmap(w, h, &hh, dw, dh, scale, fr_disto);
            let res = drizzle_frame(
                &frm.planes[0],
                w as i32,
                h as i32,
                driz_flat.as_deref(),
                &pixmap,
                &sel.params,
                dw as i32,
                dh as i32,
                driz_cfa.as_ref(),
            )
            .map_err(|err| Error::param("seqapplyreg", format!("Drizzle error on image {}: {err}", i + 1)))?;
            let (ow, oh) = (res.rx as usize, res.ry as usize);
            // Split the planar output into per-channel planes.
            // The kernels multiply the samples by the square of the scale: at 2x whatever is above
            // 0.25 would be cut by the stacking. The frame gets the brightness it had back.
            let gain = 1.0f32 / (sel.params.scale * sel.params.scale);
            let chans: Vec<Vec<f32>> = crate::parx::task_range(res.channels, |c| {
                crate::parx::map_collect(&res.data[c * ow * oh..(c + 1) * ow * oh], |v| v * gain)
            });
            let mut img = image_from_planes(&frm.img, &chans, ow, oh)?;
            if driz_cfa.is_some() {
                // clear_Bayer_information: the output is debayered RGB.
                img.meta.remove("BAYERPAT");
                img.meta.remove("BAYERRATIO");
                img.meta.remove("XTRANS");
                img.meta.remove("LIBRAW");
            }
            // Save the drizzle weights in the drizztmp folder (float32).
            let wname = super::seqproc::prefixed_name(seq, &prefix, seq.imgparam[i].filenum, ".fit");
            // applyreg.c:617-633: renormed to [0, 1] by the largest weight and saved in 8 bits,
            // unless the weights match the bit depth of the sequence
            let mut counts = res.counts;
            let byte_seq = seq.bitpix == 8;
            if !match_bitpix {
                let np = ow * oh;
                for c in 0..res.channels {
                    let factor = 1.0f32 / max_weight[c];
                    crate::parx::each_mut(&mut counts[c * np..(c + 1) * np], |v| *v *= factor);
                }
            }
            let wformat = if !match_bitpix || byte_seq { astrot_core::SampleFormat::U8 } else { astrot_core::SampleFormat::F32 };
            let wimg = Image::from_planar(ow, oh, res.channels, counts)?;
            astrot_fits::write_image(e.cwd.join("drizztmp").join(&wname), &wimg, wformat)
                .map_err(|err| Error::param("seqapplyreg", format!("Error saving the drizzle weights for image {}: {err}", i + 1)))?;
            (img, ow, oh)
        } else {
            match interp {
                Interp::Cv(_) => {
                    let scale = f64::from(scale);
                    let planes = std::mem::take(&mut frm.planes);
                    let top_down = frm.img.meta.display_top_down;
                    let warped = match (fr_disto, samples) {
                        (Some(d @ DistoData { dtype: DistoType::MapD2S | DistoType::D2S, .. }), _) => image_from_planes(
                            &frm.img,
                            &transform_planes_disto(&planes, w, h, dw, dh, &hh, scale, cv_interp, clamp, d),
                            dw,
                            dh,
                        )?,
                        (_, samples) => {
                            use astrot_register::global::{transform_buffer_to_planar, transform_to_planar};
                            let data = if let Some(data) = samples {
                                transform_buffer_to_planar(data, cn, w, h, dw, dh, &hh, scale, cv_interp, clamp, top_down)
                            } else if force16 && frm.was_ushort {
                                // `force_float` is off in 16-bit mode: the words themselves are interpolated.
                                let words = crate::parx::tasks(&planes[..], |p| {
                                    p.iter().map(|&v| (f64::from(v) * 65535.0).round() as u16).collect::<Vec<u16>>()
                                });
                                drop(planes);
                                let warped = transform_to_planar(words, w, h, dw, dh, &hh, scale, cv_interp, clamp, top_down);
                                crate::parx::map_collect(&warped[..], |&v| f32::from(v) * (1.0f32 / 65535.0))
                            } else {
                                transform_to_planar(planes, w, h, dw, dh, &hh, scale, cv_interp, clamp, top_down)
                            };
                            let mut out = frm.img.with_data(dw, dh, cn, data)?;
                            out.meta.plan_float = true;
                            out
                        }
                    };
                    (warped, dw, dh)
                }
                Interp::None => (image_from_planes(&frm.img, &shift_planes(&frm.planes, w, h, &hh), w, h)?, w, h),
            }
        };
        if let Some(wcsref) = &astro_wcsref {
            // applyreg.c:416-446: the solution of the frame gives way to the one of the output.
            let keys: Vec<String> = out.meta.cards.iter().filter(|c| is_wcs_key(&c.key)).map(|c| c.key.clone()).collect();
            for k in keys {
                out.meta.remove(&k);
            }
            let framed = if framing == Framing::Max {
                // Hshift = Hs (without the scale), composed with the shift of the framing.
                let sc = f64::from(scale);
                let mut shift = EYE;
                shift[2] = -(fr.htransf[2] + hs[2] / sc);
                shift[5] = fr.htransf[5] + hs[5] / sc + f64::from((dh as f64 / sc) as i32) - h as f64;
                wcsref.reframed(&shift)
            } else {
                Some(wcsref.clone())
            };
            if let Some(framed) = framed {
                for (k, v, c) in framed.cards() {
                    out.meta.set(k, v, c);
                }
            }
        }
        if !ext_ref_wcs.is_empty() {
            // applyreg.c:424-427: `if (has_wcs(fit) || (seq->ext_ref && regargs->wcsref))` -> the
            // current solution is dropped and the external reference's one is written instead
            // (the comet/scale reframes below then operate on it, in the engine's order).
            let keys: Vec<String> = out.meta.cards.iter().filter(|c| is_wcs_key(&c.key)).map(|c| c.key.clone()).collect();
            for k in keys {
                out.meta.remove(&k);
            }
            for (k, v, c) in &ext_ref_wcs {
                out.meta.set(k, v.clone(), c);
            }
        }
        // Without a solution shared by the outputs, the frame keeps its own: it follows the
        // pixels through the warp just applied (scale included), so every star keeps its place
        // on the sky. A frame whose distortion was taken out by the warp keeps its header.
        let own_wcs_moved = astro_wcsref.is_none()
            && ext_ref_wcs.is_empty()
            && fr_disto.is_none_or(|d| d.dtype == DistoType::None)
            && astrot_core::wcs::Wcs::from_meta(&out.meta).is_some();
        if own_wcs_moved {
            let (m, t) = if interp == Interp::None && drizzle_sel.is_none() {
                let (dx, dy) = (hh[2], -hh[5]);
                let (sx, sy) = (astrot_stats::robust::round_to_int(dx), astrot_stats::robust::round_to_int(dy));
                ([1.0, 0.0, 0.0, 1.0], [f64::from(sx), f64::from(sy)])
            } else {
                let k = astrot_register::global::prepare_h(&hh, f64::from(scale), h, oh);
                let m = [k[0], k[1], k[3], k[4]];
                (m, [k[2] + 1.0 - m[0] - m[1], k[5] + 1.0 - m[2] - m[3]])
            };
            astrot_core::wcs::remap_pixels(&mut out.meta, m, t);
        }
        // DISTO_FILE_COMET with a velocity: reframe_wcs of the comet shift before writing
        // (applyreg.c:420-429; a pure translation with h02 = -reg.x, h12 = +reg.y).
        if let (Some(t0), Some(dp)) = (comet_ref_date, &distoparam)
            && dp.source == DistoSource::FileComet
            && dp.velocity.is_some_and(|(vx, vy)| vx != 0.0 || vy != 0.0)
            && let Some(dt_s) = out
                .meta
                .get_str("DATE-OBS")
                .and_then(|d| astrot_stack::dates::parse_fits_date(d.trim().trim_matches('\'')))
                .map(|dt| astrot_stack::dates::julian(&dt) * 86400.0)
        {
            let (vx, vy) = dp.velocity.unwrap_or((0.0, 0.0));
            let dt_h = ((dt_s - t0) / 3600.0) as f32; // get_comet_shift: hours
            // Hshift: h02 = -reg.x, h12 = +reg.y (applyreg.c:425-426)
            // Hshift: h02 = -reg.x, h12 = +reg.y (applyreg.c:425-426)
            let (rx, ry) = (-(dt_h * vx), dt_h * vy);
            if out.meta.card("CRPIX1").is_some()
                && out.meta.card("CRPIX2").is_some()
                && let (Some(c1), Some(c2)) = (out.meta.get_f64("CRPIX1"), out.meta.get_f64("CRPIX2"))
            {
                out.meta.set("CRPIX1", astrot_core::CardValue::Real(c1 + f64::from(rx)), "Axis1 reference pixel");
                out.meta.set("CRPIX2", astrot_core::CardValue::Real(c2 + f64::from(ry)), "Axis2 reference pixel");
            }
        }
        let mut r = RegParam { h: hs, ..regs[i] };
        r.quality = 0.0;
        if scale != 1.0 {
            let inv_scale = 1.0 / f64::from(scale);
            // Pixel size shrinks by the scale factor (the same sky is spread over more pixels).
            for key in ["XPIXSZ", "YPIXSZ"] {
                if let Some(v) = out.meta.get_f64(key) {
                    out.meta.set(key, astrot_core::CardValue::Real(v * inv_scale), "");
                }
            }
            // WCS propagation: scale the CD matrix and CDELT by 1/scale, and CRPIX by scale.
            // This keeps the sky coordinates of every pixel correct after resampling.
            if !own_wcs_moved {
                for key in ["CD1_1", "CD1_2", "CD2_1", "CD2_2", "CDELT1", "CDELT2"] {
                    if let Some(v) = out.meta.get_f64(key) {
                        out.meta.set(key, astrot_core::CardValue::Real(v * inv_scale), "");
                    }
                }
                for key in ["CRPIX1", "CRPIX2"] {
                    if let Some(v) = out.meta.get_f64(key) {
                        out.meta.set(key, astrot_core::CardValue::Real(v * f64::from(scale)), "");
                    }
                }
            }
            r.fwhm *= scale;
            r.weighted_fwhm *= scale;
        }
        let filenum = seq.imgparam[i].filenum;
        let name = super::seqproc::prefixed_name(seq, &prefix, filenum, &ext);
        let ushort_out = force16 && frm.was_ushort;
        write_frame(&e.cwd.join(&name), &out, ushort_out)?;
        astrot_core::live::saving_fits(&name, out.channels(), ow, oh, if ushort_out { 16 } else { 32 });
        progress.image_done(i, &file_of(&path));
        Ok(Some((ImgParam { filenum, incl: true, rx: ow as i32, ry: oh as i32 }, r)))
    });
    for (&(out_index, i), frame) in numbered.iter().zip(frames) {
        match frame? {
            Some((img, r)) => {
                if i == reference {
                    new_ref_index = out_index as i32;
                }
                out_img.push(img);
                out_reg.push(r);
            }
            None => failed += 1,
        }
    }
    astrot_core::live::sequence_done(t_start, failed, indices.len());
    seq.fix_selnum();
    let new_total = indices.len() - failed;
    if new_total <= 1 {
        messages.push("No image was registered to the reference".into());
        return fail(messages, "Transformation aborted.");
    }
    messages.push("Applying registration completed.".into());
    messages.push(if indices.len() == 1 { "1 image processed.".into() } else { format!("{} images processed.", indices.len()) });
    messages.push(format!("Total: {failed} failed, {new_total} exported."));

    // create_output_sequence_for_registration
    let base = std::path::Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let rname = format!("{prefix}{base}");
    let mut rseq = Sequence::new_regular(e.cwd.clone(), rname.clone(), out_img[0].filenum, new_total as i32, seq.fixed);
    rseq.imgparam = out_img;
    rseq.nb_layers = if drizzle_sel.is_some() && driz_cfa.is_some() { 3 } else { seq.nb_layers };
    rseq.is_drizzle = drizzle_sel.is_some();
    rseq.selnum = new_total as i32;
    // a Bayer drizzle writes RGB frames: their registration data go to the green layer
    let mut rregs: Vec<Option<Vec<RegParam>>> = vec![None; rseq.nb_layers.max(1) as usize];
    let out_layer = if drizzle_sel.is_some() && driz_cfa.is_some() { 1 } else { layer };
    rregs[out_layer] = Some(out_reg);
    rseq.regparam = rregs;
    let first = (rseq.imgparam[0].rx, rseq.imgparam[0].ry);
    rseq.is_variable = rseq.imgparam.iter().any(|q| (q.rx, q.ry) != first);
    rseq.reference_image = -1;
    rseq.reference_image = if new_ref_index >= 0 && !global { new_ref_index } else { rseq.find_refimage() as i32 };
    let _ = std::fs::remove_file(e.cwd.join(format!("{rname}.seq")));
    rseq.write()?;

    // register_thread_func
    if global {
        seq.reference_image = -1;
    }
    if seq.reference_image == -1 {
        seq.reference_image = seq.find_refimage() as i32;
    }
    seq.write()?;
    Ok(Outcome { messages, data: Some(json!({"exported": new_total, "failed": failed, "sequence": format!("{rname}.seq")})) })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    vec![
        CommandSpec {
            name: "seqfindstar",
            aliases: &[],
            usage: "seqfindstar sequencename [-layer=] [-maxstars=]",
            summary: "Detect the stars of every selected frame and save the lists to cache/",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_seqfindstar,
            exec: exec_seqfindstar,
            params: &[],
        },
        CommandSpec {
            name: "seqapplyreg",
            aliases: &[],
            usage: "seqapplyreg sequencename [-prefix=] [-scale=] [-layer=] [-framing=current|min|max|cog] [-interp=nearest|linear|cubic|area|lanczos4|none] [-noclamp] [-filter-fwhm=value[%|k]] [-filter-wfwhm=value[%|k]] [-filter-round=value[%|k]] [-filter-bkg=value[%|k]] [-filter-nbstars=value[%|k]] [-filter-quality=value[%|k]] [-filter-incl]",
            summary: "Apply the registration data stored in a sequence (framing modes and image filters)",
            origins: &[Engine, Application],
            needs_image: false,
            records_history: false,
            parse: parse_seqapplyreg,
            exec: exec_seqapplyreg,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_kinds() {
        assert_eq!(guess_transform_from_h(&[0.0; 9]), -2);
        assert_eq!(guess_transform_from_h(&EYE), -1);
        assert_eq!(guess_transform_from_h(&[1.0, 0.0, 3.0, 0.0, 1.0, -2.0, 0.0, 0.0, 1.0]), 0);
        let (c, s) = (0.1f64.cos(), 0.1f64.sin());
        assert_eq!(guess_transform_from_h(&[c, -s, 3.0, s, c, -2.0, 0.0, 0.0, 1.0]), 1);
        assert_eq!(guess_transform_from_h(&[1.1, 0.2, 3.0, 0.1, 0.9, -2.0, 0.0, 0.0, 1.0]), 2);
        assert_eq!(guess_transform_from_h(&[1.0, 0.0, 3.0, 0.0, 1.0, -2.0, 1e-6, 0.0, 1.0]), 3);
    }

    #[test]
    fn point_transfer_is_inverse_mapping() {
        let h = [1.0, 0.0, 5.0, 0.0, 1.0, -3.0, 0.0, 0.0, 1.0];
        let (mut x, mut y) = (10.0, 20.0);
        transf_point(&mut x, &mut y, &h, &EYE, 1.0);
        assert_eq!((x, y), (15.0, 17.0));
        let (mut x, mut y) = (10.0, 20.0);
        transf_point(&mut x, &mut y, &EYE, &h, 2.0);
        assert_eq!((x, y), (10.0, 46.0));
    }

    /// Four flat frames of a 32 pixel square, each shifted by `k` pixels: the registration
    /// data is poured straight into the `.seq` so that the filters have something to read.
    fn write_flat_frames(dir: &std::path::Path) {
        for k in 1..=4u32 {
            let mut d = vec![100.0f32; 32 * 32];
            for (i, v) in d.iter_mut().enumerate() {
                *v += ((i as u32 * 7) % 23) as f32;
            }
            let img = astrot_core::Image::from_planar(32, 32, 1, d).expect("the frame");
            astrot_io::save(dir.join(format!("f_{k:05}.fit")), &img, &astrot_io::SaveOptions::default()).expect("the frame is saved");
        }
    }

    /// Pours registration data straight into the `.seq`, as `register` would.
    fn forge_registration(dir: &std::path::Path) {
        let mut seq = astrot_seq::Sequence::new_regular(dir.to_path_buf(), String::from("f_"), 1, 4, 5);
        seq.nb_layers = 1;
        seq.reference_image = 0;
        let mut regs = vec![astrot_seq::seqfile::RegParam::default(); 4];
        for (k, r) in regs.iter_mut().enumerate() {
            r.fwhm = (k + 1) as f32;
            r.roundness = 0.9 - 0.1 * k as f32;
            r.background_lvl = 100.0 + k as f32;
            r.number_of_stars = 40 - k as i32;
            r.quality = 1000.0 - 100.0 * k as f64;
            r.h = [1.0, 0.0, k as f64, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        }
        seq.regparam = vec![Some(regs)];
        seq.write().expect("the sequence is rewritten");
    }

    fn exported_frames(dir: &std::path::Path, prefix: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("the directory")
            .filter_map(|f| f.ok())
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(prefix) && n.ends_with(".fit"))
            .collect();
        names.sort();
        names
    }

    /// Percent and k-sigma filter values are computed on the registration data of the sequence
    /// (`generic_compute_accepted_value` and `_with_rejection`) before any frame is resampled,
    /// and every resampling mode accepted by the parser reaches the output.
    #[test]
    fn seqapplyreg_filters_by_percent_and_k_sigma_before_resampling() {
        let dir = std::env::temp_dir().join(format!("astrot_applyreg_filters_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the directory");
        write_flat_frames(&dir);
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.exec_line("link f").expect("the link");
        forge_registration(&dir);

        // Half of the FWHM span: the sorted [1, 2, 3, 4] keeps [1, 2] at index 50 * 3 / 100 = 1.
        let out = e.exec_line("seqapplyreg f -filter-fwhm=50%").expect("the percent filter runs");
        let joined = out.messages.join("\n");
        assert!(joined.contains("Using star FWHM images filter (below 2.000000)"), "{joined}");
        assert!(joined.contains("with a FWHM lower or equal than 2 "), "{joined}");
        assert_eq!(exported_frames(&dir, "r_f_"), ["r_f_00001.fit", "r_f_00002.fit"], "{joined}");

        // One k-sigma: [1, 2, 3, 4] has mean 2.5 and standard deviation 1.29099, so the first
        // pass rejects 4 and the second keeps the whole [1, 2, 3] under its mean plus sigma.
        let out = e.exec_line("seqapplyreg f -filter-fwhm=1k -prefix=k_").expect("the k-sigma filter runs");
        let joined = out.messages.join("\n");
        assert!(joined.contains("Using star FWHM images filter (below 3.000000)"), "{joined}");
        assert_eq!(exported_frames(&dir, "k_f_").len(), 3, "{joined}");

        // Two criteria at once: the second line lowercases its first letter and the total closes.
        let out = e.exec_line("seqapplyreg f -filter-fwhm=4 -filter-nbstars=39 -prefix=m_").expect("two criteria run");
        let joined = out.messages.join("\n");
        assert!(joined.contains("for a total of images processed of 2)"), "{joined}");
        assert_eq!(exported_frames(&dir, "m_f_").len(), 2, "{joined}");

        // Area resampling is a resampling mode of its own and writes a frame.
        let out = e.exec_line("seqapplyreg f -interp=area -prefix=a_").expect("area runs");
        let joined = out.messages.join("\n");
        assert!(!joined.contains("Interpolation clamping active"), "{joined}");
        assert_eq!(exported_frames(&dir, "a_f_").len(), 4, "{joined}");

        // Nearest neighbour, linear and cubic are accepted, and scaling with no interpolation
        // is refused before a single frame is written.
        for interp in ["nearest", "linear", "cubic", "lanczos4"] {
            let line = format!("seqapplyreg f -interp={interp} -prefix={interp}_");
            let out = e.exec_line(&line).unwrap_or_else(|err| panic!("{interp}: {err}"));
            assert_eq!(exported_frames(&dir, &format!("{interp}_f_")).len(), 4, "{}", out.messages.join("\n"));
        }
        let err = e.exec_line("seqapplyreg f -interp=none -scale=0.5").expect_err("scaling without interpolation");
        let text = err.to_string();
        assert!(text.contains("changes in output image size is not allowed when interpolation is set to none"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn seqapplyreg_parser_accepts_drizzle_options_and_rejects_unknown_kernels() {
        // Drizzle options are accepted by the parser.
        for option in ["-drizzle", "-pixfrac=0.8", "-kernel=square", "-kernel=gaussian", "-kernel=lanczos3", "-kernel=turbo"] {
            let args = vec!["lights_".to_string(), option.to_string()];
            parse_seqapplyreg(&args).expect("the drizzle option parses");
        }
        // Unknown kernel values are refused, with the engine's wording.
        let args = vec!["lights_".to_string(), "-drizzle".to_string(), "-kernel=bogus".to_string()];
        let err = parse_seqapplyreg(&args).expect_err("unknown kernel");
        assert!(err.to_string().contains("Invalid argument to -kernel=bogus, aborting."), "{err}");
        // Like the engine (g_ascii_strtod prefix), any parseable pixfrac is accepted by the
        // parser; only a non-numeric one is refused.
        let args = vec!["lights_".to_string(), "-drizzle".to_string(), "-pixfrac=-0.1".to_string()];
        parse_seqapplyreg(&args).expect("Pipeline accepts any numeric pixfrac");
        let args = vec!["lights_".to_string(), "-drizzle".to_string(), "-pixfrac=abc".to_string()];
        let err = parse_seqapplyreg(&args).expect_err("non-numeric pixfrac");
        assert!(err.to_string().contains("Invalid argument to -pixfrac=abc, aborting."), "{err}");
    }
}
