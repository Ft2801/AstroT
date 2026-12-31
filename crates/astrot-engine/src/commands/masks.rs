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

use astrot_core::{Error, Image, Result};
use astrot_ops::mask::{FeatherMode, Mask};
use astrot_stats::imstats::{Depth, STATS_BASIC};
use serde_json::{Value, json};

use super::statistics::image_statistics;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// `AS_DEFAULT_SHADOWS_CLIPPING` of `src/filters/mtf.h`: sigma units below the histogram peak.
const AS_SHADOWS_CLIPPING: f32 = -2.8;
/// `AS_DEFAULT_TARGET_BACKGROUND` of `src/filters/mtf.h`.
const AS_TARGET_BACKGROUND: f32 = 0.25;

// --------------------------------------------------------------------------- shared helpers

/// `get_default_mask_bitpix`: the `core.default_mask_bitpix` preference, else 32 for a float
/// image, 8 for the byte ones and 16 otherwise.
fn default_bitpix(e: &Engine) -> u8 {
    if let Some(v) = super::settings::pref_value(e, "core.default_mask_bitpix").and_then(|s| s.trim().parse::<u8>().ok())
        && matches!(v, 8 | 16 | 32)
    {
        return v;
    }
    let Some(img) = e.image.as_ref() else { return 32 };
    if img.meta.plan_float {
        return 32;
    }
    match super::cfa::plan_depth(img) {
        Depth::Byte => 8,
        Depth::Ushort => 16,
        Depth::Float => 32,
    }
}

/// The mask of the loaded image, or the engine's "No mask present, aborting." error.
fn mask_of(e: &Engine) -> Result<Mask> {
    let img = e.image()?;
    let absent = || Error::param("mask", "No mask present, aborting.");
    let values = e.mask.as_ref().ok_or_else(absent)?;
    if values.len() != img.width() * img.height() {
        return Err(absent());
    }
    Mask::from_normalized(img.width(), img.height(), e.mask_bitpix, values).ok_or_else(absent)
}

/// Store a mask on the engine together with its depth.
fn put_mask(e: &mut Engine, m: Mask) {
    e.mask_bitpix = m.bitpix();
    e.mask = Some(m.to_normalized().into());
}

/// The channels of the loaded image as planar row-major buffers (AstroT's top-down frame).
fn channels_of(e: &Engine) -> Result<Vec<Vec<f32>>> {
    let img = e.image()?;
    Ok((0..img.channels()).filter_map(|c| img.plane(c).map(<[f32]>::to_vec)).collect())
}

/// The channels of another image, of any format `load` reads.
fn channels_of_file(e: &Engine, name: &str) -> Result<(Vec<Vec<f32>>, usize, usize)> {
    let img = super::io::find_input(e, name)
        .and_then(astrot_io::load)
        .map_err(|err| Error::param("filename", format!("Failed to load mask image: {name} ({err})")))?;
    let channels: Vec<Vec<f32>> = (0..img.channels()).filter_map(|c| img.plane(c).map(<[f32]>::to_vec)).collect();
    Ok((channels, img.width(), img.height()))
}

/// `find_linked_midtones_balance` + `apply_linked_mtf_to_fits` with the engine's autostretch
/// defaults, in place on a mono buffer (the `mask_to_fits` view of a mask).
fn linked_mtf_mono(data: &mut [f32], width: usize, height: usize) {
    if width == 0 || height == 0 || data.len() != width * height {
        return;
    }
    let Ok(img) = Image::from_planar(width, height, 1, data.to_vec()) else {
        return;
    };
    let p = astrot_stretch::stf::plan_params(&img, AS_SHADOWS_CLIPPING, AS_TARGET_BACKGROUND, true).first().copied().unwrap_or_default();
    crate::parx::each_mut(&mut (data)[..], |v| {
        *v = astrot_stretch::mtf::mtf(*v, p.midtones, p.shadows, p.highlights);
    });
}

/// The same linked stretch over every channel of an image (`mask_from_* -autostretch`).
fn autostretch_channels(channels: &mut [Vec<f32>], width: usize, height: usize) {
    if channels.is_empty() || width == 0 || height == 0 {
        return;
    }
    let Ok(img) = Image::from_planar(width, height, channels.len(), crate::parx::concat(channels)) else {
        return;
    };
    let p = astrot_stretch::stf::plan_params(&img, AS_SHADOWS_CLIPPING, AS_TARGET_BACKGROUND, true).first().copied().unwrap_or_default();
    for plane in channels.iter_mut() {
        crate::parx::each_mut(plane, |v| {
            *v = astrot_stretch::mtf::mtf(*v, p.midtones, p.shadows, p.highlights);
        });
    }
}

/// `-bitdepth=` of the mask-creating commands: 8, 16 or 32.
fn parse_bitdepth(args: &[String]) -> Result<Option<u8>> {
    let Some(v) = words::opt(args, "bitdepth") else { return Ok(None) };
    let n: u32 = v.trim().parse().map_err(|_| Error::param("bitdepth", format!("Invalid argument -bitdepth={v}, aborting.")))?;
    if !matches!(n, 8 | 16 | 32) {
        return Err(Error::param("bitdepth", format!("Invalid argument -bitdepth={v}, aborting.")));
    }
    Ok(Some(n as u8))
}

/// `-bitdepth=` as an optional value, resolved against the image once the command runs.
fn bitdepth_or(p: &Value, e: &Engine) -> Result<u8> {
    let Some(n) = number(p, "bitdepth")? else { return Ok(default_bitpix(e)) };
    if n == 8.0 || n == 16.0 || n == 32.0 {
        return Ok(n as u8);
    }
    Err(Error::param("bitdepth", format!("Invalid argument {n}, bitdepth must be 8, 16 or 32, aborting.")))
}

/// An optional number, as the command line gives it or as the text of a window: empty is none.
fn number(p: &Value, key: &str) -> Result<Option<f64>> {
    super::de_opt_num(p.get(key).unwrap_or(&Value::Null)).map_err(|e| Error::param(key, e.to_string()))
}

// --------------------------------------------------------------------------- clear_mask

