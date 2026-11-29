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
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};
use astrot_stats::imstats::{Depth, STATS_BASIC};
use astrot_stretch::asinh::AsinhParams;
use astrot_stretch::ght::{ColourModel, GhtParams, StretchType};
use astrot_stretch::mtf::MtfParams;
use astrot_stretch::statistical::StatStretchParams;
use astrot_stretch::{ChannelMask, ClipMode, stf};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::statistics::image_statistics;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Serialize, Deserialize)]
struct MtfCmd {
    #[serde(flatten)]
    p: MtfParams,
    #[serde(default)]
    channels: ChannelMask,
}

pub(super) fn parse_mtf(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    if pos.len() < 3 || pos.len() > 4 {
        return Err(words::usage_err("mtf low mid high [channels]"));
    }
    let p = MtfParams::new(words::num(pos[0], "low")? as f32, words::num(pos[1], "mid")? as f32, words::num(pos[2], "high")? as f32)?;
    let channels = match pos.get(3) {
        Some(c) => ChannelMask::parse(c).ok_or_else(|| Error::param("channels", "use a combination of R, G, B"))?,
        None => ChannelMask::default(),
    };
    ser(&MtfCmd { p, channels })
}

fn exec_mtf(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let c: MtfCmd = de(p)?;
    astrot_stretch::mtf::apply(e.image_mut()?, &c.p, c.channels)?;
    Ok(Outcome::msg(format!("Applying MTF with values {}, {}, {}", c.p.shadows, c.p.midtones, c.p.highlights)))
}

fn exec_invmtf(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let c: MtfCmd = de(p)?;
    astrot_stretch::mtf::apply_inverse(e.image_mut()?, &c.p, c.channels)?;
    Ok(Outcome::msg(format!("Applying inverse MTF with values {}, {}, {}", c.p.shadows, c.p.midtones, c.p.highlights)))
}

#[derive(Debug, Serialize, Deserialize)]
struct AutoCmd {
    linked: bool,
    shadows_clip: f32,
    target_bg: f32,
}

fn parse_autostretch(args: &[String]) -> Result<Value> {
    let linked = words::flag(args, "linked");
    let pos = words::positionals(args);
    if pos.len() > 2 || args.iter().any(|a| a.starts_with('-') && a.parse::<f64>().is_err() && !a.eq_ignore_ascii_case("-linked")) {
        return Err(words::usage_err("autostretch [-linked] [shadowsclip [targetbg]]"));
    }
    let shadows_clip =
        pos.first().map(|s| words::num(s, "shadowsclip")).transpose()?.unwrap_or(f64::from(stf::DEFAULT_SHADOWS_CLIP)) as f32;
    let target_bg = pos.get(1).map(|s| words::num(s, "targetbg")).transpose()?.unwrap_or(f64::from(stf::DEFAULT_TARGET_BG)) as f32;
    if !(target_bg > 0.0 && target_bg < 1.0) {
        return Err(Error::param("targetbg", "must be in (0, 1)"));
    }
    ser(&AutoCmd { linked, shadows_clip, target_bg })
}

fn exec_autostretch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let c: AutoCmd = de(p)?;
    let img = e.image_mut()?;
    let ushort = super::plan_ushort(img);
    let params = stf::plan_params_typed(img, c.shadows_clip, c.target_bg, c.linked, ushort);
    astrot_stretch::mtf::apply_per_channel(img, &params)?;
    let mut out = Outcome::default();
    for (i, q) in params.iter().enumerate() {
        out.messages.push(format!("Channel {i}: shadows {:.6}, midtones {:.6}, highlights {:.6}", q.shadows, q.midtones, q.highlights));
    }
    out.data = Some(ser(&params)?);
    Ok(out)
}

/// Canonical parameters of `bake_display_stretch`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct DisplayStretchCmd {
    target: f64,
    sigma: f64,
    linked: bool,
    no_black_clip: bool,
    levels: u32,
}

fn parse_display_stretch(args: &[String]) -> Result<Value> {
    let usage = "bake_display_stretch [-target=] [-sigma=] [-linked] [-noblackclip] [-bits=12|24]";
    let target = match words::opt(args, "target") {
        Some(v) => words::num(v, "target")?,
        None => 0.25,
    };
    if !(target > 0.0 && target < 1.0) {
        return Err(Error::param("target", "must be in (0, 1)"));
    }
    let sigma = match words::opt(args, "sigma") {
        Some(v) => words::num(v, "sigma")?,
        None => astrot_ops::display_stretch::DEFAULT_SIGMA,
    };
    if !(sigma > 0.0 && sigma < 100.0) {
        return Err(Error::param("sigma", "must be in (0, 100)"));
    }
    let levels = match words::opt(args, "bits") {
        Some("12") => astrot_ops::display_stretch::LEVELS_12,
        Some("24") => astrot_ops::display_stretch::LEVELS_24,
        Some(v) => return Err(Error::param("bits", format!("{v} is not 12 or 24"))),
        None => astrot_ops::display_stretch::LEVELS_24,
    };
    let known = ["-linked", "-noblackclip"];
    for a in args {
        if a.starts_with('-')
            && !known.contains(&a.as_str())
            && words::opt(args, "target") != Some(a.as_str())
            && !a.starts_with("-target=")
            && !a.starts_with("-sigma=")
            && !a.starts_with("-bits=")
        {
            return Err(words::usage_err(usage));
        }
    }
    ser(&DisplayStretchCmd { target, sigma, linked: words::flag(args, "linked"), no_black_clip: words::flag(args, "noblackclip"), levels })
}

fn exec_display_stretch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let c: DisplayStretchCmd = de(p)?;
    // The window and the scripts hand the fields over directly: the bounds of the line hold here too.
    if !(c.target > 0.0 && c.target < 1.0) {
        return Err(Error::param("target", "must be in (0, 1)"));
    }
    if !(c.sigma > 0.0 && c.sigma < 100.0) {
        return Err(Error::param("sigma", "must be in (0, 100)"));
    }
    if c.levels != astrot_ops::display_stretch::LEVELS_12 && c.levels != astrot_ops::display_stretch::LEVELS_24 {
        return Err(Error::param("levels", format!("{} is not 4095 (12-bit) or 16777215 (24-bit)", c.levels)));
    }
    let img = e.image_mut()?;
    let (w, h, channels) = (img.width(), img.height(), img.channels());
    let opts =
        astrot_ops::DisplayStretch { target: c.target, sigma: c.sigma, linked: c.linked, no_black_clip: c.no_black_clip, levels: c.levels };
    // `apply_current_display_stretch` divides the view data by its maximum when that maximum is
    // above 5, and the bake keeps the result in [0, 1]: the same pre-normalisation is applied
    // here, so a still-linear float image above that bound goes through the same table.
    let max = img.data().iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if max > 5.0 && max.is_finite() {
        let scale = 1.0 / max;
        crate::parx::each_mut(&mut img.data_mut()[..], |v| {
            *v *= scale;
        });
    }
    let r = astrot_ops::display_stretch(img.data(), w, h, channels, false, opts);
    if r.values.len() != img.data().len() {
        return Err(Error::param("bake_display_stretch", "the stretched image does not match the input size"));
    }
    img.data_mut().copy_from_slice(&r.values);
    Ok(Outcome {
        messages: vec![format!(
            "Display stretch baked (target {}, sigma {}, {}-bit, {}{})",
            c.target,
            c.sigma,
            if c.levels == astrot_ops::display_stretch::LEVELS_12 { 12 } else { 24 },
            if c.linked { "linked" } else { "per channel" },
            if c.no_black_clip { ", no black clip" } else { "" }
        )],
        data: Some(ser(&c)?),
    })
}

