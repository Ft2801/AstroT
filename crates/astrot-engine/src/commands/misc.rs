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

use astrot_core::{CardValue, Error, Image, Result, SampleFormat};
use astrot_stats::robust;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, engine_to_tstar, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// `g_ascii_strtod` as the engine uses it: the longest numeric prefix; `None` when nothing parses.
pub(crate) fn strtod_prefix(s: &str) -> Option<f64> {
    let t = s.trim_start();
    let cand: String = t.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E')).collect();
    (1..=cand.len()).rev().find_map(|n| cand[..n].parse::<f64>().ok())
}

// ------------------------------------------------------------------------- ccm

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CcmParams {
    pub matrix: [[f32; 3]; 3],
    pub power: f32,
}

/// The nine coefficients and the optional power (in [0, 10]) after the command word (or after
/// the sequence name for `seqccm`). Unknown extra words are ignored, as in the engine.
pub(crate) fn parse_ccm_words(args: &[String]) -> Result<CcmParams> {
    if args.len() < 9 {
        return Err(words::usage_err("ccm m00 m01 m02 m10 m11 m12 m20 m21 m22 [gamma]"));
    }
    let mut matrix = [[0f32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let w = &args[3 * i + j];
            let v = strtod_prefix(w).ok_or_else(|| Error::param("matrix", format!("Invalid matrix element ({i}, {j}) {w}, aborting.")))?;
            matrix[i][j] = v as f32;
        }
    }
    let mut power = 1.0f32;
    if let Some(w) = args.get(9).filter(|w| !w.starts_with("-prefix=")) {
        let p = strtod_prefix(w).filter(|p| (0.0..=10.0).contains(p));
        power = p.ok_or_else(|| Error::param("gamma", format!("Invalid power {w}, must be between 0.0 and 10.0: aborting.")))? as f32;
    }
    Ok(CcmParams { matrix, power })
}

fn parse_ccm(args: &[String]) -> Result<Value> {
    ser(&parse_ccm_words(args)?)
}

/// the engine `ccm_float` / `ccm_ushort` (products and sums in single precision, glibc `powf`).
pub(crate) fn apply_ccm(img: &mut Image, p: &CcmParams) -> Result<()> {
    if img.channels() != 3 {
        return Err(Error::param("image", "Color Conversion Matrices can only be applied to 3-channel images."));
    }
    let ushort = super::plan_ushort(img);
    let m = p.matrix;
    let inv_power = 1.0f32 / p.power;
    let n = img.width() * img.height();
    let d = img.data_mut();
    let (r, rest) = d.split_at_mut(n);
    let (g, b) = rest.split_at_mut(n);
    if ushort {
        let norm = 65535.0f32;
        let invnorm = 1.0f32 / norm;
        crate::parx::each_mut_enum3(&mut r[..n], &mut g[..n], &mut b[..n], |_i, r_at, g_at, b_at| {
            let (rv, gv, bv) = (f32::from(robust::word_of(*r_at)), f32::from(robust::word_of(*g_at)), f32::from(robust::word_of(*b_at)));
            let ro = rv * m[0][0] + gv * m[0][1] + bv * m[0][2];
            let go = rv * m[1][0] + gv * m[1][1] + bv * m[1][2];
            let bo = rv * m[2][0] + gv * m[2][1] + bv * m[2][2];
            (*r_at) = f32::from(robust::roundf_to_word(norm * astrot_stats::platform::powf(ro * invnorm, inv_power))) / 65535.0;
            (*g_at) = f32::from(robust::roundf_to_word(norm * astrot_stats::platform::powf(go * invnorm, inv_power))) / 65535.0;
            (*b_at) = f32::from(robust::roundf_to_word(norm * astrot_stats::platform::powf(bo * invnorm, inv_power))) / 65535.0;
        });
    } else {
        crate::parx::each_mut_enum3(&mut r[..n], &mut g[..n], &mut b[..n], |_i, r_at, g_at, b_at| {
            let (rv, gv, bv) = ((*r_at), (*g_at), (*b_at));
            let ro = rv * m[0][0] + gv * m[0][1] + bv * m[0][2];
            let go = rv * m[1][0] + gv * m[1][1] + bv * m[1][2];
            let bo = rv * m[2][0] + gv * m[2][1] + bv * m[2][2];
            (*r_at) = astrot_stats::platform::powf(ro, inv_power);
            (*g_at) = astrot_stats::platform::powf(go, inv_power);
            (*b_at) = astrot_stats::platform::powf(bo, inv_power);
        });
    }
    Ok(())
}

fn exec_ccm(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let mut p: CcmParams = de(v)?;
    // The window shows the nine coefficients on their own rows.
    if let Some(m) = super::matrix_rows(v) {
        p.matrix = m;
    }
    apply_ccm(e.image_mut()?, &p)?;
    let m = p.matrix;
    Ok(Outcome::msg(format!(
        "Applying CCM with coefficients {:.6}, {:.6}, {:.6}, {:.6}, {:.6}, {:.6}, {:.6}, {:.6}, {:.6} and power {:.6}",
        m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2], p.power
    )))
}

// ------------------------------------------------------------------------- limit

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum LimitMethod {
    Clip,
    Posrescale,
    Rescale,
}

fn parse_limit(args: &[String]) -> Result<Value> {
    let [w] = args else { return Err(words::usage_err("limit { -clip | -posrescale | -rescale }")) };
    let l = w.to_ascii_lowercase();
    let method = if l.starts_with("-clip") {
        LimitMethod::Clip
    } else if l.starts_with("-posrescale") {
        LimitMethod::Posrescale
    } else if l.starts_with("-rescale") {
        LimitMethod::Rescale
    } else {
        return Err(Error::param("method", "Error: unknown argument!"));
    };
    Ok(json!({ "method": method }))
}

/// the engine `quick_minmax` over every channel (NaN ignored).
fn minmax(d: &[f32]) -> Option<(f64, f64)> {
    let (lo, hi) = crate::parx::extremes(d);
    (lo <= hi).then(|| (f64::from(lo), f64::from(hi)))
}

fn exec_limit(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let method: LimitMethod =
        serde_json::from_value(v.get("method").cloned().unwrap_or(Value::Null)).map_err(|x| Error::param("method", x.to_string()))?;
    let img = e.image_mut()?;
    if super::plan_ushort(img) || (!img.meta.plan_float && img.meta.source_format == Some(SampleFormat::U8)) {
        return Ok(Outcome::msg("16-bit images cannot have out-of-range pixels: nothing to do."));
    }
    let Some((minval, maxval)) = minmax(img.data()) else { return Err(Error::param("image", "statistics computation failed")) };
    if maxval <= 1.0 && minval >= 0.0 {
        return Ok(Outcome::msg("No pixels require clipping. Nothing to do..."));
    }
    let d = img.data_mut();
    match method {
        LimitMethod::Clip => d.iter_mut().for_each(|x| *x = x.clamp(0.0, 1.0)),
        LimitMethod::Posrescale => {
            d.iter_mut().for_each(|x| *x = if *x < 0.0 { 0.0 } else { *x });
            if maxval > 1.0 {
                let s = (1.0 / maxval) as f32;
                d.iter_mut().for_each(|x| *x *= s);
            }
        }
        LimitMethod::Rescale => {
            let range = maxval - minval;
            if minval < 0.0 {
                let s = minval as f32;
                d.iter_mut().for_each(|x| *x -= s);
            }
            if range > 1.0 {
                let s = (1.0 / range) as f32;
                d.iter_mut().for_each(|x| *x *= s);
            }
        }
    }
    Ok(Outcome::msg("Pixel limits applied successfully."))
}

// ------------------------------------------------------------------------- ffill

#[derive(Debug, Serialize, Deserialize)]
struct FfillParams {
    level: u64,
    /// x, y (the engine frame), w, h; `None` = the selection.
    #[serde(default)]
    area: Option<[usize; 4]>,
}

fn parse_ffill(args: &[String]) -> Result<Value> {
    let level = args.first().ok_or_else(|| words::usage_err("ffill value [x y width height]"))?;
    let level = words::uint(level, "value")?;
    if level > 65535 {
        return Err(Error::param("value", "Value must be positive and less than 65535."));
    }
    let area = match args {
        [_, x, y, w, h] => Some([
            words::uint(x, "x")? as usize,
            words::uint(y, "y")? as usize,
            words::uint(w, "width")? as usize,
            words::uint(h, "height")? as usize,
        ]),
        _ => None,
    };
    ser(&FfillParams { level, area })
}

