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
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use astrot_stats::robust;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de, engine_to_tstar, no_args, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The engine `USHRT_MAX_SINGLE`.
const USHRT_MAX_SINGLE: f32 = 65535.0;

fn max_level(img: &Image) -> u64 {
    if img.meta.source_format == Some(astrot_core::SampleFormat::U8) { 255 } else { 65535 }
}

#[derive(Debug, Serialize, Deserialize)]
struct LevelParams {
    level: u64,
    /// The level as written, a float with `-unit` (`threshlo 0.15 -unit`).
    #[serde(default)]
    value: Option<f64>,
    /// `-unit`: the levels are pixel values in 0..1, and an out-of-range pixel becomes zero or
    /// one instead of being clamped to the level.
    #[serde(default, alias = "tss")]
    unit: bool,
}

fn parse_level(args: &[String]) -> Result<Value> {
    // `-unit` takes the level as a float in 0..1 (`threshlo 0.15 -unit`).
    let unit = args.iter().any(|a| is_unit_flag(a));
    let words_only: Vec<&String> = args.iter().filter(|a| !is_unit_flag(a)).collect();
    match words_only.as_slice() {
        [l] if unit => ser(&LevelParams { level: 0, value: Some(words::num(l, "level")?), unit }),
        [l] => ser(&LevelParams { level: words::adu(l, "level", true)?, value: words::num(l, "level").ok(), unit }),
        _ => Err(Error::param("arguments", "expected one level (0 to 65535)")),
    }
}

/// `-unit`, or its older spelling `-tss`.
fn is_unit_flag(a: &str) -> bool {
    a == "-unit" || a == "-tss"
}

fn check_level(img: &Image, level: u64) -> Result<f32> {
    let max = max_level(img);
    if level > max {
        return Err(Error::param("level", format!("Replacement value is out of range (0 - {max})")));
    }
    Ok(level as f32 / USHRT_MAX_SINGLE)
}

fn exec_nozero(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: LevelParams = de(p)?;
    let img = e.image_mut()?;
    let l = match pp.value.filter(|_| pp.unit) {
        Some(v) if (0.0..=1.0).contains(&v) => v as f32,
        Some(_) => return Err(Error::param("level", "Replacement value is out of range (0 - 1)")),
        None => check_level(img, pp.level)?,
    };
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        if *v <= 0.0 {
            *v = l;
        }
    });
    img.meta.push_history(if pp.unit { format!("Replaced zeros with {l}") } else { format!("Replaced zeros with {}", pp.level) });
    Ok(Outcome::default())
}

fn threshlo(img: &mut Image, l: f32) {
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = if l > *v { l } else { *v };
    });
}

fn threshhi(img: &mut Image, l: f32) {
    crate::parx::each_mut(&mut img.data_mut()[..], |v| {
        *v = if l < *v { l } else { *v };
    });
}

/// Which pixels a threshold touches: the three behaviours of the suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
enum ThreshMode {
    /// Push everything into `[lo, hi]` (`thresh`).
    #[default]
    Clamp,
    /// Raise the values below the level up to the level (the engine `threshlo`).
    ClipLow,
    /// Lower the values above the level down to the level (the engine `threshhi`).
    ClipHigh,
}

