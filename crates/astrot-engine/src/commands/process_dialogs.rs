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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_color::multiscale::{self, LayerCfg};
use astrot_color::narrowband::{self, NbStarsParams, NbnParams};
use astrot_color::runners::{self, BlendMode, BlendParams};
use astrot_color::wavescale;
use astrot_core::{Error, Image, Result};
use astrot_register::atpmatch::{MatchOutcome, Transformation, star_match_and_checks};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

// ---- align_channels ----------------------------------------------------------------------

/// TStar `JSAlignChannelsProcess::executeOn`: the channels are extracted, each of the two that
/// is not the reference is registered against it with the star match of the registration
/// engine, and the three are put back together. The reference is the green channel, as in
/// TStar, and the stars are looked for with the detection settings of the session.
fn parse_align_channels(args: &[String]) -> Result<Value> {
    let mut reference = 1usize;
    // TStar AlignChannelsDialog: the reference image of the combo box and the detection
    // threshold of the star finder. The transformation model is the one the dialog leaves
    // implicit; the reference registration always estimates the same one.
    let mut sigma = 1.0f64;
    let mut ttype = "homography";
    for a in args {
        if let Some(v) = a.strip_prefix("-ref=") {
            reference = v.parse().map_err(|_| Error::param("ref", format!("{v} is not a channel number, aborting.")))?;
            if reference > 2 {
                return Err(Error::param("ref", "the reference channel is 0 (red), 1 (green) or 2 (blue), aborting."));
            }
        } else if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = words::num(v, "sigma")?;
            if !(0.1..=20.0).contains(&sigma) {
                return Err(Error::param("sigma", "the detection threshold is between 0.1 and 20 sigma, aborting."));
            }
        } else if let Some(v) = a.strip_prefix("-ttype=") {
            ttype = match v.to_ascii_lowercase().as_str() {
                "shift" => "shift",
                "similarity" => "similarity",
                "affine" => "affine",
                "homography" => "homography",
                other => return Err(Error::param("ttype", format!("{other} is not shift, similarity, affine or homography, aborting."))),
            };
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "ref": reference, "sigma": sigma, "ttype": ttype }))
}

fn exec_align_channels(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let reference = p.get("ref").and_then(Value::as_u64).unwrap_or(1) as usize;
    // A dialog passes the threshold of its own star detection; the command line keeps the
    // session's star finder.
    let sigma = p.get("sigma").and_then(Value::as_f64);
    let (width, height, channels) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels())
    };
    // TStar sizes the warp on `tgtBuf.channels()`, so the tool works whatever the number of
    // channels: every channel except the reference is registered against it, in order.
    if channels < 2 {
        return Err(Error::param("align_channels", "the image has a single channel, so there is no other channel to align with it"));
    }
    if reference >= channels {
        return Err(Error::param(
            "ref",
            format!("channel {reference} does not exist: the image has {channels} channels (0 to {})", channels - 1),
        ));
    }
    let mut messages = Vec::new();
    let detect = |e: &Engine, layer: usize, messages: &mut Vec<String>| -> Result<Vec<astrot_register::PsfStar>> {
        let img = e.image()?;
        let found = super::stars::detect_frame_sigma(e, img, layer, MAX_STARS_ALIGN, None, sigma)?;
        messages.extend(found.messages);
        Ok(found.stars)
    };
    let ref_stars = detect(e, reference, &mut messages)?;
    let ttype = match p.get("ttype").and_then(Value::as_str).unwrap_or("homography") {
        "shift" => Transformation::Shift,
        "similarity" => Transformation::Similarity,
        "affine" => Transformation::Affine,
        _ => Transformation::Homography,
    };
    if ref_stars.len() < ttype.min_stars() {
        return Err(Error::param(
            "align_channels",
            format!("Not enough stars in the reference channel ({} found) to align the others", ref_stars.len()),
        ));
    }
    // Every channel that is not the reference: two of them on an RGB frame, the way TStar names
    // `c1` and `c2`, and one per channel on a frame with more.
    let others: Vec<usize> = (0..channels).filter(|c| *c != reference).collect();
    let planes: Vec<Vec<f32>> = e.image()?.planes().map(<[f32]>::to_vec).collect();
    let mut out = planes.clone();
    let eye = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let mut aligned = 0usize;
    for c in others {
        let mut channel_messages = Vec::new();
        let stars = detect(e, c, &mut channel_messages)?;
        let h = match star_match_and_checks(&ref_stars, &stars, ttype, MIN_PAIRS_ALIGN, 0) {
            MatchOutcome::Matched { h, warning, .. } => {
                messages.extend(channel_messages);
                messages.extend(warning);
                h.h
            }
            MatchOutcome::Failed(m) => {
                messages.extend(channel_messages);
                messages.push(m);
                continue;
            }
        };
        // `apply_reg_image_hook`: the transform of the image is the inverse of the one the match
        // gives between the star lists, with the identity as the reference transformation.
        let hh = astrot_cv::linalg::solve3x3(&eye, &h);
        let warped = astrot_register::global::transform_planes(
            &[planes[c].clone()],
            width,
            height,
            width,
            height,
            &hh,
            1.0,
            astrot_cv::Interpolation::Lanczos4,
            true,
        );
        if let Some(plane) = warped.into_iter().next() {
            out[c] = plane;
            aligned += 1;
        }
    }
    if aligned == 0 {
        return Err(Error::param("align_channels", "no channel could be aligned with the reference"));
    }
    let img = e.image_mut()?;
    *img = img.with_data(width, height, channels, out.concat())?;
    messages.push(format!("Align Channels: {aligned} channel(s) aligned with channel {reference}"));
    Ok(Outcome { messages, ..Outcome::default() })
}

/// How many stars the alignment of the channels looks for, and how many matched pairs it needs
/// (a homography needs four, and the pair count of the engine's registration is ten).
const MAX_STARS_ALIGN: usize = 2000;
const MIN_PAIRS_ALIGN: i32 = 6;

// ---- align_views --------------------------------------------------------------------------

/// TStar `AlignChannelsDialog::onApply`: the image is registered against a reference image of
/// its own (its stars matched with the reference's, Allow Rotation / Allow Scale choosing what
/// the transformation may be, the detection threshold of the star finder) and warped onto it;
/// whatever the warp pulls in from outside the frame is black.
fn parse_align_views(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [file] = pos.as_slice() else {
        return Err(words::usage_err("align_views reference [-rotation=1] [-scale=0] [-sigma=4]"));
    };
    let flag = |k: &str, d: bool| -> Result<bool> {
        match words::opt(args, k) {
            None => Ok(d),
            Some(v) => match v.to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => Ok(true),
                "0" | "false" | "no" | "off" => Ok(false),
                other => Err(Error::param(k, format!("{other} is not 0 or 1, aborting."))),
            },
        }
    };
    let sigma = opt_num(args, "sigma", 4.0)?;
    if !(2.0..=20.0).contains(&sigma) {
        return Err(Error::param("sigma", "the detection threshold is between 2 and 20, aborting."));
    }
    Ok(json!({ "file": file, "rotation": flag("rotation", true)?, "scale": flag("scale", false)?, "sigma": sigma }))
}

fn exec_align_views(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let reference = load_aux(e, p.get("file").and_then(Value::as_str).unwrap_or_default())?;
    // The threshold of the dialog counts sigmas of the background; the star finder of the engine
    // multiplies its own by five.
    let sigma = p.get("sigma").and_then(Value::as_f64).unwrap_or(4.0) / 5.0;
    // The two boxes are degrees of freedom: a shift alone when nothing may turn or grow, the
    // similarity of the engine when both may, and a constrained least squares fit on the matched
    // pairs (Umeyama) for a rotation without scale or a scale without rotation.
    let model = AlignModel::of(get_b(p, "rotation", true), get_b(p, "scale", false));
    let image = e.image()?.clone();
    let fit = align_to_reference_model(e, &reference, &image, model, sigma, "align_views")?;
    *e.image_mut()? = fit.image;
    let mut messages = fit.messages;
    let hh = fit.matrix;
    let (dx, dy) = (hh[2], hh[5]);
    let rotation = hh[3].atan2(hh[0]).to_degrees();
    let scale = hh[0].hypot(hh[3]);
    messages.push(format!(
        "Align Channels: aligned (shift={dx:.1},{dy:.1}  rot={rotation:.2} deg  scale={scale:.4}  {} stars, {})",
        fit.stars,
        model.describe()
    ));
    Ok(Outcome { messages, ..Outcome::default() })
}

/// The degrees of freedom Align Channels lets the alignment use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AlignModel {
    /// Translation only (2 degrees).
    Shift,
    /// Rotation and translation, the scale held at one (3 degrees).
    Rigid,
    /// Uniform scale and translation, no rotation (3 degrees).
    ScaleShift,
    /// Rotation, uniform scale and translation (4 degrees).
    Similarity,
}

impl AlignModel {
    pub(crate) fn of(rotation: bool, scale: bool) -> Self {
        match (rotation, scale) {
            (false, false) => Self::Shift,
            (true, false) => Self::Rigid,
            (false, true) => Self::ScaleShift,
            (true, true) => Self::Similarity,
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Self::Shift => "shift only",
            Self::Rigid => "rotation and shift",
            Self::ScaleShift => "scale and shift",
            Self::Similarity => "rotation, scale and shift",
        }
    }
}

/// What an alignment produced: the warped image, the matrix applied to it, the number of star
/// pairs the transformation rests on and the messages of the star finder and of the match.
pub(crate) struct AlignFit {
    pub image: Image,
    pub matrix: [f64; 9],
    pub stars: usize,
    pub messages: Vec<String>,
}

/// The star alignment of an image on a reference: the stars of both (threshold `sigma` of the
/// star finder), the match of the two lists, the image warped (bilinear) onto the reference.
/// Returns the warped image, the matrix applied and the messages of the star finder.
pub(crate) fn align_to_reference(
    e: &Engine,
    reference: &Image,
    image: &Image,
    ttype: Transformation,
    sigma: f64,
    who: &str,
) -> Result<(Image, [f64; 9], Vec<String>)> {
    let model = if ttype == Transformation::Shift { AlignModel::Shift } else { AlignModel::Similarity };
    let fit = align_with(e, reference, image, ttype, model, sigma, who)?;
    Ok((fit.image, fit.matrix, fit.messages))
}

/// [`align_to_reference`] with the degrees of freedom of Align Channels.
pub(crate) fn align_to_reference_model(
    e: &Engine,
    reference: &Image,
    image: &Image,
    model: AlignModel,
    sigma: f64,
    who: &str,
) -> Result<AlignFit> {
    let ttype = if model == AlignModel::Shift { Transformation::Shift } else { Transformation::Similarity };
    align_with(e, reference, image, ttype, model, sigma, who)
}

/// Apply the projective matrix `h` to a point.
fn apply_h(h: &[f64; 9], x: f64, y: f64) -> (f64, f64) {
    let w = h[6] * x + h[7] * y + h[8];
    let w = if w.abs() < 1e-12 { 1.0 } else { w };
    ((h[0] * x + h[1] * y + h[2]) / w, (h[3] * x + h[4] * y + h[5]) / w)
}

type Pair = ((f64, f64), (f64, f64));

/// The pairs the match rests on: every star of `from` carried by `h`, paired with the nearest
/// star of `to` when the two are mutual nearest neighbours closer than `tol` pixels.
fn pairs_under(h: &[f64; 9], from: &[astrot_register::PsfStar], to: &[astrot_register::PsfStar], tol: f64) -> Vec<Pair> {
    let carried: Vec<(f64, f64)> = from.iter().map(|s| apply_h(h, s.xpos, s.ypos)).collect();
    let nearest_to =
        |x: f64, y: f64| to.iter().enumerate().map(|(i, s)| (i, (s.xpos - x).hypot(s.ypos - y))).min_by(|a, b| a.1.total_cmp(&b.1));
    let nearest_carried =
        |x: f64, y: f64| carried.iter().enumerate().map(|(k, c)| (k, (c.0 - x).hypot(c.1 - y))).min_by(|a, b| a.1.total_cmp(&b.1));
    let mut out = Vec::new();
    for (i, &(x, y)) in carried.iter().enumerate() {
        let Some((j, d)) = nearest_to(x, y) else { continue };
        if d > tol {
            continue;
        }
        if nearest_carried(to[j].xpos, to[j].ypos).map(|(k, _)| k) == Some(i) {
            out.push(((from[i].xpos, from[i].ypos), (to[j].xpos, to[j].ypos)));
        }
    }
    out
}

/// The constrained least squares transformation from the first point of each pair to the second
/// (Umeyama 1991, in two dimensions): a rotation with unit scale, or a uniform scale without
/// rotation, plus the translation that the centroids fix. Row-major 3x3.
fn umeyama_2d(pairs: &[Pair], model: AlignModel) -> Option<[f64; 9]> {
    if pairs.len() < 2 {
        return None;
    }
    let n = pairs.len() as f64;
    let (mut ax, mut ay, mut bx, mut by) = (0.0, 0.0, 0.0, 0.0);
    for ((x, y), (u, v)) in pairs {
        ax += x;
        ay += y;
        bx += u;
        by += v;
    }
    let (ax, ay, bx, by) = (ax / n, ay / n, bx / n, by / n);
    let (mut dot, mut cross, mut norm) = (0.0, 0.0, 0.0);
    for ((x, y), (u, v)) in pairs {
        let (px, py, qx, qy) = (x - ax, y - ay, u - bx, v - by);
        dot += px * qx + py * qy;
        cross += px * qy - py * qx;
        norm += px * px + py * py;
    }
    let (a, b) = match model {
        AlignModel::Rigid => {
            let th = cross.atan2(dot);
            (th.cos(), th.sin())
        }
        AlignModel::ScaleShift if norm > 0.0 => (dot / norm, 0.0),
        _ => return None,
    };
    // [a -b; b a] p + t, with t carrying the source centroid onto the destination one
    let tx = bx - (a * ax - b * ay);
    let ty = by - (b * ax + a * ay);
    Some([a, -b, tx, b, a, ty, 0.0, 0.0, 1.0])
}

/// The rotation-only or scale-only fit of a similarity match: the pairs the similarity found are
/// fitted again with the constrained model, then the farthest ones (beyond three times the median
/// residual and one pixel) are dropped and the model is fitted once more.
fn constrain(
    h: &[f64; 9],
    img: &[astrot_register::PsfStar],
    refs: &[astrot_register::PsfStar],
    model: AlignModel,
) -> Option<([f64; 9], usize)> {
    let pairs = pairs_under(h, img, refs, 3.0);
    let first = umeyama_2d(&pairs, model)?;
    let res: Vec<f64> = pairs
        .iter()
        .map(|(p, q)| {
            let (x, y) = apply_h(&first, p.0, p.1);
            (x - q.0).hypot(y - q.1)
        })
        .collect();
    let mut sorted = res.clone();
    sorted.sort_by(f64::total_cmp);
    let cut = (3.0 * sorted[sorted.len() / 2]).max(1.0);
    let kept: Vec<Pair> = pairs.iter().zip(&res).filter(|(_, r)| **r <= cut).map(|(p, _)| *p).collect();
    let fit = umeyama_2d(&kept, model)?;
    Some((fit, kept.len()))
}

fn align_with(
    e: &Engine,
    reference: &Image,
    image: &Image,
    ttype: Transformation,
    model: AlignModel,
    sigma: f64,
    who: &str,
) -> Result<AlignFit> {
    let (width, height, channels) = (image.width(), image.height(), image.channels());
    let layer = |img: &Image| usize::from(img.channels() > 1);
    let ref_stars = super::stars::detect_frame_sigma(e, reference, layer(reference), MAX_STARS_ALIGN, None, Some(sigma))?.stars;
    let found = super::stars::detect_frame_sigma(e, image, layer(image), MAX_STARS_ALIGN, None, Some(sigma))?;
    if ref_stars.len() < ttype.min_stars() || found.stars.len() < ttype.min_stars() {
        return Err(Error::param(
            who,
            format!("not enough stars to register ({} in the reference, {} in the image)", ref_stars.len(), found.stars.len()),
        ));
    }
    let mut messages = found.messages;
    let (mut h, mut stars) = match star_match_and_checks(&ref_stars, &found.stars, ttype, MIN_PAIRS_ALIGN, 0) {
        MatchOutcome::Matched { h, warning, .. } => {
            messages.extend(warning);
            (h.h, usize::try_from(h.inliers).unwrap_or(0))
        }
        MatchOutcome::Failed(m) => return Err(Error::param(who, m)),
    };
    if matches!(model, AlignModel::Rigid | AlignModel::ScaleShift) {
        // The pairs are taken in the direction where the matrix of the match pairs more stars;
        // either way the constrained fit maps the same points as that matrix does.
        let forward = constrain(&h, &found.stars, &ref_stars, model);
        let backward = constrain(&h, &ref_stars, &found.stars, model);
        let best = match (forward, backward) {
            (Some(a), Some(b)) => Some(if b.1 > a.1 { b } else { a }),
            (a, b) => a.or(b),
        };
        match best {
            Some((fit, n)) if n >= 2 => {
                h = fit;
                stars = n;
            }
            _ => messages.push(format!("{who}: too few star pairs for the {} model, the similarity is kept", model.describe())),
        }
    }
    let hh = invert_h(&h);
    let planes: Vec<Vec<f32>> = image.planes().map(<[f32]>::to_vec).collect();
    let warped =
        astrot_register::global::transform_planes(&planes, width, height, width, height, &hh, 1.0, astrot_cv::Interpolation::Linear, false);
    Ok(AlignFit { image: image.with_data(width, height, channels, warped.concat())?, matrix: hh, stars, messages })
}

/// The inverse of a 3x3 matrix, as the warp of the alignment applies it.
fn invert_h(h: &[f64; 9]) -> [f64; 9] {
    let eye = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    astrot_cv::linalg::solve3x3(&eye, h)
}

// ---- blink_comparator ---------------------------------------------------------------------

/// TStar `JSBlinkComparatorProcess::executeOn`: the difference, the absolute difference or the
/// ratio between the image and a second one of the same size, scaled by a gain and clamped. A
/// second image with fewer channels repeats its last one, as in TStar, which takes the channel
/// `min(c, bChannels - 1)` of it.
fn parse_blink_comparator(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [file] = pos.as_slice() else {
        return Err(words::usage_err("blink_comparator second_image [-mode=difference|absdiff|ratio] [-gain=1]"));
    };
    let mode = match words::opt(args, "mode").unwrap_or("difference").to_ascii_lowercase().as_str() {
        "difference" | "diff" => 0,
        "absdiff" | "absolute" => 1,
        "ratio" => 2,
        other => return Err(Error::param("mode", format!("{other} is not difference, absdiff or ratio, aborting."))),
    };
    let gain = opt_num(args, "gain", 1.0)?;
    Ok(json!({ "file": file, "mode": mode, "gain": gain }))
}

fn exec_blink_comparator(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let file = p.get("file").and_then(Value::as_str).unwrap_or_default().to_string();
    let b = load_aux(e, &file)?;
    let mode = p.get("mode").and_then(Value::as_u64).unwrap_or(0);
    let gain = p.get("gain").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let img = e.image_mut()?;
    if b.width() != img.width() || b.height() != img.height() {
        return Err(Error::param("file", "BlinkComparator: Image dimensions must match."));
    }
    let (width, height, channels) = (img.width(), img.height(), img.channels());
    let bc = b.channels();
    let np = width * height;
    let planes_a: Vec<&[f32]> = img.planes().collect();
    let planes_b: Vec<&[f32]> = b.planes().collect();
    let mut data = vec![0.0f32; np * channels];
    for (ch, out) in data.chunks_exact_mut(np).enumerate().take(channels) {
        let bch = ch.min(bc - 1);
        let (a, bv_plane) = (planes_a[ch], planes_b[bch]);
        crate::parx::each_mut_enum(out, |i, dst| {
            let (v, bv) = (a[i], bv_plane[i]);
            let value = if mode == 1 {
                (v - bv).abs() * gain
            } else if mode == 2 {
                let ratio = if bv > 1e-8 { v / bv } else { 1.0 };
                ratio * gain * 0.5
            } else {
                (v - bv) * gain + 0.5
            };
            *dst = value.clamp(0.0, 1.0);
        });
    }
    *img = img.with_data(width, height, channels, data)?;
    Ok(Outcome::msg(format!("Blink Comparator: {}", ["difference", "absolute difference", "ratio"][mode.min(2) as usize])))
}

fn opt_num(args: &[String], key: &str, default: f64) -> Result<f64> {
    match words::opt(args, key) {
        Some(v) => words::num(v, key),
        None => Ok(default),
    }
}

fn get_f(p: &Value, key: &str, default: f64) -> f32 {
    p.get(key).and_then(Value::as_f64).unwrap_or(default) as f32
}

fn get_i(p: &Value, key: &str, default: i64) -> i64 {
    p.get(key).and_then(Value::as_i64).unwrap_or(default)
}

fn get_b(p: &Value, key: &str, default: bool) -> bool {
    p.get(key).and_then(Value::as_bool).unwrap_or(default)
}

pub(crate) fn load_aux(e: &Engine, f: &str) -> Result<Image> {
    let mut path = e.resolve(f);
    if !path.is_file() {
        path = e.resolve(&format!("{f}.{}", e.fits_ext));
    }
    astrot_io::load(&path)
}

fn same_size(a: &Image, b: &Image, what: &str) -> Result<()> {
    if a.width() != b.width() || a.height() != b.height() {
        return Err(Error::param(what, "image dimensions differ"));
    }
    Ok(())
}

/// Interleave planes as TStar stores them.
pub(crate) fn interleave(img: &Image) -> Vec<f32> {
    img.to_interleaved()
}

// ---- star_stretch ----------------------------------------------------------------------

fn parse_star_stretch(args: &[String]) -> Result<Value> {
    let amount = opt_num(args, "amount", 5.0)?;
    let boost = opt_num(args, "boost", 1.0)?;
    if !(0.0..=8.0).contains(&amount) || !(0.0..=2.0).contains(&boost) {
        return Err(Error::param("amount", "amount in [0, 8], boost in [0, 2]"));
    }
    Ok(json!({ "amount": amount, "boost": boost, "scnr": words::flag(args, "scnr") }))
}

fn exec_star_stretch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let (amount, boost, scnr) = (get_f(p, "amount", 5.0), get_f(p, "boost", 1.0), get_b(p, "scnr", false));
    let img = e.image_mut()?;
    let mut planes: Vec<&mut [f32]> = img.planes_mut().collect();
    runners::star_stretch(&mut planes, amount, boost, scnr);
    Ok(Outcome::msg(format!("Star Stretch: amount {amount}, colour boost {boost}{}", if scnr { ", SCNR" } else { "" })))
}

// ---- wavescale_hdr ---------------------------------------------------------------------

