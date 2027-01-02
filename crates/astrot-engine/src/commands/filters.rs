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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result, RowOrder, SampleFormat};
use astrot_filters::cosmetic::{self, Defect, DefectLine, PlaneMut};
use astrot_filters::{median, quality, unpurple, wavelets};
use astrot_stats::imstats::{Depth, STATS_AVGDEV, STATS_BASIC};
use astrot_stats::robust;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cfa::{self, Samples};
use super::misc::strtod_prefix;
use super::pixel::{Op, imoper};
use super::seqproc::{self, SeqJob, take_prefix};
use super::sequence::load_sequence;
use super::statistics::image_statistics;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// `g_ascii_strtoull(s, &end, 10)`: `None` when no digit is read.
fn strtoull_prefix(s: &str) -> Option<u64> {
    let t = s.trim_start();
    let t = t.strip_prefix('+').unwrap_or(t);
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    Some(digits.parse::<u64>().unwrap_or(u64::MAX))
}

// ------------------------------------------------------------------------- fmedian

#[derive(Debug, Serialize, Deserialize)]
struct FmedianParams {
    ksize: usize,
    amount: f64,
}

fn parse_fmedian(args: &[String]) -> Result<Value> {
    if args.len() < 2 {
        return Err(words::usage_err("fmedian ksize modulation"));
    }
    let ksize = strtoull_prefix(&args[0])
        .filter(|&k| k % 2 == 1 && (3..=15).contains(&k))
        .ok_or_else(|| Error::param("ksize", "The size of the kernel MUST be odd and in the range [3, 15]."))?;
    let amount = strtod_prefix(&args[1])
        .filter(|a| (0.0..=1.0).contains(a))
        .ok_or_else(|| Error::param("modulation", "Modulation value MUST be between 0 and 1"))?;
    ser(&FmedianParams { ksize: ksize as usize, amount })
}

/// Median filter every plane of `img` (the engine `median_filter`, one iteration).
pub(crate) fn fmedian_image(img: &mut Image, ksize: usize, amount: f64) {
    let (w, h) = (img.width(), img.height());
    let amountf = amount as f32;
    for c in 0..img.channels() {
        let out = match cfa::plan_plane(img, c) {
            Samples::Floats(v) => Samples::Floats(median::median_filter_f32(&v, w, h, ksize, amountf)),
            Samples::Words(v) => Samples::Words(median::median_filter_u16(&v, w, h, ksize, amountf)),
        };
        cfa::set_plan_plane(img, c, &out);
    }
}

fn exec_fmedian(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: FmedianParams = de(v)?;
    if !median::valid_ksize(p.ksize) || !(0.0..=1.0).contains(&p.amount) {
        return Err(Error::param("fmedian", "kernel size must be odd in [3, 15] and modulation in [0, 1]"));
    }
    fmedian_image(e.image_mut()?, p.ksize, p.amount);
    Ok(Outcome::msg("Median Filter: processing..."))
}

// ------------------------------------------------------------------------- cdg

fn exec_cdg(e: &mut Engine, _v: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let res = match cfa::plan_plane(img, 0) {
        Samples::Floats(v) => quality::barycentre(&v, w, h, quality::THRESHOLD_FLOAT),
        Samples::Words(v) => {
            let byte = matches!(img.meta.source_format, Some(astrot_core::SampleFormat::U8));
            quality::barycentre(&v, w, h, if byte { 40u16 } else { 10240u16 })
        }
    };
    match res {
        Ok((x, y)) => Ok(Outcome {
            messages: vec![format!("Center of gravity coordinates are ({:.3}, {:.3})", f64::from(x), f64::from(y))],
            data: Some(json!({ "x": x, "y": y })),
        }),
        Err(n) => Err(Error::param(
            "cdg",
            format!("Not enough bright pixels detected for center of gravity computation ({n} found for {} minimum).", quality::MIN_PIXELS),
        )),
    }
}

// ------------------------------------------------------------------------- find_cosme

#[derive(Debug, Serialize, Deserialize)]
struct FindCosmeParams {
    cold: f64,
    hot: f64,
    #[serde(default)]
    cfa: bool,
}

fn parse_sigmas(a: &str, b: &str) -> Result<(f64, f64)> {
    let cold = strtod_prefix(a).filter(|v| *v >= 0.0).ok_or_else(|| Error::param("cold_sigma", "Sigma low must be positive."))?;
    let hot = strtod_prefix(b).filter(|v| *v >= 0.0).ok_or_else(|| Error::param("hot_sigma", "Sigma high must be positive."))?;
    Ok((cold, hot))
}

fn parse_find_cosme_impl(args: &[String], cfa: bool) -> Result<Value> {
    if args.len() < 2 {
        return Err(words::usage_err(if cfa { "find_cosme_cfa cold_sigma hot_sigma" } else { "find_cosme cold_sigma hot_sigma" }));
    }
    let (cold, hot) = parse_sigmas(&args[0], &args[1])?;
    ser(&FindCosmeParams { cold, hot, cfa })
}

fn parse_find_cosme(args: &[String]) -> Result<Value> {
    parse_find_cosme_impl(args, false)
}

fn parse_find_cosme_cfa(args: &[String]) -> Result<Value> {
    parse_find_cosme_impl(args, true)
}

/// `autoDetect` over every plane, counts accumulated like the C code.
pub(crate) fn auto_detect_image(img: &mut Image, sig: [f64; 2], amount: f64, is_cfa: bool) -> Result<(u64, u64)> {
    let (w, h) = (img.width(), img.height());
    let (mut cold, mut hot) = (0u64, 0u64);
    for c in 0..img.channels() {
        let (st, _) = image_statistics(img, c as i32, None, STATS_BASIC | STATS_AVGDEV)?;
        let st = st.ok_or_else(|| Error::param("statistics", "Error: statistics computation failed."))?;
        let (bkg, avg_dev) = (st.median as f32, st.avg_dev as f32);
        match cfa::plan_plane(img, c) {
            Samples::Floats(mut v) => {
                let det = cosmetic::auto_detect(&v, w, h, bkg, avg_dev, sig, amount, is_cfa, true);
                cosmetic::apply_detection_f32(&mut v, &det);
                cold += det.cold;
                hot += det.hot;
                cfa::set_plan_plane(img, c, &Samples::Floats(v));
            }
            Samples::Words(mut v) => {
                let temp: Vec<f32> = crate::parx::map_collect(&v[..], |&x| f32::from(x));
                let det = cosmetic::auto_detect(&temp, w, h, bkg, avg_dev, sig, amount, is_cfa, false);
                cosmetic::apply_detection_u16(&mut v, &det);
                cold += det.cold;
                hot += det.hot;
                cfa::set_plan_plane(img, c, &Samples::Words(v));
            }
        }
    }
    Ok((cold, hot))
}

fn exec_find_cosme(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: FindCosmeParams = de(v)?;
    let (cold, hot) = auto_detect_image(e.image_mut()?, [p.cold, p.hot], 1.0, p.cfa)?;
    let n = cold + hot;
    let line = if n == 1 { format!("{n} corrected pixel ({cold} + {hot})") } else { format!("{n} corrected pixels ({cold} + {hot})") };
    Ok(Outcome { messages: vec!["Cosmetic Correction: processing...".into(), line], data: Some(json!({ "cold": cold, "hot": hot })) })
}

// ------------------------------------------------------------------------- find_hot

#[derive(Debug, Serialize, Deserialize)]
struct FindHotParams {
    file: String,
    cold: f64,
    hot: f64,
}

fn parse_find_hot(args: &[String]) -> Result<Value> {
    if args.len() < 3 {
        return Err(words::usage_err("find_hot filename cold_sigma hot_sigma"));
    }
    let cold = strtod_prefix(&args[1]).ok_or_else(|| Error::param("cold_sigma", format!("Invalid argument {}, aborting.", args[1])))?;
    let hot = strtod_prefix(&args[2]).ok_or_else(|| Error::param("hot_sigma", format!("Invalid argument {}, aborting.", args[2])))?;
    ser(&FindHotParams { file: args[0].clone(), cold, hot })
}

fn exec_find_hot(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: FindHotParams = de(v)?;
    let img = e.image()?;
    if img.channels() != 1 {
        return Err(Error::param("find_hot", "find_hot must be applied on an one-channel master-dark frame"));
    }
    let (w, h) = (img.width(), img.height());
    let (st, _) = image_statistics(img, 0, None, STATS_BASIC)?;
    let (values, is_float) = match cfa::plan_plane(img, 0) {
        Samples::Floats(v) => (v, true),
        Samples::Words(v) => (crate::parx::map_collect(&v[..], |&x| f32::from(x)), false),
    };
    let list = match st {
        Some(st) => cosmetic::deviant_pixels(&values, w, h, st.median, st.sigma, [p.cold, p.hot], is_float),
        None => Vec::new(),
    };
    let cold = list.iter().filter(|d| d.2 == Defect::Cold).count();
    let hot = list.len() - cold;
    let mut text = String::new();
    for (x, y, kind) in &list {
        text.push_str(&format!("P {} {} {}\n", x, h as i64 - *y as i64 - 1, if *kind == Defect::Hot { 'H' } else { 'C' }));
    }
    let path = e.resolve(&format!("{}.lst", p.file));
    astrot_core::atomic::save(&path, text)
        .map_err(|err| Error::param("find_hot", format!("Could not open file: {}: {err}", path.display())))?;
    Ok(Outcome { messages: vec![format!("{cold} cold and {hot} hot pixels")], data: Some(json!({ "cold": cold, "hot": hot })) })
}

// ------------------------------------------------------------------------- cosme

#[derive(Debug, Serialize, Deserialize)]
struct CosmeParams {
    file: String,
    #[serde(default)]
    cfa: bool,
}

fn lst_name(word: &str) -> String {
    if word.ends_with(".lst") { word.to_string() } else { format!("{word}.lst") }
}

/// The one cosmetic tool: the defect list of the engine (`cosme`, `cosme -cfa`) and the automatic
/// hot/cold pixel correction of the reference dialog are two settings of it.
fn parse_cosme_cfa(args: &[String]) -> Result<Value> {
    let mut v = parse_cosme(args).map_err(|err| match err {
        Error::InvalidParameter { reason, .. } => Error::param("cosme_cfa", reason),
        other => other,
    })?;
    if let Some(o) = v.as_object_mut() {
        o.insert("cfa".into(), Value::Bool(true));
    }
    Ok(v)
}

fn parse_cosme(args: &[String]) -> Result<Value> {
    let mut list: Option<String> = None;
    let mut hot: Option<f64> = None;
    let mut cold: Option<f64> = None;
    let mut cfa = false;
    for a in args {
        if let Some(v) = a.strip_prefix("-list=") {
            list = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-hot=") {
            hot = Some(words::num(v, "hot")?);
        } else if let Some(v) = a.strip_prefix("-cold=") {
            cold = Some(words::num(v, "cold")?);
        } else if a == "-cfa" {
            cfa = true;
        } else if a.starts_with('-') {
            return Err(Error::param("cosme", format!("Unknown parameter {a}, aborting.")));
        } else {
            list = Some(a.clone());
        }
    }
    match list {
        Some(file) => Ok(json!({ "file": file, "cfa": cfa, "hot": hot, "cold": cold, "auto": false })),
        None => {
            if hot.is_none() && cold.is_none() {
                return Err(Error::param("cosme", "give the defect list (-list=file.lst) or the -hot= and -cold= sigmas"));
            }
            Ok(json!({ "file": "", "cfa": cfa, "hot": hot, "cold": cold, "auto": true }))
        }
    }
}

fn exec_cosme_unified(e: &mut Engine, v: &Value) -> Result<Outcome> {
    // An empty defect list in the window is the automatic correction, as its tooltip says.
    let no_list = v.get("file").and_then(Value::as_str).is_none_or(|f| f.trim().is_empty());
    if v.get("auto").and_then(Value::as_bool).unwrap_or(false) || no_list {
        let sigma = |key: &str| v.get(key).filter(|x| x.is_number()).cloned().unwrap_or(json!(3.0));
        let p = json!({ "hot": sigma("hot"), "cold": sigma("cold") });
        return super::gui_tools::exec_cosmeticcorr(e, &p);
    }
    exec_cosme(e, v)
}

/// Column correction as the engine does it: rotate by 90 degrees (transpose + vertical flip),
/// correct the line, rotate back. Equivalent to averaging, for each memory row `j`, the
/// columns `col + r` then `col - r` over rows `j - r ..= j + r`, in that order.
fn correct_column(plane: &mut PlaneMut, w: usize, h: usize, col: i64, is_cfa: bool) {
    let (wi, hi) = (w as i64, h as i64);
    if col < 0 || col >= wi {
        return;
    }
    let r: i64 = if is_cfa { 2 } else { 1 };
    macro_rules! run {
        ($buf:expr, $conv:expr, $store:expr) => {{
            let buf = $buf;
            let mut out = Vec::with_capacity(h);
            for j in 0..hi {
                let mut n = 0i32;
                let mut value = 0f32;
                for c in [col + r, col - r] {
                    for jj in (j - r..=j + r).step_by(r as usize) {
                        if c >= 0 && c < wi && jj >= 0 && jj < hi {
                            value += $conv(buf[(jj * wi + c) as usize]);
                            n += 1;
                        }
                    }
                }
                out.push($store(n, value));
            }
            for (j, v) in out.into_iter().enumerate() {
                buf[j * w + col as usize] = v;
            }
        }};
    }
    match plane {
        PlaneMut::F32(buf) => run!(buf, |x: f32| x, |n: i32, v: f32| if n == 0 { 0.0 } else { v / n as f32 }),
        PlaneMut::U16(buf) => {
            run!(buf, f32::from, |n: i32, v: f32| if n == 0 { 0u16 } else { astrot_stats::robust::round_to_word(f64::from(v / n as f32)) })
        }
    }
}

/// `apply_cosme_to_image` on plane 0. Returns the numbers of malformed lines.
///
/// Shared by `cosme` (which fails on them) and by `calibrate -cc=bpm` (the engine ignores the
/// return value of `apply_cosme_to_image` in `prepro_image_hook`).
pub(super) fn apply_defects(img: &mut Image, text: &str, is_cfa: bool) -> Vec<usize> {
    let (w, h) = (img.width(), img.height());
    let (list, bad) = cosmetic::parse_defect_list(text);
    let mut samples = cfa::plan_plane(img, 0);
    {
        let mut plane = match &mut samples {
            Samples::Floats(v) => PlaneMut::F32(v),
            Samples::Words(v) => PlaneMut::U16(v),
        };
        for d in list {
            match d {
                DefectLine::Point { x, y, kind } => {
                    let ym = h as f64 - y - 1.0;
                    cosmetic::correct_point(&mut plane, w, h, x as i64, ym as i64, kind, is_cfa);
                }
                DefectLine::Line { y } => {
                    let row = (h as f64 - y - 1.0) as i64;
                    cosmetic::correct_line_cfa(&mut plane, w, h, row, is_cfa);
                }
                DefectLine::Column { x } => {
                    let row = (w as f64 - x - 1.0) as i64;
                    correct_column(&mut plane, w, h, w as i64 - 1 - row, is_cfa);
                }
            }
        }
    }
    cfa::set_plan_plane(img, 0, &samples);
    bad
}

/// The defect list of a name: `.lst` goes on the names that do not end with it (a file of
/// another extension is read as it is when there is no such list).
fn defect_list_path(e: &Engine, name: &str) -> std::path::PathBuf {
    let plain = e.resolve(name);
    if name.ends_with(".lst") {
        return plain;
    }
    let listed = e.resolve(&format!("{name}.lst"));
    if listed.is_file() || !plain.is_file() { listed } else { plain }
}

pub(crate) fn exec_cosme(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: CosmeParams = de(v)?;
    let path = defect_list_path(e, &p.file);
    let text = astrot_core::textfile::read(&path).map_err(|_| Error::param("cosme", format!("File [{}] does not exist.", p.file)))?;
    let bad = apply_defects(e.image_mut()?, &text, p.cfa);
    if !bad.is_empty() {
        return Err(Error::param("cosme", "There were some errors, please check your input file."));
    }
    Ok(Outcome::default())
}

// ------------------------------------------------------------------------- sequences

#[derive(Debug, Serialize, Deserialize)]
struct SeqCosmeParams {
    seq: String,
    file: String,
    prefix: String,
    #[serde(default)]
    cfa: bool,
}

fn parse_seqcosme_impl(args: &[String], cfa: bool) -> Result<Value> {
    let usage = if cfa { "seqcosme_cfa sequencename [filename].lst [-prefix=]" } else { "seqcosme sequencename [filename].lst [-prefix=]" };
    if args.len() < 2 {
        return Err(words::usage_err(usage));
    }
    let mut prefix = "cosme_".to_string();
    if let Some(w) = args.get(2)
        && let Some(v) = w.strip_prefix("-prefix=")
    {
        if v.is_empty() {
            return Err(Error::param("-prefix", format!("Missing argument to {w}, aborting.")));
        }
        prefix = v.to_string();
    }
    ser(&SeqCosmeParams { seq: args[0].clone(), file: lst_name(&args[1]), prefix, cfa })
}

fn parse_seqcosme(args: &[String]) -> Result<Value> {
    parse_seqcosme_impl(args, false)
}

fn parse_seqcosme_cfa(args: &[String]) -> Result<Value> {
    parse_seqcosme_impl(args, true)
}

fn exec_seqcosme(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqCosmeParams = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    let text = astrot_core::textfile::read(defect_list_path(e, &p.file))
        .map_err(|_| Error::param("seqcosme", format!("File [{}] does not exist.", p.file)))?;
    let job = SeqJob {
        description: "Cosmetic Correction",
        prefixes: vec![p.prefix.clone()],
        seq_for: Some(0),
        stop_on_error: false,
        format: seqproc::orig_bitpix_format,
    };
    seqproc::run(e, &seq, &job, &mut |_, mut img| {
        let bad = apply_defects(&mut img, &text, p.cfa);
        if !bad.is_empty() {
            return Err(Error::param("cosme", "There were some errors, please check your input file."));
        }
        Ok(vec![img])
    })
}

#[derive(Debug, Serialize, Deserialize)]
struct SeqFindCosmeParams {
    seq: String,
    cold: f64,
    hot: f64,
    prefix: String,
    #[serde(default)]
    cfa: bool,
}

fn parse_seqfind_cosme_impl(args: &[String], cfa: bool) -> Result<Value> {
    let usage = if cfa {
        "seqfind_cosme_cfa sequencename cold_sigma hot_sigma [-prefix=]"
    } else {
        "seqfind_cosme sequencename cold_sigma hot_sigma [-prefix=]"
    };
    if args.len() < 3 {
        return Err(words::usage_err(usage));
    }
    let (cold, hot) = parse_sigmas(&args[1], &args[2])?;
    let (prefix, _) = take_prefix(&args[3..args.len().min(4)])?;
    ser(&SeqFindCosmeParams { seq: args[0].clone(), cold, hot, prefix: prefix.unwrap_or_else(|| "cc_".to_string()), cfa })
}

fn parse_seqfind_cosme(args: &[String]) -> Result<Value> {
    parse_seqfind_cosme_impl(args, false)
}

fn parse_seqfind_cosme_cfa(args: &[String]) -> Result<Value> {
    parse_seqfind_cosme_impl(args, true)
}

fn exec_seqfind_cosme(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqFindCosmeParams = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    let job = SeqJob {
        description: "Cosmetic Correction",
        prefixes: vec![p.prefix.clone()],
        seq_for: Some(0),
        stop_on_error: false,
        format: seqproc::orig_bitpix_format,
    };
    let mut lines = Vec::new();
    let mut out = seqproc::run(e, &seq, &job, &mut |i, mut img| {
        let (cold, hot) = auto_detect_image(&mut img, [p.cold, p.hot], 1.0, p.cfa)?;
        lines.push(format!("Image {i}: {} pixel corrected ({cold} + {hot})", cold + hot));
        Ok(vec![img])
    })?;
    out.messages.splice(1.min(out.messages.len())..1.min(out.messages.len()), lines);
    Ok(out)
}