fn parse_none(_args: &[String]) -> Result<Value> {
    Ok(json!({}))
}

fn exec_clear_mask(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    // the engine returns CMD_OK without touching anything when there is no mask.
    if e.mask.take().is_none() {
        return Ok(Outcome::default());
    }
    e.mask_visible = false;
    Ok(Outcome::msg("Mask cleared"))
}

// --------------------------------------------------------------------------- mask_autostretch

fn exec_mask_autostretch(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let mut m = mask_of(e)?;
    // `mask_autostretch`: `mask_to_fits` turns an 8 or 16-bit mask into a 16-bit image (8 bits
    // widened with `(m << 8) | m`), the autostretch of the engine runs on it as on any 16-bit
    // image, and `fits_to_mask` narrows it back. A 32-bit mask is a float image.
    let (w, h) = (m.width, m.height);
    let words: Option<Vec<u16>> = match &m.data {
        astrot_ops::mask::MaskData::U8(d) => Some(crate::parx::map_collect(d, |&v| (u16::from(v) << 8) | u16::from(v))),
        astrot_ops::mask::MaskData::U16(d) => Some(d.clone()),
        astrot_ops::mask::MaskData::F32(_) => None,
    };
    match words {
        None => m.autostretch(linked_mtf_mono),
        Some(words) => {
            let mut img = Image::from_planar(w, h, 1, crate::parx::map_collect(&words, |&v| f32::from(v) / 65535.0))?;
            img.meta.source_format = Some(astrot_core::SampleFormat::U16);
            img.meta.plan_float = false;
            let params = astrot_stretch::stf::plan_params_typed(&img, AS_SHADOWS_CLIPPING, AS_TARGET_BACKGROUND, true, true);
            astrot_stretch::mtf::apply_per_channel(&mut img, &params)?;
            let out: Vec<u16> = crate::parx::map_collect(img.planes().next().unwrap_or(&[]), |&v| astrot_stats::robust::word_of(v));
            m.data = match m.data {
                astrot_ops::mask::MaskData::U8(_) => {
                    astrot_ops::mask::MaskData::U8(crate::parx::map_collect(&out, |&v| ((u32::from(v) * 255 + 32895) >> 16) as u8))
                }
                _ => astrot_ops::mask::MaskData::U16(out),
            };
        }
    }
    put_mask(e, m);
    Ok(Outcome::default())
}

// --------------------------------------------------------------------------- mask_bitpix

fn parse_mask_bitpix(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [v] = pos.as_slice() else { return Err(words::usage_err("mask_bitpix 8|16|32")) };
    let n: u32 =
        v.trim().parse().map_err(|_| Error::param("bitdepth", format!("Invalid argument {v}, bitdepth must be 8, 16 or 32, aborting.")))?;
    if !matches!(n, 8 | 16 | 32) {
        return Err(Error::param("bitdepth", format!("Invalid argument {v}, bitdepth must be 8, 16 or 32, aborting.")));
    }
    Ok(json!({ "bitpix": n }))
}

fn exec_mask_bitpix(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let bitpix = p.get("bitpix").and_then(Value::as_u64).unwrap_or(32) as u8;
    let mut m = mask_of(e)?;
    m.change_bitpix(bitpix).map_err(|err| Error::param("mask_bitpix", err))?;
    put_mask(e, m);
    Ok(Outcome::default())
}

// --------------------------------------------------------------------------- mask_blur

fn parse_mask_blur(args: &[String]) -> Result<Value> {
    let Some(v) = words::opt(args, "r") else {
        return Err(Error::param("r", "Radius parameter (-radius=) is required, aborting."));
    };
    let r: f32 = v.parse().map_err(|_| Error::param("r", format!("Invalid argument -r={v}, radius must be > 0 and <= 1000, aborting.")))?;
    if r <= 0.0 || r > 1000.0 {
        return Err(Error::param("r", format!("Invalid argument -r={v}, radius must be > 0 and <= 1000, aborting.")));
    }
    Ok(json!({ "r": r }))
}

fn exec_mask_blur(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let r = p.get("r").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let mut m = mask_of(e)?;
    m.blur(r).map_err(|err| Error::param("mask_blur", err))?;
    put_mask(e, m);
    Ok(Outcome::default())
}

// --------------------------------------------------------------------------- mask_feather

fn parse_mask_feather(args: &[String]) -> Result<Value> {
    let Some(v) = words::opt(args, "dist") else {
        return Err(Error::param("dist", "Distance parameter (-distance=) is required, aborting."));
    };
    let d: f32 =
        v.parse().map_err(|_| Error::param("dist", format!("Invalid argument -dist={v}, distance must be > 0 and <= 2000, aborting.")))?;
    if d <= 0.0 || d > 2000.0 {
        return Err(Error::param("dist", format!("Invalid argument -dist={v}, distance must be > 0 and <= 2000, aborting.")));
    }
    let mode = match words::opt(args, "mode") {
        None => "outer",
        Some(v) if v.eq_ignore_ascii_case("inner") => "inner",
        Some(v) if v.eq_ignore_ascii_case("outer") => "outer",
        Some(v) if v.eq_ignore_ascii_case("edge") => "edge",
        Some(v) => {
            return Err(Error::param("mode", format!("Invalid argument -mode={v}, mode must be 'inner', 'outer', or 'edge', aborting.")));
        }
    };
    Ok(json!({ "dist": d, "mode": mode }))
}

fn exec_mask_feather(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let dist = p.get("dist").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let mode = match p.get("mode").and_then(Value::as_str).unwrap_or("outer") {
        "inner" => FeatherMode::Inner,
        "edge" => FeatherMode::Edge,
        _ => FeatherMode::Outer,
    };
    let mut m = mask_of(e)?;
    m.feather(dist, mode).map_err(|err| Error::param("mask_feather", err))?;
    put_mask(e, m);
    Ok(Outcome::default())
}

// --------------------------------------------------------------------------- mask_fmul