/// Canonical parameters of `burn_display`: the state of the view that is burnt.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct BurnDisplayCmd {
    mode: String,
    target: f64,
    linked: bool,
    inverted: bool,
    false_color: bool,
    channel: String,
    /// `-table`: the AutoStretch through the 16-bit table, as the view with the 24-bit
    /// AutoStretch preference off (the default reads every sample in floating point).
    #[serde(default)]
    table: bool,
}

const BURN_USAGE: &str = "burn_display [-mode=linear|autostretch|histogram|arcsinh|sqrt|log] [-target=] [-linked] [-inverted] [-falsecolor] [-channel=rgb|r|g|b] [-table]";

fn burn_mode(name: &str) -> Option<astrot_stretch::display::DisplayMode> {
    use astrot_stretch::display::DisplayMode as M;
    Some(match name {
        "linear" => M::Linear,
        "autostretch" => M::AutoStretch,
        "histogram" => M::Histogram,
        "arcsinh" | "asinh" => M::ArcSinh,
        "sqrt" => M::Sqrt,
        "log" => M::Log,
        _ => return None,
    })
}

fn parse_burn_display(args: &[String]) -> Result<Value> {
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(BURN_USAGE));
    }
    let mode = words::opt(args, "mode").unwrap_or("autostretch").to_ascii_lowercase();
    if burn_mode(&mode).is_none() {
        return Err(Error::param("mode", format!("{mode} is not a display mode")));
    }
    let target = match words::opt(args, "target") {
        Some(v) => words::num(v, "target")?,
        None => 0.25,
    };
    if !(target > 0.0 && target < 1.0) {
        return Err(Error::param("target", "must be in (0, 1)"));
    }
    let channel = words::opt(args, "channel").unwrap_or("rgb").to_ascii_lowercase();
    if !matches!(channel.as_str(), "rgb" | "r" | "g" | "b") {
        return Err(Error::param("channel", format!("{channel} is not rgb, r, g or b")));
    }
    for a in args {
        let known = ["-linked", "-inverted", "-falsecolor", "-table"].contains(&a.as_str())
            || a.starts_with("-mode=")
            || a.starts_with("-target=")
            || a.starts_with("-channel=");
        if !known {
            return Err(words::usage_err(BURN_USAGE));
        }
    }
    ser(&BurnDisplayCmd {
        mode,
        target,
        linked: words::flag(args, "linked"),
        inverted: words::flag(args, "inverted"),
        false_color: words::flag(args, "falsecolor"),
        channel,
        table: words::flag(args, "table"),
    })
}

/// TStar `MainWindow::onBurnDisplay`: the view (mode, target median, linked channels, inversion,
/// false colour, channel) becomes the pixels, in float, so the image looks as it did on screen.
fn exec_burn_display(e: &mut Engine, p: &Value) -> Result<Outcome> {
    use astrot_stretch::display::{ChannelView, DisplayOptions};
    let c: BurnDisplayCmd = de(p)?;
    let mode = burn_mode(&c.mode).ok_or_else(|| Error::param("mode", "unknown display mode"))?;
    let channel_view = match c.channel.as_str() {
        "r" => ChannelView::R,
        "g" => ChannelView::G,
        "b" => ChannelView::B,
        _ => ChannelView::Rgb,
    };
    let opt = DisplayOptions {
        mode,
        linked: c.linked,
        target_median: c.target as f32,
        inverted: c.inverted,
        false_color: c.false_color,
        channel_view,
        max_width: 0,
        max_height: 0,
        hd: !c.table,
    };
    let img = e.image_mut()?;
    *img = astrot_stretch::display::burn(img, &opt);
    let mut extra = String::new();
    if c.inverted {
        extra.push_str(" + Inverted");
    }
    if c.false_color {
        extra.push_str(" + FalseColor");
    }
    let label = match mode {
        astrot_stretch::display::DisplayMode::AutoStretch => "AutoStretch",
        astrot_stretch::display::DisplayMode::ArcSinh => "ArcSinh",
        astrot_stretch::display::DisplayMode::Sqrt => "Sqrt",
        astrot_stretch::display::DisplayMode::Log => "Log",
        astrot_stretch::display::DisplayMode::Histogram => "Histogram",
        astrot_stretch::display::DisplayMode::Linear => "Linear",
    };
    Ok(Outcome { messages: vec![format!("Display burned to buffer ({label}{extra})")], data: Some(ser(&c)?) })
}

fn parse_asinh(args: &[String]) -> Result<Value> {
    let human = words::flag(args, "human");
    let clip_mode = match words::opt(args, "clipmode") {
        Some(m) => ClipMode::parse(m).ok_or_else(|| Error::param("clipmode", format!("invalid clip mode {m}")))?,
        None => ClipMode::RgbBlend,
    };
    let pos = words::positionals(args);
    // `asinhstretch -stretch=beta` is the flag form of the same factor.
    let flag_beta = words::opt(args, "stretch").or_else(|| words::opt(args, "beta"));
    let beta = match (pos.first(), flag_beta) {
        (Some(p), _) => words::num(p, "stretch")?,
        (None, Some(v)) => words::num(v, "stretch")?,
        (None, None) => return Err(words::usage_err("asinh [-human] stretch [offset] [-clipmode=] | asinh -stretch=beta")),
    } as f32;
    if beta < 1.0 {
        return Err(Error::param("stretch", "must be >= 1"));
    }
    let offset = pos.get(1).map(|s| words::num(s, "offset")).transpose()?.unwrap_or(0.0) as f32;
    if pos.len() > 2 {
        return Err(words::usage_err("asinh [-human] stretch [offset] [-clipmode=]"));
    }
    ser(&AsinhParams { beta, offset, human_luminance: human, clip_mode })
}