/// the engine `fill` of one rectangle given in the engine's frame.
fn fill_area(img: &mut Image, level: u64, [x, y, aw, ah]: [usize; 4]) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    if x + aw > w || y + ah > h {
        return Err(Error::param("area", "Wrong parameters."));
    }
    let row0 = engine_to_tstar(img, y, ah)?;
    let flevel = level as f32 * robust::INV_USHRT_MAX_SINGLE;
    for c in 0..img.channels() {
        if let Some(plane) = img.plane_mut(c) {
            crate::parx::chunks_exact_mut(&mut plane[row0 * w..(row0 + ah) * w], w, |row| row[x..x + aw].fill(flevel));
        }
    }
    Ok(())
}

/// `ffill`: the area, then its point reflection through the image centre.
/// the engine `process_ffill`: the selection, when there is one, replaces the coordinates.
fn exec_ffill(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: FfillParams = de(v)?;
    let sel = e.selection.filter(|s| s.w > 0 && s.h > 0).map(|s| [s.x, s.y, s.w, s.h]);
    let area = sel.or(p.area).ok_or_else(|| Error::param("area", "Fill2: select a region or provide x, y, width, height"))?;
    let img = e.image_mut()?;
    let [x, y, w, h] = area;
    if x + w > img.width() || y + h > img.height() {
        return Err(Error::param("area", "Wrong parameters."));
    }
    fill_area(img, p.level, area)?;
    let mirrored = [img.width() - x - w, img.height() - y - h, w, h];
    fill_area(img, p.level, mirrored)?;
    Ok(Outcome::default())
}

// ------------------------------------------------------------------------- mirrorx_single

#[derive(Debug, Serialize, Deserialize)]
struct FileParam {
    file: String,
}

fn parse_one_file(args: &[String]) -> Result<Value> {
    let f = args.first().ok_or_else(|| words::usage_err("mirrorx_single image"))?;
    ser(&FileParam { file: f.clone() })
}

/// `mirrorx_single image`: a FITS file whose rows are not declared bottom-up is mirrored in
/// place (`ROWORDER` toggled to `BOTTOM-UP`, sample type kept).
fn exec_mirrorx_single(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: FileParam = de(v)?;
    let path = super::io::find_input(e, &super::io::expand_home(&p.file))
        .map_err(|_| Error::param("image", format!("Error opening image {}: file not found or not supported.", p.file)))?;
    let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
    if !matches!(ext.as_str(), "fit" | "fits" | "fts") {
        return Err(Error::unsupported("mirrorx_single", "only single FITS images are handled"));
    }
    let mut img = astrot_io::load(&path)?;
    if img.meta.get_str("ROWORDER").map(str::trim_end) == Some("BOTTOM-UP") {
        return Ok(Outcome::msg("Image data is already bottom-up"));
    }
    let h = img.height() as f64;
    astrot_core::wcs::remap_pixels(&mut img.meta, [1.0, 0.0, 0.0, -1.0], [0.0, h + 1.0]);
    astrot_ops::mirror_x(&mut img);
    img.meta.set("ROWORDER", CardValue::Str("BOTTOM-UP".into()), "Order of the rows in image array");
    img.meta.push_history("TOP-DOWN mirror");
    let format = super::seqproc::orig_bitpix_format(&img);
    astrot_fits::write_image(&path, &img, format)?;
    Ok(Outcome::msg("Mirroring image to convert to bottom-up data"))
}

// ------------------------------------------------------------------------- new

#[derive(Debug, Serialize, Deserialize)]
struct NewParams {
    width: usize,
    height: usize,
    channels: usize,
    #[serde(default)]
    name: Option<String>,
}

pub(crate) fn parse_new(args: &[String]) -> Result<Value> {
    // The rows of the window name the three numbers; the word list gives them in order.
    if args.iter().any(|a| a.starts_with("-width=")) {
        let num = |k: &str, d: f64| -> Result<f64> { words::opt(args, k).map(|v| words::num(v, k)).transpose().map(|v| v.unwrap_or(d)) };
        let width = num("width", 1000.0)?;
        let height = num("height", 1000.0)?;
        let channels = num("channels", 3.0)?;
        if width <= 0.0 || height <= 0.0 {
            return Err(Error::param("size", "Width and Height must be positive values."));
        }
        if channels != 1.0 && channels != 3.0 {
            return Err(Error::param("nb_channel", "Number of layers MUST be 1 or 3"));
        }
        let name = words::opt(args, "file").or_else(|| words::opt(args, "path")).map(String::from);
        return ser(&NewParams {
            width: width as usize,
            height: height as usize,
            channels: channels as usize,
            name: name.filter(|n| !n.is_empty()),
        });
    }
    if args.len() < 3 {
        return Err(words::usage_err("new width height nb_channel [filename]"));
    }
    let width = strtod_prefix(&args[0]).map(|v| v as i64).unwrap_or(0);
    let height = strtod_prefix(&args[1]).map(|v| v as i64).unwrap_or(0);
    let channels = words::uint(&args[2], "nb_channel").map_err(|_| Error::param("nb_channel", "Number of layers MUST be 1 or 3"))?;
    if channels != 1 && channels != 3 {
        return Err(Error::param("nb_channel", "Number of layers MUST be 1 or 3"));
    }
    if width <= 0 || height <= 0 {
        return Err(Error::param("size", "Width and Height must be positive values."));
    }
    ser(&NewParams {
        width: width as usize,
        height: height as usize,
        channels: channels as usize,
        name: args.get(3).filter(|s| !s.is_empty()).cloned(),
    })
}

/// `new`: a black float image becomes the loaded image.
pub(crate) fn exec_new(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: NewParams = de(v)?;
    let mut img = Image::from_planar(p.width, p.height, p.channels, vec![0.0; p.width * p.height * p.channels])?;
    img.meta.source_format = Some(SampleFormat::F32);
    e.image = Some(img);
    e.image_path = p.name.as_ref().map(|n| e.resolve(n));
    e.history.clear();
    Ok(Outcome::msg(format!("new {}x{}x{} image", p.width, p.height, p.channels)))
}

// ------------------------------------------------------------------------- pwd

fn exec_pwd(e: &mut Engine, _: &Value) -> Result<Outcome> {
    Ok(Outcome {
        messages: vec![format!("Current working directory: '{}'", e.cwd.display())],
        data: Some(json!({"cwd": e.cwd.display().to_string()})),
    })
}

// ------------------------------------------------------------------------- histo

#[derive(Debug, Serialize, Deserialize)]
struct HistoParams {
    channel: usize,
}

pub(crate) fn parse_histo(args: &[String]) -> Result<Value> {
    let c = args.first().ok_or_else(|| words::usage_err("histo channel"))?;
    let channel = words::uint(c, "channel").map_err(|_| Error::param("channel", "channel must be 0, 1 or 2"))? as usize;
    if channel > 2 {
        return Err(Error::param("channel", "channel must be 0, 1 or 2"));
    }
    ser(&HistoParams { channel })
}