fn parse_mask_fmul(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [v] = pos.as_slice() else { return Err(words::usage_err("mask_fmul factor")) };
    let f: f32 = v.parse().map_err(|_| Error::param("factor", format!("Invalid argument {v}, factor must be >= 0, aborting.")))?;
    if !f.is_finite() || f < 0.0 {
        return Err(Error::param("factor", format!("Invalid argument {v}, factor must be >= 0, aborting.")));
    }
    Ok(json!({ "factor": f }))
}

fn exec_mask_fmul(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let f = p.get("factor").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let mut m = mask_of(e)?;
    m.scale(f);
    put_mask(e, m);
    Ok(Outcome::default())
}

// --------------------------------------------------------------------------- mask_invert

fn exec_mask_invert(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let mut m = mask_of(e)?;
    m.invert();
    put_mask(e, m);
    Ok(Outcome::default())
}

// --------------------------------------------------------------------------- mask_from_channel

fn parse_mask_from_channel(args: &[String]) -> Result<Value> {
    let channel = match words::opt(args, "channel") {
        Some(v) => {
            let c: i64 = v
                .trim()
                .parse()
                .map_err(|_| Error::param("channel", format!("Invalid argument -channel={v}, channel must be 0-2, aborting.")))?;
            if !(0..=2).contains(&c) {
                return Err(Error::param("channel", format!("Invalid argument -channel={v}, channel must be 0-2, aborting.")));
            }
            c
        }
        None => {
            return Err(Error::param("channel", "Channel (-channel=) is required, aborting."));
        }
    };
    Ok(json!({
        "channel": channel,
        "bitdepth": parse_bitdepth(args)?,
        "invert": words::flag(args, "invert"),
        "autostretch": words::flag(args, "autostretch"),
        "filename": words::opt(args, "filename"),
    }))
}

fn exec_mask_from_channel(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let channel = p.get("channel").and_then(Value::as_i64).unwrap_or(0).max(0) as usize;
    let bitpix = bitdepth_or(p, e)?;
    let (mut channels, width, height) = match p.get("filename").and_then(Value::as_str) {
        Some(name) if !name.is_empty() => channels_of_file(e, name)?,
        _ => {
            let img = e.image()?;
            (channels_of(e)?, img.width(), img.height())
        }
    };
    let (img_w, img_h) = {
        let img = e.image()?;
        (img.width(), img.height())
    };
    if width != img_w || height != img_h {
        return Err(Error::param(
            "filename",
            format!("Mask image dimensions ({width}x{height}) do not match target image ({img_w}x{img_h})"),
        ));
    }
    if channel >= channels.len() {
        return Err(Error::param("channel", format!("Channel {channel} not available in source image (has {} channels)", channels.len())));
    }
    // `-autostretch` stretches the source image first, otherwise the channel is crushed.
    if p.get("autostretch").and_then(Value::as_bool).unwrap_or(false) {
        autostretch_channels(&mut channels, width, height);
    }
    let mut m = Mask::from_channel(width, height, &channels[channel], bitpix)
        .ok_or_else(|| Error::param("bitdepth", "Invalid argument, bitdepth must be 8, 16 or 32, aborting."))?;
    if p.get("invert").and_then(Value::as_bool).unwrap_or(false) {
        m.invert();
    }
    put_mask(e, m);
    e.mask_visible = true;
    Ok(Outcome::default())
}

// --------------------------------------------------------------------------- mask_from_lum

fn parse_mask_from_lum(args: &[String]) -> Result<Value> {
    let weight = |k: &str| -> Result<Option<f32>> {
        match words::opt(args, k) {
            Some(v) => {
                let w: f32 = v.parse().map_err(|_| Error::param(k, format!("Invalid argument -{k}={v}, aborting.")))?;
                if !(0.0..=1.0).contains(&w) {
                    return Err(Error::param(k, format!("Invalid argument -{k}={v}, weight must be 0-1, aborting.")));
                }
                Ok(Some(w))
            }
            None => Ok(None),
        }
    };
    let (rw, gw, bw) = (weight("rw")?, weight("gw")?, weight("bw")?);
    let human = words::flag(args, "human");
    let even = words::flag(args, "even");
    if human && even {
        return Err(Error::param("mask_from_lum", "Cannot specify both -human and -even options, aborting."));
    }
    let any_weight = rw.is_some() || gw.is_some() || bw.is_some();
    if (human || even) && any_weight {
        return Err(Error::param("mask_from_lum", "Cannot specify custom weights with -human or -even options, aborting."));
    }
    if any_weight && !(rw.is_some() && gw.is_some() && bw.is_some()) {
        return Err(Error::param("mask_from_lum", "All three weights (-rw, -gw, -bw) must be specified, aborting."));
    }
    Ok(json!({
        "human": human,
        "even": even,
        "rw": rw,
        "gw": gw,
        "bw": bw,
        "invert": words::flag(args, "invert"),
        "autostretch": words::flag(args, "autostretch"),
        "filename": words::opt(args, "filename"),
        "bitdepth": parse_bitdepth(args)?,
    }))
}

fn exec_mask_from_lum(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let bitpix = bitdepth_or(p, e)?;
    let (mut channels, width, height) = match p.get("filename").and_then(Value::as_str) {
        Some(name) if !name.is_empty() => channels_of_file(e, name)?,
        _ => {
            let img = e.image()?;
            (channels_of(e)?, img.width(), img.height())
        }
    };
    let (img_w, img_h) = {
        let img = e.image()?;
        (img.width(), img.height())
    };
    if width != img_w || height != img_h {
        return Err(Error::param(
            "filename",
            format!("Mask image dimensions ({width}x{height}) do not match target image ({img_w}x{img_h})"),
        ));
    }
    if p.get("autostretch").and_then(Value::as_bool).unwrap_or(false) {
        autostretch_channels(&mut channels, width, height);
    }
    let get = |k: &str| number(p, k).map(|v| v.map(|v| v as f32));
    let mut m = if p.get("even").and_then(Value::as_bool).unwrap_or(false) {
        Mask::from_luminance_even(width, height, &channels, bitpix)
    } else if p.get("human").and_then(Value::as_bool).unwrap_or(false) {
        Mask::from_luminance_human(width, height, &channels, bitpix)
    } else if let (Some(rw), Some(gw), Some(bw)) = (get("rw")?, get("gw")?, get("bw")?) {
        Mask::from_luminance(width, height, &channels, [rw, gw, bw], bitpix)
    } else {
        // Without options the human weights are the default (masks.c, `mask_from_lum_hook`).
        Mask::from_luminance_human(width, height, &channels, bitpix)
    }
    .ok_or_else(|| Error::param("mask_from_lum", "Failed to create mask from luminance"))?;
    if p.get("invert").and_then(Value::as_bool).unwrap_or(false) {
        m.invert();
    }
    put_mask(e, m);
    e.mask_visible = true;
    Ok(Outcome::default())
}

