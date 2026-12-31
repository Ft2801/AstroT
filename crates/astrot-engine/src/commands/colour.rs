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

use astrot_core::{Error, Image, Result};
use astrot_io::SaveOptions;
use astrot_ops::{ScnrChannel, ScnrParams, ScnrType};
use serde_json::{Value, json};

use super::no_args;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// Parses one spelling of the SCNR family into the one parameter set of the tool. Every spelling
/// (rmgreen, removegreen, scnr_extra, scnr) validates here, so the kernel below is the only
/// implementation of the six target channels, the five neutrals and the lightness preservation.
fn scnr_params(args: &[String]) -> Result<ScnrParams> {
    let mut p = ScnrParams { preserve: true, ..Default::default() };
    let mut positional: Vec<&String> = Vec::new();
    for a in args {
        if a == "-nopreserve" {
            p.preserve = false;
        } else if a == "-preserve" || a == "+preserve" {
            p.preserve = true;
        } else if let Some(v) = a.strip_prefix("-channel=") {
            p.channel = ScnrChannel::parse(v).ok_or_else(|| Error::param("channel", format!("unknown channel {v} (G, R, B, M, C, Y)")))?;
        } else if let Some(v) = a.strip_prefix("-method=") {
            p.method = ScnrType::parse(v).ok_or_else(|| {
                Error::param("method", format!("unknown method {v} (average, maximum, minimum, maximum-mask, additive-mask)"))
            })?;
        } else if let Some(v) = a.strip_prefix("-amount=").or_else(|| a.strip_prefix("-strength=")) {
            p.amount = words::num(v, "amount")?;
        } else if a.starts_with('-') {
            return Err(Error::param("scnr", format!("Unknown parameter {a}, aborting.")));
        } else {
            positional.push(a);
        }
    }
    // The positional form of the engine: `rmgreen [type] [amount]`, the type an index 0..4.
    if let Some(t) = positional.first() {
        let idx = words::uint(t, "type")?;
        p.method = ScnrType::from_index(idx).ok_or_else(|| Error::param("type", "must be 0, 1, 2, 3 or 4"))?;
    }
    if let Some(a) = positional.get(1) {
        p.amount = words::num(a, "amount")?;
    }
    if positional.len() > 2 {
        return Err(words::usage_err(SCNR_USAGE));
    }
    // The engine's `rmgreen type amount`: the amount weighs the two mask types only; the neutral
    // types always take the whole correction.
    if !positional.is_empty() && !matches!(p.method, ScnrType::MaximumMask | ScnrType::AdditiveMask) {
        p.amount = 1.0;
    }
    if !p.amount.is_finite() || !(0.0..=1.0).contains(&p.amount) {
        return Err(Error::param("amount", "must be in [0, 1]"));
    }
    Ok(p)
}

fn scnr_json(p: &astrot_ops::ScnrParams) -> Value {
    json!({
        "channel": p.channel,
        "method": p.method,
        "amount": p.amount,
        "preserve": p.preserve,
    })
}

/// The single usage line of the family: the flags of the unified tool first, then the word form
/// of the engine that the older scripts use.
const SCNR_USAGE: &str = "scnr [-channel=G|R|B|M|C|Y] [-method=average|maximum|minimum|maximum-mask|additive-mask] [-amount=1] [-preserve|-nopreserve] | scnr [type] [amount]";

/// `scnr [-channel=G|R|B|M|C|Y] [-method=average|maximum|minimum|maximum-mask|additive-mask]
/// [-amount=1] [-preserve|-nopreserve]`, with the engine word form `[type] [amount]` accepted
/// as well: it is the same parse for every spelling of the family.
fn parse_scnr(args: &[String]) -> Result<Value> {
    Ok(scnr_json(&scnr_params(args)?))
}

fn exec_scnr(e: &mut Engine, v: &Value) -> Result<Outcome> {
    // A string reaches the command through the same parse as its command line, so the dialog
    // words, the single letters and the JSON spelling all name the same channel and method.
    let channel = match v.get("channel") {
        None | Some(Value::Null) => ScnrChannel::default(),
        Some(Value::String(s)) => {
            ScnrChannel::parse(s).ok_or_else(|| Error::param("channel", format!("unknown channel {s} (G, R, B, M, C, Y)")))?
        }
        Some(other) => serde_json::from_value(other.clone()).map_err(|x| Error::param("channel", x.to_string()))?,
    };
    let method = match v.get("method") {
        None | Some(Value::Null) => ScnrType::default(),
        Some(Value::String(s)) => match ScnrType::parse(s) {
            Some(m) => m,
            None => serde_json::from_value(v.get("method").cloned().unwrap_or_default())
                .map_err(|x: serde_json::Error| Error::param("method", x.to_string()))?,
        },
        Some(other) => serde_json::from_value(other.clone()).map_err(|x| Error::param("method", x.to_string()))?,
    };
    let p = astrot_ops::ScnrParams {
        channel,
        method,
        amount: v.get("amount").and_then(Value::as_f64).unwrap_or(1.0),
        preserve: v.get("preserve").and_then(Value::as_bool).unwrap_or(false),
    };
    let img = e.image_mut()?;
    let ushort = super::plan_ushort(img);
    astrot_ops::scnr_channel(img, &p, ushort)?;
    Ok(Outcome::msg(format!(
        "SCNR {} channel, {} neutral, amount {}, lightness {}",
        p.channel.word(),
        p.method.word(),
        p.amount,
        if p.preserve { "preserved" } else { "free" }
    )))
}