/// GSL `find` on uniform ranges (linear guess, then binary search).
fn gsl_bin(range: &[f64], x: f64) -> Option<usize> {
    let n = range.len() - 1;
    if x.is_nan() || x < range[0] || x >= range[n] {
        return None;
    }
    let u = (x - range[0]) / (range[n] - range[0]);
    let lin = (u * n as f64) as usize;
    if lin < n && x >= range[lin] && x < range[lin + 1] {
        return Some(lin);
    }
    let (mut lo, mut hi) = (0usize, n);
    while hi - lo > 1 {
        let mid = (hi + lo) / 2;
        if x >= range[mid] {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(lo)
}

/// the engine `computeHisto`: 65536 bins over [0, 1 + 1/65535] for float data, [0, 65536] for
/// 16-bit data; zeros are not counted.
pub(crate) fn compute_histo(img: &Image, layer: usize) -> Vec<u64> {
    let size = 65535usize;
    let ushort = super::plan_ushort(img);
    let xmax = if ushort { (size + 1) as f64 } else { 1.0 + 1.0 / size as f64 };
    let n = size + 1;
    let range: Vec<f64> = (0..=n).map(|i| (i as f64 / n as f64) * xmax).collect();
    let Some(plane) = img.plane(layer) else { return vec![0; n] };
    crate::parx::histogram(plane, n, |&v| {
        let x = if ushort { f64::from(robust::word_of(v)) } else { f64::from(v) };
        if x == 0.0 { None } else { gsl_bin(&range, x) }
    })
}

pub(crate) fn exec_histo(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: HistoParams = de(v)?;
    let img = e.image()?;
    if p.channel >= img.channels() {
        return Err(Error::param("channel", "the image has no such channel"));
    }
    let h = compute_histo(img, p.channel);
    let name = if img.channels() == 1 { "bw" } else { ["red", "green", "blue"][p.channel] };
    let file = format!("histo_{name}.dat");
    let mut text = String::with_capacity(h.len() * 8);
    for (i, c) in h.iter().enumerate() {
        text.push_str(&format!("{i} {c}\n"));
    }
    let path = e.resolve(&file);
    astrot_core::atomic::save(&path, text).map_err(|err| Error::io(&path, err))?;
    Ok(Outcome { messages: vec![format!("Saved {file}")], data: Some(json!({"file": path.display().to_string()})) })
}

// ------------------------------------------------------------------------- update_key

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub(crate) enum KeyOp {
    /// `update_key key value [comment]`
    Set { key: String, value: String, comment: Option<String> },
    /// `update_key -delete key`
    Delete { key: String },
    /// `update_key -modify key newkey`
    Modify { key: String, newkey: String },
    /// `update_key -comment text`
    Comment { text: String },
}

/// the engine `replace_wide_char` keeps ASCII; non-ASCII characters are replaced.
fn narrow(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii() { c } else { '_' }).collect()
}

pub(crate) fn parse_key_words(args: &[String]) -> Result<KeyOp> {
    let usage = "update_key { key value [keycomment] | -delete key | -modify key newkey | -comment text }";
    let first = args.first().ok_or_else(|| words::usage_err(usage))?;
    let check = |k: &str| -> Result<String> {
        let k = narrow(k);
        if k.len() > 8 {
            return Err(Error::param("key", "The size of the key can't exceed 8 characters."));
        }
        Ok(k)
    };
    if first.starts_with('-') {
        return match (first.as_str(), args.get(1), args.get(2)) {
            ("-delete", Some(k), _) => Ok(KeyOp::Delete { key: check(k)? }),
            ("-modify", Some(k), Some(n)) => Ok(KeyOp::Modify { key: check(k)?, newkey: narrow(n) }),
            ("-comment", Some(t), _) => Ok(KeyOp::Comment { text: narrow(t) }),
            _ => Err(words::usage_err(usage)),
        };
    }
    let value = args.get(1).ok_or_else(|| words::usage_err(usage))?;
    Ok(KeyOp::Set { key: check(first)?, value: narrow(value), comment: if args.len() == 3 { Some(narrow(&args[2])) } else { None } })
}

fn parse_update_key(args: &[String]) -> Result<Value> {
    ser(&parse_key_words(args)?)
}

/// cfitsio value typing of `fits_update_card` after `process_keyword_string_value`: a value
/// with a space is quoted (`ffs2c`) and stays a string; otherwise integers, reals and `T`/`F`
/// keep their type and anything else is a string.
fn typed_value(v: &str) -> CardValue {
    if v.contains(' ') {
        return CardValue::Str(v.to_string());
    }
    if let Some(inner) = v.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) {
        return CardValue::Str(inner.replace("''", "'").trim_end().to_string());
    }
    match v {
        "T" => return CardValue::Logical(true),
        "F" => return CardValue::Logical(false),
        _ => {}
    }
    if let Ok(i) = v.parse::<i64>() {
        return CardValue::Int(i);
    }
    if v.contains(['.', 'e', 'E']) && v.parse::<f64>().is_ok_and(f64::is_finite) {
        return CardValue::Real(v.parse::<f64>().unwrap_or(0.0));
    }
    CardValue::Str(v.to_string())
}

/// Keywords the engine refuses to change (`keyword_is_protected`): structural ones and DATE.
fn protected(key: &str) -> bool {
    matches!(key, "SIMPLE" | "BITPIX" | "NAXIS" | "NAXIS1" | "NAXIS2" | "NAXIS3" | "EXTEND" | "BZERO" | "BSCALE" | "DATE" | "END")
}

pub(crate) fn apply_key_op(img: &mut Image, op: &KeyOp) -> Result<String> {
    let m = &mut img.meta;
    match op {
        KeyOp::Set { key, value, comment } => {
            let k = key.to_ascii_uppercase();
            if protected(&k) {
                return Err(Error::param("key", format!("Keyword {k} is protected and cannot be modified")));
            }
            let comment = comment.clone().or_else(|| m.card(&k).map(|c| c.comment.clone())).unwrap_or_default();
            m.set(&k, typed_value(value), &comment);
            Ok(format!("Keyword {k} updated"))
        }
        KeyOp::Delete { key } => {
            let k = key.to_ascii_uppercase();
            if protected(&k) {
                return Err(Error::param("key", format!("Keyword {k} is protected and cannot be deleted")));
            }
            if m.remove(&k) == 0 {
                return Err(Error::param("key", format!("Keyword {k} not found")));
            }
            Ok(format!("Keyword {k} deleted"))
        }
        KeyOp::Modify { key, newkey } => {
            // `updateFITSKeyword` reads the new name from column 41 of the template card and ends
            // the string at column 48, so the name keeps 7 characters at most.
            let (k, n) = (key.to_ascii_uppercase(), newkey.to_ascii_uppercase().chars().take(7).collect::<String>());
            if protected(&k) {
                return Err(Error::param("key", format!("Keyword {k} is protected and cannot be renamed")));
            }
            let card = m.cards.iter_mut().find(|c| c.key == k).ok_or_else(|| Error::param("key", format!("Keyword {k} not found")))?;
            // `updateFITSKeyword` renames the card of the header it has just written, where a
            // known keyword carries the comment of the keyword table.
            if let Some(standard) = astrot_fits::known_comment(&k) {
                card.comment = standard.to_string();
            }
            card.key = n.clone();
            Ok(format!("Keyword {k} renamed to {n}"))
        }
        KeyOp::Comment { text } => {
            m.cards.push(astrot_core::Card::new("COMMENT", CardValue::None, text.clone()));
            Ok("Comment added".into())
        }
    }
}

fn exec_update_key(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let op: KeyOp = de(v)?;
    let msg = apply_key_op(e.image_mut()?, &op)?;
    // updateFITSKeyword: the header text is rebuilt from the cards of the image.
    let fmt = super::io::plan_memory_format(e.image()?, e.save_format);
    e.fits_header = super::io::fits_header_of_image(e.image()?, fmt);
    Ok(Outcome::msg(msg))
}

// ------------------------------------------------------------------------- satu

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SatuParams {
    amount: f64,
    background_factor: f64,
    hue_range: u8,
}

/// the engine `satu_set_hues_from_types` (degrees).
fn satu_hues(t: u8) -> (f64, f64) {
    match t {
        0 => (346.0, 20.0),
        1 => (21.0, 60.0),
        2 => (61.0, 200.0),
        3 => (170.0, 200.0),
        4 => (201.0, 280.0),
        5 => (281.0, 345.0),
        _ => (0.0, 360.0),
    }
}

/// the engine `rgb_to_hsl` (double, hue in [0, 1]).
pub(super) fn rgb_to_hsl(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let v = r.max(g).max(b);
    let m = r.min(g).min(b);
    let l = (m + v) / 2.0;
    if l <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let vm = v - m;
    if vm <= 0.0 {
        return (0.0, 0.0, l);
    }
    let s = vm / if l <= 0.5 { v + m } else { 2.0 - v - m };
    let (r2, g2, b2) = ((v - r) / vm, (v - g) / vm, (v - b) / vm);
    let h = if r == v {
        if g == m { 5.0 + b2 } else { 1.0 - g2 }
    } else if g == v {
        if b == m { 1.0 + r2 } else { 3.0 - b2 }
    } else if r == m {
        3.0 + g2
    } else {
        5.0 - r2
    };
    (h / 6.0, s, l)
}

/// the engine `hsl_to_rgb` (Fishkin, double, hue in [0, 1]).
pub(super) fn hsl_to_rgb(h: f64, sl: f64, l: f64) -> (f64, f64, f64) {
    let mut h = h;
    if h >= 1.0 {
        h -= 1.0;
    }
    let v = if l <= 0.5 { l * (1.0 + sl) } else { l + sl - l * sl };
    if v <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let m = l + l - v;
    let sv = (v - m) / v;
    h *= 6.0;
    let sextant = h as i32;
    let fract = h - f64::from(sextant);
    let vsf = v * sv * fract;
    let (mid1, mid2) = (m + vsf, v - vsf);
    match sextant {
        0 => (v, mid1, m),
        1 => (mid2, v, m),
        2 => (m, v, mid1),
        3 => (m, mid2, v),
        4 => (mid1, m, v),
        _ => (v, m, mid2),
    }
}

/// the engine `rgb_to_hsl_float_sat`: hue in sextants [0, 6]; pixels whose lightness is below
/// `low` only get `l = 0` (hue and saturation are not computed).
pub(crate) fn rgb_to_hsl_float_sat(r: f32, g: f32, b: f32, low: f32) -> Option<(f32, f32, f32)> {
    let v = r.max(g).max(b);
    let m = r.min(g).min(b);
    if m + v < low + low {
        return None;
    }
    let l = (m + v) / 2.0;
    let vm = v - m;
    if vm <= 0.0 {
        return Some((0.0, 0.0, l));
    }
    let s = vm / if l <= 0.5 { v + m } else { 2.0 - v - m };
    let h = if r == v {
        let (g2, b2) = ((v - g) / vm, (v - b) / vm);
        if g == m { 5.0 + b2 } else { 1.0 - g2 }
    } else if g == v {
        let (r2, b2) = ((v - r) / vm, (v - b) / vm);
        if b == m { 1.0 + r2 } else { 3.0 - b2 }
    } else {
        let (r2, g2) = ((v - r) / vm, (v - g) / vm);
        if r == m { 3.0 + g2 } else { 5.0 - r2 }
    };
    Some((h, s, l))
}

