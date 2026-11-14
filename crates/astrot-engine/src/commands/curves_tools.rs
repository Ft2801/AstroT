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

use astrot_color::channelops::{self, ColorSpaceMode, LumaMethod};
use astrot_color::color_math::{self, SaturationParams};
use astrot_core::{Error, Image, Result};
use serde_json::{Value, json};

use super::no_args;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

fn opt_num(args: &[String], key: &str, default: f64) -> Result<f64> {
    match words::opt(args, key) {
        Some(v) => words::num(v, key),
        None => Ok(default),
    }
}

fn get_f(p: &Value, key: &str, default: f64) -> f64 {
    p.get(key).and_then(Value::as_f64).unwrap_or(default)
}

fn get_b(p: &Value, key: &str) -> bool {
    p.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn planes(img: &mut Image) -> Vec<&mut [f32]> {
    img.planes_mut().collect()
}

// ---- magenta_correction ----------------------------------------------------------------

fn parse_magenta(args: &[String]) -> Result<Value> {
    let amount = opt_num(args, "amount", 0.5)?;
    let threshold = opt_num(args, "threshold", 0.1)?;
    if !(0.0..=1.0).contains(&amount) || !(0.0..=1.0).contains(&threshold) {
        return Err(Error::param("amount", "amount and threshold must be in [0, 1]"));
    }
    Ok(json!({ "amount": amount, "threshold": threshold, "starmask": words::flag(args, "starmask") }))
}

fn exec_magenta(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let amount = get_f(p, "amount", 0.5) as f32;
    let threshold = get_f(p, "threshold", 0.1) as f32;
    let use_mask = get_b(p, "starmask");
    let (finder, threads) = (e.starfinder, e.max_threads());
    let img = e.image_mut()?;
    // TStar MagentaCorrectionDialog has no channel test: a mono frame has no magenta cast to
    // remove, so the operation leaves it as it is and says so.
    if img.channels() < 3 {
        return Ok(Outcome::msg("Magenta correction: the frame has a single channel, so there is no cast to correct"));
    }
    if use_mask {
        // Star-mask mode: the stars of Siril's findstar, and no luminance threshold (the
        // reference consults it only without a mask).
        let (w, h) = (img.width(), img.height());
        let stars = super::stars::findstar_hq(img, None, &finder, threads);
        let mask = astrot_ops::star_mask_hq(&stars, w, h, w, h);
        color_math::magenta_correction_star_mask(&mut planes(img), amount, &mask);
        Ok(Outcome::msg(format!("Magenta correction: amount {amount} (star-mask, {} stars)", stars.len())))
    } else {
        color_math::magenta_correction(&mut planes(img), amount, threshold);
        Ok(Outcome::msg(format!("Magenta correction: amount {amount}, luma threshold {threshold}")))
    }
}

// ---- saturation ------------------------------------------------------------------------

/// The six saturation models of the suite in one tool. Each mode runs the kernel it always had,
/// unchanged: the engine `satu` (HSL with a hue range index and a background level), TStar
/// dialog (amount, background factor and a smooth hue window), the luminance-weighted scale, the
/// selective hue band, the chroma curve and the plain factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
enum SaturationMode {
    /// TStar saturation window, the one of the house dialog.
    #[default]
    Dialog,
    /// the engine `satu`: HSL, hue range 0..6, background level.
    Pipeline,
    /// Chrominance scaled by the local luminance.
    Luminance,
    /// A hue band scaled by its distance from the centre.
    Selective,
    /// Saturation or chroma moved by a hue curve.
    Chroma,
    /// One factor about the Rec. 709 luminance.
    Factor,
}

impl SaturationMode {
    fn word(self) -> &'static str {
        match self {
            Self::Dialog => "dialog",
            Self::Pipeline => "pipeline",
            Self::Luminance => "luminance",
            Self::Selective => "selective",
            Self::Chroma => "chroma",
            Self::Factor => "factor",
        }
    }

    fn parse(w: &str) -> Option<Self> {
        match w.to_ascii_lowercase().as_str() {
            "dialog" | "tstar" | "default" => Some(Self::Dialog),
            "pipeline" | "satu" | "hsl" => Some(Self::Pipeline),
            "luminance" | "lum" | "lumsat" => Some(Self::Luminance),
            "selective" | "hue" | "band" => Some(Self::Selective),
            "chroma" | "curve" => Some(Self::Chroma),
            "factor" | "global" | "scale" => Some(Self::Factor),
            _ => None,
        }
    }
}