/// the engine `MainWindow::_swap_rb_on_doc` (menu Edit, Swap R/B): the image with the first and the
/// last plane exchanged. Anything that is not a three-channel image is refused, and the message
/// is the one of the original.
fn exec_swap_rb(e: &mut Engine, _: &Value) -> Result<Outcome> {
    let name = e.image_path.as_deref().and_then(astrot_core::paths::image_stem).unwrap_or_else(|| "image".to_string());
    let img = e.image_mut()?;
    if img.channels() != 3 {
        // NumPy prints a mono image with two dimensions.
        let shape = if img.channels() == 1 {
            format!("({}, {})", img.height(), img.width())
        } else {
            format!("({}, {}, {})", img.height(), img.width(), img.channels())
        };
        return Err(Error::param("image", format!("Swap R/B: '{name}' is not RGB (shape={shape}).")));
    }
    let np = img.pixel_count();
    let (r, rest) = img.data_mut().split_at_mut(np);
    r.swap_with_slice(&mut rest[np..2 * np]);
    Ok(Outcome::msg("Swap R/B: red and blue channels exchanged"))
}

/// the engine `MainWindow::_mono_to_rgb_on_doc` (menu Edit, Mono to RGB): the single plane of the
/// image repeated in the three channels. An image that is already RGB, or that has more than
/// one channel, is refused, and the message is the one of the original.
fn exec_mono_to_rgb(e: &mut Engine, _: &Value) -> Result<Outcome> {
    let name = e.image_path.as_deref().and_then(astrot_core::paths::image_stem).unwrap_or_else(|| "image".to_string());
    let img = e.image_mut()?;
    let shape = format!("({}, {}, {})", img.height(), img.width(), img.channels());
    if img.channels() == 3 {
        return Err(Error::param("image", format!("Mono to RGB: '{name}' is already RGB (shape={shape}).")));
    }
    if img.channels() != 1 {
        return Err(Error::param("image", format!("Mono to RGB: '{name}' not convertible (shape={shape}).")));
    }
    let (width, height) = (img.width(), img.height());
    let Some(plane) = img.planes().next().map(<[f32]>::to_vec) else {
        return Err(Error::param("image", format!("Mono to RGB: '{name}' not convertible (shape={shape}).")));
    };
    let mut data = Vec::with_capacity(plane.len() * 3);
    for _ in 0..3 {
        data.extend_from_slice(&plane);
    }
    *img = img.with_data(width, height, 3, data)?;
    Ok(Outcome::msg("Mono to RGB: the channel repeated in the three planes"))
}

/// `neg [-mode=subtractive|sign|maximum]`: the four spellings of the family (neg, invert,
/// negative, negate, invert_img) on the one kernel of the polarity.
fn parse_neg(args: &[String]) -> Result<Value> {
    let mut mode = astrot_ops::NegativeMode::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-mode=") {
            mode = astrot_ops::NegativeMode::parse(v)
                .ok_or_else(|| Error::param("mode", format!("unknown mode {v} (subtractive, sign, maximum)")))?;
        } else if a.starts_with('-') {
            return Err(Error::param("neg", format!("Unknown parameter {a}, aborting.")));
        } else {
            return Err(words::usage_err("neg [-mode=subtractive|sign|maximum]"));
        }
    }
    Ok(json!({ "mode": mode }))
}

fn exec_neg(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mode = p
        .get("mode")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|x| Error::param("mode", x.to_string()))?
        .unwrap_or_default();
    let max = astrot_ops::negative(e.image_mut()?, mode);
    Ok(match max {
        Some(m) => Outcome::msg(format!("negate: {} (max={m:.4})", mode.word())),
        None => Outcome::msg(format!("negate: {}", mode.word())),
    })
}

/// the engine `g_ascii_strtoull(word, &end, 10)` stored in an `int`: optional sign, decimal
/// digits, anything after them ignored (`-3000` wraps around to -3000, `300.7` is 300).
fn strtoull_as_int(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (neg, rest) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let v = digits.parse::<u64>().unwrap_or(u64::MAX);
    let v = if neg { v.wrapping_neg() } else { v };
    Some(i64::from(v as u32 as i32))
}

fn parse_offset(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [v] = pos.as_slice() else { return Err(words::usage_err("offset value")) };
    let adu = strtoull_as_int(v).ok_or_else(|| Error::param("value", "Wrong parameters."))?;
    Ok(json!({ "adu": adu }))
}

/// the engine `off()`: the level is in ADU; float images add `level / 65535.f` (level clamped to
/// [-1, 1]) and clamp the result to [0, 1]; 16-bit images add the level to each WORD
/// (`roundf_to_WORD`, which the WORD quantisation after the command reproduces).
fn exec_offset(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let adu = p.get("adu").and_then(Value::as_f64).ok_or_else(|| Error::param("adu", "missing"))?;
    if adu == 0.0 {
        return Ok(Outcome::msg("Offset: 0"));
    }
    let level = ((adu as f32) / 65535.0f32).clamp(-1.0, 1.0);
    e.image_mut()?.map_inplace(|v| (v + level).clamp(0.0, 1.0));
    Ok(Outcome::msg(format!("Offset: {adu:.0}")))
}

