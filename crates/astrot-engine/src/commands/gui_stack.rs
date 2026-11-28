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
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::mpp::MppArgs;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// A text parameter of a canonical value.
fn p_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}

fn positionals(args: &[String]) -> Vec<&str> {
    args.iter().filter(|a| !a.starts_with('-')).map(String::as_str).collect()
}

fn reject_unknown(args: &[String], cmd: &str, allowed: &[&str]) -> Result<()> {
    for a in args {
        if !a.starts_with('-') {
            continue;
        }
        let key = a.split('=').next().unwrap_or("");
        if !allowed.contains(&key) {
            return Err(Error::param(cmd, format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(())
}

// -------------------------------------------------------------------------- stackextended
// `stackextended <seq> [-reject=sigma|none] [-feather=n] [-upscale] [-out=file]`
// Extended stacking of a sequence with the extended output options of the engine's stacking
// engine: Winsorized rejection, additive+scaling normalization, output normalization,
// optional upscale and feather blending.
const EXTENDED_OPTIONS: &[&str] = &[
    "-reject",
    "-rejtype",
    "-siglo",
    "-sighi",
    "-method",
    "-norm",
    "-fastnorm",
    "-output_norm",
    "-rgb_equal",
    "-weight",
    "-rejmap",
    "-rejmaps",
    "-overlap_norm",
    "-feather",
    "-upscale",
    "-maximize",
    "-16b",
    "-filter-incl",
    "-out",
];
const STACKALL_MULTI_OPTIONS: &[&str] = &[
    "-reject",
    "-rejtype",
    "-siglo",
    "-sighi",
    "-method",
    "-norm",
    "-fastnorm",
    "-output_norm",
    "-rgb_equal",
    "-weight",
    "-rejmap",
    "-rejmaps",
    "-overlap_norm",
    "-feather",
    "-upscale",
    "-maximize",
    "-16b",
    "-filter-incl",
];

/// One JSON dictionary of an extended stacking request: the parse of both
/// `stackextended` and `stackall_multi` (the only difference is `-out=`).
fn parse_extended_args(cmd: &str, args: &[String], allowed: &[&str], need_seq: bool) -> Result<Value> {
    let pos = positionals(args);
    if need_seq && pos.len() != 1 {
        return Err(words::usage_err(&format!(
            "{cmd} sequencename [-reject=sigma|none] [-rejtype=n|p|s|a|m|w|l|g] [-siglo=a] [-sighi=b] [-method=mean|med|max|min|sum] [-norm=none|add|mul|addscale|mulscale] [-fastnorm] [-output_norm] [-rgb_equal] [-weight=noise|nbstars|wfwhm|roundness|quality|nbstack] [-rejmap[s]] [-overlap_norm] [-feather=px] [-upscale] [-maximize] [-16b] [-filter-incl] [-out=file]"
        )));
    }
    if !need_seq && !pos.is_empty() {
        return Err(Error::param(cmd, format!("Unexpected argument to {cmd} `{}', aborting.", pos[0])));
    }
    reject_unknown(args, cmd, allowed)?;
    // The full key set (engine defaults) so the GUI form renders every row and the
    // canonical `defaults` of its ParamTable parse back to the same dictionary.
    let mut v = json!({
        "rejection": "sigma", "rejtype": "w", "siglo": 3.0, "sighi": 3.0, "method": "mean",
        "norm": "addscale", "weight": "noise", "fastnorm": false, "output_norm": true,
        "rgb_equal": false, "rejmap": false, "rejmaps": false, "overlap_norm": false,
        "feather": 0, "upscale": false, "maximize": false, "bit16": false, "filter_incl": false, "out": "",
    });
    if let Some(s0) = pos.first() {
        v["sequence"] = json!(s0);
    }
    for a in args {
        let (k, val) = match a.split_once('=') {
            Some((k, x)) => (k.to_string(), Some(x.to_string())),
            None => (a.clone(), None),
        };
        match (k.as_str(), val) {
            ("-reject", Some(x)) => match x.as_str() {
                "sigma" | "none" => v["rejection"] = json!(x),
                _ => return Err(Error::param(cmd, format!("Unknown rejection {x}"))),
            },
            ("-rejtype", Some(x)) => match x.as_str() {
                "n" | "p" | "s" | "a" | "m" | "w" | "l" | "g" => v["rejtype"] = json!(x),
                _ => return Err(Error::param(cmd, format!("Unknown rejection variant {x}"))),
            },
            ("-method", Some(x)) => match x.as_str() {
                "mean" | "med" | "sum" | "max" | "min" => v["method"] = json!(x),
                _ => return Err(Error::param(cmd, format!("Unknown method {x}"))),
            },
            ("-norm", Some(x)) => match x.as_str() {
                "none" | "add" | "mul" | "addscale" | "mulscale" => v["norm"] = json!(x),
                _ => return Err(Error::param(cmd, format!("Unknown normalization {x}"))),
            },
            ("-weight", Some(x)) => match x.as_str() {
                "noise" | "nbstars" | "wfwhm" | "nbstack" => v["weight"] = json!(x),
                _ => return Err(Error::param(cmd, format!("Unknown weighting {x}"))),
            },
            ("-siglo", Some(x)) => v["siglo"] = json!(words::num(&x, "siglo")?),
            ("-sighi", Some(x)) => v["sighi"] = json!(words::num(&x, "sighi")?),
            ("-feather", Some(x)) => v["feather"] = json!(words::int(&x, "feather")?.clamp(0, 4096)),
            ("-out", Some(x)) => v["out"] = json!(x),
            ("-fastnorm", None) => v["fastnorm"] = json!(true),
            ("-output_norm", None) => v["output_norm"] = json!(true),
            ("-rgb_equal", None) => v["rgb_equal"] = json!(true),
            ("-rejmap", None) => v["rejmap"] = json!(true),
            ("-rejmaps", None) => {
                v["rejmaps"] = json!(true);
                v["rejmap"] = json!(false);
            }
            ("-overlap_norm", None) => v["overlap_norm"] = json!(true),
            ("-upscale", None) => v["upscale"] = json!(true),
            ("-maximize", None) => v["maximize"] = json!(true),
            ("-16b", None) => v["bit16"] = json!(true),
            ("-filter-incl", None) => v["filter_incl"] = json!(true),
            _ => {}
        }
    }
    Ok(v)
}

fn parse_stackextended(args: &[String]) -> Result<Value> {
    parse_extended_args("stackextended", args, EXTENDED_OPTIONS, true)
}

/// Build the verified `stack` line of one extended request (the GUI form and the
/// CLI share exactly these words; every flag is parsed by the stacking engine).
fn stack_line_from_form(command: &str, p: &Value, sequence: Option<&str>) -> String {
    let get = |k: &str| -> String {
        match p.get(k) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        }
    };
    let flag = |k: &str| p.get(k).and_then(Value::as_bool).unwrap_or(false);
    let method = get("method");
    let rejection = {
        let r = get("reject");
        if r.is_empty() { get("rejection") } else { r }
    };
    let rejtype = get("rejtype");
    let rejtype: &str = if rejtype.is_empty() { "w" } else { &rejtype };
    let siglo = get("siglo");
    let siglo: &str = if siglo.is_empty() { "3" } else { &siglo };
    let sighi = get("sighi");
    let sighi: &str = if sighi.is_empty() { "3" } else { &sighi };
    let method_s = method.as_str();
    let mut w = match method_s {
        "med" => "med".to_string(),
        "sum" => "sum".to_string(),
        "max" => "max".to_string(),
        "min" => "min".to_string(),
        _ if rejection == "none" => "rej n".to_string(),
        _ => {
            // the special rejection letters take no sigma pair
            if matches!(rejtype, "p" | "l" | "g" | "m" | "a") && siglo == "3" && sighi == "3" {
                format!("rej {rejtype}")
            } else {
                format!("rej {rejtype} {siglo} {sighi}")
            }
        }
    };
    let norm = get("norm");
    if norm == "none" {
        w.push_str(" -nonorm");
    } else if !norm.is_empty() {
        w.push_str(&format!(" -norm={norm}"));
        if flag("fastnorm") {
            w.push_str(" -fastnorm");
        }
        if flag("rgb_equal") {
            w.push_str(" -rgb_equal");
        }
    }
    if flag("output_norm") {
        w.push_str(" -output_norm");
    }
    if !matches!(method_s, "med" | "sum" | "max" | "min") {
        let weight = get("weight");
        if !weight.is_empty() {
            w.push_str(&format!(" -weight={weight}"));
        }
        if flag("rejmaps") {
            w.push_str(" -rejmaps");
        } else if flag("rejmap") {
            w.push_str(" -rejmap");
        }
        if flag("overlap_norm") {
            w.push_str(" -overlap_norm");
        }
        let feather = get("feather");
        if !feather.is_empty() && feather != "0" {
            w.push_str(&format!(" -feather={feather}"));
        }
    }
    if !flag("bit16") {
        w.push_str(" -32b");
    }
    if flag("maximize") {
        w.push_str(" -maximize");
    }
    if flag("upscale") {
        w.push_str(" -upscale");
    }
    if flag("filter_incl") {
        w.push_str(" -filter-incl");
    }
    if command == "stackall_multi" {
        return format!("stackall {w}");
    }
    let seq = sequence.filter(|s| !s.is_empty()).unwrap_or_default();
    let mut line = format!("stack {seq} {w}");
    if let Some(out) = p.get("out").and_then(Value::as_str).filter(|o| !o.is_empty()) {
        line.push_str(&format!(" \"-out={out}\""));
    }
    line
}

fn exec_stackextended(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let seq = p.get("sequence").and_then(Value::as_str).ok_or_else(|| Error::param("stackextended", "missing sequence name"))?;
    let line = stack_line_from_form("stackextended", p, Some(seq));
    // The extended stack goes through the reference-verified stacking engine.
    let mut out = e.exec_line(&line)?;
    out.messages.insert(0, format!("stackextended: running `{line}`"));
    Ok(out)
}

// -------------------------------------------------------------------------- stackall_multi
// `stackall_multi [method words and flags of `stack`]`: every sequence of the working
// directory integrated by the reference stacking engine (`stackall` with the explicit
// flags; no part hidden behind GUI-only defaults).
fn parse_stackall_multi(args: &[String]) -> Result<Value> {
    parse_extended_args("stackall_multi", args, STACKALL_MULTI_OPTIONS, false)
}

fn exec_stackall_multi(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let line = stack_line_from_form("stackall_multi", p, None);
    // No fake success: a stacking failure aborts with the engine error, like the engine.
    let mut out = e.exec_line(&line)?;
    out.messages.insert(0, format!("stackall_multi: running `{line}` on every sequence of the working directory"));
    Ok(out)
}

// -------------------------------------------------------------------------- alignkombat
// `alignkombat <seq> [-trans=shift|similarity|affine|homography] [-2pass]`: A-Kombat pipeline =
// registration plus integration of the aligned sequence (real `register` + `stack` engines).
fn parse_alignkombat(args: &[String]) -> Result<Value> {
    let pos = positionals(args);
    if pos.len() != 1 {
        return Err(words::usage_err("alignkombat sequencename [-trans=shift|similarity|affine|homography] [-2pass]"));
    }
    reject_unknown(args, "alignkombat", &["-trans", "-2pass"])?;
    let mut trans = "shift";
    let mut twopass = false;
    for a in args {
        if let Some(v) = a.strip_prefix("-trans=") {
            match v {
                "shift" | "similarity" | "affine" | "homography" => trans = v,
                _ => return Err(Error::param("alignkombat", format!("Unknown transformation {v}"))),
            }
        } else if a == "-2pass" {
            twopass = true;
        }
    }
    Ok(json!({ "sequence": pos[0], "trans": trans, "twopass": twopass }))
}

fn exec_alignkombat(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let seq = p
        .get("sequence")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::param("sequence", "Sequence: no sequence name given."))?;
    let trans = p.get("trans").and_then(Value::as_str).unwrap_or("shift");
    let twopass = p.get("twopass").and_then(Value::as_bool).unwrap_or(false);
    let mut out = Outcome::default();
    let mut line = format!("register {seq} -transf={trans}");
    if twopass {
        line.push_str(" -2pass");
    }
    out.messages.push(format!("alignkombat: running `{line}`"));
    let r = e.exec_line(&line)?;
    out.messages.extend(r.messages);
    let stack_line = format!("stack {seq} rej s 3 3 -norm=addscale -32b");
    out.messages.push(format!("alignkombat: running `{stack_line}`"));
    let s = e.exec_line(&stack_line)?;
    out.messages.extend(s.messages);
    out.data = s.data;
    Ok(out)
}

// -------------------------------------------------------------------------- alignkombat
// -------------------------------------------------------------------------- planetarystacker
// `planetarystacker <seq>` (planetary stacking): the multipoint engine, driven with the settings
// a planetary or lunar capture needs. Every frame gets its own grid of alignment points, each of
// them searched locally, the shifts interpolated into a smooth field and the frames warped
// before they are added up. That is the same engine `mpp` runs; this command is its planet
// entry point, with planet defaults (planet alignment, warp engine, the best share of frames)
// and the options of the engine in the open. `-keep=` is the share of the best frames that enter
// the stack, ranked by the structure of the frame, which is what a lucky-imaging workflow needs
// from a 5,000 frame capture.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct PlanetParams {
    sequence: String,
    #[serde(default)]
    out: Option<String>,
    #[serde(default = "planet_align")]
    align: String,
    #[serde(default = "planet_engine")]
    engine: String,
    #[serde(default = "planet_debayer")]
    debayer: String,
    #[serde(default = "planet_keep")]
    keep: f64,
    #[serde(default = "planet_ap_size")]
    ap_size: i64,
    #[serde(default = "planet_ap_spacing")]
    ap_spacing: i64,
    #[serde(default = "planet_ap_min")]
    ap_min: f64,
    #[serde(default = "planet_disc_threshold")]
    disc_threshold: f64,
    #[serde(default)]
    center: bool,
    /// The sharpness measure of the lucky engine: `lapl` (Laplacian, "noise robust") or `classic`.
    #[serde(default = "planet_quality")]
    quality: String,
    /// The side of the box that smooths the frames before the Laplacian.
    #[serde(default = "planet_noise")]
    noise: i64,
    /// `-global`: the frames ranked over the whole frame, the default since the comparison with the
    /// reference stacker (kept for the lines written before).
    #[serde(default)]
    global: bool,
    /// `-local`: every alignment point takes its own best share. Measured against the reference
    /// stacker on solar and planetary captures it ranked worse than the whole frame, so it is an
    /// option now.
    #[serde(default)]
    local: bool,
    #[serde(default = "minus_one")]
    stack_frames: i64,
    #[serde(default)]
    ap_step: i64,
    #[serde(default = "planet_half_box")]
    half_box: i64,
    #[serde(default = "planet_search")]
    search_width: i64,
    #[serde(default = "planet_search_global")]
    search_global: i64,
    #[serde(default = "planet_structure")]
    min_structure: f64,
    #[serde(default = "planet_smooth")]
    shift_smooth: f64,
    #[serde(default = "planet_min_brightness")]
    min_brightness: i64,
    #[serde(default)]
    min_contrast: i64,
    #[serde(default)]
    skip_failed_aps: bool,
    #[serde(default)]
    no_normalize: bool,
    #[serde(default)]
    out_32b: bool,
    #[serde(default)]
    derot: bool,
    #[serde(default)]
    derot_cx: f64,
    #[serde(default)]
    derot_cy: f64,
    #[serde(default)]
    derot_r: f64,
    #[serde(default)]
    derot_pole: f64,
    #[serde(default)]
    derot_sublat: f64,
    #[serde(default)]
    derot_step: f64,
    #[serde(default)]
    derot_period: f64,
    #[serde(default)]
    derot_interval: f64,
    /// `-profile=`: `planet` (the defaults above) or `solar`, which starts from the surface
    /// alignment, the exact grid of the points and the four shares 5, 10, 20 and 40 percent.
    #[serde(default = "planet_profile")]
    profile: String,
    /// Where the alignment points go (lucky engine): `auto`, `disc`, `prominences`, `roi`.
    #[serde(default = "planet_select")]
    ap_select: String,
    /// The rectangle of `-ap-select=roi`: x, y, width, height in pixels of the frame.
    #[serde(default)]
    roi: String,
    /// The ring of `-ap-select=prominences` beyond the limb, a share of the radius of the disc.
    #[serde(default = "planet_prom_margin")]
    prom_margin: f64,
    /// The minimum brightness of a point of that ring, a share of the minimum on the disc.
    #[serde(default = "planet_prom_ratio")]
    prom_ratio: f64,
    /// The surface mode places the grid with the size and spacing given.
    #[serde(default)]
    exact_grid: bool,
    /// Several shares of the frames stacked from one analysis (`5,10,20,40`): one file each.
    #[serde(default)]
    keeps: String,
    /// The reference frame with the alignment points drawn over it, written to this file.
    #[serde(default)]
    ap_map: String,
    /// Only place the alignment points on the first frame and write their map: no stack.
    #[serde(default)]
    ap_only: bool,
}

fn planet_profile() -> String {
    "planet".into()
}
fn planet_select() -> String {
    "auto".into()
}
fn planet_prom_margin() -> f64 {
    0.15
}
fn planet_prom_ratio() -> f64 {
    0.25
}

fn planet_align() -> String {
    "planet".into()
}
fn planet_engine() -> String {
    "lucky".into()
}
fn planet_debayer() -> String {
    "lmmse".into()
}
fn planet_keep() -> f64 {
    20.0
}
fn planet_quality() -> String {
    "lapl".into()
}
fn planet_noise() -> i64 {
    6
}
fn planet_ap_size() -> i64 {
    48
}
fn planet_ap_spacing() -> i64 {
    28
}
fn planet_ap_min() -> f64 {
    30.0 / 255.0
}
fn planet_disc_threshold() -> f64 {
    0.05
}
fn minus_one() -> i64 {
    -1
}
fn planet_half_box() -> i64 {
    24
}
fn planet_search() -> i64 {
    14
}
fn planet_search_global() -> i64 {
    34
}
fn planet_structure() -> f64 {
    0.04
}
fn planet_smooth() -> f64 {
    2.5
}
fn planet_min_brightness() -> i64 {
    10
}

impl PlanetParams {
    /// The flags of the multipoint engine this settings stand for.
    fn to_mpp(&self) -> MppArgs {
        let mut a = MppArgs { seqname: self.sequence.clone(), ..MppArgs::default() };
        a.out = self.out.clone();
        a.align = Some(self.align.clone());
        a.engine = Some(if self.engine == "patch" { "patch".to_string() } else { "warp".to_string() });
        if self.debayer != "none" {
            a.debayer = Some(self.debayer.clone());
        }
        a.stack_percent = Some(self.keep.round().clamp(1.0, 100.0) as i32);
        if self.stack_frames >= 0 {
            a.stack_frames = Some(self.stack_frames as i32);
        }
        if self.ap_step > 0 {
            a.ap_step = Some(self.ap_step as i32);
        }
        a.half_box = Some(self.half_box as i32);
        a.search_width = Some(self.search_width as i32);
        a.search_global = Some(self.search_global as i32);
        a.min_structure = Some(self.min_structure);
        a.shift_smooth = Some(self.shift_smooth);
        a.min_brightness = Some(self.min_brightness as i32);
        a.min_contrast = Some(self.min_contrast as i32);
        a.skip_failed_aps = self.skip_failed_aps;
        a.no_normalize = self.no_normalize;
        a.out_32b = self.out_32b;
        a.derot = self.derot;
        a.derot_cx = (self.derot_cx > 0.0).then_some(self.derot_cx);
        a.derot_cy = (self.derot_cy > 0.0).then_some(self.derot_cy);
        a.derot_r = (self.derot_r > 0.0).then_some(self.derot_r);
        a.derot_pole = (self.derot_pole != 0.0).then_some(self.derot_pole);
        a.derot_sublat = (self.derot_sublat != 0.0).then_some(self.derot_sublat);
        a.derot_step = (self.derot_step != 0.0).then_some(self.derot_step);
        a.derot_period = (self.derot_period > 0.0).then_some(self.derot_period);
        a.derot_interval = (self.derot_interval > 0.0).then_some(self.derot_interval);
        a
    }
}

fn parse_planetarystacker(args: &[String]) -> Result<Value> {
    let pos = positionals(args);
    if pos.len() != 1 {
        return Err(words::usage_err(
            "planetarystacker sequencename [-out=file] [-keep=percent] [-stack-frames=N] [-align={planet|surface}] [-engine={lucky|warp|patch}] [-ap-size=N] [-ap-spacing=N] [-ap-min=F] [-disc-threshold=F] [-center] [-quality={lapl|classic}] [-noise=N] [-global|-local] [-debayer={none|bilinear|vng|ahd|amaze|dcb|hphd|igv|lmmse|rcd}] [-ap-step=N] [-half-box=N] [-search-width=N] [-search-global=N] [-min-structure=F] [-min-brightness=N] [-min-contrast=N] [-shift-smooth=F] [-skip-failed-aps] [-no-normalize] [-32b] [-derot ...] [-profile={planet|solar}] [-ap-select={auto|disc|prominences|roi}] [-roi=x,y,w,h] [-prom-margin=F] [-prom-ratio=F] [-exact-grid] [-keeps=5,10,20,40] [-ap-map=file] [-ap-only]",
        ));
    }
    let mut p = PlanetParams {
        sequence: pos[0].to_string(),
        out: None,
        align: planet_align(),
        engine: planet_engine(),
        debayer: planet_debayer(),
        keep: planet_keep(),
        ap_size: planet_ap_size(),
        ap_spacing: planet_ap_spacing(),
        ap_min: planet_ap_min(),
        disc_threshold: planet_disc_threshold(),
        center: false,
        quality: planet_quality(),
        noise: planet_noise(),
        global: false,
        local: false,
        stack_frames: minus_one(),
        ap_step: 0,
        half_box: planet_half_box(),
        search_width: planet_search(),
        search_global: planet_search_global(),
        min_structure: planet_structure(),
        shift_smooth: planet_smooth(),
        min_brightness: planet_min_brightness(),
        min_contrast: 0,
        skip_failed_aps: false,
        no_normalize: false,
        out_32b: false,
        derot: false,
        derot_cx: 0.0,
        derot_cy: 0.0,
        derot_r: 0.0,
        derot_pole: 0.0,
        derot_sublat: 0.0,
        derot_step: 0.0,
        derot_period: 0.0,
        derot_interval: 0.0,
        profile: planet_profile(),
        ap_select: planet_select(),
        roi: String::new(),
        prom_margin: planet_prom_margin(),
        prom_ratio: planet_prom_ratio(),
        exact_grid: false,
        keeps: String::new(),
        ap_map: String::new(),
        ap_only: false,
    };
    // The solar profile sets its defaults first: the options of the line come after it.
    if let Some(v) = args.iter().find_map(|a| a.strip_prefix("-profile=")) {
        match v {
            "planet" => {}
            "solar" => {
                p.profile = "solar".into();
                p.align = "surface".into();
                p.exact_grid = true;
                p.keeps = SOLAR_KEEPS.into();
            }
            _ => return Err(Error::param("-profile", format!("Unknown argument to -profile={v}, aborting."))),
        }
    }
    let num = |a: &str, key: &str| -> Result<f64> {
        a.strip_prefix(key)
            .and_then(|v| v.parse::<f64>().ok())
            .ok_or_else(|| Error::param(key, format!("Invalid argument to {a}, aborting.")))
    };
    for a in args {
        if !a.starts_with('-') {
            continue;
        }
        if let Some(v) = a.strip_prefix("-out=") {
            p.out = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-keep=").or_else(|| a.strip_prefix("-pct=")) {
            let n: f64 = v.parse().map_err(|_| Error::param("-keep", format!("Invalid argument to {a}, aborting.")))?;
            if !(0.1..=100.0).contains(&n) {
                return Err(Error::param("-keep", "-keep must run from 0.1 to 100"));
            }
            p.keep = n;
        } else if a.starts_with("-stack-frames=") {
            p.stack_frames = num(a, "-stack-frames=")? as i64;
        } else if let Some(v) = a.strip_prefix("-align=") {
            match v {
                "planet" | "surface" => p.align = v.to_string(),
                _ => return Err(Error::param("-align", format!("Unknown argument to {a}, aborting."))),
            }
        } else if let Some(v) = a.strip_prefix("-engine=") {
            match v {
                "lucky" | "warp" | "patch" => p.engine = v.to_string(),
                _ => return Err(Error::param("-engine", format!("Unknown argument to {a}, aborting."))),
            }
        } else if let Some(v) = a.strip_prefix("-debayer=") {
            match v {
                "none" | "bilinear" | "vng" | "ahd" | "amaze" | "dcb" | "hphd" | "igv" | "lmmse" | "rcd" | "cfa" => {
                    p.debayer = v.to_string()
                }
                _ => return Err(Error::param("-debayer", format!("Unknown argument to {a}, aborting."))),
            }
        } else if a.starts_with("-ap-size=") {
            p.ap_size = num(a, "-ap-size=")? as i64;
            if !(16..=256).contains(&p.ap_size) {
                return Err(Error::param("-ap-size", "-ap-size must run from 16 to 256"));
            }
        } else if a.starts_with("-ap-spacing=") {
            p.ap_spacing = num(a, "-ap-spacing=")? as i64;
            if !(4..=4096).contains(&p.ap_spacing) {
                return Err(Error::param("-ap-spacing", "-ap-spacing must run from 4 to 4096"));
            }
        } else if a.starts_with("-ap-min=") {
            p.ap_min = num(a, "-ap-min=")?;
        } else if a.starts_with("-disc-threshold=") {
            p.disc_threshold = num(a, "-disc-threshold=")?;
        } else if a == "-center" {
            p.center = true;
        } else if let Some(v) = a.strip_prefix("-quality=") {
            match v {
                "lapl" | "classic" => p.quality = v.to_string(),
                _ => return Err(Error::param("-quality", format!("Unknown argument to {a}, aborting."))),
            }
        } else if a.starts_with("-noise=") {
            p.noise = num(a, "-noise=")? as i64;
            if !(1..=32).contains(&p.noise) {
                return Err(Error::param("-noise", "-noise must run from 1 to 32"));
            }
        } else if a == "-global" {
            p.global = true;
        } else if a == "-local" {
            p.local = true;
        } else if a.starts_with("-ap-step=") {
            p.ap_step = num(a, "-ap-step=")? as i64;
        } else if a.starts_with("-half-box=") {
            p.half_box = num(a, "-half-box=")? as i64;
        } else if a.starts_with("-search-width=") {
            p.search_width = num(a, "-search-width=")? as i64;
        } else if a.starts_with("-search-global=") {
            p.search_global = num(a, "-search-global=")? as i64;
        } else if a.starts_with("-min-structure=") {
            p.min_structure = num(a, "-min-structure=")?;
        } else if a.starts_with("-shift-smooth=") {
            p.shift_smooth = num(a, "-shift-smooth=")?;
        } else if a.starts_with("-min-brightness=") {
            p.min_brightness = num(a, "-min-brightness=")? as i64;
        } else if a.starts_with("-min-contrast=") {
            p.min_contrast = num(a, "-min-contrast=")? as i64;
        } else if a == "-skip-failed-aps" {
            p.skip_failed_aps = true;
        } else if a == "-no-normalize" {
            p.no_normalize = true;
        } else if a == "-32b" {
            p.out_32b = true;
        } else if a == "-derot" {
            p.derot = true;
        } else if a.starts_with("-derot-cx=") {
            p.derot_cx = num(a, "-derot-cx=")?;
        } else if a.starts_with("-derot-cy=") {
            p.derot_cy = num(a, "-derot-cy=")?;
        } else if a.starts_with("-derot-r=") {
            p.derot_r = num(a, "-derot-r=")?;
        } else if a.starts_with("-derot-pole=") {
            p.derot_pole = num(a, "-derot-pole=")?;
        } else if a.starts_with("-derot-sublat=") {
            p.derot_sublat = num(a, "-derot-sublat=")?;
        } else if a.starts_with("-derot-step=") {
            p.derot_step = num(a, "-derot-step=")?;
        } else if a.starts_with("-derot-period=") {
            p.derot_period = num(a, "-derot-period=")?;
        } else if a.starts_with("-derot-interval=") {
            p.derot_interval = num(a, "-derot-interval=")?;
        } else if a.starts_with("-profile=") {
            // read before the other options
        } else if let Some(v) = a.strip_prefix("-ap-select=") {
            match v {
                "auto" | "disc" | "prominences" | "roi" => p.ap_select = v.to_string(),
                _ => return Err(Error::param("-ap-select", format!("Unknown argument to {a}, aborting."))),
            }
        } else if let Some(v) = a.strip_prefix("-roi=") {
            roi_of(v)?;
            p.roi = v.to_string();
        } else if a.starts_with("-prom-margin=") {
            p.prom_margin = num(a, "-prom-margin=")?;
            if !(0.0..=2.0).contains(&p.prom_margin) {
                return Err(Error::param("-prom-margin", "-prom-margin must run from 0 to 2"));
            }
        } else if a.starts_with("-prom-ratio=") {
            p.prom_ratio = num(a, "-prom-ratio=")?;
            if !(0.0..=1.0).contains(&p.prom_ratio) {
                return Err(Error::param("-prom-ratio", "-prom-ratio must run from 0 to 1"));
            }
        } else if a == "-exact-grid" {
            p.exact_grid = true;
        } else if let Some(v) = a.strip_prefix("-keeps=") {
            keeps_of(v)?;
            p.keeps = v.to_string();
        } else if let Some(v) = a.strip_prefix("-ap-map=") {
            p.ap_map = v.to_string();
        } else if a == "-ap-only" {
            p.ap_only = true;
        } else {
            return Err(Error::param("planetarystacker", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if args.iter().any(|a| a.starts_with("-keep=") || a.starts_with("-pct=")) && !args.iter().any(|a| a.starts_with("-keeps=")) {
        p.keeps.clear();
    }
    if p.ap_select == "roi" && p.roi.is_empty() {
        return Err(Error::param("-roi", "-ap-select=roi needs the rectangle: -roi=x,y,width,height"));
    }
    ser(&p)
}

/// The four shares of the frames of the solar profile, percent.
const SOLAR_KEEPS: &str = "5,10,20,40";

/// The rectangle of `-roi=x,y,w,h`.
fn roi_of(v: &str) -> Result<(usize, usize, usize, usize)> {
    let n: Vec<usize> = v.split(',').map(|s| s.trim().parse::<usize>()).collect::<std::result::Result<_, _>>().map_err(|_| {
        Error::param("-roi", format!("Invalid argument to -roi={v}: four whole numbers x,y,width,height"))
    })?;
    match n[..] {
        [x, y, w, h] if w >= 16 && h >= 16 => Ok((x, y, w, h)),
        _ => Err(Error::param("-roi", format!("Invalid argument to -roi={v}: x,y,width,height, 16 pixels wide and high at least"))),
    }
}

/// The shares of `-keeps=5,10,20,40`, percent.
fn keeps_of(v: &str) -> Result<Vec<f64>> {
    let k: Vec<f64> = v.split(',').map(|s| s.trim().parse::<f64>()).collect::<std::result::Result<_, _>>().map_err(|_| {
        Error::param("-keeps", format!("Invalid argument to -keeps={v}: percentages separated by commas"))
    })?;
    if k.is_empty() || k.iter().any(|p| !(0.1..=100.0).contains(p)) {
        return Err(Error::param("-keeps", "every share of -keeps must run from 0.1 to 100"));
    }
    Ok(k)
}

fn exec_planetarystacker(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: PlanetParams = de(v)?;
    if p.engine == "lucky" {
        // An option the lucky engine has no use for must not be dropped silently.
        let foreign = p.derot
            || p.ap_step != 0
            || p.stack_frames >= 0
            || p.half_box != planet_half_box()
            || p.search_width != planet_search()
            || p.search_global != planet_search_global()
            || p.min_structure != planet_structure()
            || p.shift_smooth != planet_smooth()
            || p.min_brightness != planet_min_brightness()
            || p.min_contrast != 0
            || p.skip_failed_aps
            || p.no_normalize;
        if foreign {
            return Err(Error::param("-engine", "this option belongs to the multipoint engine: add -engine=warp or -engine=patch"));
        }
        return run_lucky(e, &p);
    }
    if p.quality != planet_quality() || p.noise != planet_noise() || p.global || p.local {
        return Err(Error::param("-engine", "-quality, -noise, -global and -local belong to the lucky engine: drop -engine or set -engine=lucky"));
    }
    if p.ap_select != planet_select() || !p.keeps.is_empty() || !p.ap_map.is_empty() || p.ap_only || p.exact_grid || p.profile == "solar" {
        return Err(Error::param(
            "-engine",
            "-profile=solar, -ap-select, -keeps, -ap-map, -ap-only and -exact-grid belong to the lucky engine: drop -engine or set -engine=lucky",
        ));
    }
    let args = p.to_mpp();
    super::mpp::run_mpp_with(e, &args, "planetarystacker")
}

/// One frame of a SER capture as the lucky engine reads it: in the orientation of the capture, demosaiced by
/// the bilinear kernel and scaled to `[0, 1]`.
fn ser_frame(
    path: &std::path::Path,
    span: (u64, usize),
    head: (usize, usize, astrot_io::ser::SerColor, f32),
    swap: bool,
    debayer: &str,
) -> std::result::Result<astrot_register::planet::Frame, String> {
    ser_frame_part(path, span, head, swap, debayer, None)
}

/// [`ser_frame`] of the rectangle `part` of the frame only (its corner even, so a mosaic keeps
/// its pattern): the demosaic of a planet's box instead of the whole capture.
fn ser_frame_part(
    path: &std::path::Path,
    span: (u64, usize),
    head: (usize, usize, astrot_io::ser::SerColor, f32),
    swap: bool,
    debayer: &str,
    part: Option<astrot_register::planet::Rect>,
) -> std::result::Result<astrot_register::planet::Frame, String> {
    use astrot_cv::ocv::{BayerCode, mpp_bayer_to_rgb_u16};
    use astrot_io::ser::SerColor;
    use std::io::{Read, Seek, SeekFrom};
    let (w, h, color, scale) = head;
    let mut file = std::fs::File::open(path).map_err(|err| err.to_string())?;
    file.seek(SeekFrom::Start(span.0)).map_err(|err| err.to_string())?;
    let mut raw = vec![0u8; span.1];
    file.read_exact(&mut raw).map_err(|err| err.to_string())?;
    let cn = color.planes();
    let mut words: Vec<u16> = if span.1 == w * h * cn {
        crate::parx::map_collect(&raw[..], |&b| u16::from(b))
    } else if swap {
        raw.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect()
    } else {
        raw.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect()
    };
    // The rows of a SER frame run from the top of the picture: they are kept in that order, so the
    // stack shows the capture as the camera framed it (the reference stackers do the same).
    if cn == 3 && matches!(color, SerColor::Bgr) {
        crate::parx::chunks_exact_mut(&mut (words)[..], 3, |p| {
            p.swap(0, 2);
        });
    }
    let (w, h, words) = match part {
        Some(r) if r.w > 0 && r.h > 0 && r.x0 + r.w <= w && r.y0 + r.h <= h => {
            let mut cut = Vec::with_capacity(r.w * r.h * cn);
            for y in r.y0..r.y0 + r.h {
                cut.extend_from_slice(&words[(y * w + r.x0) * cn..(y * w + r.x0 + r.w) * cn]);
            }
            (r.w, r.h, cut)
        }
        _ => (w, h, words),
    };
    // The codes of the fast demosaic: `Rggb` and `Bggr` name the mosaic as it is in memory,
    // `Gbrg` stands for `G R / B G` and `Grbg` for `G B / R G` (the OpenCV conversions).
    let code = match color {
        SerColor::BayerRggb => Some(BayerCode::Rggb),
        SerColor::BayerBggr => Some(BayerCode::Bggr),
        SerColor::BayerGbrg => Some(BayerCode::Grbg),
        SerColor::BayerGrbg => Some(BayerCode::Gbrg),
        _ => None,
    };
    let method = match debayer {
        "vng" => Some(astrot_demosaic::Method::Vng),
        "ahd" => Some(astrot_demosaic::Method::Ahd),
        "amaze" => Some(astrot_demosaic::Method::Amaze),
        "dcb" => Some(astrot_demosaic::Method::Dcb),
        "hphd" => Some(astrot_demosaic::Method::Hphd),
        "igv" => Some(astrot_demosaic::Method::Igv),
        "lmmse" => Some(astrot_demosaic::Method::Lmmse),
        "rcd" => Some(astrot_demosaic::Method::Rcd),
        _ => None,
    };
    if let (Some(_), "cfa") = (code, debayer) {
        // The samples of the sensor as they are: the local stack places each one in its colour.
        let data = crate::parx::map_collect(&words[..], |&v| f32::from(v) / scale);
        return Ok(astrot_register::planet::Frame { width: w, height: h, channels: 1, data });
    }
    if let (Some(code), Some(method)) = (code, method) {
        // The codes of the fast demosaic follow the OpenCV conversions: the two that start on red
        // or blue name the mosaic as it is in memory, the two that start on green name the
        // other green-first mosaic (`Gbrg` is `G R / B G` in memory, `Grbg` is `G B / R G`).
        let pattern = match code {
            BayerCode::Rggb => "RGGB",
            BayerCode::Bggr => "BGGR",
            BayerCode::Gbrg => "GRBG",
            BayerCode::Grbg => "GBRG",
        };
        let raw: Vec<f32> = crate::parx::map_collect(&words[..], |&v| f32::from(v) / scale);
        let rgb = astrot_demosaic::demosaic_plan(method, w, h, &raw, pattern, 1.0).map_err(|err| err.to_string())?;
        let data = crate::parx::collect_range(w * h * 3, |o| {
            let (i, c) = (o / 3, o % 3);
            match c {
                0 => rgb.red[i],
                1 => rgb.green[i],
                _ => rgb.blue[i],
            }
            .clamp(0.0, 1.0)
        });
        return Ok(astrot_register::planet::Frame { width: w, height: h, channels: 3, data });
    }
    let (channels, samples) = match code {
        Some(code) => (3, mpp_bayer_to_rgb_u16(&words, w, h, code)),
        None => (cn, words),
    };
    Ok(astrot_register::planet::Frame {
        width: w,
        height: h,
        channels,
        data: crate::parx::map_collect(&samples[..], |&v| f32::from(v) / scale),
    })
}

/// Whether the words of a capture are stored big endian, judged on the samples: the low byte of
/// a correct reading is the richer one, then the depth declared by the header decides.
fn ser_words_swapped(raw: &[u8], depth_bits: i32) -> bool {
    let words: Vec<u16> = raw.chunks_exact(2).take(200_000).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    if words.len() < 2048 {
        return false;
    }
    let distinct = |low: &dyn Fn(u16) -> u8| {
        let mut seen = [false; 256];
        for w in &words {
            seen[low(*w) as usize] = true;
        }
        seen.iter().filter(|v| **v).count() as i64
    };
    let (ua, ub) = (distinct(&|w| (w & 0xFF) as u8), distinct(&|w| (w >> 8) as u8));
    if ua >= ub + 32 {
        return false;
    }
    if ub >= ua + 32 {
        return true;
    }
    if depth_bits > 8 && depth_bits < 16 {
        let top = |swap: bool| {
            let mut v: Vec<f64> = crate::parx::map_collect(&words[..], |w| f64::from(if swap { w.swap_bytes() } else { *w }));
            crate::parx::sort_total64(&mut v[..]);
            let pos = 0.999 * (v.len() - 1) as f64;
            let lo = pos.floor() as usize;
            v[lo] + (pos - pos.floor()) * (v[(lo + 1).min(v.len() - 1)] - v[lo])
        };
        let maxv = f64::from((1i32 << depth_bits) - 1);
        let (da, db) = ((top(false) - maxv).abs(), (top(true) - maxv).abs());
        return db < da;
    }
    false
}

/// `planetarystacker -engine=lucky`: analysis and stack of the frames of a capture.
fn run_lucky(e: &mut Engine, p: &PlanetParams) -> Result<Outcome> {
    use astrot_register::planet::{self, Frame, PlanetConfig};
    let seq = super::sequence::load_sequence(e, &p.sequence)?;
    let n = seq.number.max(0) as usize;
    let started = std::time::Instant::now();
    let cfg = PlanetConfig {
        keep_percent: p.keep,
        ap_size: p.ap_size.max(16) as usize,
        ap_spacing: p.ap_spacing.max(4) as usize,
        ap_min_mean: p.ap_min as f32,
        surface: p.align == "surface",
        disc_threshold: p.disc_threshold as f32,
        center_on_planet: p.center,
        quality: if p.quality == "classic" { planet::QualityMode::Saspro } else { planet::QualityMode::Laplace(p.noise.max(1) as usize) },
        local: p.local && !p.global,
        cfa: None,
        select: match p.ap_select.as_str() {
            "disc" => planet::ApSelect::Disc,
            "prominences" => planet::ApSelect::Prominences { margin: p.prom_margin as f32, ratio: p.prom_ratio as f32 },
            "roi" => {
                let (x, y, w, h) = roi_of(&p.roi)?;
                planet::ApSelect::Roi { x, y, w, h }
            }
            _ => planet::ApSelect::Auto,
        },
        exact_grid: p.exact_grid,
    };
    // One analysis, then a stack for every share: the solar profile compares 5, 10, 20 and 40
    // percent of the same capture.
    let keeps: Vec<f64> = if p.keeps.is_empty() { vec![p.keep] } else { keeps_of(&p.keeps)? };
    let log = |line: &str| {
        if astrot_core::live::active() {
            astrot_core::live::log(line);
        }
    };
    let threads = e.threads.or_else(|| std::thread::available_parallelism().ok().map(std::num::NonZero::get)).unwrap_or(1);
    let pool =
        rayon::ThreadPoolBuilder::new().num_threads(threads).build().map_err(|err| Error::param("planetarystacker", err.to_string()))?;
    let included: Vec<bool> = crate::parx::collect_range(n, |i| seq.imgparam[i].incl);
    let selection = (!included.iter().all(|v| *v)).then_some(included.as_slice());
    // The analysis reads every frame through the fast demosaic; the frames that enter the stack
    // go through the method of `-debayer`, which keeps the finest detail.
    type FrameFn<'a> = dyn Fn(usize) -> std::result::Result<Frame, String> + Sync + 'a;
    type PartFn<'a> = dyn Fn(usize, planet::Rect) -> std::result::Result<Frame, String> + Sync + 'a;
    let run = |cfg: &PlanetConfig, frame: &FrameFn, stacked: &FrameFn, part: &PartFn| {
        pool.install(|| {
            if p.ap_only {
                // the points on the first frame, as the analysis places them, and no stack
                let reference = frame(0)?;
                let m = planet::to_mono(&reference);
                let (ap_centers, _) = planet::alignment_points(&m, reference.width, reference.height, cfg);
                let analysis = planet::Analysis {
                    quality: Vec::new(),
                    dx: Vec::new(),
                    dy: Vec::new(),
                    conf: Vec::new(),
                    order: vec![0],
                    reference,
                    ap_centers,
                    local_quality: Vec::new(),
                };
                return Ok::<_, String>((Vec::new(), analysis, started.elapsed().as_secs_f64()));
            }
            let analysis = planet::analyze(n, &frame, cfg, &log)?;
            let analysed = started.elapsed().as_secs_f64();
            let mut stacks = Vec::with_capacity(keeps.len());
            for &keep in &keeps {
                let cfg = PlanetConfig { keep_percent: keep, ..cfg.clone() };
                let (image, kept) = if cfg.local && !analysis.ap_centers.is_empty() && analysis.local_quality.len() == n {
                    planet::stack_local(n, &frame, &part, &cfg, &analysis, selection, &log)?
                } else {
                    planet::stack(n, &stacked, &cfg, &analysis, selection, &log)?
                };
                stacks.push((keep, image, kept));
            }
            Ok::<_, String>((stacks, analysis, analysed))
        })
    };
    let outcome = if seq.seq_type == astrot_seq::SeqType::Ser {
        use std::io::{Read, Seek, SeekFrom};
        let path = seq.ser_file_path();
        let reader = astrot_io::ser::SerReader::open(&path)?;
        let head = reader.header().clone();
        let span0 = reader.frame_span(0);
        let (w, h) = (head.width, head.height);
        // 10, 12 or 14 bit samples in words are scaled to the depth the header declares.
        let depth_bits = head.bits;
        let mut f = std::fs::File::open(&path).map_err(|err| Error::io(&path, err))?;
        let bytes_per_sample = span0.1 / (w * h * head.color.planes()).max(1);
        let scale = if bytes_per_sample == 1 {
            255.0
        } else if depth_bits > 8 && depth_bits < 16 {
            ((1i64 << depth_bits) - 1) as f32
        } else {
            65535.0
        };
        let swap = bytes_per_sample == 2 && {
            f.seek(SeekFrom::Start(span0.0)).map_err(|err| Error::io(&path, err))?;
            let mut raw = vec![0u8; span0.1];
            f.read_exact(&mut raw).map_err(|err| Error::io(&path, err))?;
            ser_words_swapped(&raw, depth_bits)
        };
        let frame = |i: usize| ser_frame(&path, reader.frame_span(i), (w, h, head.color, scale), swap, "bilinear");
        // `-debayer=cfa`: the region of the points stacks the samples of the sensor in their
        // colour (the mosaic of the file as it is); the rest of the picture
        // goes through the fast demosaic.
        use astrot_io::ser::SerColor;
        let cfa = match (p.debayer.as_str(), head.color) {
            ("cfa", SerColor::BayerRggb) => Some([0, 1, 1, 2]),
            ("cfa", SerColor::BayerBggr) => Some([2, 1, 1, 0]),
            ("cfa", SerColor::BayerGrbg) => Some([1, 0, 2, 1]),
            ("cfa", SerColor::BayerGbrg) => Some([1, 2, 0, 1]),
            _ => None,
        };
        let whole = if p.debayer == "cfa" { "bilinear" } else { p.debayer.as_str() };
        let stacked = |i: usize| ser_frame(&path, reader.frame_span(i), (w, h, head.color, scale), swap, whole);
        let region = if cfa.is_some() { "cfa" } else { whole };
        let part =
            |i: usize, r: planet::Rect| ser_frame_part(&path, reader.frame_span(i), (w, h, head.color, scale), swap, region, Some(r));
        let cfg = PlanetConfig { cfa, ..cfg.clone() };
        run(&cfg, &frame, &stacked, &part)
    } else {
        let frame = |i: usize| -> std::result::Result<Frame, String> {
            let img = seq.load_image(i).map_err(|err| err.to_string())?;
            let (w, h, c) = (img.width(), img.height(), img.channels());
            let flat = img.to_interleaved();
            let mut data = Vec::with_capacity(flat.len());
            // the frames of a sequence are stored from the bottom row up
            for y in (0..h).rev() {
                data.extend_from_slice(&flat[y * w * c..(y + 1) * w * c]);
            }
            Ok(Frame { width: w, height: h, channels: c, data })
        };
        let part = |i: usize, r: planet::Rect| -> std::result::Result<Frame, String> { Ok(planet::crop_frame(&frame(i)?, r)) };
        run(&cfg, &frame, &frame, &part)
    };
    let (stacks, analysis, analysed) = outcome.map_err(|err| Error::param("planetarystacker", err))?;
    let total = started.elapsed().as_secs_f64();
    let format = if p.out_32b || e.save_format == astrot_core::SampleFormat::F32 {
        astrot_core::SampleFormat::F32
    } else {
        astrot_core::SampleFormat::U16
    };
    let mut messages = Vec::new();
    let mut outputs = Vec::new();
    if p.ap_only {
        messages.push(format!("planetarystacker: {} alignment points on the first frame", analysis.ap_centers.len()));
    } else {
        messages.push(format!(
            "planetarystacker: {n} frames, reference {}, {} alignment points",
            analysis.order[0] + 1,
            analysis.ap_centers.len()
        ));
    }
    let mut base = p.out.clone().unwrap_or_else(|| format!("{}_stacked", seq.name));
    if std::path::Path::new(&base).extension().is_none() {
        base = format!("{base}.{}", e.fits_ext);
    }
    for (keep, image, kept) in &stacks {
        // Row 0 of the stack is the top of the view: the file holds the bottom row first.
        let (w, h, c) = (image.width, image.height, image.channels);
        let mut rows = Vec::with_capacity(image.data.len());
        for y in (0..h).rev() {
            rows.extend_from_slice(&image.data[y * w * c..(y + 1) * w * c]);
        }
        let img = astrot_core::Image::from_interleaved(w, h, c, &rows)
            .map_err(|err| Error::param("planetarystacker", format!("invalid stacked image: {err}")))?;
        // several shares: one file each, the share in its name
        let out_path = if stacks.len() > 1 { share_path(&base, *keep) } else { base.clone() };
        let target = e.cwd.join(&out_path);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|err| Error::io(dir, err))?;
        }
        astrot_fits::write_image(&target, &img, format)?;
        if stacks.len() > 1 {
            messages.push(format!("planetarystacker: {keep}% - {kept} frames stacked"));
        } else {
            messages.push(format!("planetarystacker: {kept} frames stacked, analysis {analysed:.2} s, total {total:.2} s"));
        }
        messages.push(format!("planetarystacker: stacked image saved to {out_path} ({w}x{h})"));
        outputs.push(out_path);
    }
    if stacks.len() > 1 {
        messages.push(format!("planetarystacker: analysis {analysed:.2} s, total {total:.2} s"));
    }
    let map = if !p.ap_map.is_empty() {
        Some(if std::path::Path::new(&p.ap_map).extension().is_none() { format!("{}.{}", p.ap_map, e.fits_ext) } else { p.ap_map.clone() })
    } else {
        p.ap_only.then(|| format!("{}_aps.{}", seq.name, e.fits_ext))
    };
    if let Some(map) = &map {
        let size = if p.align == "surface" && !p.exact_grid { p.ap_size.max(64) } else { p.ap_size } as usize;
        let roi = if p.ap_select == "roi" { Some(roi_of(&p.roi)?) } else { None };
        let img = ap_map_image(&analysis.reference, &analysis.ap_centers, size.max(16), roi)?;
        let target = e.cwd.join(map);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|err| Error::io(dir, err))?;
        }
        astrot_fits::write_image(&target, &img, astrot_core::SampleFormat::U16)?;
        messages.push(format!("planetarystacker: map of the {} alignment points saved to {map}", analysis.ap_centers.len()));
    }
    let data = (!stacks.is_empty() && stacks.len() > 1 || map.is_some()).then(|| {
        serde_json::json!({
            "outputs": outputs,
            "ap_map": map,
            "ap_count": analysis.ap_centers.len(),
        })
    });
    Ok(Outcome { messages, data })
}

/// The file of one share of several: `name_5pct.fit`.
fn share_path(base: &str, keep: f64) -> String {
    let path = std::path::Path::new(base);
    let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = base.strip_suffix(&format!(".{ext}")).unwrap_or(base);
    let share = if keep.fract() == 0.0 { format!("{}", keep as i64) } else { format!("{keep}") };
    format!("{stem}_{share}pct.{ext}")
}

/// The reference frame in grey with the windows of the alignment points drawn in green and the
/// rectangle of the selection in red, as an RGB image (the bottom row first, as FITS stores it).
fn ap_map_image(
    reference: &astrot_register::planet::Frame,
    points: &[(usize, usize)],
    size: usize,
    roi: Option<(usize, usize, usize, usize)>,
) -> Result<astrot_core::Image> {
    let (w, h) = (reference.width, reference.height);
    let m = astrot_register::planet::to_mono(reference);
    let mut planes = [m.clone(), m.clone(), m];
    fn put(planes: &mut [Vec<f32>; 3], w: usize, h: usize, x: usize, y: usize, rgb: [f32; 3]) {
        if x < w && y < h {
            for (c, v) in rgb.iter().enumerate() {
                planes[c][y * w + x] = *v;
            }
        }
    }
    let rect = |planes: &mut [Vec<f32>; 3], x0: usize, y0: usize, x1: usize, y1: usize, rgb: [f32; 3]| {
        for x in x0..=x1 {
            put(planes, w, h, x, y0, rgb);
            put(planes, w, h, x, y1, rgb);
        }
        for y in y0..=y1 {
            put(planes, w, h, x0, y, rgb);
            put(planes, w, h, x1, y, rgb);
        }
    };
    let half = size / 2;
    for &(cx, cy) in points {
        let (x0, y0) = (cx.saturating_sub(half), cy.saturating_sub(half));
        rect(&mut planes, x0, y0, (x0 + size).saturating_sub(1), (y0 + size).saturating_sub(1), [0.2, 1.0, 0.2]);
        put(&mut planes, w, h, cx, cy, [0.2, 1.0, 0.2]);
    }
    if let Some((x, y, rw, rh)) = roi {
        rect(&mut planes, x, y, (x + rw).saturating_sub(1), (y + rh).saturating_sub(1), [1.0, 0.2, 0.2]);
    }
    // the rows of the frame run from the top: the file holds the bottom row first
    let flip = |p: &Vec<f32>| -> Vec<f32> { (0..h).rev().flat_map(|y| p[y * w..(y + 1) * w].iter().copied()).collect() };
    let data: Vec<f32> = planes.iter().flat_map(flip).collect();
    astrot_core::Image::from_planar(w, h, 3, data).map_err(|err| Error::param("planetarystacker", format!("invalid map: {err}")))
}

// -------------------------------------------------------------------------- stackingsuite
// `stackingsuite <seq> [-mode=deepsky|planetary|lunar]`: mode-aware stacking pipeline that
// selects the engine settings that best fit the data class and runs the verified engines.
fn parse_stackingsuite(args: &[String]) -> Result<Value> {
    let pos = positionals(args);
    if pos.len() != 1 {
        return Err(words::usage_err("stackingsuite sequencename [-mode=deepsky|planetary|lunar] [-out=file]"));
    }
    reject_unknown(args, "stackingsuite", &["-mode", "-out"])?;
    let mut mode = "deepsky";
    for a in args {
        if let Some(v) = a.strip_prefix("-mode=") {
            match v {
                "deepsky" | "planetary" | "lunar" => mode = v,
                _ => return Err(Error::param("stackingsuite", format!("Unknown mode {v}"))),
            }
        }
    }
    let out = args.iter().find_map(|a| a.strip_prefix("-out=")).map(|v| json!(v)).unwrap_or(Value::Null);
    Ok(json!({ "sequence": pos[0], "mode": mode, "out": out }))
}

fn exec_stackingsuite(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let seqname = p_str(v, "sequence").ok_or_else(|| Error::param("stackingsuite", "missing sequence name"))?;
    let mode = p_str(v, "mode").unwrap_or_else(|| "deepsky".into());
    let name_out = p_str(v, "out");
    if mode == "planetary" || mode == "lunar" {
        // The planet and the Moon are stacked by the multipoint engine: one grid of alignment
        // points per frame, local search, the best share of frames. A whole disc is registered
        // against itself (`planet`), a surface against its own detail (`surface`).
        let planet = PlanetParams {
            sequence: seqname,
            out: name_out,
            align: if mode == "lunar" { "surface".into() } else { "planet".into() },
            engine: "warp".into(),
            debayer: planet_debayer(),
            keep: if mode == "lunar" { 100.0 } else { 50.0 },
            ap_size: planet_ap_size(),
            ap_spacing: planet_ap_spacing(),
            ap_min: planet_ap_min(),
            disc_threshold: planet_disc_threshold(),
            center: false,
            quality: planet_quality(),
            noise: planet_noise(),
            global: false,
            local: false,
            stack_frames: -1,
            ap_step: 0,
            half_box: if mode == "lunar" { 32 } else { planet_half_box() },
            search_width: planet_search(),
            search_global: planet_search_global(),
            min_structure: planet_structure(),
            shift_smooth: planet_smooth(),
            min_brightness: planet_min_brightness(),
            min_contrast: 0,
            skip_failed_aps: true,
            no_normalize: mode == "lunar",
            out_32b: true,
            derot: false,
            derot_cx: 0.0,
            derot_cy: 0.0,
            derot_r: 0.0,
            derot_pole: 0.0,
            derot_sublat: 0.0,
            derot_step: 0.0,
            derot_period: 0.0,
            derot_interval: 0.0,
            profile: planet_profile(),
            ap_select: planet_select(),
            roi: String::new(),
            prom_margin: planet_prom_margin(),
            prom_ratio: planet_prom_ratio(),
            exact_grid: false,
            keeps: String::new(),
            ap_map: String::new(),
            ap_only: false,
        };
        let mut out = super::mpp::run_mpp_with(e, &planet.to_mpp(), &format!("stackingsuite ({mode})"))?;
        out.messages.insert(0, format!("stackingsuite ({mode}): multipoint registration and stacking"));
        return Ok(out);
    }
    let mut out = Outcome::default();
    // Deep sky: registration first, integration with the rejection and the weighting the deep
    // sky workflows drive them with.
    let seqname = p_str(v, "sequence").ok_or_else(|| Error::param("stackingsuite", "missing sequence name"))?;
    let reg_line = format!("register {seqname}");
    out.messages.push(format!("stackingsuite ({mode}): running `{reg_line}`"));
    let r = e.exec_line(&reg_line)?;
    out.messages.extend(r.messages);
    let mut stack_line = format!("stack {seqname} rej w 3 3 -norm=addscale -weight=noise -32b");
    if let Some(navigate) = p_str(v, "out") {
        stack_line.push_str(&format!(" \"-out={navigate}\""));
    }
    out.messages.push(format!("stackingsuite ({mode}): running `{stack_line}`"));
    let s = e.exec_line(&stack_line)?;
    out.messages.extend(s.messages);
    out.data = s.data;
    Ok(out)
}

// -------------------------------------------------------------------------- helpbrowser
// `helpbrowser [topic]`: the engine documentation browser. Writes a self-contained HTML page
// listing every registered command (name, usage, summary), grouped by origin; when a topic is
// given only the commands whose name or summary contains it are listed.
fn parse_helpbrowser(args: &[String]) -> Result<Value> {
    let mut topic = "";
    for a in args {
        if a.starts_with('-') {
            return Err(Error::param("helpbrowser", format!("Unknown parameter {a}, aborting.")));
        }
        topic = a;
    }
    Ok(json!({ "topic": topic }))
}

fn exec_helpbrowser(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let topic = p.get("topic").and_then(Value::as_str).unwrap_or("");
    let mut rows: Vec<(String, String, String, String)> = e
        .commands()
        .iter()
        .filter(|c| topic.is_empty() || c.name.contains(topic) || c.summary.to_ascii_lowercase().contains(&topic.to_ascii_lowercase()))
        .map(|c| {
            let origin = c.origins.first().map(|o| format!("{o:?}")).unwrap_or_default();
            (c.name.to_string(), c.usage.to_string(), c.summary.to_string(), origin)
        })
        .collect();
    rows.sort();
    let mut html = format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>AstroT Help Browser</title>\n\
         <style>body{{background:#1e1e1e;color:#ddd;font-family:sans-serif;max-width:70em;margin:auto}}\
         code{{color:#8ec9f0}}table{{border-collapse:collapse}}td,th{{border:1px solid #444;padding:2px 8px}}</style></head><body>\n\
         <h1>AstroT Documentation Browser</h1>\n<h2>{}</h2>\n<table>\n<tr><th>Command</th><th>Usage</th><th>Summary</th><th>Origin</th></tr>\n",
        if topic.is_empty() { "All commands".into() } else { format!("Topic: {topic}") },
    );
    for (name, usage, summary, origin) in &rows {
        html.push_str(&format!("<tr><td><code>{name}</code></td><td><code>{usage}</code></td><td>{summary}</td><td>{origin}</td></tr>\n"));
    }
    html.push_str(&format!("</table>\n<p>{} command(s).</p></body></html>\n", rows.len()));
    let file = if topic.is_empty() { "help_index.html".to_string() } else { format!("help_{topic}.html") };
    let path = e.resolve(&file);
    std::fs::write(&path, html).map_err(|err| Error::param("helpbrowser", format!("could not write {}: {err}", path.display())))?;
    Ok(Outcome::msg(format!("helpbrowser: {} command(s) documented, written to {}", rows.len(), path.display())))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::{Application, Engine, Toolkit};
    let s = |name: &'static str, usage: &'static str, summary: &'static str, origins, parse, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins,
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    };
    vec![
        s(
            "stackextended",
            "stackextended sequencename [-reject=sigma|none] [-feather=pixels] [-upscale] [-out=file]",
            "Extended stacking of a sequence with feather blending, upscale and output normalization through the Pipeline stacking engine",
            &[Engine, Application],
            parse_stackextended,
            exec_stackextended,
        ),
        s(
            "stackall_multi",
            "stackall_multi [-reject=sigma|none]",
            "Stack every sequence of the working directory through the Pipeline stacking engine",
            &[Engine],
            parse_stackall_multi,
            exec_stackall_multi,
        ),
        s(
            "alignkombat",
            "alignkombat sequencename [-trans=shift|similarity|affine|homography] [-2pass]",
            "A-Kombat pipeline: registration with the requested transformation followed by stacking, through the Pipeline engines",
            &[Engine],
            parse_alignkombat,
            exec_alignkombat,
        ),
        s(
            "planetarystacker",
            "planetarystacker sequencename [-out=file] [-keep=percent] [-stack-frames=N] [-align={planet|surface}] [-engine={lucky|warp|patch}] [-ap-size=N] [-ap-spacing=N] [-ap-min=F] [-disc-threshold=F] [-center] [-quality={lapl|classic}] [-noise=N] [-global] [-debayer=method] [-32b] [-derot ...]",
            "planetary stacker: Lucky Imaging selection of the sharpest frames, combined by the stacking engine with the working-directory sequence",
            &[Toolkit],
            parse_planetarystacker,
            exec_planetarystacker,
        ),
        s(
            "stackingsuite",
            "stackingsuite sequencename [-mode=deepsky|planetary|lunar] [-out=file]",
            "stacking suite: registration and integration with the settings that fit the data class",
            &[Toolkit],
            parse_stackingsuite,
            exec_stackingsuite,
        ),
        s(
            "helpbrowser",
            "helpbrowser [topic]",
            "Pipeline documentation browser: self-contained HTML page of the registered commands",
            &[Engine, Application, Toolkit],
            parse_helpbrowser,
            exec_helpbrowser,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn parse_ok(line: &str) -> Value {
        let words: Vec<String> = line.split_whitespace().map(String::from).collect();
        let name = words[0].clone();
        let argwords = words[1..].to_vec();
        for spec in specs() {
            if spec.name == name {
                return (spec.parse)(&argwords).expect("the parse succeeds");
            }
        }
        panic!("unknown command {name}");
    }

    fn parse_err(line: &str) -> crate::Error {
        let words: Vec<String> = line.split_whitespace().map(String::from).collect();
        let name = words[0].clone();
        let argwords = words[1..].to_vec();
        for spec in specs() {
            if spec.name == name {
                return (spec.parse)(&argwords).expect_err("the parse refuses");
            }
        }
        panic!("unknown command {name}");
    }

    #[test]
    fn alignkombat_requires_the_sequence_name() {
        let err = parse_err("alignkombat");
        assert!(err.to_string().contains("alignkombat sequencename"), "{err}");
        let err = parse_err("alignkombat seq extra");
        assert!(err.to_string().contains("alignkombat sequencename"), "{err}");
        let err = parse_err("alignkombat light_ -bogus=1");
        assert!(err.to_string().contains("Unknown parameter"), "{err}");
        let v = parse_ok("alignkombat light_ -trans=similarity -2pass");
        assert_eq!(v["sequence"], json!("light_"));
        assert_eq!(v["trans"], json!("similarity"));
        assert_eq!(v["twopass"], json!(true));
    }

    /// A capture on disk reached by its name: the frames have a bright disc that moves by whole
    /// pixels, so the stack keeps the disc sharp and the shape of the file.
    #[test]
    fn planetarystacker_stacks_a_ser_capture_with_the_lucky_engine() {
        let dir = std::env::temp_dir().join(format!("astrot_lucky_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h, n) = (96usize, 80usize, 6usize);
        let mut file = vec![0u8; 178];
        file[..14].copy_from_slice(b"LUCAM-RECORDER");
        for (off, v) in [(14, 4660i32), (18, 0), (22, 0), (26, w as i32), (30, h as i32), (34, 8), (38, n as i32)] {
            file[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        for f in 0..n {
            for y in 0..h {
                for x in 0..w {
                    let (dx, dy) = (x as f64 - 48.0 - f as f64, y as f64 - 40.0 + f as f64);
                    let inside = dx * dx + dy * dy < 15.0 * 15.0;
                    let texture = ((x * 7 + y * 3) % 23) as u8;
                    file.push(if inside { 180 + texture } else { 4 });
                }
            }
        }
        std::fs::write(dir.join("cap.ser"), &file).unwrap();
        let mut e = Engine { cwd: dir.clone(), ..Default::default() };
        let out = e.exec_line("planetarystacker cap -keep=50 -out=stack").unwrap();
        assert!(out.messages.iter().any(|m| m.contains("3 frames stacked")), "{:?}", out.messages);
        let img = astrot_io::load(dir.join("stack.fit")).unwrap();
        assert_eq!((img.width(), img.height(), img.channels()), (w, h, 1));
        // The option of the other engine is refused, not dropped.
        assert!(e.exec_line("planetarystacker cap -half-box=12").is_err());
        // The solar profile: one analysis, the four shares in four files, the map of the points.
        let out = e.exec_line("planetarystacker cap -profile=solar -ap-size=16 -ap-spacing=8 -ap-min=0.2 -out=sun -ap-map=aps").unwrap();
        for share in ["5", "10", "20", "40"] {
            let img = astrot_io::load(dir.join(format!("sun_{share}pct.fit"))).unwrap();
            assert_eq!((img.width(), img.height()), (w, h), "{share}%");
        }
        assert_eq!(out.data.as_ref().and_then(|d| d["outputs"].as_array()).map(Vec::len), Some(4), "{:?}", out.data);
        let map = astrot_io::load(dir.join("aps.fit")).unwrap();
        assert_eq!((map.width(), map.height(), map.channels()), (w, h, 3));
        // An explicit share keeps one file; the points only, on the first frame.
        e.exec_line("planetarystacker cap -profile=solar -keep=50 -out=one").unwrap();
        assert!(dir.join("one.fit").exists());
        let out = e.exec_line("planetarystacker cap -ap-select=disc -ap-only").unwrap();
        assert!(out.messages[0].contains("alignment points on the first frame"), "{:?}", out.messages);
        assert!(dir.join("cap_aps.fit").exists());
        e.exec_line("planetarystacker cap -ap-select=roi -roi=10,10,60,50 -ap-only -ap-map=roi").unwrap();
        // The options of the lucky engine are refused by the other engines, and checked.
        assert!(e.exec_line("planetarystacker cap -engine=warp -profile=solar").is_err());
        assert!(e.exec_line("planetarystacker cap -ap-select=roi").is_err());
        assert!(e.exec_line("planetarystacker cap -roi=1,2,3").is_err());
        assert!(e.exec_line("planetarystacker cap -keeps=0,10").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn planetarystacker_reads_the_options_of_the_multipoint_engine() {
        let err = parse_err("planetarystacker light_ -keep=0");
        assert!(err.to_string().contains("-keep must run from 0.1 to 100"), "{err}");
        let err = parse_err("planetarystacker light_ -pct=101");
        assert!(err.to_string().contains("-keep must run from 0.1 to 100"), "{err}");
        let err = parse_err("planetarystacker");
        assert!(err.to_string().contains("planetarystacker sequencename"), "{err}");
        let err = parse_err("planetarystacker light_ -width=2");
        assert!(err.to_string().contains("Unknown parameter"), "{err}");
        let err = parse_err("planetarystacker light_ -debayer=superpixel");
        assert!(err.to_string().contains("Unknown argument"), "{err}");
        let err = parse_err("planetarystacker light_ -align=deepsky");
        assert!(err.to_string().contains("Unknown argument"), "{err}");
        let v = parse_ok("planetarystacker light_ -pct=25 -out=best.fit");
        assert_eq!(v["keep"], json!(25.0));
        assert_eq!(v["out"], json!("best.fit"));
        // The engine options reach the canonical parameters, and the planet defaults are the
        // ones a planetary workflow needs.
        let v = parse_ok(
            "planetarystacker light_ -align=surface -engine=patch -debayer=none -ap-step=32 -half-box=12 -search-width=8 -search-global=20 -min-structure=0.1 -shift-smooth=4 -stack-frames=40 -skip-failed-aps -no-normalize -32b",
        );
        assert_eq!(v["align"], json!("surface"));
        assert_eq!(v["engine"], json!("patch"));
        assert_eq!(v["debayer"], json!("none"));
        assert_eq!(v["ap_step"], json!(32));
        assert_eq!(v["half_box"], json!(12));
        assert_eq!(v["search_width"], json!(8));
        assert_eq!(v["search_global"], json!(20));
        assert_eq!(v["min_structure"], json!(0.1));
        assert_eq!(v["shift_smooth"], json!(4.0));
        assert_eq!(v["stack_frames"], json!(40));
        assert_eq!(v["skip_failed_aps"], json!(true));
        assert_eq!(v["no_normalize"], json!(true));
        assert_eq!(v["out_32b"], json!(true));
        let v = parse_ok("planetarystacker light_");
        assert_eq!(v["align"], json!("planet"));
        assert_eq!(v["engine"], json!("lucky"));
        assert_eq!(v["keep"], json!(20.0));
        assert_eq!(v["ap_size"], json!(48));
        assert_eq!(v["ap_spacing"], json!(28));
        assert_eq!(v["quality"], json!("lapl"));
        assert_eq!(v["noise"], json!(6));
        assert_eq!(v["global"], json!(false));
        let v = parse_ok("planetarystacker light_ -quality=classic -noise=3 -global");
        assert_eq!((v["quality"].clone(), v["noise"].clone(), v["global"].clone()), (json!("classic"), json!(3), json!(true)));
        // Derotation: on by a flag, with the geometry of the disc or with the rotation period.
        let v = parse_ok(
            "planetarystacker light_ -derot -derot-r=120 -derot-cx=100 -derot-cy=90 -derot-pole=15 -derot-sublat=-3 -derot-step=0.5",
        );
        assert_eq!(v["derot"], json!(true));
        assert_eq!(v["derot_r"], json!(120.0));
        assert_eq!(v["derot_cx"], json!(100.0));
        assert_eq!(v["derot_pole"], json!(15.0));
        assert_eq!(v["derot_step"], json!(0.5));
        let v = parse_ok("planetarystacker light_ -derot -derot-period=9.925 -derot-interval=30");
        assert_eq!(v["derot_period"], json!(9.925));
        assert_eq!(v["derot_interval"], json!(30.0));
    }

    #[test]
    fn stackingsuite_validates_the_mode() {
        let err = parse_err("stackingsuite light_ -mode=mosaic");
        assert!(err.to_string().contains("Unknown mode"), "{err}");
        let err = parse_err("stackingsuite");
        assert!(err.to_string().contains("stackingsuite sequencename"), "{err}");
        let v = parse_ok("stackingsuite light_");
        assert_eq!(v["mode"], json!("deepsky"));
        let v = parse_ok("stackingsuite light_ -mode=planetary");
        assert_eq!(v["mode"], json!("planetary"));
    }

    #[test]
    fn stackextended_builds_the_engine_command() {
        let err = parse_err("stackextended");
        assert!(err.to_string().contains("stackextended sequencename"), "{err}");
        let err = parse_err("stackextended light_ -reject=perun");
        assert!(err.to_string().contains("Unknown rejection perun"), "{err}");
        let v = parse_ok("stackextended light_ -feather=20 -upscale");
        assert_eq!(v["sequence"], json!("light_"));
        assert_eq!(v["feather"], json!(20));
        assert_eq!(v["upscale"], json!(true));
        assert_eq!(v["rejection"], json!("sigma"));
    }

    #[test]
    fn stackextended_and_stackall_multi_carry_the_whole_engine_surface() {
        let v = parse_ok(
            "stackextended light_ -method=mean -rejtype=a -siglo=2.5 -sighi=3.5 -norm=mulscale -weight=wfwhm -fastnorm -rgb_equal -rejmaps -overlap_norm -feather=8 -maximize -upscale -16b -filter-incl -out=res.fit",
        );
        assert_eq!(v["rejtype"], json!("a"));
        assert_eq!(v["siglo"], json!(2.5));
        assert_eq!(v["rejmaps"], json!(true));
        assert_eq!(v["bit16"], json!(true));
        let line = stack_line_from_form("stackextended", &v, Some("light_"));
        assert_eq!(
            line,
            "stack light_ rej a 2.5 3.5 -norm=mulscale -fastnorm -rgb_equal -output_norm -weight=wfwhm -rejmaps -overlap_norm -feather=8 -maximize -upscale -filter-incl \"-out=res.fit\"",
            "{line}"
        );
        // stackall_multi: same options, `stackall` command, no -out.
        let v = parse_ok("stackall_multi -method=med -norm=none -output_norm -16b");
        let line = stack_line_from_form("stackall_multi", &v, None);
        assert_eq!(line, "stackall med -nonorm -output_norm", "{line}");
        // Validation stays honest: unknown option values are parse errors, not dropped flags.
        let err = parse_err("stackextended light_ -rejtype=zz");
        assert!(err.to_string().contains("Unknown rejection variant"), "{err}");
        let err = parse_err("stackall_multi light_");
        assert!(err.to_string().contains("Unexpected argument"), "{err}");
    }

    #[test]
    fn helpbrowser_writes_a_real_command_page() {
        let dir = scratch("help_page");
        let mut e = engine_in(&dir);
        e.exec_line("helpbrowser register").expect("the topic page");
        // A topic page names its commands; the generic index is written by the companion test.
        let topic = std::path::Path::new(&dir).join("help_register.html");
        assert!(topic.is_file() || dir.join("help_stack.html").is_file(), "{:?}", dir.read_dir().map(|d| d.count()).unwrap_or(0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Three blobs plus nine more, well-separated over a `h*w` canvas at prime-ish positions:
    /// enough stars for the global star matching of `register`, far from the findstar border
    /// exclusion, with a few isolated hot pixels that widen the dynamic range so no blob
    /// star trips the saturation check (a > dynrange) like a real noisy frame.
    fn write_blob_frames(dir: &std::path::Path, prefix: &str, amps: &[f64]) {
        write_blob_frames_shifted(dir, prefix, amps, 0.0);
    }

    /// The blob frames, frame `f` moved by `f * step` pixels along x.
    fn write_blob_frames_shifted(dir: &std::path::Path, prefix: &str, amps: &[f64], step: f64) {
        let (w, h) = (64usize, 64usize);
        let blobs = [
            (8.0f64, 8.0f64),
            (24.0, 6.0),
            (44.0, 8.0),
            (58.0, 10.0),
            (6.0, 24.0),
            (20.0, 28.0),
            (36.0, 24.0),
            (54.0, 30.0),
            (10.0, 46.0),
            (28.0, 52.0),
            (46.0, 48.0),
            (58.0, 56.0),
        ];
        let sigma = 1.2f64;
        for (f, amp) in amps.iter().enumerate() {
            let mut data = vec![0.0f32; w * h];
            for y in 0..h {
                for x in 0..w {
                    let mut v = 0.02f64;
                    for (bx, by) in blobs {
                        let d2 = (x as f64 - bx - f as f64 * step).powi(2) + (y as f64 - by).powi(2);
                        v += amp * (-d2 / (2.0 * sigma * sigma)).exp();
                    }
                    if x % 37 == 0 && y % 29 == 0 {
                        v = 0.99;
                    }
                    data[y * w + x] = (v.min(0.99)) as f32;
                }
            }
            let mut meta_image = astrot_core::Image::from_planar(w, h, 1, data).expect("the frame allocation");
            meta_image.meta.source_format = Some(astrot_core::SampleFormat::U16);
            astrot_fits::write_image(dir.join(format!("{prefix}{:05}.fit", f + 1)), &meta_image, astrot_core::SampleFormat::U16)
                .expect("the frame is written");
        }
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_guistack_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    fn engine_in(dir: &std::path::Path) -> crate::Engine {
        let mut e = crate::Engine::new();
        e.cwd = dir.to_path_buf();
        e
    }

    #[test]
    fn stackextended_runs_feather_and_upscale_through_the_verified_engine() {
        let dir = scratch("stackextended");
        // the frames move: identities only would be no registration, and the upscale ignored
        write_blob_frames_shifted(&dir, "light_", &[0.9, 0.9, 0.9], 1.0);
        let mut e = engine_in(&dir);
        e.exec_line("convert light_").expect("the conversion runs");
        // Shift-only registration keeps the native stacker happy (it refuses full homographies).
        e.exec_line("register light_ -transf=shift").expect("the blobs register");
        let out = e.exec_line("stackextended light_ -feather=2 -upscale -out=ext.fit").expect("stackextended stacks");
        assert!(out.messages.iter().any(|m| m.contains("-feather=2")), "the engine line carries the integer feather: {:?}", out.messages);
        let img = astrot_fits::read_image(dir.join("ext.fit"), Default::default()).expect("the result reads");
        assert_eq!((img.width(), img.height()), (128, 128), "the -upscale doubles the canvas");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stackall_multi_fails_instead_of_pretending_success() {
        let dir = scratch("stackallmulti");
        write_blob_frames(&dir, "panelA_", &[0.9, 0.9]);
        write_blob_frames(&dir, "panelB_", &[0.9, 0.9]);
        let mut e = engine_in(&dir);
        e.exec_line("convert panelA_").expect("convert panelA_");
        e.exec_line("link panelB_ -start=1").expect("link panelB_");
        let r = e.exec_line("stackall_multi -reject=none").expect("stackall_multi stacks both sequences");
        assert!(r.messages.iter().any(|m| m.contains("panelA_")), "panel diagnostics reach the user: {:?}", r.messages);
        assert!(dir.join("panelA_stacked.fit").exists() && dir.join("panelB_stacked.fit").exists(), "both results land on disk");
        let dir2 = scratch("stackallmulti_empty");
        let mut e2 = engine_in(&dir2);
        assert!(e2.exec_line("stackall_multi").is_err(), "empty directory must not pretend a stack");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn alignkombat_registers_then_stacks_with_the_requested_transform() {
        let dir = scratch("kombat");
        write_blob_frames(&dir, "light_", &[0.9, 0.9, 0.9]);
        let mut e = engine_in(&dir);
        e.exec_line("convert light_").expect("convert");
        let r = e.exec_line("alignkombat light_ -trans=shift").expect("A-Kombat runs");
        assert!(r.messages.iter().any(|m| m.contains("light_stacked")), "the integration result is named: {:?}", r.messages);
        assert!(
            dir.join("light_stacked.fit").exists() || r.data.as_ref().map(|d| !d.is_null()).unwrap_or(false),
            "a result artifact exists"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A planetary clip: one textured disc on dark sky, moved by the given shifts, one frame
    /// per line of `shifts`. The texture gives the alignment points something to lock onto.
    fn write_planet_frames(dir: &std::path::Path, prefix: &str, shifts: &[(f64, f64)]) {
        let size = 160usize;
        let radius = 60.0f64;
        let centre = size as f64 / 2.0;
        for (f, (dx, dy)) in shifts.iter().enumerate() {
            let mut data = vec![0.0f32; size * size];
            for y in 0..size {
                for x in 0..size {
                    let px = x as f64 - centre - dx;
                    let py = y as f64 - centre - dy;
                    let r = (px * px + py * py).sqrt();
                    let mut v = 0.02f64;
                    if r <= radius {
                        // Fine texture across the disc, dimmer towards the limb.
                        let texture = (px / 3.0).sin() * (py / 3.5).cos() * 0.25 + 0.45;
                        let limb = (1.0 - (r / radius).powi(2)).sqrt();
                        v += texture * limb;
                    }
                    data[y * size + x] = v as f32;
                }
            }
            let mut img = astrot_core::Image::from_planar(size, size, 1, data).expect("frame");
            img.meta.source_format = Some(astrot_core::SampleFormat::U16);
            astrot_fits::write_image(dir.join(format!("{prefix}{:05}.fit", f + 1)), &img, astrot_core::SampleFormat::U16)
                .expect("the frame is written");
        }
    }

    #[test]
    fn planetarystacker_runs_the_multipoint_engine() {
        let dir = scratch("planetary");
        // Six frames of the same disc, each moved by a different shift: a global alignment alone
        // cannot line the limb up, the alignment points of the engine can.
        write_planet_frames(&dir, "light_", &[(0.0, 0.0), (2.0, -1.0), (-2.0, 2.0), (1.0, 3.0), (-3.0, -2.0), (3.0, 1.0)]);
        let mut e = engine_in(&dir);
        e.exec_line("convert light_").expect("convert");
        let r = e
            .exec_line(
                "planetarystacker light_ -engine=warp -keep=100 -half-box=12 -ap-step=24 -search-width=8 -min-brightness=0 -out=planet.fit",
            )
            .expect("the planetary pipeline runs");
        let log = r.messages.join("\n");
        assert!(log.contains("planetarystacker: Stage A done"), "the engine stages are traceable: {log}");
        assert!(log.contains("Stage C"), "the warp stacking stage runs: {log}");
        assert!(!log.contains(" 0 APs"), "a grid of alignment points is built: {log}");
        let img = astrot_fits::read_image(dir.join("planet.fit"), Default::default()).expect("the result reads");
        // The engine crops the border the alignment points can reach, so the stack comes back a
        // few pixels smaller than the frames it was built from.
        assert!(
            img.width().abs_diff(160) <= 8 && img.height().abs_diff(160) <= 8,
            "the stack keeps the frame size: {}x{}",
            img.width(),
            img.height()
        );
        // The disc is still there, centred where the reference put it, and it is brighter than
        // the background by the contrast of the texture.
        let plane = img.plane(0).expect("plane");
        let centre = plane[(img.height() / 2) * img.width() + img.width() / 2];
        let corner = plane[0];
        assert!(centre > corner + 0.2, "the disc survives the stacking: {centre} vs {corner}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn planetarystacker_derotates_the_disc_when_it_is_asked() {
        let dir = scratch("planetary_derot");
        write_planet_frames(&dir, "light_", &[(0.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (0.0, -1.0)]);
        let mut e = engine_in(&dir);
        e.exec_line("convert light_").expect("convert");
        let r = e
            .exec_line("planetarystacker light_ -engine=warp -keep=100 -half-box=12 -ap-step=24 -search-width=8 -min-brightness=0 -derot -derot-r=60 -derot-step=0.5 -out=derot.fit")
            .expect("the derotating pipeline runs");
        assert!(r.messages.iter().any(|m| m.contains("Derotating the disc")), "{:?}", r.messages);
        assert!(r.messages.iter().any(|m| m.contains("0.5000 degrees per frame")), "{:?}", r.messages);
        assert!(dir.join("derot.fit").exists());
        // Without a step or a period the command refuses instead of turning nothing.
        let err = e
            .exec_line("planetarystacker light_ -engine=warp -keep=100 -half-box=12 -ap-step=24 -min-brightness=0 -derot")
            .expect_err("no step, no derotation");
        assert!(err.to_string().contains("-derot-step"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stackingsuite_runs_every_mode_on_the_engine_that_fits_it() {
        for mode in ["deepsky", "planetary", "lunar"] {
            let dir = scratch(&format!("suite_{mode}"));
            if mode == "deepsky" {
                write_blob_frames(&dir, "light_", &[0.9, 0.85, 0.8]);
            } else {
                write_planet_frames(&dir, "light_", &[(0.0, 0.0), (2.0, -1.0), (-2.0, 2.0), (1.0, 3.0)]);
            }
            let mut e = engine_in(&dir);
            e.exec_line("convert light_").expect("convert");
            if mode == "deepsky" {
                e.exec_line("register light_ -transf=shift").expect("register for the mode weights");
            }
            let r = e.exec_line(&format!("stackingsuite light_ -mode={mode}")).unwrap_or_else(|err| panic!("mode {mode} runs: {err}"));
            assert!(r.messages.iter().any(|m| m.contains(mode)), "the mode is traceable: {:?}", r.messages);
            let stacked = std::fs::read_dir(&dir)
                .expect("the folder reads")
                .flatten()
                .any(|f| f.file_name().to_string_lossy().ends_with("_stacked.fit"));
            assert!(stacked, "mode {mode} writes its stack: {:?}", r.messages);
            if mode != "deepsky" {
                let log = r.messages.join("\n");
                assert!(log.contains("multipoint"), "the planet modes run the multipoint engine: {log}");
                assert!(log.contains("Stage A done"), "the range of the engine is reachable: {log}");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn surfacemosaic_reprojects_two_plate_solved_frames() {
        let dir = scratch("surfacemosaic");
        for (k, cx) in [(1i32, 0.0f64), (2, 0.2)] {
            let mut img = astrot_core::Image::from_planar(16, 16, 1, (0..256).map(|i| 0.1 + i as f32 / 3000.0).collect()).expect("tile");
            img.meta.source_format = Some(astrot_core::SampleFormat::F32);
            img.meta.set("CRVAL1", astrot_core::CardValue::Real(150.0 + cx), "ref RA");
            img.meta.set("CRVAL2", astrot_core::CardValue::Real(-30.0), "ref dec");
            img.meta.set("CRPIX1", astrot_core::CardValue::Real(8.5), "ref px");
            img.meta.set("CRPIX2", astrot_core::CardValue::Real(8.5), "ref py");
            img.meta.set("CD1_1", astrot_core::CardValue::Real(-2.78e-4), "scale");
            img.meta.set("CD1_2", astrot_core::CardValue::Real(0.0), "");
            img.meta.set("CD2_1", astrot_core::CardValue::Real(0.0), "");
            img.meta.set("CD2_2", astrot_core::CardValue::Real(2.78e-4), "scale");
            img.meta.set("CTYPE1", astrot_core::CardValue::Str("RA---TAN".into()), "");
            img.meta.set("CTYPE2", astrot_core::CardValue::Str("DEC--TAN".into()), "");
            astrot_fits::write_image(dir.join(format!("tile_{k}.fit")), &img, astrot_core::SampleFormat::F32).expect("tile written");
        }
        let mut e = engine_in(&dir);
        let r = e.exec_line("surfacemosaic tile_1.fit tile_2.fit -out=mosaic.fit").expect("the mosaic builder runs");
        let mosaic = astrot_fits::read_image(dir.join("mosaic.fit"), Default::default()).expect("the mosaic reads");
        assert!(mosaic.width() >= 16 && mosaic.meta.card("CRVAL1").is_some(), "the mosaic carries a valid WCS: {:?}", r.messages);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn helpbrowser_writes_the_offline_documentation_page() {
        let dir = scratch("helpbrowser");
        let mut e = engine_in(&dir);
        let r = e.exec_line("helpbrowser").expect("the browser writes");
        let html = dir.join("help_index.html");
        assert!(html.is_file(), "help_index.html is written: {:?}", r.messages);
        let body = std::fs::read_to_string(&html).expect("readable");
        assert!(body.contains("stackall") && body.contains("helpbrowser"), "every registered command is indexed");
        e.exec_line("helpbrowser stack").expect("topic view");
        let body2 = std::fs::read_to_string(dir.join("help_stack.html")).expect("topic page reads");
        assert!(body2.contains("stackall") && !body2.contains("helpbrowser<"), "the topic filter applies");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