/// `hue:multiplier,hue:multiplier,...` with the hue in `0..1`, sorted by hue. At least two
/// points are needed for a curve.
fn parse_curve_points(text: &str) -> Result<Vec<(f64, f64)>> {
    let mut parsed: Vec<(f64, f64)> = Vec::new();
    for pair in text.split(',').filter(|p| !p.is_empty()) {
        let Some((h, m)) = pair.split_once(':') else {
            return Err(Error::param("curve", format!("Could not parse point `{pair}' to the curve, aborting.")));
        };
        let (h, m) = (words::num(h, "hue")?, words::num(m, "multiplier")?);
        if !(0.0..=1.0).contains(&h) {
            return Err(Error::param("curve", format!("Hue {h} is outside [0, 1], aborting.")));
        }
        parsed.push((h, m));
    }
    if parsed.len() < 2 {
        return Err(Error::param("curve", "The curve needs at least two points, aborting."));
    }
    crate::parx::sort_stable(&mut parsed[..], |a, b| a.0.total_cmp(&b.0));
    Ok(parsed)
}

pub(crate) fn parse_saturation_unified(args: &[String]) -> Result<Value> {
    let mut mode = SaturationMode::default();
    let mut v = json!({
        "mode": mode,
        "amount": 1.0,
        "bgfactor": 1.0,
        "huecenter": 0.0,
        "huewidth": 360.0,
        "huesmooth": 30.0,
        "huerange": 6,
        "range": 30.0,
        "strength": 1.0,
        "chromamode": 0,
        "points": [],
        "curve": "",
        "curve_given": false,
    });
    let mut positional: Vec<&String> = Vec::new();
    for a in args {
        if let Some(x) = a.strip_prefix("-mode=") {
            mode = SaturationMode::parse(x).ok_or_else(|| {
                Error::param("mode", format!("unknown mode {x} (dialog, pipeline, luminance, selective, chroma, factor)"))
            })?;
            v["mode"] = json!(mode);
        } else if a.starts_with("-amount=") || a.starts_with("-factor=") {
            v["amount"] = json!(opt_num(std::slice::from_ref(a), "amount", 1.0)?);
        } else if let Some(x) = a.strip_prefix("-bgfactor=").or_else(|| a.strip_prefix("-background=")) {
            v["bgfactor"] = json!(words::num(x, "bgfactor")?);
        } else if let Some(x) = a.strip_prefix("-huecenter=").or_else(|| a.strip_prefix("-hue=")) {
            v["huecenter"] = json!(words::num(x, "huecenter")?);
        } else if let Some(x) = a.strip_prefix("-huewidth=") {
            v["huewidth"] = json!(words::num(x, "huewidth")?);
        } else if let Some(x) = a.strip_prefix("-huesmooth=") {
            v["huesmooth"] = json!(words::num(x, "huesmooth")?);
        } else if let Some(x) = a.strip_prefix("-huerange=") {
            let i = words::uint(x, "huerange")?;
            if i > 6 {
                return Err(Error::param("huerange", "Hue range must be [0, 6]"));
            }
            v["huerange"] = json!(i);
        } else if let Some(x) = a.strip_prefix("-range=") {
            v["range"] = json!(words::num(x, "range")?);
        } else if let Some(x) = a.strip_prefix("-strength=") {
            v["strength"] = json!(words::num(x, "strength")?);
        } else if let Some(x) = a.strip_prefix("-chromamode=") {
            let l = x.to_ascii_lowercase();
            v["chromamode"] = json!(if l.starts_with("chr") || l == "1" || l == "lab" { 1 } else { 0 });
        } else if let Some(x) = a.strip_prefix("-curve=").or_else(|| a.strip_prefix("-points=")) {
            v["points"] = json!(parse_curve_points(x)?);
            v["curve"] = json!(x);
            v["curve_given"] = json!(true);
        } else if a.starts_with('-') {
            return Err(Error::param("saturation", format!("Unknown parameter {a}, aborting.")));
        } else {
            positional.push(a);
        }
    }
    // `satu amount [bgfactor [hue_index]]`: the engine word form sets the pipeline mode.
    if let Some(first) = positional.first() {
        if mode == SaturationMode::Dialog {
            mode = SaturationMode::Pipeline;
            v["mode"] = json!(mode);
        }
        v["amount"] = json!(words::num(first, "amount")?);
        if let Some(b) = positional.get(1) {
            v["bgfactor"] = json!(words::num(b, "background_factor")?);
        }
        if let Some(h) = positional.get(2) {
            let i = words::uint(h, "hue_range_index")?;
            if i > 6 {
                return Err(Error::param("hue_range_index", "Hue range must be [0, 6]"));
            }
            v["huerange"] = json!(i);
        }
        if positional.len() > 3 {
            return Err(words::usage_err("saturation amount [background_factor [hue_range_index]]"));
        }
    }
    if get_f(&v, "amount", 1.0) < 0.0 || get_f(&v, "bgfactor", 1.0) < 0.0 {
        return Err(Error::param("amount", "amount and bgfactor must be positive"));
    }
    Ok(v)
}

