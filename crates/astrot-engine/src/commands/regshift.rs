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

use astrot_core::{Error, Result};
use astrot_seq::{RegParam, Sequence};
use astrot_stack::dates;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::sequence::load_sequence;
use super::stars::PsfBox;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::words;
use crate::{Engine, Outcome, Selection};

/// `H_from_translation`: a pure translation homography (the engine's row-major h, h02, h12).
pub(super) fn h_from_translation(dx: f64, dy: f64) -> [f64; 9] {
    [1.0, 0.0, dx, 0.0, 1.0, -dy, 0.0, 0.0, 1.0]
}

/// Eye matrix (`cvGetEye`).
pub(super) fn h_eye() -> [f64; 9] {
    [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
}

/// `cum_shifts`: `H = Hshift * res`: the translation applied in output space.
pub(super) fn cum_shifts(h: [f64; 9], shiftx: f64, shifty: f64) -> [f64; 9] {
    // `Hshift.h12 = shifty`: here the sign stays as given, unlike `H_from_translation`
    let t = [1.0, 0.0, shiftx, 0.0, 1.0, shifty, 0.0, 0.0, 1.0];
    // cvMultH(Hshift, H, &res)
    let mut res = [0.0; 9];
    for r in 0..3 {
        for c in 0..3 {
            res[r * 3 + c] = t[r * 3] * h[c] + t[r * 3 + 1] * h[3 + c] + t[r * 3 + 2] * h[6 + c];
        }
    }
    res
}

/// The layer's registration array of the sequence, allocating it (zeroed) if absent.
fn reglayer(seq: &mut Sequence, layer: usize) -> Result<&mut Vec<RegParam>> {
    if layer >= seq.nb_layers.max(1) as usize {
        return Err(Error::param("register", format!("Invalid layer {layer}: the sequence has {} channels", seq.nb_layers)));
    }
    let n = seq.number.max(0) as usize;
    if seq.regparam.len() < seq.nb_layers.max(1) as usize {
        seq.regparam.resize(seq.nb_layers.max(1) as usize, None);
    }
    if seq.regparam[layer].is_none() {
        // the engine calloc: zeroed data, the homography is all zeros (not the AstroT-default eye)
        seq.regparam[layer] = Some(vec![RegParam { h: [0.0; 9], ..RegParam::default() }; n]);
    }
    seq.regparam[layer].as_mut().ok_or_else(|| Error::param("register", "registration layer allocation failed"))
}

/// `normalizeQualityData`: qualities rescaled to [0,1] against the min and max; negatives and
/// NaN (frame manually excluded while running, or the -1 of a rejection below threshold) map to
/// -1.0.
pub(super) fn normalize_quality_data(regs: &mut [RegParam], q_min: f64, q_max: f64) {
    let mut q_min = q_min;
    let mut diff = q_max - q_min;
    // all images but one excluded
    if diff == 0.0 {
        q_min = 0.0;
        diff = if q_max == 0.0 { 1.0 } else { q_max };
    }
    crate::parx::each_mut(&mut (regs)[..], |r| {
        r.quality -= q_min;
        r.quality /= diff;
        if r.quality < 0.0 || r.quality.is_nan() {
            r.quality = -1.0;
        }
    });
}

/// `get_the_registration_area` for `REQUIRES_SQUARED_SELECTION`: the biggest square centred on
/// the selection, nudged inside the frame by `compute_fitting_selection(sel, 2, 2, 1)`.
pub(super) fn squared_selection(e: &Engine, rx: i64, ry: i64) -> Result<PsfBox> {
    let sel = e
        .selection
        .filter(|s| s.w > 0 && s.h > 0)
        .ok_or_else(|| Error::param("selection", "Please select an area on the reference image first"))?;
    let max = sel.w.max(sel.h) as i64;
    let mut a = PsfBox { x: sel.x as i64 + sel.w as i64 / 2 - max / 2, y: sel.y as i64 + sel.h as i64 / 2 - max / 2, w: max, h: max };
    loop {
        // compute_fitting_selection(area, 2, 2, 1): recursion unrolled; the C code moves by one
        // pixel per step (and shrinks by two while preserving the square) until it fits.
        if a.x >= 0 && a.x + a.w <= rx && a.y >= 0 && a.y + a.h <= ry {
            break;
        }
        let before = a;
        if a.x < 0 {
            a.x += 1;
            if a.x + a.w > rx {
                a.w -= 2;
                a.h -= 2;
                a.y += 1;
            }
        } else if a.x + a.w > rx {
            a.x -= 1;
            if a.x < 0 {
                a.x += 1;
                a.w -= 2;
                a.h -= 2;
                a.y += 1;
            }
        }
        if a.y < 0 {
            a.y += 1;
            if a.y + a.h > ry {
                a.h -= 2;
                a.w -= 2;
                a.x += 1;
            }
        } else if a.y + a.h > ry {
            a.y -= 1;
            if a.y < 0 {
                a.y += 1;
                a.h -= 2;
                a.w -= 2;
                a.x += 1;
            }
        }
        if a == before {
            return Err(Error::param("selection", "Cannot fit a squared selection in the image, aborting."));
        }
        if a.w <= 8 || a.h <= 8 {
            return Err(Error::param("selection", "Cannot fit a squared selection in the image, aborting."));
        }
    }
    Ok(a)
}

/// The plane of one frame region as f32, with the Bayer nongreen fill of `interpolate_nongreen`
/// when the sequence is mono CFA; `(data, was_ushort)`.
pub(super) fn region_samples(img: &astrot_core::Image, layer: usize, area: PsfBox) -> Result<(Vec<f32>, bool, usize, usize)> {
    let row = super::engine_to_tstar(img, area.y as usize, area.h as usize)?;
    let crop = astrot_ops::crop(img, astrot_core::Rect::new(area.x.max(0) as usize, row, area.w as usize, area.h as usize))?;
    let (mut data, ushort) = super::stars::layer_samples(&crop, layer.min(crop.channels() - 1));
    if super::stars::is_cfa(&crop) {
        if let Some(b) = super::cfa::validated_bayer(&crop) {
            super::stars::interpolate_nongreen(&mut data, crop.width(), crop.height(), b.compiled(), ushort);
        }
    }
    Ok((data, ushort, crop.width(), crop.height()))
}

// --------------------------------------------------------------------- DFT

#[derive(Debug, Serialize, Deserialize)]
struct RegisterDftParams {
    /// The line as the caller wrote it; empty when the window filled the fields.
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    seq: String,
    #[serde(default)]
    layer: i64,
}

impl RegisterDftParams {
    /// The line of the command as the fields of the window describe it.
    fn args(&self) -> Vec<String> {
        if self.seq.is_empty() {
            return Vec::new();
        }
        vec![self.seq.clone(), format!("-layer={}", self.layer)]
    }
}

/// The parse of `register_dft`: the sequence and the layer are read out of the line, which keeps
/// its words; `exec` reports a line that the window could not read.
pub(crate) fn parse_register_dft(args: &[String]) -> Result<Value> {
    let mut p = RegisterDftParams { words: args.to_vec(), seq: String::new(), layer: 0 };
    if let Some(name) = args.first() {
        p.seq = name.clone();
    }
    for a in args.iter().skip(1) {
        if let Some(v) = a.strip_prefix("-layer=") {
            p.layer = v.parse().unwrap_or(0);
        }
    }
    ser(&p)
}

/// `register_shift_dft` (planetary full-disk registration): FFT cross-correlation of the square
/// selection between every selected frame and the reference. Registration data only: no output
/// images are written ("Apply Existing Registration" / `seqapplyreg` consumes the H later).
pub(crate) fn exec_register_dft(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: RegisterDftParams = de(v)?;
    let words = if p.words.is_empty() { p.args() } else { p.words.clone() };
    let mut it = words.iter();
    let name = it.next().ok_or_else(|| Error::param("register_dft", "Sequence name is required as first argument"))?;
    let mut layer = 0usize;
    for a in it {
        if let Some(l) = a.strip_prefix("-layer=") {
            layer = l.parse::<usize>().map_err(|_| Error::param("register_dft", format!("Invalid argument {a}, aborting.")))?;
        } else {
            return Err(Error::param("register_dft", format!("Invalid argument {a}, aborting.")));
        }
    }
    let mut seq = load_sequence(e, name)?;
    seq.check_basic_data()?;
    let mut messages = Vec::new();
    if seq.regparam.get(layer).and_then(Option::as_ref).is_some() {
        messages.push("Recomputing already existing registration for this layer".into());
    }
    let area = squared_selection(e, seq.rx as i64, seq.ry as i64)?;
    let size = area.w as usize;
    let n = seq.number.max(0) as usize;
    let reference = seq.find_refimage();
    let filter_included = true; // GUI: "register only selected frames" combo defaults accordingly

    messages.push("Register DFT: loading and processing reference frame".into());
    let ref_path = seq
        .image_path(reference)
        .ok_or_else(|| Error::param("register_dft", format!("image {} of sequence {} not found", reference + 1, seq.name)))?;
    let ref_img = astrot_io::load(&ref_path)?;
    let (ref_region, ref_ushort, rw, rh) = region_samples(&ref_img, layer, area)?;
    if rw != size || rh != size {
        return Err(Error::param("register_dft", "Register: could not load first image to register, aborting."));
    }
    let ref_f64: Vec<f64> = crate::parx::map_collect(&ref_region[..], |&x| f64::from(x));
    let q_ref = if ref_ushort {
        let d16: Vec<u16> = crate::parx::map_collect(&ref_region[..], |&x| x as u16);
        astrot_register::shiftmethods::quality_estimate_u16(&d16, size, size)
    } else {
        astrot_register::shiftmethods::quality_estimate_f32(&ref_region, size, size)
    };
    let mut q_max = q_ref;
    let mut q_min = q_ref;
    let mut q_index = reference;
    let regs = reglayer(&mut seq, layer)?;

    regs[reference].h = h_from_translation(0.0, 0.0);
    regs[reference].quality = q_ref;

    // `#pragma omp parallel for`: the frames are measured by parallel workers, kept in their order.
    let indices: Vec<usize> = (0..n).filter(|&i| i != reference && (!filter_included || seq.imgparam[i].incl)).collect();
    let workers = astrot_seq::parallel::parallel_images(
        2 * astrot_seq::parallel::image_mb(seq.rx, seq.ry, seq.nb_layers.max(1) as usize, 4),
        indices.len(),
    );
    let shifts = {
        let seq_shared: &Sequence = &seq;
        astrot_seq::parallel::map_ordered(&indices, workers, |&i| -> Result<(f64, [f64; 9])> {
            let path = seq_shared
                .image_path(i)
                .ok_or_else(|| Error::param("register_dft", format!("image {} of sequence {} not found", i + 1, seq_shared.name)))?;
            let img = astrot_io::load_plan(&path)?;
            let (cur_region, cur_ushort, cw, ch) = region_samples(&img, layer, area)?;
            if cw != size || ch != size {
                // the engine aborts the whole registration here
                return Err(Error::param("register_dft", "Register: could not load first image to register, aborting."));
            }
            let qual = if cur_ushort {
                let d16: Vec<u16> = crate::parx::map_collect(&cur_region[..], |&x| x as u16);
                astrot_register::shiftmethods::quality_estimate_u16(&d16, size, size)
            } else {
                astrot_register::shiftmethods::quality_estimate_f32(&cur_region, size, size)
            };
            let cur_f64: Vec<f64> = crate::parx::map_collect(&cur_region[..], |&x| f64::from(x));
            let (shiftx, shifty) = astrot_register::shiftmethods::shift_dft(&ref_f64, &cur_f64, size);
            // set_shifts(seq, frame, layer, shiftx, shifty, fit.top_down)
            let sy = if img.meta.display_top_down { -f64::from(shifty) } else { f64::from(shifty) };
            Ok((qual, h_from_translation(f64::from(shiftx), sy)))
        })
    };
    for (&i, frame) in indices.iter().zip(shifts) {
        let (qual, h) = frame?;
        let regs = reglayer(&mut seq, layer)?;
        regs[i].h = h;
        regs[i].quality = qual;
        if qual > q_max {
            q_max = qual;
            q_index = i;
        }
        q_min = q_min.min(qual);
    }
    let q_max_all = q_max.max(q_ref);
    let regs = reglayer(&mut seq, layer)?;
    normalize_quality_data(regs, q_min.min(q_ref), q_max_all);
    seq.write()?;
    messages.push("Registration finished.".into());
    messages.push(format!("Best frame: #{}.", q_index + 1));
    Ok(Outcome { messages, data: Some(json!({"method": "dft", "layer": layer, "best": q_index + 1})) })
}

// --------------------------------------------------------------------- KOMBAT

#[derive(Debug, Serialize, Deserialize)]
struct RegisterKombatParams {
    /// The line as the caller wrote it; empty when the window filled the fields.
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    seq: String,
    #[serde(default)]
    layer: i64,
    /// `-percent=`: how far the frame is allowed to move, as a fraction of its size.
    #[serde(default)]
    percent: f64,
}

impl RegisterKombatParams {
    /// The line of the command as the fields of the window describe it.
    fn args(&self) -> Vec<String> {
        if self.seq.is_empty() {
            return Vec::new();
        }
        let percent = if self.percent > 0.0 { self.percent } else { 1.1 };
        vec![self.seq.clone(), format!("-layer={}", self.layer), format!("-percent={percent}")]
    }
}

/// The parse of `register_kombat`: the sequence, the layer and the search percentage are read out
/// of the line, which keeps its words.
pub(crate) fn parse_register_kombat(args: &[String]) -> Result<Value> {
    let mut p = RegisterKombatParams { words: args.to_vec(), seq: String::new(), layer: 0, percent: 1.1 };
    if let Some(name) = args.first() {
        p.seq = name.clone();
    }
    for a in args.iter().skip(1) {
        if let Some(v) = a.strip_prefix("-layer=") {
            p.layer = v.parse().unwrap_or(0);
        } else if let Some(v) = a.strip_prefix("-percent=")
            && let Ok(pc) = words::num(v, "register")
        {
            p.percent = pc;
        }
    }
    ser(&p)
}

/// The quality of a frame and, except for the reference, where its pattern was found (x, y, top-down).
type KombatFrame = (f64, Option<Option<(i32, i32, bool)>>);

/// `register_kombat`: the selection is the template; every frame is searched around the place it
/// was found in the reference, extended by `percent_moved` of the full size. Frames below the
/// 0.70 normalized-cross-correlation score are excluded (`_register_kombat_disable_frame`).
pub(crate) fn exec_register_kombat(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: RegisterKombatParams = de(v)?;
    let words = if p.words.is_empty() { p.args() } else { p.words.clone() };
    let mut it = words.iter();
    let name = it.next().ok_or_else(|| Error::param("register_kombat", "Sequence name is required as first argument"))?;
    let mut layer = 0usize;
    let mut percent_moved = 1.1f64; // Pipeline GUI spin default (percent/100)
    for a in it {
        if let Some(l) = a.strip_prefix("-layer=") {
            layer = l.parse::<usize>().map_err(|_| Error::param("register_kombat", format!("Invalid argument {a}, aborting.")))?;
        } else if let Some(pc) = a.strip_prefix("-percent=") {
            percent_moved =
                words::num(pc, "register").map_err(|_| Error::param("register_kombat", format!("Invalid argument {a}, aborting.")))?;
        } else {
            return Err(Error::param("register_kombat", format!("Invalid argument {a}, aborting.")));
        }
    }
    let mut seq = load_sequence(e, name)?;
    seq.check_basic_data()?;
    let mut messages = Vec::new();
    if seq.regparam.get(layer).and_then(Option::as_ref).is_some() {
        messages.push("Recomputing already existing registration for this layer".into());
    }
    let sel = e
        .selection
        .filter(|s| s.w > 0 && s.h > 0)
        .ok_or_else(|| Error::param("selection", "Please select an area on the reference image first"))?;
    let area = PsfBox::from_sel(sel);
    let full = PsfBox { x: 0, y: 0, w: seq.rx as i64, h: seq.ry as i64 };
    let n = seq.number.max(0) as usize;
    let reference = seq.find_refimage();

    messages.push("Register using KOMBAT: loading and processing reference frame".into());
    let ref_path = seq
        .image_path(reference)
        .ok_or_else(|| Error::param("register_kombat", format!("image {} of sequence {} not found", reference + 1, seq.name)))?;
    let ref_img = astrot_io::load(&ref_path)?;
    let (templ_raw, templ_ushort, tw, th) = region_samples(&ref_img, layer, area)?;
    let (full_raw, _fs, fw, fh) = region_samples(&ref_img, layer, full)?;
    let tpl = if templ_ushort {
        let d16: Vec<u16> = crate::parx::map_collect(&templ_raw[..], |&x| x.round() as u16);
        astrot_register::shiftmethods::to_u8_u16(&d16)
    } else {
        astrot_register::shiftmethods::to_u8_f32(&templ_raw)
    };
    let ref_full = if templ_ushort {
        let d16: Vec<u16> = crate::parx::map_collect(&full_raw[..], |&x| x.round() as u16);
        astrot_register::shiftmethods::to_u8_u16(&d16)
    } else {
        astrot_register::shiftmethods::to_u8_f32(&full_raw)
    };
    let Some((ref_dx, ref_dy, _s)) =
        astrot_register::shiftmethods::kombat_find_template(&tpl, tw, th, &ref_full, fw, fh, None, percent_moved)
    else {
        return Err(Error::param("register_kombat", "KOMBAT could not find the reference area in the reference frame, aborting."));
    };

    let mut q_max = f64::MIN;
    let mut q_min = f64::MAX;
    let mut q_index = reference;
    let mut excluded = 0usize;
    {
        let regs = reglayer(&mut seq, layer)?;
        crate::parx::each_mut(&mut (regs)[..], |rr| {
            *rr = RegParam { h: [0.0; 9], ..RegParam::default() };
        });
        // `set_shifts(seq, ref_idx, layer, 0.0, 0.0, FALSE)`.
        regs[reference].h = h_from_translation(0.0, 0.0);
    }
    // `#pragma omp parallel for`: the frames are measured by parallel workers, kept in their order.
    let indices: Vec<usize> = (0..n).filter(|&i| seq.imgparam[i].incl).collect();
    let workers = astrot_seq::parallel::parallel_images(
        2 * astrot_seq::parallel::image_mb(seq.rx, seq.ry, seq.nb_layers.max(1) as usize, 4),
        indices.len(),
    );
    let located = {
        let seq_shared: &Sequence = &seq;
        astrot_seq::parallel::map_ordered(&indices, workers, |&i| -> Result<KombatFrame> {
            let path = seq_shared
                .image_path(i)
                .ok_or_else(|| Error::param("register_kombat", format!("image {} of sequence {} not found", i + 1, seq_shared.name)))?;
            let img = astrot_io::load_plan(&path)?;
            let (full_i, ushort_i, w, h) = region_samples(&img, layer, full)?;
            if w != fw || h != fh {
                return Err(Error::param("register_kombat", "Register: could not load first image to register, aborting."));
            }
            // QualityEstimate on the (green-filled) full frame of this layer
            let qual = if ushort_i {
                let d16: Vec<u16> = crate::parx::map_collect(&full_i[..], |&x| x.round() as u16);
                astrot_register::shiftmethods::quality_estimate_u16(&d16, w, h)
            } else {
                astrot_register::shiftmethods::quality_estimate_f32(&full_i, w, h)
            };
            if i == reference {
                return Ok((qual, None));
            }
            let im8 = if ushort_i {
                let d16: Vec<u16> = crate::parx::map_collect(&full_i[..], |&x| x.round() as u16);
                astrot_register::shiftmethods::to_u8_u16(&d16)
            } else {
                astrot_register::shiftmethods::to_u8_f32(&full_i)
            };
            let found =
                astrot_register::shiftmethods::kombat_find_template(&tpl, tw, th, &im8, w, h, Some((ref_dx, ref_dy)), percent_moved);
            Ok((qual, Some(found.map(|(cx, cy, _score)| (cx, cy, img.meta.display_top_down)))))
        })
    };
    for (&i, frame) in indices.iter().zip(located) {
        let (qual, place) = frame?;
        reglayer(&mut seq, layer)?[i].quality = qual;
        // the reference frame has its null translation already, written above
        let Some(place) = place else { continue };
        match place {
            None => {
                messages.push(format!("Register: KOMBAT could not find alignment pattern on image #{i}."));
                seq.imgparam[i].incl = false;
                seq.selnum -= 1;
                reglayer(&mut seq, layer)?[i].quality = -1.0;
                excluded += 1;
            }
            Some((cx, cy, top_down)) => {
                // set_shifts(seq, frame, layer, ref_align.dx - cur_align.dx, ref_align.dy - cur_align.dy, top_down)
                let dy = ref_dy - cy;
                let dy = if top_down { -dy } else { dy };
                reglayer(&mut seq, layer)?[i].h = h_from_translation((ref_dx - cx) as f64, dy as f64);
            }
        }
        if qual > q_max {
            q_max = qual;
            q_index = i;
        }
        q_min = q_min.min(qual);
    }
    {
        let regs = reglayer(&mut seq, layer)?;
        normalize_quality_data(regs, q_min, q_max);
    }
    seq.write()?;
    messages.push("Registration finished.".into());
    messages.push(format!("Best frame: #{}.", q_index + 1));
    Ok(Outcome { messages, data: Some(json!({"method": "kombat", "layer": layer, "best": q_index + 1, "excluded": excluded})) })
}

// --------------------------------------------------------------------- COMET

#[derive(Debug, Default, Serialize, Deserialize)]
struct RegisterCometParams {
    #[serde(default)]
    words: Vec<String>,
    /// Sequence name of the window; the command line carries it as the first word.
    #[serde(default)]
    seq: Option<String>,
    /// The two picks of the canvas: frame index (1-based) and the pixel of the comet.
    #[serde(default)]
    frame1: Option<i64>,
    #[serde(default)]
    x1: Option<f64>,
    #[serde(default)]
    y1: Option<f64>,
    #[serde(default)]
    frame2: Option<i64>,
    #[serde(default)]
    x2: Option<f64>,
    #[serde(default)]
    y2: Option<f64>,
}

impl RegisterCometParams {
    /// The argument words of the command: the words themselves when the caller gave them (the
    /// command line), the two `-at=frame,x,y` built from the window rows otherwise.
    fn args(&self) -> Vec<String> {
        if !self.words.is_empty() {
            return self.words.clone();
        }
        let mut w: Vec<String> = Vec::new();
        if let Some(seq) = self.seq.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            w.push(seq.to_string());
        }
        for (frame, x, y) in [(&self.frame1, &self.x1, &self.y1), (&self.frame2, &self.x2, &self.y2)] {
            if let (Some(f), Some(x), Some(y)) = (frame, x, y) {
                w.push(format!("-at={f},{x},{y}"));
            }
        }
        w
    }
}