/// the engine `hsl_to_rgb_float_sat` (hue in sextants).
pub(crate) fn hsl_to_rgb_float_sat(h: f32, sl: f32, l: f32) -> (f32, f32, f32) {
    let h = if h >= 6.0 { h - 6.0 } else { h };
    let v = if l <= 0.5 { l * (1.0 + sl) } else { l + sl - l * sl };
    if v <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let m = l + l - v;
    let sv = (v - m) / v;
    let sextant = h as i32;
    let fract = h - sextant as f32;
    let vsf = v * sv * fract;
    let (mid1, mid2) = (m + vsf, v - vsf);
    match sextant {
        0 => (v, mid1, m),
        1 => (mid2, v, m),
        2 => (m, v, mid1),
        3 => (m, mid2, v),
        4 => (mid1, m, v),
        _ => (v, m, mid2),
    }
}

/// `statistics(green, STATS_BASIC)`: (median, sigma) of the non-zero samples, in ADU for
/// 16-bit images and in [0, 1] otherwise.
fn green_median_sigma(img: &Image, ushort: bool) -> Result<(f64, f64)> {
    let plane = img.plane(1).ok_or_else(|| Error::param("image", "satu needs an RGB image"))?;
    let fail = || Error::param("statistics", "Error: statistics computation failed.");
    if ushort {
        let words: Vec<u16> = crate::parx::map_collect(plane, |&v| robust::word_of(v));
        let (n, _mean, sigma) = robust::fn_mean_sigma_u16(&words);
        if n == 0 {
            return Err(fail());
        }
        let mut good: Vec<u16> = crate::parx::gather(&words, |_, &w| (w != 0).then_some(w));
        Ok((robust::histogram_median_u16(&mut good), sigma))
    } else {
        let (n, _mean, sigma) = robust::fn_mean_sigma_f32(plane);
        if n == 0 {
            return Err(fail());
        }
        let good: Vec<f32> = crate::parx::gather(plane, |_, &v| (v != 0.0 && !v.is_nan()).then_some(v));
        Ok((robust::histogram_median_f32(&good), sigma))
    }
}

/// the engine `enhance_saturation_ushort` / `enhance_saturation_float`.
/// Applies the histogram saturation model. Returns false, leaving the pixels alone, when the
/// frame has a single channel: there is no hue to stretch.
fn apply_satu(img: &mut Image, p: &SatuParams) -> Result<bool> {
    if img.channels() < 3 {
        return Ok(false);
    }
    let ushort = super::plan_ushort(img);
    let (hmin_deg, hmax_deg) = satu_hues(p.hue_range);
    let n = img.width() * img.height();
    if ushort {
        let mut bg = 0.0f64;
        if p.background_factor > 0.0 {
            let (median, sigma) = green_median_sigma(img, true)?;
            bg = (median + sigma) * p.background_factor;
            bg /= 65535.0;
        }
        let (h_min_d, h_max_d) = (hmin_deg / 360.0, hmax_deg / 360.0);
        let loop_range = h_min_d > h_max_d;
        let s_mult = 1.0 + p.amount;
        let (h_min, h_max) = (f64::from(h_min_d as f32), f64::from(h_max_d as f32));
        let norm = 65535.0f64;
        let invnorm = 1.0 / norm;
        let d = img.data_mut();
        let (rp, rest) = d.split_at_mut(n);
        let (gp, bp) = rest.split_at_mut(n);
        crate::parx::each_mut_enum3(&mut rp[..n], &mut gp[..n], &mut bp[..n], |_i, rp_at, gp_at, bp_at| {
            let mut r = f64::from(robust::word_of(*rp_at)) * invnorm;
            let mut g = f64::from(robust::word_of(*gp_at)) * invnorm;
            let mut b = f64::from(robust::word_of(*bp_at)) * invnorm;
            let (h, mut s, l) = rgb_to_hsl(r, g, b);
            if l > bg {
                let inside = if loop_range { h >= h_min || h <= h_max } else { h >= h_min && h <= h_max };
                if inside {
                    s *= s_mult;
                }
                s = s.clamp(0.0, 1.0);
                (r, g, b) = hsl_to_rgb(h, s, l);
            }
            (*rp_at) = f32::from(robust::round_to_word(r * norm)) / 65535.0;
            (*gp_at) = f32::from(robust::round_to_word(g * norm)) / 65535.0;
            (*bp_at) = f32::from(robust::round_to_word(b * norm)) / 65535.0;
        });
        return Ok(true);
    }
    let mut bg = 0.0f32;
    if p.background_factor > 0.0 {
        let (median, sigma) = green_median_sigma(img, false)?;
        // `float bg = (median + sigma) * factor; bg /= normValue` with normValue = 1.
        bg = ((median + sigma) * p.background_factor) as f32;
    }
    let (h_min_d, h_max_d) = (hmin_deg / 60.0, hmax_deg / 60.0);
    let loop_range = h_min_d > h_max_d;
    let s_mult = (1.0f64 + p.amount) as f32;
    let (h_min, h_max) = (h_min_d as f32, h_max_d as f32);
    let d = img.data_mut();
    let (rp, rest) = d.split_at_mut(n);
    let (gp, bp) = rest.split_at_mut(n);
    crate::parx::each_mut_enum3(rp, gp, &mut bp[..n], |_, rp, gp, bp| {
        let Some((h, mut s, l)) = rgb_to_hsl_float_sat(*rp, *gp, *bp, bg) else { return };
        if l > bg {
            let inside = if loop_range { h >= h_min || h <= h_max } else { h >= h_min && h <= h_max };
            if inside {
                s *= s_mult;
            }
            s = s.clamp(0.0, 1.0);
            let (nr, ng, nb) = hsl_to_rgb_float_sat(h, s, l);
            *rp = nr;
            *gp = ng;
            *bp = nb;
        }
    });
    Ok(true)
}

pub(crate) fn exec_satu(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SatuParams = de(v)?;
    if !apply_satu(e.image_mut()?, &p)? {
        return Ok(Outcome::msg("Saturation: the frame has a single channel, so there is no color to saturate"));
    }
    Ok(Outcome::msg(format!(
        "Applying saturation enhancement of {}%, from level {} times (median + sigma).",
        robust::round_to_int(p.amount * 100.0),
        p.background_factor
    )))
}

// ------------------------------------------------- linear_fit to a reference over a range

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LinearMatchParams {
    reference: String,
    #[serde(default)]
    low: Option<f64>,
    #[serde(default)]
    high: Option<f64>,
    /// Second form of the command: the file whose statistics are matched to the reference.
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    out: Option<String>,
}

pub(super) fn parse_linear_match(args: &[String]) -> Result<Value> {
    let usage = "linear_match reference target [-out=] | linear_match reference low high";
    let [reference, rest @ ..] = args else { return Err(words::usage_err(usage)) };
    if rest.is_empty() {
        return Err(words::usage_err(usage));
    }
    // The script form names the file to normalise (the reference's own script dialect); the
    // pipeline form fits the loaded image to a reference over a percentile window.
    let options: Vec<&String> = rest.iter().filter(|a| a.starts_with('-')).collect();
    let words_only: Vec<&String> = rest.iter().filter(|a| !a.starts_with('-')).collect();
    if words_only.len() == 1 && options.iter().all(|o| o.starts_with("-out=")) {
        let out = options.iter().find_map(|a| a.strip_prefix("-out=").map(str::to_string));
        return ser(&LinearMatchParams { reference: reference.clone(), low: None, high: None, target: Some(words_only[0].clone()), out });
    }
    let ([low, high], true) = (words_only.as_slice(), options.is_empty()) else { return Err(words::usage_err(usage)) };
    let low_v = strtod_prefix(low)
        .filter(|v| (0.0..=1.0).contains(v))
        .ok_or_else(|| Error::param("low", "Low value must be in the [0, 1] range."))?;
    let high_v = strtod_prefix(high)
        .filter(|v| (0.0..=1.0).contains(v))
        .ok_or_else(|| Error::param("high", "High value must be in the [0, 1] range."))?;
    ser(&LinearMatchParams { reference: reference.clone(), low: Some(low_v), high: Some(high_v), target: None, out: None })
}