// ------------------------------------------------------------------------- registry

// ------------------------------------------------------------------------- unpurple

#[derive(Debug, Serialize, Deserialize)]
struct UnpurpleParams {
    #[serde(rename = "mod")]
    mod_b: f64,
    thresh: f64,
    starmask: bool,
}

/// `process_unpurple`: `-starmask`, `-mod=` and `-thresh=` (the usage line announces `-blue=`
/// but the engine reads `-mod=`; unknown words are ignored).
fn parse_unpurple(args: &[String]) -> Result<Value> {
    let (mut mod_b, mut thresh, mut starmask) = (1.0f64, 0.0f64, false);
    let invalid = |a: &str| Error::param("unpurple", format!("Invalid argument {a}, aborting."));
    for a in args {
        if a == "-starmask" {
            starmask = true;
        } else if let Some(v) = a.strip_prefix("-mod=").or_else(|| a.strip_prefix("-blue=")) {
            mod_b = strtod_prefix(v).ok_or_else(|| invalid(a))?;
        } else if let Some(v) = a.strip_prefix("-thresh=") {
            thresh = strtod_prefix(v).ok_or_else(|| invalid(a))?;
        }
    }
    ser(&UnpurpleParams { mod_b, thresh, starmask })
}

fn exec_unpurple(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: UnpurpleParams = de(v)?;
    let img = e.image()?;
    if img.channels() != 3 {
        return Err(Error::unsupported("unpurple", "this command cannot be applied on monochrome images"));
    }
    let (w, h) = (img.width(), img.height());
    let mut messages = Vec::new();
    if p.mod_b >= 1.0 {
        messages.push("The image does not change: with -mod=1 all the blue is kept, use a lower value".to_string());
    }
    let mask = if p.starmask {
        // generate_binary_starmask: stars of the green layer (com.stars is not kept)
        let (stars, mut log) = super::stars::peaker_stars(e, img, 1)?;
        messages.append(&mut log);
        if stars.is_empty() {
            messages.push("No stars detected in the image.".into());
        } else {
            messages.push(format!("Creating binary star mask for {} stars...", stars.len()));
        }
        let ms: Vec<unpurple::MaskStar> =
            crate::parx::map_collect(&stars[..], |s| unpurple::MaskStar { xpos: s.xpos, ypos: s.ypos, fwhmx: s.fwhmx, fwhmy: s.fwhmy });
        Some(unpurple::binary_star_mask(&ms, w, h, p.thresh))
    } else {
        None
    };
    let planes = [cfa::plan_plane(img, 0), cfa::plan_plane(img, 1), cfa::plan_plane(img, 2)];
    let blue = match planes {
        [Samples::Floats(r), Samples::Floats(g), Samples::Floats(mut b)] => {
            unpurple::unpurple_f32(&r, &g, &mut b, mask.as_deref(), p.mod_b, p.thresh);
            Samples::Floats(b)
        }
        [Samples::Words(r), Samples::Words(g), Samples::Words(mut b)] => {
            unpurple::unpurple_u16(&r, &g, &mut b, mask.as_deref(), p.mod_b, p.thresh);
            Samples::Words(b)
        }
        _ => return Err(Error::unsupported("unpurple", "mixed sample types")),
    };
    let img = e.image_mut()?;
    cfa::set_plan_plane(img, 2, &blue);
    img.meta.push_history(format!("Unpurple mod: {:.2}, threshold: {:.2}, withstarmask: {}", p.mod_b, p.thresh, i32::from(p.starmask)));
    Ok(Outcome { messages, data: None })
}

// ------------------------------------------------------------------------- wavelets

#[derive(Debug, Serialize, Deserialize)]
struct WaveletParams {
    /// `g_ascii_strtoull` result converted to `int`; `None` when no digit was read.
    planes: Option<i64>,
    kind: Option<i64>,
    /// `-anscombe`: the decomposition of the Anscombe transform of the data.
    #[serde(default)]
    anscombe: bool,
}

/// `(int) g_ascii_strtoull(word, &end, 10)`.
pub(crate) fn c_int_of_strtoull(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let neg = t.starts_with('-');
    let body = t.strip_prefix(['-', '+']).unwrap_or(t);
    let v = strtoull_prefix(body)?;
    let v = if neg { v.wrapping_neg() } else { v };
    Some(i64::from(v as u32 as i32))
}

pub(crate) fn parse_wavelet(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err("wavelet nbr_layers type [-anscombe]"));
    }
    let mut anscombe = false;
    for a in args.get(2..).unwrap_or_default() {
        if a == "-anscombe" {
            anscombe = true;
        } else {
            return Err(Error::param("wavelet", format!("Unknown parameter {a}.")));
        }
    }
    ser(&WaveletParams { planes: c_int_of_strtoull(&args[0]), kind: args.get(1).and_then(|a| c_int_of_strtoull(a)), anscombe })
}

/// Samples of layer `c` in the engine's memory order as the float data the transform sees:
/// `(float) WORD` for 16-bit images, the stored floats otherwise.
fn wavelet_input(img: &Image, c: usize) -> (Vec<f32>, bool) {
    match cfa::plan_plane(img, c) {
        Samples::Words(v) => (crate::parx::map_collect(&v[..], |&x| f32::from(x)), true),
        Samples::Floats(v) => (v, false),
    }
}

fn check_planes(img: &Image, planes: Option<i64>) -> Result<usize> {
    let maxplan = wavelets::max_plans(img.width(), img.height());
    match planes {
        Some(n) if n <= maxplan && n >= 1 => Ok(n as usize),
        Some(n) if n <= maxplan => Err(Error::param("nbr_layers", "Wavelet: the number of plans must be at least 1")),
        _ => Err(Error::param("nbr_layers", format!("Wavelet: maximum number of plans for this image size is {maxplan}"))),
    }
}

pub(crate) fn exec_wavelet(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: WaveletParams = de(v)?;
    let img = e.image()?;
    // process_wavelet checks the type first, then the number of plans
    let kind = match p.kind {
        Some(k) if k == i64::from(wavelets::TO_PAVE_LINEAR) || k == i64::from(wavelets::TO_PAVE_BSPLINE) => k as i32,
        _ => {
            return Err(Error::param(
                "type",
                format!("Wavelet: type must be {} or {}", wavelets::TO_PAVE_LINEAR, wavelets::TO_PAVE_BSPLINE),
            ));
        }
    };
    let planes = check_planes(img, p.planes)?;
    let mut messages = Vec::new();
    super::statistics::cfa_warning(img, &mut messages);
    let (w, h) = (img.width(), img.height());
    let mut out: [Option<wavelets::Transform>; 3] = [None, None, None];
    for (c, slot) in out.iter_mut().enumerate().take(img.channels().min(3)) {
        let (mut data, ushort) = wavelet_input(img, c);
        if p.anscombe {
            use astrot_filters::wavelet_denoise::{ANSCOMBE_FLOAT_SCALE, ANSCOMBE_USHORT_SCALE, anscombe_forward};
            anscombe_forward(&mut data, if ushort { ANSCOMBE_USHORT_SCALE } else { ANSCOMBE_FLOAT_SCALE });
        }
        *slot = Some(
            wavelets::transform(&data, h, w, planes, kind)
                .ok_or_else(|| Error::param("nbr_layers", "wavelet_transform_data: bad plane number"))?,
        );
    }
    // The engine overwrites the files of the layers it transforms and leaves the others.
    for (c, t) in out.into_iter().enumerate() {
        if t.is_some() {
            e.wavelets[c] = t;
        }
    }
    messages.push(format!("Wavelet decomposition computed ({planes} plans)"));
    Ok(Outcome { messages, data: Some(json!({ "planes": planes, "type": kind })) })
}

/// The wavelet window in one step: transform and reconstruction of every channel.
pub(crate) fn wavelet_rebuild(e: &mut Engine, planes: usize, kind: i32, coef: &[f32]) -> Result<()> {
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    for c in 0..img.channels().min(3) {
        let (data, ushort) = wavelet_input(img, c);
        let t = wavelets::transform(&data, h, w, planes, kind)
            .ok_or_else(|| Error::param("layers", "wavelet_transform_data: bad plane number"))?;
        let rec = wavelets::build(&t, coef);
        cfa::set_plan_plane(img, c, &if ushort { Samples::Words(wavelets::reget_rawdata(&rec)) } else { Samples::Floats(rec) });
    }
    Ok(())
}

/// `process_wrecons`: up to seven per-layer coefficients (the missing ones are 0), then the
/// denoising flags of `atrous`.
pub(crate) fn parse_wrecons(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err(
            "wrecons c1 c2 c3 ... [-denoise] [-bishrink|-threshold] [-soft|-hard] [-perband] [-anscombe] [-k=value] [-f1=value ... -f6=value]",
        ));
    }
    let p = super::atrous::parse_options(args)
        .map_err(|err| Error::param("wrecons", err.to_string().rsplit(": ").next().unwrap_or("Wrong parameters.").to_string()))?;
    ser(&p)
}

pub(crate) fn exec_wrecons(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: super::atrous::AtrousParams = de(v)?;
    // `float coef[7] = { 0 }`
    let mut coef = vec![0f32; 7];
    for (c, &v) in coef.iter_mut().zip(&p.coef) {
        *c = v as f32;
    }
    let dp = super::atrous::denoise_params_of(&p);
    let img = e.image()?;
    let (w, h, nchan) = (img.width(), img.height(), img.channels().min(3));
    let mut messages = Vec::new();
    let mut results: Vec<(usize, Samples)> = Vec::new();
    for c in 0..nchan {
        let name = ["r_rawdata.wave", "g_rawdata.wave", "b_rawdata.wave"][c];
        let Some(t) = e.wavelets[c].as_ref() else {
            messages.push(format!("wave_io_read: error opening file: {name} (run `wavelet` first)"));
            continue;
        };
        if t.nbr_plan < 1 || t.nbr_plan > 6 {
            messages.push("Error: number of plans reported by wavelets file is out of bounds.".into());
            continue;
        }
        if t.nl != h || t.nc != w {
            return Err(Error::param("wrecons", format!("the wavelet transform is {}x{}, the image is {w}x{h}", t.nc, t.nl)));
        }
        // the denoising works on a copy: the decomposition stays as `wavelet` left it
        let ushort = matches!(cfa::plan_plane(img, c), Samples::Words(_));
        let rec = if dp.enabled {
            let mut copy = t.clone();
            if !astrot_filters::wavelet_denoise::denoise_planes(&mut copy.pave, copy.kind, copy.nbr_plan, copy.nl, copy.nc, &dp) {
                return Err(Error::param("denoise", "wavelet_denoise_planes: the noise model could not be computed"));
            }
            wavelets::build(&copy, &coef)
        } else {
            wavelets::build(t, &coef)
        };
        let mut rec = rec;
        if dp.anscombe {
            use astrot_filters::wavelet_denoise::{ANSCOMBE_FLOAT_SCALE, ANSCOMBE_USHORT_SCALE, anscombe_inverse};
            anscombe_inverse(&mut rec, if ushort { ANSCOMBE_USHORT_SCALE } else { ANSCOMBE_FLOAT_SCALE });
        }
        results.push((c, if ushort { Samples::Words(wavelets::reget_rawdata(&rec)) } else { Samples::Floats(rec) }));
    }
    let img = e.image_mut()?;
    for (c, s) in &results {
        cfa::set_plan_plane(img, *c, s);
    }
    messages.push("Wavelet reconstruction".into());
    Ok(Outcome { messages, data: None })
}

#[derive(Debug, Serialize, Deserialize)]
struct ExtractParams {
    planes: Option<i64>,
}

fn parse_extract(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err("extract NbPlans"));
    }
    ser(&ExtractParams { planes: c_int_of_strtoull(&args[0]) })
}

/// `extract_plans`: one file `layerNN` per plane of the B3-spline transform, in the data type
/// of the image (16-bit planes go through `reget_rawdata`).
fn exec_extract(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: ExtractParams = de(v)?;
    let img = e.image()?;
    let maxplan = wavelets::max_plans(img.width(), img.height());
    let planes = match p.planes {
        Some(n) if n <= maxplan => n,
        _ => return Err(Error::param("NbPlans", format!("Wavelet: maximum number of plans for this image size is {maxplan}"))),
    };
    if planes < 1 {
        return Ok(Outcome::msg("No plane to extract"));
    }
    let planes = planes as usize;
    let (w, h) = (img.width(), img.height());
    let mut transforms = Vec::new();
    for c in 0..img.channels().min(3) {
        let (data, ushort) = wavelet_input(img, c);
        let t = wavelets::transform(&data, h, w, planes, wavelets::TO_PAVE_BSPLINE)
            .ok_or_else(|| Error::param("NbPlans", "wavelet_transform_data: bad plane number"))?;
        transforms.push((t, ushort));
    }
    // each layer being written is an image and its plane: as many at once as the memory holds
    let each = 2 * astrot_seq::parallel::image_mb(w, h, img.channels(), 4);
    let order: Vec<usize> = (0..planes).collect();
    let names = astrot_seq::parallel::map_ordered(&order, astrot_seq::parallel::parallel_images(each, planes), |&k| {
        let mut out = img.clone();
        for (c, (t, ushort)) in transforms.iter().enumerate() {
            let plane = t.plane(k);
            let s = if *ushort { Samples::Words(wavelets::reget_rawdata(plane)) } else { Samples::Floats(plane.to_vec()) };
            cfa::set_plan_plane(&mut out, c, &s);
        }
        let name = format!("layer{k:02}.{}", e.fits_ext);
        astrot_fits::write_image(e.resolve(&name), &out, seqproc::data_type_format(&out))?;
        Ok(name)
    })
    .into_iter()
    .collect::<Result<Vec<_>>>()?;
    Ok(Outcome { messages: vec![format!("Saved {}", names.join(", "))], data: None })
}

// ------------------------------------------------------------------------- gauss, unsharp

#[derive(Debug, Serialize, Deserialize)]
struct UnsharpParams {
    sigma: f64,
    amount: f64,
}

/// Largest kernel the blur will build, 4095 taps. the engine asks OpenCV for `sigma * 8 + 1` taps
/// whatever the size of the image, so a sigma of 1e9 makes it try to allocate 64 GB; AstroT
/// refuses the sizes it cannot allocate instead.
const MAX_KERNEL_TAPS: usize = 4095;

/// `sigma * 8 + 1` rounded to the next odd number: the kernel `getGaussianKernel` builds.
fn kernel_taps(sigma: f64) -> usize {
    (sigma * 8.0 + 1.0).round_ties_even() as i64 as usize | 1
}

/// `unsharp [sigma [amount]] [-sigma=] [-amount=]`: the engine word form and the flag form of
/// the absorbed `gaussianblur` and `unsharpmask` are the same parse. `gauss` reaches here with an
/// amount of zero (its canned argument), so a blur and a sharpening are one tool.
/// `gauss sigma`: the engine's `process_gauss`, `unsharp(&gfit, sigma, 0.0, TRUE)`.
fn parse_gauss(args: &[String]) -> Result<Value> {
    let [a] = args else { return Err(words::usage_err("gauss sigma")) };
    let sigma = strtod_prefix(a)
        .filter(|s| *s > 0.0 && kernel_taps(*s) <= MAX_KERNEL_TAPS)
        .ok_or_else(|| Error::param("sigma", format!("Invalid argument {a}, aborting.")))?;
    ser(&UnsharpParams { sigma, amount: 0.0 })
}

fn parse_unsharp(args: &[String]) -> Result<Value> {
    let bad = |w: &String| Error::param("sigma", format!("Invalid argument {w}, aborting."));
    let mut sigma: Option<f64> = None;
    let mut amount: Option<f64> = None;
    let mut positional = 0usize;
    for a in args {
        if let Some(v) = a.strip_prefix("-sigma=").or_else(|| a.strip_prefix("-radius=")) {
            sigma = Some(strtod_prefix(v).filter(|s| *s > 0.0 && kernel_taps(*s) <= MAX_KERNEL_TAPS).ok_or_else(|| bad(&v.to_string()))?);
        } else if let Some(v) = a.strip_prefix("-amount=") {
            amount = Some(strtod_prefix(v).ok_or_else(|| bad(&v.to_string()))?);
        } else if a.starts_with('-') {
            return Err(Error::param("unsharp", format!("Unknown parameter {a}, aborting.")));
        } else {
            let v = strtod_prefix(a).ok_or_else(|| bad(a))?;
            match positional {
                0 => {
                    if v.is_nan() || v <= 0.0 || kernel_taps(v) > MAX_KERNEL_TAPS {
                        return Err(bad(a));
                    }
                    sigma = Some(v);
                }
                1 => amount = Some(v),
                _ => return Err(words::usage_err("unsharp [sigma [amount]] [-sigma=] [-amount=]")),
            }
            positional += 1;
        }
    }
    let sigma = sigma.ok_or_else(|| words::usage_err("unsharp [sigma [amount]] [-sigma=] [-amount=]"))?;
    // `gauss` is the blur of the family: no amount means no sharpening at all.
    let amount = amount.unwrap_or(if positional == 0 { 0.0 } else { 1.0 });
    ser(&UnsharpParams { sigma, amount })
}

/// Blur every plane of `img` and, with a non-zero amount, blend the blur back in as
/// `src * (1 + amount) + blur * (-amount)` (the engine `unsharp`, OpenCV `GaussianBlur` plus
/// `addWeighted`). Sixteen-bit images stay in OpenCV's fixed-point path, they are not promoted.
pub(crate) fn unsharp_image(img: &mut Image, sigma: f64, amount: f64) {
    let (w, h, cn) = (img.width(), img.height(), img.channels());
    for c in 0..cn {
        let out = match cfa::plan_plane(img, c) {
            Samples::Floats(v) => {
                let mut o = vec![0.0_f32; v.len()];
                astrot_cv::smooth::unsharp_plane_32f(&v, &mut o, w, h, cn, c, sigma, amount);
                Samples::Floats(o)
            }
            Samples::Words(v) => {
                let mut o = vec![0_u16; v.len()];
                astrot_cv::smooth::unsharp_plane_16u(&v, &mut o, w, h, cn, c, sigma, amount);
                Samples::Words(o)
            }
        };
        cfa::set_plan_plane(img, c, &out);
    }
}

fn exec_unsharp(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: UnsharpParams = de(v)?;
    let img = e.image_mut()?;
    unsharp_image(img, p.sigma, p.amount);
    // `gauss` is the blur alone
    Ok(Outcome::msg(if p.amount == 0.0 { "Gaussian filter: processing..." } else { "Unsharp: processing..." }))
}

// ------------------------------------------------------------------------------- ddp

#[derive(Debug, Serialize, Deserialize)]
struct DdpParams {
    level: f64,
    coeff: f64,
    sigma: f64,
}

/// `ddp level coeff sigma`: level in [0, 65535], coeff and sigma non-negative (the engine only
/// checks that the three words parse as numbers and that they are in range).
fn parse_ddp(args: &[String]) -> Result<Value> {
    if args.len() < 3 {
        return Err(words::usage_err("ddp level coeff sigma"));
    }
    let bad = |w: &String, what: &str| Error::param(what, format!("{what} value is incorrect: {w}"));
    let level = strtod_prefix(&args[0]).filter(|v| (0.0..=65535.0).contains(v)).ok_or_else(|| bad(&args[0], "Level"))?;
    let coeff = strtod_prefix(&args[1]).filter(|v| *v >= 0.0).ok_or_else(|| bad(&args[1], "Coeff"))?;
    let sigma = strtod_prefix(&args[2]).filter(|v| *v > 0.0 && kernel_taps(*v) <= MAX_KERNEL_TAPS).ok_or_else(|| bad(&args[2], "Sigma"))?;
    ser(&DdpParams { level, coeff, sigma })
}