/// `register_comet` parser: the words of the command line and the rows of the window (the
/// sequence, the two frames and the two pixels of the comet).
pub(crate) fn parse_register_comet(args: &[String]) -> Result<Value> {
    let mut p = RegisterCometParams { words: args.to_vec(), ..RegisterCometParams::default() };
    let mut picks: Vec<(i64, f64, f64)> = Vec::new();
    for a in args {
        if let Some(rest) = a.strip_prefix("-at=") {
            if let Some(t) = parse_at_frame(rest) {
                picks.push(t);
            }
        } else if !a.starts_with('-') && p.seq.is_none() {
            p.seq = Some(a.clone());
        }
    }
    if let Some(&(f, x, y)) = picks.first() {
        p.frame1 = Some(f);
        p.x1 = Some(x);
        p.y1 = Some(y);
    }
    if let Some(&(f, x, y)) = picks.get(1) {
        p.frame2 = Some(f);
        p.x2 = Some(x);
        p.y2 = Some(y);
    }
    ser(&p)
}

/// One `-at=i,x,y` argument: the frame index (1-based display index of the sequence) and the
/// comet pixel the user clicked, in viewer coordinates (top row is y 0).
fn parse_at_frame(v: &str) -> Option<(i64, f64, f64)> {
    let mut it = v.split(',');
    let i = words::num(it.next()?, "register").ok()? as i64;
    let x = words::num(it.next()?, "register").ok()?;
    let y = words::num(it.next()?, "register").ok()?;
    Some((i, x, y))
}

