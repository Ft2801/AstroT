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

use astrot_core::{Error, Result};
use astrot_cv::Interpolation;
use astrot_cv::linalg::gemm33;
use astrot_ops::lateral;
use astrot_register::PsfStar;
use astrot_register::atpmatch::{MatchOutcome, Transformation, star_match_and_checks};
use astrot_register::shiftmethods::{kombat_find_template, register_shift_dft, to_u8_view};
use serde_json::{Value, json};

use super::cfa::{self, Samples};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

/// `MAX_PSF_SELECTION`: the largest selection the one-star method accepts.
const MAX_PSF_SELECTION: usize = 300;
/// `REGLAYER`.
const REGLAYER: usize = 0;
/// Star pairs the global method needs (the engine's registration asks for ten; a homography
/// needs four).
const MIN_PAIRS: i32 = 6;
/// `MAX_STARS_FITTED`: the number of stars the detection of a channel looks for.
const MAX_STARS: usize = 2000;
/// `percent_moved` of the KOMBAT template search.
const PERCENT_MOVED: f64 = 0.5;
/// Channel names of the log, in plane order.
const CHANNEL_NAMES: [&str; 3] = ["red", "green", "blue"];

const EYE: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

/// `rgb_align_method`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Global,
    Psf,
    Dft,
    Kombat,
    /// The lateral colour of a lens: a shift that grows from the centre to the corners.
    Radial,
}

impl Method {
    fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "global" => Some(Method::Global),
            "psf" => Some(Method::Psf),
            "dft" => Some(Method::Dft),
            "kombat" => Some(Method::Kombat),
            "radial" => Some(Method::Radial),
            _ => None,
        }
    }

    /// `rgb_align_method_name`.
    fn name(self) -> &'static str {
        match self {
            Method::Psf => "one star",
            Method::Dft => "image pattern",
            Method::Kombat => "KOMBAT",
            Method::Global => "global star",
            Method::Radial => "lateral colour",
        }
    }

    /// The value of the canonical parameter.
    fn key(self) -> &'static str {
        match self {
            Method::Global => "global",
            Method::Psf => "psf",
            Method::Dft => "dft",
            Method::Kombat => "kombat",
            Method::Radial => "radial",
        }
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct RgbAlignParams {
    method: String,
    /// `-ref=`: the channel the two others are aligned on, which then stays where it is (the reference
    /// `JSAlignChannelsProcess`, which this command also covers). Without it the engine's
    /// rule: the red channel is the reference and the canvas follows the mean centre.
    #[serde(default)]
    reference: Option<usize>,
    /// `-red=`, `-green=`, `-blue=`: what each channel is moved by after the measure.
    #[serde(default, skip_serializing_if = "still")]
    adjust: ChannelMoves,
}

/// How each channel (red, green, blue) is moved by hand, in pixels: outwards at the corners (0 in
/// the centre), to the right, upwards.
pub type ChannelMoves = [[f64; 3]; 3];

/// The farthest a channel is moved by hand, in pixels.
pub const MOVE_REACH: f64 = 20.0;

fn still(m: &ChannelMoves) -> bool {
    m.iter().flatten().all(|v| *v == 0.0)
}

/// `corners[,right[,up]]` of `-red=`, `-green=` and `-blue=`.
fn move_of(v: &str) -> Option<[f64; 3]> {
    let mut out = [0.0; 3];
    let given: Vec<&str> = v.split(',').collect();
    if given.len() > 3 {
        return None;
    }
    for (o, t) in out.iter_mut().zip(given) {
        *o = t.trim().parse().ok().filter(|x: &f64| x.abs() <= MOVE_REACH)?;
    }
    Some(out)
}

/// A channel named by its index or its colour.
fn channel_of(v: &str) -> Option<usize> {
    match v.to_ascii_lowercase().as_str() {
        "0" | "r" | "red" => Some(0),
        "1" | "g" | "green" => Some(1),
        "2" | "b" | "blue" => Some(2),
        _ => None,
    }
}

fn parse_rgbalign(args: &[String]) -> Result<Value> {
    let mut method = Method::Global;
    let mut given = false;
    let mut reference = None;
    let mut adjust = ChannelMoves::default();
    for a in args {
        // The last `-ref=` wins: `align_channels` puts the green channel first, as the reference does.
        if let Some(v) = a.strip_prefix("-ref=") {
            reference = Some(channel_of(v).ok_or_else(|| Error::param("ref", format!("{v} is not 0, 1 or 2 (r, g or b), aborting.")))?);
            continue;
        }
        let moved =
            CHANNEL_NAMES.iter().position(|n| a.strip_prefix('-').and_then(|a| a.strip_prefix(n)).is_some_and(|a| a.starts_with('=')));
        if let Some((c, (_, v))) = moved.zip(a.split_once('=')) {
            adjust[c] = move_of(v).ok_or_else(|| {
                Error::param(CHANNEL_NAMES[c], format!("{v} is not corners,right,up in pixels (up to {MOVE_REACH}), aborting."))
            })?;
            continue;
        }
        let Some(m) = a.strip_prefix('-').and_then(Method::parse) else {
            return Err(Error::param("arguments", format!("Invalid argument {a}, aborting.")));
        };
        if given {
            return Err(Error::param("arguments", "Only one alignment method can be given."));
        }
        method = m;
        given = true;
    }
    ser(&RgbAlignParams { method: method.key().to_string(), reference, adjust })
}