fn parse_fmul(args: &[String]) -> Result<Value> {
    // `fmul scalar` (the engine) and `fmul -factor=f` (the absorbed scale_img) are one parse.
    let pos = words::positionals(args);
    let f = if let Some(v) = words::opt(args, "factor") {
        words::num(v, "factor")?
    } else {
        let [v] = pos.as_slice() else { return Err(words::usage_err("fmul scalar | fmul -factor=f")) };
        words::num(v, "scalar")?
    };
    if f <= 0.0 {
        return Err(Error::param("scalar", "Multiplying by a coefficient less than or equal to 0 is not possible."));
    }
    Ok(json!({ "factor": f }))
}

fn exec_fmul(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let f = p.get("factor").and_then(Value::as_f64).ok_or_else(|| Error::param("factor", "missing"))?;
    astrot_ops::fmul(e.image_mut()?, f as f32)?;
    Ok(Outcome::default())
}

/// `split [file1 file2 file3] [-prefix=name] [-out=]`: the three names of the engine, the prefix of
/// the absorbed `channelsplit` / `extractchannels`, or the stem of the loaded file.
fn parse_three_files(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let prefix = words::opt(args, "prefix").map(String::from);
    let out = words::opt(args, "out").map(String::from);
    // the colour space the channels are taken in
    let space = ["hsl", "hsv", "lab"].into_iter().find(|s| args.iter().any(|a| a.eq_ignore_ascii_case(&format!("-{s}")))).unwrap_or("rgb");
    match pos.as_slice() {
        [] => Ok(json!({ "files": [], "prefix": prefix, "out": out, "space": space })),
        [r, g, b] => Ok(json!({ "files": [r, g, b], "prefix": prefix, "out": out, "space": space })),
        _ => Err(words::usage_err("split [file1 file2 file3] [-hsl|-hsv|-lab] [-prefix=name]")),
    }
}

/// `rgbcomp`: the three positional files of the reference, or one to eight `-layer=` entries,
/// each with its own `-tint=r,g,b`, `-weight=`, `-dx=` and `-dy=`. A layer option applies to the
/// layer before it because the window writes them in that order.
fn parse_rgbcomp(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    // without `-nosum` the exposures of the frames are added in the header of the result
    let sum = !words::flag(args, "nosum");
    // `rgbcomp -lum=image rgb_image` / `rgbcomp -lum=image red green blue` (the engine LRGB form,
    // the luminance only as the first word).
    if let Some(lum) = args.first().and_then(|a| a.strip_prefix("-lum=")) {
        if !(pos.len() == 1 || pos.len() >= 3) {
            return Err(words::usage_err(
                "rgbcomp -lum=image { rgb_image | red green blue } [-hsl|-hsv|-lab] [-out=result_filename] [-nosum]",
            ));
        }
        let out = words::opt(args, "out").filter(|o| !o.is_empty()).map(String::from);
        let space = ["hsl", "hsv", "lab"].into_iter().rfind(|s| words::flag(args, s)).unwrap_or("hsl");
        return Ok(json!({ "lum": lum, "colours": pos, "space": space, "out": out, "sum": sum, "layers": [] }));
    }
    let mut layers: Vec<Value> = Vec::new();
    for a in args {
        let low = a.to_ascii_lowercase();
        if low.starts_with("-layer=") {
            if layers.len() >= 8 {
                return Err(Error::param("layer", "the layered composition takes one to eight layers"));
            }
            layers.push(json!({ "file": &a[7..], "weight": 1.0, "dx": 0, "dy": 0 }));
            continue;
        }
        let Some(last) = layers.last_mut() else { continue };
        if let Some(v) = words::opt(std::slice::from_ref(a), "tint") {
            let parts: Vec<&str> = v.split([',', ';', '/']).collect();
            let [r, g, b] = parts.as_slice() else {
                return Err(Error::param("tint", format!("`{v}` is not a r,g,b colour")));
            };
            let (r, g, b) = (words::num(r, "tint")?, words::num(g, "tint")?, words::num(b, "tint")?);
            if [r, g, b].iter().any(|c| !(0.0..=1.0).contains(c)) {
                return Err(Error::param("tint", "the components of a tint run from 0 to 1"));
            }
            last["tint"] = json!([r, g, b]);
        } else if let Some(v) = words::opt(std::slice::from_ref(a), "weight") {
            last["weight"] = json!(words::num(v, "weight")?);
        } else if let Some(v) = words::opt(std::slice::from_ref(a), "dx") {
            last["dx"] = json!(words::int(v, "dx")?);
        } else if let Some(v) = words::opt(std::slice::from_ref(a), "dy") {
            last["dy"] = json!(words::int(v, "dy")?);
        }
    }
    let out = words::opt(args, "out").map(String::from);
    if layers.is_empty() {
        // `rgbcomp red green blue` (the engine) and `rgbcomp -r= -g= -b=` (the absorbed
        // combinechannels) are the same composition with the three mono files.
        let flags = ["r", "g", "b"].map(|k| words::opt(args, k).map(String::from));
        if flags.iter().all(Option::is_some) {
            let [Some(r), Some(g), Some(b)] = flags else {
                return Err(Error::param("arguments", "give all three of -r= -g= -b="));
            };
            return Ok(json!({ "files": [&r, &g, &b], "red": r, "green": g, "blue": b, "out": out, "sum": sum, "layers": [] }));
        }
        let [r, g, b] = pos.as_slice() else {
            return Err(words::usage_err("rgbcomp red green blue | rgbcomp -r= -g= -b= [-out=file] | rgbcomp -layer=file ..."));
        };
        return Ok(json!({ "files": [r, g, b], "red": r, "green": g, "blue": b, "out": out, "sum": sum, "layers": [] }));
    }
    if !pos.is_empty() {
        return Err(Error::param("arguments", "the layered form takes only -layer= entries, not file names"));
    }
    Ok(json!({ "layers": layers, "out": out }))
}