fn exec_asinh(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let a: AsinhParams = de(p)?;
    let img = e.image_mut()?;
    if super::plan_ushort(img) {
        astrot_stretch::asinh::apply_u16(img, &a)?;
    } else {
        astrot_stretch::asinh::apply(img, &a)?;
    }
    Ok(Outcome::msg(format!("Asinh stretch: beta {}, offset {}", a.beta, a.offset)))
}

/// Shared parser for the engine's ght / invght / modasinh / invmodasinh / linstretch.
fn parse_ght_family(args: &[String], st: StretchType, usage: &str) -> Result<Value> {
    let mut p = GhtParams { stretch: st, ..Default::default() };
    let mut d_cli: Option<f64> = None;
    let mut channels = String::new();
    for a in args {
        let l = a.to_ascii_lowercase();
        let val = |prefix: &str| words::num(&a[prefix.len()..], prefix.trim_start_matches('-').trim_end_matches('='));
        if l.starts_with("-clipmode=") {
            p.clip = ClipMode::parse(&a[10..]).ok_or_else(|| Error::param("clipmode", format!("invalid clip mode {}", &a[10..])))?;
        } else if l.starts_with("-bp=") {
            if st != StretchType::Linear {
                return Err(words::usage_err(usage));
            }
            p.bp = val("-BP=")? as f32;
        } else if l.starts_with("-sat") {
            p.colour = ColourModel::Saturation;
        } else if st == StretchType::Linear && l.starts_with('-') {
            return Err(words::usage_err(usage));
        } else if l.starts_with("-human") {
            p.colour = ColourModel::HumanLuminance;
        } else if l.starts_with("-even") {
            p.colour = ColourModel::EvenLuminance;
        } else if l.starts_with("-indep") {
            p.colour = ColourModel::Independent;
        } else if l.starts_with("-d=") {
            d_cli = Some(val("-D=")?);
        } else if l.starts_with("-b=") {
            if !matches!(st, StretchType::PayneNormal | StretchType::PayneInverse) {
                return Err(words::usage_err(usage));
            }
            p.b = val("-B=")? as f32;
        } else if l.starts_with("-lp=") {
            p.lp = val("-LP=")? as f32;
        } else if l.starts_with("-sp=") {
            p.sp = val("-SP=")? as f32;
        } else if l.starts_with("-hp=") {
            p.hp = val("-HP=")? as f32;
        } else if !l.starts_with('-') && ChannelMask::parse(a).is_some() {
            channels = a.clone();
        } else {
            return Err(Error::param("arguments", format!("unknown argument `{a}`; usage: {usage}")));
        }
    }
    if !channels.is_empty() {
        p.channels = ChannelMask::parse(&channels).unwrap_or_default();
    }
    if st == StretchType::Linear {
        if !(0.0..=1.0).contains(&p.bp) {
            return Err(Error::param("BP", "must be >= 0.0 and <= 1.0"));
        }
        if words::opt(args, "bp").is_none() {
            return Err(Error::param("BP", "must be specified between 0.0 and 1.0 using -BP="));
        }
    } else {
        let d = d_cli.ok_or_else(|| Error::param("D", "must be specified between 0.0 and 1.0 using -D="))?;
        if !(d > 0.0 && d <= 10.0) {
            return Err(Error::param("D", "must be > 0.0 and <= 10.0"));
        }
        if matches!(st, StretchType::PayneNormal | StretchType::PayneInverse) && !(0.0..=15.0).contains(&p.b) {
            return Err(Error::param("B", "must be >= 0.0 and <= 15.0"));
        }
        p = p.from_plan_cli_d(d);
        if p.colour == ColourModel::Saturation && !p.channels.all() {
            return Err(Error::param("channels", "saturation stretch requires that all channels must be selected"));
        }
    }
    p.validate()?;
    ser(&p)
}

pub(super) fn parse_ght(a: &[String]) -> Result<Value> {
    parse_ght_family(
        a,
        StretchType::PayneNormal,
        "ght -D= [-B=] [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels]",
    )
}
pub(super) fn parse_invght(a: &[String]) -> Result<Value> {
    parse_ght_family(
        a,
        StretchType::PayneInverse,
        "invght -D= [-B=] [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels]",
    )
}
pub(super) fn parse_modasinh(a: &[String]) -> Result<Value> {
    parse_ght_family(
        a,
        StretchType::Asinh,
        "modasinh -D= [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels]",
    )
}
pub(super) fn parse_invmodasinh(a: &[String]) -> Result<Value> {
    parse_ght_family(
        a,
        StretchType::InvAsinh,
        "invmodasinh -D= [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels]",
    )
}
pub(super) fn parse_linstretch(a: &[String]) -> Result<Value> {
    parse_ght_family(a, StretchType::Linear, "linstretch -BP= [-sat] [channels]")
}

fn exec_ght(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let g: GhtParams = de(p)?;
    let img = e.image_mut()?;
    if super::plan_ushort(img) {
        astrot_stretch::ght::apply_u16(img, &g)?;
    } else {
        astrot_stretch::ght::apply(img, &g)?;
    }
    Ok(Outcome::msg(format!("GHS {:?}: D {:.4} B {} LP {} SP {} HP {} BP {}", g.stretch, g.d, g.b, g.lp, g.sp, g.hp, g.bp)))
}

