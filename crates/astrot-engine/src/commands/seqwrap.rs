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

use astrot_core::{CardValue, Error, Result};
use astrot_ops::Interpolation;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::seqproc::{self, SeqJob, frame_engine, take_prefix};
use super::sequence::load_sequence;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Serialize, Deserialize)]
struct Wrapped {
    seq: String,
    prefix: String,
    inner: Value,
}

fn parse_wrapped(args: &[String], usage: &str, default_prefix: &str, inner: fn(&[String]) -> Result<Value>) -> Result<Value> {
    let (seq, rest) = args.split_first().ok_or_else(|| words::usage_err(usage))?;
    let (prefix, rest) = take_prefix(rest)?;
    let inner = inner(&rest)?;
    ser(&Wrapped { seq: seq.clone(), prefix: prefix.unwrap_or_else(|| default_prefix.to_string()), inner })
}

fn exec_wrapped(e: &mut Engine, v: &Value, inner_cmd: &str, description: &'static str) -> Result<Outcome> {
    let p: Wrapped = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    let job = SeqJob {
        description,
        prefixes: vec![p.prefix.clone()],
        seq_for: Some(0),
        stop_on_error: false,
        format: seqproc::orig_bitpix_format,
    };
    let parent: &Engine = e;
    seqproc::run(parent, &seq, &job, &mut |i, img| {
        let mut sub = frame_engine(parent, img, seq.image_path(i));
        sub.exec_json(inner_cmd, &p.inner)?;
        Ok(vec![sub.image.take().ok_or(Error::NoImage)?])
    })
}

macro_rules! wrap {
    ($parse:ident, $exec:ident, $usage:expr, $prefix:expr, $inner_parse:path, $inner:expr, $desc:expr) => {
        fn $parse(a: &[String]) -> Result<Value> {
            parse_wrapped(a, $usage, $prefix, $inner_parse)
        }
        fn $exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
            exec_wrapped(e, v, $inner, $desc)
        }
    };
}

wrap!(
    parse_seqmtf,
    exec_seqmtf,
    "seqmtf sequencename low mid high [channels] [-prefix=]",
    "mtf_",
    super::stretch::parse_mtf,
    "mtf",
    "Midtone Transfer Function"
);
wrap!(
    parse_seqght,
    exec_seqght,
    "seqght sequence -D= [-B=] [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]",
    "stretch_",
    super::stretch::parse_ght,
    "ght",
    "Generalised Hyperbolic Transfer Function"
);
wrap!(
    parse_seqinvght,
    exec_seqinvght,
    "seqinvght sequence -D= [-B=] [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]",
    "stretch_",
    super::stretch::parse_invght,
    "invght",
    "Generalised Hyperbolic Transfer Function"
);
wrap!(
    parse_seqmodasinh,
    exec_seqmodasinh,
    "seqmodasinh sequence -D= [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]",
    "stretch_",
    super::stretch::parse_modasinh,
    "modasinh",
    "Generalised Hyperbolic Transfer Function"
);
wrap!(
    parse_seqinvmodasinh,
    exec_seqinvmodasinh,
    "seqinvmodasinh sequence -D= [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]",
    "stretch_",
    super::stretch::parse_invmodasinh,
    "invmodasinh",
    "Generalised Hyperbolic Transfer Function"
);
wrap!(
    parse_seqlinstretch,
    exec_seqlinstretch,
    "seqlinstretch sequence -BP= [channels] [-sat] [-prefix=]",
    "stretch_",
    super::stretch::parse_linstretch,
    "linstretch",
    "Generalised Hyperbolic Transfer Function"
);

// ------------------------------------------------------------------------- seqcrop

#[derive(Debug, Serialize, Deserialize)]
struct SeqCrop {
    seq: String,
    area: [usize; 4],
    prefix: String,
}

fn parse_seqcrop(args: &[String]) -> Result<Value> {
    let usage = "seqcrop sequencename x y width height [-prefix=]";
    if args.len() < 5 {
        return Err(Error::param("area", "Crop: select a region or provide x, y, width, height"));
    }
    let (prefix, _) = take_prefix(&args[5..])?;
    let x = words::uint(&args[1], "x").map_err(|_| Error::param("x", "Crop: x and y must be positive values."))?;
    let y = words::uint(&args[2], "y").map_err(|_| Error::param("y", "Crop: x and y must be positive values."))?;
    let w = words::uint(&args[3], "width").map_err(|_| Error::param("width", "Crop: width and height must be greater than 0."))?;
    let h = words::uint(&args[4], "height").map_err(|_| Error::param("height", "Crop: width and height must be greater than 0."))?;
    if w == 0 || h == 0 {
        return Err(Error::param("area", format!("Crop: width and height must be greater than 0. ({usage})")));
    }
    ser(&SeqCrop {
        seq: args[0].clone(),
        area: [x as usize, y as usize, w as usize, h as usize],
        prefix: prefix.unwrap_or_else(|| "cropped_".into()),
    })
}