/// GSL `gsl_fit_linear` (running means, then the slope; returns `(c0, c1)`).
fn gsl_fit_linear(n: usize, x: impl Fn(usize) -> f64 + Sync, y: impl Fn(usize) -> f64 + Sync) -> (f64, f64) {
    // the running mean of `n` values: each step takes the one before, so the two of a pass run side by side
    fn mean(n: usize, of: impl Fn(usize) -> f64) -> f64 {
        (0..n).fold(0.0f64, |m, i| m + (of(i) - m) / (i as f64 + 1.0))
    }
    let (m_x, m_y) = rayon::join(|| mean(n, &x), || mean(n, &y));
    let dx = |i: usize| x(i) - m_x;
    let (m_dx2, m_dxdy) = rayon::join(|| mean(n, |i| dx(i) * dx(i)), || mean(n, |i| dx(i) * (y(i) - m_y)));
    let b = m_dxdy / m_dx2;
    let a = m_y - m_x * b;
    (a, b)
}

/// the engine `inInterval(float val, float low, float high)`.
fn in_interval(val: f32, low: f32, high: f32) -> bool {
    let max_val = if val > low { val } else { low };
    val == if max_val < high { max_val } else { high }
}

/// the engine `find_linear_coeff_*`: per channel, the pixels whose reference value is non-zero and
/// in [low, high] and whose target value is non-zero; the engine then drops the last collected pair
/// (`j--`) before `gsl_fit_linear`. Returns `(a, b)` per channel with `target * a + b`.
fn linear_coeffs(target: &Image, reference: &Image, low: f64, high: f64) -> Result<Vec<(f64, f64)>> {
    if target.width() != reference.width() || target.height() != reference.height() || target.channels() != reference.channels() {
        return Err(Error::param(
            "reference",
            super::unlike(
                (target.width(), target.height(), target.channels()),
                (reference.width(), reference.height(), reference.channels()),
            ),
        ));
    }
    let t_ushort = super::plan_ushort(target);
    let r_ushort = super::plan_ushort(reference);
    let (low_c, high_c) = if r_ushort { (low * 65535.0, high * 65535.0) } else { (low, high) };
    let (lowf, highf) = (low_c as f32, high_c as f32);
    crate::parx::task_range(reference.channels(), |c| {
        let (tp, rp) = (target.plane(c).unwrap_or(&[]), reference.plane(c).unwrap_or(&[]));
        // the pairs stay in the precision of the images: they are as many as the pixels
        let pairs: Vec<(f32, f32)> = crate::parx::gather(rp, |i, &r| {
            let rv = if r_ushort { f32::from(robust::word_of(r)) } else { r };
            if !(in_interval(rv, lowf, highf) && rv != 0.0) {
                return None;
            }
            let xv = if t_ushort {
                let w = robust::word_of(tp[i]);
                if w == 0 {
                    return None;
                }
                f32::from(w)
            } else {
                if tp[i] == 0.0 {
                    return None;
                }
                tp[i]
            };
            Some((xv, rv))
        });
        let whole = |v: f32, ushort: bool| if ushort { f64::from(v) * robust::INV_USHRT_MAX_DOUBLE } else { f64::from(v) };
        let j = pairs.len() as i64 - 1;
        if j <= 1 {
            return Err(Error::param("reference", "Error! Need at least 2 points..."));
        }
        let (c0, c1) = gsl_fit_linear(j as usize, |i| whole(pairs[i].0, t_ushort), |i| whole(pairs[i].1, r_ushort));
        Ok((c1, c0))
    })
    .into_iter()
    .collect()
}

/// Median and median absolute deviation of the first `n` samples, the statistics the script
/// command matches (plain MAD, no normalisation factor).
fn median_mad(data: &[f32], n: usize) -> (f64, f64) {
    let mut values: Vec<f32> = data[..n.min(data.len())].to_vec();
    let median = robust::quickmedian_f32(&mut values);
    let mut dev: Vec<f32> = crate::parx::map_collect(&data[..n.min(data.len())], |v| (f64::from(*v) - median).abs() as f32);
    (median, robust::quickmedian_f32(&mut dev))
}

pub(super) fn exec_linear_match(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: LinearMatchParams = de(v)?;
    let path = super::io::find_input(e, &super::io::expand_home(&p.reference))?;
    if let Some(target) = &p.target {
        // Script form: scale and offset from the median and the MAD of the first channel of each
        // file, applied to every channel of the target, written back as a 32-bit result.
        let reference = astrot_io::load(&path)?;
        let target_path = super::io::find_input(e, &super::io::expand_home(target))?;
        let mut img = astrot_io::load(&target_path)?;
        let n_ref = reference.width() * reference.height();
        let n_tgt = img.width() * img.height();
        let (ref_median, ref_mad) = median_mad(reference.plane(0).unwrap_or(&[]), n_ref);
        let (tgt_median, mut tgt_mad) = median_mad(img.plane(0).unwrap_or(&[]), n_tgt);
        if tgt_mad == 0.0 {
            tgt_mad = 1.0;
        }
        let scale = ref_mad / tgt_mad;
        let offset = ref_median - tgt_median * scale;
        for c in 0..img.channels() {
            if let Some(plane) = img.plane_mut(c) {
                crate::parx::each_mut(&mut (plane)[..], |v| {
                    *v = (*v as f64 * scale + offset) as f32;
                });
            }
        }
        img.meta.plan_float = true;
        // in the format of its name, which for the target itself is the one it has
        let out_path = p.out.as_ref().map_or(target_path, |out| super::io::with_ext(e, out, &e.fits_ext));
        astrot_io::save_as_shown(&out_path, &img, &astrot_io::SaveOptions { sample: SampleFormat::F32, ..Default::default() })?;
        return Ok(Outcome {
            messages: vec![format!("Linear match: scale {scale:.6}, offset {offset:.6}")],
            data: Some(json!({ "scale": scale, "offset": offset, "path": out_path.display().to_string() })),
        });
    }
    let (low, high) = (p.low.unwrap_or(0.0), p.high.unwrap_or(1.0));
    let mut reference = astrot_io::load(&path)?;
    // the engine reads the reference as float when the target is float (`force_float`).
    if !super::plan_ushort(e.image()?) {
        reference.meta.plan_float = true;
    }
    let coeffs = linear_coeffs(e.image()?, &reference, low, high)?;
    let img = e.image_mut()?;
    let ushort = super::plan_ushort(img);
    let n = img.width() * img.height();
    let mut messages = vec!["Linear fit functions:".to_string()];
    for (c, &(a, b)) in coeffs.iter().enumerate() {
        messages.push(format!("y_{c} = {} + {}*x_{c}", astrot_seq::cfmt::fmt_e(b, 6), astrot_seq::cfmt::fmt_e(a, 6)));
        if let Some(plane) = img.plane_mut(c) {
            let n = n.min(plane.len());
            crate::parx::each_mut(&mut plane[..n], |v| {
                *v = if ushort {
                    f32::from(robust::round_to_word(f64::from(robust::word_of(*v)) * a + b * 65535.0)) / 65535.0
                } else {
                    (f64::from(*v) * a + b) as f32
                };
            });
        }
    }
    Ok(Outcome { messages, data: Some(json!({"coefficients": coeffs})) })
}

// ------------------------------------------------------------------------- fixbanding

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct BandingParams {
    pub amount: f64,
    pub sigma: f64,
    #[serde(default)]
    pub vertical: bool,
}