fn exec_split(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mut files: Vec<String> = p
        .get("files")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let img = e.image()?;
    let channels = img.channels();
    // The names of the channels of the frame, so that a frame with more than three of them gets
    // one file per channel instead of stopping at blue.
    const CHANNEL_WORDS: [&str; 8] = ["R", "G", "B", "C", "M", "Y", "K", "L"];
    if files.is_empty() {
        // The prefix form of the absorbed spellings: `prefix_R.fit`, `prefix_G.fit`, `prefix_B.fit`,
        // with the stem of the loaded file when no prefix is given.
        let prefix = p
            .get("prefix")
            .and_then(Value::as_str)
            .map(String::from)
            .or_else(|| img.meta.get_str("FILENAME").map(|f| f.trim_end().trim_end_matches(".fit").to_string()))
            .unwrap_or_else(|| "ch".to_string());
        files = crate::parx::collect_range(channels, |c| format!("{prefix}_{}", CHANNEL_WORDS[c % CHANNEL_WORDS.len()]));
    }
    if files.len() < channels {
        return Err(Error::param("split", format!("the image has {channels} channels: give {channels} file names, or none and a prefix")));
    }
    let mut out = Outcome::default();
    let space = p.get("space").and_then(Value::as_str).unwrap_or("rgb");
    let converted = if space == "rgb" { None } else { Some(colour_space(img, space)?) };
    let words16 = super::plan_ushort(img);
    let img = converted.as_ref().unwrap_or(img);
    for (c, f) in files.iter().take(channels).enumerate() {
        let ch = astrot_ops::extract_channel(img, c)?;
        let path = if std::path::Path::new(f).extension().is_some() { e.resolve(f) } else { e.resolve(&format!("{f}.{}", e.fits_ext)) };
        // the channels of a colour space keep the depth of the image, whatever the one set
        let sample = match space {
            "rgb" => e.save_format,
            _ if words16 => astrot_core::SampleFormat::U16,
            _ => astrot_core::SampleFormat::F32,
        };
        astrot_io::save_as_shown(&path, &ch, &SaveOptions { sample, ..Default::default() })?;
        out.messages.push(format!("Saving image: {}", path.display()));
    }
    Ok(out)
}

/// `extract_channels_float` / `extract_channels_ushort`: the HSL, HSV or CIE L*a*b* planes of a
/// colour image, L* scaled to 0..1 in float.
fn colour_space(img: &astrot_core::Image, space: &str) -> Result<astrot_core::Image> {
    if img.channels() != 3 {
        return Err(Error::param("split", "the colour spaces need an image of three channels"));
    }
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    let words16 = super::plan_ushort(img);
    if space == "lab" {
        let fail = |err: String| Error::param("split", err);
        if words16 {
            let mut words: Vec<u16> = crate::parx::map_collect(img.data(), |&v| astrot_stats::robust::word_of(v));
            astrot_color::icc::srgb_to_lab_words(&mut words).map_err(fail)?;
            return img.with_data(w, h, 3, crate::parx::map_collect(&words, |v| f32::from(*v) / 65535.0));
        }
        let mut data = img.data().to_vec();
        astrot_color::icc::srgb_to_lab(&mut data).map_err(fail)?;
        crate::parx::each_mut(&mut data[..n], |v| *v *= 0.01);
        return img.with_data(w, h, 3, data);
    }
    let src = img.data();
    let unit = |v: f32| if words16 { f64::from(astrot_stats::robust::word_of(v)) / 65535.0 } else { f64::from(v) };
    let triples: Vec<[f64; 3]> = crate::parx::collect_range(n, |i| {
        let (r, g, b) = (unit(src[i]), unit(src[n + i]), unit(src[2 * n + i]));
        let (a, b, c) = if space == "hsl" { super::misc::rgb_to_hsl(r, g, b) } else { rgb_to_hsv(r, g, b) };
        [a, b, c]
    });
    let word = |v: f64| f32::from((v.round().clamp(0.0, 65535.0)) as u16) / 65535.0;
    let mut data = vec![0.0f32; 3 * n];
    for (c, plane) in data.chunks_exact_mut(n).enumerate() {
        crate::parx::each_mut_enum(plane, |i, v| {
            let x = triples[i][c];
            *v = match (words16, c) {
                (false, _) => x as f32,
                (true, 0) => word(x * 360.0),
                (true, _) => word(x * 65535.0),
            };
        });
    }
    img.with_data(w, h, 3, data)
}