fn exec_seqcrop(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqCrop = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    if p.area[2] > seq.rx || p.area[3] > seq.ry {
        return Err(Error::param("area", format!("Crop: width and height, respectively, must be less than {} and {}.", seq.rx, seq.ry)));
    }
    let job = SeqJob {
        description: "Crop Sequence",
        prefixes: vec![p.prefix.clone()],
        seq_for: Some(0),
        stop_on_error: false,
        format: seqproc::orig_bitpix_format,
    };
    seqproc::run(e, &seq, &job, &mut |_, img| {
        let (mut out, [x, y, w, h]) = super::geometry::crop_image(&img, p.area, true)?;
        out.meta.push_history(format!("Crop (x={x}, y={y}, w={w}, h={h})"));
        Ok(vec![out])
    })
}

// ------------------------------------------------------------------------- seqresample

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Size {
    Scale(f64),
    Width(f64),
    Height(f64),
    Maxdim(f64),
}

#[derive(Debug, Serialize, Deserialize)]
struct SeqResample {
    seq: String,
    size: Size,
    interp: Interpolation,
    clamp: bool,
    prefix: String,
}

fn parse_seqresample(args: &[String]) -> Result<Value> {
    let usage = "seqresample sequencename { -scale= | -width= | -height= | -maxdim= } [-interp=] [-prefix=]";
    let (seq, rest) = args.split_first().ok_or_else(|| words::usage_err(usage))?;
    let (prefix, rest) = take_prefix(rest)?;
    let mut size = Size::Scale(1.0);
    let (mut interp, mut clamp) = (Interpolation::Area, false);
    // The sequence name is the first word; each size option is read from its own word.
    for a in &rest {
        if let Some(v) = a.strip_prefix("-scale=").or_else(|| Some(a.as_str()).filter(|w| w.starts_with(|c: char| c.is_ascii_digit()))) {
            let s = super::misc::strtod_prefix(v)
                .ok_or_else(|| Error::param("scale", format!("Error parsing argument to -scale= ({v}), aborting.")))?;
            if s < 0.01 {
                return Err(Error::param("scale", "Error: scale cannot be less than 0.01, aborting."));
            }
            size = Size::Scale(s);
        } else if let Some(v) = a.strip_prefix("-height=") {
            let x = super::misc::strtod_prefix(v).unwrap_or(0.0);
            if x < 10.0 {
                return Err(Error::param("height", "Error: height cannot be less than 10, aborting."));
            }
            size = Size::Height(x);
        } else if let Some(v) = a.strip_prefix("-width=") {
            let x = super::misc::strtod_prefix(v).unwrap_or(0.0);
            if x < 10.0 {
                return Err(Error::param("width", "Error: width cannot be less than 10, aborting."));
            }
            size = Size::Width(x);
        } else if let Some(v) = a.strip_prefix("-maxdim=") {
            let x = words::uint(v, "maxdim").map(|u| u as f64).unwrap_or(0.0);
            if x < 10.0 {
                return Err(Error::param("maxdim", "Error: max dimension cannot be less than 10, aborting."));
            }
            size = Size::Maxdim(x);
        } else if let Some(v) = a.strip_prefix("-interp=") {
            if v.is_empty() {
                return Err(Error::param("interp", format!("Missing argument to {a}, aborting.")));
            }
            let l = v.to_ascii_lowercase();
            (interp, clamp) = if l.starts_with("ne") {
                (Interpolation::Nearest, false)
            } else if l.starts_with("cu") {
                (Interpolation::Bicubic, true)
            } else if l.starts_with("la") {
                (Interpolation::Lanczos4, true)
            } else if l.starts_with("li") {
                (Interpolation::Bilinear, false)
            } else if l.starts_with("ar") {
                (Interpolation::Area, false)
            } else {
                return Err(Error::param("interp", format!("Unknown transformation type {v}, aborting.")));
            };
        }
    }
    ser(&SeqResample { seq: seq.clone(), size, interp, clamp, prefix: prefix.unwrap_or_else(|| "scaled_".into()) })
}