// --------------------------------------------------------------------------- mask_from_color

fn parse_mask_from_color(args: &[String]) -> Result<Value> {
    let required = |k: &str, what: &str| -> Result<f32> {
        let Some(v) = words::opt(args, k) else {
            return Err(Error::param(k, format!("{what} must be specified, aborting.")));
        };
        let x: f32 = v.parse().map_err(|_| Error::param(k, format!("Invalid argument -{k}={v}, {what} must be 0-1, aborting.")))?;
        if !(0.0..=1.0).contains(&x) {
            return Err(Error::param(k, format!("Invalid argument -{k}={v}, {what} must be 0-1, aborting.")));
        }
        Ok(x)
    };
    let optional = |k: &str, what: &str| -> Result<Option<f32>> {
        match words::opt(args, k) {
            Some(v) => {
                let x: f32 = v.parse().map_err(|_| Error::param(k, format!("Invalid argument -{k}={v}, {what} must be 0-1, aborting.")))?;
                if !(0.0..=1.0).contains(&x) {
                    return Err(Error::param(k, format!("Invalid argument -{k}={v}, {what} must be 0-1, aborting.")));
                }
                Ok(Some(x))
            }
            None => Ok(None),
        }
    };
    let cr = required("cr", "chroma center red")?;
    let cg = required("cg", "chroma center green")?;
    let cb = required("cb", "chroma center blue")?;
    let tol = required("tol", "chroma tolerance")?;
    let lum_min = optional("lum_min", "luminance minimum")?.unwrap_or(0.0);
    let lum_max = optional("lum_max", "luminance maximum")?.unwrap_or(1.0);
    if lum_min > lum_max {
        return Err(Error::param("mask_from_color", "Luminance minimum cannot be greater than luminance maximum, aborting."));
    }
    let fr = match words::opt(args, "fr") {
        Some(v) => {
            let r: i64 =
                v.parse().map_err(|_| Error::param("fr", format!("Invalid argument -fr={v}, feather radius must be >= 0, aborting.")))?;
            if r < 0 {
                return Err(Error::param("fr", format!("Invalid argument -fr={v}, feather radius must be >= 0, aborting.")));
            }
            r as u64
        }
        None => 0,
    };
    Ok(json!({
        "cr": cr,
        "cg": cg,
        "cb": cb,
        "tol": tol,
        "lum_min": lum_min,
        "lum_max": lum_max,
        "fr": fr,
        "invert": words::flag(args, "invert"),
        "bitdepth": parse_bitdepth(args)?,
    }))
}

fn exec_mask_from_color(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let (width, height) = {
        let img = e.image()?;
        if img.channels() != 3 {
            return Err(Error::param("mask_from_color", "Color mask requires RGB image"));
        }
        (img.width(), img.height())
    };
    let channels = channels_of(e)?;
    let bitpix = bitdepth_or(p, e)?;
    let g = |k: &str| p.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let mut m = Mask::from_chromaticity_luminance(
        width,
        height,
        &channels,
        [g("cr"), g("cg"), g("cb")],
        g("tol"),
        [g("lum_min"), g("lum_max")],
        p.get("fr").and_then(Value::as_u64).unwrap_or(0) as usize,
        false,
        bitpix,
    )
    .ok_or_else(|| Error::param("mask_from_color", "Failed to create mask from colour"))?;
    if p.get("invert").and_then(Value::as_bool).unwrap_or(false) {
        m.invert();
    }
    put_mask(e, m);
    e.mask_visible = true;
    Ok(Outcome::default())
}

// --------------------------------------------------------------------------- mask_from_stars

fn parse_mask_from_stars(args: &[String]) -> Result<Value> {
    let channel = match words::positionals(args).first() {
        Some(v) => {
            let c: i64 =
                v.trim().parse().map_err(|_| Error::param("channel", format!("Invalid argument {v}, channel must be 0-2, aborting.")))?;
            if !(0..=2).contains(&c) {
                return Err(Error::param("channel", format!("Invalid argument {v}, channel must be 0-2, aborting.")));
            }
            c
        }
        None => {
            return Err(words::usage_err("mask_from_stars channel -r= {-invert} {-feather=} {-bitdepth=}"));
        }
    };
    let Some(v) = words::opt(args, "r") else {
        return Err(Error::param("r", "Radius factor (-r=) is required, aborting."));
    };
    let r: f32 = v.parse().map_err(|_| Error::param("r", format!("Invalid argument -r={v}, aborting.")))?;
    if !(r > 0.0 && r <= 100.0) {
        return Err(Error::param("r", format!("Invalid argument -r={v}, aborting.")));
    }
    let feather = match words::opt(args, "feather") {
        Some(v) => {
            let f: f32 = v.parse().map_err(|_| Error::param("feather", format!("Invalid argument -feather={v}, aborting.")))?;
            if !(0.0..=2000.0).contains(&f) {
                return Err(Error::param("feather", format!("Invalid argument -feather={v}, aborting.")));
            }
            f
        }
        None => 0.0,
    };
    Ok(json!({
        "channel": channel,
        "r": r,
        "feather": feather,
        "invert": words::flag(args, "invert"),
        "bitdepth": parse_bitdepth(args)?,
    }))
}