/// `rgb_to_hsv` of the engine, in double.
fn rgb_to_hsv(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let (cmax, cmin) = (r.max(g).max(b), r.min(g).min(b));
    let delta = cmax - cmin;
    if delta == 0.0 {
        return (0.0, 0.0, cmax);
    }
    let mut h = if cmax == r {
        ((g - b) / delta) / 6.0
    } else if cmax == g {
        (((b - r) / delta) + 2.0) / 6.0
    } else {
        (((r - g) / delta) + 4.0) / 6.0
    };
    if h < 0.0 {
        h += 1.0;
    }
    (h, delta / cmax, cmax)
}

/// One layer of the layered form of `rgbcomp`: file, colour, weight and pixel shift.
#[derive(Debug, Clone)]
pub struct RgbLayer {
    /// The file of the layer, or the name of the view it comes from.
    pub file: String,
    /// Colour of the layer, one weight per channel. Absent: the colour of the position (red,
    /// green, blue for the first three layers, white for the ones after).
    pub tint: Option<[f64; 3]>,
    pub weight: f64,
    pub dx: i64,
    pub dy: i64,
}

impl RgbLayer {
    /// Read one layer written by the window; a tint is three finite numbers, and a shift is a
    /// whole number of pixels.
    fn from_value(v: &Value) -> Result<Self> {
        let file = v.get("file").and_then(Value::as_str).unwrap_or_default().to_string();
        if file.is_empty() {
            return Err(Error::param("rgbcomp", "a layer has no file"));
        }
        let tint = match v.get("tint").and_then(Value::as_array) {
            Some(a) if a.len() == 3 => {
                let mut t = [0.0f64; 3];
                for (d, s) in t.iter_mut().zip(a) {
                    *d = s.as_f64().ok_or_else(|| Error::param("rgbcomp", "a tint needs three numbers"))?;
                }
                Some(t)
            }
            Some(_) => return Err(Error::param("rgbcomp", "a tint needs three numbers")),
            None => None,
        };
        let weight = v.get("weight").and_then(Value::as_f64).unwrap_or(1.0);
        let shift = |key: &str| -> Result<i64> {
            match v.get(key) {
                None | Some(Value::Null) => Ok(0),
                Some(s) => s
                    .as_i64()
                    .or_else(|| s.as_f64().map(|f| f.round() as i64))
                    .ok_or_else(|| Error::param("rgbcomp", format!("`{key}` is not a whole number of pixels"))),
            }
        };
        Ok(Self { file, tint, weight, dx: shift("dx")?, dy: shift("dy")? })
    }
}

impl RgbLayer {
    /// Colour of a layer that gave none: the channel of its position, white past the third.
    fn colour(&self, index: usize) -> [f64; 3] {
        self.tint.unwrap_or(match index {
            0 => [1.0, 0.0, 0.0],
            1 => [0.0, 1.0, 0.0],
            2 => [0.0, 0.0, 1.0],
            _ => [1.0, 1.0, 1.0],
        })
    }
}

/// The file of a frame of the composition, with or without the FITS extension.
fn load_frame(e: &Engine, name: &str) -> Result<Image> {
    let mut path = e.resolve(name);
    if !path.is_file() {
        path = e.resolve(&format!("{name}.{}", e.fits_ext));
    }
    astrot_io::load(&path)
}

/// The layered form of `rgbcomp`: one to eight mono frames, each one tinted, weighted and shifted
/// by whole pixels before the three channels are summed. A positive shift moves the frame right
/// and down; the pixels a shift leaves uncovered stay at zero, so the composition keeps the size
/// of the first layer.
pub fn compose_rgb_layers(layers: &[RgbLayer], imgs: &[Image]) -> Result<Image> {
    if layers.is_empty() || layers.len() > 8 || layers.len() != imgs.len() {
        return Err(Error::param("rgbcomp", "the layered composition takes one to eight layers"));
    }
    if let Some((l, _)) = layers.iter().zip(imgs).find(|(_, i)| i.channels() != 1) {
        return Err(Error::param("rgbcomp", format!("the layer {} is not a mono image", l.file)));
    }
    let (w, h) = (imgs[0].width(), imgs[0].height());
    if imgs.iter().any(|i| i.width() != w || i.height() != h) {
        return Err(Error::param("rgbcomp", "the layers of the composition must have the same size"));
    }
    let mut out = vec![0.0f32; w * h * 3];
    for (index, (l, img)) in layers.iter().zip(imgs.iter()).enumerate() {
        let colour = l.colour(index);
        if !l.weight.is_finite() {
            return Err(Error::param("rgbcomp", "the weight of a layer must be a number"));
        }
        let plane = img.plane(0).ok_or_else(|| Error::param("rgbcomp", "a layer has no plane"))?;
        let (dx, dy) = (l.dx, l.dy);
        if dx.unsigned_abs() as usize >= w || dy.unsigned_abs() as usize >= h {
            return Err(Error::param("rgbcomp", format!("the shift {dx},{dy} of the layer {} leaves the frame", l.file)));
        }
        let npix = w * h;
        let weight = l.weight;
        for (c, &col_c) in colour.iter().enumerate() {
            crate::parx::chunks_mut_enum(&mut out[c * npix..(c + 1) * npix], w, |y, out_row| {
                let sy = y as i64 - dy;
                if sy < 0 || sy >= h as i64 {
                    return;
                }
                let src_row = &plane[sy as usize * w..(sy as usize + 1) * w];
                for (x, slot) in out_row.iter_mut().enumerate() {
                    let sx = x as i64 - dx;
                    if sx < 0 || sx >= w as i64 {
                        continue;
                    }
                    let v = src_row[sx as usize] as f64 * weight;
                    *slot += (v * col_c) as f32;
                }
            });
        }
    }
    let mut img = astrot_core::Image::from_planar(w, h, 3, out)?;
    if let Some(src) = imgs.first() {
        img.meta = src.meta.clone();
    }
    Ok(img)
}