/// TStar's dialog stores normalized float samples even when the FITS source was integer.
/// Keep its non-linear BP normalization and RGB/saturation modes distinct from the engine `ght`.
fn exec_tstar_ghs(e: &mut Engine, value: &Value) -> Result<Outcome> {
    let mut g: GhtParams = de(value)?;
    for (channel, key) in ["channel_red", "channel_green", "channel_blue"].iter().enumerate() {
        if let Some(enabled) = value.get(key).and_then(Value::as_bool) {
            g.channels.0[channel] = enabled;
        }
    }
    let mask = e.mask.clone();
    let img = e.image_mut()?;
    if mask.as_ref().is_some_and(|m| m.len() != img.pixel_count()) {
        return Err(Error::param("mask", "the mask is not the size of the image"));
    }
    // Compute clipping statistics with the existing Histogram of astrot_stats before applying.
    // The GHS dialog of TStar shows the fraction of samples clipped at LP and HP; the same
    // numbers are reported here from the per-channel histogram over [0, 1].
    let mut clip_data = serde_json::Map::new();
    for ch in 0..img.channels() {
        if !g.channels.0.get(ch).copied().unwrap_or(false) {
            continue;
        }
        let plane = img.plane(ch).ok_or_else(|| Error::param("ghs", "image channel is unavailable"))?;
        let hist = astrot_stats::Histogram::new(plane, 1024, 0.0, 1.0);
        if let Some(h) = hist {
            let lp_bin = ((g.lp.clamp(0.0, 1.0)) * 1023.0) as usize;
            let hp_bin = ((g.hp.clamp(0.0, 1.0)) * 1023.0) as usize;
            let below: u64 = h.bins.iter().take(lp_bin.min(h.bins.len())).sum();
            let above: u64 = h.bins.iter().skip((hp_bin + 1).min(h.bins.len())).sum();
            let total = h.total().max(1);
            clip_data.insert(format!("ch{ch}_below_lp"), serde_json::json!({ "count": below, "fraction": below as f64 / total as f64 }));
            clip_data.insert(format!("ch{ch}_above_hp"), serde_json::json!({ "count": above, "fraction": above as f64 / total as f64 }));
        }
    }
    let original = if mask.is_some() { Some(img.data().to_vec()) } else { None };
    astrot_stretch::ghs_dialog::apply(img, &g)?;
    if let (Some(mask), Some(original)) = (mask, original) {
        let pixels = img.pixel_count();
        for channel in 0..img.channels() {
            let plane = img.plane_mut(channel).ok_or_else(|| Error::param("ghs", "image channel is unavailable"))?;
            let base = channel * pixels;
            crate::parx::each_mut_enum(&mut (plane)[..], |index, value| {
                let alpha = mask[index];
                *value = *value * alpha + original[base + index] * (1.0 - alpha);
            });
        }
    }
    let msg = format!("AstroT GHS {:?}: D {:.4} B {} LP {} SP {} HP {} BP {}", g.stretch, g.d, g.b, g.lp, g.sp, g.hp, g.bp);
    Ok(Outcome { messages: vec![msg], data: if clip_data.is_empty() { None } else { Some(serde_json::Value::Object(clip_data)) } })
}

/// TStar GHS dialog semantics: D is the internal value (no expm1), B in [-5, 15].
fn parse_ghs(args: &[String]) -> Result<Value> {
    // The GHS dialog starts with its first clip-mode item: hard Clip (not the engine's RGBBlend).
    let mut p = GhtParams { clip: ClipMode::Clip, ..GhtParams::default() };
    for a in args {
        let l = a.to_ascii_lowercase();
        let v = |k: usize| words::num(&a[k..], "value").map(|x| x as f32);
        match () {
            _ if l.starts_with("-d=") => p.d = v(3)?,
            _ if l.starts_with("-b=") => p.b = v(3)?,
            _ if l.starts_with("-sp=") => p.sp = v(4)?,
            _ if l.starts_with("-lp=") => p.lp = v(4)?,
            _ if l.starts_with("-hp=") => p.hp = v(4)?,
            _ if l.starts_with("-bp=") => p.bp = v(4)?,
            _ if l.starts_with("-mode=") => {
                p.stretch = match &l[6..] {
                    "ghs" | "normal" => StretchType::PayneNormal,
                    "invghs" | "inverse" => StretchType::PayneInverse,
                    "arcsinh" | "asinh" => StretchType::Asinh,
                    "invarcsinh" | "invasinh" => StretchType::InvAsinh,
                    "linear" => StretchType::Linear,
                    other => return Err(Error::param("mode", format!("unknown mode `{other}`"))),
                }
            }
            _ if l.starts_with("-color=") => {
                p.colour = match &l[7..] {
                    "independent" | "rgb" => ColourModel::Independent,
                    "weightedlum" | "human" | "lum" => ColourModel::HumanLuminance,
                    "evenlum" | "even" => ColourModel::EvenLuminance,
                    "saturation" | "sat" => ColourModel::Saturation,
                    other => return Err(Error::param("color", format!("unknown colour mode `{other}`"))),
                }
            }
            _ if l.starts_with("-clipmode=") => {
                p.clip = ClipMode::parse(&a[10..]).ok_or_else(|| Error::param("clipmode", "invalid clip mode"))?
            }
            _ if !l.starts_with('-') && ChannelMask::parse(a).is_some() => p.channels = ChannelMask::parse(a).unwrap_or_default(),
            _ => return Err(Error::param("arguments", format!("unknown argument `{a}`"))),
        }
    }
    p.validate()?;
    if p.d < 0.0
        || p.d > 10.0
        || !(-5.0..=15.0).contains(&p.b)
        || !(0.0..=1.0).contains(&p.sp)
        || p.lp < 0.0
        || p.lp > p.sp
        || p.hp < p.sp
        || p.hp > 1.0
        || !(0.0..=0.3).contains(&p.bp)
    {
        return Err(Error::param("ghs", "parameters are outside the GHS ranges"));
    }
    let mut value = ser(&p)?;
    if let Some(object) = value.as_object_mut() {
        object.insert("channel_red".into(), serde_json::json!(p.channels.0[0]));
        object.insert("channel_green".into(), serde_json::json!(p.channels.0[1]));
        object.insert("channel_blue".into(), serde_json::json!(p.channels.0[2]));
    }
    Ok(value)
}

fn parse_stat_stretch(args: &[String]) -> Result<Value> {
    let mut p = StatStretchParams::default();
    for a in args {
        let l = a.to_ascii_lowercase();
        let v = |k: usize| words::num(&a[k..], "value").map(|x| x as f32);
        match () {
            _ if l.starts_with("-target=") => p.target_median = v(8)?,
            _ if l == "-unlinked" => p.linked = false,
            _ if l == "-linked" => p.linked = true,
            _ if l == "-normalize" => p.normalize = true,
            _ if l.starts_with("-curves=") => {
                p.apply_curves = true;
                p.curves_boost = v(8)?;
            }
            _ if l.starts_with("-hdr=") => {
                p.hdr_compress = true;
                p.hdr_amount = v(5)?;
            }
            _ if l.starts_with("-knee=") => p.hdr_knee = v(6)?,
            _ if l == "-luma" => p.luma_only = true,
            _ if l.starts_with("-lumamode=") => p.luma_mode = words::uint(&a[10..], "lumamode")?.min(2) as u8,
            _ if l == "-highrange" => p.high_range = true,
            _ if l.starts_with("-hrpedestal=") => p.hr_pedestal = v(12)?,
            _ if l.starts_with("-hrsoftceil=") => p.hr_soft_ceil_pct = v(12)?,
            _ if l.starts_with("-hrhardceil=") => p.hr_hard_ceil_pct = v(12)?,
            _ if l.starts_with("-hrsoftclip=") => p.hr_softclip_threshold = v(12)?,
            _ if l.starts_with("-bpsigma=") => p.blackpoint_sigma = v(9)?,
            _ if l == "-noblackclip" => p.no_black_clip = true,
            _ => return Err(Error::param("arguments", format!("unknown argument `{a}`"))),
        }
    }
    if !(p.target_median > 0.0 && p.target_median < 1.0) {
        return Err(Error::param("target", "must be in (0, 1)"));
    }
    ser(&p)
}

// ------------------------------------------------------------------------- autoghs