/// `verbose_resize_gaussian` metadata: pixel size times `(float) rx / (float) toX`, WCS freed.
fn resize_meta(m: &mut astrot_core::Metadata, rx: usize, ry: usize, to_x: usize, to_y: usize) {
    let fx = f64::from(rx as f32 / to_x as f32);
    let fy = f64::from(ry as f32 / to_y as f32);
    for (k, f) in [("XPIXSZ", fx), ("PIXSIZE1", fx), ("YPIXSZ", fy), ("PIXSIZE2", fy)] {
        if let Some(v) = m.get_f64(k).filter(|v| *v > 0.0) {
            let comment = m.card(k).map(|c| c.comment.clone()).unwrap_or_default();
            m.set(k, CardValue::Real(v * f), &comment);
        }
    }
    // The world coordinates are scaled with the frame.
    super::geometry::scale_wcs(m, (rx, ry), (to_x, to_y));
    // mixed pixels have no color of their own any more
    if (rx, ry) != (to_x, to_y) {
        for key in ["BAYERPAT", "XBAYROFF", "YBAYROFF"] {
            m.remove(key);
        }
    }
}

fn exec_seqresample(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqResample = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    let scale = match p.size {
        Size::Scale(s) => s,
        Size::Width(x) => x / seq.rx as f64,
        Size::Height(y) => y / seq.ry as f64,
        Size::Maxdim(d) => d / seq.rx.max(seq.ry) as f64,
    };
    if scale < 0.01 {
        return Err(Error::param("scale", "Error: scale cannot be less than 0.01, aborting."));
    }
    if (scale - 1.0).abs() < 1e-10 {
        return Err(Error::param("scale", "Scale is 1.0, nothing to do."));
    }
    let job = SeqJob {
        description: "Scale Sequence",
        prefixes: vec![p.prefix.clone()],
        seq_for: Some(0),
        stop_on_error: false,
        format: seqproc::orig_bitpix_format,
    };
    let told = std::sync::atomic::AtomicBool::new(false);
    seqproc::run(e, &seq, &job, &mut |_, img| {
        let (rx, ry) = (img.width(), img.height());
        // rounded as `resample` does: a width asked for is the width of the result
        let to_x = (rx as f64 * scale).round() as usize;
        let to_y = (ry as f64 * scale).round() as usize;
        if to_x == 0 || to_y == 0 {
            return Err(Error::param("scale", "resulting image is empty"));
        }
        if super::geometry::is_mosaic(&img) && (rx, ry) != (to_x, to_y) && !told.swap(true, std::sync::atomic::Ordering::Relaxed) {
            astrot_core::live::log(super::geometry::MIXED_COLORS);
        }
        let mut out = if super::plan_ushort(&img) {
            astrot_ops::resample_u16(&img, to_x, to_y, p.interp, p.clamp)?
        } else {
            astrot_ops::resample(&img, to_x, to_y, p.interp, p.clamp)?
        };
        let mut meta = img.meta.clone();
        resize_meta(&mut meta, rx, ry, to_x, to_y);
        out.meta = meta;
        Ok(vec![out])
    })
}

// ------------------------------------------------------------------------- seqccm

#[derive(Debug, Serialize, Deserialize)]
struct SeqCcm {
    seq: String,
    ccm: super::misc::CcmParams,
    prefix: String,
}

fn parse_seqccm(args: &[String]) -> Result<Value> {
    let (seq, rest) = args.split_first().ok_or_else(|| words::usage_err("seqccm sequencename [-prefix=]"))?;
    let (prefix, rest) = take_prefix(rest)?;
    let ccm = super::misc::parse_ccm_words(&rest)?;
    ser(&SeqCcm { seq: seq.clone(), ccm, prefix: prefix.unwrap_or_else(|| "ccm_".into()) })
}

fn exec_seqccm(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let mut p: SeqCcm = de(v)?;
    // The window shows the nine coefficients of the matrix on their own rows.
    if let Some(m) = super::matrix_rows(v) {
        p.ccm.matrix = m;
    }
    let seq = load_sequence(e, &p.seq)?;
    let job = SeqJob {
        description: "Color Conversion Matrices",
        prefixes: vec![p.prefix.clone()],
        seq_for: Some(0),
        stop_on_error: false,
        format: seqproc::orig_bitpix_format,
    };
    seqproc::run(e, &seq, &job, &mut |_, mut img| {
        super::misc::apply_ccm(&mut img, &p.ccm)?;
        Ok(vec![img])
    })
}

// ------------------------------------------------------------------------- seqfixbanding