/// `mask_create_from_stars`: a filled disc of diameter `r * FWHM` around every detected star.
///
/// The found stars live in the engine's bottom-up memory order, so their rows are flipped back into
/// the top-down frame of the engine mask.
fn exec_mask_from_stars(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let n_fwhm = p.get("r").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let bitpix = bitdepth_or(p, e)?;
    let (width, height, mono) = {
        let img = e.image()?;
        (img.width(), img.height(), img.channels() == 1)
    };
    if bitpix != 8 && bitpix != 16 && bitpix != 32 {
        return Err(Error::param("bitdepth", "bitdepth must be 8, 16 or 32"));
    }
    // the engine runs the finder on the green layer of a colour image and on the only layer of a mono.
    let layer = if mono { 0 } else { 1 };
    let channels = channels_of(e)?;
    let data = channels.get(layer).cloned().unwrap_or_default();
    let (st, _) = image_statistics(e.image()?, layer as i32, None, STATS_BASIC)?;
    let st = st.ok_or_else(|| Error::param("mask_from_stars", "Star detection failed"))?;
    let lay = astrot_register::Layer {
        data: &data,
        width,
        height,
        mono,
        ushort: false,
        byte: false,
        median: st.median,
        bgnoise: st.bgnoise,
        max: st.max,
        norm_value: st.norm_value,
    };
    let res = astrot_register::find_stars(&lay, layer, &e.starfinder, None);
    if res.stars.is_empty() {
        return Err(Error::param("mask_from_stars", "No stars detected in the image."));
    }
    let mut values = vec![0.0f32; width * height];
    for s in &res.stars {
        let fwhm = ((s.fwhmx + s.fwhmy) / 2.0) as f32;
        let radius = n_fwhm * fwhm / 2.0;
        // The FITS position of the star (pixel centres at +0.5, rows from the bottom), not the
        // centre inside its fitting box (`x0`, `y0`).
        let (cx, cy) = ((s.xpos - 0.5) as f32, (s.ypos - 0.5) as f32);
        let xmin = 0i64.max((cx.round() - radius).floor() as i64);
        let xmax = (width as i64 - 1).min((cx.round() + radius).ceil() as i64);
        let ymin = 0i64.max((cy.round() - radius).floor() as i64);
        let ymax = (height as i64 - 1).min((cy.round() + radius).ceil() as i64);
        let r2 = radius * radius;
        for yy in ymin..=ymax {
            for xx in xmin..=xmax {
                let dx = xx as f32 - cx;
                let dy = yy as f32 - cy;
                if dx * dx + dy * dy <= r2 {
                    let row = (height as i64 - 1 - yy).clamp(0, height as i64 - 1) as usize;
                    values[row * width + xx as usize] = 1.0;
                }
            }
        }
    }
    let mut m =
        Mask::from_normalized(width, height, bitpix, &values).ok_or_else(|| Error::param("bitdepth", "bitdepth must be 8, 16 or 32"))?;
    let feather = p.get("feather").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    if feather > 0.0 {
        m.feather(feather, FeatherMode::Outer).map_err(|err| Error::param("feather", err))?;
    }
    if p.get("invert").and_then(Value::as_bool).unwrap_or(false) {
        m.invert();
    }
    let n = res.stars.len();
    put_mask(e, m);
    e.mask_visible = true;
    Ok(Outcome::msg(format!("Creating mask from {n} stars (n_fwhm = {n_fwhm:.2})...")))
}

// --------------------------------------------------------------------------- mask_threshold

fn parse_mask_threshold(args: &[String]) -> Result<Value> {
    let f = |k: &str| -> Result<Option<f32>> {
        match words::opt(args, k) {
            Some(v) => v.parse::<f32>().map(Some).map_err(|_| Error::param(k, format!("Invalid argument -{k}={v}, aborting."))),
            None => Ok(None),
        }
    };
    let (lo, hi) = (f("lo")?, f("hi")?);
    if let (Some(lo), Some(hi)) = (lo, hi)
        && lo >= hi
    {
        return Err(Error::param("mask_threshold", "Low value must be less than high value, aborting."));
    }
    Ok(json!({ "lo": lo, "hi": hi, "fr": f("fr")? }))
}

fn exec_mask_threshold(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mut m = mask_of(e)?;
    let max = m.max_value();
    let lo = number(p, "lo")?.map(|v| v as f32).unwrap_or(0.0);
    let hi = number(p, "hi")?.map(|v| v as f32).unwrap_or(max);
    let fr = number(p, "fr")?.map(|v| v as f32).unwrap_or(0.0);
    if lo >= hi {
        return Err(Error::param("mask_threshold", "Low value must be less than high value, aborting."));
    }
    if fr < 0.0 || fr > max {
        return Err(Error::param("mask_threshold", "Feathering range is outside mask value range, aborting."));
    }
    m.threshold(lo, hi, fr).map_err(|err| Error::param("mask_threshold", err))?;
    put_mask(e, m);
    Ok(Outcome::default())
}

// --------------------------------------------------------------------------- `-mask` blending

/// The commands that accept `-mask` in the engine (`command.c`: `gboolean mask_aware`).
/// After such a command the processed image is blended with the image as it was before,
/// pixel by pixel, with the mask weights as the alpha (`blend_fits_with_mask` of
/// `src/core/processing.c`). The flag is handled once by the engine, so no command of the
/// list has to know about it.
pub(crate) const MASK_AWARE: &[&str] = &[
    "addmax",
    "asinh",
    "autoghs",
    "autostretch",
    "clahe",
    "ddp",
    "denoise",
    "epf",
    "fdiv",
    "ffill",
    "fill",
    "fmedian",
    "fmul",
    "gauss",
    "ght",
    "iadd",
    "idiv",
    "imul",
    "invght",
    "invmodasinh",
    "isub",
    "linstretch",
    "modasinh",
    "mtf",
    "neg",
    "offset",
    "rgradient",
    "scnr",
    "saturation",
    "deconv",
    "thresh",
    "unpurple",
    "unsharp",
];