/// Canonical parameters of the engine `autoghs [-linked] <shadows_clipping> <amount>`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct AutoGhsParams {
    linked: bool,
    shadows_clipping: f32,
    amount: f32,
    b: f32,
    lp: f32,
    hp: f32,
    clip: ClipMode,
}

impl Default for AutoGhsParams {
    fn default() -> Self {
        Self { linked: false, shadows_clipping: 0.0, amount: 0.0, b: 13.0, lp: 0.0, hp: 0.7, clip: ClipMode::RgbBlend }
    }
}

fn parse_autoghs(args: &[String]) -> Result<Value> {
    let mut argidx = 0usize;
    let mut p = AutoGhsParams::default();
    // the engine reads `-linked` as the first word only.
    if args.first().is_some_and(|a| a.eq_ignore_ascii_case("-linked")) {
        p.linked = true;
        argidx = 1;
    }
    let num = |w: Option<&String>, what: &str| -> Result<f32> {
        let w = w.ok_or_else(|| words::usage_err("autoghs [-linked] <shadows_clipping> <amount> [-b=] [-lp=] [-hp=] [-clipmode=]"))?;
        words::num(w, what).map(|x| x as f32).map_err(|_| Error::param("autoghs", format!("Invalid argument {w}, aborting.")))
    };
    p.shadows_clipping = num(args.get(argidx), "shadows_clipping")?;
    p.amount = num(args.get(argidx + 1), "amount")?;
    for a in args.iter().skip(argidx + 2) {
        let l = a.to_ascii_lowercase();
        let val = |k: usize| -> Result<f32> { words::num(&a[k..], a).map(|x| x as f32) };
        if l.starts_with("-b=") {
            p.b = val(3)?;
            if p.b.abs() < 1e-3 {
                p.b = 0.0;
            }
            if !(-5.0..=15.0).contains(&p.b) {
                return Err(Error::param("autoghs", format!("Invalid argument {a}, aborting.")));
            }
        } else if l.starts_with("-hp=") {
            p.hp = val(4)?;
            if !(0.0..=1.0).contains(&p.hp) {
                return Err(Error::param("autoghs", format!("Invalid argument {a}, aborting.")));
            }
        } else if l.starts_with("-lp=") {
            p.lp = val(4)?;
            if !(0.0..=1.0).contains(&p.lp) {
                return Err(Error::param("autoghs", format!("Invalid argument {a}, aborting.")));
            }
        } else if l.starts_with("-clipmode=") {
            let m = &a[10..];
            p.clip = if m.len() >= 4 && m[..4].eq_ignore_ascii_case("clip") {
                ClipMode::Clip
            } else if m.len() >= 7 && m[..7].eq_ignore_ascii_case("rescale") {
                ClipMode::Rescale
            } else if m.len() >= 13 && m[..13].eq_ignore_ascii_case("globalrescale") {
                ClipMode::RescaleGlobal
            } else if m.len() >= 8 && m[..8].eq_ignore_ascii_case("rgbblend") {
                ClipMode::RgbBlend
            } else {
                return Err(Error::param("clipmode", format!("Error, unknown clip mode {m} specified")));
            };
        } else {
            return Err(Error::param("autoghs", format!("Invalid argument {a}, aborting.")));
        }
    }
    ser(&p)
}

fn exec_autoghs(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let a: AutoGhsParams = de(p)?;
    let threads = e.max_threads();
    let img = e.image_mut()?;
    let ushort = super::plan_ushort(img);
    let norm = if super::cfa::plan_depth(img) == Depth::Byte { 1.0f32 / 255.0 } else { 1.0f32 / 65535.0 };
    let channels = img.channels();
    let mut out = Outcome::default();
    if a.linked {
        let (mut med, mut sig) = (0.0f64, 0.0f64);
        for c in 0..channels {
            let (st, _) = image_statistics(img, c as i32, None, STATS_BASIC, threads)?;
            let st = st.ok_or_else(|| Error::param("statistics", "Error: statistics computation failed."))?;
            med += st.median;
            sig += st.sigma;
        }
        let n = channels as f64;
        let (med, sig) = (med / n, sig / n);
        let sp = (med + f64::from(a.shadows_clipping) * sig) as f32 * if ushort { norm } else { 1.0 };
        out.messages.push(format!("Symmetry point SP={sp:.6}"));
        let g = GhtParams {
            d: a.amount,
            b: a.b,
            sp,
            lp: a.lp,
            hp: a.hp,
            bp: 0.0,
            stretch: StretchType::PayneNormal,
            colour: ColourModel::Independent,
            clip: a.clip,
            channels: ChannelMask([true, true, true]),
        };
        if ushort {
            astrot_stretch::ght::apply_u16_unchecked(img, &g)?;
        } else {
            astrot_stretch::ght::apply_unchecked(img, &g)?;
        }
    } else {
        for c in 0..channels {
            let (st, _) = image_statistics(img, c as i32, None, STATS_BASIC, threads)?;
            let st = st.ok_or_else(|| Error::param("statistics", "Error: statistics computation failed."))?;
            let sp = (st.median + f64::from(a.shadows_clipping) * st.sigma) as f32 * if ushort { norm } else { 1.0 };
            out.messages.push(format!("Symmetry point for channel {c}: SP={sp:.6}"));
            // the engine leaves the clip mode of the structure at zero here: CLIP, whatever
            // `-clipmode=` said, since only the linked branch forwards it.
            let g = GhtParams {
                d: a.amount,
                b: a.b,
                sp,
                lp: a.lp,
                hp: a.hp,
                bp: 0.0,
                stretch: StretchType::PayneNormal,
                colour: ColourModel::Independent,
                clip: ClipMode::Clip,
                channels: ChannelMask([c == 0, c == 1, c == 2]),
            };
            if ushort {
                astrot_stretch::ght::apply_u16_unchecked(img, &g)?;
            } else if let Some(plane) = img.plane_mut(c) {
                // `apply_ght_to_fits_channel`: this plane alone, the others untouched.
                astrot_stretch::ght::apply_plane_unchecked(plane, &g);
            }
        }
    }
    let linked = if a.linked { "linked, " } else { "" };
    // the engine appends this line to `gfit.history`, which the saved FITS file carries.
    img.meta.push_history(format!(
        "AutoGHS ({linked}k.sigma: {:.2}, amount: {:.2}, local: {:.1} [{:.2}, {:.2}])",
        a.shadows_clipping, a.amount, a.b, a.lp, a.hp
    ));
    Ok(out)
}

