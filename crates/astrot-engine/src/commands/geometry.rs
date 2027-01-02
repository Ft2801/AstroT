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
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Rect, Result};
use astrot_ops::Interpolation;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, engine_to_tstar, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum Frame {
    /// The engine display frame (bottom-up rows).
    BottomUp,
    /// the viewer frame (row 0 = first stored row, on top).
    #[default]
    TopDown,
}

#[derive(Debug, Serialize, Deserialize)]
struct CropCmd {
    #[serde(default)]
    x: usize,
    #[serde(default)]
    y: usize,
    #[serde(default)]
    w: usize,
    #[serde(default)]
    h: usize,
    #[serde(default)]
    frame: Frame,
    /// `crop` without coordinates: the engine crops to the selection.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    selection: bool,
}

fn parse_crop(args: &[String]) -> Result<Value> {
    // `-mask` is not one of the mask-aware commands: the reference rejects it as an argument.
    for a in args {
        let key = a.split('=').next().unwrap_or(a);
        if a.starts_with('-') && key != "-frame" {
            return Err(Error::param("crop", format!("Unknown parameter {a}, aborting.")));
        }
    }
    let pos = words::positionals(args);
    if pos.is_empty() {
        return ser(&CropCmd { x: 0, y: 0, w: 0, h: 0, frame: Frame::BottomUp, selection: true });
    }
    let [x, y, w, h] = pos.as_slice() else { return Err(words::usage_err("crop x y width height [-frame=bottomup|topdown]")) };
    let c = CropCmd {
        x: words::uint(x, "x")? as usize,
        y: words::uint(y, "y")? as usize,
        w: words::uint(w, "width")? as usize,
        h: words::uint(h, "height")? as usize,
        frame: match words::opt(args, "frame").map(str::to_ascii_lowercase).as_deref() {
            None | Some("bottomup") => Frame::BottomUp,
            Some("topdown") => Frame::TopDown,
            Some(other) => return Err(Error::param("frame", format!("unknown frame {other} (bottomup|topdown)"))),
        },
        selection: false,
    };
    if c.w == 0 || c.h == 0 {
        return Err(Error::param("crop", "width and height must be > 0"));
    }
    ser(&c)
}

/// The engine X-Trans patterns (`filter_pattern` in `demosaicing.c`).
pub(crate) const XTRANS: [&str; 4] = [
    "GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG",
    "RBGBRGGGRGGBGGBGGRBRGRBGGGBGGRGGRGGB",
    "GRGGBGBGBRGRGRGGBGGBGGRGRGRBGBGBGGRG",
    "GBGGRGRGRBGBGBGGRGGRGGBGBGBRGRGRGGBG",
];

/// The engine `crop()` on a CFA image rounds the area in its own frame (ROW-002): Bayer images to
/// even x, y, width and height, X-Trans images to multiples of 6, width and height at least 2.
pub(super) fn plan_cfa_crop_area(img: &astrot_core::Image, a: [usize; 4]) -> [usize; 4] {
    let Some(b) = img.meta.get_str("BAYERPAT").map(str::trim_end) else { return a };
    let bayer = ["RGGB", "BGGR", "GBRG", "GRBG"].iter().any(|p| p.eq_ignore_ascii_case(b));
    let xtrans = XTRANS.iter().any(|p| p.eq_ignore_ascii_case(b));
    let [mut x, mut y, mut w, mut h] = a;
    if bayer {
        x &= !1;
        y &= !1;
        w &= !1;
        h &= !1;
    } else if xtrans {
        x -= x % 6;
        y -= y % 6;
        w -= w % 6;
        h -= h % 6;
    } else {
        return a;
    }
    [x, y, w.max(2), h.max(2)]
}

/// Crop with the engine's semantics in the engine frame (CFA rounding included); returns the area
/// actually used, in the requested frame.
pub(super) fn crop_image(img: &astrot_core::Image, c: [usize; 4], plan_frame: bool) -> Result<(astrot_core::Image, [usize; 4])> {
    let [x, y, w, h] = c;
    if x + w > img.width() || y + h > img.height() {
        return Err(Error::param("crop", "crop: invalid area (exceeds the image)"));
    }
    let a = if plan_frame { plan_cfa_crop_area(img, c) } else { c };
    let [x, y, w, h] = a;
    if x + w > img.width() || y + h > img.height() {
        return Err(Error::param("crop", "crop: invalid area (exceeds the image)"));
    }
    let row = if plan_frame { engine_to_tstar(img, y, h)? } else { y };
    let mut out = astrot_ops::crop(img, Rect::new(x, row, w, h))?;
    // The world coordinates follow the first row and column kept, in the rows as stored.
    astrot_core::wcs::remap_pixels(&mut out.meta, [1.0, 0.0, 0.0, 1.0], [-(x as f64), -(row as f64)]);
    super::cfa::move_bayer(&mut out, super::cfa::validated_bayer(img), img.height(), |cx, cy| (cx + x, cy + row));
    Ok((out, a))
}