/// A translation, in the engine's frame.
fn translation(dx: f64, dy: f64) -> [f64; 9] {
    [1.0, 0.0, dx, 0.0, 1.0, dy, 0.0, 0.0, 1.0]
}

/// The planes of the loaded image in the engine's memory order and as floats.
fn plan_planes(e: &Engine) -> Result<Vec<Vec<f32>>> {
    let img = e.image()?;
    Ok((0..img.channels())
        .map(|c| match cfa::plan_plane(img, c) {
            Samples::Words(v) => crate::parx::map_collect(&v[..], |&x| f32::from(x)),
            Samples::Floats(v) => v,
        })
        .collect())
}

/// The stars of one channel, in the engine's coordinates.
fn channel_stars(e: &Engine, plane: &[f32], width: usize, height: usize) -> Vec<PsfStar> {
    let (median, bgnoise, max) = match astrot_stats::median(plane) {
        Some(m) => {
            let highest = match crate::parx::extremes(plane).1 {
                v if v.is_finite() => v,
                _ => crate::parx::extremes(&astrot_stats::finite_samples(plane, false)).1,
            };
            (m, astrot_stats::bgnoise(plane, width, height), f64::from(highest))
        }
        None => (0.0, 1e-4, 1.0),
    };
    let layer = astrot_register::Layer {
        data: plane,
        width,
        height,
        mono: true,
        ushort: false,
        byte: false,
        median,
        bgnoise,
        max,
        norm_value: 1.0,
    };
    astrot_register::find_stars(&layer, REGLAYER, &e.starfinder, Some(MAX_STARS)).stars
}

/// The star of the selection closest to its centre: what the one-star method fits.
fn star_in_selection(stars: &[PsfStar], sel: crate::Selection) -> Option<&PsfStar> {
    let (cx, cy) = (sel.x as f64 + sel.w as f64 * 0.5, sel.y as f64 + sel.h as f64 * 0.5);
    stars
        .iter()
        .filter(|s| s.xpos >= sel.x as f64 && s.xpos < (sel.x + sel.w) as f64 && s.ypos >= sel.y as f64 && s.ypos < (sel.y + sel.h) as f64)
        .min_by(|a, b| {
            let da = (a.xpos - cx).powi(2) + (a.ypos - cy).powi(2);
            let db = (b.xpos - cx).powi(2) + (b.ypos - cy).powi(2);
            da.total_cmp(&db)
        })
}

/// The `side x side` crop of a plane at the selection origin (rows past the image read zero).
fn crop(plane: &[f32], width: usize, height: usize, sel: crate::Selection, side: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(side * side);
    for y in 0..side {
        let row = sel.y + y;
        for x in 0..side {
            let col = sel.x + x;
            out.push(if row < height && col < width { plane[row * width + col] } else { 0.0 });
        }
    }
    out
}

/// The planes written back into the image, in the samples it holds.
fn put_planes(e: &mut Engine, planes: &[Vec<f32>]) -> Result<()> {
    let ushort = matches!(cfa::plan_plane(e.image()?, 0), Samples::Words(_));
    let img = e.image_mut()?;
    let samples = crate::parx::tasks(planes, |plane| {
        if ushort { Samples::Words(astrot_filters::wavelets::reget_rawdata(plane)) } else { Samples::Floats(plane.clone()) }
    });
    for (c, out) in samples.iter().enumerate() {
        cfa::set_plan_plane(img, c, out);
    }
    Ok(())
}

/// How far two channels of a lens may be from each other, in pixels.
const LATERAL_REACH: f64 = 8.0;

/// Where the light of each channel is, against the reference one: the model of the optics, when
/// one was measured, over planes that already hold the result of the other methods.
#[derive(Debug, Clone, Default)]
pub struct ChannelFit {
    pub width: usize,
    pub height: usize,
    planes: Vec<Vec<f32>>,
    /// The planes before the alignment, when it has already changed `planes`.
    first: Option<Vec<Vec<f32>>>,
    models: [Option<lateral::RadialShift>; 3],
    pub messages: Vec<String>,
}