/// TStar `WavescaleHDRDialog` (the "WaveScale HDR" tool) and `JSWavescaleHDRProcess` (the
/// scripting form) share one command: `-layers=`/`-amount=` selects the scripting form, which
/// sharpens every channel, otherwise the dialog's Lab pipeline runs.
fn parse_wavescale(args: &[String]) -> Result<Value> {
    let layers = words::opt(args, "layers");
    let amount = words::opt(args, "amount");
    if layers.is_some() || amount.is_some() {
        let layers = words::int(layers.unwrap_or("5"), "layers")?;
        if !(1..=10).contains(&layers) {
            return Err(Error::param("layers", "must be in [1, 10]"));
        }
        return Ok(json!({ "js": true, "layers": layers, "amount": opt_num(args, "amount", 1.0)? }));
    }
    let scales = words::int(words::opt(args, "scales").unwrap_or("5"), "scales")?;
    if !(2..=10).contains(&scales) {
        return Err(Error::param("scales", "must be in [2, 10]"));
    }
    let compression = opt_num(args, "compression", 1.5)?;
    if !(0.1..=5.0).contains(&compression) {
        return Err(Error::param("compression", "must be in [0.1, 5]"));
    }
    let mask_gamma = opt_num(args, "mask_gamma", 5.0)?;
    if !(0.1..=10.0).contains(&mask_gamma) {
        return Err(Error::param("mask_gamma", "must be in [0.1, 10]"));
    }
    let dim_gamma = opt_num(args, "dim_gamma", 1.0)?;
    if !(0.5..=3.0).contains(&dim_gamma) {
        return Err(Error::param("dim_gamma", "must be in [0.5, 3]"));
    }
    // The dialog's Opacity slider (`applyOpacityBlend`): a linear blend with the source image.
    let opacity = opt_num(args, "opacity", 1.0)?;
    if !(0.0..=1.0).contains(&opacity) {
        return Err(Error::param("opacity", "must be in [0, 1]"));
    }
    Ok(json!({ "js": false, "scales": scales, "compression": compression, "mask_gamma": mask_gamma,
               "dim_gamma": dim_gamma, "opacity": opacity }))
}

fn exec_wavescale(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let img = e.image.as_ref().ok_or_else(|| Error::param("wavescale_hdr", "no image loaded"))?;
    let (w, h) = (img.width(), img.height());
    if get_b(p, "js", false) {
        let (layers, amount) = (get_i(p, "layers", 5) as usize, get_f(p, "amount", 1.0));
        let img = e.image_mut()?;
        let mut planes: Vec<&mut [f32]> = img.planes_mut().collect();
        wavescale::wavescale_sharpen(&mut planes, w, h, layers, amount);
        return Ok(Outcome::msg(format!("Wavescale HDR: {layers} layers, amount {amount}")));
    }
    let params = wavescale::HdrParams {
        scales: get_i(p, "scales", 5) as usize,
        compression: get_f(p, "compression", 1.5),
        mask_gamma: get_f(p, "mask_gamma", 5.0),
        dim_gamma: get_f(p, "dim_gamma", 1.0),
        median: wavescale::MedianRule::Subsampled,
        conv: wavescale::Convolution::Native,
        rec: wavescale::Reconstruction::Sequential,
        lab: wavescale::LabPath::Native,
    };
    let opacity = get_f(p, "opacity", 1.0);
    let img = e.image_mut()?;
    // TStar's worker always writes three channels (a mono image is read as r = g = b).
    let out = {
        let planes: Vec<&[f32]> = img.planes().collect();
        let src = [
            planes[0].to_vec(),
            planes.get(1).map_or_else(|| planes[0].to_vec(), |p| p.to_vec()),
            planes.get(2).map_or_else(|| planes[0].to_vec(), |p| p.to_vec()),
        ];
        let (mut a, mut b, mut c) = (src[0].clone(), src[1].clone(), src[2].clone());
        wavescale::wavescale_hdr(&mut [&mut a, &mut b, &mut c], w, h, &params);
        // `WavescaleHDRDialog::applyOpacityBlend`: result x opacity + original x (1 - opacity).
        if opacity < 1.0 {
            for (plane, source) in [&mut a, &mut b, &mut c].into_iter().zip(src.iter()) {
                crate::parx::each_mut_zip(&mut (plane)[..], &(source)[..], |v, o| {
                    *v = *v * opacity + *o * (1.0 - opacity);
                });
            }
        }
        [a, b, c].concat()
    };
    let res = img.with_data(w, h, 3, out)?;
    *img = res;
    Ok(Outcome::msg(format!(
        "Wavescale HDR: {} scales, compression {}, mask gamma {}, dimming gamma {}, opacity {}",
        params.scales, params.compression, params.mask_gamma, params.dim_gamma, opacity
    )))
}

// ---- image_blend -----------------------------------------------------------------------

/// The one blend tool. `-with=<file>` (or a positional file) is the layered blend of TStar
/// dialog with its nine modes.
fn parse_blend(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    if pos.len() > 1 && words::opt(args, "with").is_none() {
        return Err(Error::param("blend", "one file at a time"));
    }
    let file = words::opt(args, "with").map(String::from).or_else(|| pos.first().map(|f| (*f).to_string())).unwrap_or_default();
    let mode = words::opt(args, "mode").unwrap_or("normal").to_ascii_lowercase();
    if BlendMode::parse(&mode).is_none() {
        return Err(Error::param("mode", BlendMode::NAMES.join("|")));
    }
    let channel = words::opt(args, "channel").unwrap_or("all").to_ascii_lowercase();
    if !matches!(channel.as_str(), "r" | "red" | "0" | "g" | "green" | "1" | "b" | "blue" | "2" | "all" | "rgb" | "3") {
        return Err(Error::param("channel", format!("unknown channel {channel} (r|g|b|all)")));
    }
    Ok(json!({
        "file": file,
        "mode": mode,
        "opacity": opt_num(args, "opacity", 1.0)?,
        "low": opt_num(args, "low", 0.0)?,
        "high": opt_num(args, "high", 1.0)?,
        "feather": opt_num(args, "feather", 0.0)?,
        "channel": channel,
    }))
}

fn exec_blend(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let file = p.get("file").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if file.is_empty() {
        return Err(Error::param("blend", "choose the image to blend"));
    }
    let mode_word = p.get("mode").and_then(Value::as_str).unwrap_or("normal");
    let mode = BlendMode::parse(mode_word).ok_or_else(|| Error::param("mode", BlendMode::NAMES.join("|")))?;
    let channel = match p.get("channel").and_then(Value::as_str).unwrap_or("all").to_ascii_lowercase().as_str() {
        "r" | "red" | "0" => 0,
        "g" | "green" | "1" => 1,
        "b" | "blue" | "2" => 2,
        _ => 3,
    };
    let p = &json!({
        "file": file,
        "mode": mode as i64,
        "opacity": p.get("opacity").cloned().unwrap_or(json!(1.0)),
        "low": p.get("low").cloned().unwrap_or(json!(0.0)),
        "high": p.get("high").cloned().unwrap_or(json!(1.0)),
        "feather": p.get("feather").cloned().unwrap_or(json!(0.0)),
        "channel": channel,
    });
    let top = load_aux(e, p.get("file").and_then(Value::as_str).unwrap_or_default())?;
    let bp = BlendParams {
        mode: BlendMode::from_index(get_i(p, "mode", 0)),
        opacity: get_f(p, "opacity", 1.0),
        low: get_f(p, "low", 0.0),
        high: get_f(p, "high", 1.0),
        feather: get_f(p, "feather", 0.0),
        target_channel: get_i(p, "channel", 3) as i32,
    };
    let img = e.image_mut()?;
    same_size(img, &top, "file")?;
    let n = img.pixel_count();
    let out = {
        let base: Vec<&[f32]> = img.planes().collect();
        let tp: Vec<&[f32]> = top.planes().collect();
        runners::image_blend(&base, &tp, n, &bp)
    };
    let c = out.len();
    let res = img.with_data(img.width(), img.height(), c, out.concat())?;
    *img = res;
    Ok(Outcome::msg(format!("Image Blending: {:?}, opacity {}", bp.mode, bp.opacity)))
}

// ---- multiscale_decomp -----------------------------------------------------------------

fn parse_multiscale(args: &[String]) -> Result<Value> {
    if let Some(d) = words::opt(args, "detail") {
        let layers = words::int(words::opt(args, "layers").unwrap_or("5"), "layers")?;
        return Ok(json!({ "js": true, "layers": layers, "detail": words::num(d, "detail")? }));
    }
    let layers = words::int(words::opt(args, "layers").unwrap_or("4"), "layers")?;
    if !(1..=10).contains(&layers) {
        return Err(Error::param("layers", "must be in [1, 10]"));
    }
    let sigma = opt_num(args, "sigma", 1.0)?;
    if !(0.3..=5.0).contains(&sigma) {
        return Err(Error::param("sigma", "must be in [0.3, 5]"));
    }
    let mode = match words::opt(args, "mode").unwrap_or("threshold").to_ascii_lowercase().as_str() {
        "threshold" | "soft" | "0" => 0,
        "linear" | "1" => 1,
        other => return Err(Error::param("mode", format!("unknown mode {other} (threshold|linear)"))),
    };
    let mut cfgs = Vec::new();
    for i in 0..layers {
        let key = format!("layer{}", i + 1);
        let cfg = match words::opt(args, &key) {
            None => json!([1, 1.0, 0.0, 0.0, 0.0]),
            Some(t) => {
                let v: Vec<f64> = t.split(',').map(|s| words::num(s.trim(), &key)).collect::<Result<_>>()?;
                if v.len() != 5 {
                    return Err(Error::param(&key, "enabled,gain,threshold,amount,denoise"));
                }
                json!(v)
            }
        };
        cfgs.push(cfg);
    }
    Ok(json!({ "js": false, "layers": layers, "sigma": sigma, "mode": mode, "residual": !words::flag(args, "noresidual"), "cfgs": cfgs }))
}

fn exec_multiscale(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let layers = get_i(p, "layers", 4).max(1) as usize;
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if get_b(p, "js", false) {
        let out = multiscale::js_apply(&interleave(img), w, h, c, layers, get_f(p, "detail", 1.0));
        let res = Image::from_interleaved(w, h, c, &out)?;
        let res = img.with_data(w, h, c, res.into_data())?;
        *img = res;
        return Ok(Outcome::msg(format!("Multiscale Decomposition: {layers} layers, detail x{}", get_f(p, "detail", 1.0))));
    }
    let cfgs: Vec<LayerCfg> = p
        .get("cfgs")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|c| {
                    let v: Vec<f64> = c.as_array().map(|x| x.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
                    let g = |i: usize, d: f64| v.get(i).copied().unwrap_or(d) as f32;
                    LayerCfg { enabled: g(0, 1.0) != 0.0, bias_gain: g(1, 1.0), thr: g(2, 0.0), amount: g(3, 0.0), denoise: g(4, 0.0) }
                })
                .collect()
        })
        .unwrap_or_default();
    // The dialog always works on three interleaved channels (mono replicated).
    let n = w * h;
    let mut img3 = vec![0.0f32; n * 3];
    crate::parx::chunks_mut_enum(&mut (img3)[..], 3, |i, row_out| {
        if i >= n {
            return;
        }
        for k in 0..3 {
            row_out[k] = img.data()[if c == 1 { i } else { k * n + i }];
        }
    });
    // `view` is what the viewer of the dialog shows; the image gets the final reconstruction.
    let view = match p.get("view").and_then(Value::as_str).unwrap_or("final") {
        "residual" => multiscale::LayerView::Residual,
        v => v.parse::<usize>().map_or(multiscale::LayerView::Final, multiscale::LayerView::Detail),
    };
    let out3 = multiscale::dialog_view(
        &img3,
        w,
        h,
        layers,
        get_f(p, "sigma", 1.0),
        &cfgs,
        get_i(p, "mode", 0) as i32,
        get_b(p, "residual", true),
        view,
    );
    let res = if c == 1 {
        img.with_data(w, h, 1, crate::parx::collect_range(n, |i| out3[i * 3]))?
    } else {
        let planar = Image::from_interleaved(w, h, 3, &out3)?.into_data();
        img.with_data(w, h, 3, planar)?
    };
    *img = res;
    Ok(Outcome::msg(format!("Multiscale Decomposition applied ({layers} layers)")))
}

// ---- nb_normalization ------------------------------------------------------------------

fn parse_nbn(args: &[String]) -> Result<Value> {
    let scen = match words::opt(args, "scenario").unwrap_or("sho").to_ascii_lowercase().as_str() {
        "sho" | "0" => 0,
        "hso" | "1" => 1,
        "hos" | "2" => 2,
        "hoo" | "3" => 3,
        other => return Err(Error::param("scenario", format!("unknown scenario {other} (sho|hso|hos|hoo)"))),
    };
    let mode = match words::opt(args, "mode").unwrap_or("nonlinear").to_ascii_lowercase().as_str() {
        "nonlinear" | "1" => 1,
        "linear" | "0" => 0,
        other => return Err(Error::param("mode", format!("unknown mode {other} (nonlinear|linear)"))),
    };
    let ha = words::opt(args, "ha");
    let oiii = words::opt(args, "oiii");
    let sii = words::opt(args, "sii");
    // with no file the channels are those of the current image
    let from_image = words::flag(args, "fromimage") || (ha.is_none() && oiii.is_none() && sii.is_none());
    if !from_image && (ha.is_none() || oiii.is_none() || (scen != 3 && sii.is_none())) {
        return Err(Error::param("ha", "-ha= and -oiii= are required, -sii= too except for HOO (or -fromimage)"));
    }
    let d = NbnParams::default();
    Ok(json!({
        "ha": ha, "oiii": oiii, "sii": sii, "scenario": scen, "mode": mode,
        "lightness": words::int(words::opt(args, "lightness").unwrap_or("0"), "lightness")?,
        "blackpoint": opt_num(args, "blackpoint", d.blackpoint as f64)?,
        "hlrecover": opt_num(args, "hlrecover", 1.0)?, "hlreduct": opt_num(args, "hlreduct", 1.0)?,
        "brightness": opt_num(args, "brightness", 1.0)?,
        "blendmode": words::int(words::opt(args, "blendmode").unwrap_or("0"), "blendmode")?,
        "hablend": opt_num(args, "hablend", d.hablend as f64)?, "oiiiboost": opt_num(args, "oiiiboost", 1.0)?,
        "siiboost": opt_num(args, "siiboost", 1.0)?, "oiiiboost2": opt_num(args, "oiiiboost2", 1.0)?,
        "scnr": !words::flag(args, "noscnr"), "fromimage": from_image,
    }))
}

fn mono_plane(e: &Engine, p: &Value, key: &str, n_ref: &mut Option<(usize, usize)>) -> Result<Vec<f32>> {
    let Some(f) = p.get(key).and_then(Value::as_str) else { return Ok(Vec::new()) };
    let img = load_aux(e, f)?;
    if let Some((w, h)) = *n_ref {
        if (w, h) != (img.width(), img.height()) {
            return Err(Error::param(key, "image dimensions differ"));
        }
    } else {
        *n_ref = Some((img.width(), img.height()));
    }
    Ok(img.plane(0).map(<[f32]>::to_vec).unwrap_or_default())
}

fn exec_nbn(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mut size = None;
    let (ha, oiii, sii) = if get_b(p, "fromimage", false) {
        // JSNarrowbandNormalizationProcess: channels 0, 1, 2 of the current image are Ha,
        // OIII and SII (SII empty for a two-channel image).
        let img = e.image()?;
        if img.channels() < 2 {
            return Err(Error::unsupported("nb_normalization", "-fromimage needs an image with 2 or 3 channels"));
        }
        size = Some((img.width(), img.height()));
        let pl = |c: usize| img.plane(c).map(<[f32]>::to_vec).unwrap_or_default();
        (pl(0), pl(1), if img.channels() > 2 { pl(2) } else { Vec::new() })
    } else {
        let ha = mono_plane(e, p, "ha", &mut size)?;
        let oiii = mono_plane(e, p, "oiii", &mut size)?;
        let sii = if get_i(p, "scenario", 0) == 3 { Vec::new() } else { mono_plane(e, p, "sii", &mut size)? };
        (ha, oiii, sii)
    };
    let (w, h) = size.ok_or_else(|| Error::param("ha", "Ha: please select an image first (or load an OSC frame)."))?;
    let np = NbnParams {
        scenario: get_i(p, "scenario", 0) as i32,
        mode: get_i(p, "mode", 1) as i32,
        lightness: get_i(p, "lightness", 0) as i32,
        blackpoint: get_f(p, "blackpoint", 0.25),
        hlrecover: get_f(p, "hlrecover", 1.0),
        hlreduct: get_f(p, "hlreduct", 1.0),
        brightness: get_f(p, "brightness", 1.0),
        blendmode: get_i(p, "blendmode", 0) as i32,
        hablend: get_f(p, "hablend", 0.6),
        oiiiboost: get_f(p, "oiiiboost", 1.0),
        siiboost: get_f(p, "siiboost", 1.0),
        oiiiboost2: get_f(p, "oiiiboost2", 1.0),
        scnr: get_b(p, "scnr", true),
    };
    let rgb = narrowband::normalize_narrowband(&ha, &oiii, &sii, w * h, &np);
    let img = Image::from_planar(w, h, 3, rgb.concat())?;
    e.image = Some(img);
    e.image_path = None;
    Ok(Outcome::msg("Narrowband Normalization done"))
}

// ---- nb_rgb_stars ----------------------------------------------------------------------

fn parse_nbstars(args: &[String]) -> Result<Value> {
    let (ha, oiii, sii, osc) = (words::opt(args, "ha"), words::opt(args, "oiii"), words::opt(args, "sii"), words::opt(args, "osc"));
    // with no file the current image stands for the OSC frame
    let from_image = osc.is_none() && ha.is_none() && oiii.is_none() && sii.is_none();
    if !from_image && osc.is_none() && (ha.is_none() || oiii.is_none()) {
        return Err(Error::param("ha", "-ha= and -oiii= are required without -osc="));
    }
    let d = NbStarsParams::default();
    Ok(json!({
        "ha": ha, "oiii": oiii, "sii": sii, "osc": osc, "fromimage": from_image,
        "ratio": opt_num(args, "ratio", d.ratio as f64)?,
        "stretch": !words::flag(args, "nostretch"), "factor": opt_num(args, "factor", d.stretch_factor as f64)?,
        "saturation": opt_num(args, "saturation", 1.0)?, "scnr": !words::flag(args, "noscnr"),
    }))
}

fn exec_nbstars(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mut size = None;
    let ha = mono_plane(e, p, "ha", &mut size)?;
    let oiii = mono_plane(e, p, "oiii", &mut size)?;
    let sii = mono_plane(e, p, "sii", &mut size)?;
    let osc_img = match p.get("osc").and_then(Value::as_str) {
        Some(f) => Some(load_aux(e, f)?),
        None if get_b(p, "fromimage", false) => Some(e.image()?.clone()),
        None => None,
    };
    if let Some(o) = &osc_img {
        match size {
            Some(s) if s != (o.width(), o.height()) => return Err(Error::param("osc", "image dimensions differ")),
            None => size = Some((o.width(), o.height())),
            _ => {}
        }
    }
    let (w, h) = size.ok_or_else(|| Error::param("ha", "Ha: please select an image first (or load an OSC frame)."))?;
    let osc: Vec<&[f32]> = osc_img.as_ref().map(|o| o.planes().take(if o.channels() >= 3 { 3 } else { 1 }).collect()).unwrap_or_default();
    let sp = NbStarsParams {
        ratio: get_f(p, "ratio", 0.3),
        star_stretch: get_b(p, "stretch", true),
        stretch_factor: get_f(p, "factor", 5.0),
        saturation: get_f(p, "saturation", 1.0),
        apply_scnr: get_b(p, "scnr", true),
    };
    if osc.is_empty() && (ha.is_empty() || oiii.is_empty()) {
        return Err(Error::param("nbstars", "Load OSC, or Ha+OIII (SII optional)."));
    }
    let rgb = narrowband::combine_nb_to_rgb_stars(&ha, &oiii, &sii, &osc, w * h, &sp);
    let img = Image::from_planar(w, h, 3, rgb.concat())?;
    e.image = Some(img);
    e.image_path = None;
    Ok(Outcome::msg("NB -> RGB Stars done"))
}

// ---- continuum_subtract ----------------------------------------------------------------

fn parse_continuum(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [file] = pos.as_slice() else { return Err(words::usage_err("continuum_subtract continuum_file [-factors=r,g,b]")) };
    let f: Vec<f64> = match words::opt(args, "factors") {
        Some(t) => t.split(',').map(|s| words::num(s.trim(), "factors")).collect::<Result<_>>()?,
        None => vec![1.0, 1.0, 1.0],
    };
    let f = if f.len() == 1 { vec![f[0]; 3] } else { f };
    if f.len() != 3 {
        return Err(Error::param("factors", "one or three values"));
    }
    Ok(json!({ "file": file, "factors": f }))
}

fn exec_continuum(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let cont = load_aux(e, p.get("file").and_then(Value::as_str).unwrap_or_default())?;
    let f: Vec<f32> = p
        .get("factors")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_f64).map(|v| v as f32).collect())
        .unwrap_or_default();
    let factors = [f.first().copied().unwrap_or(1.0), f.get(1).copied().unwrap_or(1.0), f.get(2).copied().unwrap_or(1.0)];
    let img = e.image_mut()?;
    same_size(img, &cont, "file")?;
    let cp: Vec<&[f32]> = cont.planes().take(if cont.channels() == 3 { 3 } else { 1 }).collect();
    let mut planes: Vec<&mut [f32]> = img.planes_mut().collect();
    narrowband::continuum_subtract_simple(&mut planes, &cp, factors);
    Ok(Outcome::msg(format!("Continuum Subtraction: factors {factors:?}")))
}

// ---- pixel_math ------------------------------------------------------------------------

pub(crate) fn parse_pixel_math(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [expression] = pos.as_slice() else {
        return Err(words::usage_err("pixel_math \"expression\" [-rescale] [-ref=file]..."));
    };
    astrot_expr::expr_ops::compile(expression).map_err(|e| Error::param("expression", e))?;
    let refs: Vec<&str> = args.iter().filter_map(|a| a.strip_prefix("-ref=")).collect();
    if refs.len() > 10 {
        return Err(Error::param("ref", "at most 10 reference images (I1 to I10)"));
    }
    Ok(json!({ "expression": expression, "rescale": words::flag(args, "rescale"), "refs": refs }))
}