fn exec_saturation_unified(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mode: SaturationMode = serde_json::from_value(p.get("mode").cloned().unwrap_or(Value::Null)).unwrap_or_default();
    match mode {
        SaturationMode::Dialog => exec_saturation(e, p),
        SaturationMode::Pipeline => super::misc::exec_satu(
            e,
            &json!({
                "amount": get_f(p, "amount", 1.0),
                "background_factor": get_f(p, "bgfactor", 1.0),
                "hue_range": p.get("huerange").and_then(Value::as_u64).unwrap_or(6),
            }),
        ),
        SaturationMode::Luminance => {
            super::sequence_tools::exec_lumsat(e, &json!({ "args": [format!("-amount={}", get_f(p, "amount", 1.0))] }))
        }
        SaturationMode::Selective => super::sequence_tools::exec_selectivesat(
            e,
            &json!({ "args": [
                format!("-hue={}", get_f(p, "huecenter", 0.0)),
                format!("-range={}", get_f(p, "range", 30.0)),
                format!("-amount={}", get_f(p, "amount", 1.0)),
            ] }),
        ),
        SaturationMode::Chroma => {
            // The window writes the curve as text; a script may hand the points over directly.
            let (points, given) = match p.get("curve").and_then(Value::as_str).filter(|c| !c.trim().is_empty()) {
                Some(text) => (json!(parse_curve_points(text)?), true),
                None => (
                    p.get("points").cloned().unwrap_or(Value::Array(Vec::new())),
                    p.get("curve_given").and_then(Value::as_bool).unwrap_or(false),
                ),
            };
            super::gui_tools::exec_satchroma(
                e,
                &json!({
                    "strength": get_f(p, "strength", 1.0),
                    "mode": p.get("chromamode").and_then(Value::as_i64).unwrap_or(0),
                    "points": points,
                    "curve_given": given,
                }),
            )
        }
        SaturationMode::Factor => {
            super::sequence_tools::exec_saturation_img(e, &json!({ "args": [format!("-factor={}", get_f(p, "amount", 1.0))] }))
        }
    }
    .map(|out| {
        let mut out = out;
        out.messages.push(format!("Saturation model: {}", mode.word()));
        out
    })
}

fn exec_saturation(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let sp = SaturationParams {
        amount: get_f(p, "amount", 1.0) as f32,
        bg_factor: get_f(p, "bgfactor", 1.0) as f32,
        hue_center: get_f(p, "huecenter", 0.0) as f32,
        hue_width: get_f(p, "huewidth", 360.0) as f32,
        hue_smooth: get_f(p, "huesmooth", 30.0) as f32,
    };
    let img = e.image_mut()?;
    // TStar SaturationDialog works on the channels the frame has: a mono frame has no colour
    // to saturate, so the operation leaves it as it is and says so.
    if img.channels() < 3 {
        return Ok(Outcome::msg("Saturation: the frame has a single channel, so there is no colour to saturate"));
    }
    color_math::saturation(&mut planes(img), &sp);
    Ok(Outcome::msg(format!("Saturation: amount {}, background factor {}", sp.amount, sp.bg_factor)))
}

// ---- temperature_tint ------------------------------------------------------------------