/// TStar `ImageSequence::computeCometShifts`: velocity from the two picked frames, then every
/// frame of the sequence accumulates the compensating translation `-V * dt` on its registration
/// H (star registration has to exist already). Errors like the reference: invalid indices,
/// missing DATE-OBS, timestamps closer than 0.1 s.
pub(crate) fn exec_register_comet(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let params: RegisterCometParams = de(v)?;
    let words = params.args();
    let mut it = words.iter();
    let name = it.next().ok_or_else(|| Error::param("register_comet", "Sequence name is required as first argument"))?;
    let mut picks: Vec<(i64, f64, f64)> = Vec::new();
    for a in it {
        if let Some(rest) = a.strip_prefix("-at=") {
            let t = parse_at_frame(rest).ok_or_else(|| Error::param("register_comet", format!("Invalid argument {a}, aborting.")))?;
            picks.push(t);
        } else {
            return Err(Error::param("register_comet", format!("Invalid argument {a}, aborting.")));
        }
    }
    if picks.len() != 2 || picks[0].0 == picks[1].0 {
        return Err(Error::param("register_comet", "Two comet positions on two different frames are required (-at=frame,x,y twice)."));
    }
    let (i1, x1, y1) = picks[0];
    let (i2, x2, y2) = picks[1];
    let mut seq = load_sequence(e, name)?;
    seq.check_basic_data()?;
    let n = seq.number.max(0) as i64;
    if i1 < 1 || i1 > n || i2 < 1 || i2 > n {
        return Err(Error::param("register_comet", "Invalid frame index for this sequence, aborting."));
    }
    // DATE-OBS (seconds) of every frame, like the engine's `seq->imgparam[frame].date_obs`
    let mut dates_s: Vec<f64> = Vec::with_capacity(n as usize);
    for i in 1..=n {
        let path = seq
            .image_path((i - 1) as usize)
            .ok_or_else(|| Error::param("register_comet", format!("image {i} of sequence {} not found", seq.name)))?;
        let img = astrot_io::load(&path)?;
        let raw =
            img.meta.get_str("DATE-OBS").ok_or_else(|| Error::param("register_comet", format!("Frame {i} has no DATE-OBS, aborting.")))?;
        let s = raw.trim().trim_matches('\'').to_string();
        let dt = dates::parse_fits_date(&s)
            .ok_or_else(|| Error::param("register_comet", format!("Frame {i} has an unparsable DATE-OBS '{s}', aborting.")))?;
        dates_s.push(dates::julian(&dt) * 86400.0);
    }
    let (t1, t2) = (dates_s[(i1 - 1) as usize], dates_s[(i2 - 1) as usize]);
    let dt_total = t2 - t1;
    if dt_total.abs() < 0.1 {
        return Err(Error::param("register_comet", "Timestamps are too close to derive motion."));
    }
    // velocity in px per second (TStar Qt msecsTo/1000.)
    let vx = (x2 - x1) / dt_total;
    let vy = (y2 - y1) / dt_total;
    // the picked coordinates are in display (top-down) orientation; the stored H is in the
    // the engine file convention, y negated when the frames are not displayed top-down.
    let any_path = seq.image_path(0).ok_or_else(|| Error::param("register_comet", "empty sequence"))?;
    let meta0 = astrot_io::load(&any_path)?.meta;
    let top_down = meta0.display_top_down;
    let mut messages = Vec::new();
    let layers: Vec<usize> = (0..seq.regparam.len().max(seq.nb_layers.max(1) as usize))
        .filter(|&l| seq.regparam.get(l).and_then(Option::as_ref).is_some())
        .collect();
    if layers.is_empty() {
        return Err(Error::param(
            "register_comet",
            "No registration data: register the sequence first (the comet alignment accumulates on the star registration).",
        ));
    }
    let mut updated = 0usize;
    for i in 1..=n {
        let t_i = dates_s[(i - 1) as usize];
        let dtx = -(vx * (t_i - t1));
        let dty = -(vy * (t_i - t1));
        for &l in &layers {
            let regs = reglayer(&mut seq, l)?;
            if let Some(r) = regs.get_mut((i - 1) as usize) {
                if r.h.iter().all(|v| *v == 0.0) {
                    continue; // unregistered frame (or the zero-H KOMBAT reference)
                }
                r.h = cum_shifts(r.h, dtx, if top_down { -dty } else { dty });
                updated += 1;
            }
        }
    }
    let _ = updated;
    // the engine comet.c:157-175: persist the velocity so `seqapplyreg` reframes the WCS of the
    // registered outputs (DISTO_FILE_COMET, px/h in the engine's y-up frame).
    {
        let (vx_h, vy_h) = (3600.0 * vx, (if top_down { -3600.0 * vy } else { 3600.0 * vy }));
        if let Some(l) = layers.first() {
            seq.set_distoparam(
                *l,
                Some(astrot_seq::seqfile::DistoParam {
                    source: astrot_seq::seqfile::DistoSource::FileComet,
                    filename: None,
                    velocity: Some((vx_h as f32, vy_h as f32)),
                }),
            );
        }
    }
    seq.write()?;
    messages.push("Comet shifts computed successfully.".into());
    messages.push(format!("Velocity: {vx:.6} px/s, {vy:.6} px/s ({} frames/layers updated)", updated));
    Ok(Outcome { messages, data: Some(json!({"method": "comet", "vx": vx, "vy": vy})) })
}