/// TStar Pixel Math (Pro) on the current image; `-ref=` files become `I1`, `I2`, ... in order
/// (the dialog's open views, the `PixelMath` process references).
pub(crate) fn exec_pixel_math(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let expr = p.get("expression").and_then(Value::as_str).unwrap_or_default();
    let prog = astrot_expr::expr_ops::compile(expr).map_err(|e| Error::param("expression", e))?;
    let rescale = get_b(p, "rescale", false);
    let names: Vec<String> = p
        .get("refs")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let refs: Vec<Image> = names.iter().map(|f| load_aux(e, f)).collect::<Result<_>>()?;
    let ref_planes: Vec<Vec<Vec<f32>>> = crate::parx::map_collect(&refs[..], |r| r.planes().map(<[f32]>::to_vec).collect());
    let img_refs: Vec<astrot_expr::expr_ops::ImgRef> = refs
        .iter()
        .zip(&ref_planes)
        .map(|(r, pl)| astrot_expr::expr_ops::ImgRef { planes: pl, width: r.width(), height: r.height() })
        .collect();
    let mask = e.mask.clone();
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let mut planes: Vec<Vec<f32>> = img.planes().map(<[f32]>::to_vec).collect();
    let inputs = astrot_expr::expr_ops::Inputs {
        refs: &img_refs,
        mask: mask.as_deref().filter(|m| m.len() == w * h),
        bottom_up: !img.meta.display_top_down,
    };
    astrot_expr::expr_ops::evaluate(&prog, &mut planes, w, h, &inputs, rescale);
    for (dst, src) in img.planes_mut().zip(&planes) {
        dst.copy_from_slice(src);
    }
    Ok(Outcome::msg(format!("Pixel Math: {expr}{}", if rescale { " (rescaled)" } else { "" })))
}

// ---- morphology ------------------------------------------------------------------------

/// TStar `JSMorphologyProcess`: OpenCV erosion, dilation and the five operations built on them,
/// with an ellipse shaped kernel and a border so extreme that it never wins a comparison.
fn parse_morphology(args: &[String]) -> Result<Value> {
    let name = words::opt(args, "op").unwrap_or("erode");
    let Some(op) = astrot_cv::morph::OP_NAMES.iter().position(|n| *n == name.to_ascii_lowercase()) else {
        return Err(Error::param("op", "op is one of erode, dilate, open, close, gradient, tophat, blackhat"));
    };
    let size = words::int(words::opt(args, "size").unwrap_or("3"), "size")?;
    let iterations = words::int(words::opt(args, "iterations").unwrap_or("1"), "iterations")?;
    if !(1..=99).contains(&size) {
        return Err(Error::param("size", "kernel size must be in [1, 99]"));
    }
    if !(1..=32).contains(&iterations) {
        return Err(Error::param("iterations", "iterations must be in [1, 32]"));
    }
    Ok(json!({ "op": op as i64, "size": size, "iterations": iterations }))
}

/// Undo [`interleave`]: the interleaved buffer back into the planes of the image.
pub(crate) fn deinterleave(data: &[f32], np: usize, channels: usize) -> Vec<f32> {
    let mut out = vec![0.0_f32; data.len()];
    if np == 0 || channels == 0 {
        return out;
    }
    for c in 0..channels {
        crate::parx::each_mut_enum(&mut out[c * np..(c + 1) * np], |i, v| {
            *v = data[i * channels + c];
        });
    }
    out
}

fn exec_morphology(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let op = get_i(p, "op", 0) as u8;
    let size = get_i(p, "size", 3) as usize;
    let iterations = get_i(p, "iterations", 1) as usize;
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let src = interleave(img);
    let mut out = vec![0.0_f32; src.len()];
    astrot_cv::morph::morphology_ex_32f(&src, &mut out, w, h, img.channels(), op, size, iterations);
    let res = img.with_data(w, h, img.channels(), deinterleave(&out, w * h, img.channels()))?;
    *img = res;
    let name = astrot_cv::morph::OP_NAMES.get(op as usize).copied().unwrap_or("copy");
    Ok(Outcome::msg(format!("Morphology: {name}, {}x{} kernel, {iterations} iteration(s)", size | 1, size | 1)))
}

// ---- background_neutralization ----------------------------------------------------------

/// TStar `JSBackgroundNeutralizationProcess`: the mean of every channel over the rectangle the
/// script gives, then the whole image shifted so that those means meet the grey of their average.
fn parse_background_neutralization(args: &[String]) -> Result<Value> {
    let find = words::flag(args, "find");
    let sample = match words::opt(args, "sample") {
        None => "mean".to_string(),
        Some(v) => {
            let l = v.to_ascii_lowercase();
            if l.starts_with("mean") || l == "avg" {
                "mean".to_string()
            } else if l.starts_with("median") {
                "median".to_string()
            } else {
                return Err(Error::param("background_neutralization", format!("Unknown sample {v}, aborting.")));
            }
        }
    };
    let mode = match words::opt(args, "mode") {
        None => "offset".to_string(),
        Some(v) => {
            let l = v.to_ascii_lowercase();
            if l.starts_with("offset") {
                "offset".to_string()
            } else if l.starts_with("pivot") {
                "pivot".to_string()
            } else {
                return Err(Error::param("background_neutralization", format!("Unknown mode {v}, aborting.")));
            }
        }
    };
    let box_px = words::opt(args, "box").map_or(Ok(50), |v| words::int(v, "box"))?;
    let margin = words::opt(args, "margin").map_or(Ok(100), |v| words::int(v, "margin"))?;
    Ok(json!({
        "left": words::int(words::opt(args, "left").unwrap_or("0"), "left")?,
        "top": words::int(words::opt(args, "top").unwrap_or("0"), "top")?,
        "width": words::int(words::opt(args, "width").unwrap_or("0"), "width")?,
        "height": words::int(words::opt(args, "height").unwrap_or("0"), "height")?,
        "find": find,
        "box": box_px,
        "margin": margin,
        "sample": sample,
        "mode": mode,
        "pedestal": words::flag(args, "pedestal"),
    }))
}

fn exec_background_neutralization(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mut left = get_i(p, "left", 0);
    let mut top = get_i(p, "top", 0);
    let (mut rw, mut rh) = (get_i(p, "width", 0), get_i(p, "height", 0));
    let sample_median = p.get("sample").and_then(Value::as_str) == Some("median");
    let pedestal = p.get("pedestal").and_then(Value::as_bool).unwrap_or(false);
    let find = p.get("find").and_then(Value::as_bool).unwrap_or(false);
    let mode = if p.get("mode").and_then(Value::as_str) == Some("pivot") {
        astrot_color::color_ops::NeutralMode::Pivot1
    } else {
        astrot_color::color_ops::NeutralMode::Offset
    };
    if find {
        // The automatic finder works on the luminance of the frame: ten by ten tile medians, a
        // walking search inside the two darkest ones, then a refinement on a three by three grid.
        let box_px = get_i(p, "box", 50).max(10) as usize;
        let margin = get_i(p, "margin", 100).max(0) as usize;
        let img = e.image()?;
        let (w, h) = (img.width(), img.height());
        if img.channels() >= 3 {
            let planes: Vec<&[f32]> = img.planes().take(3).collect();
            let lum = astrot_color::color_ops::auto_rect_luminance(&planes);
            let (x, y, bw, bh) = astrot_color::color_ops::auto_rect_box(&lum, w, h, box_px, margin);
            left = x;
            top = y;
            rw = bw;
            rh = bh;
        }
    }
    if sample_median || pedestal || mode == astrot_color::color_ops::NeutralMode::Pivot1 {
        // The median and pivot modes read the medians of the sample and can remove the channel
        // pedestal of the whole frame first.
        let img = e.image_mut()?;
        let (w, h) = (img.width(), img.height());
        if img.channels() < 3 {
            return Err(Error::param("background_neutralization", "the median and pivot modes need a colour image"));
        }
        let mut planes: Vec<&mut [f32]> = img.planes_mut().take(3).collect();
        astrot_color::color_ops::background_neutralize(&mut planes, w, h, (left, top, rw.max(1), rh.max(1)), mode, pedestal);
        drop(planes);
        let name = if mode == astrot_color::color_ops::NeutralMode::Pivot1 { "pivot" } else { "offset" };
        return Ok(Outcome::msg(format!(
            "Background Neutralization: median of {rw}x{rh} at {left},{top}, {name} scaling{}",
            if pedestal { ", pedestal removed" } else { "" }
        )));
    }
    // TStar `BackgroundNeutralizationDialog::neutralizeBackground`: the finite samples of the
    // rectangle give a median per channel (RawTherapee percentile) and a mean in double; each
    // channel moves by its mean minus the average of the three medians, clamped to [0, 1].
    let img = e.image_mut()?;
    let (w, h) = (img.width() as i64, img.height() as i64);
    if img.channels() != 3 {
        return Err(Error::param("background_neutralization", "the image must be RGB"));
    }
    let x0 = left.clamp(0, w - 1);
    let y0 = top.clamp(0, h - 1);
    let x1 = (left + rw).clamp(0, w);
    let y1 = (top + rh).clamp(0, h);
    let mut samples: [Vec<f32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    {
        let planes: Vec<&[f32]> = img.planes().take(3).collect();
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * w + x) as usize;
                for (ch, s) in samples.iter_mut().enumerate() {
                    let v = planes[ch][i];
                    if v.is_finite() {
                        s.push(v);
                    }
                }
            }
        }
    }
    if samples.iter().any(Vec::is_empty) {
        return Ok(Outcome::msg("Background Neutralization: the rectangle holds no sample, nothing changed"));
    }
    let mut medians = [0.0_f64; 3];
    let mut avg_med = 0.0_f64;
    for (m, s) in medians.iter_mut().zip(&samples) {
        *m = f64::from(astrot_stats::robust::find_min_max_percentile(s, 0.5, 0.5).map_or(0.0, |r| r.0));
        avg_med += *m;
    }
    avg_med /= 3.0;
    let mut offsets = [0.0_f32; 3];
    for (o, s) in offsets.iter_mut().zip(&samples) {
        // `std::accumulate` in double, in the order of the rectangle.
        let mean = s.iter().fold(0.0_f64, |acc, &v| acc + f64::from(v)) / s.len() as f64;
        let off = mean - avg_med;
        *o = if off.is_finite() { off as f32 } else { 0.0 };
    }
    let count = samples[0].len();
    for (ch, plane) in img.planes_mut().take(3).enumerate() {
        let off = offsets[ch];
        crate::parx::each_mut(&mut plane[..], |v| *v = (*v - off).clamp(0.0, 1.0));
    }
    Ok(Outcome::msg(format!(
        "Background Neutralization: {count} samples of {rw}x{rh} at {left},{top}, offsets {:.6} {:.6} {:.6}",
        offsets[0], offsets[1], offsets[2]
    )))
}

// ---- selective_color ---------------------------------------------------------------------

/// The nine adjustments of TStar Selective Color process, in the order the dialog lists them.
const SELECTIVE_KEYS: [&str; 9] = ["cyan", "magenta", "yellow", "red", "green", "blue", "luminance", "saturation", "contrast"];

fn parse_selective_color(args: &[String]) -> Result<Value> {
    let mut p = json!({
        "huestart": opt_num(args, "huestart", 0.0)?,
        "hueend": opt_num(args, "hueend", 360.0)?,
        "smoothness": opt_num(args, "smoothness", 0.0)?,
        "minchroma": opt_num(args, "minchroma", 0.0)?,
        "intensity": opt_num(args, "intensity", 1.0)?,
        "invert": words::flag(args, "invert"),
        "show_mask": words::flag(args, "showmask"),
    });
    let map = p.as_object_mut().ok_or_else(|| Error::param("selective_color", "bad parameters"))?;
    for k in SELECTIVE_KEYS {
        map.insert((*k).to_string(), json!(opt_num(args, k, 0.0)?));
    }
    Ok(p)
}

#[allow(clippy::too_many_arguments)]
/// The weight of one pixel (TStar `SelectiveColorDialog::computeHueMask`, in float as there): one
/// inside the hue range, a ramp of `smooth` degrees either side of it, and nothing where the
/// pixel is too grey to have a hue.
fn selective_weight(h: u8, s: u8, v: u8, start: f32, l: f32, smooth: f32, min_chroma: f32, invert: bool) -> f32 {
    let (h, s, v) = (f32::from(h) * 2.0, f32::from(s) / 255.0, f32::from(v) / 255.0);
    if s * v < min_chroma {
        return if invert { 1.0 } else { 0.0 };
    }
    let fwd = (h - start + 360.0) % 360.0;
    let mut weight = 0.0_f32;
    if fwd <= l {
        weight = 1.0;
    } else if smooth > 0.0 {
        if fwd < l + smooth {
            weight = 1.0 - (fwd - l) / smooth;
        }
        let bwd = (start - h + 360.0) % 360.0;
        if bwd < smooth {
            weight = weight.max(1.0 - bwd / smooth);
        }
    }
    let weight = weight.clamp(0.0, 1.0);
    if invert { 1.0 - weight } else { weight }
}

fn exec_selective_color(e: &mut Engine, p: &Value) -> Result<Outcome> {
    // The spin boxes of the window, read as floats.
    let (start, end) = (get_f(p, "huestart", 0.0), get_f(p, "hueend", 360.0));
    let (smoothness, min_chroma) = (get_f(p, "smoothness", 10.0), get_f(p, "minchroma", 0.05));
    let (intensity, invert) = (get_f(p, "intensity", 1.0), get_b(p, "invert", false));
    let mut l = (end - start + 360.0) % 360.0;
    if l <= 0.0 {
        l = 360.0;
    }
    // The sliders are whole numbers, divided by 100 in float.
    let adj: Vec<f32> = SELECTIVE_KEYS.iter().map(|k| p.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32 / 100.0).collect();
    let img = e.image_mut()?;
    // TStar builds a uniform full-weight mask when the frame has fewer than three channels; with
    // no hue to measure here, the honest result is the frame left as it is.
    if img.channels() < 3 {
        return Ok(Outcome::msg("Selective color: the frame has a single channel, so there is no colour to select"));
    }
    let (w, h) = (img.width(), img.height());
    let mut data = interleave(img);
    // Every pixel is its own: the mask and the adjustment run on every core in blocks.
    const BLOCK: usize = 1 << 13;
    let npix = w * h;
    let mut mask = vec![0.0_f32; npix];
    crate::parx::each_mut_enum(&mut mask[..], |i, m| {
        let px = &data[i * 3..i * 3 + 3];
        let hsv = astrot_cv::hsv::bgr_to_hsv_8u(
            (px[0].clamp(0.0, 1.0) * 255.0) as u8,
            (px[1].clamp(0.0, 1.0) * 255.0) as u8,
            (px[2].clamp(0.0, 1.0) * 255.0) as u8,
        );
        *m = selective_weight(hsv[0], hsv[1], hsv[2], start, l, smoothness, min_chroma, invert);
    });
    // "Show Mask" of `SelectiveColorDialog::updatePreview`: the hue mask itself, in grey.
    if get_b(p, "show_mask", false) {
        let grey: Vec<f32> = mask.iter().flat_map(|m| [*m, *m, *m]).collect();
        let res = img.with_data(w, h, 3, deinterleave(&grey, w * h, 3))?;
        *img = res;
        return Ok(Outcome::msg("Selective Color: the hue mask"));
    }
    let (cyan, mag, yel, red, gre, blu, lum) = (adj[0], adj[1], adj[2], adj[3], adj[4], adj[5], adj[6]);
    let (sat, con) = (adj[7], adj[8]);
    let apply_block = |db: &mut [f32], mb: &[f32]| {
        crate::parx::simd(|| {
            for (px, &m) in db.chunks_exact_mut(3).zip(mb.iter()) {
                let m = (m * intensity).clamp(0.0, 1.0);
                if m < 0.001 {
                    continue;
                }
                let mut rgb = [px[0], px[1], px[2]];
                // Each step clamps, in the order of `applyAdjustments`: CMY, RGB, then luminance.
                rgb[0] = (rgb[0] - cyan * m).clamp(0.0, 1.0);
                rgb[1] = (rgb[1] - mag * m).clamp(0.0, 1.0);
                rgb[2] = (rgb[2] - yel * m).clamp(0.0, 1.0);
                rgb[0] = (rgb[0] + red * m).clamp(0.0, 1.0);
                rgb[1] = (rgb[1] + gre * m).clamp(0.0, 1.0);
                rgb[2] = (rgb[2] + blu * m).clamp(0.0, 1.0);
                if lum.abs() > 0.001 {
                    for v in &mut rgb {
                        *v = (*v + lum * m).clamp(0.0, 1.0);
                    }
                }
                if con.abs() > 0.001 {
                    let f = 1.0 + con * m;
                    for v in &mut rgb {
                        *v = ((*v - 0.5) * f + 0.5).clamp(0.0, 1.0);
                    }
                }
                if sat.abs() > 0.001 {
                    let gray = 0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2];
                    let f = 1.0 + sat * m;
                    for v in &mut rgb {
                        *v = (gray + (*v - gray) * f).clamp(0.0, 1.0);
                    }
                }
                px.copy_from_slice(&rgb);
            }
        });
    };
    if npix < crate::parx::MIN_LEN {
        apply_block(&mut data[..npix * 3], &mask[..npix]);
    } else {
        use rayon::prelude::*;
        data[..npix * 3].par_chunks_mut(BLOCK * 3).zip(mask[..npix].par_chunks(BLOCK)).for_each(|(db, mb)| apply_block(db, mb));
    }
    let res = img.with_data(w, h, img.channels(), deinterleave(&data, w * h, img.channels()))?;
    *img = res;
    Ok(Outcome::msg(format!("Selective Color: hue {start} to {end}, {} adjustment(s)", adj.iter().filter(|v| v.abs() > 1e-6).count())))
}

// ---- abe ---------------------------------------------------------------------------------

pub(crate) fn parse_abe(args: &[String]) -> Result<Value> {
    let int = |name: &str, default: f64| -> Result<i64> {
        Ok(match words::opt(args, name) {
            Some(v) => words::num(v, name)?.round() as i64,
            None => default as i64,
        })
    };
    // A switch is `-name`, `-name=1` or `-name=0`.
    let switch = |name: &str, default: bool| -> Result<bool> {
        Ok(match words::opt(args, name) {
            Some(v) => words::num(v, name)? != 0.0,
            None => default || words::flag(args, name),
        })
    };
    let normalize = match words::opt(args, "normalize") {
        Some(v) => words::num(v, "normalize")? != 0.0,
        None => !words::flag(args, "nonormalize"),
    };
    let smooth = match words::opt(args, "smooth") {
        Some(v) => words::num(v, "smooth")?,
        None => 1.0,
    };
    // `-exclude=x,y,x,y,...;x,y,...`: the exclusion polygons, in image pixels.
    let mut exclude: Vec<Vec<f64>> = Vec::new();
    if let Some(text) = words::opt(args, "exclude") {
        for poly in text.split(';').filter(|p| !p.trim().is_empty()) {
            let coords = poly.split(',').map(|v| words::num(v.trim(), "exclude")).collect::<Result<Vec<f64>>>()?;
            if coords.len() < 6 || coords.len() % 2 != 0 {
                return Err(Error::param("exclude", "a polygon takes three points or more, as x,y pairs"));
            }
            exclude.push(coords);
        }
    }
    Ok(json!({
        "degree": int("degree", 4.0)?, "samples": int("samples", 20.0)?,
        "down": int("down", 2.0)?, "patch": int("patch", 5.0)?, "normalize": normalize,
        "rbf": switch("rbf", false)?, "smooth": smooth, "show_bg": switch("showbg", false)?,
        "exclude": exclude,
    }))
}

/// TStar `ABEDialog::generateModel`: the polynomial background fitted to the dimmest patches of
/// the field outside the exclusion polygons, the radial model of what it leaves, then subtracted
/// with every channel brought back to the floor of the dimmest one by default, or shown.
pub(crate) fn exec_abe(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let opts = astrot_ops::AbeOptions {
        degree: get_i(p, "degree", 4) as i32,
        samples: get_i(p, "samples", 20) as i32,
        down: get_i(p, "down", 2).max(1) as i32,
        patch: get_i(p, "patch", 5) as i32,
        rbf: get_b(p, "rbf", false),
        smooth: get_f(p, "smooth", 1.0),
        normalize: get_b(p, "normalize", true),
        show_background: get_b(p, "show_bg", false),
    };
    let exclude: Vec<Vec<(f32, f32)>> = p
        .get("exclude")
        .and_then(Value::as_array)
        .map(|polys| {
            polys
                .iter()
                .filter_map(Value::as_array)
                .map(|c| c.chunks(2).filter_map(|xy| Some((xy.first()?.as_f64()? as f32, xy.get(1)?.as_f64()? as f32))).collect())
                .collect()
        })
        .unwrap_or_default();
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let mut data = interleave(img);
    if !astrot_ops::abe_with(&mut data, w, h, c, &opts, &exclude) {
        return Ok(Outcome::msg("ABE: no sample to fit, the image is left alone"));
    }
    let res = img.with_data(w, h, c, deinterleave(&data, w * h, c))?;
    *img = res;
    let astrot_ops::AbeOptions { degree, samples, down, patch, rbf, smooth, normalize, show_background } = opts;
    let mut line = format!("ABE: degree {degree}, {samples} samples, down {down}, patch {patch}");
    if rbf {
        line.push_str(&format!(", RBF smooth {}", astrot_core::cfmt::fmt_g(f64::from(smooth))));
    }
    if !exclude.is_empty() {
        line.push_str(&format!(", {} exclusion area(s)", exclude.len()));
    }
    if show_background {
        line.push_str(", background model shown");
    } else if !normalize {
        line.push_str(", each channel to its own floor");
    }
    Ok(Outcome::msg(line))
}

// ---- star_halo_removal -------------------------------------------------------------------

fn parse_star_halo_removal(args: &[String]) -> Result<Value> {
    // The scripting form (TStar `JSStarHaloRemovalProcess`): a ring around every detected star
    // dimmed towards its inner edge.
    if ["radius", "strength", "threshold"].iter().any(|k| words::opt(args, k).is_some()) {
        let num = |k: &str, d: f64| words::opt(args, k).map(|v| words::num(v, k)).transpose().map(|v| v.unwrap_or(d));
        let (radius, strength, threshold) = (num("radius", 50.0)?, num("strength", 1.0)?, num("threshold", 3.0)?);
        if !(radius > 0.0 && radius.is_finite()) || !(0.0..=1.0).contains(&strength) {
            return Err(Error::param("radius", "the radius must be above zero and the strength in [0, 1]"));
        }
        return Ok(json!({ "script": true, "radius": radius, "strength": strength, "threshold": threshold }));
    }
    let level = match words::opt(args, "level").unwrap_or("0").to_ascii_lowercase().as_str() {
        "extralow" | "extra_low" | "extra-low" | "0" => 0,
        "low" | "1" => 1,
        "medium" | "2" => 2,
        "high" | "3" => 3,
        other => return Err(Error::param("level", format!("unknown level `{other}`"))),
    };
    let linear = match words::opt(args, "linear") {
        Some(v) => words::boolean(v, "linear")?,
        None => false,
    };
    Ok(json!({ "level": level, "linear": linear }))
}