fn parse_temptint(args: &[String]) -> Result<Value> {
    if let Some(k) = words::opt(args, "kelvin") {
        let kelvin = words::num(k, "kelvin")?;
        let tint = opt_num(args, "tint", 0.0)?;
        return Ok(json!({ "kelvin": kelvin, "tint": tint }));
    }
    let t = words::int(words::opt(args, "temperature").unwrap_or("0"), "temperature")?;
    let ti = words::int(words::opt(args, "tint").unwrap_or("0"), "tint")?;
    if !(-100..=100).contains(&t) || !(-100..=100).contains(&ti) {
        return Err(Error::param("temperature", "temperature and tint must be in [-100, 100]"));
    }
    Ok(json!({ "temperature": t, "tint": ti, "protect": !words::flag(args, "noprotect") }))
}

fn exec_temptint(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let (r, g, b, protect) = if let Some(k) = p.get("kelvin").and_then(Value::as_f64) {
        let (r, g, b) = color_math::temperature_tint_gains_kelvin(k, get_f(p, "tint", 0.0));
        (r, g, b, true)
    } else {
        let t = p.get("temperature").and_then(Value::as_i64).unwrap_or(0) as i32;
        let ti = p.get("tint").and_then(Value::as_i64).unwrap_or(0) as i32;
        let (r, g, b) = color_math::temperature_tint_gains(t, ti);
        (r, g, b, p.get("protect").and_then(Value::as_bool).unwrap_or(true))
    };
    let img = e.image_mut()?;
    if img.channels() < 3 {
        return Ok(Outcome::msg("Temperature/Tint: the frame has a single channel, so its white balance has nothing to shift"));
    }
    color_math::white_balance(&mut planes(img), r, g, b, protect);
    Ok(Outcome::msg(format!("Temperature/Tint gains R {r} G {g} B {b}{}", if protect { " (shadows/highlights protected)" } else { "" })))
}

// ---- curves ----------------------------------------------------------------------------

fn parse_curves(args: &[String]) -> Result<Value> {
    let text = words::opt(args, "points")
        .ok_or_else(|| words::usage_err("curves -points=x1,y1,x2,y2[,...] [-channels=rgb|l|c] [-interp=spline|akima]"))?;
    let nums: Vec<f64> =
        text.split([',', ';', ':', ' ']).filter(|s| !s.is_empty()).map(|s| words::num(s, "points")).collect::<Result<_>>()?;
    if nums.len() < 4 || nums.len() % 2 != 0 {
        return Err(Error::param("points", "need at least 2 control points given as x,y pairs"));
    }
    let channels = words::opt(args, "channels").unwrap_or("rgb").to_ascii_lowercase();
    if channels.is_empty() || !channels.chars().all(|c| matches!(c, 'r' | 'g' | 'b' | 'l' | 'c')) {
        return Err(Error::param("channels", "letters among r, g, b, l (L*) and c (chroma)"));
    }
    // The interpolation of the knots: the natural cubic spline of the dialog, or the local
    // Akima slopes of the later curve editor.
    let interp = match words::opt(args, "interp").unwrap_or("spline").to_ascii_lowercase().as_str() {
        "spline" | "natural" => "spline",
        "akima" => "akima",
        other => return Err(Error::param("interp", format!("unknown interpolation {other}: spline or akima"))),
    };
    Ok(json!({ "points": nums, "channels": channels, "interp": interp }))
}

fn exec_curves(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let nums: Vec<f64> =
        p.get("points").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
    // The points of TStar's Curves window are doubles (`SplinePoint`), as typed or dragged.
    let pts: Vec<(f64, f64)> = nums.chunks_exact(2).map(|c| (c[0], c[1])).collect();
    if pts.len() < 2 {
        return Err(Error::param("points", "need at least 2 control points"));
    }
    let ch = p.get("channels").and_then(Value::as_str).unwrap_or("rgb");
    let mask = [ch.contains('r'), ch.contains('g'), ch.contains('b')];
    let spline =
        if p.get("interp").and_then(Value::as_str) == Some("akima") { color_math::akima_fit(&pts) } else { color_math::spline_fit(&pts) };
    let img = e.image_mut()?;
    // The channel letters go first, then the lightness curve, then the chroma curve: the two
    // colour axes read the frame the channel curves left behind.
    color_math::apply_spline(&mut planes(img), &spline, mask);
    let mut applied = String::new();
    // A frame with a single channel has no lightness or chroma axis: the curve of the channel is
    // applied, the axes that need colour are named as skipped instead of stopping the command.
    let mut skipped: Vec<&str> = Vec::new();
    if ch.contains('l') {
        if channelops::curve_lightness(&mut planes(img), &spline, 1.0) {
            applied.push_str(" L*");
        } else {
            skipped.push("L*");
        }
    }
    if ch.contains('c') {
        if channelops::curve_chroma(&mut planes(img), &spline, 1.0) {
            applied.push_str(" chroma");
        } else {
            skipped.push("chroma");
        }
    }
    let note =
        if skipped.is_empty() { String::new() } else { format!(" ({} skipped: the frame has a single channel)", skipped.join(" and ")) };
    Ok(Outcome::msg(format!(
        "Curves Transformation: {} control points{}{applied}{note}",
        pts.len(),
        if p.get("interp").and_then(Value::as_str) == Some("akima") { ", akima" } else { "" }
    )))
}