fn exec_stat_stretch(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let s: StatStretchParams = de(p)?;
    astrot_stretch::statistical::apply(e.image_mut()?, &s)?;
    Ok(Outcome::msg(format!("Statistical stretch to median {}", s.target_median)))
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
        s("mtf", &["levels"], "mtf low mid high [channels]", "Midtones transfer function", &[Engine, Application], parse_mtf, exec_mtf),
        s("invmtf", &[], "invmtf low mid high [channels]", "Inverse midtones transfer function", &[Engine], parse_mtf, exec_invmtf),
        s(
            "autostretch",
            &["auto_stretch", "stf"],
            "autostretch [-linked] [shadowsclip [targetbg]]",
            "Automatic histogram stretch (STF method)",
            &[Engine, Application, Toolkit],
            parse_autostretch,
            exec_autostretch,
        ),
        s(
            "bake_display_stretch",
            &["display_stretch"],
            "bake_display_stretch [-target=] [-sigma=] [-linked] [-noblackclip] [-bits=12|24]",
            "Bake the display stretch into the pixels",
            &[Application, Toolkit],
            parse_display_stretch,
            exec_display_stretch,
        ),
        s("burn_display", &[], BURN_USAGE, "Burn the display view into the pixels", &[Application], parse_burn_display, exec_burn_display),
        s(
            "asinh",
            &["arcsinh", "asinhstretch", "arcsinhstretch"],
            "asinh [-human] stretch [offset] [-clipmode=] | asinh -stretch=beta",
            "Arcsinh stretch (the one logarithmic-hyperbolic stretch of the suite)",
            &[Engine, Application, Toolkit],
            parse_asinh,
            exec_asinh,
        ),
        s(
            "autoghs",
            &[],
            "autoghs [-linked] shadows_clipping amount [-b=] [-lp=] [-hp=] [-clipmode=]",
            "Generalised hyperbolic stretch whose symmetry point comes from the statistics of the image",
            &[Engine],
            parse_autoghs,
            exec_autoghs,
        ),
        s(
            "ght",
            // the Payne-Cranfield stretch is this one
            &["payne"],
            "ght -D= [-B=] [-LP=] [-SP=] [-HP=] [-clipmode=] [-human | -even | -independent | -sat] [channels]",
            "Generalised hyperbolic stretch (Pipeline CLI: D is expm1-mapped)",
            &[Engine, Application, Toolkit],
            parse_ght,
            exec_ght,
        ),
        s("invght", &[], "invght -D= [-B=] [-LP=] [-SP=] [-HP=] [...] [channels]", "Inverse GHS", &[Engine], parse_invght, exec_ght),
        s(
            "modasinh",
            &[],
            "modasinh -D= [-LP=] [-SP=] [-HP=] [...] [channels]",
            "Modified arcsinh stretch",
            &[Engine],
            parse_modasinh,
            exec_ght,
        ),
        s(
            "invmodasinh",
            &[],
            "invmodasinh -D= [-LP=] [-SP=] [-HP=] [...] [channels]",
            "Inverse modified arcsinh",
            &[Engine],
            parse_invmodasinh,
            exec_ght,
        ),
        s("linstretch", &[], "linstretch -BP= [-sat] [channels]", "Linear black-point stretch", &[Engine], parse_linstretch, exec_ght),
        s(
            "ghs",
            &["universal_hyperbolic_stretch"],
            "ghs -D= -B= -SP= -LP= -HP= -BP= -mode= -color= -clipmode= [channels]",
            "Generalised hyperbolic stretch with AstroT dialog semantics (raw D)",
            &[Application, Toolkit],
            parse_ghs,
            exec_tstar_ghs,
        ),
        s(
            "stat_stretch",
            &["statstretch", "statistical_stretch"],
            "stat_stretch [-target=0.25] [-unlinked] [-normalize] [-curves=b] [-hdr=a] [-knee=k] [-luma] [-lumamode=0|1|2] [-highrange] [-hrpedestal=p] [-hrsoftceil=pct] [-hrhardceil=pct] [-hrsoftclip=t] [-bpsigma=s] [-noblackclip]",
            "AstroT/statistical auto-stretch",
            &[Application, Toolkit],
            parse_stat_stretch,
            exec_stat_stretch,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    /// the engine `autoghs`: `-linked` first, then the two numbers, then the named options.
    #[test]
    fn autoghs_words_follow_plan() {
        let p = |s: &str| -> AutoGhsParams { serde_json::from_value(parse_autoghs(&w(s)).expect("parse")).expect("params") };
        let a = p("1.0 2.0");
        assert!(!a.linked && a.shadows_clipping == 1.0 && a.amount == 2.0);
        assert!((a.b - 13.0).abs() < 1e-6 && a.lp == 0.0 && (a.hp - 0.7).abs() < 1e-6);
        assert_eq!(a.clip, ClipMode::RgbBlend);
        let a = p("-linked 1.5 2.5 -b=8 -lp=0.02 -hp=0.9 -clipmode=rescale");
        assert!(a.linked && a.b == 8.0 && a.lp == 0.02 && a.hp == 0.9);
        assert_eq!(a.clip, ClipMode::Rescale);
        assert_eq!(p("-linked 1 2 -clipmode=globalrescale").clip, ClipMode::RescaleGlobal);
        assert_eq!(p("-linked 1 2 -clipmode=clip").clip, ClipMode::Clip);
        // A tiny B snaps to zero, as in the engine.
        assert_eq!(p("1 2 -b=0.0001").b, 0.0);
        assert!(parse_autoghs(&w("1.0")).is_err(), "the amount is required");
        assert!(parse_autoghs(&w("x 2.0")).is_err(), "Invalid argument x, aborting.");
        assert!(parse_autoghs(&w("1 2 -b=20")).is_err(), "B is in [-5, 15]");
        assert!(parse_autoghs(&w("1 2 -hp=2")).is_err(), "HP is in [0, 1]");
        assert!(parse_autoghs(&w("1 2 -lp=-1")).is_err(), "LP is in [0, 1]");
        assert!(parse_autoghs(&w("1 2 -clipmode=nope")).is_err());
        assert!(parse_autoghs(&w("1 2 -what")).is_err());
    }

    #[test]
    fn plan_ght_saturation_option_requires_rgb_and_all_channels() {
        let values = parse_ght(&w("-D=2 -B=0 -SP=0.2 -LP=0.02 -HP=0.95 -sat")).expect("Pipeline -sat parameters parse");
        let params: GhtParams = de(&values).expect("GHT parameters");
        assert_eq!(params.colour, ColourModel::Saturation);
        assert!(params.channels.all());
        assert!(parse_ght(&w("-D=0 -B=0 -SP=0.2 -LP=0.02 -HP=0.95 -sat")).is_err(), "Pipeline CLI requires D > 0");
        assert!(parse_ght(&w("-D=2 -B=0 -SP=0.2 -LP=0.02 -HP=0.95 -sat R")).is_err());

        let mut engine = Engine::new();
        engine.image = Some(astrot_core::Image::from_planar(1, 1, 3, vec![0.72, 0.31, 0.18]).unwrap());
        engine.exec_json("ght", &values).expect("the RGB saturation command executes");
        let mut mono_engine = Engine::new();
        mono_engine.image = Some(astrot_core::Image::from_planar(1, 1, 1, vec![0.5]).unwrap());
        assert!(mono_engine.exec_json("ght", &values).is_err(), "Pipeline refuses -sat on mono data");
    }

    /// The HSL conversion of the reference, written here independently of the crate: the
    /// saturation model stretches the S plane and leaves hue and lightness alone, and a pixel
    /// that comes back with the same hue and lightness is the proof of it.
    fn hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
        let maximum = r.max(g).max(b);
        let minimum = r.min(g).min(b);
        let range = maximum - minimum;
        let lightness = (minimum + maximum) / 2.0;
        if range == 0.0 {
            return (0.0, 0.0, lightness);
        }
        let saturation = if lightness <= 0.5 { range / (maximum + minimum) } else { range / (2.0 - maximum - minimum) };
        let (r2, g2, b2) = ((maximum - r) / range, (maximum - g) / range, (maximum - b) / range);
        let hr = if r == maximum { if g == minimum { 5.0 + b2 } else { 1.0 - g2 } } else { 0.0 };
        let hg = if g == maximum { if b == minimum { 1.0 + r2 } else { 3.0 - b2 } } else { 0.0 };
        let hb = if b == maximum { if r == minimum { 3.0 + g2 } else { 5.0 - r2 } } else { 0.0 };
        ((hr + hg + hb) / 6.0, saturation, lightness)
    }

    #[test]
    fn the_saturation_model_of_the_whole_ght_family_runs_on_a_colour_frame() {
        let pixel = [0.72f32, 0.31, 0.18];
        let (hue_in, saturation_in, lightness_in) = hsl(pixel[0], pixel[1], pixel[2]);
        for (command, line) in [
            ("ght", "-D=2 -B=0 -SP=0.2 -LP=0.02 -HP=0.95 -sat"),
            ("invght", "-D=2 -B=0 -SP=0.2 -LP=0.02 -HP=0.95 -sat"),
            ("modasinh", "-D=2 -SP=0.2 -LP=0.02 -HP=0.95 -sat"),
            ("invmodasinh", "-D=2 -SP=0.2 -LP=0.02 -HP=0.95 -sat"),
            ("linstretch", "-BP=0.1 -sat"),
        ] {
            let mut engine = Engine::new();
            engine.image = Some(astrot_core::Image::from_planar(1, 1, 3, pixel.to_vec()).unwrap());
            engine.exec_line(&format!("{command} {line}")).unwrap_or_else(|err| panic!("{command}: {err}"));
            let out = engine.image.as_ref().unwrap();
            let (hue, saturation, lightness) = hsl(out.data()[0], out.data()[1], out.data()[2]);
            assert!((lightness - lightness_in).abs() < 2e-6, "{command} keeps the lightness: {lightness} vs {lightness_in}");
            assert!((hue - hue_in).abs() < 2e-6, "{command} keeps the hue: {hue} vs {hue_in}");
            assert!((saturation - saturation_in).abs() > 1e-3, "{command} stretches the saturation");
            for value in out.data() {
                assert!((0.0..=1.0).contains(value), "{command} stays inside the unit range: {value}");
            }
        }
        // `linstretch` is the linear curve of the reference applied to the saturation:
        // `max(0, (S - BP) / (1 - BP))`, so the saturation of the pixel moves by 1 / (1 - 0.1)
        let mut engine = Engine::new();
        engine.image = Some(astrot_core::Image::from_planar(1, 1, 3, pixel.to_vec()).unwrap());
        engine.exec_line("linstretch -BP=0.1 -sat").unwrap();
        let out = engine.image.as_ref().unwrap();
        let (_, saturation, _) = hsl(out.data()[0], out.data()[1], out.data()[2]);
        let expected = (saturation_in - 0.1) / 0.9;
        assert!((saturation - expected).abs() < 2e-3, "the linear stretch on the saturation: {saturation} vs {expected}");
    }

    #[test]
    fn the_saturation_model_refuses_mono_and_partial_channels_with_the_words_of_the_reference() {
        let values = parse_ght(&w("-D=2 -B=0 -SP=0.2 -LP=0.02 -HP=0.95 -sat")).unwrap();
        let mut mono = Engine::new();
        mono.image = Some(astrot_core::Image::from_planar(2, 2, 1, vec![0.5; 4]).unwrap());
        let err = mono.exec_json("ght", &values).unwrap_err().to_string();
        assert!(err.contains("cannot apply saturation stretch to a mono image"), "{err}");
        // the reference refuses a partial channel selection while it reads the arguments
        assert!(parse_ght(&w("-D=2 -B=0 -SP=0.2 -LP=0.02 -HP=0.95 -sat RG")).is_err());
        assert!(parse_ght(&w("-D=2 -B=0 -SP=0.2 -LP=0.02 -HP=0.95 -sat R")).is_err());
        // and the other four commands check the same thing
        for command in ["invght", "modasinh", "invmodasinh"] {
            let words: Vec<String> = ["-D=2", "-SP=0.2", "-LP=0.02", "-HP=0.95", "-sat", "R"].iter().map(|s| (*s).to_string()).collect();
            let parsed = match command {
                "invght" => parse_invght(&words),
                "modasinh" => parse_modasinh(&words),
                _ => parse_invmodasinh(&words),
            };
            assert!(parsed.is_err(), "{command} refuses a partial channel selection with -sat");
        }
        // The reference reads the channel words before it decides that a word is unknown, and the
        // partial-channel check lives in the non-linear branch: `linstretch -BP=0.1 -sat G` is
        // accepted, and the saturation path ignores the channel selection because it stretches
        // the saturation of the frame as a whole.
        let words: Vec<String> = ["-BP=0.1", "-sat", "G"].iter().map(|s| (*s).to_string()).collect();
        let linear: GhtParams = de(&parse_linstretch(&words).expect("the reference accepts a channel word here")).unwrap();
        assert_eq!(linear.colour, ColourModel::Saturation);
        assert_eq!(linear.channels, astrot_stretch::ChannelMask([false, true, false]));
        let mut chosen = Engine::new();
        chosen.image = Some(astrot_core::Image::from_planar(1, 1, 3, vec![0.72, 0.31, 0.18]).unwrap());
        chosen.exec_line("linstretch -BP=0.1 -sat G").expect("and it executes");
        let mut plain = Engine::new();
        plain.image = Some(astrot_core::Image::from_planar(1, 1, 3, vec![0.72, 0.31, 0.18]).unwrap());
        plain.exec_line("linstretch -BP=0.1 -sat").expect("the same curve without a channel word");
        assert_eq!(
            chosen.image.as_ref().unwrap().data(),
            plain.image.as_ref().unwrap().data(),
            "the saturation stretch ignores the channel word"
        );
    }

    /// A 64 x 64 ramp plus noise, the shape the display stretch needs to have a spread at all.
    fn ramp_image(scale: f32) -> astrot_core::Image {
        let (w, h) = (64usize, 64usize);
        let mut v = Vec::with_capacity(w * h);
        let mut state = 0x1234_5678u32;
        for i in 0..w * h {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let noise = (state >> 8) as f32 / 16_777_216.0;
            v.push((0.02 + 0.4 * (i as f32 / (w * h) as f32) + 0.02 * noise) * scale);
        }
        astrot_core::Image::from_planar(w, h, 1, v).expect("image")
    }

    #[test]
    fn bake_display_stretch_maps_the_median_to_the_target() {
        let mut e = Engine::new();
        e.image = Some(ramp_image(1.0));
        let out = e
            .exec_json(
                "bake_display_stretch",
                &ser(&DisplayStretchCmd {
                    target: 0.25,
                    sigma: 3.0,
                    linked: false,
                    no_black_clip: false,
                    levels: astrot_ops::display_stretch::LEVELS_24,
                })
                .expect("params"),
            )
            .expect("the bake runs");
        assert!(out.messages[0].contains("Display stretch baked"), "{:?}", out.messages);
        let mut v = e.image.as_ref().expect("image").data().to_vec();
        v.sort_by(f32::total_cmp);
        let median = v[v.len() / 2];
        assert!((f64::from(median) - 0.25).abs() < 5e-3, "{median}");
    }

    #[test]
    fn bake_display_stretch_normalises_a_linear_image_above_five() {
        // `apply_current_display_stretch` divides the data by its maximum when that maximum is
        // above 5, so the bake of a scene at ADU scale equals the op over the scene divided by
        // its own maximum.
        let mut b = Engine::new();
        b.image = Some(ramp_image(100.0));
        b.exec_line("bake_display_stretch").expect("the bake runs");
        let scaled = ramp_image(100.0);
        let max = scaled.data().iter().copied().fold(f32::NEG_INFINITY, f32::max);
        // The command scales by `1 / max`, not by dividing: the two round differently.
        let scale = 1.0f32 / max;
        let normalised: Vec<f32> = scaled.data().iter().map(|v| v * scale).collect();
        let expected = astrot_ops::display_stretch(&normalised, 64, 64, 1, false, astrot_ops::DisplayStretch::default());
        assert!(b.image.as_ref().expect("image").data().iter().zip(&expected.values).all(|(x, y)| x == y));
        assert!(b.image.as_ref().expect("image").data().iter().all(|v| *v <= 1.0));
    }

    #[test]
    fn bake_display_stretch_checks_the_fields_of_the_window() {
        // The window hands the fields over as they are: 12 or 24 bits only, and the bounds of the line.
        let mut e = Engine::new();
        e.image = Some(ramp_image(1.0));
        let run = |e: &mut Engine, levels: u32, sigma: f64, target: f64| {
            e.exec_json(
                "bake_display_stretch",
                &serde_json::json!({"levels": levels, "sigma": sigma, "target": target, "linked": false, "no_black_clip": false}),
            )
        };
        assert!(run(&mut e, 4095, 3.0, 0.25).is_ok());
        assert!(run(&mut e, 16_777_215, 3.0, 0.25).is_ok());
        assert!(run(&mut e, 25_165_822, 3.0, 0.25).is_err());
        assert!(run(&mut e, 4095, 500.0, 0.25).is_err());
        assert!(run(&mut e, 4095, 3.0, 1.0).is_err());
    }

    #[test]
    fn bake_display_stretch_rejects_unknown_arguments() {
        let mut e = Engine::new();
        e.image = Some(ramp_image(1.0));
        assert!(e.exec_line("bake_display_stretch -bits=16").is_err());
        assert!(e.exec_line("bake_display_stretch -target=1").is_err());
        assert!(e.exec_line("bake_display_stretch -sigma=0").is_err());
        assert!(e.exec_line("bake_display_stretch -nope").is_err());
    }

    #[test]
    fn tstar_ghs_dialog_modes_ranges_and_clip_default() {
        let defaults: GhtParams = de(&parse_ghs(&[]).expect("default GHS parameters")).expect("GHS params");
        assert_eq!(defaults.stretch, StretchType::PayneNormal);
        assert_eq!(defaults.colour, ColourModel::Independent);
        assert_eq!(defaults.clip, ClipMode::Clip);
        let linear_saturation: GhtParams =
            de(&parse_ghs(&w("-D=2 -B=1 -SP=0.4 -LP=0.1 -HP=0.9 -BP=0.3 -mode=linear -color=saturation")).expect("valid linear GHS"))
                .expect("GHS params");
        assert_eq!(linear_saturation.stretch, StretchType::Linear);
        assert_eq!(linear_saturation.colour, ColourModel::Saturation);
        assert_eq!(linear_saturation.bp, 0.3);
        assert!(parse_ghs(&w("-D=2 -B=1 -SP=0.4 -LP=0.1 -HP=0.9 -BP=0.31")).is_err());
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn tstar_ghs_exec_json_applies_channel_controls_and_default_mask_blend() {
        let input = astrot_core::Image::from_planar(1, 1, 3, vec![0.25, 0.55, 0.82]).unwrap();
        let mut engine = Engine::new();
        engine.image = Some(input.clone());
        engine.mask = Some(vec![0.35]);
        let mut values = parse_ghs(&w("-D=4 -B=0 -SP=0.3 -LP=0 -HP=1 -BP=0.05 -clipmode=clip")).unwrap();
        values["channel_red"] = serde_json::json!(false);
        values["channel_green"] = serde_json::json!(true);
        values["channel_blue"] = serde_json::json!(false);

        let mut params: GhtParams = de(&values).unwrap();
        params.channels = ChannelMask([false, true, false]);
        let mut expected = input.clone();
        astrot_stretch::ghs_dialog::apply(&mut expected, &params).unwrap();
        for (channel, plane) in expected.planes_mut().enumerate() {
            for (value, original) in plane.iter_mut().zip(input.plane(channel).unwrap()) {
                *value = *value * 0.35 + *original * 0.65;
            }
        }

        engine.exec_json("ghs", &values).unwrap();
        let actual = engine.image.as_ref().unwrap();
        assert_eq!(actual.data(), expected.data());
        assert_eq!(actual.plane(0).unwrap()[0], input.plane(0).unwrap()[0]);
        assert_eq!(actual.plane(2).unwrap()[0], input.plane(2).unwrap()[0]);
    }
}