impl ThreshMode {
    fn parse(w: &str) -> Option<Self> {
        match w.to_ascii_lowercase().as_str() {
            "clamp" | "both" | "range" => Some(Self::Clamp),
            "clip-low" | "low" | "threshlo" => Some(Self::ClipLow),
            "clip-high" | "high" | "threshhi" => Some(Self::ClipHigh),
            _ => None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ThreshParams {
    #[serde(default)]
    mode: ThreshMode,
    #[serde(default)]
    lo: u64,
    #[serde(default)]
    hi: u64,
    /// The float levels of `-unit`.
    #[serde(default)]
    values: Option<(f64, f64)>,
    #[serde(default, alias = "tss")]
    unit: bool,
}

/// `thresh [lo [hi]] [-mode=clamp|clip-low|clip-high] [-lo=] [-hi=] [-level=]
/// [-value=] [-unit]`. The levels are ADU (0..65535); with `-unit` they are pixel values in 0..1
/// and an out-of-range pixel becomes zero or one.
fn parse_thresh(args: &[String]) -> Result<Value> {
    let mut mode = ThreshMode::default();
    let mut unit = false;
    let mut positional: Vec<&String> = Vec::new();
    let mut lo_flag: Option<f64> = None;
    let mut hi_flag: Option<f64> = None;
    let mut level_flag: Option<f64> = None;
    for a in args {
        if is_unit_flag(a) {
            unit = true;
        } else if let Some(v) = a.strip_prefix("-mode=") {
            mode = ThreshMode::parse(v).ok_or_else(|| Error::param("mode", format!("unknown mode {v} (clamp, clip-low, clip-high)")))?;
        } else if let Some(v) = a.strip_prefix("-lo=") {
            lo_flag = Some(words::num(v, "lo")?);
        } else if let Some(v) = a.strip_prefix("-hi=") {
            hi_flag = Some(words::num(v, "hi")?);
        } else if let Some(v) = a.strip_prefix("-level=") {
            level_flag = Some(words::num(v, "level")?);
        } else if let Some(v) = a.strip_prefix("-value=") {
            level_flag = Some(words::num(v, "value")?);
        } else if a.starts_with('-') {
            return Err(Error::param("thresh", format!("Unknown parameter {a}, aborting.")));
        } else {
            positional.push(a);
        }
    }
    let adu = |v: f64| v as u64;
    let mut p = ThreshParams { mode, lo: 0, hi: 0, values: None, unit };
    match mode {
        ThreshMode::Clamp => {
            if positional.len() > 2 {
                return Err(words::usage_err("thresh lo hi [-mode=] [-unit]"));
            }
            if unit {
                let lo = positional.first().map(|v| words::num(v, "lo")).transpose()?.or(lo_flag).unwrap_or(0.0);
                let hi = positional.get(1).map(|v| words::num(v, "hi")).transpose()?.or(hi_flag).unwrap_or(1.0);
                // The dialog applies the two tests in source order, so lo > hi is a valid way of
                // asking for "everything outside becomes 0 or 1" and is left to the kernel.
                p.values = Some((lo, hi));
            } else {
                let lo = if let Some(v) = lo_flag {
                    adu(v)
                } else {
                    words::adu(positional.first().ok_or_else(|| words::usage_err("thresh lo hi"))?, "lo", true)?
                };
                let hi = if let Some(v) = hi_flag {
                    adu(v)
                } else {
                    words::adu(positional.get(1).ok_or_else(|| words::usage_err("thresh lo hi"))?, "hi", true)?
                };
                if lo >= hi {
                    return Err(Error::param("lo", "lo must be strictly smaller than hi"));
                }
                (p.lo, p.hi) = (lo, hi);
            }
        }
        ThreshMode::ClipLow | ThreshMode::ClipHigh => {
            if positional.len() > 1 {
                return Err(words::usage_err("thresh level [-mode=] [-unit]"));
            }
            if unit {
                let v = positional.first().map(|x| words::num(x, "level")).transpose()?.or(level_flag).unwrap_or(0.0);
                p.values = Some((v, v));
            } else {
                let v = match (positional.first(), level_flag) {
                    (Some(x), _) => words::adu(x, "level", true)?,
                    (None, Some(f)) => adu(f),
                    (None, None) => return Err(words::usage_err("thresh level [-mode=]")),
                };
                p.lo = v;
                p.hi = v;
            }
        }
    }
    ser(&p)
}

fn exec_thresh(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: ThreshParams = de(p)?;
    let img = e.image_mut()?;
    match pp.mode {
        ThreshMode::Clamp if pp.unit => {
            // The two tests run in this order on every pixel.
            let (lo, hi) = pp.values.unwrap_or((0.0, 1.0));
            let (lo, hi) = (lo as f32, hi as f32);
            crate::parx::each_mut(&mut img.data_mut()[..], |v| {
                if *v < lo {
                    *v = 0.0;
                }
                if *v > hi {
                    *v = 1.0;
                }
            });
            img.meta.push_history(format!("Image thresholded to [{lo}, {hi}]"));
            return Ok(Outcome::default());
        }
        ThreshMode::Clamp => {
            let lo = check_level(img, pp.lo)?;
            let hi = check_level(img, pp.hi)?;
            if pp.lo >= pp.hi {
                return Err(Error::param("lo", "lo must be strictly smaller than hi"));
            }
            threshlo(img, lo);
            threshhi(img, hi);
            img.meta.push_history(format!("Image clamped to [{}, {}]", pp.lo, pp.hi));
        }
        ThreshMode::ClipLow if pp.unit => {
            // A pixel below the threshold becomes 0, one above becomes 1.
            let l = pp.values.map(|v| v.0).unwrap_or(0.0) as f32;
            crate::parx::each_mut(&mut img.data_mut()[..], |v| {
                if *v < l {
                    *v = 0.0;
                }
            });
            img.meta.push_history(format!("Image thresholded below {l}"));
        }
        ThreshMode::ClipLow => {
            let l = check_level(img, pp.lo)?;
            threshlo(img, l);
            img.meta.push_history(format!("Image clamped to [{}, max]", pp.lo));
        }
        ThreshMode::ClipHigh if pp.unit => {
            let l = pp.values.map(|v| v.0).unwrap_or(1.0) as f32;
            crate::parx::each_mut(&mut img.data_mut()[..], |v| {
                if *v > l {
                    *v = 1.0;
                }
            });
            img.meta.push_history(format!("Image thresholded above {l}"));
        }
        ThreshMode::ClipHigh => {
            let l = check_level(img, pp.hi)?;
            threshhi(img, l);
            img.meta.push_history(format!("Image clamped to [min, {}]", pp.hi));
        }
    }
    Ok(Outcome::default())
}

// ----------------------------------------------------------------------- image arithmetic

#[derive(Debug, Serialize, Deserialize)]
struct FileParams {
    file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scalar: Option<f32>,
}

fn parse_file(args: &[String]) -> Result<Value> {
    match args {
        [f] => ser(&FileParams { file: f.clone(), scalar: None }),
        _ => Err(Error::param("arguments", "expected one image file name")),
    }
}

fn parse_fdiv(args: &[String]) -> Result<Value> {
    match args {
        [f, s] => ser(&FileParams { file: f.clone(), scalar: Some(words::num(s, "scalar")? as f32) }),
        _ => Err(Error::param("arguments", "usage: fdiv filename scalar")),
    }
}

/// Read an operand image like the engine's `readfits(..., force_float)`.
fn read_operand(e: &Engine, name: &str) -> Result<Vec<f32>> {
    let path = astrot_calib::resolve_master(&e.cwd, name).or_else(|err| super::io::find_input(e, name).map_err(|_| err))?;
    // the pictures and the XISF files are read as `load` reads them, on the rows of a FITS frame
    let (w, h, c, data) = match astrot_io::detect(&path) {
        Some(f) if f != astrot_io::FileFormat::Fits => {
            let img = astrot_io::load(&path)?;
            (img.width(), img.height(), img.channels(), img.data().to_vec())
        }
        _ => {
            let m = astrot_calib::read_float(&path)?;
            (m.width, m.height, m.channels, m.data)
        }
    };
    let img = e.image()?;
    if w != img.width() || h != img.height() || c != img.channels() {
        return Err(Error::param("image", "Images must have same dimensions."));
    }
    Ok(data)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Add,
    Sub,
    Mul,
    Div,
}

/// `imoper_to_float`: `a = factor * (a op b)`, clipped above 1, values below -1 set to 0.
pub(crate) fn imoper(a: &mut [f32], b: &[f32], op: Op, factor: f32) {
    crate::parx::each_mut_zip(&mut (a)[..], b, |av, &bv| {
        let mut r = match op {
            Op::Add => *av + bv,
            Op::Sub => *av - bv,
            Op::Mul => *av * bv,
            Op::Div => {
                if bv == 0.0 {
                    0.0
                } else {
                    *av / bv
                }
            }
        };
        if factor != 1.0 {
            r *= factor;
        }
        if r > 1.0 {
            r = 1.0;
        }
        if r < -1.0 {
            r = 0.0;
        }
        *av = r;
    });
}

fn exec_imoper(e: &mut Engine, p: &Value, op: Op) -> Result<Outcome> {
    let pp: FileParams = de(p)?;
    let b = read_operand(e, &pp.file)?;
    let img = e.image_mut()?;
    imoper(img.data_mut(), &b, op, 1.0);
    Ok(Outcome::default())
}

fn exec_iadd(e: &mut Engine, p: &Value) -> Result<Outcome> {
    exec_imoper(e, p, Op::Add)
}
fn exec_isub(e: &mut Engine, p: &Value) -> Result<Outcome> {
    exec_imoper(e, p, Op::Sub)
}
fn exec_imul(e: &mut Engine, p: &Value) -> Result<Outcome> {
    exec_imoper(e, p, Op::Mul)
}
fn exec_idiv(e: &mut Engine, p: &Value) -> Result<Outcome> {
    exec_imoper(e, p, Op::Div)
}

fn exec_fdiv(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: FileParams = de(p)?;
    let b = read_operand(e, &pp.file)?;
    let img = e.image_mut()?;
    imoper(img.data_mut(), &b, Op::Div, pp.scalar.unwrap_or(1.0));
    Ok(Outcome::default())
}

fn exec_addmax(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: FileParams = de(p)?;
    let b = read_operand(e, &pp.file)?;
    let img = e.image_mut()?;
    crate::parx::each_mut_zip(&mut (img.data_mut())[..], &(b)[..], |av, &bv| {
        if bv > *av {
            *av = bv;
        }
    });
    Ok(Outcome::default())
}

// ----------------------------------------------------------------------- fill

#[derive(Debug, Serialize, Deserialize)]
struct FillParams {
    level: u64,
    /// x, y (the engine frame: y from the top of the bottom-up display), w, h.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    area: Option<[usize; 4]>,
}

fn parse_fill(args: &[String]) -> Result<Value> {
    match args {
        [l] => ser(&FillParams { level: words::adu(l, "level", false)?, area: None }),
        [l, x, y, w, h] => ser(&FillParams {
            level: words::adu(l, "level", false)?,
            area: Some([
                words::uint(x, "x")? as usize,
                words::uint(y, "y")? as usize,
                words::uint(w, "w")? as usize,
                words::uint(h, "h")? as usize,
            ]),
        }),
        _ => Err(Error::param("arguments", "usage: fill value [x y width height]")),
    }
}

fn exec_fill(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: FillParams = de(p)?;
    if pp.level > 65535 {
        return Err(Error::param("value", "Value must be positive and less than 65535."));
    }
    // The engine `process_fill`: the selection, when there is one, replaces the coordinates.
    let sel = e.selection.filter(|s| s.w > 0 && s.h > 0).map(|s| [s.x, s.y, s.w, s.h]);
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let [x, y, aw, ah] = sel.or(pp.area).unwrap_or([0, 0, w, h]);
    if x + aw > w || y + ah > h {
        return Err(Error::param("area", "Wrong parameters."));
    }
    let row0 = engine_to_tstar(img, y, ah)?;
    let flevel = pp.level as f32 * robust::INV_USHRT_MAX_SINGLE;
    for c in 0..img.channels() {
        if let Some(plane) = img.plane_mut(c) {
            for r in row0..row0 + ah {
                plane[r * w + x..r * w + x + aw].iter_mut().for_each(|v| *v = flevel);
            }
        }
    }
    Ok(Outcome::default())
}

// ----------------------------------------------------------------------- grey_flat / log

fn exec_grey_flat(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    if img.channels() != 1 {
        return Err(Error::param("image", "This command can only be used on CFA (monochrome) images"));
    }
    let (w, h) = (img.width(), img.height());
    let ushort = super::plan_ushort(img);
    // The engine's USHORT path works on the integer values: means of WORDs, then
    // `round_to_WORD(w / coeff)` for the red and blue cells.
    let data = if ushort { img.data().iter().map(|&v| f32::from(robust::word_of(v))).collect() } else { img.data().to_vec() };
    let mut m = astrot_calib::Master {
        words: false,
        data,
        width: w,
        height: h,
        channels: 1,
        exposure: 0.0,
        bayer: None,
        instrument: None,
        row_order_bottom_up: false,
    };
    astrot_calib::grey_flat(&mut m);
    if ushort {
        m.data.iter_mut().for_each(|x| *x = f32::from(robust::round_to_word(f64::from(*x))) / 65535.0);
    }
    img.replace_data(w, h, 1, m.data)?;
    Ok(Outcome::default())
}

fn exec_log(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    if super::plan_ushort(img) {
        // The engine `loglut_ushort`: the result is scaled by 65535 / ln(65535), not by 65535.
        let norm = 65535.0f64 / 65535.0f64.ln();
        for c in 0..img.channels() {
            if let Some(plane) = img.plane_mut(c) {
                let words: Vec<u16> = crate::parx::map_collect(&plane[..], |&v| robust::word_of(v));
                let mn = f64::from(words.iter().copied().min().unwrap_or(0));
                // a constant plane has no range: every sample is its minimum
                let wd = (f64::from(words.iter().copied().max().unwrap_or(0)) - mn).max(1.0);
                for (v, w) in plane.iter_mut().zip(words) {
                    let px = f64::from(f32::from(w));
                    let out = robust::round_to_word(f64::from(astrot_stats::platform::log1pf(((px - mn) / wd) as f32)) * norm);
                    *v = f32::from(out) / 65535.0;
                }
            }
        }
        return Ok(Outcome::default());
    }
    for c in 0..img.channels() {
        if let Some(plane) = img.plane_mut(c) {
            let first = plane.first().copied().unwrap_or(0.0);
            let (mut mn, mut mx) = (first, first);
            for &x in plane.iter() {
                if !x.is_nan() {
                    mn = if mn < x { mn } else { x };
                    mx = if mx > x { mx } else { x };
                }
            }
            let (min, range) = (f64::from(mn), f64::from(mx) - f64::from(mn));
            let wd = if range == 0.0 { 1.0 } else { range };
            crate::parx::each_mut(&mut (plane)[..], |v| {
                *v = astrot_stats::platform::log1pf(((f64::from(*v) - min) / wd) as f32);
            });
        }
    }
    Ok(Outcome::default())
}

// ----------------------------------------------------------------------- queries

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, usage, summary, needs_image, records_history, parse, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Engine],
        needs_image,
        records_history,
        parse,
        exec,
        params: &[],
    };
    vec![
        s("nozero", "nozero level", "Replace null (and negative) values by level", true, true, parse_level, exec_nozero),
        CommandSpec {
            aliases: &["threshlo", "threshhi"],
            origins: &[Origin::Engine, Origin::Application, Origin::Toolkit],
            ..s(
                "thresh",
                "thresh [lo [hi]] [-mode=clamp|clip-low|clip-high] [-lo=] [-hi=] [-level=] [-unit]",
                "Threshold: clamp to a range, clip one side, zero below a level or binarise",
                true,
                true,
                parse_thresh,
                exec_thresh,
            )
        },
        s("iadd", "iadd filename", "Add an image to the loaded image", true, true, parse_file, exec_iadd),
        s("isub", "isub filename", "Subtract an image from the loaded image", true, true, parse_file, exec_isub),
        s("imul", "imul filename", "Multiply the loaded image by an image", true, true, parse_file, exec_imul),
        s("idiv", "idiv filename", "Divide the loaded image by an image", true, true, parse_file, exec_idiv),
        s(
            "fdiv",
            "fdiv filename scalar",
            "Divide the loaded image by an image and multiply by a scalar",
            true,
            true,
            parse_fdiv,
            exec_fdiv,
        ),
        s(
            "addmax",
            "addmax filename",
            "Keep the brightest pixel of the loaded image and another image",
            true,
            true,
            parse_file,
            exec_addmax,
        ),
        s(
            "fill",
            "fill value [x y width height]",
            "Fill the image or an area with a value (0 to 65535)",
            true,
            true,
            parse_fill,
            exec_fill,
        ),
        s("grey_flat", "grey_flat", "Equalise the CFA channels of a monochrome flat", true, true, no_args, exec_grey_flat),
        s("log", "log", "Logarithmic scaling of the loaded image", true, true, no_args, exec_log),
    ]
}