/// The engine `ddp`: the image divided by a blurred copy of itself, `coeff * (l * a / (blur + l))`
/// with `l = (WORD) level / 65535`. A float image accepts a level below 1, which is scaled to
/// the 16-bit range first; the blurred copy is used as float with its non-positive samples
/// replaced by `1 / 65535` (`nozero`), so the denominator never vanishes. The result is always
/// 32-bit float, and it is clipped to 1 above and zeroed below -1 by the division, not after
/// the final multiplication by `coeff`.
fn exec_ddp(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: DdpParams = de(v)?;
    let img = e.image_mut()?;
    let is_u8 = img.meta.source_format == Some(SampleFormat::U8) && !img.meta.plan_float;
    let is_float = img.meta.plan_float || matches!(img.meta.source_format, None | Some(SampleFormat::F32 | SampleFormat::F64));
    let mut level = p.level;
    if level < 1.0 && (is_float || is_u8) {
        level *= 65535.0;
    }
    let l = if is_float { (level as f32) * robust::INV_USHRT_MAX_SINGLE } else { (level as u16) as f32 * robust::INV_USHRT_MAX_SINGLE };
    let mut fit = img.clone();
    unsharp_image(&mut fit, p.sigma, 0.0);
    let channels = img.channels();
    let mut denom = Vec::with_capacity(channels);
    for c in 0..channels {
        let mut d = plane_floats(&fit, c);
        crate::parx::each_mut(&mut d[..], |x| {
            *x += l;
            if *x <= 0.0 {
                *x = robust::INV_USHRT_MAX_SINGLE;
            }
        });
        denom.push(d);
    }
    for (c, d) in denom.iter().enumerate() {
        let mut a = plane_floats(img, c);
        imoper(&mut a, d, Op::Div, l);
        crate::parx::each_mut(&mut a[..], |x| {
            *x *= p.coeff as f32;
        });
        if is_u8 {
            crate::parx::each_mut(&mut a[..], |x| {
                *x = ((*x * 255.0).round() / 255.0).clamp(0.0, 1.0);
            });
        }
        cfa::set_plan_plane(img, c, &Samples::Floats(a));
    }
    img.meta.plan_float = !is_u8;
    Ok(Outcome::msg(format!("DDP stretch, threshold: {:.2}, multiplier: {:.2}, sigma: {:.1}", level, p.coeff, p.sigma)))
}

// --------------------------------------------------------------------------- clahe

#[derive(Debug, Serialize, Deserialize)]
struct ClaheParams {
    clip: f64,
    size: i64,
    /// The scripting form of the reference: the same filter, but a monochrome image is cast to the
    /// sixteen-bit range by truncation instead of rounding.
    js: bool,
    /// The reference's CLAHE dialog blends the processed result with the original at this percentage.
    #[serde(default = "clahe_default_opacity")]
    opacity: f64,
}

fn clahe_default_opacity() -> f64 {
    100.0
}

/// `process_clahe`: `clahe clip_limit tileSize`. the engine parses the first word with
/// `g_ascii_strtod` and the second with `g_ascii_strtoull`, and refuses anything that is not
/// strictly positive. `-js` asks for the conversions of the reference scripting process. `-opacity`
/// is the additional setting of the reference dialog (a percentage from 0 to 100).
fn parse_clahe(args: &[String]) -> Result<Value> {
    let mut positional = Vec::new();
    let mut js = false;
    let mut opacity = clahe_default_opacity();
    for arg in args {
        if arg == "-js" {
            js = true;
        } else if let Some(value) = arg.strip_prefix("-opacity=") {
            opacity = value
                .parse::<f64>()
                .ok()
                .filter(|v| (0.0..=100.0).contains(v))
                .ok_or_else(|| Error::param("opacity", "Opacity must be between 0 and 100."))?;
        } else {
            positional.push(arg.as_str());
        }
    }
    if positional.len() < 2 {
        return Err(words::usage_err("clahe [-js] [-opacity=0..100] clip_limit tileSize"));
    }
    let clip = strtod_prefix(positional[0]).filter(|c| *c > 0.0).ok_or_else(|| Error::param("clip_limit", "Clip limit must be > 0."))?;
    let size = c_int_of_strtoull(positional[1]).filter(|s| *s > 0).ok_or_else(|| Error::param("tileSize", "Tile size must be > 0."))?;
    ser(&ClaheParams { clip, size, js, opacity })
}

/// The cast of the reference scripting process: `(uint16_t)(x * 65535.0f)`. The C conversion of a
/// value outside the range of the destination is what the x86 instruction leaves behind, the low
/// sixteen bits of `INT_MIN`, so a sample above one or below zero becomes black, not white.
fn to_word_truncated(v: f32) -> u16 {
    if (0.0..=1.0).contains(&v) { (v * 65535.0) as u16 } else { 0 }
}

/// `saturate_cast<ushort>` of a scaled single precision value, as `convertTo(CV_16U, scale)` does
/// it: the product is taken in single precision (that is the work type OpenCV picks for a `CV_32F`
/// source), rounded half to even and clamped.
fn to_word_scaled(v: f32, scale: f32) -> u16 {
    let r = (v * scale).round_ties_even();
    if r <= 0.0 {
        0
    } else if r >= 65535.0 {
        65535
    } else {
        r as u16
    }
}

/// `cvClahe`: adaptive histogram equalisation. A monochrome image is equalised plane by plane,
/// in the sixteen-bit fixed-point filter OpenCV uses for `CV_16U`. A colour image is converted to
/// Lab first: only the lightness plane is equalised and the two colour axes go back untouched.
pub(crate) fn clahe_image(img: &mut Image, clip: f64, size: usize, js: bool) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    let channels = img.channels();
    let eight = img.meta.source_format == Some(SampleFormat::U8);
    // An eight-bit image carries values 0 to 255 in WORDs, and OpenCV equalises it with the
    // 256-entry table of `CV_8U` (the engine converts the plane down and back up around the call).
    let hist = if eight { 256 } else { 65536 };
    let floats = matches!(cfa::plan_plane(img, 0), Samples::Floats(_));
    if channels < 3 {
        for c in 0..channels {
            let out = match cfa::plan_plane(img, c) {
                Samples::Words(v) => {
                    let mut o = vec![0_u16; v.len()];
                    astrot_cv::clahe::clahe_16u(&v, &mut o, w, h, clip, size, size, hist)
                        .map_err(|reason| Error::param("tileSize", reason))?;
                    Samples::Words(o)
                }
                Samples::Floats(v) => {
                    // `convertTo(CV_16U, USHRT_MAX_DOUBLE)` before, `convertTo(CV_32F,
                    // 1 / USHRT_MAX_DOUBLE)` after: the filter always runs on integers.
                    let words: Vec<u16> = if js {
                        crate::parx::map_collect(&v[..], |&x| to_word_truncated(x))
                    } else {
                        crate::parx::map_collect(&v[..], |&x| to_word_scaled(x, 65535.0))
                    };
                    let mut o = vec![0_u16; words.len()];
                    astrot_cv::clahe::clahe_16u(&words, &mut o, w, h, clip, size, size, 65536)
                        .map_err(|reason| Error::param("tileSize", reason))?;
                    // Back to floats: `convertTo(CV_32F, 1 / USHRT_MAX_DOUBLE)` for the engine, a
                    // plain division by 65535 for the reference scripting process.
                    Samples::Floats(if js {
                        crate::parx::map_collect(&o[..], |&x| f32::from(x) / 65535.0)
                    } else {
                        crate::parx::map_collect(&o[..], |&x| f32::from(x) * (1.0 / 65535.0))
                    })
                }
            };
            cfa::set_plan_plane(img, c, &out);
        }
        return Ok(());
    }
    // Eight-bit colour: `cvClahe_ushort` switches on `bitpix == BYTE_IMG` and runs OpenCV's
    // 8-bit sRGB Lab (`COLOR_BGR2Lab`) with the 256-bin CLAHE on the lightness, then converts
    // back with `COLOR_Lab2BGR`; the words of the engine hold those bytes unchanged. The float
    // Lab path below is the sixteen-bit one, which the engine uses for every other image.
    if eight && !floats {
        let planes: Vec<Vec<u16>> = crate::parx::task_range(3, |c| match cfa::plan_plane(img, c) {
            Samples::Words(v) => v,
            Samples::Floats(_) => Vec::new(),
        });
        if planes.iter().all(|v| v.len() == w * h) {
            let mut bgr = vec![0u8; w * h * 3];
            crate::parx::chunks_mut_enum(&mut bgr[..], 3, |i, px| {
                px[0] = planes[2][i].min(255) as u8;
                px[1] = planes[1][i].min(255) as u8;
                px[2] = planes[0][i].min(255) as u8;
            });
            let mut lab = astrot_cv::lab::bgr_to_lab_srgb_8u(&bgr);
            let light: Vec<u8> = crate::parx::map_collect(lab.as_chunks::<3>().0, |px| px[0]);
            let mut equalised = vec![0u8; w * h];
            astrot_cv::clahe::clahe_8u(&light, &mut equalised, w, h, clip, size, size)
                .map_err(|reason| Error::param("tileSize", reason))?;
            crate::parx::each_mut_zip(lab.as_chunks_mut::<3>().0, &equalised, |px, e| px[0] = *e);
            let out = astrot_cv::lab::lab_to_bgr_srgb_8u(&lab);
            for c in 0..3 {
                let plane: Vec<u16> = crate::parx::map_collect(out.as_chunks::<3>().0, |px| u16::from(px[2 - c]));
                cfa::set_plan_plane(img, c, &Samples::Words(plane));
            }
            return Ok(());
        }
    }
    // Colour: the three planes go to Lab, the lightness is scaled to the sixteen-bit range OpenCV
    // needs (100 becomes 65535), equalised, and put back before the inverse conversion.
    use rayon::prelude::*;
    let planes: Vec<Vec<f32>> = crate::parx::task_range(3, |c| plane_floats(img, c));
    let mut bgr = vec![0.0_f32; w * h * 3];
    crate::parx::chunks_mut_enum(&mut bgr[..], 3, |i, px| {
        px[0] = planes[2][i];
        px[1] = planes[1][i];
        px[2] = planes[0][i];
    });
    let mut lab = vec![0.0_f32; w * h * 3];
    astrot_cv::lab::bgr_to_lab_32f(&bgr, &mut lab, w * h);
    let light: Vec<u16> = lab.par_chunks(3).map(|px| to_word_scaled(px[0], 65535.0 / 100.0)).collect();
    let mut equalised = vec![0_u16; w * h];
    astrot_cv::clahe::clahe_16u(&light, &mut equalised, w, h, clip, size, size, 65536)
        .map_err(|reason| Error::param("tileSize", reason))?;
    lab.par_chunks_mut(3).zip(equalised.par_iter()).for_each(|(px, e)| px[0] = f32::from(*e) * (100.0 / 65535.0));
    let mut out = vec![0.0_f32; w * h * 3];
    astrot_cv::lab::lab_to_bgr_32f_rows(&lab, &mut out, w, h);
    for c in 0..3 {
        let plane: Vec<f32> = out.par_chunks(3).map(|px| px[2 - c]).collect();
        let samples = if floats {
            Samples::Floats(plane)
        } else {
            // `convertTo(CV_16UC3, USHRT_MAX_DOUBLE)`, or a plain conversion for eight-bit data.
            let scale = if eight { 255.0 } else { 65535.0 };
            Samples::Words(crate::parx::map_collect(&plane[..], |&v| to_word_scaled(v, scale)))
        };
        cfa::set_plan_plane(img, c, &samples);
    }
    Ok(())
}

fn exec_clahe(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: ClaheParams = de(v)?;
    if !(0.0..=100.0).contains(&p.opacity) {
        return Err(Error::param("opacity", "Opacity must be between 0 and 100."));
    }
    // With `-mask` the engine blends the result through the mask, once.
    let mask = if v.get("mask").and_then(Value::as_bool).unwrap_or(false) { None } else { e.mask.clone() };
    let (pixels, channels) = {
        let src = e.image()?;
        if mask.as_ref().is_some_and(|m| m.len() != src.pixel_count()) {
            return Err(Error::param("mask", "The mask is not the size of the image, create it again"));
        }
        (src.pixel_count(), src.channels())
    };
    let opacity = p.opacity as f32 * 0.01;
    let original = if opacity < 1.0 || mask.is_some() { Some(e.image()?.clone()) } else { None };
    let img = e.image_mut()?;
    clahe_image(img, p.clip, p.size.max(1) as usize, p.js)?;
    if let Some(original) = original {
        let mask = mask.as_deref();
        let dst = img.data_mut();
        let src = original.data();
        for c in 0..channels {
            let base = c * pixels;
            crate::parx::each_mut_enum(&mut dst[base..base + pixels], |i, v| {
                let alpha = opacity * mask.map_or(1.0, |m| m[i]);
                *v = *v * alpha + src[base + i] * (1.0 - alpha);
            });
        }
    }
    Ok(Outcome::msg(format!("CLAHE: clip limit {:.2}, tile size {}", p.clip, p.size)))
}

/// Plane `c` as the engine holds it in memory, converted to float: WORDs are scaled by 65535
/// (255 for 8-bit images) like `ushort_to_float_bitpix`.
fn plane_floats(img: &Image, c: usize) -> Vec<f32> {
    let inv = if img.meta.source_format == Some(SampleFormat::U8) { 1.0f32 / 255.0 } else { robust::INV_USHRT_MAX_SINGLE };
    match cfa::plan_plane(img, c) {
        Samples::Floats(v) => v,
        Samples::Words(v) => crate::parx::map_collect(&v[..], |&w| f32::from(w) * inv),
    }
}

// ----------------------------------------------------------------------------- epf

#[derive(Debug, Serialize, Deserialize)]
struct EpfParams {
    guided: bool,
    d: f64,
    sigma_col: f64,
    sigma_space: f64,
    modulation: f64,
    guideimage: Option<String>,
}

/// `process_epf`: every argument carries its own flag and all of them are optional, the defaults
/// being a self-guided or bilateral filter with `d` chosen from the spatial sigma, both sigmas at
/// 11 and the full effect of the filter (`mod` 1).
fn parse_epf(args: &[String]) -> Result<Value> {
    let mut p = EpfParams { guided: false, d: 0.0, sigma_col: 11.0, sigma_space: 11.0, modulation: 1.0, guideimage: None };
    for arg in args {
        if arg == "-guided" {
            p.guided = true;
        } else if let Some(v) = arg.strip_prefix("-d=") {
            p.d = strtod_prefix(v).ok_or_else(|| Error::param("-d=", "Invalid argument, aborting."))?;
        } else if let Some(v) = arg.strip_prefix("-si=") {
            p.sigma_col = strtod_prefix(v).ok_or_else(|| Error::param("-si=", "Invalid argument, aborting."))?;
        } else if let Some(v) = arg.strip_prefix("-ss=") {
            p.sigma_space = strtod_prefix(v).ok_or_else(|| Error::param("-ss=", "Invalid argument, aborting."))?;
        } else if let Some(v) = arg.strip_prefix("-mod=") {
            p.modulation = strtod_prefix(v).ok_or_else(|| Error::param("-mod=", "Invalid argument, aborting."))?;
        } else if let Some(v) = arg.strip_prefix("-guideimage=") {
            // Naming a guide image is enough to ask for the guided filter.
            p.guideimage = Some(v.to_string());
            p.guided = true;
        } else {
            return Err(Error::param("epf", format!("Unknown argument {arg}")));
        }
    }
    // A guided filter cannot pick its diameter from the spatial sigma: the engine warns and falls back
    // to five, which then becomes a radius of one (five thirds, truncated).
    if p.guided && p.d == 0.0 {
        p.d = 5.0;
    }
    if !(0.0..=65535.0).contains(&p.sigma_col) || p.sigma_col == 0.0 {
        return Err(Error::param("-si=", "-si= value must be > 0.0 and <= 65535"));
    }
    if p.d < 0.0 || p.d > 20.0 {
        return Err(Error::param("-d=", "-d= value must be > 0.0 and <= 20.0"));
    }
    if p.sigma_space <= 0.0 || p.sigma_space > 32.0 {
        return Err(Error::param("-ss=", "-ss= value must be > 0.0 and <= 32.0"));
    }
    if p.modulation <= 0.0 || p.modulation > 1.0 {
        return Err(Error::param("-mod=", "-mod= value must be > 0.0 and <= 1.0"));
    }
    ser(&p)
}

/// `edge_preserving_filter` of the engine, where the settings are turned into the `radius` and the
/// `eps` of the filter. The sigmas the engine asks for are scaled so that the same numbers behave
/// alike on monochrome and colour images, on sixteen and thirty-two bit ones, and with either of
/// the two filters; the diameter of the guided filter is a third of the diameter of the bilateral
/// one, and `d` of zero means "take it from the spatial sigma".
fn epf_settings(channels: usize, floats: bool, p: &EpfParams) -> (i64, f64) {
    let mut sigma_col = p.sigma_col / 100.0;
    if channels == 1 {
        sigma_col /= 25.0;
        if p.guided {
            sigma_col /= 10.0;
        }
    }
    let mut d = p.d;
    if p.guided {
        sigma_col /= 5.0;
        if d == 0.0 {
            d = p.sigma_space;
        }
        d /= 3.0;
    }
    if floats {
        sigma_col *= 2.0;
    }
    (d as i64, sigma_col * sigma_col)
}

/// The bilateral filter of a plane, its weights in double precision: a pixel and those up to `d / 2` away (up to 1.5 `sigma_space` when `d` is 0, from 1 to 7 of them), the ones past
/// the border as the nearest one inside.
pub(super) fn bilateral_plane(src: &[f32], w: usize, h: usize, d: i32, sigma_col: f64, sigma_space: f64) -> Vec<f32> {
    const LANES: usize = 8;
    const BAND: usize = 32;
    let radius = if d > 0 { (d / 2) as usize } else { (sigma_space * 1.5).ceil() as usize };
    let radius = radius.clamp(1, 7);
    let side = 2 * radius + 1;
    let far = |k: usize| (k as f64 - radius as f64).powi(2);
    let spatial: Vec<f64> =
        (0..side * side).map(|k| (-(far(k / side) + far(k % side)) / (2.0 * sigma_space * sigma_space)).exp()).collect();
    let scale = -1.0 / (2.0 * sigma_col * sigma_col);
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut out, w * BAND, |band, out| {
        // the rows of the band and those around it, each with its border
        let (first, rows) = (band * BAND, out.len() / w);
        let stride = w.next_multiple_of(LANES) + 2 * radius;
        let mut lines = vec![0.0f64; (rows + 2 * radius) * stride];
        for (r, line) in lines.chunks_exact_mut(stride).enumerate() {
            let from = &src[(first + r).saturating_sub(radius).min(h - 1) * w..][..w];
            line[..radius].fill(f64::from(from[0]));
            line[radius..radius + w].iter_mut().zip(from).for_each(|(v, s)| *v = f64::from(*s));
            line[radius + w..].fill(f64::from(from[w - 1]));
        }
        crate::parx::simd(|| {
            for (y, out) in out.chunks_exact_mut(w).enumerate() {
                for (x, out) in out.chunks_mut(LANES).enumerate() {
                    let x = x * LANES;
                    let block = |k: usize| lines[(y + k / side) * stride + x + k % side..].first_chunk::<LANES>();
                    let Some(center) = block(radius * side + radius) else { continue };
                    let (mut sum, mut weight) = ([0.0f64; LANES], [0.0f64; LANES]);
                    for (k, spatial) in spatial.iter().enumerate() {
                        let Some(near) = block(k) else { continue };
                        for i in 0..LANES {
                            let far = near[i] - center[i];
                            let w = crate::parx::weight::exp64(far * far * scale) * spatial;
                            sum[i] += near[i] * w;
                            weight[i] += w;
                        }
                    }
                    for (v, (sum, weight)) in out.iter_mut().zip(sum.iter().zip(&weight)) {
                        *v = (sum / weight.max(1e-12)) as f32;
                    }
                }
            }
        });
    });
    out
}