impl ChannelFit {
    /// The area `[x, y, w, h]` of the channel `c` aligned and then moved by `by`. The rows go from
    /// the bottom of the picture up.
    pub fn area(&self, c: usize, [x0, y0, w, h]: [usize; 4], by: &ChannelMoves) -> Vec<f32> {
        let [corner, right, up] = by[c];
        let (cx, cy) = (self.width as f64 * 0.5, self.height as f64 * 0.5);
        let radius = cx.hypot(cy).max(1.0);
        // the place in the plane the pixel of the result comes from
        let from = |x: usize, y: usize| {
            let (px, py) = ((x0 + x) as f64 + 0.5, (y0 + y) as f64 + 0.5);
            let qx = px - right - (px - cx) / radius * corner;
            let qy = py - up - (py - cy) / radius * corner;
            let (sx, sy) = self.models[c].map_or((0.0, 0.0), |m| m.at(qx, qy));
            (qx + sx - 0.5, qy + sy - 0.5)
        };
        let (mut mx, mut my, mut out) = (vec![0.0f32; w * h], vec![0.0f32; w * h], vec![0.0f32; w * h]);
        crate::parx::chunks_mut_enum(&mut mx, w, |y, row| row.iter_mut().enumerate().for_each(|(x, v)| *v = from(x, y).0 as f32));
        crate::parx::chunks_mut_enum(&mut my, w, |y, row| row.iter_mut().enumerate().for_each(|(x, v)| *v = from(x, y).1 as f32));
        let src = &self.planes[c];
        astrot_cv::warp::remap_lanczos4_lanes_f32(src, self.width, self.height, 1, &mut out, w, h, &mx, &my);
        hold_within(src, self.width, self.height, &mut out, w, &mx, &my);
        out
    }

    /// The same area before the alignment.
    pub fn area_before(&self, c: usize, [x0, y0, w, h]: [usize; 4]) -> Vec<f32> {
        let plane = &self.first.as_ref().unwrap_or(&self.planes)[c];
        crate::parx::gather_rows(h, w, |k, out| out.extend_from_slice(&plane[(y0 + k) * self.width + x0..][..w]))
    }

    /// The whole planes, moved by `by`.
    fn finish(mut self, by: &ChannelMoves) -> Vec<Vec<f32>> {
        for c in 0..3 {
            if self.models[c].is_some() || by[c] != [0.0; 3] {
                self.planes[c] = self.area(c, [0, 0, self.width, self.height], by);
            }
        }
        self.planes
    }
}

/// The alignment of the channels of `img` by a method that needs no selection, measured but not
/// written: what the preview of the corners shows. When the measure fails the channels stay as
/// they are and the messages say why.
pub fn channel_fit(img: &astrot_core::Image, method: &str, reference: usize, finder: &astrot_register::FinderParams) -> Result<ChannelFit> {
    if img.channels() != 3 || reference > 2 {
        return Err(Error::param("rgbalign", "RGB alignment requires a loaded colour image."));
    }
    let (width, height) = (img.width(), img.height());
    let mut e = Engine::new();
    e.starfinder = *finder;
    e.image = Some(img.clone());
    let planes = plan_planes(&e)?;
    if method == Method::Radial.key() {
        let mut messages = Vec::new();
        let models = match lateral_colour(&e, &planes, reference, width, height, &mut messages) {
            Ok((m, _)) => m,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => {
                messages.push(e.to_string());
                [None; 3]
            }
        };
        return Ok(ChannelFit { width, height, planes, first: None, models, messages });
    }
    let p = RgbAlignParams { method: method.to_string(), reference: Some(reference), adjust: ChannelMoves::default() };
    let (now, messages) = match align(&mut e, &p) {
        Ok(out) => (plan_planes(&e)?, out.messages),
        Err(Error::Cancelled) => return Err(Error::Cancelled),
        Err(e) => (planes.clone(), vec![e.to_string()]),
    };
    Ok(ChannelFit { width, height, planes: now, first: Some(planes), models: [None; 3], messages })
}

/// The model of the shift of each channel from the channel `r`, and the figures of each. A
/// channel already in place, or without enough stars, has none.
fn lateral_colour(
    e: &Engine,
    planes: &[Vec<f32>],
    r: usize,
    width: usize,
    height: usize,
    messages: &mut Vec<String>,
) -> Result<([Option<lateral::RadialShift>; 3], Vec<Value>)> {
    // The rows of a star count from the other edge of the plane, its first pixel from 0.5.
    let stars: Vec<Vec<(f64, f64)>> = crate::parx::task_range(3, |c| {
        channel_stars(e, &planes[c], width, height).iter().map(|s| (s.xpos, height as f64 - s.ypos)).collect()
    });
    if stars[r].len() < lateral::MIN_STARS {
        return Err(Error::param("rgbalign", format!("Not enough stars in the reference channel ({} found), aborting.", stars[r].len())));
    }
    let (mut models, mut data) = ([None; 3], Vec::new());
    for c in (0..3).filter(|c| *c != r) {
        let name = CHANNEL_NAMES[c];
        let Some(f) = lateral::fit(&lateral::pairs(&stars[r], &stars[c], LATERAL_REACH), width, height) else {
            messages.push(format!("Not enough stars in common: the {name} channel is left unchanged."));
            continue;
        };
        data.push(json!({ "channel": c, "stars": f.stars, "before": f.before, "after": f.after }));
        if f.after > 0.9 * f.before || f.before < 0.03 {
            messages.push(format!("The {name} channel is already in place ({:.2} px on {} stars).", f.before, f.stars));
            continue;
        }
        models[c] = Some(f.model);
        messages
            .push(format!("The {name} channel: {:.2} px of shift on {} stars, {:.2} px after the correction", f.before, f.stars, f.after));
    }
    Ok((models, data))
}