fn parse_autocrop(args: &[String]) -> Result<Value> {
    let mut margin = 0;
    for a in args {
        if let Some(v) = a.strip_prefix("-margin=") {
            margin = words::uint(v, "margin")?;
        } else {
            return Err(Error::param("autocrop", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "margin": margin }))
}

/// Crop a stack to the largest rectangle that holds data on every side: the empty borders that
/// frames which did not cover the whole canvas leave (zero or not a number, connected to the
/// edge) are cut away, `margin` more pixels on every side. The astrometric solution follows.
fn exec_autocrop(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let margin = p.get("margin").and_then(Value::as_u64).unwrap_or(0) as usize;
    let img = e.image()?;
    let (iw, ih) = (img.width(), img.height());
    let Some(r) = astrot_ops::autocrop::covered_rect(img, margin) else {
        return Ok(Outcome::msg(format!("Autocrop: no empty border to remove ({iw}x{ih} kept)")));
    };
    let area = [r.x, r.y, r.width, r.height];
    let (out, [x, y, w, h]) = crop_image(img, area, false)?;
    let mask = match &e.mask {
        Some(mask) if mask.len() == iw * ih => {
            let mut frame = Image::from_samples(iw, ih, 1, mask.clone())?;
            frame.meta = img.meta.clone();
            Some(crop_image(&frame, area, false)?.0.into_samples())
        }
        _ => None,
    };
    e.mask = mask;
    e.image = Some(out);
    Ok(Outcome::msg(format!("Autocrop: {iw}x{ih} -> {w}x{h} (x={x}, y={y} from the top)")))
}

/// The engine `process_crop`: a selection (`boxselect`) takes precedence over the coordinates.
fn exec_crop(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let c: CropCmd = de(p)?;
    let plan_frame = c.frame == Frame::BottomUp;
    let area = match e.selection.filter(|s| plan_frame && s.w > 0 && s.h > 0) {
        Some(s) => [s.x, s.y, s.w, s.h],
        None if c.selection => return Err(Error::param("crop", "Crop: select a region or provide x, y, width, height")),
        None => [c.x, c.y, c.w, c.h],
    };
    let (out, [x, y, w, h]) = crop_image(e.image()?, area, plan_frame)?;
    e.image = Some(out);
    Ok(Outcome::msg(format!("Crop (x={x}, y={y}, w={w}, h={h})")))
}

#[derive(Debug, Serialize, Deserialize)]
struct CropRotateCmd {
    #[serde(default)]
    left: i64,
    #[serde(default)]
    top: i64,
    #[serde(default)]
    width: i64,
    #[serde(default)]
    height: i64,
    #[serde(default)]
    angle: f64,
    /// The rectangle itself is turned by `angle` (the crop tool of the viewer) instead of the
    /// cropped image being rotated afterwards.
    #[serde(default)]
    rotated: bool,
    /// The ratio the rectangle keeps while it is drawn: `-1` free, else width over height.
    #[serde(default = "free_aspect")]
    aspect: String,
    /// The crop of the viewer as the reference's `getCropState` gives it: the centre of the turned
    /// rectangle and its size, in the pixels of the frame as it is shown (row 0 at the top).
    #[serde(default)]
    cx: Option<f64>,
    #[serde(default)]
    cy: Option<f64>,
    #[serde(default)]
    crop_w: Option<f64>,
    #[serde(default)]
    crop_h: Option<f64>,
}

fn free_aspect() -> String {
    "-1".to_string()
}

/// The world coordinates `ImageBuffer::cropRotated` gives the cut frame, in double from the
/// float cosine and sine of the pixels: the reference pixel turned about the centre of the
/// rectangle, `CD = CD R(theta)`.
fn crop_rotated_wcs(img: &mut Image, cx: f64, cy: f64, crop_w: f64, crop_h: f64, angle: f64) {
    let theta = angle as f32 * std::f32::consts::PI / 180.0;
    let (mut ct, mut st) = (f64::from(theta.cos()), f64::from(theta.sin()));
    if angle % 90.0 == 0.0 {
        (ct, st) = (ct.round(), st.round());
    }
    let (half_w, half_h) = (f64::from(crop_w as f32 / 2.0), f64::from(crop_h as f32 / 2.0));
    let (cx, cy) = (f64::from(cx as f32), f64::from(cy as f32));
    // A pixel `p` (one based) lands at `R (p - 1/2 - c) + half + 1/2`, `R` the turn of the frame.
    let m = [ct, st, -st, ct];
    let t = [half_w + 0.5 - (ct * (cx + 0.5) + st * (cy + 0.5)), half_h + 0.5 - (-st * (cx + 0.5) + ct * (cy + 0.5))];
    astrot_core::wcs::remap_pixels(&mut img.meta, m, t);
}

/// `CropRotate` (`JSCropRotateProcess`): every parameter is optional.
fn parse_crop_rotate(args: &[String]) -> Result<Value> {
    let int = |name: &str| -> Result<i64> {
        match words::opt(args, name) {
            Some(v) => Ok(words::num(v, name)?.round() as i64),
            None => Ok(0),
        }
    };
    let angle = match words::opt(args, "angle") {
        Some(v) => words::num(v, "angle")?,
        None => 0.0,
    };
    let rotated = args.iter().any(|a| a == "-rotated") || words::opt(args, "rotated").is_some_and(|v| v == "1" || v == "true");
    let aspect = words::opt(args, "aspect").map_or_else(free_aspect, str::to_string);
    let (width, height) = (int("width")?, int("height")?);
    if (width > 0) != (height > 0) {
        return Err(Error::param("crop_rotate", "-width and -height go together"));
    }
    ser(&CropRotateCmd {
        left: int("left")?,
        top: int("top")?,
        width,
        height,
        angle,
        rotated,
        aspect,
        cx: None,
        cy: None,
        crop_w: None,
        crop_h: None,
    })
}

/// The crop is applied first, and only when the rectangle has an area; the rotation then takes
/// an angle in degrees, ignored below a thousandth (the scripting process) and again below a
/// tenth (`ImageBuffer::rotate` itself).
fn exec_crop_rotate(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let c: CropRotateCmd = de(p)?;
    // `-left -top -width -height -angle` also name the frame as it is shown.
    let centred = c.cx.is_some() && c.cy.is_some() && c.crop_w.is_some() && c.crop_h.is_some();
    if !centred && !e.image()?.meta.display_top_down {
        let mut mask = e.mask.take();
        let view = super::top_down::enter(e.image_mut()?, mask.as_mut());
        e.mask = mask;
        let done = exec_crop_rotate(e, p);
        let mut mask = e.mask.take();
        super::top_down::leave(e.image_mut()?, mask.as_mut(), view);
        e.mask = mask;
        return done;
    }
    let img = e.image()?;
    // `CropRotateDialog::onApply`: `cropRotated(cx, cy, w, h, angle)` in the frame as the viewer
    // shows it. A FITS frame is held with its first row at the bottom: it is turned top down for
    // the crop and back after, so the box drawn is the box cut whatever the rows.
    if let (Some(cx), Some(cy), Some(cw), Some(ch)) = (c.cx, c.cy, c.crop_w, c.crop_h) {
        if cw <= 1.0 || ch <= 1.0 {
            return Err(Error::param("crop_rotate", "Draw the crop on the image or type its size first."));
        }
        let (cx, cy, cw, ch, angle) = astrot_ops::whole_crop(cx, cy, cw, ch, c.angle);
        let top_down = img.meta.display_top_down;
        let (sw, sh) = (img.width(), img.height());
        let mut src = img.clone();
        let mut mask = e.mask.clone().filter(|m| m.len() == sw * sh);
        // the frame and its world coordinates as the viewer shows them, row 0 at the top
        let view = (!top_down).then(|| super::top_down::enter(&mut src, mask.as_mut()));
        let mut out = astrot_ops::crop_rotated(&src, cx, cy, cw, ch, angle)?;
        crop_rotated_wcs(&mut out, cx, cy, cw, ch, angle);
        // `ImageBuffer::cropRotated` gives the mask the same transform
        let mask = match mask {
            Some(m) => Some(astrot_ops::crop_rotated(&Image::from_samples(sw, sh, 1, m)?, cx, cy, cw, ch, angle)?),
            None => None,
        };
        let mut mask = mask.map(Image::into_samples);
        if let Some(view) = view {
            super::top_down::leave(&mut out, mask.as_mut(), view);
        }
        let (w, h) = (out.width(), out.height());
        e.image = Some(out);
        if e.mask.is_some() {
            e.mask = mask;
        }
        return Ok(Outcome::msg(format!("Crop applied: {w}x{h} (angle {})", c.angle)));
    }
    if c.rotated && c.width > 0 && c.height > 0 {
        // the rectangle is centred on the middle of the box the dialog gives.
        let (cx, cy) = (c.left as f64 + c.width as f64 / 2.0, c.top as f64 + c.height as f64 / 2.0);
        let (cx, cy, cw, ch, angle) = astrot_ops::whole_crop(cx, cy, c.width as f64, c.height as f64, c.angle);
        let (sw, sh) = (img.width(), img.height());
        let mut out = astrot_ops::crop_rotated(img, cx, cy, cw, ch, angle)?;
        crop_rotated_wcs(&mut out, cx, cy, cw, ch, angle);
        let mask = match e.mask.clone().filter(|m| m.len() == sw * sh) {
            Some(m) => Some(astrot_ops::crop_rotated(&Image::from_samples(sw, sh, 1, m)?, cx, cy, cw, ch, angle)?.into_samples()),
            None => None,
        };
        let (w, h) = (out.width(), out.height());
        e.image = Some(out);
        if e.mask.is_some() {
            e.mask = mask;
        }
        return Ok(Outcome::msg(format!("Crop applied: {w}x{h} (angle {})", c.angle)));
    }
    // `JSCropRotateProcess::executeOn`: `crop` then `rotate`, the mask following both
    let (sw, sh) = (img.width(), img.height());
    let transform = |src: &Image| -> Result<Image> {
        let mut out =
            if c.width > 0 && c.height > 0 { astrot_ops::crop_clamped(src, c.left, c.top, c.width, c.height)? } else { src.clone() };
        if c.angle.abs() > 0.001 {
            out = astrot_ops::rotate_bilinear(&out, c.angle as f32)?;
        }
        Ok(out)
    };
    let mut out = transform(img)?;
    // The world coordinates follow the crop (its corner, kept inside the frame) and the turn
    // about the centres of the two frames, in the steps of the rotation itself.
    let (mut cw, mut ch) = (sw, sh);
    if c.width > 0 && c.height > 0 {
        let (x, y) = (c.left.max(0), c.top.max(0));
        let rw = (c.width + c.left.min(0)).min(sw as i64 - x);
        let rh = (c.height + c.top.min(0)).min(sh as i64 - y);
        if rw > 0 && rh > 0 {
            astrot_core::wcs::remap_pixels(&mut out.meta, [1.0, 0.0, 0.0, 1.0], [-(x as f64), -(y as f64)]);
            (cw, ch) = (rw as usize, rh as usize);
        }
    }
    if c.angle.abs() > 0.001 && (c.angle as f32).abs() >= 0.1 {
        let theta = -(c.angle as f32) * std::f32::consts::PI / 180.0_f32;
        let (mut cos_i, mut sin_i) = (f64::from((-theta).cos()), f64::from((-theta).sin()));
        let (mut cx, mut cy) = (f64::from(cw as f32 / 2.0), f64::from(ch as f32 / 2.0));
        let (mut nx, mut ny) = (f64::from(out.width() as f32 / 2.0), f64::from(out.height() as f32 / 2.0));
        if c.angle % 90.0 == 0.0 {
            // pixels onto pixels, about the middle of the frame
            (cos_i, sin_i) = (cos_i.round(), sin_i.round());
            (cx, cy, nx, ny) = (cx - 0.5, cy - 0.5, nx - 0.5, ny - 0.5);
        }
        // source = Ri (dest - n) + c, so dest = R (source - c) + n with R the inverse of Ri.
        let m = [cos_i, sin_i, -sin_i, cos_i];
        let t = [1.0 + nx - (m[0] * (1.0 + cx) + m[1] * (1.0 + cy)), 1.0 + ny - (m[2] * (1.0 + cx) + m[3] * (1.0 + cy))];
        astrot_core::wcs::remap_pixels(&mut out.meta, m, t);
    }
    let mask = match e.mask.clone().filter(|m| m.len() == sw * sh) {
        Some(m) => Some(transform(&Image::from_samples(sw, sh, 1, m)?)?.into_samples()),
        None => None,
    };
    if e.mask.is_some() {
        e.mask = mask;
    }
    let (w, h) = (out.width(), out.height());
    e.image = Some(out);
    Ok(Outcome::msg(format!("Crop/Rotate: {}x{} (crop {}x{} at {},{} angle {})", w, h, c.width, c.height, c.left, c.top, c.angle)))
}

/// `mirrorx [-bottomup]`: the engine only looks for `-bottomup` as the single argument.
/// `mirror [-axis=x|y] [-bottomup]`: `mirrorx` (about the horizontal axis, top/bottom) and
/// `mirrory` (about the vertical axis, left/right) are its two settings.
fn parse_mirror(args: &[String]) -> Result<Value> {
    let mut p = json!({ "bottomup": false, "axis": "x" });
    for a in args {
        if a == "-bottomup" {
            p["bottomup"] = json!(true);
        } else if let Some(v) = a.strip_prefix("-axis=") {
            match v.to_ascii_lowercase().as_str() {
                "x" | "horizontal" | "h" => p["axis"] = json!("x"),
                "y" | "vertical" | "v" => p["axis"] = json!("y"),
                other => return Err(Error::param("axis", format!("unknown axis {other} (x, y)"))),
            }
        } else {
            return Err(Error::param("mirror", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(p)
}

/// The unified mirror: the axis picks the vertical or the horizontal flip, the `-bottomup` flag
/// keeps the engine behaviour of a data-order fix that does nothing on bottom-up data.
fn exec_mirror(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let axis = p.get("axis").and_then(Value::as_str).unwrap_or("x");
    if axis == "y" {
        if p.get("bottomup").and_then(Value::as_bool).unwrap_or(false) {
            return Err(Error::param("mirror", "-bottomup only applies to the horizontal axis"));
        }
        return exec_mirrory(e, p);
    }
    exec_mirrorx_axis(e, p.get("bottomup").and_then(Value::as_bool).unwrap_or(false))
}

/// The engine `mirrorx`: rows reversed and `ROWORDER` toggled (BOTTOM-UP becomes TOP-DOWN, anything
/// else BOTTOM-UP); with `-bottomup` nothing happens when the data is already bottom-up.
fn exec_mirrorx_axis(e: &mut Engine, bottomup: bool) -> Result<Outcome> {
    let img = e.image_mut()?;
    let is_bottom_up = img.meta.get_str("ROWORDER").map(str::trim_end) == Some("BOTTOM-UP");
    if bottomup && is_bottom_up {
        return Ok(Outcome::msg("Image data is already bottom-up"));
    }
    // The rows swap top and bottom: a pixel (x, y) lands at (x, h + 1 - y).
    let h = img.height() as f64;
    astrot_core::wcs::remap_pixels(&mut img.meta, [1.0, 0.0, 0.0, -1.0], [0.0, h + 1.0]);
    astrot_ops::mirror_x(img);
    let next = if is_bottom_up { "TOP-DOWN" } else { "BOTTOM-UP" };
    img.meta.set("ROWORDER", astrot_core::CardValue::Str(next.into()), "Order of the rows in image array");
    Ok(if bottomup { Outcome::msg("Mirroring image to convert to bottom-up data") } else { Outcome::default() })
}
fn exec_mirrory(e: &mut Engine, _: &Value) -> Result<Outcome> {
    // The columns swap left and right: a pixel (x, y) lands at (w + 1 - x, y).
    let w = e.image()?.width() as f64;
    astrot_core::wcs::remap_pixels(&mut e.image_mut()?.meta, [-1.0, 0.0, 0.0, 1.0], [w + 1.0, 0.0]);
    let img = e.image_mut()?;
    let bayer = super::cfa::validated_bayer(img);
    astrot_ops::mirror_y(img);
    super::cfa::move_bayer(img, bayer, img.height(), |x, y| (w as usize - 1 - x, y));
    Ok(Outcome::default())
}

#[derive(Debug, Serialize, Deserialize)]
struct RotateCmd {
    degrees: f64,
    interp: Interpolation,
    clamp: bool,
    crop: bool,
}

/// The engine `process_rotate`: the angle is the first word and is refused outside [0, 360] or when
/// it is 0 or 360; the defaults are Lanczos-4 with clamping and a cropped frame.
fn parse_rotate(args: &[String]) -> Result<Value> {
    // `rotate degree` (the engine), `rotate -angle=degree` (the older Room spelling) and
    // `rotate -turn=cw|ccw|180` (the lossless quarter and half turns of the viewers) are the
    // three faces of the same tool: the exact turn wins when it is given.
    let mut degrees: Option<f64> = None;
    let mut turn: Option<&str> = None;
    let mut c = RotateCmd { degrees: 0.0, interp: Interpolation::Lanczos4, clamp: true, crop: true };
    for a in args {
        if let Some(v) = a.strip_prefix("-angle=") {
            degrees = Some(words::num(v, "angle")?);
        } else if let Some(v) = a.strip_prefix("-turn=") {
            match v.to_ascii_lowercase().as_str() {
                "cw" | "90" | "right" => turn = Some("cw"),
                "ccw" | "270" | "-90" | "left" => turn = Some("ccw"),
                "180" | "half" | "pi" => turn = Some("180"),
                other => return Err(Error::param("turn", format!("unknown turn {other} (cw, ccw, 180)"))),
            }
        } else if let Some(v) = a.strip_prefix("-interp=") {
            if v.is_empty() {
                return Err(Error::param("interp", format!("Missing argument to {a}, aborting.")));
            }
            c.interp =
                Interpolation::parse(v).ok_or_else(|| Error::param("interp", format!("Unknown transformation type {v}, aborting.")))?;
        } else if a == "-noclamp" {
            c.clamp = false;
        } else if a == "-nocrop" {
            c.crop = false;
        } else if a.starts_with('-') {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        } else if degrees.is_none() {
            degrees = Some(words::num(a, "degree")?);
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if let Some(t) = turn {
        return Ok(json!({ "turn": t, "crop": c.crop, "interp": c.interp, "clamp": c.clamp }));
    }
    let d = degrees.ok_or_else(|| words::usage_err("rotate degree | rotate -turn=cw|ccw|180 | rotate -angle=degree"))?;
    if !(0.0..=360.0).contains(&d) {
        return Err(Error::param("degree", format!("Angle {d} not allowed. Should be between 0.0 and 360.0.")));
    }
    if d == 0.0 || d == 360.0 {
        return Err(Error::param("degree", "Angle is 0.0 or 360.0 degrees. Doing nothing..."));
    }
    c.degrees = d;
    // The dialog shows the exact-turn choice next to the free angle: the key is always there.
    let mut v = ser(&c)?;
    if let Value::Object(map) = &mut v {
        map.insert("turn".to_string(), Value::Null);
    }
    Ok(v)
}

/// The engine `verbose_rotate_image` (`src/algos/geometry.c`): the frame is the whole image, or the
/// selection when there is one (the result is then always cropped), the target size and the
/// homography come from `GetMatrixReframe`, the half-pixel `cvdisplay2ocv` shift is applied, and
/// `cvTransformImage` does the warp with the de-ringing clamp of Lanczos-4 and bicubic.
fn exec_rotate(e: &mut Engine, p: &Value) -> Result<Outcome> {
    // The exact turns reuse the lossless kernels of the viewers, WCS included.
    if let Some(turn) = p.get("turn").and_then(Value::as_str).filter(|t| !t.is_empty()) {
        // The turn is the one seen on the screen: a frame with its first row at the bottom is shown
        // turned over, and its rows turn the other way.
        let rows_down = e.image()?.meta.display_top_down;
        return match turn {
            "180" => exec_rotatepi(e, p),
            _ if (turn == "cw") == rows_down => exec_rot90cw(e, p),
            _ => exec_rot90ccw(e, p),
        };
    }
    let c: RotateCmd = de(p)?;
    // The warp works on frames with their first row at the bottom. The other ones (PNG, TIFF) are
    // turned over for it and back after: the same angle and the same selection then do the same
    // on the screen whatever the file.
    if e.image()?.meta.display_top_down {
        turn_over(e.image_mut()?);
        e.image_mut()?.meta.display_top_down = false;
        let done = exec_rotate(e, p);
        let img = e.image_mut()?;
        turn_over(img);
        img.meta.display_top_down = true;
        return done;
    }
    let (w, h, channels) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels())
    };
    let selection = e.selection.filter(|s| s.w > 0 && s.h > 0);
    let (ax, ay, aw, ah) = match selection {
        Some(s) => (s.x, s.y, s.w, s.h),
        None => (0, 0, w, h),
    };
    // With a selection the engine ignores `-nocrop`: the result is always the size of the selection.
    let cropped = c.crop || selection.is_some();
    let (tw, th, homography) = astrot_cv::rotate::reframe(w, h, (ax, ay, aw, ah), c.degrees, cropped);
    if tw == 0 || th == 0 {
        return Err(Error::param("degree", "the rotated image has no area"));
    }
    let mut homography = astrot_cv::rotate::display_to_ocv(&homography);
    if c.degrees % 90.0 == 0.0 {
        // With one side even and the other odd the center of a quarter turn falls between two
        // pixels: the turn is moved by that half pixel, and no pixel is mixed with the next.
        let k = astrot_register::global::prepare_h(&homography, 1.0, h, th);
        let (mx, my) = ((w - 1) as f64, (h - 1) as f64);
        let place = |a: f64, b: f64, t: f64| {
            if selection.is_some() { t.round() } else { -((a * mx).min(0.0) + (b * my).min(0.0)).round() }
        };
        homography[2] += place(k[0], k[1], k[2]) - k[2];
        homography[5] -= place(k[3], k[4], k[5]) - k[5];
    }
    let interp = match c.interp {
        Interpolation::Nearest => astrot_cv::Interpolation::Nearest,
        Interpolation::Bilinear => astrot_cv::Interpolation::Linear,
        Interpolation::Bicubic => astrot_cv::Interpolation::Cubic,
        Interpolation::Area => astrot_cv::Interpolation::Area,
        Interpolation::Lanczos4 => astrot_cv::Interpolation::Lanczos4,
    };
    let planes: Vec<Vec<f32>> = e.image()?.planes().map(<[f32]>::to_vec).collect();
    let data: Vec<f32> = if super::plan_ushort(e.image()?) {
        let adu: Vec<Vec<u16>> = crate::parx::tasks(&planes[..], |p| crate::parx::map_collect(p, |&v| astrot_stats::robust::word_of(v)));
        let out = astrot_register::global::transform_planes(&adu, w, h, tw, th, &homography, 1.0, interp, c.clamp);
        crate::parx::map_collect(&crate::parx::concat(&out), |&v| f32::from(v) / 65535.0)
    } else {
        let out = astrot_register::global::transform_planes(&planes, w, h, tw, th, &homography, 1.0, interp, c.clamp);
        crate::parx::concat(&out)
    };
    let img = e.image_mut()?;
    // The world coordinates move as the pixels do: the matrix the warp applies takes a source
    // pixel (zero based, rows as stored) to its place in the result.
    let k = astrot_register::global::prepare_h(&homography, 1.0, h, th);
    let m = [k[0], k[1], k[3], k[4]];
    let t = [k[2] + 1.0 - k[0] - k[1], k[5] + 1.0 - k[3] - k[4]];
    astrot_core::wcs::remap_pixels(&mut img.meta, m, t);
    let bayer = super::cfa::validated_bayer(img);
    let new = img.with_data(tw, th, channels, data)?;
    *img = new;
    let mut note = "";
    if bayer.is_some() {
        if c.degrees % 90.0 == 0.0 {
            // a quarter turn takes pixels onto pixels: the pattern turns with them
            let det = m[0] * m[3] - m[1] * m[2];
            let old = |x: usize, y: usize| {
                // even places, away from negative coordinates
                let (dx, dy) = (x as f64 - k[2], y as f64 - k[5]);
                let at = |v: f64| (v.round() as i64).rem_euclid(2) as usize;
                (at((m[3] * dx - m[1] * dy) / det), at((m[0] * dy - m[2] * dx) / det))
            };
            super::cfa::move_bayer(img, bayer, h, old);
        } else {
            for key in ["BAYERPAT", "XBAYROFF", "YBAYROFF"] {
                img.meta.remove(key);
            }
            note = "; the turned mosaic has no Bayer pattern any more: debayer an image before turning it";
        }
    }
    // The engine resets the selection to the new image.
    if selection.is_some() {
        e.selection = None;
    }
    let name = match c.interp {
        Interpolation::Nearest => "Nearest-Neighbor",
        Interpolation::Bilinear => "Bilinear",
        Interpolation::Bicubic => "Bicubic",
        Interpolation::Area => "Pixel Area Relation",
        Interpolation::Lanczos4 => "Lanczos4",
    };
    Ok(Outcome::msg(format!("Rotation ({} interpolation, angle={}): {}x{}{note}", name, c.degrees, tw, th)))
}

/// Swaps the first and the last rows, with the world coordinates.
fn turn_over(img: &mut Image) {
    let h = img.height() as f64;
    astrot_core::wcs::remap_pixels(&mut img.meta, [1.0, 0.0, 0.0, -1.0], [0.0, h + 1.0]);
    astrot_ops::mirror_x(img);
}

fn exec_rotatepi(e: &mut Engine, _: &Value) -> Result<Outcome> {
    let (w, h) = {
        let img = e.image()?;
        (img.width() as f64, img.height() as f64)
    };
    astrot_core::wcs::remap_pixels(&mut e.image_mut()?.meta, [-1.0, 0.0, 0.0, -1.0], [w + 1.0, h + 1.0]);
    let img = e.image_mut()?;
    let bayer = super::cfa::validated_bayer(img);
    astrot_ops::rotate180(img);
    super::cfa::move_bayer(img, bayer, h as usize, |x, y| (w as usize - 1 - x, h as usize - 1 - y));
    Ok(Outcome::default())
}
fn exec_rot90cw(e: &mut Engine, _: &Value) -> Result<Outcome> {
    // A pixel (x, y) of the rows as stored lands at (h + 1 - y, x).
    let h = e.image()?.height() as f64;
    astrot_core::wcs::remap_pixels(&mut e.image_mut()?.meta, [0.0, -1.0, 1.0, 0.0], [h + 1.0, 0.0]);
    let img = e.image_mut()?;
    let bayer = super::cfa::validated_bayer(img);
    *img = astrot_ops::rotate90_cw(img)?;
    super::cfa::move_bayer(img, bayer, h as usize, |x, y| (y, h as usize - 1 - x));
    Ok(Outcome::default())
}
fn exec_rot90ccw(e: &mut Engine, _: &Value) -> Result<Outcome> {
    // A pixel (x, y) of the rows as stored lands at (y, w + 1 - x).
    let w = e.image()?.width() as f64;
    astrot_core::wcs::remap_pixels(&mut e.image_mut()?.meta, [0.0, 1.0, -1.0, 0.0], [0.0, w + 1.0]);
    let img = e.image_mut()?;
    let bayer = super::cfa::validated_bayer(img);
    let h = img.height();
    *img = astrot_ops::rotate90_ccw(img)?;
    super::cfa::move_bayer(img, bayer, h, |x, y| (w as usize - 1 - y, x));
    Ok(Outcome::default())
}

fn parse_binxy(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [f] = pos.as_slice() else { return Err(words::usage_err("binxy coefficient [-sum]")) };
    let factor = words::uint(f, "coefficient")?;
    if factor < 1 {
        return Err(Error::param("coefficient", "must be >= 1"));
    }
    Ok(json!({ "factor": factor, "sum": words::flag(args, "sum") }))
}

/// `JSBinningProcess`: `ImageBuffer::bin`, the mean of each block in double precision
/// (the engine `binxy` divides in the sample type instead). The factor is the first word or
/// `-factor=`, two when neither is given; the reference stores a method the process never reads.
fn parse_binning(args: &[String]) -> Result<Value> {
    let factor = match words::opt(args, "factor") {
        Some(v) => words::uint(v, "factor")?,
        None => match args.first() {
            Some(v) if !v.starts_with('-') => words::uint(v, "factor")?,
            _ => 2,
        },
    };
    if factor < 2 {
        return Err(Error::param("factor", "must be >= 2"));
    }
    Ok(json!({ "factor": factor }))
}

/// The world coordinates of a frame scaled from `from` to `to` pixels: a pixel `p` (one based)
/// lands at `s p + (1 - s) / 2`, the edges of the frame staying on the edges.
pub(super) fn scale_wcs(meta: &mut astrot_core::Metadata, from: (usize, usize), to: (usize, usize)) {
    let (sx, sy) = (to.0 as f64 / from.0 as f64, to.1 as f64 / from.1 as f64);
    astrot_core::wcs::remap_pixels(meta, [sx, 0.0, 0.0, sy], [(1.0 - sx) / 2.0, (1.0 - sy) / 2.0]);
}

/// The header of a frame whose pixels were merged or resized from `from` to `to`: the plate
/// solution, the size of a pixel, which gives the scale to the solver and to the star sizes, and
/// the Bayer pattern, which mixed pixels do not have any more. The binning of the camera stays the
/// one of the camera, so nothing counts the factor twice.
fn rescaled(meta: &mut astrot_core::Metadata, from: (usize, usize), to: (usize, usize)) {
    if from == to {
        return;
    }
    scale_wcs(meta, from, to);
    let (fx, fy) = (from.0 as f64 / to.0 as f64, from.1 as f64 / to.1 as f64);
    let widths = ["XPIXSZ", "XPIXELSZ", "PIXSIZE1", "PIXSIZEX", "XPIXSIZE"].map(|k| (k, fx));
    let heights = ["YPIXSZ", "YPIXELSZ", "PIXSIZE2", "PIXSIZEY", "YPIXSIZE"].map(|k| (k, fy));
    for (key, f) in widths.into_iter().chain(heights) {
        if let Some(v) = meta.get_f64(key).filter(|v| *v > 0.0) {
            let comment = meta.card(key).map(|c| c.comment.clone()).unwrap_or_default();
            meta.set(key, astrot_core::CardValue::Real(v * f), &comment);
        }
    }
    for key in ["BAYERPAT", "XBAYROFF", "YBAYROFF"] {
        meta.remove(key);
    }
}

/// What a mosaic loses when its pixels are mixed, said before the result is taken for a good one.
pub(super) const MIXED_COLORS: &str =
    "Warning: this frame is a color mosaic that was not debayered: its colors are mixed and the result is monochrome. Debayer it first";

/// Whether `img` is the mosaic of a colour sensor, not debayered yet.
pub(super) fn is_mosaic(img: &astrot_core::Image) -> bool {
    img.channels() == 1 && img.meta.bayer_pattern().is_some_and(|p| !p.is_empty() && !p.eq_ignore_ascii_case("none"))
}

/// Binning of a Bayer frame: the samples of each colour are merged on their own and the frame
/// stays a mosaic, ready to be debayered. `None` when `img` has no Bayer pattern.
fn bin_bayer(img: &astrot_core::Image, factor: usize, sum: bool) -> Result<Option<astrot_core::Image>> {
    let Some(bayer) = super::cfa::validated_bayer(img).filter(|_| img.channels() == 1 && factor > 1) else { return Ok(None) };
    let mut out = astrot_ops::bin_mosaic(img, factor, sum, super::plan_ushort(img))?;
    rescaled(&mut out.meta, (factor, factor), (1, 1));
    // the blocks begin at the first pixel stored, and each keeps the colour of its own
    super::cfa::move_bayer(&mut out, Some(bayer), img.height(), |x, y| (x, y));
    Ok(Some(out))
}

fn exec_binning(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let factor = p.get("factor").and_then(Value::as_u64).ok_or_else(|| Error::param("factor", "missing"))? as usize;
    let img = e.image_mut()?;
    if factor > img.width().min(img.height()) {
        return Err(Error::param("factor", "the blocks are larger than the image"));
    }
    if let Some(out) = bin_bayer(img, factor, false)? {
        *img = out;
        return Ok(Outcome::msg(format!(
            "Binning x{factor}: {}x{}, each color on its own: the Bayer pattern is kept",
            img.width(),
            img.height()
        )));
    }
    let mixed = factor > 1 && is_mosaic(img);
    *img = astrot_ops::bin_block(img, factor)?;
    // the frame keeps the blocks that fit: the scale is the factor, whatever is left over
    rescaled(&mut img.meta, (factor, factor), (1, 1));
    let (w, h) = (img.width(), img.height());
    let mut out = Outcome::msg(format!("Binning x{factor}: {w}x{h}"));
    if mixed {
        out.messages.push(MIXED_COLORS.into());
    }
    Ok(out)
}

fn exec_binxy(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let factor = p.get("factor").and_then(Value::as_u64).ok_or_else(|| Error::param("factor", "missing"))? as usize;
    let sum = p.get("sum").and_then(Value::as_bool).unwrap_or(false);
    let img = e.image_mut()?;
    if factor > img.width().min(img.height()) {
        return Err(Error::param("factor", "the blocks are larger than the image"));
    }
    let how = if sum { "sum" } else { "average" };
    if let Some(out) = bin_bayer(img, factor, sum)? {
        *img = out;
        return Ok(Outcome::msg(format!("Binning x{factor} ({how}), each color on its own: the Bayer pattern is kept")));
    }
    let mixed = factor > 1 && is_mosaic(img);
    *img = if super::plan_ushort(img) { astrot_ops::bin_u16(img, factor, sum)? } else { astrot_ops::bin(img, factor, sum)? };
    // the frame keeps the blocks that fit: the scale is the factor, whatever is left over
    rescaled(&mut img.meta, (factor, factor), (1, 1));
    let mut out = Outcome::msg(format!("Binning x{factor} ({how})"));
    if mixed {
        out.messages.push(MIXED_COLORS.into());
    }
    Ok(out)
}

#[derive(Debug, Serialize, Deserialize)]
struct ResampleCmd {
    #[serde(default)]
    factor: Option<f64>,
    #[serde(default)]
    width: Option<usize>,
    #[serde(default)]
    height: Option<usize>,
    #[serde(default)]
    maxdim: Option<usize>,
    interp: Interpolation,
    clamp: bool,
}

fn parse_resample(args: &[String]) -> Result<Value> {
    let usage = "resample { factor | -width= | -height= | -maxdim= } [-interp=] [-noclamp]";
    let first = args.first().ok_or_else(|| words::usage_err(usage))?;
    // The engine `process_resample`: Lanczos4 with clamping unless told otherwise.
    let mut c = ResampleCmd { factor: None, width: None, height: None, maxdim: None, interp: Interpolation::Lanczos4, clamp: true };
    if first.starts_with('-') && first.parse::<f64>().is_err() {
        if let Some(v) = first.strip_prefix("-height=") {
            c.height = Some(words::uint(v, "height")? as usize);
        } else if let Some(v) = first.strip_prefix("-width=") {
            c.width = Some(words::uint(v, "width")? as usize);
        } else if let Some(v) = first.strip_prefix("-maxdim=") {
            c.maxdim = Some(words::uint(v, "maxdim")? as usize);
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {first}, aborting.")));
        }
    } else {
        let f = super::misc::strtod_prefix(first).filter(|f| (0.2..=5.0).contains(f));
        let f = f.ok_or_else(|| Error::param("factor", format!("Scale {first} not allowed. Should be between 0.2 and 5.0.")))?;
        if f == 1.0 {
            return Err(Error::param("factor", "Scale is 1.0. Not doing anything."));
        }
        c.factor = Some(f);
    }
    for a in &args[1..] {
        if let Some(v) = a.strip_prefix("-interp=") {
            if v.is_empty() {
                return Err(Error::param("interp", format!("Missing argument to {a}, aborting.")));
            }
            c.interp =
                Interpolation::parse(v).ok_or_else(|| Error::param("interp", format!("Unknown transformation type {v}, aborting.")))?;
        } else if a == "-noclamp" {
            c.clamp = false;
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&c)
}

fn exec_resample(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let c: ResampleCmd = de(p)?;
    let img = e.image_mut()?;
    let (w, h) = (img.width() as f64, img.height() as f64);
    // A dialog sends 0 for a side it does not constrain: the other one and the aspect ratio
    // decide it, as the linked spin boxes of the reference do.
    let (c_width, c_height) = (c.width.filter(|v| *v > 0), c.height.filter(|v| *v > 0));
    let (nw, nh) = match (c.factor.filter(|f| *f > 0.0), c_width, c_height, c.maxdim) {
        // A side that is given decides over the factor, which a window always holds.
        (_, Some(nw), Some(nh), _) => (nw, nh),
        (_, Some(nw), ..) => (nw, (h * nw as f64 / w).round() as usize),
        (_, _, Some(nh), _) => ((w * nh as f64 / h).round() as usize, nh),
        (Some(f), ..) => ((f * w).round() as usize, (f * h).round() as usize),
        (.., Some(m)) if w > h => (m, (h * m as f64 / w).round() as usize),
        (.., Some(m)) => ((w * m as f64 / h).round() as usize, m),
        _ => return Err(Error::param("resample", "factor, width or height required")),
    };
    if nw == 0 || nh == 0 {
        return Err(Error::param("resample", "the resulting image would be empty"));
    }
    astrot_core::host::room_for_image(nw, nh, img.channels())?;
    let mixed = is_mosaic(img) && (nw, nh) != (img.width(), img.height());
    *img = if super::plan_ushort(img) {
        astrot_ops::resample_u16(img, nw, nh, c.interp, c.clamp)?
    } else {
        astrot_ops::resample(img, nw, nh, c.interp, c.clamp)?
    };
    rescaled(&mut img.meta, (w as usize, h as usize), (nw, nh));
    let mut out = Outcome::msg(format!("Resample to {nw}x{nh}"));
    if mixed {
        out.messages.push(MIXED_COLORS.into());
    }
    Ok(out)
}

/// The engine `geom_resize_canvas`: the canvas is enlarged or cropped without resampling, with the
/// old frame pinned to one of the nine anchors of the dialog and the new area filled.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ResizeCanvasParams {
    width: usize,
    height: usize,
    anchor: String,
    fill: f32,
    /// The padding form (`-left= -right= -top= -bottom=`): the frame placed at this offset.
    #[serde(default)]
    at: Option<(i64, i64)>,
    /// How much wider and taller that form makes the frame; less than nothing cuts it.
    #[serde(default)]
    grow: (i64, i64),
}

fn parse_resize_canvas(args: &[String]) -> Result<Value> {
    let mut p = ResizeCanvasParams { width: 0, height: 0, anchor: "center".into(), fill: 0.0, at: None, grow: (0, 0) };
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !matches!(key, "width" | "height" | "anchor" | "fill" | "left" | "right" | "top" | "bottom") {
                return Err(Error::param("resizecanvas", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    // The padding form: a border of the given width on each side (the `pad` word).
    if ["left", "right", "top", "bottom"].iter().any(|k| words::opt(args, k).is_some()) {
        let side = |k: &str| -> Result<i64> {
            words::opt(args, k).map_or(Ok(0), |v| v.parse::<i64>().map_err(|_| Error::param("resizecanvas", format!("Bad value for -{k}"))))
        };
        let (l, r, t, b) = (side("left")?, side("right")?, side("top")?, side("bottom")?);
        if let Some(v) = words::opt(args, "fill") {
            p.fill = v.parse().map_err(|_| Error::param("resize_canvas", "Bad value for -fill"))?;
        }
        p.at = Some((l, t));
        // The size is the one of the frame plus the borders, known when the frame is.
        p.grow = (l + r, t + b);
        p.anchor = "pad".into();
        return ser(&p);
    }
    p.width = words::opt(args, "width")
        .ok_or_else(|| Error::param("resizecanvas", "The new width is required: resize_canvas -width=W -height=H"))?
        .parse()
        .map_err(|_| Error::param("resizecanvas", "Bad value for -width"))?;
    p.height = words::opt(args, "height")
        .ok_or_else(|| Error::param("resize_canvas", "The new height is required: resize_canvas -width=W -height=H"))?
        .parse()
        .map_err(|_| Error::param("resize_canvas", "Bad value for -height"))?;
    if let Some(v) = words::opt(args, "anchor") {
        p.anchor = v.to_string();
    }
    if let Some(v) = words::opt(args, "fill") {
        p.fill = v.parse().map_err(|_| Error::param("resize_canvas", "Bad value for -fill"))?;
    }
    if p.width == 0 || p.height == 0 {
        return Err(Error::param("resize_canvas", "The canvas size must be positive, aborting."));
    }
    if astrot_ops::CanvasAnchor::parse(&p.anchor).is_none() {
        return Err(Error::param("resize_canvas", format!("Unknown anchor {}, aborting.", p.anchor)));
    }
    ser(&p)
}

/// The frame on another canvas; the pattern of a mosaic follows a shift of an odd number of pixels.
fn on_canvas(img: &astrot_core::Image, w: usize, h: usize, (dx, dy): (i64, i64), fill: f32) -> Result<astrot_core::Image> {
    let bayer = super::cfa::validated_bayer(img).filter(|_| img.channels() == 1);
    let mut out = astrot_ops::resize_canvas_at(img, w, h, dx, dy, fill)?;
    let old = |at: usize, shift: i64| (at as i64 - shift).rem_euclid(2) as usize;
    super::cfa::move_bayer(&mut out, bayer, img.height(), |x, y| (old(x, dx), old(y, dy)));
    Ok(out)
}

fn exec_resize_canvas(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: ResizeCanvasParams = de(v)?;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    // The anchors and the borders name the frame as it is shown (the reference turns a frame
    // stored bottom up over on load): a frame held bottom up takes the vertical offset from the
    // other edge.
    let shown = |nh: usize, dy: i64| if img.meta.display_top_down { dy } else { (nh as i64 - h as i64) - dy };
    if let Some((dx, dy)) = p.at {
        let side = |old: usize, more: i64| usize::try_from(old as i64 + more).ok().filter(|n| *n > 0);
        let (Some(nw), Some(nh)) = (side(w, p.grow.0), side(h, p.grow.1)) else {
            return Err(Error::param("resize_canvas", "The canvas size must be positive, aborting."));
        };
        astrot_core::host::room_for_image(nw, nh, img.channels())?;
        let out = on_canvas(img, nw, nh, (dx, shown(nh, dy)), p.fill)?;
        *e.image_mut()? = out;
        return Ok(Outcome::msg(format!("Resize Canvas: {w}x{h} -> {nw}x{nh}, frame at ({dx}, {dy}), fill {:.6}", p.fill)));
    }
    let anchor = astrot_ops::CanvasAnchor::parse(&p.anchor)
        .ok_or_else(|| Error::param("resize_canvas", format!("Unknown anchor {}, aborting.", p.anchor)))?;
    astrot_core::host::room_for_image(p.width, p.height, img.channels())?;
    let (dx, dy) = astrot_ops::anchor_offsets(w, h, p.width, p.height, anchor);
    let out =
        if w == p.width && h == p.height { img.clone() } else { on_canvas(img, p.width, p.height, (dx, shown(p.height, dy)), p.fill)? };
    *e.image_mut()? = out;
    Ok(Outcome {
        messages: vec![format!("Resize Canvas: {}x{} -> {}x{}, anchor {}, fill {:.6}", w, h, p.width, p.height, anchor.name(), p.fill)],
        data: Some(json!({"width": p.width, "height": p.height, "anchor": anchor.name(), "fill": p.fill})),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, aliases, usage, summary, origins, parse, exec| CommandSpec {
        name,
        aliases,
        usage,
        summary,
        origins,
        needs_image: true,
        records_history: true,
        parse,
        exec,
        params: &[],
    };
    vec![
        CommandSpec {
            name: "resizecanvas",
            aliases: &["resize_canvas", "canvas_resize", "pad"],
            usage: "resizecanvas -width=W -height=H [-anchor=center] [-fill=0] | -left=n -right=n -top=n -bottom=n [-fill=0]",
            summary: "Resize Canvas: a new canvas without resampling, the frame pinned to one of nine anchors",
            origins: &[Toolkit, Application, Engine],
            needs_image: true,
            records_history: true,
            parse: parse_resize_canvas,
            exec: exec_resize_canvas,
            params: &[],
        },
        s(
            "crop",
            &[],
            "crop x y width height [-frame=bottomup|topdown]",
            "Crop: x and y are the top left corner of the area, counted from the top left of the image as shown",
            &[Engine, Application, Toolkit],
            parse_crop,
            exec_crop,
        ),
        CommandSpec {
            name: "autocrop",
            aliases: &["auto_crop"],
            usage: "autocrop [-margin=px]",
            summary: "Crop to the largest rectangle with data on every side (the empty borders of a stack)",
            origins: &[Application, Engine],
            needs_image: true,
            records_history: true,
            parse: parse_autocrop,
            exec: exec_autocrop,
            params: &[],
        },
        s(
            "mirror",
            &["mirrorx", "mirrory", "flip_vertical", "flip_horizontal"],
            "mirror [-axis=x|y] [-bottomup]",
            "Mirror about the horizontal axis (top/bottom) or the vertical one (left/right)",
            &[Engine, Application, Toolkit],
            parse_mirror,
            exec_mirror,
        ),
        s(
            "rotate",
            &[
                "rotateany",
                "rotation",
                "rotatepi",
                "rotate_180",
                "rot180",
                "rot90cw",
                "rotate_clockwise",
                "rotation90",
                "rot90ccw",
                "rotate_counterclockwise",
                "rotation270",
            ],
            "rotate degree [-interp=] [-nocrop] [-noclamp] | rotate -turn=cw|ccw|180 | rotate -angle=degree",
            "Rotate by any angle, or by an exact quarter/half turn (lossless, WCS kept)",
            &[Engine, Application, Toolkit],
            parse_rotate,
            exec_rotate,
        ),
        s(
            "crop_rotate",
            &[],
            "crop_rotate [-left=] [-top=] [-width=] [-height=] [-angle=] [-rotated]",
            "Crop to -width x -height pixels from the corner at -left, -top, counted from the top left of the image, then rotate by -angle degrees counterclockwise; with -rotated the rectangle itself is turned clockwise about its center and the result keeps the size given",
            &[Application],
            parse_crop_rotate,
            exec_crop_rotate,
        ),
        s("binxy", &["bin"], "binxy coefficient [-sum]", "Software binning", &[Engine, Application, Toolkit], parse_binxy, exec_binxy),
        s(
            "binning",
            &[],
            "binning [factor]",
            "Binning (mean of each block in double precision)",
            &[Application],
            parse_binning,
            exec_binning,
        ),
        s(
            "resample",
            &["rescale"],
            "resample { factor | -width= | -height= | -maxdim= } [-interp=] [-noclamp]",
            "Resize",
            &[Engine, Application, Toolkit],
            parse_resample,
            exec_resample,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// The mask of a frame goes with its pixels through every command that moves them.
    #[test]
    fn the_mask_moves_with_the_pixels() {
        let (w, h) = (24usize, 16usize);
        let data: Vec<f32> = (0..w * h).map(|i| (i % w) as f32 / 40.0 + (i / w) as f32 / 50.0).collect();
        for top_down in [true, false] {
            for line in [
                "crop 3 2 14 9",
                "mirrorx",
                "mirrory",
                "rotate 180",
                "rot90cw",
                "rot90ccw",
                "rotate 17",
                "rotate 17 -nocrop",
                "binxy 2",
                "binxy 2 -sum",
                "binning 2",
                "resample 0.5",
                "resample 1.5",
                "resizecanvas -width=30 -height=20",
                "autocrop -margin=2",
            ] {
                let mut img = Image::from_planar(w, h, 1, data.clone()).unwrap();
                img.meta.display_top_down = top_down;
                img.meta.plan_float = true;
                let mut e = Engine::new();
                e.mask = Some(data.clone().into());
                e.image = Some(img);
                e.exec_line(line).unwrap_or_else(|err| panic!("{line}: {err}"));
                let (out, mask) = (e.image().unwrap(), e.mask.as_ref().unwrap_or_else(|| panic!("{line}: the mask is there")));
                let scale = if line.contains("-sum") { 4.0 } else { 1.0 };
                assert!(
                    mask.len() == out.pixel_count() && mask.iter().zip(out.data()).all(|(m, v)| (m * scale - v).abs() < 1e-4),
                    "{line} {top_down}"
                );
            }
        }
    }

    /// The colour of every pixel stays with it when a mosaic is turned, flipped or cut.
    #[test]
    fn a_mosaic_keeps_its_colours_when_it_moves() {
        use crate::commands::cfa;
        use astrot_core::CardValue::{Int, Str};
        for (w, h) in [(12usize, 10usize), (13, 10), (12, 11), (13, 11)] {
            for name in ["RGGB", "BGGR", "GBRG", "GRBG"] {
                for rows in ["TOP-DOWN", "BOTTOM-UP"] {
                    let mut img = Image::from_planar(w, h, 1, vec![0.0; w * h]).unwrap();
                    img.meta.set("BAYERPAT", Str(name.into()), "");
                    img.meta.set("ROWORDER", Str(rows.into()), "");
                    img.meta.set("XBAYROFF", Int(1), "");
                    let p = cfa::validated_bayer(&img).unwrap().compiled();
                    let data = (0..w * h).map(|i| f32::from(p[(i / w % 2) * 2 + i % w % 2]) / 4.0).collect();
                    let img = img.with_data(w, h, 1, data).unwrap();
                    for (command, params) in [
                        ("mirror", json!({"axis": "x"})),
                        ("mirror", json!({"axis": "y"})),
                        ("rotate", json!({"turn": "cw"})),
                        ("rotate", json!({"turn": "ccw"})),
                        ("rotate", json!({"turn": "180"})),
                    ] {
                        let mut e = Engine::new();
                        e.image = Some(img.clone());
                        if command == "mirror" { exec_mirror(&mut e, &params) } else { exec_rotate(&mut e, &params) }.unwrap();
                        let out = e.image.as_ref().unwrap();
                        let (ow, q) = (out.width(), cfa::validated_bayer(out).unwrap().compiled());
                        for (i, &v) in out.data().iter().enumerate() {
                            assert_eq!(v, f32::from(q[(i / ow % 2) * 2 + i % ow % 2]) / 4.0, "{name} {rows} {w}x{h} {command} {params}");
                        }
                    }
                }
            }
        }
    }

    /// A solved frame with the north pole inside it, a rotation and a distortion term.
    fn solved_at_the_pole(w: usize, h: usize) -> Image {
        use astrot_core::CardValue::{Real, Str};
        let mut img = Image::from_planar(w, h, 1, vec![0.0f32; w * h]).unwrap();
        let m = &mut img.meta;
        m.set("CTYPE1", Str("RA---TAN-SIP".into()), "");
        m.set("CTYPE2", Str("DEC--TAN-SIP".into()), "");
        m.set("CRPIX1", Real(w as f64 * 0.4), "");
        m.set("CRPIX2", Real(h as f64 * 0.6), "");
        m.set("CRVAL1", Real(37.95), "");
        m.set("CRVAL2", Real(89.6), "");
        let (s, a) = (0.004_f64, 0.3_f64);
        m.set("CD1_1", Real(-s * a.cos()), "");
        m.set("CD1_2", Real(s * a.sin()), "");
        m.set("CD2_1", Real(s * a.sin()), "");
        m.set("CD2_2", Real(s * a.cos()), "");
        m.set("A_ORDER", Real(2.0), "");
        m.set("B_ORDER", Real(2.0), "");
        m.set("A_2_0", Real(2e-6), "");
        m.set("B_0_2", Real(-1.5e-6), "");
        img
    }

    /// Tools made for mono or colour frames: another number of channels is worked one channel at
    /// a time, or refused with the image left as it was.
    #[test]
    fn frames_of_two_and_four_channels_keep_their_channels() {
        for n in [2usize, 4] {
            let (w, h) = (64usize, 48usize);
            let data: Vec<f32> = (0..w * h * n).map(|i| 0.1 + ((i * 7919) % 997) as f32 / 5000.0 + (i % w) as f32 / 1000.0).collect();
            let mut e = crate::Engine::new();
            e.image = Some(astrot_core::Image::from_planar(w, h, n, data.clone()).unwrap());
            e.exec_line("rotate 90 -nocrop").unwrap();
            assert_eq!(e.image.as_ref().map(|i| (i.width(), i.channels())), Some((h, n)));
            e.image = Some(astrot_core::Image::from_planar(w, h, n, data.clone()).unwrap());
            e.exec_line("multiscale_decomp").unwrap();
            assert_eq!(e.image.as_ref().map(astrot_core::Image::channels), Some(n));
            e.image = Some(astrot_core::Image::from_planar(w, h, n, data.clone()).unwrap());
            assert!(e.exec_line("wavescale_hdr").is_err());
            assert_eq!(e.image.as_ref().map(|i| i.data().to_vec()), Some(data));
        }
    }

    /// Binning and enlarging keep the sky where it was: the same point of the frame (in
    /// fractions of its sides) has the same coordinates before and after, the pole included.
    #[test]
    fn binning_and_upscaling_keep_the_plate_solution() {
        let (w, h) = (600usize, 400usize);
        let before = solved_at_the_pole(w, h);
        let wcs0 = astrot_core::wcs::Wcs::from_meta(&before.meta).unwrap();
        for (cmd, v) in [
            ("binxy", serde_json::json!({ "factor": 2, "sum": false })),
            ("binning", serde_json::json!({ "factor": 4 })),
            ("resample", serde_json::json!({ "factor": 2.0, "interp": "lanczos4", "clamp": true })),
            ("resample", serde_json::json!({ "factor": 0.5, "interp": "area", "clamp": true })),
        ] {
            let mut e = Engine::new();
            e.image = Some(before.clone());
            e.exec_json(cmd, &v).unwrap();
            let after = e.image.unwrap();
            let (nw, nh) = (after.width() as f64, after.height() as f64);
            let wcs1 = astrot_core::wcs::Wcs::from_meta(&after.meta).unwrap();
            let pole0 = wcs0.world_to_pixel(0.0, 90.0).unwrap();
            let pole1 = wcs1.world_to_pixel(0.0, 90.0).unwrap();
            // the pole stays at the same place of the frame
            let (fx0, fy0) = ((pole0[0] - 0.5) / w as f64, (pole0[1] - 0.5) / h as f64);
            let (fx1, fy1) = ((pole1[0] - 0.5) / nw, (pole1[1] - 0.5) / nh);
            assert!((fx0 - fx1).abs() < 2e-3 && (fy0 - fy1).abs() < 2e-3, "{cmd}: pole {fx0},{fy0} -> {fx1},{fy1}");
            for (fx, fy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (0.5, 0.5), (0.25, 0.75)] {
                let a = wcs0.pixel_to_world([0.5 + fx * w as f64, 0.5 + fy * h as f64]).unwrap();
                let b = wcs1.pixel_to_world([0.5 + fx * nw, 0.5 + fy * nh]).unwrap();
                let (r1, d1, r2, d2) = (a[0].to_radians(), a[1].to_radians(), b[0].to_radians(), b[1].to_radians());
                let c = (d1.sin() * d2.sin() + d1.cos() * d2.cos() * (r1 - r2).cos()).clamp(-1.0, 1.0);
                let sep = c.acos().to_degrees();
                // within one pixel of the larger frame
                assert!(sep < 0.004 * 2.0, "{cmd} at ({fx},{fy}): {sep} deg");
            }
        }
    }

    #[test]
    fn merged_and_resized_pixels_have_their_new_size_in_the_header() {
        for (cmd, v, size) in [
            ("binxy", serde_json::json!({ "factor": 2, "sum": false }), 7.52),
            ("binning", serde_json::json!({ "factor": 3 }), 11.28),
            ("resample", serde_json::json!({ "factor": 2.0, "interp": "lanczos4", "clamp": true }), 1.88),
        ] {
            let mut img = Image::filled(60, 48, 1, 0.25).unwrap();
            for key in ["XPIXSZ", "YPIXSZ"] {
                img.meta.set(key, astrot_core::CardValue::Real(3.76), "");
            }
            img.meta.set("BAYERPAT", astrot_core::CardValue::Str("RGGB".into()), "");
            let mut e = Engine::new();
            e.image = Some(img);
            e.exec_json(cmd, &v).unwrap();
            let meta = &e.image.as_ref().unwrap().meta;
            for key in ["XPIXSZ", "YPIXSZ"] {
                assert!((meta.get_f64(key).unwrap() - size).abs() < 1e-9, "{cmd} {key}: {:?}", meta.get_f64(key));
            }
            assert!(meta.get_f64("XBINNING").is_none(), "{cmd}: the binning of the camera is not known");
            // merged color by color the frame is still a mosaic, resized it is not
            assert_eq!(meta.bayer_pattern().is_some(), cmd != "resample", "{cmd}");
        }
    }

    /// A Bayer frame whose colours are flat (red 0.1, green 0.2, blue 0.4) stays so after a
    /// binning: each color is merged with itself, in the place the header names, for every pattern,
    /// order of the rows and odd size.
    #[test]
    fn binning_a_bayer_frame_keeps_its_colors() {
        use astrot_core::CardValue;
        for (w, h) in [(24, 24), (26, 23), (23, 27)] {
            for name in ["RGGB", "BGGR", "GBRG", "GRBG"] {
                for top_down in [false, true] {
                    for order in ["TOP-DOWN", "BOTTOM-UP"] {
                        let mut img = Image::filled(w, h, 1, 0.0).unwrap();
                        img.meta.display_top_down = top_down;
                        img.meta.set("BAYERPAT", CardValue::Str(name.into()), "");
                        img.meta.set("ROWORDER", CardValue::Str(order.into()), "");
                        // the color of each sample as the debayer sees it: rows in memory order
                        let level = |img: &Image, x: usize, y: usize| {
                            let row = if img.meta.display_top_down { img.height() - 1 - y } else { y };
                            let cells = super::super::cfa::validated_bayer(img).unwrap().compiled();
                            [0.1f32, 0.2, 0.4][usize::from(cells[(row % 2) * 2 + x % 2])]
                        };
                        let data: Vec<f32> = (0..w * h).map(|i| level(&img, i % w, i / w)).collect();
                        let img = img.with_data(w, h, 1, data).unwrap();
                        for (cmd, line) in [
                            ("canvas", "resizecanvas -left=3 -top=2 -right=1 -bottom=0 -fill=9"),
                            ("canvas", "resizecanvas -left=2 -top=3 -right=0 -bottom=5 -fill=9"),
                            ("canvas", "resizecanvas -width=31 -height=32 -anchor=center -fill=9"),
                            ("canvas", "resizecanvas -width=17 -height=15 -anchor=bottom-right -fill=9"),
                            ("crop", "crop 3 2 11 9"),
                            ("crop", "crop 2 5 12 10"),
                            ("turn", "mirrorx"),
                            ("turn", "mirrory"),
                            ("turn", "rotatepi"),
                            ("turn", "rot90cw"),
                            ("turn", "rot90ccw"),
                        ] {
                            let mut e = Engine::new();
                            e.image = Some(img.clone());
                            e.exec_line(line).unwrap();
                            let out = e.image.unwrap();
                            for (i, v) in out.data().iter().enumerate().filter(|(_, v)| **v < 1.0) {
                                let want = level(&out, i % out.width(), i / out.width());
                                assert!((v - want).abs() < 1e-4, "{w}x{h} {name} {order} {top_down} {cmd} {line} at {i}: {v}, not {want}");
                            }
                        }
                        for (cmd, factor) in [("binxy", 2usize), ("binxy", 3), ("binning", 2), ("binning", 3), ("binning", 4)] {
                            let mut e = Engine::new();
                            e.image = Some(img.clone());
                            let v = if cmd == "binxy" {
                                serde_json::json!({ "factor": factor, "sum": false })
                            } else {
                                serde_json::json!({ "factor": factor })
                            };
                            let said = e.exec_json(cmd, &v).unwrap().messages.join(" ");
                            assert!(said.contains("the Bayer pattern is kept"), "{said}");
                            let out = e.image.unwrap();
                            assert_eq!((out.width(), out.height()), (w / (2 * factor) * 2, h / (2 * factor) * 2));
                            for (i, v) in out.data().iter().enumerate() {
                                let want = level(&out, i % out.width(), i / out.width());
                                assert!(
                                    (v - want).abs() < 1e-4,
                                    "{w}x{h} {name} {order} {top_down} {cmd} {factor} at {i}: {v}, not {want}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// A quarter turn takes pixels onto pixels whatever the sides, even or odd.
    #[test]
    fn a_quarter_turn_by_angle_is_exact() {
        for (w, h) in [(12usize, 9usize), (9, 12), (12, 8), (9, 7)] {
            let data: Vec<f32> = (0..w * h).map(|i| ((i * 37) % 101) as f32 / 128.0).collect();
            let turned = |line: &str| {
                let mut e = Engine::new();
                let mut img = Image::from_planar(w, h, 1, data.clone()).unwrap();
                img.meta.set("BAYERPAT", astrot_core::CardValue::Str("RGGB".into()), "");
                e.image = Some(img);
                e.exec_line(line).unwrap();
                let out = e.image.unwrap();
                (out.width(), out.height(), out.meta.get_str("BAYERPAT").map(str::to_string), out.data().to_vec())
            };
            for (angle, exact) in [("90", ["cw", "ccw"]), ("180", ["180", "180"]), ("270", ["cw", "ccw"])] {
                let got = turned(&format!("rotate {angle} -nocrop"));
                let hit = exact.iter().any(|turn| {
                    let want = turned(&format!("rotate -turn={turn}"));
                    (got.0, got.1, &got.2) == (want.0, want.1, &want.2) && got.3.iter().zip(&want.3).all(|(a, b)| (a - b).abs() < 1e-5)
                });
                assert!(hit, "{w}x{h} by {angle}");
            }
        }
    }

    #[test]
    fn a_color_image_made_from_a_mosaic_is_no_mosaic() {
        let mut img = Image::filled(24, 24, 1, 0.2).unwrap();
        img.meta.set("BAYERPAT", astrot_core::CardValue::Str("RGGB".into()), "");
        let mut e = Engine::new();
        e.image = Some(img);
        let said = e.exec_line("gauss 2").unwrap().messages.join(" ");
        assert!(said.contains(MIXED_COLORS), "{said}");
        e.exec_line("mono_to_rgb").unwrap();
        let out = e.image.unwrap();
        assert_eq!((out.channels(), out.meta.bayer_pattern()), (3, None));
    }

    /// A mosaic that is resized, or that is not a Bayer one, is mixed: the log says so.
    #[test]
    fn a_mixed_mosaic_is_told() {
        for (pattern, line, told) in [
            ("RGGB", "resample 0.5", true),
            ("GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG", "binxy 2", true),
            ("GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG", "binning 2", true),
            ("RGGB", "binxy 2", false),
            ("", "resample 0.5", false),
        ] {
            let mut img = Image::filled(48, 48, 1, 0.25).unwrap();
            if !pattern.is_empty() {
                img.meta.set("BAYERPAT", astrot_core::CardValue::Str(pattern.into()), "");
            }
            let mut e = Engine::new();
            e.image = Some(img);
            let said = e.exec_line(line).unwrap().messages.join("\n");
            assert_eq!(said.contains(MIXED_COLORS), told, "{pattern} {line}: {said}");
        }
    }

    /// A frame with one bright sample at (`x`, `y`) of memory.
    fn marked(top_down: bool, x: usize, y: usize) -> Image {
        let (w, h) = (100usize, 80usize);
        let mut data = vec![0.0f32; w * h];
        data[y * w + x] = 1.0;
        let mut img = Image::from_planar(w, h, 1, data).unwrap();
        img.meta.display_top_down = top_down;
        img
    }

    fn crop(img: Image, cx: f64, cy: f64, angle: f64) -> Image {
        let mut e = Engine::new();
        e.image = Some(img);
        let v = serde_json::json!({ "cx": cx, "cy": cy, "crop_w": 20.0, "crop_h": 10.0, "angle": angle, "rotated": true });
        e.exec_json("crop_rotate", &v).unwrap();
        e.image.unwrap()
    }

    /// Where the brightest sample of a cut lands, in the rows as the viewer shows them.
    fn shown_peak(img: &Image) -> (usize, usize) {
        let (w, h) = (img.width(), img.height());
        let i = img.data().iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i).unwrap();
        let (x, y) = (i % w, i / w);
        if img.meta.display_top_down { (x, y) } else { (x, h - 1 - y) }
    }

    /// A quarter turn of `crop_rotate`, before or after the cut, is the one of `rotate` and carries
    /// the solution with it.
    #[test]
    fn a_quarter_turn_of_the_crop_keeps_every_pixel() {
        let (w, h) = (31usize, 20usize);
        let mut img = Image::from_planar(w, h, 1, (1..=w * h).map(|v| v as f32 / 1000.0).collect()).unwrap();
        for (k, v) in [
            ("CRPIX1", 7.0),
            ("CRPIX2", 5.0),
            ("CRVAL1", 10.0),
            ("CRVAL2", 20.0),
            ("CD1_1", -1e-4),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1e-4),
        ] {
            img.meta.set(k, astrot_core::CardValue::Real(v), "");
        }
        img.meta.set("CTYPE1", astrot_core::CardValue::Str("RA---TAN".into()), "");
        img.meta.set("CTYPE2", astrot_core::CardValue::Str("DEC--TAN".into()), "");
        let run = |line: &str| {
            let mut e = Engine::new();
            e.image = Some(img.clone());
            e.exec_line(line).unwrap();
            e.image.unwrap()
        };
        let pixel = |i: &Image| ["CRPIX1", "CRPIX2", "CD1_1", "CD1_2", "CD2_1", "CD2_2"].map(|k| i.meta.get_f64(k).unwrap());
        let same = |a: &Image, b: &Image, what: &str| {
            assert_eq!((a.width(), a.height()), (b.width(), b.height()), "{what}");
            assert_eq!(a.data(), b.data(), "{what}");
            for (p, q) in pixel(a).iter().zip(pixel(b)) {
                assert!((p - q).abs() < 1e-9, "{what}: {:?} {:?}", pixel(a), pixel(b));
            }
        };
        for (angle, turn) in [(90, "ccw"), (-90, "cw"), (180, "180")] {
            let exact = run(&format!("rotate -turn={turn}"));
            same(&run(&format!("crop_rotate -angle={angle}")), &exact, "after");
        }
        // the rectangle turned clockwise shows the picture turned the other way
        for (angle, turn) in [(90, "ccw"), (-90, "cw")] {
            let mut e = Engine::new();
            e.image = Some(img.clone());
            let whole = json!({ "cx": 15.5, "cy": 10.0, "crop_w": 20.0, "crop_h": 31.0, "angle": angle });
            e.exec_json("crop_rotate", &whole).unwrap();
            same(&e.image.unwrap(), &run(&format!("rotate -turn={turn}")), "rectangle");
        }
    }

    #[test]
    fn a_crop_has_the_size_asked_for_and_its_own_pixels() {
        let run = |line: &str| {
            let mut e = Engine::new();
            e.image = Some(marked(false, 55, 49));
            e.exec_line(line).map(|_| e.image.unwrap())
        };
        // the mark is shown at (55, 30) from the top
        for angle in ["", " -angle=12.5"] {
            let out = run(&format!("crop_rotate -left=45 -top=20 -width=21 -height=21 -rotated{angle}")).unwrap();
            assert_eq!((out.width(), out.height()), (21, 21), "{angle}");
        }
        let out = run("crop_rotate -left=45 -top=20 -width=21 -height=21 -rotated").unwrap();
        assert_eq!((shown_peak(&out), out.data()[10 * 21 + 10]), ((10, 10), 1.0));
        assert!(run("crop_rotate -width=21").is_err());
        // a box between the pixels, as a hand draws it
        let out = crop(marked(true, 55, 30), 55.3, 30.4, 0.0);
        assert_eq!(out.data().iter().filter(|v| **v == 1.0).count(), 1);
        assert_eq!(out.data().iter().filter(|v| **v > 0.0).count(), 1);
    }

    #[test]
    fn the_box_drawn_on_the_view_is_the_box_cut_whatever_the_rows() {
        // the mark is shown at (55, 30) from the top in both frames
        for top_down in [true, false] {
            let (mx, my) = if top_down { (55, 30) } else { (55, 80 - 1 - 30) };
            // a box centred on the mark (integer centres sample the pixels exactly): the mark lands
            // in its middle
            let out = crop(marked(top_down, mx, my), 55.0, 30.0, 0.0);
            assert_eq!((out.width(), out.height()), (20, 10));
            assert_eq!(shown_peak(&out), (10, 5), "top_down {top_down}");
            // a box whose centre is 4 px to the left of the mark, turned by 90 degrees clockwise:
            // the middle of the mark then lies 4.5 px above the middle of the cut, in its first row
            let out = crop(marked(top_down, mx, my), 51.0, 30.0, 90.0);
            let (px, py) = shown_peak(&out);
            assert_eq!(px, 10, "top_down {top_down}");
            assert_eq!(py, 0, "top_down {top_down}");
        }
    }
    use astrot_core::{CardValue, Image};

    #[test]
    fn resample_scales_a_gradient_frame_with_the_engine_options() {
        let mut e = crate::Engine::new();
        let data: Vec<f32> = (0..64).map(|i| (i % 8) as f32 / 7.0).collect();
        e.image = Some(Image::from_planar(8, 8, 1, data).expect("gradient"));
        let out = e.exec_line("resample 2").expect("the factor doubles both sides");
        assert!(out.messages.iter().any(|m| m == "Resample to 16x16"), "{:?}", out.messages);
        let img = e.image().expect("the upscaled image");
        assert_eq!((img.width(), img.height()), (16, 16));
        // Left edge stays near 0, right edge near 1 after a Lanczos4 clamp on a monotone ramp.
        let plane = img.plane(0).expect("plane");
        assert!(plane[0].abs() < 0.15 && (plane[15] - 1.0).abs() < 0.15, "edges kept: {} {}", plane[0], plane[15]);
        // Explicit -width/-height/-maxdim forms.
        let out = e.exec_line("resample -width=8").expect("width target");
        assert!(out.messages.iter().any(|m| m == "Resample to 8x8"), "{:?}", out.messages);
        let out = e.exec_line("resample -maxdim=4").expect("maxdim target");
        assert!(out.messages.iter().any(|m| m == "Resample to 4x4"), "{:?}", out.messages);
        // Missing targets and out-of-bound factors are refused; an unknown flag aborts.
        let err = e.exec_line("resample -width=8 -interp=catmull").expect_err("an unknown interpolation is refused");
        assert!(err.to_string().contains("Unknown transformation type catmull"), "{err}");
        let err = e.exec_line("resample 9").expect_err("factor out of bounds");
        assert!(err.to_string().contains("Scale 9 not allowed"), "{err}");
        e.image = Some(Image::from_planar(8, 8, 1, vec![0.0; 64]).expect("frame"));
        let err = e.exec_line("resample 1.0").expect_err("identity is pointless");
        assert!(err.to_string().contains("Not doing anything"), "{err}");
        assert!(e.exec_line("resample 2 -bogus").is_err(), "unknown flags abort");
    }

    #[test]
    fn resample_reads_the_zero_of_a_dialog_box_as_no_constraint() {
        // The reference UpscaleDialog keeps the aspect ratio and lets one side decide the other: a window
        // that sends 0 for a side means "derive it", not "make it empty".
        let mut e = crate::Engine::new();
        e.image = Some(Image::filled(8, 4, 3, 0.5).expect("frame"));
        let out = e
            .exec_json("resample", &serde_json::json!({ "width": 16, "height": 0, "factor": 2.0, "interp": "Lanczos4", "clamp": true }))
            .expect("the width decides the length");
        assert!(out.messages.iter().any(|m| m == "Resample to 16x8"), "{:?}", out.messages);
        let out = e
            .exec_json("resample", &serde_json::json!({ "width": 0, "height": 0, "factor": 2.0, "interp": "Lanczos4", "clamp": true }))
            .expect("the factor decides both sides");
        assert!(out.messages.iter().any(|m| m == "Resample to 32x16"), "{:?}", out.messages);
        let img = e.image().expect("frame");
        assert_eq!(img.channels(), 3, "the channels of the frame are kept");
    }

    fn wcs_image(w: usize, h: usize) -> Image {
        let mut img = Image::new(w, h, 1).expect("a frame");
        let s = 1.0 / 3600.0;
        img.meta.set("CTYPE1", CardValue::Str("RA---TAN".into()), "");
        img.meta.set("CTYPE2", CardValue::Str("DEC--TAN".into()), "");
        img.meta.set("CRPIX1", CardValue::Real(50.0), "");
        img.meta.set("CRPIX2", CardValue::Real(40.0), "");
        img.meta.set("CRVAL1", CardValue::Real(180.0), "");
        img.meta.set("CRVAL2", CardValue::Real(45.0), "");
        img.meta.set("CD1_1", CardValue::Real(-s), "");
        img.meta.set("CD1_2", CardValue::Real(0.0), "");
        img.meta.set("CD2_1", CardValue::Real(0.0), "");
        img.meta.set("CD2_2", CardValue::Real(s), "");
        img
    }

    /// Every geometric command keeps a star where the sky has it: the solution of the result,
    /// its distortion included, puts the moved star at the coordinates it had before.
    #[test]
    fn the_geometric_commands_keep_the_sky() {
        let (w, h) = (100usize, 80usize);
        let mut base = wcs_image(w, h);
        base.meta.set("CD1_2", CardValue::Real(-0.4 / 3600.0), "");
        for (k, v) in [("A_2_0", 2e-4), ("A_1_1", -1e-4), ("A_0_2", 5e-5), ("B_2_0", -6e-5), ("B_1_1", 1.5e-4), ("B_0_2", -1e-4)] {
            base.meta.set(k, CardValue::Real(v), "");
        }
        base.meta.set("A_ORDER", CardValue::Int(2), "");
        base.meta.set("B_ORDER", CardValue::Int(2), "");
        let (sx, sy) = (30usize, 20usize);
        assert!(base.set(sx, sy, 0, 1.0));
        let sky_of = |img: &Image, p: [f64; 2]| astrot_core::wcs::Wcs::from_meta(&img.meta).unwrap().pixel_to_world(p).unwrap();
        let before = sky_of(&base, [sx as f64 + 1.0, sy as f64 + 1.0]);
        for line in [
            "rotatepi",
            "rot90cw",
            "rot90ccw",
            "mirrorx",
            "mirrory",
            "crop 10 15 60 50",
            "rotate 30",
            "rotate -angle=343 -nocrop",
            "rotate 123.5 -nocrop -interp=area",
        ] {
            let mut e = Engine::new();
            e.image = Some(base.clone());
            e.exec_line(line).unwrap_or_else(|err| panic!("{line}: {err}"));
            let out = e.image().unwrap();
            let (ow, oh) = (out.width(), out.height());
            let plane = out.plane(0).unwrap();
            // The star: the weighted centre of the bright pixels.
            let peak = plane.iter().copied().fold(0.0f32, f32::max);
            let (mut mx, mut my, mut n) = (0.0f64, 0.0f64, 0.0f64);
            for y in 0..oh {
                for x in 0..ow {
                    let v = f64::from(plane[y * ow + x]);
                    if v > f64::from(peak) * 0.2 {
                        mx += x as f64 * v;
                        my += y as f64 * v;
                        n += v;
                    }
                }
            }
            let after = sky_of(out, [mx / n + 1.0, my / n + 1.0]);
            let arcsec = ((after[0] - before[0]) * before[1].to_radians().cos()).hypot(after[1] - before[1]) * 3600.0;
            assert!(arcsec < 0.6, "{line}: the star moved {arcsec:.2} arcsec on the sky");
        }
    }

    /// A turn, a crop and a selection do the same on the screen for a frame held with its first
    /// row at the top (PNG, TIFF) and for one held with it at the bottom (FITS).
    #[test]
    fn the_same_line_turns_every_file_the_same_way_on_the_screen() {
        let (w, h) = (60usize, 40usize);
        let shown: Vec<f32> = (0..w * h).map(|i| if i % w < 20 && i / w < 8 { 0.9 } else { 0.001 * (i % 97) as f32 }).collect();
        let rows = |v: &[f32], w: usize| -> Vec<f32> { v.chunks_exact(w).rev().flatten().copied().collect() };
        for line in [
            "rot90cw",
            "rot90ccw",
            "rotate 90 -nocrop",
            "rotate 25",
            "crop_rotate -left=2 -top=3 -width=30 -height=20",
            "crop_rotate -left=2 -top=3 -width=30 -height=20 -angle=15",
        ] {
            for selection in [None, Some(crate::Selection { x: 4, y: 2, w: 30, h: 20 })] {
                if selection.is_some() && !line.starts_with("rotate ") {
                    continue;
                }
                let run = |top_down: bool| {
                    let data = if top_down { shown.clone() } else { rows(&shown, w) };
                    let mut img = Image::from_planar(w, h, 1, data).unwrap();
                    img.meta.display_top_down = top_down;
                    let mut e = Engine::new();
                    e.mask = Some(img.samples().clone());
                    e.image = Some(img);
                    e.selection = selection;
                    e.exec_line(line).unwrap_or_else(|err| panic!("{line}: {err}"));
                    let out = e.image().unwrap();
                    assert_eq!(out.meta.display_top_down, top_down);
                    let see = |v: &[f32]| if top_down { v.to_vec() } else { rows(v, out.width()) };
                    if line.starts_with("crop") {
                        let mask = e.mask.as_ref().unwrap();
                        assert!(mask.iter().zip(out.data()).all(|(m, v)| (m - v).abs() < 1e-3), "{line}: the mask follows");
                    }
                    (out.width(), out.height(), see(out.data()))
                };
                let (a, b) = (run(true), run(false));
                assert_eq!((a.0, a.1), (b.0, b.1), "{line}");
                let worst = a.2.iter().zip(&b.2).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
                assert!(worst < 2e-3, "{line} {selection:?}: {worst}");
                if line == "rot90cw" {
                    assert!(a.2[a.0 - 1] > 0.8 && a.2[0] < 0.2, "the upper left corner goes to the upper right");
                }
            }
        }
    }

    #[test]
    fn rotate180_propagates_the_wcs() {
        let mut engine = Engine::new();
        let wcs_before = astrot_core::wcs::Wcs::from_meta(&wcs_image(100, 80).meta).unwrap();
        engine.image = Some(wcs_image(100, 80));
        engine.exec_line("rotatepi").unwrap();
        let wcs_after = astrot_core::wcs::Wcs::from_meta(&engine.image().unwrap().meta).unwrap();
        // CRPIX should be reflected: (101-50, 81-40) = (51, 41)
        assert!((wcs_after.crpix[0] - 51.0).abs() < 0.01, "crpix1={}", wcs_after.crpix[0]);
        assert!((wcs_after.crpix[1] - 41.0).abs() < 0.01, "crpix2={}", wcs_after.crpix[1]);
        // CD matrix should be negated.
        assert!((wcs_after.cd[0] + wcs_before.cd[0]).abs() < 1e-12, "cd[0]={}", wcs_after.cd[0]);
        assert!((wcs_after.cd[3] + wcs_before.cd[3]).abs() < 1e-12, "cd[3]={}", wcs_after.cd[3]);
    }

    #[test]
    fn rot90cw_propagates_the_wcs() {
        let mut engine = Engine::new();
        let mut img = wcs_image(100, 80);
        img.meta.display_top_down = true;
        engine.image = Some(img);
        engine.exec_line("rot90cw").unwrap();
        let wcs = astrot_core::wcs::Wcs::from_meta(&engine.image().unwrap().meta).unwrap();
        // After 90 CW: new_w=80, new_h=100. new_crpix = (h+1-old_crpix2, old_crpix1) = (81-40, 50) = (41, 50)
        assert!((wcs.crpix[0] - 41.0).abs() < 0.01, "crpix1={}", wcs.crpix[0]);
        assert!((wcs.crpix[1] - 50.0).abs() < 0.01, "crpix2={}", wcs.crpix[1]);
        // Verify round-trip: the tangent point should project back correctly.
        let centre = wcs.pixel_to_world([wcs.crpix[0], wcs.crpix[1]]).unwrap();
        assert!((centre[0] - 180.0).abs() < 0.01, "ra={}", centre[0]);
        assert!((centre[1] - 45.0).abs() < 0.01, "dec={}", centre[1]);
    }

    #[test]
    fn crop_propagates_the_wcs() {
        use astrot_core::CardValue;
        let mut engine = Engine::new();
        let mut img = Image::new(100, 80, 1).expect("a frame");
        let s = 1.0 / 3600.0;
        img.meta.set("CTYPE1", CardValue::Str("RA---TAN".into()), "");
        img.meta.set("CTYPE2", CardValue::Str("DEC--TAN".into()), "");
        img.meta.set("CRPIX1", CardValue::Real(50.0), "");
        img.meta.set("CRPIX2", CardValue::Real(40.0), "");
        img.meta.set("CRVAL1", CardValue::Real(180.0), "");
        img.meta.set("CRVAL2", CardValue::Real(45.0), "");
        img.meta.set("CD1_1", CardValue::Real(-s), "");
        img.meta.set("CD1_2", CardValue::Real(0.0), "");
        img.meta.set("CD2_1", CardValue::Real(0.0), "");
        img.meta.set("CD2_2", CardValue::Real(s), "");
        engine.image = Some(img);
        engine.exec_line("crop 10 20 60 40").unwrap();
        let wcs = astrot_core::wcs::Wcs::from_meta(&engine.image().unwrap().meta).unwrap();
        // After crop at (10,20): new CRPIX = (50-10, 40-20) = (40, 20)
        assert!((wcs.crpix[0] - 40.0).abs() < 0.01, "crpix1={}", wcs.crpix[0]);
        assert!((wcs.crpix[1] - 20.0).abs() < 0.01, "crpix2={}", wcs.crpix[1]);
        // Verify the tangent point is preserved.
        let centre = wcs.pixel_to_world([wcs.crpix[0], wcs.crpix[1]]).unwrap();
        assert!((centre[0] - 180.0).abs() < 0.01, "ra={}", centre[0]);
        assert!((centre[1] - 45.0).abs() < 0.01, "dec={}", centre[1]);
    }
}