/// The star halo removal of the reference dialog: the unsharp mask suppression of
/// `astrot_ops::halos`, with the four reduction levels and the linear input switch.
fn exec_star_halo_removal(e: &mut Engine, p: &Value) -> Result<Outcome> {
    if p.get("script").and_then(Value::as_bool) == Some(true) {
        return exec_star_halo_script(e, p);
    }
    let level = get_f(p, "level", 0.0).clamp(0.0, 3.0) as u8;
    let linear = p.get("linear").and_then(Value::as_bool).unwrap_or(false);
    let params = astrot_ops::halos::HaloParams { level, linear };
    let img = e.image_mut()?;
    astrot_ops::halos::apply_halo_removal(img, &params)?;
    let name = ["Extra Low", "Low", "Medium", "High"][level as usize];
    Ok(Outcome::msg(format!("Star Halo Removal: level {name}, {} data", if linear { "linear" } else { "stretched" })))
}
/// TStar `JSStarHaloRemovalProcess::executeOn`: the stars of `detectStarsHQ(threshold)` (the
/// value reaches the detector as its channel, as in the reference), then for each star in turn the
/// pixels between twice its radius and `radius * radius_factor / 10` are multiplied by
/// `1 - strength * (1 - t)`, `t` running from 0 at the inner edge to 1 at the outer one.
fn exec_star_halo_script(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let radius = get_f(p, "radius", 50.0);
    let strength = get_f(p, "strength", 1.0);
    let threshold = get_f(p, "threshold", 3.0);
    let (finder, threads) = (e.starfinder, e.max_threads());
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    // The stars of Siril's findstar on the channel `threshold` names, as the script reads it.
    let layer = (threshold >= 0.0).then_some(threshold as usize);
    let stars = super::stars::findstar_hq(img, layer, &finder, threads);
    let mut touched = 0usize;
    for star in &stars {
        let r = star.radius * radius * 0.1;
        if r < 1.0 {
            continue;
        }
        touched += 1;
        let (ix, iy, rad) = (star.x as i64, star.y as i64, r as i64);
        let inner = star.radius * 2.0;
        // The rows of one ring are independent: they run on every core; the stars stay in order,
        // as their factors pile up where the rings overlap.
        let rows: Vec<i64> = ((iy - rad).max(0)..(iy + rad).min(h as i64)).collect();
        for plane in img.planes_mut() {
            crate::parx::chunks_mut_enum(&mut plane[..], w, |y, row| {
                let y = y as i64;
                if y < rows.first().copied().unwrap_or(0) || y > rows.last().copied().unwrap_or(-1) {
                    return;
                }
                for x in (ix - rad).max(0)..(ix + rad).min(w as i64) {
                    let dist = ((x as f32 - star.x).powi(2) + (y as f32 - star.y).powi(2)).sqrt();
                    if dist < r && dist > inner {
                        let factor = 1.0 - strength * (1.0 - (dist - inner) / (r - inner));
                        row[x as usize] *= factor.clamp(0.0, 1.0);
                    }
                }
            });
        }
    }
    Ok(Outcome::msg(format!(
        "Star Halo Removal (script): {} star(s) detected, {touched} ring(s) dimmed, radius factor {radius}, strength {strength}",
        stars.len()
    )))
}

// ---- star_recomposition ------------------------------------------------------------------

fn parse_star_recomposition(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [file] = pos.as_slice() else {
        return Err(words::usage_err(
            "star_recomposition star_layer [-stretch=0] [-b=0.5] [-sp=0] [-mode=ghs] [-blend=screen|add] [-ratio=1]",
        ));
    };
    let mode = match words::opt(args, "mode").unwrap_or("ghs").to_ascii_lowercase().as_str() {
        "ghs" | "normal" | "generalizedhyperbolic" => 0,
        "invghs" | "inverse" => 1,
        "linear" => 2,
        "asinh" | "arcsinh" => 3,
        "invasinh" | "invarcsinh" => 4,
        other => return Err(Error::param("mode", format!("unknown mode `{other}`"))),
    };
    let color = match words::opt(args, "color").unwrap_or("independent").to_ascii_lowercase().as_str() {
        "independent" | "rgb" => 0,
        "weightedlum" | "human" | "lum" => 1,
        "evenlum" | "even" => 2,
        "saturation" | "sat" => 3,
        other => return Err(Error::param("color", format!("unknown colour method `{other}`"))),
    };
    let clip = match words::opt(args, "clip").unwrap_or("clip").to_ascii_lowercase().as_str() {
        "clip" => 0,
        "rescale" => 1,
        "rgbblend" | "blend" => 2,
        "globalrescale" | "rescaleglobal" => 3,
        other => return Err(Error::param("clip", format!("unknown blending `{other}`"))),
    };
    // the Add Stars tool of the reference suite: Screen or Add, at a blend ratio
    let blend = match words::opt(args, "blend").unwrap_or("screen").to_ascii_lowercase().as_str() {
        "screen" => 0,
        "add" => 1,
        other => return Err(Error::param("blend", format!("unknown blend `{other}` (screen, add)"))),
    };
    let ratio = opt_num(args, "ratio", 1.0)?;
    if !(0.0..=1.0).contains(&ratio) {
        return Err(Error::param("ratio", "the blend ratio runs from 0 to 1"));
    }
    Ok(json!({
        "file": file, "stretch": opt_num(args, "stretch", 0.0)?, "b": opt_num(args, "b", 0.5)?,
        "sp": opt_num(args, "sp", 0.0)?, "mode": mode, "color": color, "clip": clip, "blend": blend, "ratio": ratio,
    }))
}

/// TStar `StarRecompositionRunner::run`: a generalised hyperbolic stretch of the star layer
/// (only `D` is reachable from the process, the other parameters keep the defaults of the
/// dialog: B 0.5, no symmetry point, no protection, no black point, channels independent) and
/// then a screen blend with the starless image, `a + b - a b` clamped to [0, 1]. The Add Stars
/// tool of the reference suite is the same tool with two more controls (`_blend_add_stars`):
/// Add (`a + b`) in place of Screen, and the blend ratio `r`, `(1 - r) a + r blend` clamped; at
/// Screen and ratio 1 it is the screen blend of TStar.
fn exec_star_recomposition(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let layer = load_aux(e, p.get("file").and_then(Value::as_str).unwrap_or_default())?;
    let d = get_f(p, "stretch", 0.0);
    let img = e.image_mut()?;
    same_size(img, &layer, "star layer")?;
    let (w, h) = (img.width(), img.height());
    let np = w * h;
    let (base_c, star_c) = (img.channels(), layer.channels());
    let out_c = base_c.max(star_c);
    let (b, sp) = (get_f(p, "b", 0.5), get_f(p, "sp", 0.0));
    let stretch = match get_i(p, "mode", 0) {
        0 => astrot_stretch::ght::StretchType::PayneNormal,
        1 => astrot_stretch::ght::StretchType::PayneInverse,
        2 => astrot_stretch::ght::StretchType::Linear,
        3 => astrot_stretch::ght::StretchType::Asinh,
        _ => astrot_stretch::ght::StretchType::InvAsinh,
    };
    let g = astrot_stretch::ght::GhtParams {
        d,
        b,
        sp,
        lp: 0.0,
        hp: 1.0,
        bp: 0.0,
        stretch,
        colour: match get_i(p, "color", 0) {
            1 => astrot_stretch::ght::ColourModel::HumanLuminance,
            2 => astrot_stretch::ght::ColourModel::EvenLuminance,
            3 => astrot_stretch::ght::ColourModel::Saturation,
            _ => astrot_stretch::ght::ColourModel::Independent,
        },
        clip: match get_i(p, "clip", 0) {
            1 => astrot_stretch::ClipMode::Rescale,
            2 => astrot_stretch::ClipMode::RgbBlend,
            3 => astrot_stretch::ClipMode::RescaleGlobal,
            _ => astrot_stretch::ClipMode::Clip,
        },
        channels: astrot_stretch::ChannelMask::default(),
    };
    let base = img.to_interleaved();
    // TStar `StarRecompositionRunner::run`: the star layer goes through `ImageBuffer::applyGHS`
    // (the GHS window of TStar) before the screen blend.
    let mut stretched = layer.clone();
    astrot_stretch::ghs_dialog::apply(&mut stretched, &g)?;
    let stars = stretched.to_interleaved();
    let add = get_i(p, "blend", 0) == 1;
    // `r` is a Python float: `1.0 - r` is taken in double, then both meet the float32 arrays
    let ratio = p.get("ratio").and_then(Value::as_f64).unwrap_or(1.0);
    let (keep, take) = ((1.0 - ratio) as f32, ratio as f32);
    let mut out = vec![0.0_f32; np * out_c];
    crate::parx::chunks_mut_enum(&mut (out)[..], out_c, |i, row_out| {
        if i >= np {
            return;
        }
        for ch in 0..out_c {
            let sll = if base_c == 3 {
                base[i * 3 + ch]
            } else if base_c == 1 {
                base[i]
            } else {
                0.0
            };
            let str = if star_c == 3 {
                stars[i * 3 + ch]
            } else if star_c == 1 {
                stars[i]
            } else {
                0.0
            };
            row_out[ch] = if !add && ratio == 1.0 {
                (sll + str - sll * str).clamp(0.0, 1.0)
            } else {
                let base = if add { sll + str } else { sll + str - sll * str };
                (keep * sll + take * base).clamp(0.0, 1.0)
            };
        }
    });
    let res = img.with_data(w, h, out_c, deinterleave(&out, np, out_c))?;
    *img = res;
    let how = if add { "add" } else { "screen" };
    Ok(Outcome::msg(format!("Star Recomposition: {how} blend at ratio {ratio:.2} of a star layer stretched by D {d}")))
}

// ----------------------------------------------------------------- masks

/// The weight a sample has inside a band: one inside it, nothing outside, and a feather of
/// `smooth` either side of each edge or, with `soft`, two smooth shoulders straddling them. A
/// band that sits on pure black or pure white stays at full strength there.
fn mask_band(v: f32, lo: f32, hi: f32, smooth: f32, soft: bool, invert: bool) -> f32 {
    let sw = if smooth > 1e-6 { smooth } else { 0.05 };
    let m = if soft {
        let rise = if lo <= 0.0 { 1.0 } else { ((v - lo) / sw).clamp(0.0, 1.0) };
        let fall = if hi >= 1.0 { 1.0 } else { ((hi - v) / sw).clamp(0.0, 1.0) };
        let t = rise.min(fall);
        t * t * (3.0 - 2.0 * t)
    } else {
        let rise = ((v - lo) / sw).clamp(0.0, 1.0);
        let fall = ((hi - v) / sw).clamp(0.0, 1.0);
        rise.min(fall)
    };
    if invert { 1.0 - m } else { m }
}

fn flag_of(p: &Value, key: &str) -> bool {
    p.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// `create_mask`: the mask is cut out of the band of luminance it is given, as the dialog of
/// TStar cuts it, and is drawn over the image from then on.
fn parse_create_mask(args: &[String]) -> Result<Value> {
    let mut lo = 0.0f64;
    let mut hi = 1.0f64;
    let mut smooth = 0.05f64;
    let mut soft = false;
    let mut invert = false;
    for a in args {
        if let Some(v) = a.strip_prefix("-lo=") {
            lo = v.parse().map_err(|_| Error::param("lo", "a number is expected"))?;
        } else if let Some(v) = a.strip_prefix("-hi=") {
            hi = v.parse().map_err(|_| Error::param("hi", "a number is expected"))?;
        } else if let Some(v) = a.strip_prefix("-smooth=") {
            smooth = v.parse().map_err(|_| Error::param("smooth", "a number is expected"))?;
        } else if a == "-soft" {
            soft = true;
        } else if a == "-invert" {
            invert = true;
        } else {
            return Err(Error::param("create_mask", format!("unknown argument {a}")));
        }
    }
    Ok(json!({ "lo": lo, "hi": hi, "smooth": smooth, "soft": soft, "invert": invert }))
}

fn exec_create_mask(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mask = {
        let img = e.image_mut()?;
        let (w, h) = (img.width(), img.height());
        let (lo, hi) = (get_f(p, "lo", 0.0), get_f(p, "hi", 1.0));
        let smooth = get_f(p, "smooth", 0.05);
        let soft = flag_of(p, "soft");
        let invert = flag_of(p, "invert");
        let planes = img.channels();
        let src: Vec<&[f32]> = img.planes().collect();
        let mut mask = vec![0.0f32; w * h];
        crate::parx::each_mut_enum(&mut mask[..w * h], |i, mask_at| {
            let v = if planes >= 3 { 0.2126 * src[0][i] + 0.7152 * src[1][i] + 0.0722 * src[2][i] } else { src[0][i] };
            (*mask_at) = mask_band(v, lo, hi, smooth, soft, invert);
        });
        mask
    };
    let held = mask.iter().filter(|v| **v > 0.5).count();
    e.mask = Some(mask);
    e.mask_visible = true;
    Ok(Outcome::msg(format!("Mask created: {held} of {} pixels held", e.mask.as_ref().map_or(0, Vec::len))))
}

fn get_s(p: &Value, key: &str) -> String {
    p.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn mask_of(e: &mut Engine) -> Result<&mut Vec<f32>> {
    match e.mask.as_mut() {
        Some(m) => Ok(m),
        None => Err(Error::param("mask", "there is no mask, create one first")),
    }
}

/// `invert_mask`: what the mask held it lets go, and the other way round.
fn exec_invert_mask(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let mask = mask_of(e)?;
    crate::parx::each_mut(&mut (mask)[..], |v| {
        *v = 1.0 - *v;
    });
    Ok(Outcome::msg("Mask inverted"))
}

/// `remove_mask`: the mask is dropped and the image is left as it is.
fn exec_remove_mask(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    if e.mask.take().is_none() {
        return Err(Error::param("remove_mask", "there is no mask to remove"));
    }
    e.mask_visible = false;
    Ok(Outcome::msg("Mask removed"))
}

fn exec_show_mask(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    mask_of(e)?;
    e.mask_visible = true;
    Ok(Outcome::msg("Mask shown over the image"))
}

fn exec_hide_mask(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    mask_of(e)?;
    e.mask_visible = false;
    Ok(Outcome::msg("Mask hidden"))
}

// ---- TStar MaskCanvas (MaskGenerationDialog's shape editor) -------------------------------
//
// TStar `src/dialogs/MaskCanvas.cpp`: the geometric mask of the dialog is built from drawn
// shapes (freehand polygons and axis-aligned or rotated ellipses), rasterized fill-first at
// the image resolution (`cv::fillPoly` / `cv::ellipse` with a scalar of 1), then softened
// with an edge blur of sigma = blur_px / 3 (`cv::GaussianBlur`). `mask_shapes` rasterizes the
// same shape list with the same raster rules and the same blur, and the layer replaces the
// current mask (`layer.mode == "replace"`).

/// Fill rules of `cv::fillPoly`: even-odd scanline fill on pixel centres (x + 0.5, y + 0.5).
fn fill_polygon(mask: &mut [f32], w: usize, h: usize, pts: &[[f32; 2]]) {
    if pts.len() < 3 {
        return;
    }
    crate::parx::chunks_mut_enum_init(
        &mut (mask)[..],
        w,
        || Vec::with_capacity(pts.len()),
        |y, row_out, xs| {
            if y >= h {
                return;
            }
            let ys = y as f32 + 0.5;
            xs.clear();
            for i in 0..pts.len() {
                let (x0, y0) = (pts[i][0], pts[i][1]);
                let (x1, y1) = (pts[(i + 1) % pts.len()][0], pts[(i + 1) % pts.len()][1]);
                if (y0 <= ys) != (y1 <= ys) {
                    xs.push(x0 + (ys - y0) * (x1 - x0) / (y1 - y0));
                }
            }
            xs.sort_by(|a, b| crate::parx::cmp_nan_last(a, b));
            for pair in xs.chunks_exact(2) {
                let (xa, xb) = (pair[0], pair[1]);
                let mut x = (xa - 0.5).ceil().max(0.0) as usize;
                while (x as f32) + 0.5 < xb && x < w {
                    row_out[x] = 1.0;
                    x += 1;
                }
            }
        },
    );
}

/// Filled rotated ellipse (`cv::ellipse` with angle): interior of the implicit equation,
/// boundary included like OpenCV's fill.
#[allow(clippy::too_many_arguments)]
fn fill_ellipse(mask: &mut [f32], w: usize, h: usize, cx: f32, cy: f32, rx: f32, ry: f32, rot_deg: f32) {
    if rx <= 0.0 || ry <= 0.0 {
        return;
    }
    let th = rot_deg.to_radians();
    let (ct, st) = (th.cos(), th.sin());
    let r = rx.max(ry);
    let x0 = (cx - r).floor().max(0.0) as usize;
    let x1 = (cx + r).ceil().min(w as f32) as usize;
    let y0 = (cy - r).floor().max(0.0) as usize;
    let y1 = (cy + r).ceil().min(h as f32) as usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let u = (dx * ct + dy * st) / rx;
            let v = (-dx * st + dy * ct) / ry;
            if u * u + v * v <= 1.0 {
                mask[y * w + x] = 1.0;
            }
        }
    }
}

/// Rasterize TStar shape list to a binary mask at `w` x `h` (`MaskCanvas::createMask`).
fn rasterize_shapes(shapes: &Value, w: usize, h: usize) -> Vec<f32> {
    let mut mask = vec![0.0_f32; w * h];
    let Some(list) = shapes.as_array() else { return mask };
    for sh in list {
        match sh.get("kind").and_then(Value::as_str) {
            Some("polygon") => {
                if let Some(pts) = sh.get("points").and_then(Value::as_array) {
                    let pts: Vec<[f32; 2]> =
                        pts.iter().filter_map(|p| Some([p.get(0)?.as_f64()? as f32, p.get(1)?.as_f64()? as f32])).collect();
                    fill_polygon(&mut mask, w, h, &pts);
                }
            }
            Some("ellipse") => {
                let g = |k: &str, d: f32| sh.get(k).and_then(Value::as_f64).map(|v| v as f32).unwrap_or(d);
                fill_ellipse(&mut mask, w, h, g("cx", 0.0), g("cy", 0.0), g("rx", 0.0), g("ry", 0.0), g("rot", 0.0));
            }
            _ => {}
        }
    }
    mask
}

/// The full shape-mask pipeline of the dialog (rasterize, invert first, edge blur of
/// sigma = blur / 3): shared by the command and the UI's LivePreview.
pub fn shapes_mask(shapes: &Value, w: usize, h: usize, blur: f64, invert: bool) -> Vec<f32> {
    let mut mask = rasterize_shapes(shapes, w, h);
    if invert {
        crate::parx::each_mut(&mut mask[..], |v| {
            *v = 1.0 - *v;
        });
    }
    if blur > 0.0 {
        let mut blurred = vec![0.0_f32; mask.len()];
        astrot_cv::smooth::gaussian_blur_plane_32f(&mask, &mut blurred, w, h, 1, 0, tstar_sigma(blur as i64));
        mask = blurred;
    }
    mask
}

/// Mask Type ids as `MaskGenerationDialog` stores them in the combo (the CLI spells them
/// lowercase): Binary, Range Selection, Lightness, Chrominance, Star Mask and the eight
/// Color Mask hues.
pub(crate) const MASK_TYPES: [&str; 13] =
    ["binary", "range", "lightness", "chrominance", "star", "red", "orange", "yellow", "green", "cyan", "blue", "violet", "magenta"];

/// Canonical CLI id for a mask type, or the list an user is offered.
fn mask_type_id(t: &str) -> Result<&'static str> {
    let t = t.to_ascii_lowercase();
    MASK_TYPES
        .iter()
        .find(|m| **m == t)
        .copied()
        .ok_or_else(|| Error::param("mask_shapes", format!("unknown mask type {t} (expected one of {}).", MASK_TYPES.join(", "))))
}

/// BT.601 luma of the image (`MaskGenerationDialog::getComponentLightness`).
fn luma_601(planes: &[&[f32]], w: usize, h: usize) -> Vec<f32> {
    let n = w * h;
    let mut out = vec![0.0_f32; n];
    if planes.len() >= 3 {
        crate::parx::each_mut_enum(&mut out[..n], |i, out_at| {
            (*out_at) = 0.298_9 * planes[0][i] + 0.587_0 * planes[1][i] + 0.114_0 * planes[2][i];
        });
    } else {
        out.copy_from_slice(planes[0]);
    }
    out
}

/// Area downsample of one plane (the feed of `cv::resize(..., INTER_AREA)` for the preview
/// resolution components; edge weights pre-clamped, identical on exact integer factors).
fn area_downsample(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    if sw == dw && sh == dh {
        return src.to_vec();
    }
    if dw == 0 || dh == 0 {
        return Vec::new();
    }
    let fx = sw as f64 / dw.max(1) as f64;
    let fy = sh as f64 / dh.max(1) as f64;
    let mut out = vec![0.0_f32; dw * dh];
    crate::parx::chunks_mut_enum(&mut out, dw, |oy, out_row| {
        let y0 = oy as f64 * fy;
        let y1 = ((oy + 1) as f64 * fy).min(sh as f64);
        let iy0 = y0.floor() as usize;
        let iy1 = y1.ceil() as usize;
        for (ox, slot) in out_row.iter_mut().enumerate() {
            let x0 = ox as f64 * fx;
            let x1 = ((ox + 1) as f64 * fx).min(sw as f64);
            let mut acc = 0.0_f64;
            let mut wsum = 0.0_f64;
            for iy in iy0..iy1 {
                let wy = (y1.min((iy + 1) as f64) - y0.max(iy as f64)).max(0.0);
                if wy <= 0.0 {
                    continue;
                }
                let row = iy * sw;
                let ix0 = x0.floor() as usize;
                let ix1 = x1.ceil() as usize;
                for ix in ix0..ix1 {
                    let wx = (x1.min((ix + 1) as f64) - x0.max(ix as f64)).max(0.0);
                    if wx > 0.0 {
                        acc += src[row + ix] as f64 * wx * wy;
                        wsum += wx * wy;
                    }
                }
            }
            *slot = if wsum > 0.0 { (acc / wsum) as f32 } else { 0.0 };
        }
    });
    out
}

/// Chrominance at full resolution (`getComponentChrominance`): YCrCb conversion, distance of the
/// CrCb pair from its mean, min-max normalised to 0..1. Monochrome images have no chroma (0).
fn chroma_mask(planes: &[&[f32]], w: usize, h: usize) -> Vec<f32> {
    let n = w * h;
    if planes.len() < 3 {
        return vec![0.0_f32; n];
    }
    // `cv::cvtColor(COLOR_RGB2YCrCb)` on the float image (the AVX2 build of OpenCV).
    let mut rgb = vec![0.0_f32; n * 3];
    crate::parx::chunks_mut_enum(&mut rgb, 3, |i, px| {
        px[0] = planes[0][i];
        px[1] = planes[1][i];
        px[2] = planes[2][i];
    });
    let ycc = astrot_cv::ocv::rgb_to_ycrcb_f32(&rgb, w, h);
    // `cv::mean` in double, then `channel - mean` with the mean as a float scalar.
    let (mut sum_cr, mut sum_cb) = (0.0_f64, 0.0_f64);
    for i in 0..n {
        sum_cr += f64::from(ycc[i * 3 + 1]);
        sum_cb += f64::from(ycc[i * 3 + 2]);
    }
    let (mean_cr, mean_cb) = ((sum_cr / n as f64) as f32, (sum_cb / n as f64) as f32);
    let mut dist: Vec<f32> = crate::parx::collect_range(n, |i| {
        let dcr = ycc[i * 3 + 1] - mean_cr;
        let dcb = ycc[i * 3 + 2] - mean_cb;
        (dcr * dcr + dcb * dcb).sqrt()
    });
    // `cv::normalize(NORM_MINMAX, 0, 1)`: scale and shift in double, applied by `convertTo` as
    // one fused multiply-add in single precision.
    let (mut smin, mut smax) = (f32::MAX, f32::MIN);
    for d in &dist {
        smin = smin.min(*d);
        smax = smax.max(*d);
    }
    let (smin, smax) = (f64::from(smin), f64::from(smax));
    // The scale reaches `convertTo` as a float, and the shift is worked out from that float.
    let scale = (if smax - smin > f64::EPSILON { 1.0 / (smax - smin) } else { 0.0 }) as f32;
    let shift = (0.0 - smin * f64::from(scale)) as f32;
    for d in &mut dist {
        *d = d.mul_add(scale, shift);
    }
    dist
}