/// Keeps every sample within the pixels it was read between: a sharp star gets no dark ring.
fn hold_within(src: &[f32], sw: usize, sh: usize, out: &mut [f32], w: usize, mx: &[f32], my: &[f32]) {
    crate::parx::chunks_mut_enum(out, w, |y, row| {
        for (x, v) in row.iter_mut().enumerate() {
            let (px, py) = (mx[y * w + x].floor() as i64, my[y * w + x].floor() as i64);
            let (mut low, mut high) = (f32::MAX, f32::MIN);
            for dy in 0..2 {
                for dx in 0..2 {
                    let at = (py + dy).clamp(0, sh as i64 - 1) as usize * sw + (px + dx).clamp(0, sw as i64 - 1) as usize;
                    low = low.min(src[at]);
                    high = high.max(src[at]);
                }
            }
            let room = high - low;
            *v = v.clamp(low - 0.1 * room, high + 0.1 * room);
        }
    });
}

fn exec_rgbalign(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: RgbAlignParams = de(v)?;
    if still(&p.adjust) {
        return align(e, &p);
    }
    let radial = p.method == Method::Radial.key();
    // Without `-ref=` the other methods align on red.
    let r = p.reference.unwrap_or(usize::from(radial));
    if p.adjust.get(r).is_some_and(|m| *m != [0.0; 3]) {
        return Err(Error::param("rgbalign", format!("The {} channel is the reference: it cannot be moved.", CHANNEL_NAMES[r])));
    }
    let needs_selection = !matches!(Method::parse(&p.method), Some(Method::Global | Method::Radial));
    let mut fit = if needs_selection {
        let first = Some(plan_planes(e)?);
        let out = align(e, &p)?;
        let img = e.image()?;
        let (width, height) = (img.width(), img.height());
        ChannelFit { width, height, planes: plan_planes(e)?, first, models: [None; 3], messages: out.messages }
    } else {
        // Channels the stars cannot align can still be moved by hand.
        channel_fit(e.image()?, &p.method, r, &e.starfinder)?
    };
    let mut messages = std::mem::take(&mut fit.messages);
    for (c, m) in p.adjust.iter().enumerate().filter(|(_, m)| **m != [0.0; 3]) {
        let name = CHANNEL_NAMES[c];
        messages.push(format!("The {name} channel moved by hand: {:.2} px at the corners, {:.2} px right, {:.2} px up", m[0], m[1], m[2]));
    }
    let planes = fit.finish(&p.adjust);
    put_planes(e, &planes)?;
    Ok(Outcome { messages, data: Some(json!({ "method": p.method, "adjust": p.adjust })) })
}