/// The commands whose result is not limited by the mask of the image.
const WHOLE_FRAME: &[&str] = &[
    // they blend through the mask themselves
    "clahe",
    "ghs",
    // they move the pixels: the old and the new frame do not lie on each other
    "addwcs",
    "autocrop",
    "binning",
    "binxy",
    "crop",
    "crop_rotate",
    "derotate",
    "eqcrop",
    "healpix",
    "hips_fetch",
    "mirror",
    "mirrorx_single",
    "planetproj",
    "platesolve",
    "resample",
    "resizecanvas",
    "rgbalign",
    "rotate",
    "unwarp",
    // they change what the samples stand for
    "calibrate_single",
    "debayer",
    "extract",
    "extract_green",
    "extract_ha",
    "extract_haoiii",
    "extract_luminance",
    "fftd",
    "ffti",
    "icc_assign",
    "icc_convert_to",
    "icc_remove",
    "merge_cfa",
    "split",
    "split_cfa",
    // they build an image out of several
    "blend",
    "continuum_pipeline",
    "continuum_subtract",
    "hdr",
    "livestack",
    "nb_integration",
    "nb_rgb_stars",
    "perfectpalette",
    "rgbcomp",
    "star_recomposition",
    "wcs_mosaic_builder",
    // they draw over the image, or have a region of their own
    "annotate",
    "annotate_objects",
    "correction_brush",
    "signature_insert",
];

/// Whether what a window makes of the image is kept only where the mask of the image lets it
/// through: every command that changes the samples in place does, except the ones above, a
/// command that has blended already (`-mask`), a formula that reads the mask itself, and the
/// layers and masks some tools show or write in place of their result.
pub fn limited_by_mask(name: &str, params: &Value) -> bool {
    let blended = super::mask_aware(name) && params.get("mask") == Some(&Value::Bool(true));
    let reads_mask = name == "pm" && params.get("expression").and_then(Value::as_str).is_some_and(|x| x.contains("mask("));
    let text = |key: &str, whole: &str| params.get(key).and_then(Value::as_str).is_some_and(|v| !v.is_empty() && v != whole);
    let layer = match name {
        "freqsep" => text("output", "combined"),
        "multiscale_decomp" => text("view", "final"),
        "selective_color" => params.get("show_mask") == Some(&Value::Bool(true)),
        _ => false,
    };
    !blended && !reads_mask && !layer && !WHOLE_FRAME.contains(&name)
}

/// `blend_fits_with_mask`: the planes computed by the command, the planes as they were before
/// it and the mask of the image (`[0, 1]` weights plus the depth they are stored at).
///
/// The USHORT form of the reference works on WORDs and is reproduced on the integers, so the
/// result is bit-identical there too; the float form is the linear interpolation.
pub(crate) fn blend_processed(e: &mut Engine, original: &Image, use_byte_depth: bool) {
    let Some(mask) = e.mask.clone() else { return };
    let values = &mask[..];
    let bitpix = e.mask_bitpix;
    let Some(img) = e.image.as_mut() else { return };
    let n = img.width() * img.height();
    if values.len() != n {
        return;
    }
    let max = if use_byte_depth { 255.0f32 } else { 65535.0f32 };
    let integer_blend = use_byte_depth || super::plan_ushort(img);
    for (c, plane) in img.planes_mut().enumerate() {
        let Some(orig) = original.plane(c) else { continue };
        if orig.len() != plane.len() {
            continue;
        }
        if integer_blend {
            crate::parx::each_mut_enum(&mut plane[..n], |i, plane_at| {
                let oc = (orig[i] * max).round().clamp(0.0, max) as u32;
                let fc = ((*plane_at) * max).round().clamp(0.0, max) as u32;
                let out = match bitpix {
                    8 => {
                        let m = (values[i] * 255.0).round().clamp(0.0, 255.0) as u32;
                        ((fc * m + oc * (255 - m)) * 257) >> 16
                    }
                    16 => {
                        let m = (values[i] * 65535.0).round().clamp(0.0, 65535.0) as u32;
                        (fc * m + oc * (65535 - m)) >> 16
                    }
                    _ => {
                        let alpha = values[i];
                        let blended = oc as f32 + alpha * (fc as f32 - oc as f32);
                        (blended.clamp(0.0, max) + 0.5) as u32
                    }
                };
                (*plane_at) = out.min(max as u32) as f32 / max;
            });
        } else {
            crate::parx::each_mut_enum(&mut plane[..n], |i, plane_at| {
                let alpha = values[i];
                (*plane_at) = orig[i] + alpha * ((*plane_at) - orig[i]);
            });
        }
    }
}

// --------------------------------------------------------------------------- mask_from_gradient

/// `mask_from_gradient_activate` (`src/gui-gtk4/`actions`.c`): the engine exposes the
/// replacement of the mask with its own gradient only as a GUI action, so AstroT gives the
/// same operation a command name.
fn exec_mask_from_gradient(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let mut m = mask_of(e)?;
    let max = m.from_gradient().map_err(|err| Error::param("mask_from_gradient", err))?;
    put_mask(e, m);
    Ok(Outcome::msg(format!("Mask updated with its gradient (max gradient: {max:.3})")))
}

// --------------------------------------------------------------------------- registry

