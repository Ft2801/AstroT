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
}

impl Method {
    fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "global" => Some(Method::Global),
            "psf" => Some(Method::Psf),
            "dft" => Some(Method::Dft),
            "kombat" => Some(Method::Kombat),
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
        }
    }

    /// The value of the canonical parameter.
    fn key(self) -> &'static str {
        match self {
            Method::Global => "global",
            Method::Psf => "psf",
            Method::Dft => "dft",
            Method::Kombat => "kombat",
        }
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct RgbAlignParams {
    method: String,
    /// `-ref=`: the channel the two others are aligned on, which then stays where it is (the reference
    /// `JSAlignChannelsProcess`, folded into this command on 2026-12-06). Without it the engine's
    /// rule: the red channel is the reference and the canvas follows the mean centre.
    #[serde(default)]
    reference: Option<usize>,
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
    for a in args {
        // The last `-ref=` wins: `align_channels` puts the green channel first, as the reference does.
        if let Some(v) = a.strip_prefix("-ref=") {
            reference = Some(channel_of(v).ok_or_else(|| Error::param("ref", format!("{v} is not 0, 1 or 2 (r, g or b), aborting.")))?);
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
    ser(&RgbAlignParams { method: method.key().to_string(), reference })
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
            Samples::Words(v) => v.into_iter().map(f32::from).collect(),
            Samples::Floats(v) => v,
        })
        .collect())
}

/// The stars of one channel, in the engine's coordinates.
fn channel_stars(e: &Engine, plane: &[f32], width: usize, height: usize) -> Vec<PsfStar> {
    let (median, bgnoise, max) =
        astrot_stats::channel_stats(plane, width, height, false).map(|s| (s.median, s.bgnoise, s.max)).unwrap_or((0.0, 1e-4, 1.0));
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

fn exec_rgbalign(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: RgbAlignParams = de(v)?;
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
    if method != Method::Global && selection.is_none() {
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

    let r = p.reference.unwrap_or(0);
    if r > 2 {
        return Err(Error::param("ref", format!("channel {r} does not exist: the image has 3 channels (0 to 2)")));
    }
    let others: Vec<usize> = (0..3).filter(|c| *c != r).collect();
    let mut messages = Vec::new();
    let planes = plan_planes(e)?;
    let mut hs = [EYE; 3];
    match method {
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
            let all: Vec<Vec<PsfStar>> = crate::parx::collect_range(3, |c| channel_stars(e, &planes[c], width, height));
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
            let mut templ = Vec::with_capacity(tw * th);
            for y in 0..th {
                for x in 0..tw {
                    templ.push(reference[(sel.y + y) * width + sel.x + x]);
                }
            }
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

    let ushort = matches!(cfa::plan_plane(e.image()?, 0), Samples::Words(_));
    let img = e.image_mut()?;
    for (c, plane) in warped.iter().enumerate() {
        let out = if ushort { Samples::Words(astrot_filters::wavelets::reget_rawdata(plane)) } else { Samples::Floats(plane.clone()) };
        cfa::set_plan_plane(img, c, &out);
    }
    messages.push(format!("Aligned RGB channels using the {} method", method.name()));
    Ok(Outcome { messages, data: Some(json!({ "method": method.key(), "framing": [x0, y0] })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "rgbalign",
        // `AlignChannels` (the JS process) is this command with the green channel as the
        // reference (see the implied words of `align_channels`).
        aliases: &["align_channels"],
        usage: "rgbalign [-global] [-psf] [-dft] [-kombat] [-ref=0|1|2]",
        summary: "Pipeline rgbalign: align the three channels of the colour image with the star match, \
                  the PSF of one star, the phase correlation or the KOMBAT template match",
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
}