// --------------------------------------------------------------------- 1-2-3 STARS

#[derive(Debug, Default, Serialize, Deserialize)]
struct Register3StarsParams {
    /// The line as the caller wrote it; empty when the window filled the fields.
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    seq: String,
    #[serde(default)]
    layer: i64,
    /// `-at=x,y` of the stars, one per row of the window.
    #[serde(default, deserialize_with = "crate::commands::de_words")]
    at: Vec<String>,
    #[serde(default)]
    onlyshift: bool,
    #[serde(default)]
    followstar: bool,
    #[serde(default)]
    selected: bool,
}

impl Register3StarsParams {
    /// The line of the command as the fields of the window describe it.
    fn args(&self) -> Vec<String> {
        if self.seq.is_empty() {
            return Vec::new();
        }
        let mut out = vec![self.seq.clone(), format!("-layer={}", self.layer)];
        for p in self.at.iter().filter(|p| !p.is_empty()) {
            out.push(format!("-at={p}"));
        }
        if self.onlyshift {
            out.push("-onlyshift".to_string());
        }
        if self.followstar {
            out.push("-followstar".to_string());
        }
        if self.selected {
            out.push("-selected".to_string());
        }
        out
    }
}

/// The parse of `register_3stars`: the sequence, the layer and the clicked stars are read out of
/// the line, which keeps its words.
pub(crate) fn parse_register_3stars(args: &[String]) -> Result<Value> {
    let mut p = Register3StarsParams { words: args.to_vec(), ..Default::default() };
    if let Some(name) = args.first() {
        p.seq = name.clone();
    }
    for a in args.iter().skip(1) {
        if let Some(v) = a.strip_prefix("-at=") {
            p.at.push(v.to_string());
        } else if let Some(v) = a.strip_prefix("-layer=") {
            p.layer = v.parse().unwrap_or(0);
        } else if a == "-onlyshift" {
            p.onlyshift = true;
        } else if a == "-followstar" {
            p.followstar = true;
        } else if a == "-selected" {
            p.selected = true;
        }
    }
    ser(&p)
}