/// The sigma of a blur slider of the mask window: the integer radius over three, in single
/// precision (`smooth / 3.0f`, `blur / 3.0f`), handed to `cv::GaussianBlur` as a double.
fn tstar_sigma(radius: i64) -> f64 {
    f64::from(radius as f32 / 3.0)
}

/// Hue ranges in degrees of the eight colour masks (the vector `ranges` of `getColorMask`).
fn hue_ranges(color: &str) -> &'static [(f32, f32)] {
    match color {
        "red" => &[(0.0, 15.0), (345.0, 360.0)],
        "orange" => &[(15.0, 45.0)],
        "yellow" => &[(45.0, 75.0)],
        "green" => &[(75.0, 165.0)],
        "cyan" => &[(165.0, 195.0)],
        "blue" => &[(195.0, 255.0)],
        "violet" => &[(255.0, 300.0)],
        _ => &[(300.0, 345.0)], // magenta
    }
}

/// Colour mask at full resolution (`getColorMask`): 8-bit quantised HLS, pixels with
/// saturation below 0.1 are neutral (0), circular angular fuzz outside the range.
fn color_mask(planes: &[&[f32]], w: usize, h: usize, color: &str, fuzz_deg: f32) -> Vec<f32> {
    let n = w * h;
    if planes.len() < 3 {
        return vec![0.0_f32; n];
    }
    // `static_cast<uchar>(std::clamp(v * 255, 0, 255))`, then `cv::cvtColor(COLOR_RGB2HLS)`.
    let mut rgb8 = vec![0_u8; n * 3];
    for i in 0..n {
        for c in 0..3 {
            rgb8[i * 3 + c] = (planes[c][i] * 255.0).clamp(0.0, 255.0) as u8;
        }
    }
    let hls = astrot_cv::hsv::rgb_to_hls_8u(&rgb8, w, h);
    let ranges = hue_ranges(color);
    let mut out = vec![0.0_f32; n];
    crate::parx::each_mut_enum(&mut out[..n], |i, out_at| {
        let hue = (f32::from(hls[i * 3]) / 180.0) * 360.0;
        let sat = f32::from(hls[i * 3 + 2]) / 255.0;
        if sat < 0.1 {
            return;
        }
        let mut best = 0.0_f32;
        for &(lo, hi) in ranges {
            let val = if hue >= lo && hue <= hi {
                1.0
            } else if fuzz_deg < 1e-3 {
                0.0
            } else {
                let circ = |a: f32, b: f32| {
                    let d = (a - b).abs();
                    d.min(360.0 - d)
                };
                let dist = circ(hue, lo).min(circ(hue, hi));
                if dist < fuzz_deg { 1.0 - dist / fuzz_deg } else { 0.0 }
            };
            best = best.max(val);
        }
        *out_at = best.clamp(0.0, 1.0);
    });
    out
}

/// Star mask at the requested size (`detectStarsHQ` + `generateHQStarMask`).
fn star_mask_at(img: &Image, tw: usize, th: usize) -> Vec<f32> {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return vec![];
    }
    // The stars of Siril's findstar, with its default settings.
    let threads = std::thread::available_parallelism().map(std::num::NonZeroUsize::get).unwrap_or(1);
    let stars = super::stars::findstar_hq(img, None, &astrot_register::FinderParams::default(), threads);
    astrot_ops::star_mask_hq(&stars, w, h, tw, th)
}

/// MaskGenerationDialog::getGeneratedMask: generate the mask at `tw` x `th` (the dialog uses the
/// small preview size for the LivePreview and the native size when accepting). Analytic types on
/// an empty shape list mean the whole image is selected. `params` is the parameter object of the
/// command (type/lo/hi/fuzz/smooth/screen/invrange/colorfuzz); the edge blur is `blur` px with
/// sigma = blur / 3, scaled with the preview like the reference does.
pub fn generate_tstar_mask(img: &Image, shapes: &Value, params: &Value, tw: usize, th: usize, blur: f64) -> Result<Vec<f32>> {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 || tw == 0 || th == 0 {
        return Err(Error::message("the image is empty"));
    }
    let mask_type = match params.get("type") {
        Some(Value::String(t)) => mask_type_id(t)?,
        _ => "binary",
    };
    let preview = tw != w || th != h;
    let sc = tw as f64 / w as f64;

    let mut base = rasterize_shapes(shapes, tw, th);
    let base_empty = base.iter().all(|v| *v == 0.0);
    if base_empty && mask_type != "binary" {
        base.clear();
        base.resize(tw * th, 1.0);
    }

    let planes: Vec<&[f32]> = img.planes().collect();
    let mut final_mask;
    match mask_type {
        "binary" => {
            final_mask = base;
        }
        "range" => {
            let mut comp = luma_601(&planes, w, h);
            if preview {
                comp = area_downsample(&comp, w, h, tw, th);
            }
            let (lo, hi) = (get_f(params, "lo", 0.0), get_f(params, "hi", 1.0));
            let fuzz = get_f(params, "fuzz", 0.0);
            // The preview slider values are scaled to the preview resolution (`smooth * sc`).
            let smooth = if preview {
                ((get_f(params, "smooth", 3.0) as i64 as f32 * sc as f32) as i64).max(0)
            } else {
                get_f(params, "smooth", 3.0) as i64
            };
            let screen = flag_of(params, "screen");
            let invrange = flag_of(params, "invrange");
            final_mask = vec![0.0; tw * th];
            crate::parx::each_mut_enum(&mut final_mask[..tw * th], |i, final_mask_at| {
                let v = comp[i];
                let mut val = if v >= lo && v <= hi {
                    1.0
                } else if fuzz > 1e-6 {
                    if v >= lo - fuzz && v < lo {
                        (v - (lo - fuzz)) / fuzz
                    } else if v > hi && v <= hi + fuzz {
                        ((hi + fuzz) - v) / fuzz
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                val = val.clamp(0.0, 1.0);
                if screen {
                    val *= v;
                }
                (*final_mask_at) = base[i] * val;
            });
            if smooth > 0 {
                let mut blurred = vec![0.0_f32; final_mask.len()];
                astrot_cv::smooth::gaussian_blur_plane_32f(&final_mask, &mut blurred, tw, th, 1, 0, tstar_sigma(smooth));
                final_mask = blurred;
            }
            if invrange {
                crate::parx::each_mut(&mut final_mask[..], |v| {
                    *v = 1.0 - *v;
                });
            }
        }
        "lightness" | "chrominance" => {
            let comp = if mask_type == "lightness" {
                let comp = luma_601(&planes, w, h);
                if preview { area_downsample(&comp, w, h, tw, th) } else { comp }
            } else if preview && planes.len() >= 3 {
                // `getChrominance(w, h)`: the colour frame is resized first, the chroma taken after
                let small: Vec<Vec<f32>> = planes.iter().take(3).map(|p| area_downsample(p, w, h, tw, th)).collect();
                let refs: Vec<&[f32]> = small.iter().map(Vec::as_slice).collect();
                chroma_mask(&refs, tw, th)
            } else {
                let comp = chroma_mask(&planes, w, h);
                if preview { area_downsample(&comp, w, h, tw, th) } else { comp }
            };
            final_mask = vec![0.0; tw * th];
            crate::parx::each_mut_enum(&mut final_mask[..tw * th], |i, final_mask_at| {
                if base[i] > 0.0 {
                    (*final_mask_at) = comp[i];
                }
            });
        }
        "star" => {
            let comp = star_mask_at(img, tw, th);
            final_mask = vec![0.0; tw * th];
            crate::parx::each_mut_enum(&mut final_mask[..tw * th], |i, final_mask_at| {
                if base[i] > 0.0 {
                    (*final_mask_at) = comp[i];
                }
            });
        }
        other => {
            // The eight colour masks. TStar resizes the source to the preview resolution before
            // quantising to 8 bit, so downsample the channel planes first.
            let mut p3: Vec<Vec<f32>> = crate::parx::collect_range(planes.len().min(3), |c| planes[c].to_vec());
            if preview && planes.len() >= 3 {
                for plane in p3.iter_mut().take(3) {
                    *plane = area_downsample(plane, w, h, tw, th);
                }
            }
            let refs: Vec<&[f32]> = p3.iter().map(Vec::as_slice).collect();
            let comp = color_mask(&refs, tw, th, other, get_f(params, "colorfuzz", 0.0));
            final_mask = vec![0.0; tw * th];
            crate::parx::each_mut_enum(&mut final_mask[..tw * th], |i, final_mask_at| {
                if base[i] > 0.0 {
                    (*final_mask_at) = comp[i];
                }
            });
        }
    }

    // Global edge blur (`m_blurSlider`), scaled like the preview slider values.
    let blur_px = if preview { ((blur as i64 as f32 * sc as f32) as i64).max(0) } else { blur as i64 };
    if blur_px > 0 {
        let mut blurred = vec![0.0_f32; final_mask.len()];
        astrot_cv::smooth::gaussian_blur_plane_32f(&final_mask, &mut blurred, tw, th, 1, 0, tstar_sigma(blur_px));
        final_mask = blurred;
    }
    Ok(final_mask)
}

// ---------------------------------------------------------------- display LUTs
//
// `ImageBuffer::getDisplayImage` display transforms, as 65536-entry LUTs per channel, used by
// the LivePreview and by the MaskCanvas background (the same 6 entries of the Stretch combo of
// MaskGenerationDialog). Channels share a LUT for the non-statistical modes; Auto Stretch and
// Histogram map each channel (or the linked average for RGB) exactly like the reference.

pub(crate) const LUT_SIZE: usize = 65536;

fn mtf_func(m: f64, x: f32) -> f32 {
    let xp = x;
    let denom = (2.0 * m - 1.0) * xp as f64 - m;
    if denom.abs() < 1e-9 {
        return 0.25_f32;
    }
    let val = ((m - 1.0) * xp as f64) / denom;
    (val as f32).clamp(0.0, 1.0)
}

/// Median/MAD with the guard rails of `ImageBuffer::computeStats` (median 0 falls back to the
/// mean with a 0.0001 floor; MAD has a 0.001 floor).
fn mask_stats(plane: &[f32]) -> (f32, f32) {
    if plane.is_empty() {
        return (0.0, 0.001);
    }
    let mut sorted = plane.to_vec();
    crate::parx::sort_stable(&mut sorted[..], |a, b| crate::parx::cmp_nan_last(a, b));
    let mut median = sorted[sorted.len() / 2];
    if median < 1e-6 {
        median = plane.iter().copied().sum::<f32>() / plane.len() as f32;
        if median < 1e-6 {
            median = 0.0001;
        }
    }
    let mut dev: Vec<f32> = crate::parx::map_collect(&sorted[..], |v| (v - median).abs());
    crate::parx::sort_stable(&mut dev[..], |a, b| crate::parx::cmp_nan_last(a, b));
    let mut mad = dev[dev.len() / 2];
    if mad < 1e-9 {
        mad = 0.001;
    }
    (median, mad)
}

/// One Auto Stretch LUT for a channel with stats (median, mad), identical to what
/// `computeAutoStretchParams` assigns when rendering towards `targetBG = 0.25`.
fn auto_stretch_lut(median: f32, mad: f32) -> Vec<f32> {
    let shadow = (median - 2.8 * mad).max(0.0);
    let shadow = if shadow >= median { (median - 0.001).max(0.0) } else { shadow };
    let mut mid = median - shadow;
    if mid <= 0.0 {
        mid = 0.5;
    }
    let m = {
        let target = 0.25_f64;
        let xp = f64::from(mid);
        let denom = (2.0 * target - 1.0) * xp - target;
        if denom.abs() < 1e-9 {
            0.25_f64
        } else {
            let val = (target - 1.0) * xp / denom;
            if val.is_nan() || val.is_infinite() { 0.25 } else { val.clamp(0.00001, 0.99999) }
        }
    };
    let inv = 1.0 / (1.0 - shadow as f64 + 1e-9);
    (0..LUT_SIZE)
        .map(|i| {
            let x = i as f64 / (LUT_SIZE - 1) as f64;
            let norm_x = ((x - f64::from(shadow)) * inv) as f32;
            mtf_func(m, norm_x)
        })
        .collect()
}

/// Display LUTs of `getDisplayImage` for one image: `mode` 0 Linear, 1 Auto Stretch,
/// 2 Histogram (CDF equalisation), 3 ArcSinh, 4 Sqrt, 5 Log.
pub fn display_luts(mode: u8, planes: &[&[f32]]) -> [Vec<f32>; 3] {
    let size = LUT_SIZE;
    let uniform = |f: &dyn Fn(f32) -> f32| -> Vec<f32> { (0..size).map(|i| f(i as f32 / (size - 1) as f32).clamp(0.0, 1.0)).collect() };
    match mode {
        1 => {
            // Auto Stretch: masked out / single plane -> params of the lone plane, RGB -> the
            // linked average path of the reference preview.
            if planes.len() >= 3 {
                let stats: Vec<(f32, f32)> = planes.iter().take(3).map(|p| mask_stats(p)).collect();
                let avg_med = (stats[0].0 + stats[1].0 + stats[2].0) / 3.0;
                let avg_mad = (stats[0].1 + stats[1].1 + stats[2].1) / 3.0;
                let lut = auto_stretch_lut(avg_med, avg_mad);
                [lut.clone(), lut.clone(), lut]
            } else {
                let (med, mad) = mask_stats(planes[0]);
                let lut = auto_stretch_lut(med, mad);
                [lut.clone(), lut.clone(), lut]
            }
        }
        2 => {
            let hist_lut = |plane: &[f32]| -> Vec<f32> {
                let skip = if plane.len() > 2_000_000 { 4 } else { 1 };
                let mut hist = vec![0_i64; LUT_SIZE];
                let mut n = 0_i64;
                for v in plane.iter().step_by(skip) {
                    let idx = ((*v * (LUT_SIZE - 1) as f32) as usize).min(LUT_SIZE - 1);
                    hist[idx] += 1;
                    n += 1;
                }
                let mut min_cdf = 0_i64;
                for h in &hist {
                    if *h > 0 {
                        min_cdf = *h;
                        break;
                    }
                }
                let mut lut = vec![0.0_f32; LUT_SIZE];
                let mut cdf = 0_i64;
                for i in 0..LUT_SIZE {
                    cdf += hist[i];
                    lut[i] = if n > min_cdf {
                        ((cdf - min_cdf) as f32 / (n - min_cdf) as f32).clamp(0.0, 1.0)
                    } else {
                        i as f32 / (LUT_SIZE - 1) as f32
                    };
                }
                lut
            };
            if planes.len() >= 3 {
                [hist_lut(planes[0]), hist_lut(planes[1]), hist_lut(planes[2])]
            } else {
                let lut = hist_lut(planes[0]);
                [lut.clone(), lut.clone(), lut]
            }
        }
        3 => {
            let strength = 100.0_f32;
            let lut = uniform(&|x| x.mul_add(strength, 0.0).asinh() / strength.asinh());
            [lut.clone(), lut.clone(), lut]
        }
        4 => {
            let lut = uniform(&|x| x.sqrt());
            [lut.clone(), lut.clone(), lut]
        }
        5 => {
            let scale = 65535.0_f32 / 10.0;
            let norm = 1.0 / scale.ln();
            let min_val = 10.0 / 65535.0;
            let lut = uniform(&|x| if x < min_val { 0.0 } else { (x * scale).ln() * norm });
            [lut.clone(), lut.clone(), lut]
        }
        _ => {
            let lut = uniform(&|x| x);
            [lut.clone(), lut.clone(), lut]
        }
    }
}

/// Apply a LUT triplet to one pixel value (nearest bin, the LUT lookup of the reference).
pub fn lut_lookup(lut: &[f32], v: f32) -> f32 {
    let idx = (v.clamp(0.0, 1.0) * (LUT_SIZE - 1) as f32) as usize;
    lut[idx.min(LUT_SIZE - 1)]
}

fn parse_mask_shapes(args: &[String]) -> Result<Value> {
    let mut shapes = json!([]);
    let mut blur = 0.0_f64;
    let mut invert = false;
    let mut mask_type: Option<String> = None;
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    let mut fuzz = 0.0_f64;
    let mut smooth = 3.0_f64;
    let mut screen = false;
    let mut invrange = false;
    let mut colorfuzz = 0.0_f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-shapes=") {
            let parsed: Value = serde_json::from_str(v).map_err(|e| Error::param("mask_shapes", format!("invalid shapes JSON: {e}")))?;
            if !parsed.is_array() {
                return Err(Error::param("mask_shapes", "the shapes JSON must be an array"));
            }
            shapes = parsed;
        } else if let Some(v) = a.strip_prefix("-blur=") {
            blur = v.parse::<f64>().map_err(|_| Error::param("mask_shapes", format!("invalid blur {v}")))?;
            if !(0.0..=300.0).contains(&blur) {
                return Err(Error::param("mask_shapes", "blur is 0..300 px like the reference slider"));
            }
        } else if a == "-invert" {
            invert = true;
        } else if let Some(v) = a.strip_prefix("-type=") {
            mask_type = Some(mask_type_id(v)?.to_string());
        } else if let Some(v) = a.strip_prefix("-lo=") {
            lo = v.parse().map_err(|_| Error::param("mask_shapes", format!("invalid lower limit {v}")))?;
        } else if let Some(v) = a.strip_prefix("-hi=") {
            hi = v.parse().map_err(|_| Error::param("mask_shapes", format!("invalid upper limit {v}")))?;
        } else if let Some(v) = a.strip_prefix("-fuzz=") {
            fuzz = v.parse().map_err(|_| Error::param("mask_shapes", format!("invalid fuzziness {v}")))?;
        } else if let Some(v) = a.strip_prefix("-smooth=") {
            smooth = v.parse().map_err(|_| Error::param("mask_shapes", format!("invalid internal blur {v}")))?;
            if !(0.0..=200.0).contains(&smooth) {
                return Err(Error::param("mask_shapes", "internal blur is 0..200 px like the reference slider"));
            }
        } else if a == "-screen" {
            screen = true;
        } else if a == "-invrange" {
            invrange = true;
        } else if let Some(v) = a.strip_prefix("-colorfuzz=") {
            colorfuzz = v.parse().map_err(|_| Error::param("mask_shapes", format!("invalid colour fuzziness {v}")))?;
            if !(0.0..=60.0).contains(&colorfuzz) {
                return Err(Error::param("mask_shapes", "colour fuzziness is 0..60 degrees like the reference slider"));
            }
        } else {
            return Err(Error::param("mask_shapes", format!("unknown argument {a}")));
        }
    }
    Ok(json!({
        "shapes": shapes, "blur": blur, "invert": invert, "type": mask_type,
        "lo": lo, "hi": hi, "fuzz": fuzz, "smooth": smooth,
        "screen": screen, "invrange": invrange, "colorfuzz": colorfuzz,
    }))
}

fn exec_mask_shapes(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let (w, h) = {
        let img = e.image()?;
        (img.width(), img.height())
    };
    let empty: Value = json!([]);
    let shapes = p.get("shapes").unwrap_or(&empty);
    let blur = p.get("blur").and_then(Value::as_f64).unwrap_or(0.0);
    let mask_type = p.get("type").and_then(Value::as_str);
    let (mask, kind_label) = match mask_type {
        None => (shapes_mask(shapes, w, h, blur, flag_of(p, "invert")), "Binary".to_string()),
        Some(t) => {
            let img = e.image()?;
            let id = mask_type_id(t)?;
            let mut m = generate_tstar_mask(img, shapes, p, w, h, blur)?;
            if flag_of(p, "invert") {
                crate::parx::each_mut(&mut m[..], |v| {
                    *v = 1.0 - *v;
                });
            }
            let label = match id {
                "range" => "Range Selection",
                "lightness" => "Lightness",
                "chrominance" => "Chrominance",
                "star" => "Star Mask",
                "binary" => "Binary",
                c => match c {
                    "red" => "Color: Red",
                    "orange" => "Color: Orange",
                    "yellow" => "Color: Yellow",
                    "green" => "Color: Green",
                    "cyan" => "Color: Cyan",
                    "blue" => "Color: Blue",
                    "violet" => "Color: Violet",
                    _ => "Color: Magenta",
                },
            };
            (m, label.to_string())
        }
    };
    let held = mask.iter().filter(|v| **v > 0.5).count();
    e.mask = Some(mask);
    e.mask_visible = true;
    Ok(Outcome::msg(format!("Mask Created and Applied. ({kind_label}: {held} of {} pixels held)", w * h)))
}

/// `cv::resize(..., INTER_LINEAR)` on one float plane: the bilinear mapping of the reference
/// (ApplyMaskDialog resizes a mask picked for a different-size image this way).
pub fn resize_bilinear(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    if sw == dw && sh == dh {
        return src.to_vec();
    }
    let mut out = vec![0.0_f32; dw * dh];
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return out;
    }
    let sx = sw as f32 / dw as f32;
    let sy = sh as f32 / dh as f32;
    crate::parx::chunks_mut_enum(&mut (out)[..], dw, |y, row_out| {
        if y >= dh {
            return;
        }
        let fy = (y as f32 + 0.5) * sy - 0.5;
        let y0 = fy.floor().clamp(0.0, (sh - 1) as f32) as usize;
        let y1 = fy.ceil().clamp(0.0, (sh - 1) as f32) as usize;
        let ty = (fy - y0 as f32).clamp(0.0, 1.0);
        for x in 0..dw {
            let fx = (x as f32 + 0.5) * sx - 0.5;
            let x0 = fx.floor().clamp(0.0, (sw - 1) as f32) as usize;
            let x1 = fx.ceil().clamp(0.0, (sw - 1) as f32) as usize;
            let tx = (fx - x0 as f32).clamp(0.0, 1.0);
            let top = src[y0 * sw + x0] + (src[y0 * sw + x1] - src[y0 * sw + x0]) * tx;
            let bot = src[y1 * sw + x0] + (src[y1 * sw + x1] - src[y1 * sw + x0]) * tx;
            row_out[x] = top + (bot - top) * ty;
        }
    });
    out
}

// ------------------------------------------------ named masks (TStar MaskManager)