#[derive(Debug, Serialize, Deserialize)]
struct SeqBanding {
    seq: String,
    banding: super::misc::BandingParams,
    prefix: String,
}

fn parse_seqfixbanding(args: &[String]) -> Result<Value> {
    let (seq, rest) =
        args.split_first().ok_or_else(|| words::usage_err("seqfixbanding sequencename amount sigma [-prefix=] [-vertical]"))?;
    let (prefix, rest) = take_prefix(rest)?;
    let banding = super::misc::parse_banding_words(&rest)?;
    ser(&SeqBanding { seq: seq.clone(), banding, prefix: prefix.unwrap_or_else(|| "unband_".into()) })
}

fn exec_seqfixbanding(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqBanding = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    let job = SeqJob {
        description: "Banding Reduction",
        prefixes: vec![p.prefix.clone()],
        seq_for: Some(0),
        stop_on_error: false,
        format: seqproc::orig_bitpix_format,
    };
    seqproc::run(e, &seq, &job, &mut |_, mut img| {
        super::misc::apply_banding(&mut img, &p.banding)?;
        Ok(vec![img])
    })
}

// ------------------------------------------------------------------------- registry

/// The engine `process_seq_starnet`: the star removal of `starnet` on every selected image of a
/// sequence, each result written as `starless_<name>`, with the star mask beside it as
/// `starmask_<name>` unless `-nostarmask` is given; its `-stretch` is the linear data the reference
/// dialog calls linear.
pub(crate) fn parse_seqstarnet(args: &[String]) -> Result<Value> {
    let usage = "seqstarnet sequencename [-stretch] [-upscale] [-stride=value] [-nostarmask] [-prefix=]";
    let (seq, rest) = args.split_first().ok_or_else(|| words::usage_err(usage))?;
    let (prefix, rest) = take_prefix(rest)?;
    let mut linear = false;
    let mut upscale = false;
    let mut stride = 256i64;
    let mut mask = true;
    for a in &rest {
        if a == "-stretch" {
            linear = true;
        } else if a == "-upscale" {
            upscale = true;
        } else if a == "-nostarmask" {
            mask = false;
        } else if let Some(v) = a.strip_prefix("-stride=") {
            let n: f64 = v.parse().map_err(|_| Error::param("stride", "Error parsing arguments, aborting."))?;
            if !(2.0..=512.0).contains(&n) || (n as i64) % 2 != 0 {
                return Err(Error::param("stride", "Error in stride parameter: must be a positive even integer, max 512, aborting."));
            }
            stride = n as i64;
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&Wrapped {
        seq: seq.clone(),
        prefix: prefix.unwrap_or_else(|| "starless_".to_string()),
        inner: serde_json::json!({ "linear": linear, "mask": mask, "gpu": true, "stride": stride, "upsample": if upscale { 2.0 } else { 1.0 } }),
    })
}

pub(crate) fn exec_seqstarnet(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Wrapped = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    // `process_seq_starnet`: the star mask is the second output, `starmask_<name>`.
    let mask = p.inner.get("mask").and_then(Value::as_bool).unwrap_or(false);
    let mut prefixes = vec![p.prefix.clone()];
    if mask {
        prefixes.push("starmask_".to_string());
    }
    let job = SeqJob { description: "StarNet", prefixes, seq_for: Some(0), stop_on_error: false, format: seqproc::orig_bitpix_format };
    let parent: &Engine = e;
    seqproc::run(parent, &seq, &job, &mut |i, img| {
        let mut sub = frame_engine(parent, img, seq.image_path(i));
        // The tool is found through the preferences of the session, which a frame engine starts
        // without, or through the environment.
        sub.prefs = parent.prefs.clone();
        sub.exec_json("starnet", &p.inner)?;
        let mut out = vec![sub.image.take().ok_or(Error::NoImage)?];
        if mask {
            let (_, star_mask) = sub.extra_views.pop().ok_or_else(|| Error::param("seqstarnet", "StarNet made no star mask"))?;
            out.push(star_mask);
        }
        Ok(out)
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    let s = |name, usage, summary, parse, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Origin::Engine],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    };
    vec![
        s(
            "seqmtf",
            "seqmtf sequencename low mid high [channels] [-prefix=]",
            "mtf on every selected image of a sequence (prefix mtf_)",
            parse_seqmtf,
            exec_seqmtf,
        ),
        s(
            "seqght",
            "seqght sequence -D= [-B=] [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]",
            "ght on every selected image of a sequence (prefix stretch_)",
            parse_seqght,
            exec_seqght,
        ),
        s(
            "seqinvght",
            "seqinvght sequence -D= [-B=] [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]",
            "invght on every selected image of a sequence (prefix stretch_)",
            parse_seqinvght,
            exec_seqinvght,
        ),
        s(
            "seqmodasinh",
            "seqmodasinh sequence -D= [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]",
            "modasinh on every selected image of a sequence (prefix stretch_)",
            parse_seqmodasinh,
            exec_seqmodasinh,
        ),
        s(
            "seqinvmodasinh",
            "seqinvmodasinh sequence -D= [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels] [-prefix=]",
            "invmodasinh on every selected image of a sequence (prefix stretch_)",
            parse_seqinvmodasinh,
            exec_seqinvmodasinh,
        ),
        s(
            "seqlinstretch",
            "seqlinstretch sequence -BP= [channels] [-sat] [-prefix=]",
            "linstretch on every selected image of a sequence (prefix stretch_)",
            parse_seqlinstretch,
            exec_seqlinstretch,
        ),
        s(
            "seqcrop",
            "seqcrop sequencename x y width height [-prefix=]",
            "Crop every selected image of a sequence (prefix cropped_)",
            parse_seqcrop,
            exec_seqcrop,
        ),
        s(
            "seqresample",
            "seqresample sequencename { -scale= | -width= | -height= | -maxdim= } [-interp=] [-prefix=]",
            "Resample every selected image of a sequence (prefix scaled_, area interpolation by default)",
            parse_seqresample,
            exec_seqresample,
        ),
        s(
            "seqfixbanding",
            "seqfixbanding sequencename amount sigma [-prefix=] [-vertical]",
            "fixbanding on every selected image of a sequence (prefix unband_)",
            parse_seqfixbanding,
            exec_seqfixbanding,
        ),
        s(
            "seqccm",
            "seqccm sequencename m00 m01 m02 m10 m11 m12 m20 m21 m22 [gamma] [-prefix=]",
            "Apply a colour conversion matrix to every selected image of an RGB sequence (prefix ccm_)",
            parse_seqccm,
            exec_seqccm,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn w(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn wrapped_parsers_split_the_prefix() {
        let v = parse_seqmtf(&w(&["light_", "0.1", "0.5", "1", "-prefix=m_"])).unwrap();
        assert_eq!(v["prefix"], "m_");
        assert_eq!(v["seq"], "light_");
        let v = parse_seqght(&w(&["light_", "-D=2"])).unwrap();
        assert_eq!(v["prefix"], "stretch_");
    }

    #[test]
    fn seqstarnet_words() {
        // The engine: the prefix is starless_, the data is linear only with -stretch, and the
        // stride has to be an even number between 2 and 512.
        let v = parse_seqstarnet(&w(&["light_", "-stretch", "-stride=512", "-nostarmask"])).unwrap();
        assert_eq!(v["seq"], "light_");
        assert_eq!(v["prefix"], "starless_");
        assert_eq!(v["inner"]["linear"], true);
        assert_eq!(v["inner"]["stride"], 512);
        assert_eq!(v["inner"]["mask"], false, "-nostarmask writes the starless images only");
        let v = parse_seqstarnet(&w(&["light_", "-prefix=sl_"])).unwrap();
        assert_eq!(v["prefix"], "sl_");
        assert_eq!(v["inner"]["mask"], true, "the star masks are written by default");
        assert_eq!(v["inner"]["linear"], false);
        assert_eq!(v["inner"]["stride"], 256);
        // The engine tests the words with g_str_has_prefix, so -nostretch is not -stretch there.
        assert!(parse_seqstarnet(&w(&["light_", "-nostretch"])).is_err());
        assert!(parse_seqstarnet(&w(&["light_", "-stride=255"])).is_err());
        assert!(parse_seqstarnet(&w(&["light_", "-stride=1024"])).is_err());
        assert!(parse_seqstarnet(&w(&["light_", "-upscale"])).is_ok());
        assert!(parse_seqstarnet(&w(&["light_"])).is_ok());
    }

    #[test]
    fn resample_words() {
        let v = parse_seqresample(&w(&["s", "-scale=0.5", "-interp=cu"])).unwrap();
        assert_eq!(v["clamp"], true);
        assert_eq!(parse_seqresample(&w(&["s", "0.5"])).unwrap()["size"], parse_seqresample(&w(&["s", "-scale=0.5"])).unwrap()["size"]);
        assert!(parse_seqresample(&w(&["s", "-scale=0.001"])).is_err());
        assert!(parse_seqresample(&w(&["s", "-interp=xx"])).is_err());
    }
}