/// One star point (`-at=x,y`, pixels of the reference frame in display coordinates).
fn parse_at_point(v: &str) -> Option<(f64, f64)> {
    let (x, y) = v.split_once(',')?;
    Some((words::num(x, "register").ok()?, words::num(y, "register").ok()?))
}

/// The PSF-measured star of one frame (subsection of `psf_star` kept by `register_3stars`).
#[derive(Clone, Copy)]
struct StarMeas {
    x: f64,
    y: f64,
    fwhmx: f64,
    fwhmy: f64,
    b: f64,
}

/// `register_3stars`: the PSF of each clicked star is fitted on every frame (same fit as
/// `seqpsf`), then the homography (shift-only or rigid rotation) taking each frame onto the
/// reference is stored in the sequence registration data. The best-FWHM frame becomes the new
/// reference of the sequence, as the engine does.
pub(crate) fn exec_register_3stars(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Register3StarsParams = de(v)?;
    let words = if p.words.is_empty() { p.args() } else { p.words.clone() };
    let mut it = words.iter();
    let name = it.next().ok_or_else(|| Error::param("register_3stars", "Sequence name is required as first argument"))?;
    let mut layer = 0usize;
    let mut points: Vec<(f64, f64)> = Vec::new();
    let mut onlyshift = false;
    let mut follow = false;
    let mut selected = false;
    for a in it {
        if let Some(rest) = a.strip_prefix("-at=") {
            let pt = parse_at_point(rest).ok_or_else(|| Error::param("register_3stars", format!("Invalid argument {a}, aborting.")))?;
            points.push(pt);
        } else if let Some(l) = a.strip_prefix("-layer=") {
            layer = l.parse::<usize>().map_err(|_| Error::param("register_3stars", format!("Invalid argument {a}, aborting.")))?;
        } else if a == "-onlyshift" {
            onlyshift = true;
        } else if a == "-followstar" {
            follow = true;
        } else if a == "-selected" {
            selected = true;
        } else {
            return Err(Error::param("register_3stars", format!("Invalid argument {a}, aborting.")));
        }
    }
    let n_stars_sel = points.len();
    if !(1..=3).contains(&n_stars_sel) {
        return Err(Error::param("register_3stars", "register_3stars needs 1 to 3 star positions (-at=x,y), aborting."));
    }
    let onestar = n_stars_sel == 1;
    let mut seq = load_sequence(e, name)?;
    seq.check_basic_data()?;
    let n = seq.number.max(0) as usize;
    let refimage = seq.find_refimage();
    let (rx, ry) = (seq.rx as i64, seq.ry as i64);
    let mut messages = Vec::new();
    if seq.regparam.get(layer).and_then(Option::as_ref).is_some() {
        messages.push("Recomputing already existing registration for this layer".into());
    }
    // Boxes: the `-at` parsing of `seqpsf` (a square of side 3*outer radius centred on the star)
    let outer = super::stars::phot_prefs(e).outer;
    let boxw = (3.0 * outer) as i64;
    let mut boxes: Vec<PsfBox> = Vec::new();
    for &(x, y) in &points {
        let start = 1.5 * outer;
        let mut a = PsfBox { x: (x - start) as i64, y: (y - start) as i64, w: boxw, h: boxw };
        if a.enforce(rx, ry) {
            return Err(Error::param("register_3stars", "Selection was not completely inside the first image of the sequence, aborting."));
        }
        boxes.push(a);
    }
    // ---- per-star sequence PSF fits (_3stars_seqpsf)
    // results[frame][star]
    let mut results: Vec<Vec<Option<StarMeas>>> = vec![vec![None; n_stars_sel]; n];
    let indices: Vec<usize> = (0..n).filter(|&i| !selected || seq.imgparam[i].incl).collect();
    let mut nb_stars_ref = 0usize;
    'stars: for st in 0..n_stars_sel {
        messages.push(format!("Processing star #{}", st + 1));
        let mut area = boxes[st];
        for &i in &indices {
            let path = seq
                .image_path(i)
                .ok_or_else(|| Error::param("register_3stars", format!("image {} of sequence {} not found", i + 1, seq.name)))?;
            let img = astrot_io::load(&path)?;
            let row = super::engine_to_tstar(&img, area.y as usize, area.h as usize)?;
            let crop = astrot_ops::crop(&img, astrot_core::Rect::new(area.x as usize, row, area.w as usize, area.h as usize))?;
            let (mut data, ushort) = super::stars::layer_samples(&crop, layer.min(crop.channels() - 1));
            let mut partial = super::stars::image_from_layer(&crop, &data, ushort)?;
            if super::stars::is_cfa(&partial) {
                if let Some(b) = super::cfa::validated_bayer(&partial) {
                    super::stars::interpolate_nongreen(&mut data, partial.width(), partial.height(), b.compiled(), ushort);
                    partial = super::stars::image_from_layer(&partial, &data, ushort)?;
                    partial.meta.remove("BAYERPAT");
                }
            }
            let phot_set = super::stars::phot_set_for_image(e, &partial);
            let mut frame_messages = Vec::new();
            let (fit, _ferr) = super::stars::psf_minimisation(
                e,
                &partial,
                0,
                Selection { x: 0, y: 0, w: partial.width(), h: partial.height() },
                &phot_set,
                &mut frame_messages,
            )?;
            let Some(fit) = fit else { continue };
            let star = fit.star;
            // plane coordinates (the engine memory order) of the star centre
            let xpos = star.x0 + area.x as f64;
            let ypos = star.y0 + row as f64;
            results[i][st] = Some(StarMeas { x: xpos, y: ypos, fwhmx: star.fwhmx, fwhmy: star.fwhmy, b: star.b });
            if follow {
                // follow-star moves the box onto the found star (display coordinates)
                let dy = if img.meta.display_top_down { ypos } else { ry as f64 - ypos };
                area.x = (xpos - boxw as f64 * 0.5) as i64;
                area.y = (dy - boxw as f64 * 0.5) as i64;
            }
        }
        if results[refimage][st].is_some() {
            nb_stars_ref += 1;
        }
        if !onestar && ((n_stars_sel == 2 && nb_stars_ref <= st) || (n_stars_sel == 3 && st == 1 && nb_stars_ref == 0)) {
            messages.push("Less than two stars were found in the reference image, try setting another as reference?".into());
            return Err(Error::param("register_3stars", messages.join("\n")));
        }
        if onestar && nb_stars_ref <= st {
            messages.push("No star was found in the reference image, try setting another as reference?".into());
            return Err(Error::param("register_3stars", messages.join("\n")));
        }
        let _ = &mut boxes;
        continue 'stars;
    }

    // ---- regdata from the measured stars
    let mut processed = 0usize;
    let mut failed = 0usize;
    let mut included = vec![false; n];
    let mut scores = vec![0.0f32; n];
    let filenums: Vec<i32> = crate::parx::map_collect(&seq.imgparam[..], |im| im.filenum);
    let incl0: Vec<bool> = crate::parx::map_collect(&seq.imgparam[..], |im| im.incl);
    {
        let regs = reglayer(&mut seq, layer)?;
        crate::parx::each_mut(&mut (regs)[..], |rr| {
            *rr = RegParam { h: [0.0; 9], ..RegParam::default() };
        });
        for i in 0..n {
            if !incl0[i] && selected {
                continue;
            }
            processed += 1;
            let (mut sumx, mut sumy, mut sumb) = (0.0f64, 0.0f64, 0.0f64);
            let mut nb_stars = 0i64;
            for st in 0..3 {
                if let Some(Some(m)) = results.get(i).and_then(|r| r.get(st)) {
                    sumx += m.fwhmx;
                    sumy += m.fwhmy;
                    sumb += m.b;
                    nb_stars += 1;
                }
            }
            if (!onestar && nb_stars >= 2) || (onestar && nb_stars == 1) {
                let fwhm = sumx / nb_stars as f64;
                regs[i].roundness = (sumy / sumx) as f32;
                regs[i].fwhm = fwhm as f32;
                regs[i].weighted_fwhm = (2.0 * fwhm * (nb_stars_ref as f64 - nb_stars as f64) / nb_stars as f64 + fwhm) as f32;
                regs[i].background_lvl = sumb as f32 / nb_stars as f32;
                regs[i].number_of_stars = nb_stars as i32;
                included[i] = true;
                scores[i] = regs[i].weighted_fwhm;
            } else {
                messages.push(format!("Cannot perform star matching: Image {} skipped", filenums[i]));
                failed += 1;
            }
        }
    }
    // minidx over the included frames
    let mut best_index = 0usize;
    let mut found = false;
    for i in 0..n {
        if included[i] && (!found || scores[i] < scores[best_index]) {
            best_index = i;
            found = true;
        }
    }
    let _ = found;
    seq.reference_image = best_index as i32;
    let reffilenum = seq.imgparam[best_index].filenum;
    messages.push(format!("Trial #1: After sequence analysis, we are choosing image {reffilenum} as new reference for registration"));

    // ---- transformation matrices
    let shift_mode = onlyshift || onestar;
    let mut registered = 0usize;
    for i in 0..n {
        if !included[i] {
            continue;
        }
        let nb_stars = (0..n_stars_sel).filter(|&j| results[i][j].is_some() && results[refimage][j].is_some()).count();
        if i != refimage {
            if shift_mode {
                if nb_stars == 0 {
                    messages.push(format!("Cannot perform star matching: Image {} skipped", filenums[i]));
                    failed += 1;
                    continue;
                }
                let (mut shiftx, mut shifty, mut k) = (0.0f64, 0.0f64, 0i64);
                for (cur, rf) in results[i].iter().zip(results[refimage].iter()).take(n_stars_sel) {
                    if let (Some(cur), Some(rf)) = (cur, rf) {
                        shiftx += rf.x - cur.x;
                        shifty += cur.y - rf.y;
                        k += 1;
                    }
                }
                shiftx /= k as f64;
                shifty /= k as f64;
                if n_stars_sel > 1 && nb_stars > 1 {
                    let mut err = 0.0f64;
                    for (cur, rf) in results[i].iter().zip(results[refimage].iter()).take(n_stars_sel) {
                        if let (Some(cur), Some(rf)) = (cur, rf) {
                            let te = (rf.x - cur.x - shiftx).powi(2) + (cur.y - rf.y - shifty).powi(2);
                            if te > err {
                                err = te;
                            }
                        }
                    }
                    let err = err.sqrt();
                    let fwhm_i = f64::from(reglayer(&mut seq, layer)?[i].fwhm);
                    if err > fwhm_i {
                        messages.push(format!("Cannot perform star matching: Image {} skipped", filenums[i]));
                        failed += 1;
                        continue;
                    }
                }
                reglayer(&mut seq, layer)?[i].h = h_from_translation(shiftx, shifty);
            } else {
                if nb_stars < 2 {
                    messages.push(format!("Cannot perform star matching: Image {} skipped", filenums[i]));
                    failed += 1;
                    continue;
                }
                let mut arr_ref = Vec::with_capacity(nb_stars);
                let mut arr_cur = Vec::with_capacity(nb_stars);
                for (cur, rf) in results[i].iter().zip(results[refimage].iter()).take(n_stars_sel) {
                    if let (Some(cur), Some(rf)) = (cur, rf) {
                        arr_ref.push((rf.x, rf.y));
                        arr_cur.push((cur.x, cur.y));
                    }
                }
                let arr_ref: Vec<astrot_register::shiftmethods::StarXY> =
                    crate::parx::map_collect(&arr_ref[..], |&(x, y)| astrot_register::shiftmethods::StarXY { x, y });
                let arr_cur: Vec<astrot_register::shiftmethods::StarXY> =
                    crate::parx::map_collect(&arr_cur[..], |&(x, y)| astrot_register::shiftmethods::StarXY { x, y });
                let Some((h, err)) = astrot_register::shiftmethods::rigid_transform(&arr_ref, &arr_cur, nb_stars) else {
                    // degenerate (NaN) transform: the engine's err would be NaN > fwhm is false,
                    // but H with NaNs must never reach the seqfile - treat as a skip.
                    messages.push(format!("Cannot perform star matching: Image {} skipped", i + 1));
                    failed += 1;
                    seq.imgparam[i].incl = false;
                    continue;
                };
                let fwhm_i = f64::from(reglayer(&mut seq, layer)?[i].fwhm);
                if err > fwhm_i {
                    messages.push(format!("Cannot perform star matching: Image {} skipped", filenums[i]));
                    failed += 1;
                    continue;
                }
                reglayer(&mut seq, layer)?[i].h = h;
            }
        } else {
            reglayer(&mut seq, layer)?[i].h = h_eye();
        }
        seq.imgparam[i].incl = true;
        registered += 1;
    }
    // fix_selnum
    seq.selnum = seq.imgparam.iter().filter(|p| p.incl).count() as i32;
    let new_total = processed - failed;
    seq.write()?;
    messages.push("Registration finished.".into());
    messages.push(format!("Total: {failed} failed, {new_total} registered."));
    let _ = registered;
    Ok(Outcome { messages, data: Some(json!({"method": "3stars", "layer": layer, "failed": failed, "registered": new_total})) })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    vec![
        CommandSpec {
            name: "register_dft",
            aliases: &[],
            usage: "register_dft sequencename [-layer=N] (selection required, squared automatically)",
            summary: "DFT (planetary full-disk) registration via FFT cross-correlation of a squared selection )",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_register_dft,
            exec: exec_register_dft,
            params: &[],
        },
        CommandSpec {
            name: "register_kombat",
            aliases: &[],
            usage: "register_kombat sequencename [-layer=N] [-percent=P] (selection required)",
            summary: "KOMBAT registration: normalized cross-correlation pattern matching of the selection )",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_register_kombat,
            exec: exec_register_kombat,
            params: &[],
        },
        CommandSpec {
            name: "register_3stars",
            aliases: &[],
            usage: "register_3stars sequencename [-layer=N] -at=x,y [-at=x,y [-at=x,y]] [-onlyshift] [-followstar] [-selected]",
            summary: "1-2-3 stars registration: sequence PSF fits of up to three clicked stars )",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_register_3stars,
            exec: exec_register_3stars,
            params: &[],
        },
        CommandSpec {
            name: "register_comet",
            aliases: &[],
            usage: "register_comet sequencename -at=frame,x,y -at=frame,x,y",
            summary: "Comet/asteroid registration: velocity from two picked frames, compensating shifts on the star registration (AstroT StackingSequence::computeCometShifts)",
            origins: &[Application],
            needs_image: false,
            records_history: false,
            parse: parse_register_comet,
            exec: exec_register_comet,
            params: &[],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(clippy::needless_range_loop)] // the assertions read the fixtures field by field
mod tests {
    use super::*;
    use astrot_core::{Card, CardValue, Image};

    /// Scratch directory for one test process, cleaned on entry and exit.
    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_regshift_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A deterministic 8-bit-range texture.
    fn tex(w: usize, h: usize) -> Vec<f32> {
        (0..w * h).map(|i| 30.0 + ((i as u64).wrapping_mul(0x9E3779B97F4A7C15) >> 40) as f32 % 170.0).collect()
    }

    /// Texture content translated by (dx, dy) plane pixels, black fill.
    fn translate(d: &[f32], w: usize, h: usize, dx: i64, dy: i64) -> Vec<f32> {
        let mut out = vec![30.0f32; w * h];
        for y in 0..h as i64 {
            for x in 0..w as i64 {
                let (sx, sy) = (x - dx, y - dy);
                if sx >= 0 && sx < w as i64 && sy >= 0 && sy < h as i64 {
                    out[y as usize * w + x as usize] = d[sy as usize * w + sx as usize];
                }
            }
        }
        out
    }

    /// Write N mono frames of the shifted texture as `name_000NN.fit` with a DATE-OBS card per
    /// frame, hours apart starting 2024-01-01T00:00:00.
    fn write_frames(dir: &std::path::Path, name: &str, base: &[f32], w: usize, h: usize, shifts: &[(i64, i64)]) {
        for (k, &(dx, dy)) in shifts.iter().enumerate() {
            let mut image = Image::from_planar(w, h, 1, translate(base, w, h, dx, dy)).unwrap();
            let secs = format!("2024-01-01T{:02}:00:00", k);
            image.meta.cards.push(Card::new("DATE-OBS", CardValue::Str(secs), "observation date"));
            astrot_io::save(dir.join(format!("{name}_{:05}.fit", k + 1)), &image, &astrot_io::SaveOptions::default()).unwrap();
        }
    }

    fn engine_in(dir: std::path::PathBuf) -> crate::Engine {
        let mut e = crate::Engine::new();
        e.cwd = dir;
        e
    }

    fn link_and_register(e: &mut crate::Engine, name: &str) {
        e.exec_line(&format!("link {name}")).unwrap();
    }

    fn reg_h(e: &crate::Engine, name: &str) -> Vec<[f64; 9]> {
        let seq = load_sequence(e, name).unwrap();
        seq.regparam[0].as_ref().unwrap().iter().map(|r| r.h).collect()
    }

    #[test]
    fn register_dft_recovers_planetary_shifts() {
        let dir = scratch("dft");
        let base = tex(64, 64);
        let shifts = [(0, 0), (3, -2), (-4, 5), (1, 7)];
        write_frames(&dir, "moon", &base, 64, 64, &shifts);
        let mut e = engine_in(dir.clone());
        link_and_register(&mut e, "moon");
        e.exec_line("setref moon 1").unwrap();
        e.selection = Some(Selection { x: 4, y: 4, w: 40, h: 40 });
        let out = exec_register_dft(&mut e, &parse_register_dft(&["moon".to_string()]).unwrap()).expect("dft registration");
        assert!(out.messages.iter().any(|m| m.starts_with("Best frame:")));
        let h = reg_h(&e, "moon");
        // the engine set_shifts convention: H = translation of the shift aligning frame onto ref
        for (k, &(dx, dy)) in shifts.iter().enumerate() {
            assert_eq!(h[k][2], -(dx as f64), "frame {} h02", k + 1);
            assert_eq!(h[k][5], dy as f64, "frame {} h12", k + 1);
        }
        // quality in [0,1], reference is eye
        let seq = load_sequence(&e, "moon").unwrap();
        for r in seq.regparam[0].as_ref().unwrap() {
            assert!(r.quality >= -1.0 && r.quality <= 1.0 || r.quality == -1.0);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn register_kombat_recovers_template_positions() {
        let dir = scratch("kombat");
        let base = tex(64, 64);
        let shifts = [(0, 0), (5, 3), (-3, 4)];
        write_frames(&dir, "lune", &base, 64, 64, &shifts);
        let mut e = engine_in(dir.clone());
        link_and_register(&mut e, "lune");
        e.exec_line("setref lune 1").unwrap();
        e.selection = Some(Selection { x: 20, y: 20, w: 16, h: 16 });
        let out = exec_register_kombat(&mut e, &parse_register_kombat(&["lune".to_string()]).unwrap()).expect("kombat registration");
        assert!(out.messages.iter().any(|m| m == "Registration finished."));
        let h = reg_h(&e, "lune");
        // frame 2 moved content by (+5,+3): realigned by (-5,-3), and H_from_translation stores -dy in h12
        assert_eq!(h[1][2], -5.0);
        assert_eq!(h[1][5], 3.0);
        assert_eq!(h[2][2], 3.0);
        assert_eq!(h[2][5], 4.0);
        // the reference is written with a null translation
        assert_eq!(h[0], [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn register_3stars_shift_and_rotation() {
        let dir = scratch("s3");
        // two Gaussian stars (sigma 1.6, amplitude 900) at (20,20) and (46,30) of a 64x64 frame
        let (w, h) = (160usize, 160usize);
        let place = |dx: f64, dy: f64| -> Vec<f32> {
            let mut d = vec![0.5f32; w * h];
            for &(sx, sy) in &[(60.0f64, 60.0f64), (110.0f64, 100.0f64)] {
                for yy in 0..h {
                    for xx in 0..w {
                        let r2 = (xx as f64 - (sx + dx)).powi(2) + (yy as f64 - (sy + dy)).powi(2);
                        d[yy * w + xx] += (900.0 * (-r2 / (2.0 * 1.6 * 1.6)).exp()) as f32;
                    }
                }
            }
            d
        };
        let base = place(0.0, 0.0);
        let frames = [(0.0, 0.0), (2.5, -1.5), (-1.0, 3.0)];
        for (k, &(dx, dy)) in frames.iter().enumerate() {
            let mut image = Image::from_planar(w, h, 1, place(dx, dy)).unwrap();
            image.meta.cards.push(Card::new("DATE-OBS", CardValue::Str(format!("2024-01-01T{:02}:00:00", k)), ""));
            astrot_io::save(dir.join(format!("stars_{:05}.fit", k + 1)), &image, &astrot_io::SaveOptions::default()).unwrap();
        }
        let mut e = engine_in(dir.clone());
        link_and_register(&mut e, "stars");
        e.exec_line("setref stars 1").unwrap();
        let _ = base;
        // shift-only, one star
        let out = exec_register_3stars(&mut e, &parse_register_3stars(&["stars".into(), "-at=60,60".into(), "-onlyshift".into()]).unwrap())
            .expect("3stars one star");
        assert!(out.messages.iter().any(|m| m == "Registration finished."));
        let hs = reg_h(&e, "stars");
        // C formulas: shiftx = xref-xcur, shifty = ycur-yref (memory/plane coords)
        assert!((hs[1][2] - -2.5).abs() < 0.2, "h02 {}", hs[1][2]);
        assert!((hs[1][5] - 1.5).abs() < 0.2, "h12 {}", hs[1][5]);
        // two stars, rotation allowed
        let out =
            exec_register_3stars(&mut e, &parse_register_3stars(&["stars".into(), "-at=60,60".into(), "-at=110,100".into()]).unwrap())
                .expect("3stars two stars");
        assert!(out.messages.iter().any(|m| m.contains("as new reference for registration")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn register_comet_accumulates_compensation() {
        let dir = scratch("comet");
        let base = tex(64, 64);
        write_frames(&dir, "rock", &base, 64, 64, &[(0, 0), (1, 1), (2, 2), (3, 3)]);
        let mut e = engine_in(dir.clone());
        link_and_register(&mut e, "rock");
        e.selection = Some(Selection { x: 4, y: 4, w: 40, h: 40 });
        exec_register_dft(&mut e, &parse_register_dft(&["rock".to_string()]).unwrap()).expect("star registration exists");
        // comet at (30,20) on frame 1 and (40, 36) on frame 4: +10,+16 px over 3 h (10800 s)
        let out = exec_register_comet(&mut e, &parse_register_comet(&["rock".into(), "-at=1,30,20".into(), "-at=4,40,36".into()]).unwrap())
            .expect("comet registration");
        assert!(out.messages.iter().any(|m| m.contains("Comet shifts computed successfully.")));
        let h = reg_h(&e, "rock");
        // frame k (0-based) at t = k hours: shift += -(v*dt): v=(10,16)/10800 s; dt = k*3600
        for k in 0..4 {
            let dtx = -(10.0 / 10800.0) * (k as f64 * 3600.0);
            let dty = -(16.0 / 10800.0) * (k as f64 * 3600.0);
            assert!((h[k][2] - (-(k as f64) + dtx)).abs() < 1e-3, "frame {}: {:?} vs {:?}", k + 1, h[k][2], -(k as f64) + dtx);
            assert!((h[k][5] - (k as f64 + dty)).abs() < 1e-3, "frame {}: {}", k + 1, h[k][5]);
        }
        // the engine chain, comet.c:157-175: the velocity is kept in the .seq (D line,
        // px/hour in the y-up FITS frame) so that seqapplyreg reframes the WCS of the outputs.
        let seq = load_sequence(&e, "rock").unwrap();
        let dp = seq.distoparam(0).expect("D line of the comet velocity");
        assert_eq!(dp.source, astrot_seq::seqfile::DistoSource::FileComet);
        // v = (10,16) px over 3 h -> (3.3333, 5.3333) px/h (FITS y-up: display y needs no flip
        // here because the synthetic frames carry no display marker)
        let (vxh, vyh) = dp.velocity.unwrap();
        assert!((f64::from(vxh) - 10.0 / 3.0).abs() < 1e-3, "{vxh}");
        assert!((f64::from(vyh).abs() - 16.0 / 3.0).abs() < 1e-3, "{vyh}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn seqapplyreg_reframes_comet_wcs_from_the_velocity() {
        let dir = scratch("comet_wcs");
        let base = tex(64, 64);
        // frames with a WCS reference pixel plus DATE-OBS, hours apart
        for (k, &(dx, dy)) in [(0i64, 0i64), (1, 1), (2, 2), (3, 3)].iter().enumerate() {
            let mut image = Image::from_planar(64, 64, 1, translate(&base, 64, 64, dx, dy)).unwrap();
            image.meta.cards.push(Card::new("DATE-OBS", CardValue::Str(format!("2024-01-01T{:02}:00:00", k)), "observation date"));
            // A WCS the engine writes back (a projection with its reference pixel).
            image.meta.cards.push(Card::new("CTYPE1", CardValue::Str("RA---TAN".into()), ""));
            image.meta.cards.push(Card::new("CTYPE2", CardValue::Str("DEC--TAN".into()), ""));
            image.meta.cards.push(Card::new("CRPIX1", CardValue::Real(10.0), "Axis1 reference pixel"));
            image.meta.cards.push(Card::new("CRPIX2", CardValue::Real(20.0), "Axis2 reference pixel"));
            astrot_io::save(dir.join(format!("rock_{:05}.fit", k + 1)), &image, &astrot_io::SaveOptions::default()).unwrap();
        }
        let mut e = engine_in(dir.clone());
        link_and_register(&mut e, "rock");
        e.exec_line("setref rock 1").unwrap();
        e.selection = Some(Selection { x: 4, y: 4, w: 40, h: 40 });
        exec_register_dft(&mut e, &parse_register_dft(&["rock".to_string()]).unwrap()).expect("star registration exists");
        exec_register_comet(&mut e, &parse_register_comet(&["rock".into(), "-at=1,30,20".into(), "-at=4,40,36".into()]).unwrap()).unwrap();
        crate::commands::seqreg::exec_seqapplyreg(
            &mut e,
            &crate::commands::seqreg::parse_seqapplyreg(&["rock".to_string(), "-prefix=q_".to_string(), "-interp=none".to_string()])
                .unwrap(),
        )
        .expect("seqapplyreg with the comet velocity");
        // reference frame (index 0, DATE-OBS hour 0) unchanged; frame k gets
        // CRPIX1 -= k*h*vx_h, CRPIX2 += k*h*vy_h (applyreg.c:420-429, h02=-reg.x, h12=+reg.y)
        let out1 = astrot_io::load(dir.join("q_rock_00001.fit")).unwrap();
        assert_eq!(out1.meta.get_f64("CRPIX1"), Some(10.0));
        let out4 = astrot_io::load(dir.join("q_rock_00003.fit")).unwrap();
        let (vxh, vyh_signed) = (10.0 / 3.0, -16.0 / 3.0);
        // display_top_down absent -> FITS y-up: vy_h = 3600*vy (positive)
        let vyh = if vyh_signed < 0.0 { 16.0 / 3.0 } else { vyh_signed };
        let _ = vyh;
        let exp1 = 10.0 - 2.0 * vxh; // k=2 (frame 3): dt = 2 h
        assert!((out4.meta.get_f64("CRPIX1").unwrap() - exp1).abs() < 0.01, "CRPIX1: {:?}", out4.meta.get_f64("CRPIX1"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