// ---- extract_luminance -----------------------------------------------------------------

fn triple(args: &[String], key: &str) -> Result<Option<Vec<f64>>> {
    let Some(t) = words::opt(args, key) else { return Ok(None) };
    let v: Vec<f64> = t.split(',').map(|s| words::num(s.trim(), key)).collect::<Result<_>>()?;
    if v.len() != 3 {
        return Err(Error::param(key, "three comma-separated values (R,G,B)"));
    }
    Ok(Some(v))
}

fn parse_extract_luminance(args: &[String]) -> Result<Value> {
    let m = words::opt(args, "method").unwrap_or("rec709");
    let method = match m.parse::<i64>() {
        Ok(i) => LumaMethod::from_index(i),
        Err(_) => LumaMethod::parse(m),
    }
    .ok_or_else(|| Error::param("method", "rec709|rec601|rec2020|average|max|median|snr|custom"))?;
    let weights = triple(args, "weights")?.unwrap_or_else(|| vec![0.3333, 0.3333, 0.3333]);
    let noise = triple(args, "noise")?;
    Ok(json!({ "method": method as i64, "weights": weights, "noise": noise }))
}

fn exec_extract_luminance(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let method = p.get("method").and_then(Value::as_i64).and_then(LumaMethod::from_index).unwrap_or(LumaMethod::Rec709);
    let weights: Vec<f32> = p
        .get("weights")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_f64).map(|v| v as f32).collect())
        .unwrap_or_default();
    // The dialog passes custom noise sigmas only for SNR with auto-estimation off.
    let noise: Vec<f32> = match (method, p.get("noise").and_then(Value::as_array)) {
        (LumaMethod::Snr, Some(a)) => a.iter().filter_map(Value::as_f64).map(|v| v as f32).collect(),
        _ => Vec::new(),
    };
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let lum = {
        let pl: Vec<&[f32]> = img.planes().collect();
        channelops::compute_luminance(&pl, w, h, method, &weights, &noise)
    };
    let out = img.with_data(w, h, 1, lum)?;
    *img = out;
    Ok(Outcome::msg(format!("Extract Luminance ({method:?})")))
}

// ---- recombine_luminance ---------------------------------------------------------------

fn parse_recombine(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [file] = pos.as_slice() else {
        return Err(words::usage_err(
            "recombine_luminance luminance_file [-colorspace=hsl|hsv|lab] [-blend=1] [-sat=0] [-chroma_nr=0] [-resample]",
        ));
    };
    let cs =
        ColorSpaceMode::parse(words::opt(args, "colorspace").unwrap_or("hsl")).ok_or_else(|| Error::param("colorspace", "hsl|hsv|lab"))?;
    let blend = opt_num(args, "blend", 1.0)?;
    if !(0.0..=1.0).contains(&blend) {
        return Err(Error::param("blend", "must be in [0, 1]"));
    }
    let sat = opt_num(args, "sat", 0.0)?;
    if !(-1.0..=3.0).contains(&sat) {
        return Err(Error::param("sat", "runs from -1 (greyscale) to 3"));
    }
    let chroma_nr = opt_num(args, "chroma_nr", 0.0)?;
    if !(0.0..=50.0).contains(&chroma_nr) {
        return Err(Error::param("chroma_nr", "runs from 0 to 50 pixels"));
    }
    Ok(json!({
        "file": file,
        "colorspace": cs as i64,
        "blend": blend,
        "sat": sat,
        "chroma_nr": chroma_nr,
        "resample": words::flag(args, "resample"),
    }))
}