/// `epf` itself. The filter runs on floats in [0,1] whatever the image is made of, exactly like/// `epf` itself. The filter runs on floats in [0,1] whatever the image is made of, exactly like
/// the `ushort_buffer_to_float` round trip the engine wraps around the OpenCV call, and the result is
/// mixed back with the original when `mod` asks for less than the full effect.
fn epf_image(img: &mut Image, guide: Option<&Image>, p: &EpfParams) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    let channels = img.channels();
    // the distance between two colours is the one of a grey or of a red, green and blue pixel
    if !p.guided && !matches!(channels, 1 | 3) {
        return Err(Error::param("image", "bilateral mode requires a mono or RGB image; no image was modified."));
    }
    // the planes go as `image_to_Mat` orders them: blue, green and red
    let slot = |k: usize| if channels == 3 { 2 - k } else { k };
    let planes_of = |g: &Image| -> Vec<Vec<f32>> { crate::parx::task_range(channels, |k| plane_floats(g, slot(k))) };
    let guide_planes = match guide {
        Some(g) if g.width() != w || g.height() != h => {
            return Err(Error::param("guideimage", "Error: guide image dimensions do not match"));
        }
        Some(g) if g.channels() == channels => planes_of(g),
        // `cvtColor(guide, guide, COLOR_GRAY2BGR)`: the grey guide stands for three planes
        Some(g) if g.channels() == 1 && channels == 3 => vec![plane_floats(g, 0)],
        Some(_) => return Err(Error::param("guideimage", "Error: guide image could not be used")),
        None => Vec::new(),
    };
    let floats = matches!(cfa::plan_plane(img, 0), Samples::Floats(_));
    let planes = planes_of(img);
    let ordered: Vec<&[f32]> = planes.iter().map(|p| &p[..]).collect();
    let mut filtered = if p.guided && !matches!(channels, 1 | 3) {
        planes.clone()
    } else if p.guided {
        let (r, eps) = epf_settings(channels, floats, p);
        let guide: Vec<&[f32]> = (0..channels).filter_map(|k| guide_planes.get(k).or(guide_planes.first())).map(|p| &p[..]).collect();
        astrot_cv::guided::guided_filter(&ordered, (!guide.is_empty()).then_some(&guide[..]), w, h, r, eps)
    } else {
        // bilateral path
        let mut sigma_col = p.sigma_col / 100.0;
        let sigma_space = p.sigma_space;
        if channels == 1 {
            sigma_col /= 25.0;
        }
        if floats {
            sigma_col *= 2.0;
        }
        // d handling: if 0, auto from sigma_space
        let d = if p.d == 0.0 { 0 } else { p.d as i32 };
        // `cvBilateralFilter(fit, d, eps, sigma_space)` with `eps = sigma_col * sigma_col`: OpenCV's
        // `bilateralFilter` on 32-bit floats (L1 colour distance, the exponential table, the
        // reflected border).
        astrot_cv::smooth::bilateral_32f(&ordered, w, h, d.max(0) as usize, sigma_col * sigma_col, sigma_space)
    };
    if p.modulation < 1.0 - f64::EPSILON {
        let (m, rem) = (p.modulation as f32, (1.0 - p.modulation) as f32);
        for (out, src) in filtered.iter_mut().zip(&planes) {
            crate::parx::each_mut_zip(&mut out[..], &src[..], |o, s| *o = m * *o + rem * s);
        }
    }
    drop(planes);
    let eight = img.meta.source_format == Some(SampleFormat::U8);
    let scale = if eight { 255.0 } else { 65535.0 };
    for (k, plane) in filtered.into_iter().enumerate() {
        let c = slot(k);
        let samples = if floats {
            Samples::Floats(plane)
        } else {
            // `float_buffer_to_ushort`: back to the words the image was made of.
            Samples::Words(crate::parx::map_collect(&plane[..], |&v| to_word_plan(v, scale)))
        };
        cfa::set_plan_plane(img, c, &samples);
    }
    Ok(())
}

/// `float_to_ushort_range`: the words the engine turns a filtered plane back into. The scaled value is
/// summed with one half in single precision, clamped and truncated, so a sample sitting on the
/// half goes up and not to the even neighbour.
fn to_word_plan(v: f32, scale: f32) -> u16 {
    let t = v * scale + 0.5;
    if t > 65535.0 {
        65535
    } else if t < 0.0 {
        0
    } else {
        t as u16
    }
}

fn exec_epf(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: EpfParams = de(v)?;
    let guide = match &p.guideimage {
        Some(name) => {
            let path = e.resolve(name);
            Some(astrot_io::load_plan(&path).map_err(|_| Error::param("guideimage", "Error: guide image could not be loaded"))?)
        }
        None => None,
    };
    let img = e.image_mut()?;
    epf_image(img, guide.as_ref(), &p)?;
    let log = if p.guided {
        format!("Guided filtering, d: {:.2}, sigma: {:.2}, modulation: {:.2}", p.d, p.sigma_col, p.modulation)
    } else {
        format!(
            "Bilateral filtering, d: {:.2}, sigma(color): {:.2}, sigma(spatial): {:.2}, modulation: {:.2}",
            p.d, p.sigma_col, p.sigma_space, p.modulation
        )
    };
    Ok(Outcome::msg(format!("Bilateral filter: processing...\n{log}")))
}

// ---- makepsf -----------------------------------------------------------------------------
//
// The engine `process_makepsf` (`src/core/command.c`) and the kernel it builds (`get_kernel` in
// `src/filters/deconvolution.c`, the four shapes in `src/filters/synthstar.c`): the
// deconvolution kernel of the session, made from the stars of the image or from the parameters
// of the line, kept as the engine keeps `com.kernel`, and written to or read from a file.

/// The six forms of the command, as `process_makepsf` reads them.
const MAKEPSF_FORMS: [&str; 6] = ["clear", "load", "save", "blind", "stars", "manual"];

/// The options each form of `makepsf` takes, as the branches of `process_makepsf` define them.
/// `clear`, `load` and `save` take none: the reference stops reading the line after the file
/// name, and AstroT refuses the words it would silently ignore.
const BLIND_OPTIONS: [&str; 7] = ["-l0", "-si", "-multiscale", "-lambda", "-comp", "-ks", "-savepsf"];
const STARS_OPTIONS: [&str; 4] = ["-sym", "-ks", "-savepsf", "-stars"];
const MANUAL_OPTIONS: [&str; 15] = [
    "-gaussian",
    "-moffat",
    "-disc",
    "-airy",
    "-fwhm",
    "-angle",
    "-ratio",
    "-beta",
    "-dia",
    "-fl",
    "-wl",
    "-pixelsize",
    "-obstruct",
    "-ks",
    "-savepsf",
];