/// `fixbanding amount sigma [-vert[ical]]` (also the tail of `seqfixbanding`): the amount in
/// `]0, 4]`, the sigma of the highlight protection in `[0, 5]`, 0 disabling it.
pub(crate) fn parse_banding_words(args: &[String]) -> Result<BandingParams> {
    let [amount, sigma, rest @ ..] = args else { return Err(words::usage_err("fixbanding amount sigma [-vert[ical]]")) };
    let amount = strtod_prefix(amount)
        .filter(|v| *v > 0.0 && *v <= 4.0)
        .ok_or_else(|| Error::param("amount", "Amount value must be in the ]0, 4] range."))?;
    let sigma = strtod_prefix(sigma)
        .filter(|v| (0.0..=5.0).contains(v))
        .ok_or_else(|| Error::param("sigma", "sigma value must be in the [0, 5] range, 0 for disabled."))?;
    let mut vertical = false;
    for a in rest {
        if a == "-vert" || a == "-vertical" {
            vertical = true;
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(BandingParams { amount, sigma, vertical })
}

fn parse_fixbanding(args: &[String]) -> Result<Value> {
    ser(&parse_banding_words(args)?)
}

/// the engine `cvRotateImage(fit, 90)` (`transpose` then `flip(.., 0)`) or `-90` (`transpose` then
/// `flip(.., 1)`) on planar data in memory order.
fn rotate_quarter(img: &Image, plus90: bool) -> Result<Image> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let (nw, nh) = (h, w);
    let npix = w * h;
    let mut out = vec![0f32; npix * c];
    if nw > 0 && nh > 0 {
        for (ch, plane) in img.planes().enumerate() {
            crate::parx::chunks_mut_enum(&mut out[ch * npix..(ch + 1) * npix], nw, |r, out_row| {
                if plus90 {
                    let src_x = nh - 1 - r;
                    for (col, slot) in out_row.iter_mut().enumerate() {
                        *slot = plane[col * w + src_x];
                    }
                } else {
                    for (col, slot) in out_row.iter_mut().enumerate() {
                        *slot = plane[(nw - 1 - col) * w + r];
                    }
                }
            });
        }
    }
    let mut res = img.with_data(nw, nh, c, out)?;
    res.meta = img.meta.clone();
    Ok(res)
}

/// GSL `gsl_stats_*_median_from_sorted_data` of the samples of `line` below `reject`, `None` without
/// any: `middle` brings the two middle ones out of `buf` (float sums are done in single precision, as
/// in GSL's float flavour).
fn median_below<T: Copy + PartialOrd>(
    line: impl Iterator<Item = T>,
    reject: T,
    buf: &mut Vec<T>,
    middle: impl Fn(&mut [T]) -> Option<f64>,
) -> Option<f64> {
    buf.clear();
    buf.extend(line.filter(|v| *v < reject));
    middle(buf)
}

/// The median of the words of `v`, which are reordered.
fn middle_of_words(v: &mut [u16]) -> Option<f64> {
    let n = v.len();
    if n == 0 {
        return None;
    }
    let (left, hi, _) = v.select_nth_unstable(n / 2);
    let hi = *hi;
    let lo = if n % 2 == 1 { hi } else { left.iter().copied().max().unwrap_or(hi) };
    Some(f64::from(u32::from(lo) + u32::from(hi)) / 2.0)
}

/// The engine `BandingEngine_float` / `BandingEngine_ushort` of 1.5: per channel, the median of
/// every row against the median of the image, the rows read without their pixels above
/// `median + sigma * MAD_NORM * MAD` when the highlights are protected (`sigma > 0`; a
/// threshold beyond the range of the data disables it for the channel, a row with nothing below
/// it takes the median of the image), the whole row through `histogram_median` otherwise. The
/// brightest row of each channel is the pedestal of its correction.
pub(crate) fn apply_banding(img: &mut Image, p: &BandingParams) -> Result<()> {
    let ushort = super::plan_ushort(img);
    let protect = p.sigma > 0.0;
    if !protect && (if p.vertical { img.height() } else { img.width() }) < 10 {
        // histogram_median calls the sorting network below 10 samples
        return Err(Error::param("image", "Unsupported operation for very small images"));
    }
    let turned = if p.vertical { Some(rotate_quarter(img, true)?) } else { None };
    let work = turned.as_ref().unwrap_or(img);
    let (w, h, c) = (work.width(), work.height(), work.channels());
    let coeff = p.amount as f32;
    // what is added to every row of every channel
    let mut fix = Vec::with_capacity(h * c);
    for chan in 0..c {
        let plane = work.plane(chan).ok_or_else(|| Error::param("image", "missing channel"))?;
        let (background, mad) = if ushort {
            let mut words: Vec<u16> = crate::parx::map_collect(plane, |&v| robust::word_of(v));
            if crate::parx::count(&words, |&x| x == 0) > 0 {
                words.retain(|&x| x != 0);
            }
            if words.is_empty() {
                return Err(Error::param("statistics", "Error: statistics computation failed."));
            }
            let med = robust::histogram_median_u16(&mut words);
            (med, if protect { f64::from(robust::mad_u16(&words, med)) } else { 0.0 })
        } else {
            let empty = |v: &f32| *v == 0.0 || v.is_nan();
            let good = if crate::parx::count(plane, empty) == 0 {
                std::borrow::Cow::Borrowed(plane)
            } else {
                std::borrow::Cow::Owned(crate::parx::gather(plane, |_, v| (!empty(v)).then_some(*v)))
            };
            if good.is_empty() {
                return Err(Error::param("statistics", "Error: statistics computation failed."));
            }
            let med = robust::histogram_median_f32(&good);
            (med, if protect { robust::mad_f32(&good, med) } else { 0.0 })
        };
        let globalsigma = mad * astrot_core::MAD_NORM;
        let mut rowvalue = vec![0f64; h];
        if ushort {
            let reject = if protect { robust::round_to_word(background + p.sigma * globalsigma) } else { 0 };
            let protect_this = protect && reject != 65535;
            let eval = |buf: &mut Vec<u16>, (row, rv): (usize, &mut f64)| {
                let line = &plane[row * w..(row + 1) * w];
                let words = line.iter().map(|&v| robust::word_of(v));
                let row_median = if protect_this {
                    median_below(words, reject, buf, middle_of_words).unwrap_or(background)
                } else {
                    buf.clear();
                    buf.extend(words);
                    robust::histogram_median_u16(buf)
                };
                *rv = background - row_median;
            };
            if w * h < crate::parx::MIN_LEN {
                let mut buf = Vec::with_capacity(w);
                for item in rowvalue.iter_mut().enumerate() {
                    eval(&mut buf, item);
                }
            } else {
                use rayon::prelude::*;
                rowvalue.par_iter_mut().enumerate().for_each_init(|| Vec::with_capacity(w), eval);
            }
        } else {
            let reject = if protect { (background + p.sigma * globalsigma) as f32 } else { 0.0 };
            let protect_this = protect && reject <= 1.0;
            let eval = |buf: &mut Vec<f32>, (row, rv): (usize, &mut f64)| {
                let line = &plane[row * w..(row + 1) * w];
                let row_median = if protect_this {
                    let middle = |v: &mut [f32]| {
                        crate::parx::mid_pair_total(v).map(|(lo, hi)| f64::from(if v.len() % 2 == 1 { hi } else { (lo + hi) / 2.0 }))
                    };
                    median_below(line.iter().copied(), reject, buf, middle).unwrap_or(background)
                } else {
                    robust::histogram_median_f32(line)
                };
                *rv = background - row_median;
            };
            if w * h < crate::parx::MIN_LEN {
                let mut buf = Vec::with_capacity(w);
                for item in rowvalue.iter_mut().enumerate() {
                    eval(&mut buf, item);
                }
            } else {
                use rayon::prelude::*;
                rowvalue.par_iter_mut().enumerate().for_each_init(|| Vec::with_capacity(w), eval);
            }
        }
        let mut minimum = f64::MAX;
        for &rv in &rowvalue {
            minimum = minimum.min(rv);
        }
        fix.extend(rowvalue.iter().map(|&rv| {
            if ushort {
                let v = f32::from(robust::round_to_word(rv - minimum));
                f32::from(robust::round_to_word(f64::from(v * coeff)))
            } else {
                (rv - minimum) as f32 * coeff
            }
        }));
    }
    let mut turned = turned;
    let work = turned.as_mut().unwrap_or(img);
    crate::parx::chunks_exact_mut_enum(work.data_mut(), w, |row, line| {
        let b = fix[row];
        for a in line {
            if ushort {
                let s = i64::from(robust::word_of(*a)) + b as i64;
                *a = f32::from(robust::truncate_to_word(s)) / 65535.0;
            } else {
                let mut r = *a + b;
                if r > 1.0 {
                    r = 1.0;
                }
                if r < -1.0 {
                    r = 0.0;
                }
                *a = r;
            }
        }
    });
    if let Some(work) = turned {
        *img = rotate_quarter(&work, false)?;
    }
    Ok(())
}

fn exec_fixbanding(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: BandingParams = de(v)?;
    apply_banding(e.image_mut()?, &p)?;
    // banding_log_hook
    Ok(Outcome::msg(if p.sigma > 0.0 {
        format!("Banding Reduction (amount={:.2}, protect=TRUE, sigma={:.2})", p.amount, p.sigma)
    } else {
        format!("Banding Reduction (amount={:.2})", p.amount)
    }))
}

// ------------------------------------------------------------------------- registry

// ------------------------------------------------------------------------- the console

/// the engine `process_help`: the usage of every command, or of the one the line names, followed by
/// what it does and whether a script may run it.
#[derive(Debug, Serialize, Deserialize)]
struct HelpParams {
    command: Option<String>,
}

fn parse_help(args: &[String]) -> Result<Value> {
    ser(&HelpParams { command: args.first().cloned() })
}

fn exec_help(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: HelpParams = de(v)?;
    let mut messages = Vec::new();
    match p.command.as_deref() {
        None => {
            messages.push("********* LIST OF AVAILABLE COMMANDS *********".to_string());
            for c in e.registry.clone() {
                messages.push(c.usage.to_string());
            }
            messages.push("********* END OF THE LIST *********".to_string());
        }
        Some(name) => match e.find(name) {
            None => messages.push(format!("Error: command {name} is not available")),
            Some(c) => {
                messages.push(c.usage.to_string());
                messages.extend(c.summary.split('\n').map(str::to_string));
                messages.push("Can be used in a script: YES".to_string());
            }
        },
    }
    Ok(Outcome { messages, data: None })
}

/// The formats `capabilities` names as read and written. The decoders are part of AstroT, so the list
/// is the same on every system.
const READ_AND_WRITTEN: &[&str] = &["FITS", "XISF", "TIFF", "PNG", "JPEG", "JPEG XL", "WebP", "BMP", "NetPBM", "SER"];

/// the engine `process_capabilities`: what this build can do. The lines are the ones the engine prints
/// where they say something about AstroT, the version, the threads, the memory, the symbolic
/// links and the file formats; the ones about the libraries the engine is built with (OpenMP,
/// libcurl, exiv2, OpenCV, the films) have nothing to say here.
fn exec_capabilities(e: &mut Engine, _: &Value) -> Result<Outcome> {
    let mut messages = vec![format!("AstroT v{}", env!("CARGO_PKG_VERSION"))];
    let threads = e.max_threads();
    messages.push(format!("Threading available ({threads} threads)"));
    if let Some(mb) = available_memory_mb() {
        messages.push(format!("Detected system available memory: {mb} MB"));
    }
    messages.push(if cfg!(unix) { "Can create symbolic links".to_string() } else { "Cannot create symbolic links".to_string() });
    for what in READ_AND_WRITTEN {
        messages.push(format!("Can read and write {what} files"));
    }
    messages.push("Can read AVI files".to_string());
    messages.push(format!("Can read camera RAW files: {}", astrot_io::raw::RAW_EXTENSIONS.join(", ")));
    messages.push("Cannot read HEIF files".to_string());
    Ok(Outcome { messages, data: None })
}

/// The engine `get_available_memory`: the memory a process can still take, in MB.
fn available_memory_mb() -> Option<u64> {
    astrot_core::host::available_memory_bytes().map(|bytes| bytes / (1024 * 1024))
}

/// The engine `set_online_status`: the state every network command checks before it connects.
fn exec_online(e: &mut Engine, _: &Value) -> Result<Outcome> {
    e.online = true;
    Ok(Outcome::msg("AstroT is in online mode."))
}

fn exec_offline(e: &mut Engine, _: &Value) -> Result<Outcome> {
    e.online = false;
    Ok(Outcome::msg("AstroT is in offline mode."))
}

/// the engine `process_clear`: the log of the console goes away. AstroT hands every message to the
/// caller, which clears its own view of them, so there is nothing to print.
fn exec_clear(_: &mut Engine, _: &Value) -> Result<Outcome> {
    Ok(Outcome::default())
}

/// the engine `process_exit`: the front end is asked to stop, and a script stops on this line.
fn exec_exit(e: &mut Engine, _: &Value) -> Result<Outcome> {
    e.exit_requested = true;
    Ok(Outcome { messages: Vec::new(), data: Some(json!({ "exit": true })) })
}
pub(super) fn specs() -> Vec<CommandSpec> {
    let s = |name, usage, summary, needs_image, records_history, parse, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Origin::Engine],
        needs_image,
        records_history,
        parse,
        exec,
        params: &[],
    };
    vec![
        s(
            "ccm",
            "ccm m00 m01 m02 m10 m11 m12 m20 m21 m22 [gamma]",
            "Apply a 3x3 color conversion matrix to an RGB image, then the power 1/gamma",
            true,
            true,
            parse_ccm,
            exec_ccm,
        ),
        s(
            "limit",
            "limit { -clip | -posrescale | -rescale }",
            "Bring out-of-range float pixels back into [0, 1] by clipping or rescaling",
            true,
            true,
            parse_limit,
            exec_limit,
        ),
        s(
            "ffill",
            "ffill value [x y width height]",
            "Fill a rectangle and its point reflection through the center with a value (ADU)",
            true,
            true,
            parse_ffill,
            exec_ffill,
        ),
        s(
            "mirrorx_single",
            "mirrorx_single image",
            "Mirror a FITS file in place to bottom-up row order unless it is already bottom-up",
            false,
            false,
            parse_one_file,
            exec_mirrorx_single,
        ),
        s("pwd", "pwd", "Print the current working directory", false, false, super::no_args, exec_pwd),
        s("help", "help [command]", "Print the usage of every command, or of the one the line names", false, false, parse_help, exec_help),
        s(
            "capabilities",
            "capabilities",
            "Print what this build can do: version, threads, memory and file formats",
            false,
            false,
            super::no_args,
            exec_capabilities,
        ),
        s("clear", "clear", "Clear the log of the console", false, false, super::no_args, exec_clear),
        s("exit", "exit", "Ask the front end to stop, and stop the script on this line", false, false, super::no_args, exec_exit),
        s("online", "online", "Allow the commands that need the network to use it", false, false, super::no_args, exec_online),
        s("offline", "offline", "Forbid the commands that need the network from using it", false, false, super::no_args, exec_offline),
        s(
            "fixbanding",
            "fixbanding amount sigma [-vertical]",
            "Reduce horizontal (or vertical) banding: each row is offset by its median below the background, highlights protected",
            true,
            true,
            parse_fixbanding,
            exec_fixbanding,
        ),
        s(
            "update_key",
            "update_key key value [keycomment]",
            "Set, delete (-delete key), rename (-modify key newkey) a FITS keyword or add a comment (-comment text)",
            true,
            false,
            parse_update_key,
            exec_update_key,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn strtod_prefix_like_glib() {
        assert_eq!(strtod_prefix("1.5abc"), Some(1.5));
        assert_eq!(strtod_prefix("-2e-1"), Some(-0.2));
        assert_eq!(strtod_prefix("abc"), None);
        assert_eq!(strtod_prefix("3"), Some(3.0));
    }

    #[test]
    fn ccm_identity_keeps_data() {
        let mut img = Image::from_planar(2, 1, 3, vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6]).unwrap();
        let p = CcmParams { matrix: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], power: 1.0 };
        apply_ccm(&mut img, &p).unwrap();
        assert_eq!(img.data(), &[0.1, 0.2, 0.3, 0.4, 0.5, 0.6]);
    }

    /// The old names of the fit to a reference run the same fit, in a script and by name.
    #[test]
    fn the_old_names_of_the_linear_fit_keep_their_result() {
        let dir = std::env::temp_dir().join(format!("astrot-linear-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let n = 64 * 48;
        let target: Vec<f32> = (0..n).map(|i| 0.1 + 0.001 * (i % 97) as f32).collect();
        let reference: Vec<f32> = target.iter().map(|v| 2.0 * v + 0.05).collect();
        let file = dir.join("ref.fit");
        astrot_io::save(&file, &Image::from_planar(64, 48, 1, reference.clone()).unwrap(), &astrot_io::SaveOptions::default()).unwrap();
        let mut e = Engine::new();
        let path = file.display().to_string();
        let mut run = |f: &dyn Fn(&mut Engine)| {
            e.image = Some(Image::from_planar(64, 48, 1, target.clone()).unwrap());
            f(&mut e);
            e.image.as_ref().unwrap().data().to_vec()
        };
        let a = run(&|e| drop(e.exec_line(&format!("linear_match \"{path}\" 0 0.92")).unwrap()));
        let b = run(&|e| drop(e.exec_line(&format!("linear_fit \"{path}\" 0 0.92")).unwrap()));
        let c = run(&|e| drop(e.exec_json("linear_match", &json!({ "reference": path, "low": 0.0, "high": 0.92 })).unwrap()));
        assert!(a.iter().zip(&reference).all(|(x, y)| (x - y).abs() < 1e-5), "the line is found");
        assert_eq!(a, b);
        assert_eq!(a, c);
        assert!(e.exec_line("linear_match").is_err(), "a reference is needed");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The script form names the file to normalise: the target takes the median and the MAD of
    /// the reference and goes back to disk as a 32-bit frame.
    #[test]
    fn the_named_file_is_matched_to_the_reference_statistics() {
        let dir = std::env::temp_dir().join(format!("astrot-linear-match-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A ramp with two different spreads: the target is twice as wide and shifted.
        let n = 64 * 48;
        let reference: Vec<f32> = (0..n).map(|i| 0.01 + 0.0001 * (i % 97) as f32).collect();
        let target: Vec<f32> = (0..n).map(|i| 0.5 + 0.0002 * (i % 97) as f32).collect();
        let ref_img = Image::from_planar(64, 48, 1, reference.clone()).unwrap();
        let tgt_img = Image::from_planar(64, 48, 1, target.clone()).unwrap();
        astrot_io::save(dir.join("ref.fit"), &ref_img, &astrot_io::SaveOptions::default()).unwrap();
        astrot_io::save(dir.join("target.fit"), &tgt_img, &astrot_io::SaveOptions::default()).unwrap();

        let mut e = Engine::new();
        let out = e.exec_line(&format!("linear_match \"{}/ref.fit\" \"{}/target.fit\"", dir.display(), dir.display())).unwrap();
        let data = out.data.unwrap();
        let scale = data["scale"].as_f64().unwrap();
        // The target spreads twice as far as the reference, so the scale is one half.
        assert!((scale - 0.5).abs() < 0.02, "scale {scale}");
        let back = astrot_io::load(dir.join("target.fit")).unwrap();
        assert_eq!((back.width(), back.height()), (64, 48));
        // The two frames now carry the same median and the same spread.
        let out_plane = back.plane(0).unwrap();
        let (ref_med, ref_mad) = median_mad(&reference, n);
        let (out_med, out_mad) = median_mad(out_plane, n);
        assert!((out_med - ref_med).abs() < 1e-3, "median {out_med} against {ref_med}");
        assert!((out_mad - ref_mad).abs() < 1e-3, "MAD {out_mad} against {ref_mad}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn limit_rescale_shifts_then_scales() {
        let mut e = Engine::new();
        let mut img = Image::from_planar(3, 1, 1, vec![-0.5, 0.25, 1.0]).unwrap();
        img.meta.source_format = Some(SampleFormat::F32);
        e.image = Some(img);
        e.exec_line("limit -rescale").unwrap();
        let d = e.image.as_ref().unwrap().data().to_vec();
        let s = (1.0f64 / 1.5) as f32;
        assert_eq!(d, vec![(-0.5f32 + 0.5) * s, (0.25f32 + 0.5) * s, (1.0f32 + 0.5) * s]);
    }

    #[test]
    fn histo_bins_like_gsl() {
        let mut img = Image::from_planar(4, 1, 1, vec![0.0, 1.0, 0.5, 1.0 / 65535.0]).unwrap();
        img.meta.source_format = Some(SampleFormat::F32);
        let h = compute_histo(&img, 0);
        assert_eq!(h.iter().sum::<u64>(), 3);
        assert_eq!(h[65535], 1);
    }

    #[test]
    fn key_values_are_typed_like_cfitsio() {
        assert_eq!(typed_value("12"), CardValue::Int(12));
        assert_eq!(typed_value("1.5"), CardValue::Real(1.5));
        assert_eq!(typed_value("T"), CardValue::Logical(true));
        assert_eq!(typed_value("M 31"), CardValue::Str("M 31".into()));
        assert_eq!(typed_value("Ha"), CardValue::Str("Ha".into()));
    }

    /// `help`: the usage of every command between the two lines of the banner, the usage and
    /// the description of the one the line names, and a word that is not a command.
    #[test]
    fn help_lists_the_commands_and_describes_one() {
        let mut e = crate::Engine::new();
        let out = e.exec_line("help").expect("help runs");
        let first = out.messages.first().expect("a line").clone();
        let last = out.messages.last().expect("a line").clone();
        assert_eq!(first, "********* LIST OF AVAILABLE COMMANDS *********");
        assert_eq!(last, "********* END OF THE LIST *********");
        // Every registered command is in the list, with its usage.
        assert_eq!(out.messages.len(), e.commands().len() + 2, "{} vs {}", out.messages.len(), e.commands().len());
        assert!(out.messages.iter().any(|m| m == "load filename[.ext]"), "{:?}", out.messages);

        let out = e.exec_line("help load").expect("help runs");
        assert_eq!(out.messages.first().expect("a line"), "load filename[.ext]");
        assert!(out.messages.iter().any(|m| m.starts_with("Load ")), "{:?}", out.messages);
        assert_eq!(out.messages.last().expect("a line"), "Can be used in a script: YES");

        let out = e.exec_line("help nosuchcommand").expect("help runs");
        assert_eq!(out.messages, vec!["Error: command nosuchcommand is not available"]);
    }

    /// `capabilities`: the version, the threads and the formats this build reads and writes.
    #[test]
    fn capabilities_says_what_this_build_can_do() {
        let mut e = crate::Engine::new();
        let out = e.exec_line("capabilities").expect("capabilities runs");
        let text = out.messages.join("\n");
        assert!(text.contains(&format!("AstroT v{}", env!("CARGO_PKG_VERSION"))), "{text}");
        assert!(text.contains("Threading available ("), "{text}");
        assert!(text.contains("Can read and write FITS files"), "{text}");
        assert!(text.contains("Can read and write XISF files"), "{text}");
        assert!(text.contains("Can read and write TIFF files"), "{text}");
        assert!(text.contains("Can read and write PNG files"), "{text}");
        assert!(text.contains("Can read and write SER files"), "{text}");
        assert!(text.contains("Can read camera RAW files: cr2, cr3"), "{text}");
        assert!(!text.contains("Cannot read and write"), "{text}");
        assert!(text.contains("symbolic links"), "{text}");
    }

    /// What `capabilities` says is what happens: an image is written in each format it names and
    /// opened again.
    #[test]
    fn every_format_of_capabilities_is_written_and_read() {
        let dir = std::env::temp_dir().join(format!("astrot formats {}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let data: Vec<f32> = (0..3 * 64 * 48).map(|i| (i % 64) as f32 / 80.0 + 0.1).collect();
        let img = astrot_core::Image::from_planar(64, 48, 3, data).expect("image");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.image = Some(img.clone());
        for what in super::READ_AND_WRITTEN {
            let (ext, line) = match *what {
                "FITS" => ("fit", "save frame"),
                "XISF" => ("xisf", "savexisf frame"),
                "TIFF" => ("tif", "savetif frame"),
                "PNG" => ("png", "savepng frame"),
                "JPEG" => ("jpg", "savejpg frame"),
                "JPEG XL" => ("jxl", "savejxl frame"),
                "WebP" => ("webp", "save_webp frame.webp"),
                "BMP" => ("bmp", "savebmp frame"),
                "NetPBM" => ("ppm", "savepnm frame"),
                "SER" => ("ser", ""),
                other => panic!("{other} has no test"),
            };
            let file = dir.join(format!("frame.{ext}"));
            let back = if *what == "SER" {
                let mut said = Vec::new();
                let mut w = astrot_io::ser::SerWriter::create(&file).expect("film");
                w.append(&img, astrot_io::ser::SerDepth::U16, &mut said).expect("frame");
                w.finish(&mut said).expect("film");
                let planes = astrot_io::ser::SerReader::open(&file).expect("film").frame_planes(0).expect("frame");
                astrot_core::Image::from_planar(64, 48, 3, planes).expect("frame")
            } else {
                e.exec_line(line).unwrap_or_else(|e| panic!("{what}: {e}"));
                // the same file with its extension in capitals, as cameras and old programs write it
                std::fs::copy(&file, dir.join(format!("{ext}.{}", ext.to_ascii_uppercase()))).expect("copy");
                let mut other = crate::Engine::new();
                other.cwd = dir.clone();
                other.exec_line(&format!("load {ext}")).unwrap_or_else(|e| panic!("{what} in capitals: {e}"));
                other.image.expect("image")
            };
            assert_eq!((back.width(), back.height(), back.channels()), (64, 48, 3), "{what}");
            let (x, y) = (back.data()[64 * 24 + 32], img.data()[64 * 24 + 32]);
            assert!((x - y).abs() < 0.03, "{what}: {x}, not {y}");
        }
        std::fs::remove_dir_all(&dir).expect("clean");
    }

    /// `online` and `offline`: the session goes from one to the other, and says so.
    #[test]
    fn online_and_offline_are_the_two_states_of_the_session() {
        let mut e = crate::Engine::new();
        assert!(e.online, "the session starts online, as the reference does");
        e.online = false;
        let out = e.exec_line("online").expect("online runs");
        assert_eq!(out.messages, vec!["AstroT is in online mode."]);
        assert!(e.online);
        let out = e.exec_line("offline").expect("offline runs");
        assert_eq!(out.messages, vec!["AstroT is in offline mode."]);
        assert!(!e.online);
    }

    /// `clear` and `exit`: the first says nothing, the second asks the front end to stop and
    /// stops the script that runs it.
    #[test]
    fn clear_says_nothing_and_exit_stops_the_script() {
        let mut e = crate::Engine::new();
        let out = e.exec_line("clear").expect("clear runs");
        assert!(out.messages.is_empty());
        assert!(!e.exit_requested);
        let out = e.exec_line("exit").expect("exit runs");
        assert!(out.messages.is_empty());
        assert!(e.exit_requested);
        assert_eq!(out.data.expect("the data")["exit"], true);
        // The lines that follow `exit` are not run.
        let mut e = crate::Engine::new();
        let outs = e.run_script("pwd\nexit\nhisto 0\n").expect("the script runs");
        // `histo` needs an image, and would have failed had the script gone on after `exit`.
        assert_eq!(outs.len(), 2, "{outs:?}");
        assert_eq!(outs.last().expect("the last outcome").data.as_ref().expect("the data")["exit"], true);
        assert!(e.exit_requested);
    }
}