fn exec_recombine(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let f = p.get("file").and_then(Value::as_str).ok_or_else(|| Error::param("file", "missing"))?;
    let mut path = e.resolve(f);
    if !path.is_file() {
        path = e.resolve(&format!("{f}.{}", e.fits_ext));
    }
    let l = astrot_io::load(&path)?;
    let cs = match p.get("colorspace").and_then(Value::as_i64) {
        Some(1) => ColorSpaceMode::Hsv,
        Some(2) => ColorSpaceMode::CieLab,
        _ => ColorSpaceMode::Hsl,
    };
    let blend = get_f(p, "blend", 1.0) as f32;
    let img = e.image_mut()?;
    if img.channels() < 3 {
        return Err(Error::param(
            "recombine_luminance",
            "a luminance can only be recombined into a colour frame: this one has a single channel",
        ));
    }
    if l.channels() != 1 {
        return Err(Error::unsupported("recombine_luminance", "the luminance source must be a mono image"));
    }
    let (iw, ih) = (img.width(), img.height());
    let resample = get_b(p, "resample");
    let mut lum = l.plane(0).map(<[f32]>::to_vec).unwrap_or_default();
    let mut resampled = false;
    if l.width() != iw || l.height() != ih {
        if !resample {
            return Err(Error::param("file", "the luminance image must have the size of the target (add -resample to stretch it)"));
        }
        // The source is stretched onto the target with the bilinear kernel of the pipeline.
        lum = astrot_cv::ocv::resize_linear_f32(&lum, l.width(), l.height(), iw, ih);
        resampled = true;
    }
    let sat = get_f(p, "sat", 0.0) as f32;
    let chroma_nr = get_f(p, "chroma_nr", 0.0) as f32;
    channelops::recombine_luminance(&mut planes(img), &lum, cs, blend);
    if sat != 0.0 || chroma_nr > 0.0 {
        let mut pl = planes(img);
        if chroma_nr > 0.0 {
            // Only the chrominance is blurred, before the saturation is touched again.
            astrot_color::chroma_curve::chrominance_nr(&mut pl, iw, ih, chroma_nr);
        }
        if sat != 0.0 {
            astrot_color::chroma_curve::boost_saturation(&mut pl, sat);
        }
    }
    Ok(Outcome::msg(format!(
        "Luminance recombination completed ({cs:?}, blend {blend}{}{})",
        if sat != 0.0 { format!(", saturation {sat:+.2}") } else { String::new() },
        if resampled { format!(", source resampled from {}x{}", l.width(), l.height()) } else { String::new() }
    )))
}

// ---- remove_pedestal -------------------------------------------------------------------