/// The options a form accepts, the key being the word up to the `=` for the ones that carry a
/// value.
fn makepsf_options(form: &str) -> &'static [&'static str] {
    match form {
        "blind" => &BLIND_OPTIONS,
        "stars" => &STARS_OPTIONS,
        "manual" => &MANUAL_OPTIONS,
        _ => &[],
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MakePsfParams {
    form: String,
    #[serde(default)]
    file: String,
    #[serde(default)]
    profile: String,
    #[serde(default)]
    fwhm: Option<f64>,
    #[serde(default)]
    angle: Option<f64>,
    #[serde(default)]
    ratio: Option<f64>,
    #[serde(default)]
    beta: Option<f64>,
    #[serde(default)]
    dia: Option<f64>,
    #[serde(default)]
    fl: Option<f64>,
    #[serde(default)]
    wl: Option<f64>,
    #[serde(default)]
    pixelsize: Option<f64>,
    #[serde(default)]
    obstruct: Option<f64>,
    #[serde(default)]
    ks: Option<usize>,
    #[serde(default)]
    savepsf: String,
    #[serde(default)]
    sym: bool,
    /// `makepsf stars -stars=x,y;...`: the stars the kernel is built from, picked on the image.
    #[serde(default)]
    stars: Option<Vec<[f64; 2]>>,
    /// `makepsf blind -l0`: the l0 descent estimator (the default of the reference).
    #[serde(default)]
    blind_l0: bool,
    /// `makepsf blind -si`: the spectral irregularity estimator.
    #[serde(default)]
    blind_si: bool,
    /// `makepsf blind -multiscale`: walk the scales in the l0 estimation.
    #[serde(default)]
    blind_multiscale: bool,
    /// `makepsf blind -lambda=`: the weight of the l0 prior.
    #[serde(default)]
    blind_lambda: Option<f64>,
    /// `makepsf blind -comp=`: the compensation factor of the spectral irregularity method.
    #[serde(default)]
    blind_comp: Option<f64>,
}

/// `-stars=x,y;x,y`: the stars picked on the image, in pixels with the origin at the top left.
fn parse_star_points(v: &str) -> Result<Vec<[f64; 2]>> {
    let mut out = Vec::new();
    for pair in v.split([';', '|']).map(str::trim).filter(|s| !s.is_empty()) {
        let (a, b) = pair.split_once(',').ok_or_else(|| Error::param("stars", format!("{pair} is not a x,y point, aborting.")))?;
        let x: f64 = a.trim().parse().map_err(|_| Error::param("stars", format!("{pair} is not a x,y point, aborting.")))?;
        let y: f64 = b.trim().parse().map_err(|_| Error::param("stars", format!("{pair} is not a x,y point, aborting.")))?;
        out.push([x, y]);
    }
    if out.is_empty() {
        return Err(Error::param("stars", "the star list is empty, aborting."));
    }
    Ok(out)
}

/// The engine checks every number of `makepsf manual` against a range and stops on the first that
/// is out of it.
fn makepsf_range(v: &str, key: &str, lo: f64, hi: f64, lo_closed: bool, hi_closed: bool) -> Result<f64> {
    let x: f64 = v.parse().map_err(|_| Error::param(key, format!("{v} is not a number, aborting.")))?;
    let bad_lo = if lo_closed { x < lo } else { x <= lo };
    let bad_hi = if hi_closed { x > hi } else { x >= hi };
    if bad_lo || bad_hi {
        let (open, close) = if lo_closed { ("[", "]") } else { ("]", "]") };
        let close = if hi_closed { close } else { "[" };
        return Err(Error::param(key, format!("must be in {open}{lo},{hi}{close}, aborting.")));
    }
    Ok(x)
}

fn parse_makepsf(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let form = pos.first().ok_or_else(|| words::usage_err("makepsf clear|load <file>|save <file>|stars|manual [<options>]"))?.to_string();
    if !MAKEPSF_FORMS.contains(&form.as_str()) {
        return Err(Error::param("makepsf", format!("unknown form {form}, aborting.")));
    }
    let mut p = MakePsfParams {
        form: form.clone(),
        file: String::new(),
        profile: "gaussian".to_string(),
        fwhm: None,
        angle: None,
        ratio: None,
        beta: None,
        dia: None,
        fl: None,
        wl: None,
        pixelsize: None,
        obstruct: None,
        ks: None,
        savepsf: String::new(),
        sym: false,
        stars: None,
        blind_l0: false,
        blind_si: false,
        blind_multiscale: false,
        blind_lambda: None,
        blind_comp: None,
    };
    if form == "load" || form == "save" {
        p.file = pos.get(1).map(|s| s.to_string()).unwrap_or_default();
    }
    // `load` and `save` read their file name from the second word, the options follow it.
    let rest = if (form == "load" || form == "save") && args.len() > 1 { &args[2..] } else { &args[1..] };
    let allowed = makepsf_options(&form);
    for a in rest {
        let key = a.split('=').next().unwrap_or(a.as_str());
        if !allowed.contains(&key) {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
        if let Some(v) = a.strip_prefix("-ks=") {
            p.ks = Some(v.parse().map_err(|_| Error::param("ks", format!("{v} is not a kernel size, aborting.")))?);
        } else if let Some(v) = a.strip_prefix("-savepsf=") {
            p.savepsf = v.to_string();
        } else if let Some(v) = a.strip_prefix("-fwhm=") {
            p.fwhm = Some(makepsf_range(v, "fwhm", 0.0, 100.0, false, true)?);
        } else if let Some(v) = a.strip_prefix("-angle=") {
            p.angle = Some(makepsf_range(v, "angle", -360.0, 360.0, false, true)?);
        } else if let Some(v) = a.strip_prefix("-ratio=") {
            p.ratio = Some(makepsf_range(v, "ratio", 1.0, 5.0, true, true)?);
        } else if let Some(v) = a.strip_prefix("-beta=") {
            p.beta = Some(makepsf_range(v, "beta", 0.0, 10.0, false, true)?);
        } else if let Some(v) = a.strip_prefix("-dia=") {
            p.dia = Some(makepsf_range(v, "dia", 0.0, 5000.0, false, true)?);
        } else if let Some(v) = a.strip_prefix("-fl=") {
            p.fl = Some(makepsf_range(v, "fl", 0.0, 60000.0, false, true)?);
        } else if let Some(v) = a.strip_prefix("-wl=") {
            p.wl = Some(makepsf_range(v, "wl", 100.0, 30000.0, true, true)?);
        } else if let Some(v) = a.strip_prefix("-pixelsize=") {
            p.pixelsize = Some(makepsf_range(v, "pixelsize", 1.0, 30.0, true, true)?);
        } else if let Some(v) = a.strip_prefix("-obstruct=") {
            p.obstruct = Some(makepsf_range(v, "obstruct", 0.0, 100.0, true, false)?);
        } else if a == "-gaussian" {
            p.profile = "gaussian".to_string();
        } else if a == "-moffat" {
            p.profile = "moffat".to_string();
        } else if a == "-disc" {
            p.profile = "disc".to_string();
        } else if a == "-airy" {
            p.profile = "airy".to_string();
        } else if a == "-sym" {
            p.sym = true;
        } else if let Some(v) = a.strip_prefix("-stars=") {
            p.stars = Some(parse_star_points(v)?);
        } else if a == "-l0" {
            p.blind_l0 = true;
        } else if a == "-si" {
            p.blind_si = true;
        } else if a == "-multiscale" {
            p.blind_multiscale = true;
        } else if let Some(v) = a.strip_prefix("-lambda=") {
            // `process_makepsf`: the range is checked against 1e5 but the message says ]0,10000[.
            let lambda = makepsf_range(v, "lambda", 0.0, 1e5, true, true)?;
            p.blind_lambda = Some(lambda);
        } else if let Some(v) = a.strip_prefix("-comp=") {
            p.blind_comp = Some(makepsf_range(v, "compensation factor", 1.0, 1e5, true, true)?);
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&p)
}

/// `makedisc`: a disc of the given width, one inside, nothing outside, and on the ring between
/// the two the share of the pixel the disc covers. the engine draws ten thousand points inside each
/// pixel of that ring and counts; AstroT draws the same ten thousand points from a fixed
/// sequence, so the kernel is the same every time it is made.
fn make_disc(psf: &mut [f32], size: usize, width: f64) {
    let half = (size - 1) / 2;
    const ITER: usize = 10_000;
    let radius = width / 2.0;
    let radiussq = radius * radius;
    let soldradsq = (radius - 0.5).powi(2);
    let zeroradsq = (radius + 0.5).powi(2);
    crate::parx::chunks_mut_enum(&mut (psf)[..], size, |y, row_out| {
        if y >= size {
            return;
        }
        for x in 0..size {
            let xf = x as f64 - half as f64;
            let yf = y as f64 - half as f64;
            let pixradsq = xf * xf + yf * yf;
            row_out[x] = if pixradsq < soldradsq {
                1.0
            } else if pixradsq > zeroradsq {
                0.0
            } else {
                let mut count = 0usize;
                let mut r = 0x9E3779B9u64.wrapping_add((x as u64) << 32).wrapping_add(y as u64);
                for _ in 0..ITER {
                    r ^= r << 13;
                    r ^= r >> 7;
                    r ^= r << 17;
                    let xr = ((r >> 11) as f64) / ((1u64 << 53) as f64);
                    r ^= r << 13;
                    r ^= r >> 7;
                    r ^= r << 17;
                    let yr = ((r >> 11) as f64) / ((1u64 << 53) as f64);
                    let px = xf + xr;
                    let py = yf + yr;
                    if px * px + py * py < radiussq {
                        count += 1;
                    }
                }
                count as f32 / ITER as f32
            };
        }
    });
}

/// Bessel `J1`, the rational approximations of Hart (the ones the engine's library `j1` uses for
/// the Airy disc), good to a few parts in ten million.
fn bessel_j1(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 8.0 {
        let y = x * x;
        let p1 = x
            * (72_362_614_232.0
                + y * (-7_895_059_235.0 + y * (242_396_853.1 + y * (-2_972_611.439 + y * (15_704.482_60 + y * (-30.160_366_06))))));
        let p2 = 144_725_228_442.0 + y * (2_300_535_178.0 + y * (18_583_304.74 + y * (99_447.433_94 + y * (376.999_139_7 + y))));
        p1 / p2
    } else {
        let z = 8.0 / ax;
        let y = z * z;
        let xx = ax - 2.356_194_490_192_345;
        let p1 = 1.0 + y * (0.183_105e-2 + y * (-0.351_639_649_6e-4 + y * (0.245_752_017_4e-5 + y * (-0.240_337_019e-6))));
        let p2 = 0.046_874_999_95 + y * (-0.200_269_087_3e-3 + y * (0.844_919_909_6e-5 + y * (-0.882_289_87e-6 + y * 0.105_787_412e-6)));
        let ans = (TWO_OVER_PI_CEPHE / ax).sqrt() * (xx.cos() * p1 - z * xx.sin() * p2);
        if x < 0.0 { -ans } else { ans }
    }
}

/// The Cephes constant `2/pi` as Cephes writes it, `0.636619772`: the value is kept at the
/// precision of `j1.c` so the Bessel function returns the same bits, which `std::f64::consts::FRAC_2_PI`
/// (0.6366197723675814) would not. The lint is allowed here because the difference is the point.
#[allow(clippy::approx_constant)]
const TWO_OVER_PI_CEPHE: f64 = 0.636_619_772;

/// `makeairy`: the diffraction figure of a circular aperture of `dia` millimetres at `fl`
/// millimetres of focal length, for light of `wl` nanometres on pixels of `pixelsize` microns,
/// with a central obstruction of `obstruct` per cent of the diameter.
fn make_airy(psf: &mut [f32], size: usize, wl: f64, dia: f64, fl: f64, pixelsize: f64, obstruct: f64) {
    let half = (size - 1) / 2;
    let wavelength = wl * 1e-9;
    let aperture = dia * 1e-3;
    let focal = fl * 1e-3;
    let pixel = pixelsize * 1e-6;
    let obstruction = obstruct / 100.0;
    let obscorr = if obstruction > 0.0 { 1.0 / (1.0 - obstruction * obstruction).powi(2) } else { 1.0 };
    let constant = (2.0 * std::f64::consts::PI * (aperture / 2.0) / wavelength) * (1.0 / focal);
    crate::parx::chunks_mut_enum(&mut (psf)[..], size, |y, row_out| {
        if y >= size {
            return;
        }
        for x in 0..size {
            let xf = (x as f64 - half as f64) * pixel;
            let yf = (y as f64 - half as f64) * pixel;
            let q = constant * (xf * xf + yf * yf).sqrt();
            row_out[x] = if q == 0.0 {
                1.0
            } else if obstruction == 0.0 {
                let v = 2.0 * bessel_j1(q) / q;
                (v * v) as f32
            } else {
                let v = 2.0 / q * (bessel_j1(q) - obstruction * bessel_j1(obstruction * q));
                (obscorr * v * v) as f32
            };
        }
    });
}

/// The size of the kernel: the one of the line, or the engine's fifteen, never smaller than four
/// times the full width at half maximum when it comes from the stars, always odd.
fn kernel_size(e: &Engine, ks: Option<usize>, fwhm: Option<f64>) -> Result<usize> {
    let mut ks = ks.unwrap_or(15);
    let limit = e.image().map(|i| i.width().min(i.height())).unwrap_or(usize::MAX);
    if let Some(f) = fwhm
        && ks < (f * 4.0) as usize
    {
        let mut new = (f * 4.0) as usize;
        if new.is_multiple_of(2) {
            new += 1;
        }
        ks = new;
    }
    if ks < 3 || ks.is_multiple_of(2) || ks > limit {
        return Err(Error::param("ks", "must be odd and between 3 and the smallest side of the image, aborting."));
    }
    Ok(ks)
}

// Signature kept as the reference writes it, argument for argument.
#[allow(clippy::too_many_arguments)]
fn makepsf_kernel(
    e: &mut Engine,
    p: &MakePsfParams,
    ks: usize,
    profile: &str,
    fwhm: f64,
    beta: f64,
    ratio: f64,
    angle: f64,
) -> Result<Outcome> {
    let mut messages = Vec::new();
    if profile == "airy" {
        if p.fl.unwrap_or(1.0) == 1.0 {
            messages.push("Warning: focal length appears likely to be incorrect. Continuing anyway...".to_string());
        }
        if p.dia.unwrap_or(1.0) == 1.0 {
            messages.push("Warning: diameter appears likely to be incorrect. Continuing anyway...".to_string());
        }
        if p.pixelsize.unwrap_or(0.1) == 0.1 {
            messages.push("Warning: sensor pixel size appears likely to be incorrect. Continuing anyway...".to_string());
        }
    }
    let mut data = vec![0f32; ks * ks];
    match profile {
        "moffat" => make_moffat(&mut data, ks, fwhm as f32, 1.0, 0.5, -0.5, beta as f32, ratio as f32, -(angle as f32)),
        "disc" => make_disc(&mut data, ks, fwhm),
        "airy" => make_airy(
            &mut data,
            ks,
            p.wl.unwrap_or(525.0),
            p.dia.unwrap_or(1.0),
            p.fl.unwrap_or(1.0),
            p.pixelsize.unwrap_or(0.1),
            p.obstruct.unwrap_or(0.0),
        ),
        _ => make_gaussian(&mut data, ks, fwhm as f32, 1.0, 0.5, -0.5, ratio as f32, -(angle as f32)),
    }
    e.kernel = Some(crate::Kernel { size: ks, channels: 1, orientation: image_orientation(e), data });
    messages.push("Deconvolution PSF generated.".to_string());
    Ok(Outcome { messages, ..Outcome::default() })
}

/// `makepsf blind`: the PSF estimated from the frame alone, by the l0 descent estimator of
/// Anger, Delbracio and Facciolo (`filters/deconvolution/estimate_kernel.cpp`) or, with `-si`,
/// by the spectral irregularity one of Goldstein and Fattal (`gf_estimate.cpp`).
///
/// The options, the messages and the order in which they are printed are the ones of
/// `process_makepsf` and `estimate_only`; the kernel is kept in the session like any other PSF,
/// and `-savepsf=` writes it as `makepsf save` does.
fn blind_kernel(e: &mut Engine, p: &MakePsfParams) -> Result<Outcome> {
    if p.blind_si && p.blind_l0 {
        return Err(Error::param("makepsf blind", "the l0 and the spectral irregularity methods exclude each other, aborting."));
    }
    let img = e.image()?;
    let (width, height, channels) = (img.width(), img.height(), img.channels());
    let mut messages = vec!["Blind kernel estimation:".to_string()];
    // `reset_conv_args` starts from the l0 method; `-si` moves to the other one.
    if p.blind_si {
        messages.push("spectral irregularity method".to_string());
    } else {
        messages.push("ℓ0 descent prior method".to_string());
    }
    if p.blind_multiscale {
        messages.push("multiscale estimation".to_string());
    }
    // `-ks=` must be odd and fit in the frame, exactly the check of the reference parser.
    let ks = match p.ks {
        Some(ks) => {
            if ks < 3 || ks % 2 == 0 || ks > width.min(height) {
                return Err(Error::param("ks", "must be odd and between 3 and minimum of (image height, image width), aborting."));
            }
            ks
        }
        None => 15,
    };
    let mut planes = Vec::with_capacity(width * height * channels);
    for c in 0..channels {
        planes.extend_from_slice(
            img.plane(c)
                .ok_or_else(|| Error::Internal { op: "makepsf blind".into(), message: "a channel of the image is missing".into() })?,
        );
    }
    let (data, size) = if p.blind_si {
        // `-lambda=` sets both the intermediate and the final deconvolution weight, `-comp=`
        // the compensation factor of the projections.
        let mut opts = astrot_ops::blind_si::BlindSiOptions { kernel_size: ks, ..Default::default() };
        if let Some(lambda) = p.blind_lambda {
            opts.intermediate_weight = lambda;
            opts.final_weight = lambda;
        }
        if let Some(comp) = p.blind_comp {
            opts.compensation_factor = comp;
        }
        let (kernel, report) = astrot_ops::blind_si::estimate_kernel_si(&planes, width, height, channels, &opts)?;
        messages.extend(report.messages);
        (kernel, report.kernel_size)
    } else {
        let mut opts = astrot_ops::blind::BlindL0Options { kernel_size: ks, multiscale: p.blind_multiscale, ..Default::default() };
        if let Some(lambda) = p.blind_lambda {
            opts.lambda = lambda as f32;
        }
        let (kernel, report) = astrot_ops::blind::estimate_kernel_l0(&planes, width, height, channels, &opts)?;
        messages.extend(report.messages);
        (kernel, report.kernel_size)
    };
    messages.push("Kernel estimation complete.".to_string());
    let sum: f32 = data.iter().sum();
    if sum <= 0.0 {
        return Err(Error::param("makepsf blind", "the estimation returned an empty PSF, aborting."));
    }
    e.kernel = Some(crate::Kernel { size, channels: 1, orientation: image_orientation(e), data });
    messages.push("Deconvolution PSF generated.".to_string());
    if !p.savepsf.is_empty() {
        let saved = save_kernel_cmd(e, &p.savepsf)?;
        messages.extend(saved.messages);
    }
    Ok(Outcome { messages, ..Outcome::default() })
}

/// `calculate_parameters` and the `PSF_STARS` branch of `get_kernel`: the Gaussian or Moffat
/// whose width, angle and beta are the averages of the stars the session measured. As in the
/// reference the saturated stars are left out of the average, and a list made only of them
/// keeps the defaults `reset_conv_args` gives the parameters (3.0 pixels of width, beta 4.5,
/// ratio one, angle zero). The kernel is `args.ks` wide, fifteen unless a kernel is there.
pub(super) fn kernel_from_stars(
    stars: &[astrot_register::PsfStar],
    ks: Option<usize>,
    limit: usize,
) -> Result<Option<(crate::Kernel, Vec<String>)>> {
    let Some(first) = stars.first() else {
        return Ok(None);
    };
    let profile = match first.profile {
        astrot_register::Profile::Gaussian => "gaussian",
        _ => "moffat",
    };
    let (mut fwhmx, mut fwhmy, mut beta, mut angle, mut n) = (0.0, 0.0, 0.0, 0.0, 0usize);
    for s in stars.iter().filter(|s| !s.has_saturated) {
        fwhmx += s.fwhmx;
        fwhmy += s.fwhmy;
        beta += s.beta;
        angle += s.angle;
        n += 1;
    }
    let (fwhmx, _fwhmy, beta, angle, ratio) = if n == 0 {
        // No star could be averaged: the parameters stay at their reset values.
        (3.0, 3.0, 4.5, 0.0, 1.0)
    } else {
        let fwhmx = fwhmx / n as f64;
        let fwhmy = fwhmy / n as f64;
        (fwhmx, fwhmy, beta / n as f64, angle / n as f64, if fwhmy > 0.0 { fwhmx / fwhmy } else { 1.0 })
    };
    let size = ks.unwrap_or(15);
    if size < 3 || size.is_multiple_of(2) || size > limit {
        return Err(Error::param("ks", "must be odd and between 3 and the smallest side of the image, aborting."));
    }
    let mut data = vec![0f32; size * size];
    if profile == "moffat" {
        make_moffat(&mut data, size, fwhmx as f32, 1.0, 0.5, -0.5, beta as f32, ratio as f32, -(angle as f32));
    } else {
        make_gaussian(&mut data, size, fwhmx as f32, 1.0, 0.5, -0.5, ratio as f32, -(angle as f32));
    }
    let messages = vec![format!("Using the PSF of the stars the session measured: {} averaged, width {fwhmx:.3}, kernel size {size}.", n)];
    Ok(Some((crate::Kernel { size, channels: 1, orientation: RowOrder::Unspecified, data }, messages)))
}

/// `get_kernel` of `deconvolution.c` for the case that has no PSF yet: the stars of the session
/// when there are some (the `PSF_STARS` branch), otherwise the blind estimation with the
/// defaults of the reference (`PSF_BLIND`, `makepsf blind`).
pub(super) fn deconvolution_kernel(e: &mut Engine) -> Result<(crate::Kernel, Vec<String>)> {
    let limit = {
        let img = e.image()?;
        img.width().min(img.height())
    };
    if let Some((kernel, messages)) = kernel_from_stars(&e.stars, None, limit)? {
        let orientation = image_orientation(e);
        let mut kernel = kernel;
        kernel.orientation = orientation;
        e.kernel = Some(kernel.clone());
        return Ok((kernel, messages));
    }
    let out = blind_kernel(
        e,
        &MakePsfParams {
            form: "blind".to_string(),
            file: String::new(),
            profile: "gaussian".to_string(),
            fwhm: None,
            angle: None,
            ratio: None,
            beta: None,
            dia: None,
            fl: None,
            wl: None,
            pixelsize: None,
            obstruct: None,
            ks: None,
            savepsf: String::new(),
            sym: false,
            stars: None,
            blind_l0: false,
            blind_si: false,
            blind_multiscale: false,
            blind_lambda: None,
            blind_comp: None,
        },
    )?;
    let kernel = e
        .kernel
        .clone()
        .ok_or_else(|| Error::Internal { op: "deconvolution".into(), message: "the blind estimation left no kernel".into() })?;
    Ok((kernel, out.messages))
}

/// `makepsf manual`: the kernel of the shape and the parameters of the line./// `makepsf manual`: the kernel of the shape and the parameters of the line.
fn manual_kernel(e: &mut Engine, p: &MakePsfParams) -> Result<Outcome> {
    let ks = kernel_size(e, p.ks, None)?;
    let mut out =
        makepsf_kernel(e, p, ks, &p.profile, p.fwhm.unwrap_or(3.0), p.beta.unwrap_or(4.5), p.ratio.unwrap_or(1.0), p.angle.unwrap_or(0.0))?;
    out.messages.insert(0, "Manual PSF generation:".to_string());
    Ok(out)
}

/// `makepsf stars` and `calculate_parameters`: the stars of the green channel are found, the
/// full widths, the betas and the angles of those that are not saturated are averaged, and the
/// kernel is the Moffat or the Gaussian of the average star.
fn stars_kernel(e: &mut Engine, p: &MakePsfParams) -> Result<Outcome> {
    let img = e.image()?;
    let layer = if img.channels() > 1 { 1 } else { 0 };
    let mut sf = e.starfinder;
    sf.min_a = 0.07;
    sf.max_a = 0.7;
    sf.profile = astrot_register::Profile::Moffat;
    let (data, ushort) = super::stars::layer_samples(img, layer);
    let (st, _) = image_statistics(img, layer as i32, None, STATS_BASIC)?;
    let Some(st) = st else {
        return Err(Error::param("makepsf stars", "the statistics of the image could not be computed, aborting."));
    };
    let lay = astrot_register::Layer {
        data: &data,
        width: img.width(),
        height: img.height(),
        mono: img.channels() == 1,
        ushort,
        byte: cfa::plan_depth(img) == Depth::Byte,
        median: st.median,
        bgnoise: st.bgnoise,
        max: st.max,
        norm_value: st.norm_value,
    };
    let res = astrot_register::find_stars(&lay, layer, &sf, None);
    let mut messages = vec!["No stars detected. Finding suitable non-saturated stars...".to_string()];
    let mut fwhmx = 0.0;
    let mut fwhmy = 0.0;
    let mut beta = 0.0;
    let mut angle = 0.0;
    let mut n = 0usize;
    let profile = match res.stars.first() {
        Some(s) if s.profile == astrot_register::Profile::Gaussian => "gaussian".to_string(),
        _ => "moffat".to_string(),
    };
    // The stars picked on the image, each one matched to the closest non saturated detection
    // (`xpos`/`ypos` count the row from the bottom of the frame, the picked point from the top).
    let picked: Option<Vec<usize>> = p.stars.as_ref().map(|points| {
        let tol = 4.0_f64.max(p.ks.map_or(0.0, |ks| ks as f64 / 2.0));
        let h = img.height() as f64;
        let mut kept: Vec<usize> = Vec::new();
        for [x, y] in points {
            let best = res
                .stars
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.has_saturated)
                .map(|(i, s)| (i, ((s.xpos - x).powi(2) + (h - s.ypos - y).powi(2)).sqrt()))
                .filter(|(_, d)| *d <= tol)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = best
                && !kept.contains(&i)
            {
                kept.push(i);
            }
        }
        kept
    });
    if picked.as_ref().is_some_and(Vec::is_empty) {
        return Err(Error::param("makepsf stars", "no star of the image matches the points picked on it, aborting."));
    }
    for (i, s) in res.stars.iter().enumerate() {
        if s.has_saturated {
            continue;
        }
        if picked.as_ref().is_some_and(|list| !list.contains(&i)) {
            continue;
        }
        fwhmx += s.fwhmx;
        fwhmy += s.fwhmy;
        beta += s.beta;
        angle += s.angle;
        n += 1;
    }
    if n == 0 {
        return Err(Error::param("makepsf stars", "no suitable star detectable in this image, aborting."));
    }
    let fwhm = fwhmx / n as f64;
    let fwhmy = fwhmy / n as f64;
    let beta = beta / n as f64;
    let angle = angle / n as f64;
    let ratio = if p.sym { 1.0 } else { fwhm / fwhmy };
    messages.push(match &picked {
        Some(list) => format!("Found {} star(s) picked on the image.", list.len()),
        None => format!("Found {n} suitably bright, non-saturated stars."),
    });
    // The engine enlarges a kernel too small for the star it has measured, whether `-ks=` was given
    // or not (`force_ks` is never set in `process_makepsf`).
    let ks = kernel_size(e, p.ks, Some(fwhm))?;
    if p.ks.is_none() && ks > 15 {
        messages.push(format!(
            "Kernel size not large enough to fit PSF generated from detected stars. Increasing kernel size to {ks}. To override, specify kernel size using the -ks= option."
        ));
    }
    let mut out = makepsf_kernel(e, p, ks, &profile, fwhm, beta, ratio, angle)?;
    messages.append(&mut out.messages);
    Ok(Outcome { messages, ..Outcome::default() })
}

/// The engine's image orientation used by deconvolution. A FITS row-order card takes precedence;
/// raster images without such a card are top-down, while ordinary FITS files are unspecified.
pub(super) fn image_orientation(e: &Engine) -> RowOrder {
    let Ok(image) = e.image() else {
        return RowOrder::Unspecified;
    };
    match image.meta.get_str("ROWORDER").map(str::trim) {
        Some("TOP-DOWN") => RowOrder::TopDown,
        Some("BOTTOM-UP") => RowOrder::BottomUp,
        _ if image.meta.row_order != RowOrder::Unspecified => image.meta.row_order,
        _ if image.meta.display_top_down => RowOrder::TopDown,
        _ => RowOrder::Unspecified,
    }
}

pub(super) fn flip_kernel_vertical(data: &mut [f32], size: usize, channels: usize) {
    let original = data.to_vec();
    for channel in 0..channels {
        let plane = channel * size * size;
        for y in 0..size {
            let src = plane + y * size;
            let dst = plane + (size - 1 - y) * size;
            data[dst..dst + size].copy_from_slice(&original[src..src + size]);
        }
    }
}

/// `save_kernel`: the kernel is always written bottom up, as the engine writes it.
fn save_kernel_cmd(e: &Engine, file: &str) -> Result<Outcome> {
    let Some(k) = e.kernel.as_ref() else {
        return Err(Error::param("makepsf save", "no PSF has been computed, nothing to save."));
    };
    if ![".fit", ".fits", ".fts", ".tif"].iter().any(|x| file.ends_with(x)) {
        return Err(Error::param("makepsf save", "filename must have the extension \".fit\", \".fits\", \".fts\" or \".tif\", aborting."));
    }
    let mut data = k.data.clone();
    if k.orientation == RowOrder::TopDown {
        flip_kernel_vertical(&mut data, k.size, k.channels);
    }
    // `new_fit_image`: the kernel file starts with every keyword at zero.
    let mut img = Image::from_planar(k.size, k.size, k.channels, data)?;
    img.meta.zeroed_keywords = true;
    let tiff = file.ends_with(".tif");
    let path = e.resolve(file);
    astrot_io::save(
        &path,
        &img,
        &astrot_io::SaveOptions {
            format: Some(if tiff { astrot_io::FileFormat::Tiff } else { astrot_io::FileFormat::Fits }),
            sample: SampleFormat::F32,
            ..Default::default()
        },
    )?;
    Ok(Outcome::msg(format!("Saving PSF: {}", path.display())))
}

/// `load_kernel`: the file must hold a square image; an even one loses a row and a column, a
/// colour kernel read for a monochrome image is desaturated, and the rows are turned over when
/// the image of the session is held top down.
pub(super) fn load_kernel_cmd(e: &mut Engine, file: &str) -> Result<Outcome> {
    if file.is_empty() {
        return Err(words::usage_err("makepsf load <file>"));
    }
    let path = super::io::find_input(e, file)?;
    let img = astrot_io::load_plan(&path)?;
    if img.width() != img.height() {
        return Err(Error::param("makepsf load", "the PSF file does not contain a square PSF, aborting."));
    }
    let mut messages = Vec::new();
    let orig = img.width();
    let size = if orig % 2 == 0 {
        messages.push(format!(
            "Warning: PSF file is even ({orig} x {orig}). PSFs should always be odd. Cropping by 1 pixel in each direction. This may not produce optimum results."
        ));
        orig - 1
    } else {
        orig
    };
    let channels = img.channels();
    let mut data = vec![0f32; size * size * channels];
    let planes: Vec<&[f32]> = img.planes().collect();
    for c in 0..channels {
        for y in 0..size {
            for x in 0..size {
                data[y * size + x + c * size * size] = planes[c][y * orig + x];
            }
        }
    }
    // `load_kernel` starts with a bottom-up PSF and flips at load only for a TOP-DOWN image.
    // The later deconvolution orientation check handles BOTTOM-UP versus unspecified images.
    let target_orientation = image_orientation(e);
    let orientation = if target_orientation == RowOrder::TopDown {
        flip_kernel_vertical(&mut data, size, channels);
        RowOrder::TopDown
    } else {
        RowOrder::BottomUp
    };
    let channels = if e.image().map(|i| i.channels()).unwrap_or(1) < channels {
        messages.push(
            "The selected PSF is RGB but the loaded image is monochrome. The PSF will be converted to monochrome (luminance).".to_string(),
        );
        let mut mono = vec![0f32; size * size];
        crate::parx::each_mut_enum(&mut mono[..size * size], |i, mono_at| {
            let mut v = 0.0;
            for c in 0..channels {
                v += data[i + c * size * size];
            }
            (*mono_at) = v / channels as f32;
        });
        data = mono;
        1
    } else {
        channels
    };
    e.kernel = Some(crate::Kernel { size, channels, orientation, data });
    messages.push(format!("PSF loaded: {size} x {size}, {channels} channel(s)"));
    Ok(Outcome { messages, ..Outcome::default() })
}

fn exec_makepsf(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: MakePsfParams = de(v)?;
    let mut out = match p.form.as_str() {
        "clear" => {
            e.kernel = None;
            Outcome::msg("Deconvolution kernel cleared.")
        }
        "load" => load_kernel_cmd(e, &p.file)?,
        "save" => save_kernel_cmd(e, &p.file)?,
        "blind" => blind_kernel(e, &p)?,
        "stars" => stars_kernel(e, &p)?,
        _ => manual_kernel(e, &p)?,
    };
    if !p.savepsf.is_empty() {
        let saved = save_kernel_cmd(e, &p.savepsf)?;
        out.messages.extend(saved.messages);
    }
    Ok(out)
}

// ---- unclipstars -------------------------------------------------------------------------
//
// The engine `unclip` (`process_unclip` in `src/core/command.c`) and
// `reprofile_saturated_stars` (`src/filters/synthstar.c`): the saturated stars of the image,
// the ones whose core is a flat plateau, are given their profile back. The stars are measured
// channel by channel with the finder of the session; for each clipped one a Gaussian of the
// width and the angle that were measured is drawn on the plateau, and where the image is
// already up to the saturation level the model replaces it, so the core is a peak again
// instead of a table top. The result is scaled back under one if it went over.

/// What `reprofile_saturated_stars` keeps of a clipped star before it touches the image.
struct ClippedStar {
    xpos: f64,
    ypos: f64,
    fwhmx: f64,
    fwhmy: f64,
    angle: f64,
    a: f64,
    b: f64,
    sat: f64,
}

/// The engine `replace_sat_star_in_buffer`: the model of the star is added to the image where the
/// samples are at the saturation level and left out where they are not, the blend being
/// `orig / sat` on the way up to it, and nothing is ever taken away.
///
/// `x` and `y` are the position of the star measured from the top left of the image, as the
/// finder reports it, and the buffer is indexed the way the engine indexes it (`dimy - yy` from a
/// row count that starts at the bottom, which is AstroT's own order too when the image is held
/// that way round).
// Signature kept as the reference writes it, argument for argument.
#[allow(clippy::too_many_arguments)]
fn replace_sat_star(plane: &mut [f32], w: usize, h: usize, top_down: bool, psf: &[f32], size: usize, x: f64, y: f64, sat: f32) {
    let half = (size - 1) / 2;
    for psfy in 0..size {
        for psfx in 0..size {
            let xx = (x + psfx as f64 - half as f64) as i64;
            let yy = (y + psfy as f64 - half as f64) as i64;
            if xx < 0 || xx >= w as i64 || yy <= 0 || yy > h as i64 {
                continue;
            }
            let idx = if top_down { ((yy - 1) * w as i64 + xx) as usize } else { ((h as i64 - yy) * w as i64 + xx) as usize };
            let orig = plane[idx];
            let synth = psf[psfy * size + psfx];
            let factor = if orig < sat { 1.0 - (sat - orig) / sat } else { 1.0 };
            let v = (synth * factor + orig * (1.0 - factor) - sat).max(0.0);
            plane[idx] += v;
        }
    }
}

fn exec_unclipstars(e: &mut Engine, _v: &Value) -> Result<Outcome> {
    let mut messages = vec!["Star synthesis (desaturating clipped star profiles): processing...".to_string()];
    // The range of the samples the finder worked on: the amplitudes it measured are in the
    // same units, so they are divided by it to come back to the [0,1] of the image.
    let (channels, norm) = {
        let img = e.image()?;
        let norm = match cfa::plan_depth(img) {
            Depth::Byte => 255.0,
            Depth::Ushort => 65535.0,
            Depth::Float => 1.0,
        };
        (img.channels(), norm)
    };
    let invnorm = 1.0 / norm;
    let mut fixed = 0usize;
    for chan in 0..channels {
        let stars = {
            let img = e.image()?;
            let (stars, mut found) = super::stars::peaker_stars(e, img, chan)?;
            messages.append(&mut found);
            stars
                .iter()
                .filter(|s| s.has_saturated)
                .map(|s| ClippedStar {
                    xpos: s.xpos,
                    ypos: s.ypos,
                    fwhmx: s.fwhmx,
                    fwhmy: s.fwhmy,
                    angle: s.angle,
                    a: s.a,
                    b: s.b,
                    sat: s.sat,
                })
                .collect::<Vec<_>>()
        };
        messages.push(format!("Star synthesis: desaturating stars in channel {chan}..."));
        let mut fixed_here = 0usize;
        for star in &stars {
            let sat = star.sat * invnorm;
            if sat <= 0.0 {
                continue;
            }
            let mut size = (5.0 * star.fwhmx.max(star.fwhmy)) as i64;
            if size % 2 == 0 {
                size += 1;
            }
            if size > 1024 {
                size = 1024;
            }
            if size < 3 {
                continue;
            }
            let size = size as usize;
            let mut psf = vec![0f32; size * size];
            // the float arguments of the reference: `(float) xpos - (int) xpos`, the amplitudes
            // in float times the float inverse norm
            let inv32 = 1.0f32 / norm as f32;
            let (lum32, bg32) = ((star.a as f32).max(0.0) * inv32, star.b as f32 * inv32);
            let off = |v: f64| v as f32 - (v as i32) as f32;
            make_gaussian(
                &mut psf,
                size,
                star.fwhmx as f32,
                lum32 - bg32,
                off(star.xpos),
                off(star.ypos),
                (star.fwhmx / star.fwhmy) as f32,
                star.angle as f32,
            );
            let img = e.image_mut()?;
            let (w, h) = (img.width(), img.height());
            let top_down = img.meta.display_top_down;
            let Some(plane) = img.plane_mut(chan) else {
                continue;
            };
            replace_sat_star(plane, w, h, top_down, &psf, size, star.xpos, star.ypos, sat as f32);
            fixed_here += 1;
        }
        fixed += fixed_here;
        messages.push(format!("Star synthesis: {fixed_here} stars desaturated"));
    }

    // A star given its peak back can go over one: everything comes down by as much.
    let over = {
        let img = e.image()?;
        img.planes().fold(1.0f32, |m, p| m.max(crate::parx::extremes(p).1))
    };
    if over > 1.0 {
        let scale = 1.0 / over;
        let img = e.image_mut()?;
        for plane in img.planes_mut() {
            crate::parx::each_mut(&mut (plane)[..], |v| {
                *v *= scale;
            });
        }
        messages.push("Remapping output to floating point range 0.0 to 1.0".to_string());
    }
    messages.push(format!("Star synthesis: {fixed} clipped star(s) reprofiled"));
    Ok(Outcome { messages, ..Outcome::default() })
}

// ---- synthstar -----------------------------------------------------------------------------
//
// The engine `generate_synthstars` (`src/filters/synthstar.c`), reached from `process_synthstar`
// (`src/core/command.c`): the star mask of the image is built again from the stars the finder
// measured. Every star is drawn once more, as a Gaussian, or as a Moffat of the beta that was
// fitted when the session fits with a free beta; the sum of those models is the whole luminance
// of the result, and inside the box of each star the hue and the saturation of the original
// image are taken over, so what comes out is a synthetic star field on a black ground: the
// mask the engine builds before it takes the stars out of an image.
//
// The stars are looked for on the layer the engine looks for them (the green one of a colour image,
// the only one of a monochrome one) and the amplitudes they carry are divided by the range of
// the samples, because the finder reports them in the units of the file.

/// The engine `add_star_to_mono_buffer` and `add_star_to_rgb_buffer`: the model of one star is
/// added to the synthetic luminance, and inside its box the hue and the saturation of the
/// original image are copied over. The bounds are the ones of the C loops: the first row and
/// the first column of the image take nothing.
// Signature kept as the reference writes it, argument for argument.
#[allow(clippy::too_many_arguments)]
fn add_star_to_buffer(
    lsynth: &mut [f32],
    hue: &mut Option<(Vec<f32>, Vec<f32>)>,
    sat: &mut Option<(Vec<f32>, Vec<f32>)>,
    w: usize,
    h: usize,
    top_down: bool,
    psf: &[f32],
    size: usize,
    x: f64,
    y: f64,
) {
    let half = (size - 1) / 2;
    for psfy in 0..size {
        for psfx in 0..size {
            let xx = (x + psfx as f64 - half as f64) as i64;
            let yy = (y + psfy as f64 - half as f64) as i64;
            if xx <= 0 || xx >= w as i64 || yy <= 0 || yy >= h as i64 {
                continue;
            }
            let idx = if top_down { ((yy - 1) * w as i64 + xx) as usize } else { ((h as i64 - yy) * w as i64 + xx) as usize };
            lsynth[idx] += psf[psfy * size + psfx];
            if let Some((hs, h0)) = hue {
                hs[idx] = h0[idx];
            }
            if let Some((ss, s0)) = sat {
                ss[idx] = s0[idx];
            }
        }
    }
}

/// `makegaussian` of `synthstar.c`: an elliptical Gaussian of the given full width at half
/// maximum, its major axis `ratio` times the minor one and turned by `angle` degrees, computed in
/// float as the engine does (`powf`, `cosf`, `sinf`, `expf`; the angle in double then float). The
/// offsets makepsf passes (+0.5, -0.5) put the whole pixel of the centre at the origin.
#[allow(clippy::too_many_arguments)]
fn make_gaussian(psf: &mut [f32], size: usize, fwhm: f32, lum: f32, xoffset: f32, yoffset: f32, ratio: f32, angle: f32) {
    let half = ((size - 1) / 2) as i32;
    let anglerad = (f64::from(angle) * std::f64::consts::PI / 180.0) as f32;
    let sigmax = (f64::from(fwhm) / 2.354_820_045_03) as f32;
    let sigmay = (f64::from(fwhm) / (f64::from(ratio) * 2.354_820_045_03)) as f32;
    let tssx = 2.0 * sigmax * sigmax;
    let tssy = 2.0 * sigmay * sigmay;
    let p2 = |v: f32| v.powf(std::hint::black_box(2.0f32));
    let a = p2(anglerad.cos()) / tssx + p2(anglerad.sin()) / tssy;
    let b = (2.0 * anglerad).sin() / (2.0 * tssx) - (2.0 * anglerad).sin() / (2.0 * tssy);
    let c = p2(anglerad.sin()) / tssx + p2(anglerad.cos()) / tssy;
    for x in -half..=half {
        for y in -half..=half {
            let xf = x as f32 - xoffset + 0.5;
            let yf = y as f32 - yoffset - 0.5;
            psf[(x + half) as usize + (y + half) as usize * size] = lum * (-(a * xf * xf + 2.0 * b * xf * yf + c * yf * yf)).exp();
        }
    }
}

/// `makemoffat` of `synthstar.c`, in float: the same ellipse with the wings of a Moffat of the
/// given beta, `alpha` being two thirds of the full width at half maximum.
#[allow(clippy::too_many_arguments)]
fn make_moffat(psf: &mut [f32], size: usize, fwhm: f32, lum: f32, xoff: f32, yoff: f32, beta: f32, ratio: f32, angle: f32) {
    let anglerad = (f64::from(angle) * std::f64::consts::PI / 180.0) as f32;
    let alpha = 0.6667f32 * fwhm;
    let (alphax, alphay) = (alpha, alpha / ratio);
    let half = ((size - 1) / 2) as i32;
    let p2 = |v: f32| v.powf(std::hint::black_box(2.0f32));
    let a = p2(anglerad.cos() / alphax) + p2(anglerad.sin() / alphay);
    let b = p2(anglerad.sin() / alphax) + p2(anglerad.cos() / alphay);
    let c = 2.0 * anglerad.sin() * anglerad.cos() * (1.0 / (alphax * alphax) - 1.0 / (alphay * alphay));
    for x in -half..=half {
        for y in -half..=half {
            let xf = x as f32 - xoff + 0.5;
            let yf = y as f32 - yoff - 0.5;
            psf[(x + half) as usize + (y + half) as usize * size] =
                lum * (1.0f32 + (a * xf * xf) + (b * yf * yf) + (c * xf * yf)).powf(-beta);
        }
    }
}

/// The width of the box `generate_synthstars` draws one star in: five times the widest of the
/// two widths, made odd, and made much wider for a Moffat of a low beta.
fn synthstar_size(fwhmx: f64, fwhmy: f64, gaussian: bool, beta: f64) -> Option<usize> {
    let mut size = (5.0 * fwhmx.max(fwhmy)) as i64;
    if !gaussian && beta > 0.0 {
        size = (size as f64 * (10.0 / beta)) as i64;
    }
    if size % 2 == 0 {
        size += 1;
    }
    if !(1..=1024).contains(&size) {
        return None;
    }
    Some(size as usize)
}

fn exec_synthstar(e: &mut Engine, _v: &Value) -> Result<Outcome> {
    let mut messages = vec!["Star synthesis (full star mask creation): processing...".to_string()];
    let (channels, norm, w, h, top_down) = {
        let img = e.image()?;
        let norm = match cfa::plan_depth(img) {
            Depth::Byte => 255.0,
            Depth::Ushort => 65535.0,
            Depth::Float => 1.0,
        };
        (img.channels(), norm, img.width(), img.height(), img.meta.display_top_down)
    };
    let invnorm = 1.0 / norm;
    let layer = if channels == 1 { 0 } else { 1 };
    astrot_core::live::progress("Star synthesis: finding the stars", 0.05);
    let stars = {
        let img = e.image()?;
        let (stars, mut found) = super::stars::peaker_stars(e, img, layer)?;
        messages.append(&mut found);
        stars
    };
    if stars.is_empty() {
        return Err(Error::param("synthstar", "no stars detected in the image, aborting."));
    }
    messages.push(format!("Synthesizing {} stars...", stars.len()));
    let npixels = w * h;

    // The planes as the engine holds them while it works: divided by the brightest sample, so that
    // the conversion to hue and saturation cannot go out of range.
    let mut buf: Vec<Vec<f32>> = Vec::with_capacity(channels);
    {
        let img = e.image()?;
        for c in 0..channels {
            let Some(plane) = img.plane(c) else {
                return Err(Error::unsupported("synthstar", format!("the image has no channel {c}")));
            };
            buf.push(plane.to_vec());
        }
    }
    let bufmax = buf.iter().fold(1.0f32, |m, p| m.max(crate::parx::extremes(p).1));
    for plane in &mut buf {
        crate::parx::each_mut(plane, |v| {
            *v /= bufmax;
        });
    }

    // Hue and saturation of the original, and the luminance the models are added into.
    let mut hue: Option<(Vec<f32>, Vec<f32>)> = None;
    let mut sat: Option<(Vec<f32>, Vec<f32>)> = None;
    if channels == 3 {
        let mut h0 = vec![0f32; npixels];
        let mut s0 = vec![0f32; npixels];
        crate::parx::each_mut_enum2(&mut h0[..npixels], &mut s0[..npixels], |i, h0_at, s0_at| {
            let (hu, sa, _) = super::misc::rgb_to_hsl_float_sat(buf[0][i], buf[1][i], buf[2][i], 0.0).unwrap_or((0.0, 0.0, 0.0));
            (*h0_at) = hu;
            (*s0_at) = sa;
        });
        hue = Some((vec![0f32; npixels], h0));
        sat = Some((vec![0f32; npixels], s0));
    }
    let mut lsynth = vec![0f32; npixels];

    // A session that fits its stars with a free beta synthesizes Moffats, of the beta of each
    // star, or of the average beta where the fit of that star has none.
    let gaussian = stars[0].profile != astrot_register::Profile::Moffat;
    let avg_beta = if gaussian { 0.0 } else { stars.iter().map(|s| s.beta).sum::<f64>() / stars.len() as f64 };
    let mut drawn = 0usize;
    let step = (stars.len() / 100).max(1);
    // The model of a star, worked out by itself; the models are then added in the order of the stars.
    let model = |star: &astrot_register::PsfStar| -> Option<(Vec<f32>, usize)> {
        // generate_synthstars: the amplitude, the offsets and the widths are floats.
        let mut lum = star.a as f32;
        if lum < 0.0 {
            lum = 0.0;
        }
        if norm != 1.0 {
            lum *= invnorm as f32;
        }
        let xoff = star.xpos as f32 - (star.xpos as i32) as f32;
        let yoff = star.ypos as f32 - (star.ypos as i32) as f32;
        let size = synthstar_size(star.fwhmx, star.fwhmy, gaussian, star.beta)?;
        let minfwhm = star.fwhmx.min(star.fwhmy) as f32;
        let beta = if gaussian {
            8.0f32
        } else if star.beta > 0.0 {
            star.beta as f32
        } else {
            avg_beta as f32
        };
        let mut psf = vec![0f32; size * size];
        if star.has_saturated || gaussian {
            make_gaussian(&mut psf, size, minfwhm, lum, xoff, yoff, 1.0, 0.0);
        } else {
            make_moffat(&mut psf, size, minfwhm, lum, xoff, yoff, beta, 1.0, 0.0);
        }
        Some((psf, size))
    };
    let batch = astrot_core::host::cores() * 16;
    let models = stars.chunks(batch).flat_map(|some| crate::parx::tasks(some, model));
    for (n, (star, made)) in stars.iter().zip(models).enumerate() {
        if n % step == 0 {
            astrot_core::stop::point();
            astrot_core::live::progress("Star synthesis: drawing the stars", 0.4 + 0.5 * n as f64 / stars.len() as f64);
        }
        let Some((psf, size)) = made else { continue };
        // the positions are passed as floats to the `int x, int y` of add_star_to_*_buffer.
        add_star_to_buffer(
            &mut lsynth,
            &mut hue,
            &mut sat,
            w,
            h,
            top_down,
            &psf,
            size,
            f64::from((star.xpos as f32) as i32),
            f64::from((star.ypos as f32) as i32),
        );
        drawn += 1;
    }

    astrot_core::live::progress("Star synthesis: writing the image", 0.92);
    if channels == 3 {
        // The luminance is brought back under one before the colour is put on it again.
        let lmax = crate::parx::extremes(&lsynth).1.max(1.0);
        crate::parx::each_mut(&mut (lsynth)[..], |v| {
            *v /= lmax;
        });
        let (Some((hs, _)), Some((ss, _))) = (hue.as_ref(), sat.as_ref()) else {
            return Err(Error::unsupported("synthstar", "the image is not a color one"));
        };
        let (hs, ss) = (hs.clone(), ss.clone());
        let img = e.image_mut()?;
        for c in 0..3 {
            let Some(plane) = img.plane_mut(c) else {
                continue;
            };
            crate::parx::each_mut_enum(&mut plane[..npixels], |i, plane_at| {
                let (r, g, b) = super::misc::hsl_to_rgb_float_sat(hs[i], ss[i], lsynth[i]);
                let v = [r, g, b][c];
                (*plane_at) = if v.is_nan() || v.is_infinite() || v < 0.0 { 0.0 } else { v };
            });
        }
    } else {
        let Some(plane) = e.image_mut()?.plane_mut(0) else {
            return Err(Error::unsupported("synthstar", "the image has no channel 0"));
        };
        plane.copy_from_slice(&lsynth);
    }
    messages.push(format!("Star synthesis: {drawn} star(s) synthesized"));
    Ok(Outcome { messages, ..Outcome::default() })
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
            "synthstar",
            "synthstar",
            "The star mask of the image, rebuilt from the stars the finder measured",
            true,
            true,
            |_| Ok(json!({})),
            exec_synthstar,
        ),
        s(
            "unclipstars",
            "unclipstars",
            "Give the saturated stars of the image their clipped profile back",
            true,
            true,
            |_| Ok(json!({})),
            exec_unclipstars,
        ),
        s(
            "makepsf",
            "makepsf clear | makepsf load <file> | makepsf save <file> | makepsf stars [-sym] [-ks=] [-savepsf=] | makepsf manual { -gaussian | -moffat | -disc | -airy } [-fwhm=] [-angle=] [-ratio=] [-beta=] [-dia=] [-fl=] [-wl=] [-pixelsize=] [-obstruct=] [-ks=] [-savepsf=]",
            "The deconvolution kernel, from the stars of the image or from the parameters of the line",
            false,
            false,
            parse_makepsf,
            exec_makepsf,
        ),
        s(
            "fmedian",
            "fmedian ksize modulation",
            "Median filter of size ksize x ksize (odd, 3 to 15) blended with the image by modulation",
            true,
            true,
            parse_fmedian,
            exec_fmedian,
        ),
        CommandSpec {
            aliases: &["gaussianblur", "gaussian_blur"],
            origins: &[Origin::Engine, Origin::Toolkit],
            ..s("gauss", "gauss sigma", "Gaussian blur: the unsharp kernel with amount 0", true, true, parse_gauss, exec_unsharp)
        },
        CommandSpec {
            aliases: &["unsharpmask", "usm", "sharpen"],
            origins: &[Origin::Engine, Origin::Toolkit],
            ..s(
                "unsharp",
                "unsharp [sigma [amount]] [-sigma=] [-amount=] | gauss sigma",
                "Gaussian blur and unsharp mask on one kernel: amount 0 is the plain blur of gauss",
                true,
                true,
                parse_unsharp,
                exec_unsharp,
            )
        },
        s(
            "ddp",
            "ddp level coeff sigma",
            "Divide the image by a blurred copy of itself: the DDP background flattening stretch",
            true,
            true,
            parse_ddp,
            exec_ddp,
        ),
        s(
            "clahe",
            "clahe [-js] [-opacity=0..100] clip_limit tileSize",
            "Adaptive histogram equalization: on the lightness of the Lab planes of a color image",
            true,
            true,
            parse_clahe,
            exec_clahe,
        ),
        s(
            "epf",
            "epf [-guided] [-d=diameter] [-si=sigma] [-ss=sigma] [-mod=modulation] [-guideimage=file]",
            "Edge preserving filter: a guided filter with -guided, a bilateral one without",
            true,
            true,
            parse_epf,
            exec_epf,
        ),
        s("cdg", "cdg", "Print the center of gravity of the bright pixels of the image", true, false, super::no_args, exec_cdg),
        s(
            "extract",
            "extract NbPlans",
            "Save the NbPlans planes of the B3-spline wavelet transform as layer00 to layerNN",
            true,
            true,
            parse_extract,
            exec_extract,
        ),
        s(
            "unpurple",
            "unpurple [-starmask] [-mod=value | -blue=value] [-thresh=value]",
            "Reduce purple fringing: pull the blue of purple pixels towards the green (above thresh or in a star mask)",
            true,
            true,
            parse_unpurple,
            exec_unpurple,
        ),
        s(
            "find_cosme",
            "find_cosme cold_sigma hot_sigma",
            "Detect and correct cold and hot pixels (sigma factors of the average deviation)",
            true,
            true,
            parse_find_cosme,
            exec_find_cosme,
        ),
        s(
            "find_cosme_cfa",
            "find_cosme_cfa cold_sigma hot_sigma",
            "find_cosme on an undebayered CFA image (same-color neighbors)",
            true,
            true,
            parse_find_cosme_cfa,
            exec_find_cosme,
        ),
        s(
            "find_hot",
            "find_hot filename cold_sigma hot_sigma",
            "Write the list of cold and hot pixels of a mono master dark to filename.lst",
            true,
            true,
            parse_find_hot,
            exec_find_hot,
        ),
        // `cosme_cfa` is its own command in the engine: the same list, corrected with the
        // neighbours of the same colour (`is_cfa`).
        s(
            "cosme_cfa",
            "cosme_cfa [filename.lst]",
            "Cosmetic correction of an undebayered CFA image from a defect list (same-color neighbors)",
            true,
            true,
            parse_cosme_cfa,
            exec_cosme_unified,
        ),
        CommandSpec {
            aliases: &["cosmeticcorr", "cosmetic"],
            ..s(
                "cosme",
                "cosme [filename.lst] [-list=file] [-cfa] | cosme [-hot=sigma] [-cold=sigma]",
                "Cosmetic correction: a defect list, or the automatic hot and cold pixels of the frame",
                true,
                true,
                parse_cosme,
                exec_cosme_unified,
            )
        },
        s(
            "seqcosme",
            "seqcosme sequencename [filename].lst [-prefix=]",
            "cosme on every selected image of a sequence (prefix cosme_)",
            false,
            false,
            parse_seqcosme,
            exec_seqcosme,
        ),
        s(
            "seqcosme_cfa",
            "seqcosme_cfa sequencename [filename].lst [-prefix=]",
            "cosme_cfa on every selected image of a sequence (prefix cosme_)",
            false,
            false,
            parse_seqcosme_cfa,
            exec_seqcosme,
        ),
        s(
            "seqfind_cosme",
            "seqfind_cosme sequencename cold_sigma hot_sigma [-prefix=]",
            "find_cosme on every selected image of a sequence (prefix cc_)",
            false,
            false,
            parse_seqfind_cosme,
            exec_seqfind_cosme,
        ),
        s(
            "seqfind_cosme_cfa",
            "seqfind_cosme_cfa sequencename cold_sigma hot_sigma [-prefix=]",
            "find_cosme_cfa on every selected image of a sequence (prefix cc_)",
            false,
            false,
            parse_seqfind_cosme_cfa,
            exec_seqfind_cosme,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn fmedian_words_are_checked_like_plan() {
        let w = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(parse_fmedian(&w(&["3", "1"])).is_ok());
        assert!(parse_fmedian(&w(&["4", "1"])).is_err());
        assert!(parse_fmedian(&w(&["17", "1"])).is_err());
        assert!(parse_fmedian(&w(&["5", "1.5"])).is_err());
        assert!(parse_fmedian(&w(&["x", "1"])).is_err());
        assert!(parse_find_cosme(&w(&["-1", "3"])).is_err());
        let v: SeqFindCosmeParams = de(&parse_seqfind_cosme(&w(&["s", "3", "3", "-prefix=zz_"])).unwrap()).unwrap();
        assert_eq!(v.prefix, "zz_");
        let v: SeqCosmeParams = de(&parse_seqcosme(&w(&["s", "bad"])).unwrap()).unwrap();
        assert_eq!((v.file.as_str(), v.prefix.as_str()), ("bad.lst", "cosme_"));
    }

    #[test]
    fn column_correction_averages_neighbour_columns() {
        let (w, h) = (4usize, 3usize);
        let mut v: Vec<f32> = (0..w * h).map(|i| i as f32).collect();
        let mut p = PlaneMut::F32(&mut v);
        correct_column(&mut p, w, h, 1, false);
        // row 1: columns 2 and 0 over rows 0..=2: (2+6+10 + 0+4+8) / 6
        assert_eq!(v[w + 1], (((2.0f32 + 6.0) + 10.0 + 0.0 + 4.0) + 8.0) / 6.0);
    }

    #[test]
    fn clahe_rejects_a_pathological_tile_grid_without_modifying_the_image() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(2, 2, 1, 0.5).expect("the image"));
        let err = e.exec_line("clahe 2 270").expect_err("the huge LUT is refused before allocation");
        assert!(err.to_string().contains("16384 tiles"), "{err}");
        assert_eq!(e.image.as_ref().expect("the image").data(), &[0.5; 4]);
    }

    #[test]
    fn clahe_dialog_opacity_and_mask_blend_the_processed_result() {
        let (w, h) = (64usize, 48usize);
        let data: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                ((x * 17.0 + y * 31.0 + (x * y) % 11.0) % 255.0) / 255.0
            })
            .collect();
        let original = Image::from_planar(w, h, 1, data).expect("the source image");
        let mut full = Engine::new();
        full.image = Some(original.clone());
        full.exec_line("clahe 2 8").expect("the full-strength CLAHE result");
        let processed = full.image.as_ref().expect("the result").clone();
        assert_ne!(processed.data(), original.data(), "the fixture exercises a real change");

        let mut masked = Engine::new();
        masked.image = Some(original.clone());
        let mut mask = vec![0.0; w * h];
        for y in 0..h {
            for x in w / 2..w {
                mask[y * w + x] = 0.5;
            }
        }
        masked.mask = Some(mask.into());
        masked.exec_line("clahe 2 8 -opacity=50").expect("the mask-aware half-opacity result");
        let result = masked.image.as_ref().expect("the result");
        for i in 0..w * h {
            let alpha = if i % w < w / 2 { 0.0 } else { 0.25 };
            let expected = processed.data()[i] * alpha + original.data()[i] * (1.0 - alpha);
            assert_eq!(result.data()[i], expected, "mask/opacity blend at pixel {i}");
        }

        let mut zero = Engine::new();
        zero.image = Some(original.clone());
        zero.exec_line("clahe 2 8 -opacity=0").expect("zero opacity is allowed");
        assert_eq!(zero.image.as_ref().expect("the result").data(), original.data());
        assert!(zero.exec_line("clahe 2 8 -opacity=101").is_err(), "opacity is bounded to 0..=100");

        let mut invalid_mask = Engine::new();
        invalid_mask.image = Some(original.clone());
        invalid_mask.mask = Some(vec![1.0].into());
        assert!(invalid_mask.exec_line("clahe 2 8").is_err(), "a stale mask cannot be silently ignored");
        assert_eq!(invalid_mask.image.as_ref().expect("the image").data(), original.data(), "validation precedes mutation");
    }
}