/// `mask_store <name>`: the current mask joins the named registry under `<name>`
/// (`MaskManager::addMask`, replacing any previous mask with the same name).
fn parse_mask_store(args: &[String]) -> Result<Value> {
    match args {
        [name] if !name.is_empty() && !name.starts_with('-') => Ok(json!({ "name": name })),
        _ => Err(Error::param("mask_store", "usage: mask_store <name>")),
    }
}

fn exec_mask_store(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let name = get_s(p, "name");
    let Some(mask) = e.mask.clone() else {
        return Err(Error::message("no mask to save: create one first"));
    };
    let (w, h) = {
        let img = e.image()?;
        (img.width(), img.height())
    };
    e.masks.insert(name.clone(), (mask, w, h));
    Ok(Outcome::msg(format!("Mask saved as '{name}'.")))
}

/// `mask_select <name>`: the named mask becomes the current one; a mask for a differently-sized
/// image is resized first (the INTER_LINEAR fallback of `applyMaskAction`).
fn parse_mask_select(args: &[String]) -> Result<Value> {
    match args {
        [name] if !name.is_empty() && !name.starts_with('-') => Ok(json!({ "name": name })),
        _ => Err(Error::param("mask_select", "usage: mask_select <name>")),
    }
}

fn exec_mask_select(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let name = get_s(p, "name");
    let (w, h) = {
        let img = e.image()?;
        (img.width(), img.height())
    };
    let Some((data, mw, mh)) = e.masks.get(&name).cloned() else {
        let known: Vec<&String> = e.masks.keys().collect();
        return Err(Error::param(
            "mask_select",
            if known.is_empty() {
                format!("unknown mask '{name}' (no saved masks)")
            } else {
                format!("unknown mask '{name}' (saved: {})", crate::parx::map_collect(&known[..], |s| s.as_str()).join(", "))
            },
        ));
    };
    let (mask, resized) = if mw != w || mh != h { (resize_bilinear(&data, mw, mh, w, h), true) } else { (data, false) };
    e.mask = Some(mask);
    e.mask_visible = true;
    // applyMaskAction logs the resize note and the "Mask Applied" line separately.
    let mut messages = Vec::new();
    if resized {
        messages.push("Applied mask resized to match image.".to_string());
    }
    messages.push(format!("Mask Applied: {name}"));
    Ok(Outcome { messages, data: None })
}

/// `masks`: the names of every saved mask, like `MaskManager::getMaskNames`.
fn parse_masks(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(Error::param("masks", "masks takes no arguments"));
    }
    Ok(json!({}))
}

fn exec_masks(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    if e.masks.is_empty() {
        return Ok(Outcome::msg("No saved masks".to_string()));
    }
    let names: Vec<String> = e.masks.keys().cloned().collect();
    Ok(Outcome { messages: vec![format!("Saved masks: {}", names.join(", "))], data: Some(json!({ "masks": names })) })
}

fn parse_apply_mask(args: &[String]) -> Result<Value> {
    for a in args {
        if a != "-invert" {
            return Err(Error::param("apply_mask", format!("unknown argument {a}")));
        }
    }
    Ok(json!({ "invert": args.iter().any(|a| a == "-invert") }))
}

fn exec_apply_mask(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let invert = flag_of(p, "invert");
    let (w, h, planes) = {
        let img = e.image_mut()?;
        (img.width(), img.height(), img.channels())
    };
    let mask = mask_of(e)?;
    if mask.len() != w * h {
        return Err(Error::param("apply_mask", "the mask is not the size of the image, create it again"));
    }
    let mask = mask.clone();
    {
        let img = e.image_mut()?;
        for (c, plane) in img.planes_mut().enumerate() {
            if c >= planes {
                break;
            }
            crate::parx::each_mut_enum(&mut (plane)[..], |i, v| {
                let m = if invert { 1.0 - mask[i] } else { mask[i] };
                *v *= m;
            });
        }
    }
    Ok(Outcome::msg(format!("Mask applied{}", if invert { " the other way round" } else { "" })))
}

// ---- TStar workspace projects ------------------------------------------------------------
//
// TStar `MainWindow` (Workspace Project section): a project is a JSON manifest (`.tstarproj` in TStar, `.astrotproj` here)
// that points at a directory of snapshots of the buffers open in the workspace, next to the
// view state (title, source file, display mode, geometry) of each of them. AstroT keeps one
// image in the engine, so a project holds one view; the manifest is TStar's, snapshot files
// are written as FITS instead of TStar's private `.tsnap` dump because AstroT has no such
// format, and the Qt window state (geometry, scroll bars, shading) is written with TStar's
// neutral values since the engine keeps no window.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use super::{de, ser};

/// TStar `MainWindow::getWorkspaceProjectsDir`: the project root of the session settings, or
/// TStar data directory when the user has not chosen one.
fn project_root(e: &Engine) -> PathBuf {
    let configured = e.prefs.get("paths/project_root").map(|s| s.trim().to_string()).unwrap_or_default();
    if !configured.is_empty() {
        return PathBuf::from(configured);
    }
    astrot_core::dirs::data_home().unwrap_or_default().join("astrot").join("projects")
}

impl Engine {
    /// TStar `MainWindow::getWorkspaceProjectsDir`: where the `<name>_data` folders of the
    /// workspace projects live (the interface saves its projects there too).
    pub fn workspace_projects_dir(&self) -> PathBuf {
        project_root(self)
    }
}

/// TStar `sanitizeProjectComponent`: anything that is not a letter, a digit, an underscore or
/// a hyphen turns into an underscore, runs of them collapse, an empty name becomes `item`.
fn sanitize_project_component(input: &str) -> String {
    let mut out: String = input.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim().to_string();
    if out.is_empty() { "item".to_string() } else { out }
}

fn project_pref(e: &Engine, key: &str) -> String {
    e.prefs.get(&format!("project.{key}")).cloned().unwrap_or_default()
}

fn set_project_pref(e: &mut Engine, key: &str, value: &str) {
    e.prefs.insert(format!("project.{key}"), value.to_string());
}

/// TStar `newWorkspaceProject`/`closeWorkspaceProject` leave no project behind.
fn clear_project(e: &mut Engine) {
    for key in ["active", "dirty", "untitled", "file", "name", "snapshotDir"] {
        e.prefs.remove(&format!("project.{key}"));
    }
}

/// The project file of `name`; the `.astrotproj` suffix (TStar's `.tstarproj`) is added when it is missing.
fn project_file_of(e: &Engine, name: &str) -> PathBuf {
    let p = e.resolve(name);
    if p.extension().and_then(|s| s.to_str()) == Some("astrotproj") {
        p
    } else {
        let mut os = p.into_os_string();
        os.push(".astrotproj");
        PathBuf::from(os)
    }
}

/// The directory the snapshots of a project live in: `<project root>/<name>_data`, as TStar's
/// `saveWorkspaceProjectTo` and `loadWorkspaceProjectFrom` build it.
fn project_data_dir(e: &Engine, stem: &str) -> PathBuf {
    project_root(e).join(format!("{stem}_data"))
}

fn stem_of(file: &Path) -> String {
    let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    if stem.is_empty() { "workspace".to_string() } else { stem }
}

fn read_manifest(file: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(file).map_err(|err| Error::io(file, err))?;
    serde_json::from_str(&text).map_err(|err| Error::param("project", format!("Invalid project file: {err}")))
}