fn exec_pedestal(e: &mut Engine, _: &Value) -> Result<Outcome> {
    channelops::remove_pedestal(&mut planes(e.image_mut()?));
    Ok(Outcome::msg("Removed pedestal (per-channel minimum)"))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, aliases, usage, summary, parse, exec| CommandSpec {
        name,
        aliases,
        usage,
        summary,
        origins: &[Application],
        needs_image: true,
        records_history: true,
        parse,
        exec,
        params: &[],
    };
    vec![
        s(
            "magenta_correction",
            &[],
            "magenta_correction [-amount=0.5] [-threshold=0.1] [-starmask]",
            "AstroT Magenta Correction: blue pulled toward green in magenta pixels above a luma threshold",
            parse_magenta,
            exec_magenta,
        ),
        s(
            "saturation",
            &["satu", "saturation_img", "lumsat", "selectivesat", "satchroma"],
            "saturation [-mode=dialog|pipeline|luminance|selective|chroma|factor] [-amount=1] [-bgfactor=1]              [-huecenter=] [-huewidth=] [-huesmooth=] [-huerange=0..6] [-range=] [-strength=] [-curve=h:m,...]",
            "Saturation: six models of the suite behind one selector, one kernel each",
            parse_saturation_unified,
            exec_saturation_unified,
        ),
        s(
            "temperature_tint",
            &[],
            "temperature_tint [-temperature=0] [-tint=0] [-noprotect] | -kelvin=K [-tint=0]",
            "AstroT Temperature / Tint white balance (dialog sliders, or the scripting API kelvin form)",
            parse_temptint,
            exec_temptint,
        ),
        s(
            "curves",
            &[],
            "curves -points=x1,y1,x2,y2[,...] [-channels=rgb|l|c] [-interp=spline|akima]",
            "AstroT Curves Transformation: natural cubic spline through the control points",
            parse_curves,
            exec_curves,
        ),
        s(
            "extract_luminance",
            &["extractlum", "extract_lum"],
            "extract_luminance [-method=rec709|rec601|rec2020|average|max|median|snr|custom] [-weights=r,g,b] [-noise=r,g,b]",
            "AstroT Extract Luminance: replaces the image by its luminance",
            parse_extract_luminance,
            exec_extract_luminance,
        ),
        s(
            "recombine_luminance",
            &[],
            "recombine_luminance luminance_file [-colorspace=hsl|hsv|lab] [-blend=1] [-sat=0] [-chroma_nr=0] [-resample]",
            "Recombine Luminance: replaces lightness, value or L* by a luminance image, with an optional saturation boost, chrominance noise reduction and a resampled source",
            parse_recombine,
            exec_recombine,
        ),
        s(
            "remove_pedestal",
            &[],
            "remove_pedestal",
            "AstroT Remove Pedestal (Auto): subtracts each channel's minimum",
            no_args,
            exec_pedestal,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A colour frame of a fixed size with a smooth gradient in every channel.
    fn colour_frame(w: usize, h: usize) -> astrot_core::Image {
        let mut data = vec![0.0f32; 3 * w * h];
        for i in 0..w * h {
            data[i] = 0.2 + 0.5 * (i % 7) as f32 / 7.0;
            data[w * h + i] = 0.3 + 0.4 * (i % 5) as f32 / 5.0;
            data[2 * w * h + i] = 0.1 + 0.6 * (i % 3) as f32 / 3.0;
        }
        astrot_core::Image::from_planar(w, h, 3, data).expect("the frame")
    }

    /// TStar runs these tools on whatever the frame has: on a mono frame the colour operations
    /// have nothing to act on, so they leave the pixels alone and say so instead of refusing.
    #[test]
    fn the_colour_tools_accept_a_mono_frame_without_touching_it() {
        let mono = || astrot_core::Image::from_planar(4, 4, 1, (0..16).map(|i| i as f32 / 16.0).collect()).expect("mono");
        let mut e = Engine::new();
        e.image = Some(mono());
        let before = e.image.as_ref().map(|i| i.data().to_vec()).unwrap_or_default();
        // The dialog model of `saturation` (mode Dialog, the default) and the magenta correction.
        let out = e.exec_line("magenta_correction 0.5").expect("a mono frame is accepted");
        assert!(out.messages.iter().any(|m| m.contains("no cast to correct")), "{:?}", out.messages);
        let now = e.image.as_ref().map(|i| i.data().to_vec()).unwrap_or_default();
        assert_eq!(now, before, "the magenta correction must leave a mono frame as it was");
        // `saturation` without a model runs the dialog model, which has no colour to act on.
        let out = e.exec_json("saturation", &json!({})).expect("a mono frame is accepted");
        assert!(out.messages.iter().any(|m| m.contains("no colour to saturate")), "{:?}", out.messages);
        let now = e.image.as_ref().map(|i| i.data().to_vec()).unwrap_or_default();
        assert_eq!(now, before, "saturation must leave a mono frame as it was");
        // The factor model of the same command (`satu`) has no hue to stretch either.
        let out = e.exec_json("saturation", &json!({"mode": "factor", "amount": 1.5})).expect("a mono frame is accepted");
        assert!(out.messages.iter().any(|m| m.contains("no colour to saturate")), "{:?}", out.messages);
        let now = e.image.as_ref().map(|i| i.data().to_vec()).unwrap_or_default();
        assert_eq!(now, before, "the factor model must leave a mono frame as it was");
        // The lightness and chroma axes of `curves` are named as skipped, the channel curve runs.
        let out = e.exec_json("curves", &json!({"points": [0.0, 0.0, 1.0, 1.0], "channels": "lc"})).expect("a mono frame is accepted");
        assert!(out.messages.iter().any(|m| m.contains("skipped: the frame has a single channel")), "{:?}", out.messages);
    }

    /// The two curve families the editor gained: the Akima interpolation and the L*/chroma
    /// channels of the colour axes. The letter set is validated, and each axis moves only itself.
    #[test]
    fn the_curves_reach_the_lightness_and_chroma_axes() {
        let mut e = Engine::new();
        e.image = Some(colour_frame(12, 8));
        let before = e.image.as_ref().expect("the frame").data().to_vec();
        // The channels letter set and the interpolation are validated.
        let err = e.exec_line("curves -points=0,0,1,1 -channels=x").expect_err("unknown channel");
        assert!(err.to_string().contains("letters among"), "{err}");
        let err = e.exec_line("curves -points=0,0,1,1 -interp=cubic").expect_err("unknown interpolation");
        assert!(err.to_string().contains("spline or akima"), "{err}");
        // The identity stays the identity with either interpolation.
        let out = e.exec_line("curves -points=0,0,1,1 -channels=rgbc -interp=akima").expect("the identity runs");
        assert!(out.messages[0].contains("akima"), "{:?}", out.messages);
        let same = e.image.as_ref().expect("the frame").data();
        assert!(same.iter().zip(&before).all(|(a, b)| (a - b).abs() < 3e-3), "the identity leaves the frame");
        // A curve that lifts the shadows raises the L* and leaves the hue where it was.
        let (r0, g0, b0) = {
            let img = e.image.as_ref().expect("the frame");
            let pl = img.planes().collect::<Vec<_>>();
            (pl[0][5], pl[1][5], pl[2][5])
        };
        let out = e.exec_line("curves -points=0,0.2,1,1 -channels=l").expect("the L* curve runs");
        assert!(out.messages[0].contains("L*"), "{:?}", out.messages);
        let pl = {
            let img = e.image.as_ref().expect("the frame");
            let planes = img.planes().collect::<Vec<_>>();
            (planes[0][5], planes[1][5], planes[2][5])
        };
        let (l0, _, _) = astrot_color::wavescale::rgb_to_lab(r0, g0, b0);
        let (l1, _, _) = astrot_color::wavescale::rgb_to_lab(pl.0, pl.1, pl.2);
        assert!(l1 > l0 + 0.5, "the lightness rises: {l0} -> {l1}");
        // The chroma curve closes the colour onto the grey axis.
        e.image = Some(colour_frame(12, 8));
        let out = e.exec_line("curves -points=0,0,1,0 -channels=c").expect("the chroma curve runs");
        assert!(out.messages[0].contains("chroma"), "{:?}", out.messages);
        let img = e.image.as_ref().expect("the frame");
        let planes = img.planes().collect::<Vec<_>>();
        for i in [0usize, 5, 40] {
            let (_, a, b) = astrot_color::wavescale::rgb_to_lab(planes[0][i], planes[1][i], planes[2][i]);
            assert!((a * a + b * b).sqrt() < 1.0, "the pixel keeps no chroma: {a}, {b}");
        }
    }

    /// The luminance source can come at another size (stretched with the bilinear kernel), and
    /// the recombination can boost the saturation and smooth the chrominance afterwards.
    #[test]
    fn recombine_luminance_stretches_its_source_and_carries_the_colour_extras() {
        let dir = std::env::temp_dir().join(format!("astrot_recombine_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the directory");
        let half = astrot_core::Image::filled(6, 4, 1, 0.5).expect("the small source");
        astrot_io::save(dir.join("l.fit"), &half, &astrot_io::SaveOptions::default()).expect("the source is saved");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(colour_frame(12, 8));
        let err = e.exec_line("recombine_luminance l.fit").expect_err("the sizes differ");
        assert!(err.to_string().contains("-resample"), "{err}");
        let out = e.exec_line("recombine_luminance l.fit -resample -sat=0.5 -chroma_nr=1.0").expect("the extras run");
        let joined = out.messages.join("\n");
        assert!(joined.contains("source resampled from 6x4"), "{joined}");
        assert!(joined.contains("saturation +0.50"), "{joined}");
        // The output is a valid colour frame of the target size, and the flat source left it flat.
        let img = e.image.as_ref().expect("the image");
        assert_eq!((img.width(), img.height(), img.channels()), (12, 8, 3));
        assert!(img.data().iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
        // An out of range saturation or chrominance radius is refused by the parser.
        assert!(parse_recombine(&["l.fit".to_string(), "-sat=-2".to_string()]).is_err());
        assert!(parse_recombine(&["l.fit".to_string(), "-chroma_nr=100".to_string()]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