#[cfg(test)]
mod makepsf_tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        dir
    }

    /// Kernel of `e`, copied out so the engine can be used again.
    fn kernel_of(e: &crate::Engine) -> (usize, Vec<f32>) {
        let k = e.kernel.as_ref().expect("a kernel was made");
        (k.size, k.data.clone())
    }

    /// The four shapes of `makepsf manual` are the analytic ones the engine draws.
    #[test]
    fn manual_shapes_are_the_analytic_ones() {
        let mut e = crate::Engine::new();
        e.image = Some(Image::new(64, 64, 1).expect("the image"));

        // Gaussian: one at the centre, half of it a quarter of the way to the given width,
        // and the same along the two axes when nothing turns it.
        e.exec_line("makepsf manual -gaussian -fwhm=4 -ks=15").expect("the gaussian kernel");
        let (size, k) = kernel_of(&e);
        assert_eq!(size, 15);
        assert!((k[7 * 15 + 7] - 1.0).abs() < 1e-6, "the center is one");
        let sigma = 4.0f64 / 2.354_820_045_03;
        let expected = (-(2.0 * 2.0) / (2.0 * sigma * sigma)).exp() as f32;
        assert!((k[7 * 15 + 9] - expected).abs() < 1e-6, "two pixels out is {}", expected);
        assert!((k[7 * 15 + 9] - k[9 * 15 + 7]).abs() < 1e-6, "the two axes agree");

        // A ratio of two puts the narrow axis along y.
        e.exec_line("makepsf manual -gaussian -fwhm=4 -ratio=2 -ks=15").expect("the kernel");
        let (_, k2) = kernel_of(&e);
        assert!(k2[7 * 15 + 9] > k2[9 * 15 + 7], "the minor axis is the narrower one");

        // Moffat: alpha is two thirds of the width, the wings fall as (1 + r^2 / alpha^2)^-beta.
        e.exec_line("makepsf manual -moffat -fwhm=4 -beta=4.5 -ks=15").expect("the kernel");
        let (_, k3) = kernel_of(&e);
        let alpha = 0.666_7 * 4.0;
        let expected = (1.0f64 + (2.0f64 / alpha).powi(2)).powf(-4.5) as f32;
        assert!((k3[7 * 15 + 9] - expected).abs() < 1e-5, "two pixels out is {expected}");
        assert!((k3[7 * 15 + 7] - 1.0).abs() < 1e-6);

        // Disc: one inside, nothing outside, and the ring between the two is a share of a
        // pixel, the same every time it is drawn.
        e.exec_line("makepsf manual -disc -fwhm=6 -ks=15").expect("the kernel");
        let (_, k4) = kernel_of(&e);
        assert_eq!(k4[7 * 15 + 9], 1.0, "two pixels of a disc of six is inside");
        assert_eq!(k4[7 * 15 + 11], 0.0, "four pixels of it is outside");
        let edge = k4[7 * 15 + 4];
        assert!(edge > 0.0 && edge < 1.0, "three pixels the other way is on the edge: {edge}");
        e.exec_line("makepsf manual -disc -fwhm=6 -ks=15").expect("the kernel again");
        let (_, k5) = kernel_of(&e);
        assert_eq!(k4, k5, "the ring is drawn the same way twice");

        // Airy: one at the centre, the diffraction figure changes sign at the first zero,
        // 1.21967 lambda f / D away from it.
        e.exec_line("makepsf manual -airy -wl=525 -dia=40 -fl=1000 -pixelsize=3 -ks=31").expect("the kernel");
        let (size, k6) = kernel_of(&e);
        assert_eq!(size, 31);
        assert!((k6[15 * 31 + 15] - 1.0).abs() < 1e-6, "the center is one");
        let first_zero = 1.219_67 * 525e-9 * 1.0 / 0.04 / 3e-6;
        assert!(first_zero > 4.0 && first_zero < 7.0, "the first zero is at {first_zero} pixels");
        assert!(k6[15 * 31 + 19] > 0.0, "inside the first zero the disc is bright");
        let ring = k6[15 * 31 + 22];
        assert!(ring > 0.0 && ring < 0.1, "past it comes the first ring, which is faint: {ring}");
    }

    /// `makepsf save` and `makepsf load`: the kernel comes back as it was written.
    #[test]
    fn the_kernel_survives_a_round_trip_through_a_file() {
        let dir = scratch("makepsf");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.image = Some(Image::new(64, 64, 1).expect("the image"));
        e.exec_line("makepsf manual -moffat -fwhm=3.5 -beta=3 -ratio=1.4 -angle=25 -ks=13").expect("the kernel");
        let (size, made) = kernel_of(&e);
        e.exec_line("makepsf save psf.fit").expect("the kernel is saved");
        assert!(dir.join("psf.fit").is_file(), "the file is written");
        e.exec_line("makepsf clear").expect("the kernel is cleared");
        assert!(e.kernel.is_none());
        let out = e.exec_line("makepsf load psf.fit").expect("the kernel is loaded");
        assert!(out.messages.iter().any(|m| m.contains("13 x 13")), "{:?}", out.messages);
        let (back_size, back) = kernel_of(&e);
        assert_eq!(back_size, size);
        for (a, b) in back.iter().zip(made.iter()) {
            assert!((a - b).abs() < 1e-6, "{a} != {b}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A star field blurred by a Gaussian, the frame the blind estimator is measured on.
    fn blurred_star_field(w: usize, h: usize) -> Image {
        let mut img = Image::filled(w, h, 1, 0.03).expect("the frame");
        for (cx, cy) in [(w as f32 * 0.3, h as f32 * 0.3), (w as f32 * 0.7, h as f32 * 0.35), (w as f32 * 0.45, h as f32 * 0.7)] {
            for y in 0..h {
                for x in 0..w {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    let old = img.plane(0).and_then(|p| p.get(y * w + x).copied()).unwrap_or(0.0);
                    img.set(x, y, 0, old + 0.7 * (-(dx * dx + dy * dy) / (2.0 * 1.3 * 1.3)).exp());
                }
            }
        }
        let planes: Vec<f32> = img.plane(0).expect("the plane").to_vec();
        let blurred = astrot_ops::blind::gauss_blur(&planes, w, h, 1.2);
        Image::from_planar(w, h, 1, blurred).expect("the blurred frame")
    }

    /// `makepsf blind` runs the l0 estimator and says so in the order of the reference.
    #[test]
    fn makepsf_blind_estimates_the_psf_from_the_frame() {
        let mut e = crate::Engine::new();
        e.image = Some(blurred_star_field(96, 96));
        let out = e.exec_line("makepsf blind").expect("the blind estimation");
        let text = out.messages.join(" | ");
        for expected in [
            "Blind kernel estimation:",
            "ℓ0 descent prior method",
            "Iteration 1/3",
            "Kernel estimation complete.",
            "Deconvolution PSF generated.",
        ] {
            assert!(text.contains(expected), "{expected} is missing: {text}");
        }
        let (size, data) = kernel_of(&e);
        assert_eq!(size, 15, "the default kernel size of the reference");
        assert_eq!(data.len(), 15 * 15);
        let sum: f32 = data.iter().sum();
        assert!((sum - 1.0).abs() < 1e-4, "the kernel is normalized, sum {sum}");
        assert!(data.iter().all(|&v| v >= 0.0), "the kernel is positive");
        let peak = data.iter().cloned().fold(0.0f32, f32::max);
        assert!(peak > 0.01, "the kernel holds a profile, peak {peak}");
    }

    /// `-multiscale` walks the scales and says it does, `-ks=` sets the side, `-savepsf=` writes
    /// the kernel as `makepsf save` does.
    #[test]
    fn makepsf_blind_takes_the_options_of_the_reference() {
        let mut e = crate::Engine::new();
        e.image = Some(blurred_star_field(64, 64));
        let out = e.exec_line("makepsf blind -multiscale -ks=9 -lambda=0.002").expect("the multiscale estimation");
        let text = out.messages.join(" | ");
        assert!(text.contains("multiscale estimation"), "{text}");
        assert!(text.contains("Multiscale kernel estimation..."), "{text}");
        assert!(text.contains("Estimation at scale"), "{text}");
        let (size, data) = kernel_of(&e);
        assert_eq!(size, 9);
        assert!((data.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        let dir = scratch("makepsf_blind");
        e.cwd = dir.clone();
        e.exec_line("makepsf blind -ks=9 -savepsf=blind.fit").expect("the kernel is saved");
        assert!(dir.join("blind.fit").is_file(), "the PSF file exists");
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    /// `makepsf blind -si` runs the spectral irregularity estimator: the frame goes through the
    /// projections, the power spectrum and the phase retrieval, and a normalised kernel comes
    /// out at the size `-ks=` asked for.
    #[test]
    fn makepsf_blind_si_estimates_the_psf_with_the_other_method() {
        let mut e = crate::Engine::new();
        e.image = Some(blurred_star_field(64, 64));
        let out = e.exec_line("makepsf blind -si -ks=9").expect("the spectral irregularity estimation");
        let text = out.messages.join(" | ");
        for expected in [
            "Blind kernel estimation:",
            "spectral irregularity method",
            "Projection angle set computed",
            "Projection autocorrelations computed",
            "Initial support estimated",
            "Kernel estimation complete.",
            "Deconvolution PSF generated.",
        ] {
            assert!(text.contains(expected), "{expected} is missing: {text}");
        }
        let (size, data) = kernel_of(&e);
        assert_eq!(size, 9);
        assert_eq!(data.len(), 81);
        let sum: f32 = data.iter().sum();
        assert!((sum - 1.0).abs() < 1e-3, "the kernel is normalized, sum {sum}");
        assert!(data.iter().all(|&v| v >= 0.0), "the kernel is positive");
        let peak = data.iter().cloned().fold(0.0f32, f32::max);
        assert!(peak > 0.01, "the kernel holds a profile, peak {peak}");
    }

    /// The two estimators exclude each other and `-ks=` must be odd; the options of one are not
    /// the options of the other.
    #[test]
    fn makepsf_blind_refuses_the_combinations_it_cannot_run() {
        let mut e = crate::Engine::new();
        e.image = Some(blurred_star_field(64, 64));
        let err = e.exec_line("makepsf blind -l0 -si").expect_err("the two methods exclude each other");
        assert!(err.to_string().contains("exclude each other"), "{err}");
        let err = e.exec_line("makepsf blind -ks=10").expect_err("the size is even");
        assert!(err.to_string().contains("must be odd"), "{err}");
        let err = e.exec_line("makepsf blind -lambda=abc").expect_err("not a number");
        assert!(err.to_string().contains("not a number"), "{err}");
        let err = e.exec_line("makepsf blind -si -comp=0.5").expect_err("the compensation factor is in [1,10000]");
        assert!(err.to_string().contains("compensation factor"), "{err}");
        let err = e.exec_line("makepsf blind -fwhm=3").expect_err("a manual option on blind");
        assert!(err.to_string().contains("Unknown parameter"), "{err}");
    }

    /// What the command refuses.
    #[test]
    fn makepsf_refuses_what_it_cannot_do() {
        let mut e = crate::Engine::new();
        assert!(e.exec_line("makepsf").is_err(), "a form is required");
        assert!(e.exec_line("makepsf pippo").is_err(), "an unknown form is refused");
        // `makepsf blind` needs a frame: without one there is nothing to estimate from.
        let err = e.exec_line("makepsf blind").expect_err("blind needs a loaded image");
        assert!(err.to_string().contains("image"), "{err}");
        // The reference builds a manual kernel without an image
        e.exec_line("makepsf manual -gaussian -fwhm=3").expect("the manual kernel needs no image");
        e.exec_line("makepsf clear").expect("the kernel is cleared");
        e.image = Some(Image::new(64, 64, 1).expect("the image"));
        assert!(e.exec_line("makepsf save psf.png").is_err(), "only fit, fits, fts and tif");
        assert!(e.exec_line("makepsf save").is_err(), "no kernel has been computed");
        assert!(e.exec_line("makepsf load").is_err(), "the file is required");
        assert!(e.exec_line("makepsf manual -fwhm=0").is_err(), "the width is in ]0,100]");
        assert!(e.exec_line("makepsf manual -fwhm=100").is_ok(), "the width includes 100");
        assert!(e.exec_line("makepsf manual -beta=20").is_err(), "beta is in ]0,10]");
        // The obstruction is in [0,100[, the one range whose upper end is excluded.
        assert!(e.exec_line("makepsf manual -airy -obstruct=99").is_ok(), "99 per cent is allowed");
        assert!(e.exec_line("makepsf manual -airy -obstruct=100").is_err(), "100 per cent is out of range");
        assert!(e.exec_line("makepsf manual -airy -obstruct=-1").is_err(), "a negative obstruction is out of range");
        assert!(e.exec_line("makepsf manual -ks=8").is_err(), "the size is odd");
        assert!(e.exec_line("makepsf manual -ks=3 -airplane").is_err(), "unknown options are refused");
    }

    /// A field of stars of decreasing brightness: the finder of the kernel keeps the ones whose
    /// relative amplitude falls in the band of the reference.
    fn star_ladder(n: usize) -> Image {
        let mut img = Image::filled(n, n, 1, 0.03).expect("the frame");
        let mut amps = Vec::new();
        for i in 0..12 {
            let (gx, gy) = (i % 4, i / 4);
            let (cx, cy) = (12.0 + 24.0 * gx as f32, 12.0 + 24.0 * gy as f32);
            let amp = 0.9 * 0.75_f32.powi(i);
            amps.push(amp);
            for y in 0..n {
                for x in 0..n {
                    let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                    let v = img.plane(0).and_then(|p| p.get(y * n + x).copied()).unwrap_or(0.0);
                    img.set(x, y, 0, v + amp * (-(dx * dx + dy * dy) / (2.0 * 1.1 * 1.1)).exp());
                }
            }
        }
        img
    }

    /// The stars picked on the image are the only ones the kernel of `makepsf stars` is built
    /// from, and a point that matches no star is refused.
    #[test]
    fn the_kernel_of_the_stars_uses_the_stars_picked_on_the_image() {
        let mut e = crate::Engine::new();
        e.image = Some(star_ladder(96));
        // The frame has stars to measure in the first place.
        let base = e.exec_line("makepsf stars").expect("the kernel of every suitable star");
        let text = base.messages.join(" | ");
        assert!(text.contains("suitably bright, non-saturated stars"), "{text}");
        // The same frame with the points of the ladder picked on it.
        let points: Vec<String> = (0..12).map(|i| format!("{},{}", 12.0 + 24.0 * (i % 4) as f32, 12.0 + 24.0 * (i / 4) as f32)).collect();
        let out = e.exec_line(&format!("makepsf stars -stars={}", points.join(";"))).expect("the picked stars");
        let picked = out
            .messages
            .iter()
            .find(|m| m.contains("star(s) picked on the image"))
            .unwrap_or_else(|| panic!("the picked stars are reported: {:?}", out.messages));
        let n: usize = picked.split_whitespace().nth(1).and_then(|v| v.parse().ok()).expect("a count");
        assert!((1..=12).contains(&n), "{picked}");
        let (size, data) = kernel_of(&e);
        assert!(size >= 3 && data.len() == size * size);
        assert!(data.iter().all(|&v| v >= 0.0), "the kernel is positive");
        let peak = data.iter().cloned().fold(0.0f32, f32::max);
        assert!(peak > 0.0, "the kernel holds the profile of the picked star");
        // A point far from every star leaves nothing to average.
        let err = e.exec_line("makepsf stars -stars=94,2").expect_err("no star there");
        assert!(err.to_string().contains("no star of the image matches the points picked on it"), "{err}");
        let err = e.exec_line("makepsf stars -stars=2").expect_err("a point is x,y");
        assert!(err.to_string().contains("is not a x,y point"), "{err}");
    }

    /// `makepsf stars` needs stars to measure: the image is searched with the same finder as
    /// `findstar` (the green layer, amplitudes between seven and seventy hundredths, Moffat
    /// profiles) and the command says so when none of them can be used.
    #[test]
    fn the_kernel_of_the_stars_needs_stars() {
        let mut e = crate::Engine::new();
        let mut img = Image::new(96, 96, 1).expect("the image");
        for v in img.planes_mut().next().expect("the plane").iter_mut() {
            *v = 0.05;
        }
        e.image = Some(img);
        let err = e.exec_line("makepsf stars").expect_err("a flat image has no star");
        assert!(err.to_string().contains("no suitable star"), "{err}");
        assert!(e.kernel.is_none(), "no kernel is made");
    }
}

#[cfg(test)]
mod unclip_tests {
    use super::*;

    /// Three stars whose core has been clipped flat at 0.85, on a sky of 0.05.
    fn clipped_image() -> Image {
        let n = 96usize;
        let mut img = Image::new(n, n, 1).expect("the image");
        for v in img.planes_mut().next().expect("the plane").iter_mut() {
            *v = 0.05;
        }
        for (cx, cy) in [(24.5f64, 24.5), (60.4, 30.6), (40.0, 70.0)] {
            let plane = img.planes_mut().next().expect("the plane");
            for j in 0..n {
                for i in 0..n {
                    let dx = i as f64 - cx;
                    let dy = j as f64 - cy;
                    let v = 2.0 * (-(dx * dx + dy * dy) / (2.0 * 1.2 * 1.2)).exp();
                    plane[j * n + i] += v.min(0.80) as f32;
                }
            }
        }
        img
    }

    /// `unclipstars`: the flat top of the clipped stars becomes a peak again, and nothing is
    /// left over one.
    #[test]
    fn the_clipped_cores_get_their_profile_back() {
        let mut e = crate::Engine::new();
        e.image = Some(clipped_image());
        let before = e.image().expect("the image").planes().next().expect("the plane").to_vec();
        let out = e.exec_line("unclipstars").expect("the stars are reprofiled");
        let text = out.messages.join(" ");
        assert!(text.contains("desaturating clipped star profiles"), "{text}");
        assert!(text.contains("stars desaturated"), "{text}");
        let after = e.image().expect("the image").planes().next().expect("the plane").to_vec();
        assert!(after.iter().all(|&v| v <= 1.0), "nothing is left over one");
        assert!(after.iter().zip(before.iter()).any(|(a, b)| (a - b).abs() > 1e-6), "the image has changed: {text}");

        // The core of the first star was a plateau of pixels all at the clipping level; now it
        // falls away from a single highest pixel, and the image was scaled back under one.
        let flat =
            |v: &Vec<f32>| (23..26).flat_map(|j| (23..26).map(move |i| v[j * 96 + i])).filter(|v| (*v - 0.85f32).abs() < 1e-6).count();
        assert!(flat(&before) > 1, "the core was clipped: {} pixels", flat(&before));
        // The three clipped cores were table tops, several pixels at the very same height;
        // each of them is a peak now, and the image was scaled back under one.
        let table_top = |v: &Vec<f32>| {
            let m = v.iter().cloned().fold(0.0f32, f32::max);
            v.iter().filter(|&&x| (x - m).abs() < 1e-6).count()
        };
        assert!(table_top(&before) >= 9, "the clipping left a table top: {} pixels", table_top(&before));
        assert!(table_top(&after) <= 2, "the top is a peak now: {} pixels", table_top(&after));
        let brightest = after.iter().cloned().fold(0.0f32, f32::max);
        assert!((brightest - 1.0).abs() < 1e-5, "the image was remapped under one: {brightest}");
    }

    /// An image with no star in it is left as it is.
    #[test]
    fn a_flat_image_is_left_alone() {
        let mut e = crate::Engine::new();
        let mut img = Image::new(96, 96, 1).expect("the image");
        for v in img.planes_mut().next().expect("the plane").iter_mut() {
            *v = 0.05;
        }
        e.image = Some(img);
        let before = e.image().expect("the image").planes().next().expect("the plane").to_vec();
        let out = e.exec_line("unclipstars").expect("the command runs");
        let after = e.image().expect("the image").planes().next().expect("the plane").to_vec();
        assert_eq!(before, after, "nothing is touched");
        assert!(out.messages.iter().any(|m| m.contains("0 stars desaturated")), "{:?}", out.messages);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod synthstar_tests {
    use super::*;

    /// Three stars on a sky of 0.05, the same field `unclipstars` is measured on.
    fn star_field(channels: usize) -> Image {
        let n = 96usize;
        let mut img = Image::new(n, n, channels).expect("the image");
        for plane in img.planes_mut() {
            for v in plane.iter_mut() {
                *v = 0.05;
            }
        }
        for (cx, cy) in [(24.5f64, 24.5), (60.4, 30.6), (40.0, 70.0)] {
            for c in 0..channels {
                let plane = img.plane_mut(c).expect("the plane");
                for j in 0..n {
                    for i in 0..n {
                        let dx = i as f64 - cx;
                        let dy = j as f64 - cy;
                        let v = 2.0 * (-(dx * dx + dy * dy) / (2.0 * 1.2 * 1.2)).exp();
                        plane[j * n + i] += v.min(0.80) as f32;
                    }
                }
            }
        }
        img
    }

    /// `synthstar` builds the star mask: the models of the stars the finder measured, on a
    /// ground that is black everywhere else.
    #[test]
    fn the_mask_holds_nothing_but_the_stars() {
        let mut e = crate::Engine::new();
        e.image = Some(star_field(1));
        let out = e.exec_line("synthstar").expect("the mask is built");
        let text = out.messages.join(" ");
        assert!(text.contains("full star mask creation"), "{text}");
        assert!(text.contains("Synthesizing"), "{text}");
        assert!(text.contains("synthesized"), "{text}");
        let after = e.image().expect("the image").planes().next().expect("the plane").to_vec();

        // What no star reaches is black: the mask is the stars and nothing else.
        let corners = [after[0], after[95], after[95 * 96], after[96 * 96 - 1]];
        assert!(corners.iter().all(|&v| v == 0.0), "the corners are black: {corners:?}");
        assert!(after.iter().all(|&v| v >= 0.0), "nothing is negative");
        let lit = after.iter().filter(|&&v| v > 0.0).count();
        assert!(lit > 0 && lit < 96 * 96 / 2, "only the boxes of the stars are lit: {lit}");

        // The highest sample sits on one of the three stars.
        let (best, _) = after.iter().enumerate().fold((0usize, 0.0f32), |(bi, bv), (i, &v)| if v > bv { (i, v) } else { (bi, bv) });
        let (bx, by) = (best % 96, best / 96);
        let near = [(24, 24), (60, 30), (40, 70)].iter().any(|&(x, y)| (bx as i32 - x).abs() <= 2 && (by as i32 - y).abs() <= 2);
        assert!(near, "the peak ({bx},{by}) is at a star");
    }

    /// An image with no star in it has nothing to synthesize.
    #[test]
    fn an_image_without_stars_is_refused() {
        let mut e = crate::Engine::new();
        let mut img = Image::new(96, 96, 1).expect("the image");
        for v in img.planes_mut().next().expect("the plane").iter_mut() {
            *v = 0.05;
        }
        e.image = Some(img);
        let err = e.exec_line("synthstar").expect_err("there is no star");
        assert!(format!("{err}").contains("no stars detected"), "{err}");
    }

    /// The hue and the saturation of the original are taken over inside the box of the star,
    /// so a red star is synthesized red.
    #[test]
    fn a_coloured_star_keeps_its_colour() {
        let n = 96usize;
        let mut img = Image::new(n, n, 3).expect("the image");
        for plane in img.planes_mut() {
            for v in plane.iter_mut() {
                *v = 0.05;
            }
        }
        // A red star: twice as high in red as in green and blue, and the finder looks for it
        // on the green layer, so it has to be bright there too.
        for (c, amp) in [(0usize, 2.0f64), (1, 1.0), (2, 1.0)] {
            let plane = img.plane_mut(c).expect("the plane");
            for j in 0..n {
                for i in 0..n {
                    let dx = i as f64 - 48.0;
                    let dy = j as f64 - 48.0;
                    plane[j * n + i] += (amp * (-(dx * dx + dy * dy) / (2.0 * 1.6 * 1.6)).exp()).min(0.80) as f32;
                }
            }
        }
        let mut e = crate::Engine::new();
        e.image = Some(img);
        e.exec_line("synthstar").expect("the mask is built");
        let img = e.image().expect("the image");
        let (r, g, b) = (img.plane(0).expect("red"), img.plane(1).expect("green"), img.plane(2).expect("blue"));
        // Three pixels out of the middle the core is not clipped any more, and the colour of
        // the original is the colour of the model that was drawn there.
        let at = |p: &[f32]| p[48 * n + 51];
        assert!(at(r) > at(g) + 0.02, "the star is red: {} {} {}", at(r), at(g), at(b));
        assert!((at(g) - at(b)).abs() < 1e-6, "green and blue agree: {} {}", at(g), at(b));
        let far = |p: &[f32]| p[0];
        assert!(far(r) == 0.0 && far(g) == 0.0 && far(b) == 0.0, "the corner is black");
    }

    /// The 6x6 eight-bit frame of the Lab tests of `astrot-cv`, run through `clahe 2 2`:
    /// the output is OpenCV's `cvClahe` on `BYTE_IMG` (`COLOR_BGR2Lab` / 8-bit CLAHE /
    /// `COLOR_Lab2BGR`), BGR order, one byte per sample.
    #[test]
    fn clahe_on_an_eight_bit_colour_image_takes_the_eight_bit_lab_path() {
        const BGR: [u8; 108] = [
            171, 206, 5, 206, 120, 131, 161, 73, 250, 13, 71, 98, 146, 104, 33, 11, 0, 12, 38, 255, 48, 167, 192, 60, 72, 111, 67, 249, 45,
            229, 204, 216, 29, 100, 160, 126, 170, 173, 169, 15, 245, 142, 231, 69, 92, 225, 47, 16, 95, 173, 31, 222, 87, 58, 139, 229,
            226, 223, 78, 4, 199, 181, 197, 0, 9, 128, 85, 111, 238, 52, 135, 83, 75, 206, 39, 81, 30, 38, 71, 178, 148, 114, 43, 204, 204,
            60, 15, 81, 37, 204, 133, 129, 74, 129, 247, 60, 196, 3, 80, 238, 223, 21, 215, 216, 116, 94, 250, 243,
        ];
        const OUT: [u8; 108] = [
            181, 216, 29, 177, 94, 104, 156, 67, 244, 0, 36, 60, 143, 102, 29, 34, 27, 36, 81, 255, 101, 157, 181, 46, 58, 96, 53, 243, 36,
            224, 255, 255, 109, 139, 203, 167, 155, 158, 154, 25, 249, 146, 190, 34, 29, 193, 22, 0, 140, 223, 92, 244, 105, 87, 168, 255,
            255, 174, 40, 0, 205, 187, 203, 0, 0, 86, 101, 129, 255, 64, 147, 94, 59, 188, 0, 71, 21, 29, 44, 150, 120, 97, 5, 183, 176,
            38, 0, 62, 0, 178, 117, 113, 58, 135, 254, 72, 173, 0, 46, 243, 228, 41, 208, 208, 108, 108, 255, 255,
        ];
        let mut img = Image::new(6, 6, 3).expect("the image");
        for (i, px) in BGR.as_chunks::<3>().0.iter().enumerate() {
            // planes are RGB; the frame is BGR
            img.plane_mut(0).unwrap()[i] = f32::from(px[2]) / 255.0;
            img.plane_mut(1).unwrap()[i] = f32::from(px[1]) / 255.0;
            img.plane_mut(2).unwrap()[i] = f32::from(px[0]) / 255.0;
        }
        img.meta.source_format = Some(SampleFormat::U8);
        img.meta.plan_float = false;
        let mut e = crate::Engine::new();
        e.image = Some(img);
        e.exec_line("clahe 2 2").expect("clahe on the eight-bit frame");
        let out = e.image().unwrap();
        for (i, px) in OUT.as_chunks::<3>().0.iter().enumerate() {
            let got = [
                (out.plane(2).unwrap()[i] * 255.0).round() as u8,
                (out.plane(1).unwrap()[i] * 255.0).round() as u8,
                (out.plane(0).unwrap()[i] * 255.0).round() as u8,
            ];
            assert_eq!(got, [px[0], px[1], px[2]], "pixel {i}");
        }
    }

    #[test]
    fn ddp_processes_both_float_and_u8_images() {
        let mut e = crate::Engine::new();
        let mut f_img = star_field(1);
        f_img.meta.plan_float = true;
        e.image = Some(f_img);
        e.exec_line("ddp 0.1 1.5 2.0").expect("float ddp");
        let after_f = e.image().unwrap();
        assert!(after_f.meta.plan_float);
        assert!(after_f.plane(0).unwrap().iter().any(|&v| v > 0.01));

        // 32-bit FITS loaded from disk has `source_format = F32` with `plan_float = false`.
        let mut fits_f32 = star_field(1);
        fits_f32.meta.source_format = Some(SampleFormat::F32);
        fits_f32.meta.plan_float = false;
        e.image = Some(fits_f32);
        e.exec_line("ddp 0.01 1.5 2.0").expect("f32 fits ddp");
        let after_f32 = e.image().unwrap();
        assert!(after_f32.plane(0).unwrap().iter().any(|&v| v > 0.01), "f32 ddp must not zero out normalized levels");

        let mut u8_img = star_field(1);
        u8_img.meta.source_format = Some(SampleFormat::U8);
        u8_img.meta.plan_float = false;
        e.image = Some(u8_img);
        e.exec_line("ddp 6553 1.5 2.0").expect("u8 ddp");
        let after_u8 = e.image().unwrap();
        assert!(!after_u8.meta.plan_float);
        assert!(after_u8.plane(0).unwrap().iter().any(|&v| v > 0.01));
        assert!(after_u8.plane(0).unwrap().iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
    }
}