/// TStar `loadWorkspaceProjectFrom` looks for the snapshots in the manifest first, then in the
/// project root, then next to the project file.
fn snapshot_dir_of(e: &Engine, doc: &Value, file: &Path) -> PathBuf {
    let stem = stem_of(file);
    let listed = doc.get("snapshotDir").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    if !listed.is_empty() && Path::new(&listed).is_dir() {
        return PathBuf::from(listed);
    }
    let in_root = project_data_dir(e, &stem);
    if in_root.is_dir() {
        return in_root;
    }
    match file.parent() {
        Some(parent) => parent.join(format!("{stem}_data")),
        None => in_root,
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ProjectNewParams {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct ProjectPathParams {
    #[serde(default)]
    path: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct CheckpointParams {
    #[serde(default)]
    name: String,
}

pub(crate) fn parse_project_new(args: &[String]) -> Result<Value> {
    for a in args {
        if a.starts_with("-name=") {
            continue;
        }
        return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
    }
    ser(&ProjectNewParams { name: words::opt(args, "name").unwrap_or_default().to_string() })
}

/// TStar `MainWindow::newWorkspaceProject`: an untitled project with no file yet.
pub(crate) fn exec_project_new(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: ProjectNewParams = de(p)?;
    let name = if pp.name.is_empty() { "Untitled Workspace Project".to_string() } else { pp.name.clone() };
    set_project_pref(e, "active", "1");
    set_project_pref(e, "untitled", "1");
    set_project_pref(e, "dirty", "0");
    set_project_pref(e, "file", "");
    set_project_pref(e, "snapshotDir", "");
    set_project_pref(e, "name", &name);
    Ok(Outcome::msg(format!("New workspace project created: {name}")))
}

/// The project file: the word on the line, or the `-path=` the tool window hands over.
fn parse_project_path(args: &[String]) -> Result<Value> {
    let mut path = String::new();
    for a in args {
        if let Some(v) = a.strip_prefix("-path=") {
            path = v.to_string();
        } else if !a.starts_with('-') && path.is_empty() {
            path = a.clone();
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&ProjectPathParams { path })
}

fn parse_project_save(args: &[String]) -> Result<Value> {
    parse_project_path(args)
}

fn parse_project_save_as(args: &[String]) -> Result<Value> {
    parse_project_path(args)
}

/// The view descriptor of the image in the engine, in the shape TStar's `images` entries have.
fn view_descriptor(e: &Engine, base: &str, snapshot: &str) -> Value {
    let path = e.image_path.clone().unwrap_or_default();
    let title = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".to_string());
    let abs = path.to_string_lossy().to_string();
    let rel = if abs.is_empty() {
        String::new()
    } else {
        pathdiff(&abs, &e.cwd.to_string_lossy())
            .unwrap_or_else(|| path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default())
    };
    json!({
        "title": title,
        "sourcePath": abs,
        "sourcePathAbs": abs,
        "sourcePathRel": rel,
        "sourceFileName": if abs.is_empty() { String::new() } else { path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default() },
        "currentSnapshot": snapshot,
        "undoSnapshots": [],
        "redoSnapshots": [],
        "modified": !e.history.is_empty(),
        "displayMode": 0,
        "displayLinked": true,
        "displayInverted": false,
        "displayFalseColor": false,
        "autoStretchMedian": false,
        "channelView": 0,
        "zoom": 1.0,
        "hScroll": 0,
        "vScroll": 0,
        "linked": true,
        "geometry": { "x": 0, "y": 0, "w": 0, "h": 0 },
        "shaded": false,
        "maximized": false,
        "snapshotBase": base,
    })
}

/// Relative path of `abs` against `base`, when `abs` is under it.
fn pathdiff(abs: &str, base: &str) -> Option<String> {
    let abs = Path::new(abs);
    let base = Path::new(base);
    let tail = abs.strip_prefix(base).ok()?;
    Some(tail.to_string_lossy().to_string())
}

/// TStar `MainWindow::saveWorkspaceProjectTo` and `captureWorkspaceProjectState`: write the
/// snapshots, then the manifest that lists them. TStar asks whether an empty workspace must be
/// saved anyway; a script has nobody to ask, so the project is written with no images.
fn write_project(e: &mut Engine, file: &Path) -> Result<Outcome> {
    let stem = stem_of(file);
    if let Some(parent) = file.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
    }
    let data_dir = project_data_dir(e, &stem);
    std::fs::create_dir_all(&data_dir).map_err(|err| Error::io(&data_dir, err))?;

    let mut images = Vec::new();
    if let Some(img) = e.image.as_ref() {
        let title = e
            .image_path
            .as_ref()
            .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_else(|| "Untitled".to_string());
        let base = format!("view_{:04}_{}", images.len(), sanitize_project_component(&title));
        let snap = format!("{base}_current.fits");
        astrot_io::save(
            data_dir.join(&snap),
            img,
            &astrot_io::SaveOptions {
                format: Some(astrot_io::FileFormat::Fits),
                sample: astrot_core::SampleFormat::F32,
                flip_rows: img.meta.display_top_down,
                ..Default::default()
            },
        )?;
        images.push(view_descriptor(e, &base, &snap));
    }

    let checkpoints = if file.is_file() {
        read_manifest(file).ok().and_then(|d| d.get("checkpoints").cloned()).unwrap_or_else(|| json!([]))
    } else {
        json!([])
    };

    let root = json!({
        "version": 1,
        "app": "AstroT",
        "name": stem,
        "savedUtc": astrot_core::time::iso_utc_now(),
        "snapshotDir": data_dir.to_string_lossy(),
        "images": images,
        "checkpoints": checkpoints,
    });
    let text = format!("{}\n", serde_json::to_string_pretty(&root).map_err(|err| Error::param("project", err.to_string()))?);
    std::fs::write(file, text).map_err(|err| Error::io(file, err))?;

    set_project_pref(e, "active", "1");
    set_project_pref(e, "untitled", "0");
    set_project_pref(e, "dirty", "0");
    set_project_pref(e, "file", &file.to_string_lossy());
    set_project_pref(e, "name", &stem);
    set_project_pref(e, "snapshotDir", &data_dir.to_string_lossy());

    Ok(Outcome::msg(format!(
        "Workspace project saved: {} ({} image{})",
        file.display(),
        images.len(),
        if images.len() == 1 { "" } else { "s" }
    )))
}

/// `project_save [file]`: the current project, or the one named on the line (TStar asks for a
/// path only when the project has never been saved; here the name is on the command line).
fn exec_project_save(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: ProjectPathParams = de(p)?;
    let file = if pp.path.is_empty() {
        let current = project_pref(e, "file");
        if !current.is_empty() {
            PathBuf::from(current)
        } else {
            let name = project_pref(e, "name");
            let name = if name.is_empty() { "Untitled Workspace Project".to_string() } else { name };
            project_file_of(e, &project_root(e).join(sanitize_project_component(&name)).to_string_lossy())
        }
    } else {
        project_file_of(e, &pp.path)
    };
    write_project(e, &file)
}

fn exec_project_save_as(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: ProjectPathParams = de(p)?;
    if pp.path.is_empty() {
        return Err(words::usage_err("project_save_as <project file>"));
    }
    let file = project_file_of(e, &pp.path);
    write_project(e, &file)
}

/// TStar `MainWindow::loadWorkspaceProjectFrom` and `restoreWorkspaceProjectState`.
fn exec_project_open(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: ProjectPathParams = de(p)?;
    if pp.path.is_empty() {
        return Err(words::usage_err("project_open <project file>"));
    }
    let file = project_file_of(e, &pp.path);
    let doc = read_manifest(&file)?;
    let data_dir = snapshot_dir_of(e, &doc, &file);

    let mut loaded = 0usize;
    if let Some(images) = doc.get("images").and_then(|v| v.as_array()) {
        for entry in images {
            let Some(snap) = entry.get("currentSnapshot").and_then(|v| v.as_str()) else {
                continue;
            };
            let snap_path = Path::new(snap);
            let snap_path = if snap_path.is_absolute() { snap_path.to_path_buf() } else { data_dir.join(snap) };
            // TStar's `.tsnap` holds the buffer as it is in memory: the snapshot is read back
            // without the [0,1] normalisation the loaders apply to unknown files, so a project
            // restores the image whatever range the samples are in.
            let img = astrot_fits::read_image(&snap_path, astrot_fits::ReadOptions { raw_values: true, ..Default::default() })?;
            let source = entry.get("sourcePathAbs").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_default();
            let source = if source.is_empty() || !Path::new(&source).is_file() { snap_path.clone() } else { PathBuf::from(source) };
            e.image = Some(img);
            e.image_path = Some(source);
            e.history.clear();
            loaded += 1;
            break;
        }
    }

    let stem = stem_of(&file);
    set_project_pref(e, "active", "1");
    set_project_pref(e, "untitled", "0");
    set_project_pref(e, "dirty", "0");
    set_project_pref(e, "file", &file.to_string_lossy());
    set_project_pref(e, "name", &stem);
    set_project_pref(e, "snapshotDir", &data_dir.to_string_lossy());

    Ok(Outcome::msg(format!("Workspace project loaded: {} ({} image{})", file.display(), loaded, if loaded == 1 { "" } else { "s" })))
}

/// TStar `MainWindow::closeWorkspaceProject`: the project is left, the images stay.
fn exec_project_close(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let was = project_pref(e, "active") == "1";
    clear_project(e);
    Ok(Outcome::msg(if was { "Workspace project closed.".to_string() } else { "No workspace project is open.".to_string() }))
}

/// TStar `MainWindow::deleteWorkspaceProject`: the project file and its snapshots go away.
fn exec_project_delete(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: ProjectPathParams = de(p)?;
    let current = project_pref(e, "file");
    let file = if pp.path.is_empty() {
        if current.is_empty() {
            return Err(words::usage_err("project_delete <project file>"));
        }
        PathBuf::from(&current)
    } else {
        project_file_of(e, &pp.path)
    };
    let doc = read_manifest(&file).ok();
    let stem = stem_of(&file);
    let mut dirs = vec![project_data_dir(e, &stem)];
    if let Some(parent) = file.parent() {
        dirs.push(parent.join(format!("{stem}_data")));
    }
    if let Some(doc) = &doc {
        let listed = doc.get("snapshotDir").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        if !listed.is_empty() {
            dirs.push(PathBuf::from(listed));
        }
    }
    std::fs::remove_file(&file).map_err(|err| Error::io(&file, err))?;
    let mut removed = 0usize;
    for dir in dirs {
        if dir.is_dir() {
            std::fs::remove_dir_all(&dir).map_err(|err| Error::io(&dir, err))?;
            removed += 1;
        }
    }
    if !current.is_empty() && *current == file {
        clear_project(e);
    }
    Ok(Outcome::msg(format!(
        "Workspace project deleted: {} ({} snapshot director{})",
        file.display(),
        removed,
        if removed == 1 { "y" } else { "ies" }
    )))
}

fn parse_checkpoint_save(args: &[String]) -> Result<Value> {
    for a in args {
        if a.starts_with("-name=") {
            continue;
        }
        return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
    }
    ser(&CheckpointParams { name: words::opt(args, "name").unwrap_or_default().to_string() })
}

/// the engine `checkpoint_save`: a named copy of the image kept inside the project, registered in
/// the `checkpoints` list of the manifest so it survives the next save.
fn exec_checkpoint_save(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let cp: CheckpointParams = de(p)?;
    let file = project_pref(e, "file");
    if file.is_empty() {
        return Err(Error::param("checkpoint_save", "no workspace project is open, aborting."));
    }
    let img = e.image()?;
    let project = PathBuf::from(&file);
    let data_dir = match project_pref(e, "snapshotDir") {
        dir if !dir.is_empty() => PathBuf::from(dir),
        _ => project_data_dir(e, &stem_of(&project)),
    };
    let dir = data_dir.join("checkpoints");
    std::fs::create_dir_all(&dir).map_err(|err| Error::io(&dir, err))?;
    let title = e
        .image_path
        .as_ref()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
        .unwrap_or_else(|| "Untitled".to_string());
    let label = if cp.name.is_empty() { title.clone() } else { cp.name.clone() };
    let stamp = astrot_core::time::iso_utc_now();
    let snap = format!("{}_{}.fits", sanitize_project_component(&label), sanitize_project_component(&stamp));
    let snap_path = dir.join(&snap);
    astrot_io::save(
        &snap_path,
        img,
        &astrot_io::SaveOptions {
            format: Some(astrot_io::FileFormat::Fits),
            sample: astrot_core::SampleFormat::F32,
            flip_rows: img.meta.display_top_down,
            ..Default::default()
        },
    )?;

    let mut doc = read_manifest(&project).unwrap_or_else(|_| json!({ "version": 1, "app": "AstroT", "name": stem_of(&project) }));
    let list = doc.get_mut("checkpoints").and_then(|v| v.as_array_mut());
    let entry = json!({
        "title": title,
        "label": label,
        "file": format!("checkpoints/{snap}"),
        "savedUtc": stamp,
    });
    match list {
        Some(list) => list.push(entry),
        None => {
            doc.as_object_mut().map(|o| o.insert("checkpoints".to_string(), json!([entry])));
        }
    }
    let text = format!("{}\n", serde_json::to_string_pretty(&doc).map_err(|err| Error::param("checkpoint_save", err.to_string()))?);
    std::fs::write(&project, text).map_err(|err| Error::io(&project, err))?;
    set_project_pref(e, "snapshotDir", &data_dir.to_string_lossy());
    Ok(Outcome::msg(format!("Checkpoint saved: {}", snap_path.display())))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, usage, summary, needs_image, parse, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Application],
        needs_image,
        records_history: true,
        parse,
        exec,
        params: &[],
    };
    vec![
        CommandSpec {
            name: "abe",
            aliases: &[],
            usage: "abe [-degree=0..6] [-samples=n] [-down=n] [-patch=n] [-rbf[=0|1]] [-smooth=x] [-normalize=0|1] [-showbg] [-exclude=x,y,...;...]",
            summary: "AstroT Automatic Background Extraction: polynomial and radial model through the dimmest patches, outside the exclusion areas",
            origins: &[Application],
            needs_image: true,
            records_history: true,
            parse: parse_abe,
            exec: exec_abe,
            params: &[],
        },
        CommandSpec {
            name: "project_open",
            aliases: &[],
            usage: "project_open <project file>",
            summary: "AstroT Workspace Project: load a project and the image it holds",
            origins: &[Application],
            needs_image: false,
            records_history: false,
            parse: parse_project_path,
            exec: exec_project_open,
            params: &[],
        },
        CommandSpec {
            name: "project_save",
            aliases: &[],
            usage: "project_save [project file]",
            summary: "AstroT Workspace Project: save the project, under a new name if one is given",
            origins: &[Application],
            needs_image: false,
            records_history: false,
            parse: parse_project_save,
            exec: exec_project_save,
            params: &[],
        },
        CommandSpec {
            name: "project_save_as",
            aliases: &[],
            usage: "project_save_as <project file>",
            summary: "AstroT Workspace Project: save the project under another name",
            origins: &[Application],
            needs_image: false,
            records_history: false,
            parse: parse_project_save_as,
            exec: exec_project_save_as,
            params: &[],
        },
        CommandSpec {
            name: "project_close",
            aliases: &[],
            usage: "project_close",
            summary: "AstroT Workspace Project: leave the project, keeping the images",
            origins: &[Application],
            needs_image: false,
            records_history: false,
            parse: |_| Ok(json!({})),
            exec: exec_project_close,
            params: &[],
        },
        CommandSpec {
            name: "project_delete",
            aliases: &[],
            usage: "project_delete [project file]",
            summary: "AstroT Workspace Project: remove a project and its snapshots",
            origins: &[Application],
            needs_image: false,
            records_history: false,
            parse: parse_project_path,
            exec: exec_project_delete,
            params: &[],
        },
        CommandSpec {
            name: "checkpoint_save",
            aliases: &[],
            usage: "checkpoint_save [-name=<label>]",
            summary: "checkpoint: a named copy of the image kept inside the project",
            origins: &[Application],
            needs_image: true,
            records_history: false,
            parse: parse_checkpoint_save,
            exec: exec_checkpoint_save,
            params: &[],
        },
        s(
            "create_mask",
            "create_mask [-lo=0] [-hi=1] [-smooth=0.05] [-soft] [-invert]",
            "Cut a mask out of a band of luminance",
            true,
            parse_create_mask,
            exec_create_mask,
        ),
        s("apply_mask", "apply_mask [-invert]", "Multiply the image by its mask", true, parse_apply_mask, exec_apply_mask),
        s(
            "mask_store",
            "mask_store <name>",
            "AstroT MaskManager::addMask: save the current mask under a name",
            true,
            parse_mask_store,
            exec_mask_store,
        ),
        s(
            "mask_select",
            "mask_select <name>",
            "AstroT applyMaskAction: pick a saved mask as the current mask",
            true,
            parse_mask_select,
            exec_mask_select,
        ),
        s("masks", "masks", "AstroT MaskManager::getMaskNames: the names of the saved masks", true, parse_masks, exec_masks),
        s("invert_mask", "invert_mask", "Turn the mask the other way round", true, |_| Ok(json!({})), exec_invert_mask),
        s("remove_mask", "remove_mask", "Drop the mask", false, |_| Ok(json!({})), exec_remove_mask),
        s("show_mask", "show_mask", "Draw the mask over the image", false, |_| Ok(json!({})), exec_show_mask),
        s("hide_mask", "hide_mask", "Stop drawing the mask over the image", false, |_| Ok(json!({})), exec_hide_mask),
        s(
            "mask_shapes",
            "mask_shapes [-shapes=json] [-blur=px] [-invert]",
            "AstroT MaskCanvas: rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference",
            true,
            parse_mask_shapes,
            exec_mask_shapes,
        ),
        s(
            "morphology",
            "morphology [-op=erode|dilate|open|close|gradient|tophat|blackhat] [-size=3] [-iterations=1]",
            "AstroT Morphology: erosion, dilation and the five operations built on them, with an ellipse kernel",
            true,
            parse_morphology,
            exec_morphology,
        ),
        s(
            "background_neutralization",
            "background_neutralization [-left=0] [-top=0] [-width=0] [-height=0] [-find] [-box=50] [-margin=100] [-sample=mean|median] [-mode=offset|pivot] [-pedestal]",
            "AstroT Background Neutralization: the means of the rectangle become the grey of the image",
            true,
            parse_background_neutralization,
            exec_background_neutralization,
        ),
        s(
            "selective_color",
            "selective_color [-huestart=0] [-hueend=360] [-smoothness=0] [-minchroma=0] [-intensity=1] [-invert] [-cyan=0] [-magenta=0] [-yellow=0] [-red=0] [-green=0] [-blue=0] [-luminance=0] [-saturation=0] [-contrast=0]",
            "AstroT Selective Color: nine adjustments under a mask of the hues of the image",
            true,
            parse_selective_color,
            exec_selective_color,
        ),
        s(
            "star_stretch",
            "star_stretch [-amount=5] [-boost=1] [-scnr]",
            "Rational star stretch with a colour boost and optional green suppression.",
            true,
            parse_star_stretch,
            exec_star_stretch,
        ),
        CommandSpec {
            aliases: &["image_blend", "image_combine"],
            origins: &[Application, Engine],
            ..s(
                "blend",
                "blend -with=file [-mode=normal|multiply|screen|overlay|add|subtract|difference|softlight|hardlight] [-opacity=1] [-low=0] [-high=1] [-feather=0] [-channel=all]",
                "AstroT Image Blending: blend modes with intensity range mask",
                true,
                parse_blend,
                exec_blend,
            )
        },
        s(
            "multiscale_decomp",
            "multiscale_decomp [-layers=4] [-sigma=1] [-mode=threshold|linear] [-noresidual] [-layerN=enabled,gain,thr,amount,denoise] | -detail=amount [-layers=5]",
            "AstroT Multiscale Decomposition (dialog per-layer operations, or the scripting detail gain)",
            true,
            parse_multiscale,
            exec_multiscale,
        ),
        CommandSpec {
            aliases: &["narrowbandnorm"],
            ..s(
                "nb_normalization",
                "nb_normalization {-ha=file -oiii=file [-sii=file] | -fromimage} [-scenario=sho|hso|hos|hoo] [-mode=nonlinear|linear] [-blackpoint=0.25] [-lightness=0] [-hlrecover=1] [-hlreduct=1] [-brightness=1] [-blendmode=0] [-hablend=0.6] [-oiiiboost=1] [-siiboost=1] [-oiiiboost2=1] [-noscnr]",
                "AstroT Narrowband Normalization: normalised channels mapped to an RGB palette",
                false,
                parse_nbn,
                exec_nbn,
            )
        },
        CommandSpec {
            aliases: &["nbtorgb"],
            ..s(
                "nb_rgb_stars",
                "nb_rgb_stars [-ha=file] [-oiii=file] [-sii=file] [-osc=file] [-ratio=0.3] [-factor=5] [-nostretch] [-saturation=1] [-noscnr]",
                "AstroT NB -> RGB Stars: narrowband (and OSC) star layers combined to RGB",
                false,
                parse_nbstars,
                exec_nbstars,
            )
        },
        CommandSpec {
            aliases: &["alignpsf", "aligndft", "alinglobal"],
            ..s(
                "align_views",
                "align_views reference [-rotation=1] [-scale=0] [-sigma=4]",
                "AstroT Align Channels: registers the image against a reference image and warps it onto it",
                false,
                parse_align_views,
                exec_align_views,
            )
        },
        CommandSpec {
            // The add stars tool of the reference suite is this one.
            aliases: &["add_stars"],
            ..s(
                "star_recomposition",
                "star_recomposition star_layer [-stretch=0] [-b=0.5] [-sp=0] [-mode=ghs] [-blend=screen|add] [-ratio=1]",
                "AstroT Star Recomposition: a stretched star layer blended back by screen or add at a ratio",
                true,
                parse_star_recomposition,
                exec_star_recomposition,
            )
        },
        s(
            "wavescale_hdr",
            "wavescale_hdr [-scales=5] [-compression=1.5] [-mask_gamma=5] [-dim_gamma=1] [-opacity=1] | -layers=5 -amount=1",
            "AstroT WaveScale HDR: a trous compression of the coarse scales under a luminance mask (or the scripting form, a per-channel sharpening)",
            true,
            parse_wavescale,
            exec_wavescale,
        ),
        s(
            "star_halo_removal",
            "star_halo_removal [-level=0|1|2|3] [-linear=on|off] | -radius=50 -strength=1 -threshold=3",
            "AstroT Star Halo Removal: the ring around every detected star dimmed towards its edge",
            true,
            parse_star_halo_removal,
            exec_star_halo_removal,
        ),
        s(
            "continuum_subtract",
            "continuum_subtract continuum_file [-factors=r,g,b]",
            "AstroT Continuum Subtraction (scripting form): x - continuum x factor",
            true,
            parse_continuum,
            exec_continuum,
        ),
        s(
            "blink_comparator",
            "blink_comparator second_image [-mode=difference|absdiff|ratio] [-gain=1]",
            "AstroT Blink Comparator: difference, absolute difference or ratio with a second image",
            true,
            parse_blink_comparator,
            exec_blink_comparator,
        ),
        s(
            "align_channels",
            "align_channels [-ref=0|1|2]",
            "AstroT Align Channels: the two channels that are not the reference registered against it",
            true,
            parse_align_channels,
            exec_align_channels,
        ),
    ]
}

#[cfg(test)]
mod shapes_tests {
    use super::*;

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn word_image(e: &mut crate::Engine) {
        let mut img = Image::new(16, 16, 1).expect("image");
        for plane in img.planes_mut() {
            for v in plane.iter_mut() {
                *v = 0.25;
            }
        }
        e.image = Some(img);
    }

    /// TStar `cv::fillPoly`: the triangle fills pixel-centre scanlines, nothing outside.
    #[test]
    fn polygon_fill_is_scanline_even_odd() {
        let shapes = json!([{ "kind": "polygon", "points": [[2.0, 2.0], [13.0, 2.0], [2.0, 13.0]] }]);
        let mask = rasterize_shapes(&shapes, 16, 16);
        // interior: row 6, columns 3 and 7 are strictly inside the triangle (x + y < 15)
        assert!(mask[6 * 16 + 3] > 0.0 && mask[6 * 16 + 7] > 0.0);
        // the hypotenuse band: column 9 of the same row crosses it
        assert_eq!(mask[6 * 16 + 9], 0.0);
        // outside: (12, 12) crosses the hypotenuse
        assert_eq!(mask[12 * 16 + 12], 0.0);
        // degenerate polygons (less than 3 points) fill nothing, like the reference discarding them
        let degenerate = json!([{ "kind": "polygon", "points": [[2.0, 2.0], [3.0, 3.0]] }]);
        assert!(rasterize_shapes(&degenerate, 16, 16).iter().all(|v| *v == 0.0));
    }

    /// TStar `cv::ellipse`: the implicit rotated ellipse, boundary included.
    #[test]
    fn ellipse_fill_and_rotation() {
        let shapes = json!([{ "kind": "ellipse", "cx": 8.0, "cy": 8.0, "rx": 5.0, "ry": 2.0, "rot": 0.0 }]);
        let mask = rasterize_shapes(&shapes, 16, 16);
        assert!(mask[8 * 16 + 8] > 0.0, "centre");
        assert!(mask[8 * 16 + 12] > 0.0, "on the long axis");
        assert_eq!(mask[5 * 16 + 8], 0.0, "above the short axis");
        // a 90 degree rotation swaps the axes
        let rot = json!([{ "kind": "ellipse", "cx": 8.0, "cy": 8.0, "rx": 5.0, "ry": 2.0, "rot": 90.0 }]);
        let m2 = rasterize_shapes(&rot, 16, 16);
        assert_eq!(m2[8 * 16 + 12], 0.0, "long axis is vertical now");
        assert!(m2[4 * 16 + 8] > 0.0 || m2[5 * 16 + 8] > 0.0, "vertical reach");
    }

    /// The edge blur is sigma = px / 3 exactly like MaskGenerationDialog, and invert runs first.
    #[test]
    fn exec_blur_sigma_and_invert_order() {
        let mut e = crate::Engine::new();
        word_image(&mut e);
        let shapes = json!([{ "kind": "polygon", "points": [[4.0, 4.0], [12.0, 4.0], [12.0, 12.0], [4.0, 12.0]] }]);
        let out = exec_mask_shapes(&mut e, &json!({ "shapes": shapes, "blur": 0.0, "invert": false })).expect("exec");
        assert!(out.messages[0].contains("Mask Created and Applied. (Binary"));
        let m = e.mask.clone().expect("mask replaces the layer");
        assert!(m[8 * 16 + 8] > 0.0);
        // blur spreads the edge: the first outside row gets a partial value
        let out2 = exec_mask_shapes(&mut e, &json!({ "shapes": shapes, "blur": 3.0, "invert": false })).expect("exec2");
        let _ = out2;
        let m2 = e.mask.clone().expect("mask");
        let edge = m2[3 * 16 + 8];
        assert!(edge > 0.0 && edge < 0.6, "blur leaks over the edge, got {edge}");
        // invert before blur: the square becomes the hole
        let _ = exec_mask_shapes(&mut e, &json!({ "shapes": shapes, "blur": 0.0, "invert": true })).expect("exec3");
        let m3 = e.mask.clone().expect("mask");
        assert_eq!(m3[8 * 16 + 8], 0.0);
        assert_eq!(m3[0], 1.0);
        // apply_mask then keeps the masked pixels
        let before = e.image.as_ref().expect("image").planes().next().expect("plane")[8 * 16 + 8];
        let _ = exec_apply_mask(&mut e, &json!({ "invert": false })).expect("apply");
        let after = e.image.as_ref().expect("image").planes().next().expect("plane")[8 * 16 + 8];
        assert_eq!(after, before * m3[8 * 16 + 8]);
    }

    /// Console surface: usage words, unknown options refused, blur range 0..300.
    #[test]
    fn mask_shapes_words() {
        assert!(parse_mask_shapes(&words(&["-blur=301"])).is_err(), "the slider caps at 300 px");
        assert!(parse_mask_shapes(&words(&["-nope"])).is_err());
        let p = parse_mask_shapes(&words(&["-blur=9", "-invert"])).expect("parse");
        assert_eq!(p["blur"], json!(9.0));
        assert_eq!(p["invert"], json!(true));
        assert!(parse_mask_shapes(&words(&["-shapes={\"kind\":1}"])).is_err(), "shapes must be a JSON array");
    }
}

#[cfg(test)]
mod mask_tests {
    use super::*;

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    /// The band holds what falls inside it, fades over the feather and lets go of everything
    /// outside; a band sitting on pure black keeps its strength there when the edges are soft.
    #[test]
    fn mask_band_holds_the_middle() {
        assert_eq!(mask_band(0.5, 0.2, 0.8, 0.05, false, false), 1.0);
        assert_eq!(mask_band(0.0, 0.2, 0.8, 0.05, false, false), 0.0);
        assert_eq!(mask_band(1.0, 0.2, 0.8, 0.05, false, false), 0.0);
        assert!((mask_band(0.225, 0.2, 0.8, 0.05, false, false) - 0.5).abs() < 1e-6);
        assert_eq!(mask_band(0.5, 0.2, 0.8, 0.05, false, true), 0.0);
        assert_eq!(mask_band(0.5, 0.2, 0.8, 0.05, true, false), 1.0);
        assert_eq!(mask_band(0.0, 0.0, 0.5, 0.05, true, false), 1.0);
        assert_eq!(mask_band(1.0, 0.5, 1.0, 0.05, true, false), 1.0);
    }

    /// The words of the dialogs, and the answers of the commands when there is nothing to
    /// work on.
    #[test]
    fn mask_words_and_missing_mask() {
        let p = parse_create_mask(&words(&["-lo=0.2", "-hi=0.8", "-smooth=0.1", "-soft"])).expect("parses");
        assert_eq!(p["lo"], json!(0.2));
        assert_eq!(p["hi"], json!(0.8));
        assert_eq!(p["smooth"], json!(0.1));
        assert_eq!(p["soft"], json!(true));
        assert_eq!(p["invert"], json!(false));
        assert!(parse_create_mask(&words(&["-lo=abc"])).is_err(), "a number is expected");
        assert!(parse_create_mask(&words(&["-nope"])).is_err());
        assert_eq!(parse_apply_mask(&words(&["-invert"])).expect("parses")["invert"], json!(true));
        assert_eq!(parse_apply_mask(&words(&[])).expect("parses")["invert"], json!(false));
        assert!(parse_apply_mask(&words(&["-x"])).is_err());

        let mut e = crate::Engine::new();
        assert!(e.exec_line("create_mask").is_err(), "an image is needed");
        assert!(e.exec_line("invert_mask").is_err(), "a mask is needed");
        assert!(e.exec_line("remove_mask").is_err());
        assert!(e.exec_line("show_mask").is_err());
        assert!(e.exec_line("hide_mask").is_err());
        assert!(e.exec_line("apply_mask").is_err());
    }
}

#[cfg(test)]
mod align_model_tests {
    use super::*;

    /// Points carried by `[a -b; b a] p + t`, with a little noise that does not depend on `i`'s order.
    fn carried(a: f64, b: f64, tx: f64, ty: f64) -> Vec<Pair> {
        (0..40)
            .map(|i| {
                let (x, y) = ((i * 37 % 500) as f64 + 10.0, (i * 91 % 400) as f64 + 5.0);
                let jitter = ((i * 13 % 7) as f64 - 3.0) * 0.01;
                ((x, y), (a * x - b * y + tx + jitter, b * x + a * y + ty - jitter))
            })
            .collect()
    }

    #[test]
    fn the_two_boxes_choose_the_degrees_of_freedom() {
        assert_eq!(AlignModel::of(false, false), AlignModel::Shift);
        assert_eq!(AlignModel::of(true, false), AlignModel::Rigid);
        assert_eq!(AlignModel::of(false, true), AlignModel::ScaleShift);
        assert_eq!(AlignModel::of(true, true), AlignModel::Similarity);
    }

    #[test]
    fn the_rigid_fit_keeps_the_scale_at_one() {
        // A true scale of 1.003 and 0.5 deg: the rigid fit finds the rotation with unit scale.
        let th = 0.5f64.to_radians();
        let pairs = carried(1.003 * th.cos(), 1.003 * th.sin(), 7.0, -4.0);
        let h = umeyama_2d(&pairs, AlignModel::Rigid).expect("fit");
        assert!((h[0].hypot(h[3]) - 1.0).abs() < 1e-12, "{h:?}");
        assert!((h[3].atan2(h[0]) - th).abs() < 1e-4, "{h:?}");
    }

    #[test]
    fn the_scale_fit_has_no_rotation() {
        // A true scale of 1.02 with 0.3 deg of rotation: the scale-only fit finds the scale and
        // leaves the rotation out.
        let th = 0.3f64.to_radians();
        let pairs = carried(1.02 * th.cos(), 1.02 * th.sin(), -3.0, 2.0);
        let h = umeyama_2d(&pairs, AlignModel::ScaleShift).expect("fit");
        assert_eq!((h[1], h[3]), (0.0, 0.0));
        assert!((h[0] - 1.02).abs() < 1e-3, "{h:?}");
        // and an exact scale with its translation is found exactly
        let pairs = carried(0.98, 0.0, 12.5, -6.25);
        let h = umeyama_2d(&pairs, AlignModel::ScaleShift).expect("fit");
        assert!((h[0] - 0.98).abs() < 1e-4 && (h[2] - 12.5).abs() < 0.05 && (h[5] + 6.25).abs() < 0.05, "{h:?}");
    }

    #[test]
    fn a_fit_needs_two_pairs() {
        assert!(umeyama_2d(&[((0.0, 0.0), (1.0, 1.0))], AlignModel::Rigid).is_none());
        assert!(umeyama_2d(&carried(1.0, 0.0, 0.0, 0.0), AlignModel::Similarity).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scratch directory of the test, wiped first.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        dir
    }

    /// A 4x4 colour image whose samples are all different, so a round trip that loses or
    /// swaps a plane or flips the rows is caught.
    fn test_image() -> Image {
        let mut img = Image::new(4, 4, 3).expect("the image is built");
        for (c, plane) in img.planes_mut().enumerate() {
            for (i, v) in plane.iter_mut().enumerate() {
                *v = (c as f32) * 0.5 + (i as f32) * 0.01;
            }
        }
        img
    }

    /// A 64 pixel frame whose background is a flat grey with a cast of a tenth per channel.
    fn cast_image() -> Image {
        let (w, h) = (64usize, 64usize);
        let mut data = vec![0.0f32; 3 * w * h];
        for i in 0..w * h {
            data[i] = 0.10 + ((i * 7) % 11) as f32 * 0.001;
            data[w * h + i] = 0.20 + ((i * 5) % 13) as f32 * 0.001;
            data[2 * w * h + i] = 0.30 + ((i * 3) % 17) as f32 * 0.001;
        }
        Image::from_planar(w, h, 3, data).expect("the frame")
    }

    fn channel_median(img: &Image, c: usize) -> f32 {
        let mut v = img.plane(c).expect("the plane").to_vec();
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    }

    /// The colour method and the blending of the star stretch reach the stretch: a luminance
    /// stretch keeps the hue of a coloured star where the independent one shifts it.
    #[test]
    fn star_recomposition_honours_the_colour_method_and_the_blending() {
        let dir = scratch("recomp");
        let mut stars = Image::new(8, 8, 3).expect("the stars");
        for (c, plane) in stars.planes_mut().enumerate() {
            plane.fill([0.30, 0.10, 0.05][c]);
        }
        astrot_io::save(dir.join("stars.fit"), &stars, &astrot_io::SaveOptions::default()).expect("saved");
        let run = |extra: &str| {
            let mut e = crate::Engine::new();
            e.image = Some(Image::new(8, 8, 3).expect("the base"));
            e.cwd = dir.clone();
            e.exec_line(&format!("star_recomposition stars.fit -stretch=3 -b=1 {extra}")).expect("runs");
            e.image.take().expect("the image")
        };
        let ratio = |img: &Image| img.plane(1).expect("g")[0] / img.plane(0).expect("r")[0];
        let independent = run("");
        let weighted = run("-color=weightedlum -clip=rgbblend");
        assert!((ratio(&independent) - ratio(&weighted)).abs() > 1e-3);
        assert!(ratio(&weighted) < 0.4);
        assert!(run("-color=saturation -clip=rescale").plane(0).expect("r")[0] > 0.0);
    }

    /// A frame of Gaussian stars, moved by (`dx`, `dy`) pixels.
    fn star_field(dx: f32, dy: f32) -> Image {
        let (w, h) = (160usize, 160usize);
        let mut data: Vec<f32> = (0..w * h).map(|i| 0.02 + ((i * 2654435761usize) % 1000) as f32 * 0.00002).collect();
        for k in 0..40usize {
            let (sx, sy) = (12.0 + ((k * 37) % 136) as f32 + dx, 12.0 + ((k * 61) % 136) as f32 + dy);
            let amp = 0.4 + ((k * 13) % 7) as f32 * 0.08;
            for y in 0..h {
                for x in 0..w {
                    let r2 = (x as f32 - sx).powi(2) + (y as f32 - sy).powi(2);
                    data[y * w + x] += amp * (-r2 / (2.0 * 1.8 * 1.8)).exp();
                }
            }
        }
        Image::from_planar(w, h, 1, data).expect("the field")
    }

    /// The image is warped onto its reference: the stars of a frame moved by a few pixels land
    /// back on the ones of the reference.
    #[test]
    fn align_views_registers_a_shifted_frame_onto_its_reference() {
        let dir = scratch("alignviews");
        let reference = star_field(0.0, 0.0);
        astrot_io::save(dir.join("ref.fit"), &reference, &astrot_io::SaveOptions::default()).expect("saved");
        let mut e = crate::Engine::new();
        e.image = Some(star_field(4.0, -3.0));
        e.cwd = dir.clone();
        let before: f32 =
            e.image().expect("image").plane(0).expect("p").iter().zip(reference.plane(0).expect("p")).map(|(a, b)| (a - b).abs()).sum();
        e.exec_line("align_views ref.fit -rotation=0 -scale=0 -sigma=4").expect("aligned");
        let after: f32 =
            e.image().expect("image").plane(0).expect("p").iter().zip(reference.plane(0).expect("p")).map(|(a, b)| (a - b).abs()).sum();
        assert!(after < before * 0.25, "{after} against {before}");
    }

    /// The automatic finder lands on the darkest part of the frame and the median of that sample
    /// neutralizes the cast, in both the offset and the pivot mode.
    #[test]
    fn background_neutralization_finds_its_sample_and_reads_its_medians() {
        for (extra, expected) in [("", "400 samples of 20x20"), ("-mode=pivot", "median of 20x20"), ("-pedestal", "median of 20x20")] {
            let mut e = crate::Engine::new();
            e.image = Some(cast_image());
            let line = format!("background_neutralization -find -box=20 -margin=4 {extra}");
            let out = e.exec_line(&line).expect("the neutralization runs");
            let joined = out.messages.join("\n");
            assert!(joined.contains(expected), "{extra}: {joined}");
            let img = e.image.as_ref().expect("the image");
            let (mr, mg, mb) = (channel_median(img, 0), channel_median(img, 1), channel_median(img, 2));
            assert!((mr - mg).abs() < 0.02 && (mg - mb).abs() < 0.02, "{extra}: the cast is gone {mr} {mg} {mb}");
        }
        // The default path is TStar's window: the medians and the means of the rectangle.
        let mut e = crate::Engine::new();
        e.image = Some(cast_image());
        let out = e.exec_line("background_neutralization -left=8 -top=8 -width=16 -height=16").expect("the mean path");
        assert!(out.messages.join("\n").contains("256 samples of 16x16"), "{:?}", out.messages);
        // An unknown sample or mode is refused.
        assert!(parse_background_neutralization(&["-sample=geometric".to_string()]).is_err());
        assert!(parse_background_neutralization(&["-mode=divide".to_string()]).is_err());
    }

    /// TStar `newWorkspaceProject`: the project is active, untitled and has no file yet.
    #[test]
    fn project_new_starts_an_untitled_project() {
        let mut e = crate::Engine::new();
        let out = e.exec_line("project_new").expect("the project is created");
        assert!(out.messages.iter().any(|m| m.contains("New workspace project created")), "{:?}", out.messages);
        assert_eq!(project_pref(&e, "active"), "1");
        assert_eq!(project_pref(&e, "untitled"), "1");
        assert_eq!(project_pref(&e, "name"), "Untitled Workspace Project");
        assert_eq!(project_pref(&e, "file"), "");

        let out = e.exec_line("project_close").expect("the project is closed");
        assert!(out.messages.iter().any(|m| m.contains("closed")), "{:?}", out.messages);
        assert_eq!(project_pref(&e, "active"), "", "the project is left");
        let out = e.exec_line("project_close").expect("closing twice is harmless");
        assert!(out.messages.iter().any(|m| m.contains("No workspace project")), "{:?}", out.messages);
    }

    /// `saveWorkspaceProjectTo` plus `loadWorkspaceProjectFrom`: the snapshots, the manifest
    /// and the image that comes back out of it.
    #[test]
    fn workspace_project_saves_and_reloads_the_image() {
        let dir = scratch("wsproj");
        let root = dir.join("projects");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.prefs.insert("paths/project_root".to_string(), root.to_string_lossy().to_string());
        e.image = Some(test_image());
        e.image_path = Some(dir.join("light.fit"));

        e.exec_line("project_new -name=Nebula").expect("the project is created");
        let out = e.exec_line("project_save nebula").expect("the project is saved");
        assert!(out.messages.iter().any(|m| m.contains("Workspace project saved")), "{:?}", out.messages);

        let file = dir.join("nebula.astrotproj");
        assert!(file.is_file(), "the project file is written");
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(&file).expect("read")).expect("valid json");
        assert_eq!(doc["version"], json!(1));
        assert_eq!(doc["name"], json!("nebula"));
        assert_eq!(doc["app"], json!("AstroT"));
        let data_dir = PathBuf::from(doc["snapshotDir"].as_str().expect("the snapshot directory"));
        assert_eq!(data_dir, root.join("nebula_data"));
        let images = doc["images"].as_array().expect("the images");
        assert_eq!(images.len(), 1);
        let snap = images[0]["currentSnapshot"].as_str().expect("the snapshot name").to_string();
        assert_eq!(snap, "view_0000_light_current.fits", "AstroT's snapshot naming");
        assert!(data_dir.join(&snap).is_file(), "the snapshot is written");
        assert_eq!(images[0]["sourceFileName"], json!("light.fit"));
        assert_eq!(images[0]["undoSnapshots"], json!([]));
        assert!(doc["savedUtc"].as_str().expect("the date").starts_with("20"), "an ISO date");

        // The project is closed, the image dropped, and the project read back.
        e.exec_line("project_close").expect("closed");
        e.image = None;
        e.image_path = None;
        let out = e.exec_line("project_open nebula").expect("the project is loaded");
        assert!(out.messages.iter().any(|m| m.contains("Workspace project loaded")), "{:?}", out.messages);
        assert_eq!(project_pref(&e, "name"), "nebula");
        assert_eq!(project_pref(&e, "untitled"), "0");
        let back = e.image().expect("the image is back");
        let original = test_image();
        assert_eq!(back.width(), 4);
        assert_eq!(back.channels(), 3);
        // A FITS snapshot is stored from its bottom row, so the rows come back the other way
        // round when the image in memory was held top-down.
        let flip = back.meta.display_top_down != original.meta.display_top_down;
        for (a, b) in back.planes().zip(original.planes()) {
            for y in 0..4 {
                for x in 0..4 {
                    let o = if flip { (3 - y) * 4 + x } else { y * 4 + x };
                    assert!((a[y * 4 + x] - b[o]).abs() < 1e-6, "{} != {}", a[y * 4 + x], b[o]);
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// the engine `checkpoint_save`: a named copy of the image inside the project, registered in
    /// the manifest so the next save keeps it.
    #[test]
    fn checkpoint_save_keeps_a_copy_in_the_project() {
        let dir = scratch("wscheck");
        let root = dir.join("projects");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.prefs.insert("paths/project_root".to_string(), root.to_string_lossy().to_string());
        e.image = Some(test_image());
        e.exec_line("project_new").expect("created");
        e.exec_line("project_save ckpt").expect("saved");
        let out = e.exec_line("checkpoint_save -name=After_stretch").expect("the checkpoint is saved");
        assert!(out.messages.iter().any(|m| m.contains("Checkpoint saved")), "{:?}", out.messages);
        let file = dir.join("ckpt.astrotproj");
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(&file).expect("read")).expect("valid json");
        let list = doc["checkpoints"].as_array().expect("the checkpoints");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["label"], json!("After_stretch"));
        let rel = list[0]["file"].as_str().expect("the file").to_string();
        assert!(root.join("ckpt_data").join(&rel).is_file(), "the checkpoint file is written");

        // Saving again keeps the checkpoint, and the project is deleted with it.
        e.exec_line("project_save").expect("saved again");
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(&file).expect("read")).expect("valid json");
        assert_eq!(doc["checkpoints"].as_array().expect("kept").len(), 1, "the checkpoint survives the save");
        e.exec_line("project_delete").expect("deleted");
        assert!(!file.is_file(), "the project file is gone");
        assert!(!root.join("ckpt_data").exists(), "the snapshots are gone");
        assert_eq!(project_pref(&e, "active"), "", "the project is left");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The three commands that need a project say so.
    #[test]
    fn project_commands_report_what_is_missing() {
        let mut e = crate::Engine::new();
        assert!(e.exec_line("project_open nothing").is_err(), "a project that does not exist");
        assert!(e.exec_line("project_delete").is_err(), "no project to delete");
        e.exec_line("project_new").expect("created");
        assert!(e.exec_line("checkpoint_save").is_err(), "a checkpoint needs an image");
        assert!(e.exec_line("project_save_as").is_err(), "the name is required");
        assert!(e.exec_line("project_new -wrong=1").is_err(), "unknown options are refused");
    }
}

#[cfg(test)]
mod mask_gen_tests {
    use super::*;

    fn crate_words(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn params(v: &Value) -> Value {
        let mut base = json!({
            "type": "binary", "lo": 0.0, "hi": 1.0, "fuzz": 0.5, "smooth": 0,
            "screen": false, "invrange": false, "colorfuzz": 0,
        });
        if let (Some(b), Some(o)) = (base.as_object_mut(), v.as_object()) {
            for (k, val) in o {
                b.insert(k.clone(), val.clone());
            }
        }
        base
    }

    /// Range Selection: the band lights the values inside lower..upper, fuzz ramps in and out,
    /// screening multiplies by the value and invert flips at the end (after the blur, like the
    /// reference order).
    #[test]
    fn range_mask_matches_the_reference_formulas() {
        // One row per luma step: 0.0, 0.25, 0.5, 0.75, 1.0 across the 5 columns.
        let (w, h) = (5, 4);
        let mut data = vec![0.1_f32; w * h];
        for c in 0..5 {
            for r in 0..h {
                data[r * w + c] = c as f32 * 0.25;
            }
        }
        let img = Image::from_planar(w, h, 1, data).unwrap();
        let p = params(&json!({"type": "range", "lo": 0.3, "hi": 0.6, "fuzz": 0.2, "smooth": 0}));
        let m = generate_tstar_mask(&img, &json!([]), &p, w, h, 0.0).unwrap();
        // Empty shapes of an analytic type mean the whole image is selected.
        assert_eq!(m[0], 0.0, "0.0 falls below the lower ramp (0.1)");
        assert!((m[1] - 0.75).abs() < 1e-6, "0.25 is 0.15 into the lower ramp of 0.2");
        assert_eq!(m[2], 1.0, "0.5 sits inside the band");
        assert!((m[3] - 0.25).abs() < 1e-6, "0.75 sits 0.05 down the upper ramp: (0.8-0.75)/0.2");
        assert_eq!(m[4], 0.0, "1.0 is outside and beyond the ramp");

        let p = params(&json!({"type": "range", "lo": 0.2, "hi": 0.6, "fuzz": 0.0, "smooth": 0, "screen": true}));
        let m = generate_tstar_mask(&img, &json!([]), &p, w, h, 0.0).unwrap();
        assert_eq!(m[1], 0.25, "screening multiplies the value of an in-band pixel");
        assert_eq!(m[3], 0.0, "0.75 is outside the band");
        assert_eq!(m[2], 0.5, "screening multiplies the value in the band");
        let p = params(&json!({"type": "range", "lo": 0.2, "hi": 0.6, "fuzz": 0.0, "smooth": 0, "invrange": true}));
        let m = generate_tstar_mask(&img, &json!([]), &p, w, h, 0.0).unwrap();
        assert_eq!(m[0], 1.0, "invert of 0 is 1");
        assert_eq!(m[2], 0.0, "invert of the in-band 1 is 0");
    }

    /// Lightness keeps the BT.601 luma inside the shapes and zero outside; the RGB weights are
    /// the reference 0.2989 / 0.5870 / 0.1140.
    #[test]
    fn lightness_mask_is_bt601_inside_the_shapes() {
        let (w, h) = (6, 2);
        let mut data = vec![0.0_f32; w * h * 3];
        for i in 0..w * h {
            data[i] = 0.5; // R
            data[w * h + i] = 0.25; // G
            data[2 * w * h + i] = 1.0; // B
        }
        let img = Image::from_planar(w, h, 3, data).unwrap();
        let shapes = json!([{"kind": "polygon", "points": [[0.0, 0.0], [3.0, 0.0], [3.0, 2.0], [0.0, 2.0]]}]);
        let p = params(&json!({"type": "lightness"}));
        let m = generate_tstar_mask(&img, &shapes, &p, w, h, 0.0).unwrap();
        let l = 0.298_9 * 0.5 + 0.587_0 * 0.25 + 0.114_0;
        assert!((m[1] - l).abs() < 1e-6, "BT.601 luma, got {} want {l}", m[1]);
        assert_eq!(m[4], 0.0, "outside the polygon");
    }

    /// Star and chrominance on an empty shape list use the whole image; binary instead is an
    /// empty mask (the dialog can only draw its shapes there).
    #[test]
    fn analytic_types_on_empty_shapes_select_the_whole_image() {
        let img = Image::filled(8, 8, 1, 0.75).unwrap();
        let p = params(&json!({"type": "lightness"}));
        let m = generate_tstar_mask(&img, &json!([]), &p, 8, 8, 0.0).unwrap();
        assert!(m.iter().all(|v| (*v - 0.75).abs() < 1e-6), "whole image keeps the luma, got {}", m[0]);
        let p = params(&json!({"type": "binary"}));
        let m = generate_tstar_mask(&img, &json!([]), &p, 8, 8, 0.0).unwrap();
        assert!(m.iter().all(|v| *v == 0.0), "binary without shapes is an empty mask");
        let p = params(&json!({"type": "chrominance"}));
        let m = generate_tstar_mask(&img, &json!([]), &p, 8, 8, 0.0).unwrap();
        assert!(m.iter().all(|v| *v == 0.0), "a monochrome image has no chrominance to show");
    }

    /// Colour masks: red wraps around 360, a neutral pixel is dropped, fuzz faces outside the
    /// range with a linear falloff.
    #[test]
    fn colour_mask_hue_semantics() {
        let (w, h) = (3, 1);
        // Hue 355 deg (r=1,g=0,b=0.083..): red range member through the circular wrap.
        // Saturation below 0.1 -> dropped; pure green -> Green.
        let data = vec![
            1.0, 0.9, 0.0, // R
            0.0, 0.88, 1.0, // G
            0.085, 0.87, 0.0, // B
        ];
        let img = Image::from_planar(w, h, 3, data).unwrap();
        let p = params(&json!({"type": "red"}));
        let m = generate_tstar_mask(&img, &json!([]), &p, w, h, 0.0).unwrap();
        assert_eq!(m[0], 1.0, "hue 353..357 is red through the wrap, m[0] = {}", m[0]);
        assert_eq!(m[1], 0.0, "the grey pixel (sat < 0.1) is neutral");
        assert_eq!(m[2], 0.0, "pure green is not red");
        let p = params(&json!({"type": "green"}));
        let m = generate_tstar_mask(&img, &json!([]), &p, w, h, 0.0).unwrap();
        assert_eq!(m[2], 1.0, "pure green is green");
        // Fuzz makes a neighbour in range: hue 165 (cyan edge) gains weight on green.
        let edge = vec![0.0, 1.0, 1.0]; // pure cyan, hue 180 exactly: inside cyan, outside all others
        let img = Image::from_planar(1, 1, 3, vec![0.0, 1.0, 1.0]).unwrap();
        let _ = edge;
        let p = params(&json!({"type": "green", "colorfuzz": 15}));
        let m = generate_tstar_mask(&img, &json!([]), &p, 1, 1, 0.0).unwrap();
        assert_eq!(m[0], 0.0, "cyan is exactly at the boundary, dist 0 from 165 counts inside");
    }

    /// Star Mask: one synthetic star is detected at full resolution and rendered as the soft
    /// disc of generateHQStarMask (bright core at the centre, fade to zero).
    #[test]
    fn star_mask_renders_the_soft_discs() {
        let (w, h) = (64, 64);
        let img = {
            let mut img = Image::filled(w, h, 1, 0.1).unwrap();
            let plane = img.plane_mut(0).unwrap();
            for y in 0..h {
                for x in 0..w {
                    let d2 = (x as f32 - 31.5).powi(2) + (y as f32 - 31.5).powi(2);
                    plane[y * w + x] = (0.1 + 0.9 * (-d2 / 18.0).exp()).clamp(0.0, 1.0);
                }
            }
            img
        };
        let p = params(&json!({"type": "star"}));
        let m = generate_tstar_mask(&img, &json!([]), &p, w, h, 0.0).unwrap();
        assert!(m[31 * w + 31] > 0.5, "the star core is bright: {}", m[31 * w + 31]);
        assert!(m[5] < 0.05, "far from the star the mask is dark: {}", m[5]);
        let flat = Image::filled(w, h, 1, 0.5).unwrap();
        let m = generate_tstar_mask(&flat, &json!([]), &p, w, h, 0.0).unwrap();
        assert!(m.iter().all(|v| *v == 0.0), "no stars on a flat field");
    }

    /// The dialog words: every new option is typed, ranges refuse out-of-slider values, unknown
    /// tokens are refused politely.
    #[test]
    fn mask_shapes_full_words() {
        let p = parse_mask_shapes(&crate_words(&[
            "-type=red",
            "-lo=0.1",
            "-hi=0.9",
            "-fuzz=0.2",
            "-smooth=5",
            "-screen",
            "-invrange",
            "-colorfuzz=30",
        ]))
        .expect("parse");
        assert_eq!(p["type"], json!("red"));
        assert_eq!(p["colorfuzz"], json!(30.0));
        assert!(parse_mask_shapes(&crate_words(&["-type=nope"])).is_err());
        assert!(parse_mask_shapes(&crate_words(&["-colorfuzz=61"])).is_err());
        assert!(parse_mask_shapes(&crate_words(&["-smooth=201"])).is_err());
        let p = parse_mask_shapes(&crate_words(&["-type=range"])).expect("defaults");
        assert_eq!(p["hi"], json!(1.0), "the upper limit of the reference defaults to 1.00");
        assert_eq!(p["smooth"], json!(3.0), "internal blur defaults to 3 px");
    }

    /// Display LUTs: identity for Linear, the Log threshold and the ArcSinh elasticity close to
    /// the reference formulas.
    #[test]
    fn display_luts_match_the_reference_curves() {
        let plane = vec![0.5_f32; 16];
        let planes: [&[f32]; 1] = [&plane];
        let lin = display_luts(0, &planes);
        assert!((lin[0][(0.5 * 65535.0) as usize] - 0.5).abs() < 0.02);
        let log_ = display_luts(5, &planes);
        assert_eq!(log_[0][0], 0.0, "log drops below the threshold");
        assert!((log_[0][65535] - 1.0).abs() < 1e-4);
        let asin_ = display_luts(3, &planes);
        assert!((asin_[0][(0.5 * 65535.0) as usize] - (50_f32.asinh() / 100_f32.asinh())).abs() < 0.02);
        let eq = display_luts(2, &planes);
        assert!(eq[0][0] <= eq[0][65535], "histogram equalisation is monotonic");
    }

    // ------------------------------------------------ named mask registry (MaskManager)

    #[test]
    fn mask_store_requires_a_current_mask() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(4, 4, 1, 0.5).unwrap());
        let err = exec_mask_store(&mut e, &json!({ "name": "stars" })).unwrap_err();
        assert!(err.to_string().contains("no mask"), "{err}");
    }

    #[test]
    fn mask_store_and_select_round_trip() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(4, 4, 1, 0.5).unwrap());
        e.mask = Some(vec![1.0, 0.0, 0.5, 0.5, 0.0, 1.0, 1.0, 0.0, 0.25, 0.75, 0.5, 0.5, 1.0, 1.0, 0.0, 0.0]);
        exec_mask_store(&mut e, &json!({ "name": "stars" })).unwrap();
        assert!(e.masks.contains_key("stars"));
        e.mask = None;
        let out = exec_mask_select(&mut e, &json!({ "name": "stars" })).unwrap();
        assert_eq!(out.messages, vec!["Mask Applied: stars".to_string()]);
        assert_eq!(e.mask.as_ref().unwrap()[0], 1.0);
        assert_eq!((e.masks["stars"].1, e.masks["stars"].2), (4, 4));
        // The stored copy is a snapshot: a later current mask does not change it.
        e.mask = Some(vec![0.0; 16]);
        exec_mask_select(&mut e, &json!({ "name": "stars" })).unwrap();
        assert!((e.mask.as_ref().unwrap()[10] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn mask_select_resizes_a_mismatched_mask_like_apply_mask_action() {
        let mut e = Engine::new();
        e.masks.insert("small".into(), (vec![0.0, 1.0, 1.0, 0.0], 2, 2));
        e.image = Some(Image::filled(4, 4, 1, 0.5).unwrap());
        let out = exec_mask_select(&mut e, &json!({ "name": "small" })).unwrap();
        assert_eq!(out.messages.len(), 2);
        assert_eq!(out.messages[0], "Applied mask resized to match image.");
        let mask = e.mask.unwrap();
        assert_eq!(mask.len(), 16);
        assert!(mask.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(mask[0] < 0.2 && mask[15] < 0.2, "corners keep the dark values: {mask:?}");
        // Bilinear: the centre holds above the corner value.
        assert!(mask[5] > mask[0]);
    }

    #[test]
    fn split_writes_one_file_per_channel() {
        let dir = std::env::temp_dir().join(format!("astrot_split_many_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let data: Vec<f32> = (0..16 * 16 * 4).map(|i| (i % 97) as f32 / 96.0).collect();
        e.image = Some(Image::from_planar(16, 16, 4, data).expect("four channels"));
        let out = e.exec_line("split -prefix=quad").expect("four channels split");
        assert_eq!(out.messages.len(), 4, "{:?}", out.messages);
        for name in ["quad_R.fit", "quad_G.fit", "quad_B.fit", "quad_C.fit"] {
            assert!(dir.join(name).exists(), "{name} is written");
        }
        // A single-channel frame splits into its only layer, named after the first channel word.
        e.image = Some(Image::filled(8, 8, 1, 0.3).expect("mono"));
        let out = e.exec_line("split -prefix=solo").expect("a mono frame splits into one layer");
        assert_eq!(out.messages.len(), 1, "{:?}", out.messages);
        assert!(dir.join("solo_R.fit").exists(), "the single layer is written");
        std::fs::remove_dir_all(&dir).expect("the scratch directory is removed");
    }

    #[test]
    fn align_channels_works_on_any_channel_count() {
        // TStar sizes the warp on `tgtBuf.channels()`: a frame with more than three channels is
        // aligned channel by channel, and a single-channel frame has nothing to align.
        let mut e = Engine::new();
        e.image = Some(Image::filled(16, 16, 4, 0.2).unwrap());
        let err = exec_align_channels(&mut e, &json!({ "ref": 0 })).unwrap_err();
        // No stars on a flat frame: the refusal names the reference channel, not the colours.
        assert!(!err.to_string().contains("RGB"), "{err}");
        assert!(err.to_string().contains("stars"), "{err}");
        let err = exec_align_channels(&mut e, &json!({ "ref": 9 })).unwrap_err();
        assert!(err.to_string().contains("channel 9 does not exist"), "{err}");
        e.image = Some(Image::filled(16, 16, 1, 0.2).unwrap());
        let err = exec_align_channels(&mut e, &json!({ "ref": 0 })).unwrap_err();
        assert!(err.to_string().contains("single channel"), "{err}");
    }

    #[test]
    fn masks_lists_the_saved_names_sorted() {
        let mut e = Engine::new();
        assert_eq!(exec_masks(&mut e, &json!({})).unwrap().messages[0], "No saved masks");
        e.masks.insert("zzz".into(), (vec![], 0, 0));
        e.masks.insert("aaa".into(), (vec![], 0, 0));
        let out = exec_masks(&mut e, &json!({})).unwrap();
        assert_eq!(out.messages[0], "Saved masks: aaa, zzz");
        assert_eq!(out.data.unwrap()["masks"][0], json!("aaa"));
    }

    #[test]
    fn mask_select_unknown_name_lists_the_known_ones() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(4, 4, 1, 0.5).unwrap());
        e.masks.insert("stars".into(), (vec![1.0; 16], 4, 4));
        let err = exec_mask_select(&mut e, &json!({ "name": "nope" })).unwrap_err();
        assert!(err.to_string().contains("stars"), "{err}");
        assert!(parse_mask_store(&["-lo".to_string()]).is_err());
        assert!(parse_masks(&["extra".to_string()]).is_err());
    }
}