fn align(e: &mut Engine, p: &RgbAlignParams) -> Result<Outcome> {
    let method = Method::parse(&p.method).ok_or_else(|| Error::param("method", format!("Invalid argument {}, aborting.", p.method)))?;
    let (width, height, channels) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels())
    };
    // `rgb_align_prerequisites_met`.
    if channels != 3 {
        return Err(Error::param("rgbalign", "RGB alignment requires a loaded colour image."));
    }
    let selection = e.selection.filter(|s| s.fits(width, height));
    if !matches!(method, Method::Global | Method::Radial) && selection.is_none() {
        return Err(Error::param(
            "rgbalign",
            format!("The {} alignment method requires a selection. Make one in the image or use the boxselect command.", method.name()),
        ));
    }
    if method == Method::Psf
        && let Some(sel) = selection
        && (sel.w > MAX_PSF_SELECTION || sel.h > MAX_PSF_SELECTION)
    {
        return Err(Error::param(
            "rgbalign",
            "Current selection is too large. To determine the PSF, please make a selection around a single star.",
        ));
    }

    // The lateral colour is measured from green, the channel in the middle of the spectrum.
    let r = p.reference.unwrap_or(usize::from(method == Method::Radial));
    if r > 2 {
        return Err(Error::param("ref", format!("channel {r} does not exist: the image has 3 channels (0 to 2)")));
    }
    let others: Vec<usize> = (0..3).filter(|c| *c != r).collect();
    let mut messages = Vec::new();
    let planes = plan_planes(e)?;
    if method == Method::Radial {
        let (models, data) = lateral_colour(e, &planes, r, width, height, &mut messages)?;
        let fit = ChannelFit { width, height, planes, models, ..Default::default() };
        put_planes(e, &fit.finish(&ChannelMoves::default()))?;
        return Ok(Outcome { messages, data: Some(json!({ "method": method.key(), "channels": data })) });
    }
    let mut hs = [EYE; 3];
    match method {
        Method::Radial => {}
        Method::Global => {
            let ref_stars = channel_stars(e, &planes[r], width, height);
            if ref_stars.len() < 4 {
                return Err(Error::param(
                    "rgbalign",
                    format!("Not enough stars in the reference channel ({} found), aborting.", ref_stars.len()),
                ));
            }
            for &c in &others {
                let stars = channel_stars(e, &planes[c], width, height);
                match star_match_and_checks(&ref_stars, &stars, Transformation::Homography, MIN_PAIRS, 0) {
                    MatchOutcome::Matched { h, warning, .. } => {
                        messages.extend(warning);
                        hs[c] = h.h;
                    }
                    MatchOutcome::Failed(m) => {
                        messages.push(m);
                        messages.push(format!("The {} channel could not be aligned and is left unchanged.", CHANNEL_NAMES[c]));
                    }
                }
            }
        }
        Method::Psf => {
            let sel = selection.ok_or_else(|| Error::param("rgbalign", "no selection"))?;
            let all: Vec<Vec<PsfStar>> = crate::parx::task_range(3, |c| channel_stars(e, &planes[c], width, height));
            let reference = star_in_selection(&all[r], sel).ok_or_else(|| {
                Error::param("rgbalign", format!("No star was found in the selection of the {} channel.", CHANNEL_NAMES[r]))
            })?;
            let (rx, ry) = (reference.xpos, reference.ypos);
            for &c in &others {
                let Some(star) = star_in_selection(&all[c], sel) else {
                    messages.push(format!("No star was found in the selection of the {} channel.", CHANNEL_NAMES[c]));
                    continue;
                };
                // `roundf` of the two centroid differences.
                hs[c] = translation((rx - star.xpos).round(), (ry - star.ypos).round());
            }
        }
        Method::Dft => {
            let sel = selection.ok_or_else(|| Error::param("rgbalign", "no selection"))?;
            let side = sel.w.min(sel.h);
            if side < 2 {
                return Err(Error::param("rgbalign", "The selection is too small for the image pattern method."));
            }
            let reference: Vec<f64> = crop(&planes[r], width, height, sel, side).into_iter().map(f64::from).collect();
            for &c in &others {
                let current: Vec<f64> = crop(&planes[c], width, height, sel, side).into_iter().map(f64::from).collect();
                // `register_shift_dft` reports the translation that brings the channel onto the
                // reference in array rows, while the homography speaks the engine's frame (row 0 at
                // the bottom) and moves the content by `(+x, -y)` in array rows: the row shift
                // goes in mirrored.
                let (sx, sy) = register_shift_dft(&reference, &current, side);
                hs[c] = translation(f64::from(sx), -f64::from(sy));
                messages.push(format!("{} channel shift: ({sx}, {sy})", CHANNEL_NAMES[c]));
            }
        }
        Method::Kombat => {
            let sel = selection.ok_or_else(|| Error::param("rgbalign", "no selection"))?;
            let (tw, th) = (sel.w, sel.h);
            let reference = to_u8_view(&planes[r], false);
            let templ = crate::parx::gather_rows(th, tw, |y, row| {
                let from = (sel.y + y) * width + sel.x;
                row.extend_from_slice(&reference[from..from + tw]);
            });
            let Some((rx, ry, _)) = kombat_find_template(&templ, tw, th, &reference, width, height, None, PERCENT_MOVED) else {
                return Err(Error::param("rgbalign", "The reference selection could not be matched, aborting."));
            };
            for &c in &others {
                let current = to_u8_view(&planes[c], false);
                let Some((cx, cy, score)) = kombat_find_template(&templ, tw, th, &current, width, height, Some((rx, ry)), PERCENT_MOVED)
                else {
                    messages.push(format!("The {} channel could not be matched and is left unchanged.", CHANNEL_NAMES[c]));
                    continue;
                };
                messages.push(format!("KOMBAT match of the {} channel: {score:.3}", CHANNEL_NAMES[c]));
                hs[c] = translation(f64::from(rx - cx), f64::from(ry - cy));
            }
        }
    }

    // `FRAMING_COG`: the canvas moves so that the mean centre of the channels stays at the
    // centre of the image; the reference frame is not resized.
    let (mut cogx, mut cogy) = (0.0f64, 0.0f64);
    for h in &hs {
        let (mut cx, mut cy) = (width as f64 * 0.5, height as f64 * 0.5);
        let w = h[6].mul_add(cx, h[7].mul_add(cy, h[8]));
        if w != 0.0 {
            let d = h[0].mul_add(cx, h[1].mul_add(cy, h[2])) / w;
            let e = h[3].mul_add(cx, h[4].mul_add(cy, h[5])) / w;
            cx = d;
            cy = e;
        }
        cogx += cx;
        cogy += cy;
    }
    cogx /= 3.0;
    cogy /= 3.0;
    // With a reference channel chosen, that channel stays where it is (the reference).
    let (x0, y0) =
        if p.reference.is_some() { (0, 0) } else { ((cogx - width as f64 * 0.5 - 0.5) as i32, (cogy - height as f64 * 0.5 - 0.5) as i32) };
    let hshift = translation(f64::from(x0), f64::from(y0));
    if x0 != 0 || y0 != 0 {
        messages.push(format!("Framing: Shift from reference origin: {x0}, {y0}"));
    }

    let mut warped: Vec<Vec<f32>> = Vec::with_capacity(3);
    for (c, h) in hs.iter().enumerate() {
        let m = gemm33(&hshift, h);
        // `cvTransformImage`: the matrix is the source-to-destination one of the frame.
        let mut out = astrot_register::global::transform_planes(
            &[planes[c].clone()],
            width,
            height,
            width,
            height,
            &m,
            1.0,
            Interpolation::Lanczos4,
            true,
        );
        warped.push(out.pop().unwrap_or_else(|| planes[c].clone()));
    }

    put_planes(e, &warped)?;
    messages.push(format!("Aligned RGB channels using the {} method", method.name()));
    Ok(Outcome { messages, data: Some(json!({ "method": method.key(), "framing": [x0, y0] })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "rgbalign",
        // `AlignChannels` (the JS process) is this command with the green channel as the
        // reference (see the implied words of `align_channels`).
        aliases: &["align_channels"],
        usage: "rgbalign [-global] [-psf] [-dft] [-kombat] [-radial] [-ref=0|1|2] [-red=corners,right,up] [-green=corners,right,up] [-blue=corners,right,up]",
        summary: "Align the three channels of the colour image with the star match, \
                  the PSF of one star, the phase correlation or the KOMBAT template match, or remove the lateral colour of the optics; \
                  a channel can then be moved by hand, in pixels at the corners, to the right and up",
        origins: &[Origin::Engine],
        needs_image: true,
        records_history: true,
        parse: parse_rgbalign,
        exec: exec_rgbalign,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn w(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn only_one_method_may_be_given() {
        let p = parse_rgbalign(&w(&["-dft"])).expect("the method");
        assert_eq!(p["method"], "dft");
        let p = parse_rgbalign(&[]).expect("the default");
        assert_eq!(p["method"], "global");
        assert!(parse_rgbalign(&w(&["-global", "-psf"])).is_err());
        assert!(parse_rgbalign(&w(&["-nope"])).is_err());
        assert!(p.get("reference").is_none_or(Value::is_null), "the engine's reference without -ref=");
        assert_eq!(parse_rgbalign(&w(&["-ref=1", "-ref=b"])).expect("the channel")["reference"], 2, "the last -ref= wins");
        assert!(parse_rgbalign(&w(&["-ref=7"])).is_err());
    }

    /// A deterministic texture, shifted by whole pixels, is what the DFT method recovers.
    fn shifted_pair(size: usize, dx: i32, dy: i32) -> (Vec<f32>, Vec<f32>) {
        let mut base = vec![0.0f32; size * size];
        for (i, v) in base.iter_mut().enumerate() {
            let (x, y) = (i % size, i / size);
            // A few periods of different frequencies, so the correlation peak is unique.
            *v = 0.5 + 0.3 * ((x as f32 * 0.7).sin() * (y as f32 * 0.4).cos()) + 0.1 * (((x + 2 * y) as f32) * 0.31).sin();
        }
        let mut moved = vec![0.0f32; size * size];
        for y in 0..size as i32 {
            for x in 0..size as i32 {
                let (sx, sy) = (x - dx, y - dy);
                if sx >= 0 && sy >= 0 && (sx as usize) < size && (sy as usize) < size {
                    moved[(y as usize) * size + x as usize] = base[(sy as usize) * size + sx as usize];
                }
            }
        }
        (base, moved)
    }

    fn mean_abs_diff(a: &[f32], b: &[f32]) -> f32 {
        if a.is_empty() {
            return 0.0;
        }
        a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len() as f32
    }

    /// `-dft` finds the whole-pixel shift of the channels and brings them back over the red one.
    #[test]
    fn the_image_pattern_method_realigns_the_channels() {
        let size = 96usize;
        let (red, green) = shifted_pair(size, 4, -3);
        let (_, blue) = shifted_pair(size, -2, 5);
        let mut img = Image::new(size, size, 3).expect("the frame");
        let n = size * size;
        let data = img.data_mut();
        data[..n].copy_from_slice(&red);
        data[n..2 * n].copy_from_slice(&green);
        data[2 * n..].copy_from_slice(&blue);
        let mut e = Engine::new();
        e.image = Some(img);
        e.selection = Some(crate::Selection { x: 0, y: 0, w: size, h: size });
        let out = e.exec_line("rgbalign -dft").expect("the alignment");
        assert!(out.messages.iter().any(|m| m.contains("Aligned RGB channels using the image pattern method")), "{:?}", out.messages);
        let img = e.image.as_ref().expect("the image");
        let (r, g, b) = (img.plane(0).expect("r"), img.plane(1).expect("g"), img.plane(2).expect("b"));
        // The interior is where both reference and the moved channel have data.
        let inner = |p: &[f32]| -> Vec<f32> {
            let mut v = Vec::new();
            for y in 8..size - 8 {
                v.extend_from_slice(&p[y * size + 8..y * size + size - 8]);
            }
            v
        };
        let (ri, gi, bi) = (inner(r), inner(g), inner(b));
        assert!(mean_abs_diff(&ri, &gi) < 0.02, "green not aligned: {}", mean_abs_diff(&ri, &gi));
        assert!(mean_abs_diff(&ri, &bi) < 0.02, "blue not aligned: {}", mean_abs_diff(&ri, &bi));
    }

    /// The corners of the preview are the ones of the image the command writes, for both methods
    /// and in both orders of the rows; a channel without stars moves by hand.
    #[test]
    fn channels_move_by_hand_as_the_preview_shows() {
        let (w, h) = (320usize, 200usize);
        let mut data = vec![0.05f32; w * h * 3];
        // one spot near the top right corner of the picture, the same in the three channels
        for (i, v) in data.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32, (i / w % h) as f32);
            *v += 0.8 * (-((x - 280.0).powi(2) + (y - 20.0).powi(2)) / 9.0).exp();
        }
        for method in ["radial", "global"] {
            for top_down in [false, true] {
                let mut img = Image::from_planar(w, h, 3, data.clone()).expect("the image");
                img.meta.display_top_down = top_down;
                let mut e = Engine::new();
                e.image = Some(img.clone());
                let line = format!("rgbalign -{method} -ref=1 -red=4 -blue=0,2,3");
                let out = e.exec_line(&line).expect("moved by hand");
                assert!(out.messages.iter().any(|m| m.contains("red channel moved by hand: 4.00 px")), "{:?}", out.messages);
                let after = e.image.as_ref().expect("the image");
                let middle = |c: usize| {
                    let p = after.plane(c).expect("plane");
                    let (mut sx, mut sy, mut t) = (0.0f64, 0.0, 0.0);
                    for (i, v) in p.iter().enumerate() {
                        let v = f64::from(*v - 0.06).max(0.0);
                        (sx, sy, t) = (sx + v * (i % w) as f64, sy + v * (i / w) as f64, t + v);
                    }
                    (sx / t, sy / t)
                };
                let up = if top_down { -1.0 } else { 1.0 };
                let (red, green, blue) = (middle(0), middle(1), middle(2));
                let k = 4.0 / 160.0f64.hypot(100.0);
                assert!((red.0 - 280.0 - 120.0 * k).abs() < 0.15 && (red.1 - 20.0 + 80.0 * k).abs() < 0.15, "{red:?}");
                assert!((green.0 - 280.0).abs() < 0.02 && (green.1 - 20.0).abs() < 0.02, "{green:?}");
                assert!((blue.0 - 282.0).abs() < 0.1 && (blue.1 - 20.0 - 3.0 * up).abs() < 0.1, "{blue:?}");
                let fit = channel_fit(&img, method, 1, &e.starfinder).expect("the measure");
                let by = [[4.0, 0.0, 0.0], [0.0; 3], [0.0, 2.0, 3.0]];
                let all = plan_planes(&e).expect("planes");
                for c in 0..3 {
                    let area = fit.area(c, [250, 0, 60, 200], &by);
                    let same = (0..200).all(|y| (0..60).all(|x| (area[y * 60 + x] - all[c][y * w + 250 + x]).abs() < 1e-4));
                    assert!(same, "channel {c}, {method}");
                }
            }
        }
        let words = |t: &str| vec![t.to_string()];
        assert!(parse_rgbalign(&words("-red=30")).is_err() && parse_rgbalign(&words("-red=1,2,3,4")).is_err());
        let mut e = Engine::new();
        e.image = Some(Image::from_planar(w, h, 3, data).expect("the image"));
        assert!(e.exec_line("rgbalign -radial -green=1").is_err(), "the reference stays where it is");
    }

    /// A mono image is refused, and the methods that need a selection say so.
    #[test]
    fn the_prerequisites_follow_the_reference() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(32, 32, 1, 0.5).expect("the frame"));
        let err = e.exec_line("rgbalign -global").expect_err("mono").to_string();
        assert!(err.contains("requires a loaded colour image"), "{err}");

        let mut e = Engine::new();
        e.image = Some(Image::filled(32, 32, 3, 0.5).expect("the frame"));
        let err = e.exec_line("rgbalign -dft").expect_err("no selection").to_string();
        assert!(err.contains("requires a selection"), "{err}");

        let mut e = Engine::new();
        e.image = Some(Image::filled(400, 400, 3, 0.5).expect("the frame"));
        e.selection = Some(crate::Selection { x: 0, y: 0, w: 400, h: 400 });
        let err = e.exec_line("rgbalign -psf").expect_err("too large").to_string();
        assert!(err.contains("too large"), "{err}");
    }

    /// Red larger and blue smaller than green, as a refractor draws them: the stars of the
    /// corners come back together, in both orders of the rows.
    #[test]
    fn the_lateral_colour_of_a_lens_is_removed() {
        let (w, h) = (900usize, 600usize);
        let stars: Vec<(f64, f64, f64)> = (0..150u32)
            .map(|i| (f64::from(i * 7919 % 860) + 20.3, f64::from(i * 104_729 % 560) + 20.6, 0.2 + 0.6 * f64::from(i % 7) / 7.0))
            .collect();
        for top_down in [false, true] {
            let mut data = vec![0.0f32; w * h * 3];
            for (c, k) in [(0usize, 0.004f64), (1, 0.0), (2, -0.003)] {
                for (i, v) in data[c * w * h..(c + 1) * w * h].iter_mut().enumerate() {
                    *v = 0.05 + 0.002 * ((i * 7919 + c) % 101) as f32 / 101.0;
                }
                for &(x, y, a) in &stars {
                    let q = ((x - 450.0).powi(2) + (y - 300.0).powi(2)) / (450.0f64.powi(2) + 300.0f64.powi(2));
                    let (sx, sy) = (x + (x - 450.0) * k * (1.0 + 0.5 * q), y + (y - 300.0) * k * (1.0 + 0.5 * q) + 0.4 * k.signum());
                    for py in (sy as usize).saturating_sub(8)..(sy as usize + 9).min(h) {
                        for px in (sx as usize).saturating_sub(8)..(sx as usize + 9).min(w) {
                            let d = (px as f64 + 0.5 - sx).powi(2) + (py as f64 + 0.5 - sy).powi(2);
                            data[c * w * h + py * w + px] += (a * (-d / 4.5).exp()) as f32;
                        }
                    }
                }
            }
            let mut e = Engine::new();
            let mut img = Image::from_planar(w, h, 3, data).expect("the image");
            img.meta.display_top_down = top_down;
            let green = img.data()[w * h..2 * w * h].to_vec();
            e.image = Some(img);
            let out = e.exec_line("rgbalign -radial").expect("the command");
            let channels = out.data.expect("the figures")["channels"].as_array().expect("two channels").clone();
            assert_eq!(channels.len(), 2);
            for c in channels {
                assert!(c["before"].as_f64() > Some(0.6) && c["after"].as_f64() < Some(0.15), "{c}");
            }
            let img = e.image.as_ref().expect("the image");
            assert_eq!(&img.data()[w * h..2 * w * h], &green[..], "green stays as it was");
            // the light of every star falls on the same place in the three channels
            let middle = |c: usize, x: f64, y: f64| {
                let (mut sx, mut sy, mut t) = (0.0, 0.0, 0.0);
                for py in y as usize - 6..y as usize + 7 {
                    for px in x as usize - 6..x as usize + 7 {
                        let v = f64::from(img.data()[c * w * h + py * w + px] - 0.052).max(0.0);
                        (sx, sy, t) = (sx + v * px as f64, sy + v * py as f64, t + v);
                    }
                }
                (sx / t, sy / t)
            };
            let alone = |s: &&(f64, f64, f64)| stars.iter().filter(|o| (o.0 - s.0).hypot(o.1 - s.1) < 24.0).count() == 1;
            let mut worst = 0.0f64;
            for s in stars.iter().filter(alone) {
                let g = middle(1, s.0, s.1);
                for c in [0, 2] {
                    let o = middle(c, s.0, s.1);
                    worst = worst.max((o.0 - g.0).hypot(o.1 - g.1));
                }
            }
            assert!(worst < 0.25, "{worst} px, top_down {top_down}");
        }
    }
}