/// `hsv_to_rgb`, in double.
fn hsv_to_rgb(h: f64, s: f64, v: f64) -> (f64, f64, f64) {
    let h6 = (h - h.floor()) * 6.0;
    let f = h6 - h6.floor();
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match h6 as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

/// The LRGB composition: each pixel of the colour frames (three mono ones, or one of three
/// channels) goes to the colour space asked for (`hsl`, `hsv` or `lab`) and comes back with the
/// lightness of the luminance frame (HSL and HSV in double, stored as float). `sum`: the header
/// of the result adds the exposures of the frames.
pub fn compose_lrgb(lum: &Image, colours: &[Image], space: &str, sum: bool) -> Result<Image> {
    let refuse = || Error::param("rgbcomp", "Image must all have the same dimensions and be monochrome");
    let (w, h) = (lum.width(), lum.height());
    let same = |i: &Image| i.width() == w && i.height() == h;
    let planes: Vec<&[f32]> = match colours {
        [rgb] if rgb.channels() == 3 => rgb.planes().collect(),
        mono if mono.iter().all(|i| i.channels() == 1) => mono.iter().filter_map(|i| i.plane(0)).collect(),
        _ => return Err(refuse()),
    };
    if planes.len() != 3 || lum.channels() != 1 || !colours.iter().all(same) {
        return Err(refuse());
    }
    let n = w * h;
    let l = lum.plane(0).unwrap_or_default();
    let px: Vec<[f32; 3]> = crate::parx::collect_range(n, |i| {
        let (r, g, b) = (planes[0][i], planes[1][i], planes[2][i]);
        if space == "lab" {
            let (_, a, bb) = astrot_color::wavescale::rgb_to_lab(r, g, b);
            let (r, g, b) = astrot_color::wavescale::lab_to_rgb(l[i] * 100.0, a, bb);
            return [r, g, b];
        }
        let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
        let (r, g, b) = if space == "hsv" {
            let (hh, s, _) = rgb_to_hsv(r, g, b);
            hsv_to_rgb(hh, s, f64::from(l[i]))
        } else {
            let (hh, s, _) = super::misc::rgb_to_hsl(r, g, b);
            super::misc::hsl_to_rgb(hh, s, f64::from(l[i]))
        };
        [r as f32, g as f32, b as f32]
    });
    let mut out = vec![0.0f32; 3 * n];
    let (red, rest) = out.split_at_mut(n);
    let (green, blue) = rest.split_at_mut(n);
    crate::parx::each_mut_enum3(red, green, blue, |i, r, g, b| [*r, *g, *b] = px[i]);
    let mut img = Image::from_planar(w, h, 3, out)?;
    img.meta = lum.meta.clone();
    let frames: Vec<&Image> = std::iter::once(lum).chain(colours).collect();
    super::pixelmath::merge_headers(&mut img, &frames, sum);
    img.meta.push_history("LRGB composition");
    Ok(img)
}

fn exec_lrgbcomp(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let lum = load_frame(e, p.get("lum").and_then(Value::as_str).unwrap_or_default())?;
    let names: Vec<&str> =
        p.get("colours").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let first = load_frame(e, names.first().copied().unwrap_or_default())?;
    let mut colours = vec![first];
    if colours[0].channels() != 3 {
        for frame in crate::parx::tasks(&names[1..names.len().min(3)], |name| load_frame(e, name)) {
            colours.push(frame?);
        }
    }
    let space = p.get("space").and_then(Value::as_str).unwrap_or("hsl");
    let img = compose_lrgb(&lum, &colours, space, p.get("sum").and_then(Value::as_bool).unwrap_or(true))?;
    let out_name = p.get("out").and_then(Value::as_str).unwrap_or("composed_lrgb");
    let path = if std::path::Path::new(out_name).extension().is_some() {
        e.resolve(out_name)
    } else {
        e.resolve(&format!("{out_name}.{}", e.fits_ext))
    };
    astrot_io::save_as_shown(&path, &img, &SaveOptions { sample: e.save_format, ..Default::default() })?;
    Ok(Outcome {
        messages: vec!["Successful RGB composition with metadata accumulate option enable.".into()],
        data: Some(json!({ "file": path.display().to_string() })),
    })
}

fn exec_rgbcomp(e: &mut Engine, p: &Value) -> Result<Outcome> {
    if p.get("lum").is_some_and(|v| !v.is_null()) {
        return exec_lrgbcomp(e, p);
    }
    // The layered form: up to eight tinted layers with their own shift. The three positional
    // files keep the plain merge of the reference.
    let layers: Vec<RgbLayer> = match p.get("layers").and_then(Value::as_array) {
        Some(a) => a.iter().map(RgbLayer::from_value).collect::<Result<Vec<_>>>()?,
        None => Vec::new(),
    };
    if !layers.is_empty() {
        let imgs = crate::parx::tasks(&layers, |l| load_frame(e, &l.file)).into_iter().collect::<Result<Vec<_>>>()?;
        let composed = compose_rgb_layers(&layers, &imgs)?;
        let out_name = p.get("out").and_then(Value::as_str).unwrap_or("composed_rgb");
        let path = if std::path::Path::new(out_name).extension().is_some() {
            e.resolve(out_name)
        } else {
            e.resolve(&format!("{out_name}.{}", e.fits_ext))
        };
        astrot_io::save_as_shown(&path, &composed, &SaveOptions { sample: e.save_format, ..Default::default() })?;
        return Ok(Outcome {
            messages: vec![format!("RGB composition of {} layer(s), saving image: {}", layers.len(), path.display())],
            data: Some(json!({ "layers": layers.len(), "file": path.display().to_string() })),
        });
    }
    // The parameters name the three files; the command line keeps the positional files (`files`,
    // built by the parser). A name left empty falls back to the positional list.
    let mut rows: Vec<String> = Vec::with_capacity(3);
    let mut rows_complete = true;
    for k in ["red", "green", "blue"] {
        match p.get(k).and_then(Value::as_str).map(str::trim) {
            Some(v) if !v.is_empty() => rows.push(v.to_string()),
            _ => {
                rows_complete = false;
                break;
            }
        }
    }
    let files: Vec<String> = if rows_complete {
        rows
    } else {
        p.get("files")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
            .unwrap_or_default()
    };
    if files.len() != 3 {
        return Err(Error::param("rgbcomp", "the composition needs three mono frames: red, green and blue"));
    }
    let imgs = crate::parx::tasks(&files, |f| load_frame(e, f)).into_iter().collect::<Result<Vec<_>>>()?;
    let refs: Vec<&Image> = imgs.iter().collect();
    let mut merged = astrot_ops::merge_channels(&refs)?;
    super::pixelmath::merge_headers(&mut merged, &refs, p.get("sum").and_then(Value::as_bool).unwrap_or(true));
    let out_name = p.get("out").and_then(Value::as_str).unwrap_or("composed_rgb");
    let path = if std::path::Path::new(out_name).extension().is_some() {
        e.resolve(out_name)
    } else {
        e.resolve(&format!("{out_name}.{}", e.fits_ext))
    };
    astrot_io::save_as_shown(&path, &merged, &SaveOptions { sample: e.save_format, ..Default::default() })?;
    Ok(Outcome { messages: vec![format!("Saving image: {}", path.display())], data: Some(json!({ "file": path.display().to_string() })) })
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
        s(
            "scnr",
            &["rmgreen", "remove_green", "removegreen", "scnr_extra", "scnr_method"],
            SCNR_USAGE,
            "Subtractive chromatic noise reduction: one target channel, five neutral references, L* preserved",
            &[Engine, Application, Toolkit],
            parse_scnr,
            exec_scnr,
        ),
        s("swap_rb", &[], "swap_rb", "Swap the red and the blue channel", &[Toolkit], no_args, exec_swap_rb),
        s("mono_to_rgb", &[], "mono_to_rgb", "Repeat the single channel in the three channels", &[Toolkit], no_args, exec_mono_to_rgb),
        s(
            "neg",
            &["invert", "negative", "negate", "invert_img"],
            "neg [-mode=subtractive|sign|maximum]",
            "Polarity of the image: negative (1-x), algebraic sign (-x) or frame maximum (max-x)",
            &[Engine, Application, Toolkit],
            parse_neg,
            exec_neg,
        ),
        s("offset", &[], "offset value", "Add a constant (ADU)", &[Engine], parse_offset, exec_offset),
        s(
            "fmul",
            &["scale_img"],
            "fmul scalar | fmul -factor=f",
            "Multiply every pixel by a constant",
            &[Engine, Toolkit],
            parse_fmul,
            exec_fmul,
        ),
        CommandSpec {
            records_history: false,
            ..s(
                "split",
                &["channelsplit", "extractchannels", "channel_split"],
                "split [file1 file2 ...] [-hsl|-hsv|-lab] [-prefix=name]",
                "Save every channel of the frame as a mono file",
                &[Engine, Application, Toolkit],
                parse_three_files,
                exec_split,
            )
        },
        CommandSpec {
            needs_image: false,
            records_history: false,
            ..s(
                "rgbcomp",
                &["combinechannels", "rgbcompose"],
                "rgbcomp red green blue [-out=file] [-nosum] | rgbcomp -r= -g= -b= [-out=file] [-nosum] | rgbcomp -lum=image { rgb_image | red green blue } [-hsl|-hsv|-lab] [-out=file] [-nosum] | rgbcomp -layer=file [-tint=r,g,b] [-weight=w] [-dx=] [-dy=] ... [-out=file]",
                "Compose RGB from three mono files, or from one to eight tinted, weighted and shifted layers",
                &[Engine, Application, Toolkit],
                parse_rgbcomp,
                exec_rgbcomp,
            )
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod rgbcomp_tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_rgbcomp_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    fn mono(path: &Path, value: f32) {
        let mut img = astrot_core::Image::new(6, 5, 1).expect("image");
        for s in img.data_mut() {
            *s = value;
        }
        astrot_io::save(path, &img, &SaveOptions::default()).expect("the mono frame");
    }

    /// The layered form tints, weights and shifts each frame before the three channels are summed,
    /// and keeps the size of the first layer.
    #[test]
    fn the_layers_of_the_composition_are_tinted_weighted_and_shifted() {
        let dir = temp_dir("layers");
        let red = dir.join("r.fit");
        let blue = dir.join("b.fit");
        mono(&red, 0.6);
        mono(&blue, 0.4);
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let out_file = dir.join("rgb.fit");
        let p = json!({
            "layers": [
                { "file": red.display().to_string(), "tint": [1.0, 0.0, 0.0], "weight": 1.0, "dx": 0, "dy": 0 },
                { "file": blue.display().to_string(), "tint": [0.0, 0.0, 1.0], "weight": 0.5, "dx": 1, "dy": 0 },
            ],
            "out": out_file.display().to_string()
        });
        let out = e.exec_json("rgbcomp", &p).expect("the composition");
        assert_eq!(out.data.as_ref().and_then(|d| d.get("layers")).and_then(Value::as_u64), Some(2));
        let img = astrot_io::load(&out_file).expect("the result");
        assert_eq!(img.channels(), 3);
        let (w, h) = (img.width(), img.height());
        assert_eq!((w, h), (6, 5), "the size of the first layer");
        let at = |x: usize, y: usize, c: usize| img.plane(c).expect("the plane")[y * w + x];
        assert!((at(3, 2, 0) - 0.6).abs() < 1e-4, "the red of the first layer");
        assert!(at(3, 2, 1).abs() < 1e-6, "no green asked for");
        assert!((at(3, 2, 2) - 0.2).abs() < 1e-4, "the blue of the second layer, weighted");
        assert!(at(0, 2, 2).abs() < 1e-6, "the shift leaves the first column empty");
    }

    /// A layer without its own colour takes the one of its position: red, green, blue, then white.
    #[test]
    fn a_layer_without_a_tint_takes_the_colour_of_its_position() {
        let dir = temp_dir("positions");
        let mut engine = Engine::new();
        engine.cwd = dir.clone();
        let mut layers = Vec::new();
        for i in 0..4 {
            let path = dir.join(format!("f{i}.fit"));
            mono(&path, 0.25);
            layers.push(json!({ "file": path.display().to_string() }));
        }
        let out_file = dir.join("four.fit");
        let p = json!({ "layers": layers, "out": out_file.display().to_string() });
        engine.exec_json("rgbcomp", &p).expect("the composition");
        let img = astrot_io::load(&out_file).expect("the result");
        let (w, _) = (img.width(), img.height());
        let at = |c: usize| img.plane(c).expect("the plane")[w + 1];
        assert!((at(0) - 0.5).abs() < 1e-4, "red from the first layer, white from the fourth");
        assert!((at(1) - 0.5).abs() < 1e-4, "green from the second layer, white from the fourth");
        assert!((at(2) - 0.5).abs() < 1e-4, "blue from the third layer, white from the fourth");
    }

    /// The plain form composes the three file rows of the window.
    #[test]
    fn the_three_file_rows_compose_the_plain_form() {
        let dir = temp_dir("plain");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let (r, g, b) = (dir.join("r.fit"), dir.join("g.fit"), dir.join("b.fit"));
        mono(&r, 0.1);
        mono(&g, 0.2);
        mono(&b, 0.3);
        let out_file = dir.join("plain.fit");
        let p = json!({
            "red": r.display().to_string(),
            "green": g.display().to_string(),
            "blue": b.display().to_string(),
            "out": out_file.display().to_string(),
        });
        e.exec_json("rgbcomp", &p).expect("the composition");
        let img = astrot_io::load(&out_file).expect("the result");
        let w = img.width();
        for (c, want) in [0.1f32, 0.2, 0.3].into_iter().enumerate() {
            let v = img.plane(c).expect("the plane")[w + 1];
            assert!((v - want).abs() < 1e-4, "channel {c}: {v} instead of {want}");
        }
        // One row missing: the command says which frames the composition needs.
        let p = json!({ "red": r.display().to_string(), "green": g.display().to_string(), "out": out_file.display().to_string() });
        let err = e.exec_json("rgbcomp", &p).expect_err("three frames");
        assert!(err.to_string().contains("three mono frames"), "{err}");
    }

    /// Only the layered form of the command line takes `-layer=`, `-tint=`, `-weight=` and shifts.
    #[test]
    fn the_layer_words_keep_their_order_and_refuse_a_ninth_layer() {
        let w = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        let p = parse_rgbcomp(&w(&["-layer=a.fit", "-tint=1,0,0", "-layer=b.fit", "-weight=0.5", "-dx=2", "-out=out.fit"]))
            .expect("the layered form");
        let layers = p["layers"].as_array().expect("the layers");
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0]["tint"], json!([1.0, 0.0, 0.0]));
        assert_eq!(layers[1]["weight"], json!(0.5));
        assert_eq!(layers[1]["dx"], json!(2));
        assert_eq!(p["out"], json!("out.fit"));
        let nine: Vec<String> = (0..9).flat_map(|i| [format!("-layer=f{i}.fit")]).collect();
        let err = parse_rgbcomp(&nine).expect_err("one to eight layers");
        assert!(err.to_string().contains("one to eight layers"), "{err}");
    }
}