#[cfg(test)]
mod tests {
    use astrot_core::Image;

    use crate::Engine;

    fn ramp(values: &[f32]) -> Image {
        let mut img = Image::new(values.len(), 1, 1).expect("image");
        if let Some(plane) = img.planes_mut().next() {
            plane.copy_from_slice(values);
        }
        img
    }

    #[test]
    fn the_second_image_can_be_a_picture_or_an_xisf() {
        let dir = std::env::temp_dir().join(format!("astrot_operand_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // every row its own value: a file read from the wrong side would leave a difference
        let mut img = Image::new(4, 3, 1).unwrap();
        for (i, v) in img.data_mut().iter_mut().enumerate() {
            *v = (i * 5) as f32 / 255.0;
        }
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(img.clone());
        e.run_script("save a.fit\nsavepng b\nsavetif c\nsave d.xisf\nsavepnm e").unwrap();
        for name in ["a", "b.png", "b", "c.tif", "d.xisf", "e.pgm"] {
            e.run_script("load a.fit").unwrap();
            e.run_script(&format!("isub {name}")).unwrap();
            let worst = e.image.as_ref().unwrap().data().iter().fold(0f32, |m, v| m.max(v.abs()));
            assert!(worst < 1e-4, "{name}: {worst}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run(values: &[f32], line: &str, unit: bool) -> Vec<f32> {
        let mut e = Engine::new();
        e.image = Some(ramp(values));
        // `-unit` is asked explicitly; a script line never gets it implied.
        let line = match line.split_once(' ') {
            Some((cmd, rest)) if unit => format!("{cmd} -unit {rest}"),
            _ => line.to_string(),
        };
        e.run_script(&line).expect("the line runs");
        e.image.as_ref().expect("image").data().to_vec()
    }

    #[test]
    fn nozero_takes_a_level_from_zero_to_one() {
        assert_eq!(run(&[0.0, 0.5, -0.1], "nozero 0.25", true), [0.25, 0.5, 0.25]);
        assert_eq!(run(&[0.0, 0.5], "nozero 65535", false), [1.0, 0.5]);
        let mut e = Engine::new();
        e.image = Some(ramp(&[0.0, 0.5]));
        assert!(e.run_script("nozero 0.25").is_err() && e.run_script("nozero -unit 2").is_err());
    }

    #[test]
    fn the_plan_dialect_still_clamps_to_the_levels() {
        let out = run(&[0.0, 0.005, 0.02, 0.04, 1.0], "thresh 1000 2000", false);
        assert!((out[1] - 1000.0 / 65535.0).abs() < 1e-6, "{}", out[1]);
        assert!((out[3] - 2000.0 / 65535.0).abs() < 1e-6, "{}", out[3]);
        // 0.02 lies inside the range and is untouched.
        assert!((out[2] - 0.02).abs() < 1e-9);
    }

    #[test]
    fn unit_thresholds_replace_out_of_range_pixels_with_zero_and_one() {
        let out = run(&[0.0, 0.1, 0.2, 0.5, 0.8, 0.9, 1.0], "thresh 0.2 0.8", true);
        assert_eq!(out, vec![0.0, 0.0, 0.2, 0.5, 0.8, 1.0, 1.0]);
    }

    #[test]
    fn unit_half_thresholds_keep_the_other_side_untouched() {
        let low = run(&[0.1, 0.19, 0.2, 0.3], "threshlo 0.2", true);
        assert_eq!(low, vec![0.0, 0.0, 0.2, 0.3]);
        let high = run(&[0.7, 0.8, 0.81, 0.9], "threshhi 0.8", true);
        assert_eq!(high, vec![0.7, 0.8, 1.0, 1.0]);
    }

    #[test]
    fn unit_thresholds_apply_both_tests_in_order() {
        // The low test runs before the high test, so with lo > hi every pixel
        // below lo becomes zero first and the high test can no longer see it.
        let out = run(&[0.1, 0.5, 0.9], "thresh 0.8 0.2", true);
        assert_eq!(out, vec![0.0, 0.0, 1.0]);
    }
}