pub(crate) fn specs() -> Vec<CommandSpec> {
    use Origin::Engine;
    let s = |name, usage, summary, needs_image, parse, exec| CommandSpec {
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
        s("clear_mask", "clear_mask", "Remove the mask of the loaded image", false, parse_none, exec_clear_mask),
        s(
            "mask_autostretch",
            "mask_autostretch",
            "Stretch the mask with the linked midtones balance",
            true,
            parse_none,
            exec_mask_autostretch,
        ),
        s(
            "mask_bitpix",
            "mask_bitpix 8|16|32",
            "Change the storage depth of the mask to 8, 16 or 32 bits",
            true,
            parse_mask_bitpix,
            exec_mask_bitpix,
        ),
        s("mask_blur", "mask_blur -r=", "Gaussian blur of the mask", true, parse_mask_blur, exec_mask_blur),
        s(
            "mask_feather",
            "mask_feather -dist= {-mode=}",
            "Feather the mask boundary inwards, outwards or on both sides",
            true,
            parse_mask_feather,
            exec_mask_feather,
        ),
        s("mask_fmul", "mask_fmul factor", "Multiply every mask weight by a factor", true, parse_mask_fmul, exec_mask_fmul),
        s(
            "mask_from_channel",
            "mask_from_channel -channel= {-bitdepth=} {-invert} {-autostretch} {-filename=}",
            "Build the mask from one channel of the image or of another file",
            true,
            parse_mask_from_channel,
            exec_mask_from_channel,
        ),
        s(
            "mask_from_color",
            "mask_from_color -cr= -cg= -cb= -tol= {-lum_min=} {-lum_max=} {-fr=} {-invert} {-bitdepth=}",
            "Select the pixels of a colour range (chromaticity plus luminance) into the mask",
            true,
            parse_mask_from_color,
            exec_mask_from_color,
        ),
        s(
            "mask_from_gradient",
            "mask_from_gradient",
            "Replace the mask with the magnitude of its Sobel gradient",
            true,
            parse_none,
            exec_mask_from_gradient,
        ),
        s(
            "mask_from_lum",
            "mask_from_lum {-even} {-human} {-rw=} {-gw=} {-bw=} {-invert} {-autostretch} {-filename=} {-bitdepth=}",
            "Build the mask from the weighted luminance of the image",
            true,
            parse_mask_from_lum,
            exec_mask_from_lum,
        ),
        s(
            "mask_from_stars",
            "mask_from_stars channel -r= {-invert} {-feather=} {-bitdepth=}",
            "Fill a disc of r times the FWHM on every detected star",
            true,
            parse_mask_from_stars,
            exec_mask_from_stars,
        ),
        s("mask_invert", "mask_invert", "Invert every mask weight", true, parse_none, exec_mask_invert),
        s(
            "mask_threshold",
            "mask_threshold {-lo=} {-hi=} {-fr=}",
            "Keep the mask weights inside a range, optionally feathered",
            true,
            parse_mask_threshold,
            exec_mask_threshold,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn engine_with_image(w: usize, h: usize, channels: usize) -> Engine {
        let mut e = Engine::new();
        let data: Vec<f32> = (0..w * h * channels).map(|i| (i % 97) as f32 / 97.0).collect();
        let img = Image::from_planar(w, h, channels, data).expect("image");
        e.image = Some(img);
        e
    }

    fn run(e: &mut Engine, line: &str) -> String {
        match e.exec_line(line) {
            Ok(_) => String::new(),
            Err(err) => err.to_string(),
        }
    }

    /// `-mask` of a float image: `blend_fits_with_mask` keeps `oc + alpha * (fc - oc)`, so the
    /// pixels the mask covers are processed and the others stay as they were.
    #[test]
    fn the_mask_flag_blends_a_float_image_alpha() {
        let mut e = Engine::new();
        let mut img = Image::new(4, 1, 1).expect("image");
        img.data_mut().copy_from_slice(&[0.5, 0.5, 0.5, 0.5]);
        img.meta.plan_float = true;
        e.image = Some(img);
        e.mask = Some(vec![1.0, 0.0, 0.5, 0.25].into());
        e.mask_bitpix = 32;
        assert_eq!(run(&mut e, "fmul 2 -mask"), "");
        let values = e.image.as_ref().expect("image").data().to_vec();
        assert!((values[0] - 1.0).abs() < 1e-6, "{values:?}");
        assert!((values[1] - 0.5).abs() < 1e-6, "{values:?}");
        assert!((values[2] - 0.75).abs() < 1e-6, "{values:?}");
        assert!((values[3] - 0.625).abs() < 1e-6, "{values:?}");
    }

    /// A 32-bit file just opened keeps its precision and its values above one.
    #[test]
    fn the_mask_flag_keeps_the_precision_of_a_float_file() {
        let mut e = Engine::new();
        let mut img = Image::new(3, 1, 1).expect("image");
        img.data_mut().copy_from_slice(&[0.002_712_3, 0.002_712_3, 0.6]);
        img.meta.source_format = Some(astrot_core::SampleFormat::F32);
        e.image = Some(img);
        e.mask = Some(vec![0.0, 0.5, 1.0].into());
        assert_eq!(run(&mut e, "gauss 0.01 -mask"), "");
        assert!((e.image.as_ref().expect("image").data()[0] - 0.002_712_3).abs() < 1e-9);
        assert_eq!(run(&mut e, "fmul 2 -mask"), "");
        let v = e.image.as_ref().expect("image").data().to_vec();
        assert!((v[1] - 0.004_068_45).abs() < 1e-7 && (v[2] - 1.2).abs() < 1e-6, "{v:?}");
        for line in ["curves -points=0:0,1:1 -mask", "abe -mask", "crop 0 0 1 1 -mask"] {
            assert!(run(&mut e, line).contains("-mask"), "{line}");
        }
    }

    /// The same on a 16-bit integer image: the reference blends WORDs,
    /// `(fc * m + oc * (65535 - m)) >> 16`, then stores the result in the image.
    #[test]
    fn the_mask_flag_blends_a_word_image_in_integers() {
        let mut e = Engine::new();
        let mut img = Image::new(3, 1, 1).expect("image");
        img.data_mut().copy_from_slice(&[0.5, 0.5, 0.5]);
        img.meta.plan_float = false;
        img.meta.source_format = Some(astrot_core::SampleFormat::U16);
        e.image = Some(img);
        e.mask = Some(vec![1.0, 0.0, 0.5].into());
        e.mask_bitpix = 16;
        // `mtf 0 0.25 1` sends 0.5 to 0.75 and keeps the image in integers.
        assert_eq!(run(&mut e, "mtf 0 0.25 1 -mask"), "");
        let values = e.image.as_ref().expect("image").data().to_vec();
        // Nothing of the processed image where the mask is zero, all of it where it is one.
        assert!((values[0] - 0.75).abs() < 2.0 / 65535.0, "{values:?}");
        assert!((values[1] - 0.5).abs() < 2.0 / 65535.0, "{values:?}");
        assert!((values[2] - 0.625).abs() < 2.0 / 65535.0, "{values:?}");
    }

    /// `-mask` without a mask is not an error: the command runs on the whole image, as the
    /// reference does when `com.mask` is empty.
    #[test]
    fn the_mask_flag_without_a_mask_processes_everything() {
        let mut e = Engine::new();
        let mut img = Image::new(2, 1, 1).expect("image");
        img.data_mut().copy_from_slice(&[0.5, 0.5]);
        img.meta.plan_float = true;
        e.image = Some(img);
        assert_eq!(run(&mut e, "fmul 2 -mask"), "");
        let values = e.image.as_ref().expect("image").data().to_vec();
        assert!((values[0] - 1.0).abs() < 1e-6, "{values:?}");
        assert!((values[1] - 1.0).abs() < 1e-6, "{values:?}");
    }

    /// The flag only exists for the commands of the reference's list: everywhere else it is an
    /// unknown argument, as it is for the engine.
    #[test]
    fn a_command_outside_the_list_refuses_the_mask_flag() {
        let mut e = engine_with_image(4, 4, 1);
        let err = run(&mut e, "crop 0 0 2 2 -mask");
        assert!(err.contains("mask"), "{err}");
        // The listed ones take it in any position.
        for line in ["fmul -mask 2", "fmul 2 -mask"] {
            let mut e = engine_with_image(4, 4, 1);
            assert_eq!(run(&mut e, line), "", "{line}");
        }
    }

    #[test]
    fn channel_mask_round_trip_and_clear() {
        let mut e = engine_with_image(8, 8, 1);
        assert_eq!(run(&mut e, "mask_from_channel -channel=0"), "");
        assert!(e.mask.is_some());
        assert_eq!(e.mask_bitpix, 32);
        let before = e.mask.clone().unwrap();
        assert_eq!(run(&mut e, "mask_invert"), "");
        let after = e.mask.clone().unwrap();
        for i in 0..before.len() {
            assert!((before[i] + after[i] - 1.0).abs() < 1e-6);
        }
        assert_eq!(run(&mut e, "mask_fmul 0.5"), "");
        assert!((e.mask.as_ref().unwrap()[3] - after[3] * 0.5).abs() < 1e-6);
        assert_eq!(run(&mut e, "clear_mask"), "");
        assert!(e.mask.is_none());
        // Once the mask is gone the commands refuse with the engine's message.
        let err = run(&mut e, "mask_invert");
        assert!(err.contains("No mask present, aborting."), "{err}");
    }

    #[test]
    fn mask_bitpix_quantizes_the_weights() {
        let mut e = engine_with_image(4, 4, 1);
        run(&mut e, "mask_from_channel -channel=0");
        assert_eq!(run(&mut e, "mask_bitpix 8"), "");
        assert_eq!(e.mask_bitpix, 8);
        for x in e.mask.as_ref().unwrap() {
            let q = (x * 255.0).round();
            assert!((x - q / 255.0).abs() < 1e-6);
        }
        let err = run(&mut e, "mask_bitpix 7");
        assert!(err.contains("bitdepth must be 8, 16 or 32"), "{err}");
    }

    #[test]
    fn threshold_and_feather_validate_their_ranges() {
        let mut e = engine_with_image(8, 8, 1);
        run(&mut e, "mask_from_channel -channel=0");
        let err = run(&mut e, "mask_threshold -lo=0.9 -hi=0.1");
        assert!(err.contains("Low value must be less than high value"), "{err}");
        assert_eq!(run(&mut e, "mask_threshold -lo=0.2 -hi=0.8"), "");
        let err = run(&mut e, "mask_feather -dist=2 -mode=wrong");
        assert!(err.contains("mode must be 'inner', 'outer', or 'edge'"), "{err}");
        assert_eq!(run(&mut e, "mask_feather -dist=2 -mode=edge"), "");
        let err = run(&mut e, "mask_blur");
        assert!(err.contains("Radius parameter (-radius=) is required"), "{err}");
        assert_eq!(run(&mut e, "mask_blur -r=1.5"), "");
    }

    #[test]
    fn mask_from_color_needs_rgb_and_a_valid_centre() {
        let mut e = engine_with_image(4, 4, 1);
        let err = run(&mut e, "mask_from_color -cr=0.6 -cg=0.2 -cb=0.2 -tol=0.1");
        assert!(err.contains("Color mask requires RGB image"), "{err}");
        let mut e = engine_with_image(4, 4, 3);
        let err = run(&mut e, "mask_from_color -cr=0 -cg=0 -cb=0 -tol=0.1");
        assert!(err.contains("Failed to create mask from colour"), "{err}");
        assert_eq!(run(&mut e, "mask_from_color -cr=0.6 -cg=0.2 -cb=0.2 -tol=0.5"), "");
        assert!(e.mask.is_some());
    }

    #[test]
    fn luminance_weights_follow_the_plan_defaults() {
        let mut e = engine_with_image(4, 4, 3);
        // -human and -even exclude each other, and both exclude custom weights.
        let err = run(&mut e, "mask_from_lum -human -even");
        assert!(err.contains("Cannot specify both -human and -even"), "{err}");
        let err = run(&mut e, "mask_from_lum -human -rw=0.5");
        assert!(err.contains("Cannot specify custom weights"), "{err}");
        let err = run(&mut e, "mask_from_lum -rw=0.5");
        assert!(err.contains("All three weights (-rw, -gw, -bw) must be specified"), "{err}");
        assert_eq!(run(&mut e, "mask_from_lum"), "");
        let default = e.mask.clone().unwrap();
        assert_eq!(run(&mut e, "mask_from_lum -human"), "");
        assert_eq!(default, e.mask.clone().unwrap());
        assert_eq!(run(&mut e, "mask_from_lum -even"), "");
        assert_ne!(default, e.mask.clone().unwrap());
    }

    #[test]
    fn mask_commands_are_registered() {
        let e = Engine::new();
        for name in [
            "clear_mask",
            "mask_autostretch",
            "mask_bitpix",
            "mask_blur",
            "mask_feather",
            "mask_fmul",
            "mask_from_channel",
            "mask_from_color",
            "mask_from_gradient",
            "mask_from_lum",
            "mask_from_stars",
            "mask_invert",
            "mask_threshold",
        ] {
            assert!(e.find(name).is_some(), "{name} is not registered");
        }
    }
}
