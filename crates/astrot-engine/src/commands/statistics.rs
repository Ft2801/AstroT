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
use astrot_seq::cfmt::fmt_e;
use astrot_stats::imstats::{self, Depth, ImStats, STATS_BASIC, STATS_MAIN, STATS_NORM, STATS_SIGMEAN};
use astrot_stats::robust;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cfa::{self, Samples};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, Selection};

// ------------------------------------------------------------------------- samples

/// the engine's `statistics(NULL, -1, fit, super_layer, selection, option, threads)` on an image:
/// `layer >= 0` is a plane, `layer < 0` the CFA filter `-layer - 1` of a mono image. Returns
/// the statistics (`None` when the engine's call returns NULL) and the message the engine logs when the
/// CFA buffer cannot be built.
pub(crate) fn image_statistics(img: &Image, layer: i32, sel: Option<Selection>, option: u32) -> Result<(Option<ImStats>, Option<String>)> {
    let (rx, ry) = (img.width(), img.height());
    let sel = sel.filter(|s| s.w > 0 && s.h > 0);
    if let Some(s) = sel
        && !s.fits(rx, ry)
    {
        return Err(Error::param(
            "selection",
            format!("the selection {} {} {} {} is outside the {rx}x{ry} image (use boxselect -clear)", s.x, s.y, s.w, s.h),
        ));
    }
    let depth = cfa::plan_depth(img);
    let cfa_pattern = if layer < 0 { cfa::validated_bayer(img).map(cfa::Bayer::compiled) } else { None };
    if layer < 0 && cfa_pattern.is_none() {
        let msg = if sel.is_some() {
            format!("Failed to compute CFA statistics for channel {}", -layer - 1)
        } else {
            "Failed to compute CFA statistics".to_string()
        };
        return Ok((None, Some(msg)));
    }
    let plane = if layer < 0 { 0 } else { layer as usize };
    macro_rules! pick {
        ($v:expr) => {{
            let v = $v;
            match (cfa_pattern, sel) {
                (None, None) => (v, rx, ry),
                (None, Some(s)) => (imstats::select_area(&v, rx, ry, s.x, s.y, s.w, s.h), s.w, s.h),
                (Some(p), None) => {
                    let d = imstats::extract_cfa(&v, rx, ry, p, (-layer - 1) as u8);
                    let n = d.len();
                    (d, n, 1)
                }
                (Some(p), Some(s)) => {
                    let d = imstats::extract_cfa_area(&v, rx, ry, p, (-layer - 1) as u8, s.x, s.y, s.w, s.h);
                    let n = d.len();
                    (d, n, 1)
                }
            }
        }};
    }
    let st = match cfa::plan_plane(img, plane) {
        Samples::Floats(v) => {
            let (d, nx, ny) = pick!(v);
            if layer < 0 && sel.is_some() && d.is_empty() {
                return Ok((None, Some(format!("Failed to compute CFA statistics for channel {}", -layer - 1))));
            }
            imstats::stats_float(&d, nx, ny, option, None, depth)
        }
        Samples::Words(v) => {
            let (d, nx, ny) = pick!(v);
            if layer < 0 && sel.is_some() && d.is_empty() {
                return Ok((None, Some(format!("Failed to compute CFA statistics for channel {}", -layer - 1))));
            }
            imstats::stats_ushort(&d, nx, ny, option, None, depth)
        }
    };
    Ok((st, None))
}

/// `gfit.keywords.bayer_pattern[0] != '\0'`.
fn has_bayer_keyword(img: &Image) -> bool {
    img.meta.get_str("BAYERPAT").is_some_and(|s| !s.trim().is_empty())
}

fn is_ushort(img: &Image) -> bool {
    cfa::plan_depth(img) != Depth::Float
}

/// the engine `image_cfa_warning_check`.
pub(super) fn cfa_warning(img: &Image, out: &mut Vec<String>) {
    if img.channels() == 1 && has_bayer_keyword(img) {
        out.push(
            "Warning: an undebayered CFA image is loaded. Applying an image function not intended for this kind of image. \
             This is likely to give poor results: check your intended workflow."
                .into(),
        );
    }
}

fn layer_name(nplane: usize, c: usize) -> &'static str {
    match c {
        0 if nplane == 1 => "B&W",
        0 => "Red",
        1 => "Green",
        _ => "Blue",
    }
}

fn stats_json(c: usize, s: &ImStats) -> Value {
    json!({
        "channel": c, "total": s.total, "ngoodpix": s.ngoodpix, "mean": s.mean, "median": s.median,
        "sigma": s.sigma, "min": s.min, "max": s.max, "bgnoise": s.bgnoise, "avgdev": s.avg_dev,
        "mad": s.mad, "sqrtbwmv": s.sqrtbwmv, "norm_value": s.norm_value
    })
}

// ------------------------------------------------------------------------- boxselect

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum BoxSelect {
    Show,
    Clear,
    Set { x: i64, y: i64, w: i64, h: i64 },
}

/// `g_ascii_strtoull(s, &end, 10)` stored in an `int`: leading blanks, an optional sign
/// (negating in unsigned arithmetic), decimal digits, trailing text ignored. `None` when no
/// digit is read.
fn strtoull_int(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (neg, rest) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let mut v: u64 = 0;
    for d in digits.bytes() {
        v = v.saturating_mul(10).saturating_add(u64::from(d - b'0'));
    }
    let v = if neg { v.wrapping_neg() } else { v };
    Some(i64::from(v as u32 as i32))
}

fn parse_boxselect(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return ser(&BoxSelect::Show);
    }
    if args[0] == "-clear" {
        if args.len() > 1 {
            return Err(Error::param("arguments", "Too many arguments to boxselect, use either -clear or the coordinates, not both."));
        }
        return ser(&BoxSelect::Clear);
    }
    let bad = || Error::param("arguments", "Please specify x, y, w and h, aborting");
    if args.len() != 4 {
        return Err(bad());
    }
    let v: Vec<i64> = args.iter().map(|a| strtoull_int(a).ok_or_else(bad)).collect::<Result<_>>()?;
    if v[2] == 0 || v[3] == 0 {
        return Err(bad());
    }
    ser(&BoxSelect::Set { x: v[0], y: v[1], w: v[2], h: v[3] })
}

fn exec_boxselect(e: &mut Engine, p: &Value) -> Result<Outcome> {
    // The window shows the four edges of the selection all the time; only a `set` operation reads
    // them, so a `show` or a `clear` from the window carries them along without effect.
    let tag = p.get("op").and_then(Value::as_str).unwrap_or("show");
    let only_op = serde_json::json!({ "op": tag });
    let op: BoxSelect = de(if tag == "set" { p } else { &only_op })?;
    match op {
        BoxSelect::Show => Ok(Outcome::msg(match e.selection {
            Some(s) => format!("Current selection [x, y, w, h]: {} {} {} {}", s.x, s.y, s.w, s.h),
            None => "No current selection in image".into(),
        })),
        BoxSelect::Clear => {
            e.selection = None;
            Ok(Outcome::msg("Selected area in image was cleared"))
        }
        BoxSelect::Set { x, y, w, h } => {
            let img = e.image()?;
            let (rx, ry) = (img.width() as i64, img.height() as i64);
            if x + w > rx || y + h > ry {
                return Err(Error::param(
                    "selection",
                    format!("The provided coordinates are outside the dimension of the currently loaded image ({rx} x {ry})."),
                ));
            }
            if x < 0 || y < 0 || w < 0 || h < 0 {
                return Err(Error::param("selection", "Please specify x, y, w and h, aborting"));
            }
            let mut out = Outcome::default();
            if e.selection.is_some() {
                out.messages.push("Overriding previous selection".into());
            }
            let s = Selection { x: x as usize, y: y as usize, w: w as usize, h: h as usize };
            e.selection = Some(s);
            out.messages.push(format!("Current selection [x, y, w, h]: {x} {y} {w} {h}"));
            out.data = Some(json!({"x": s.x, "y": s.y, "w": s.w, "h": s.h}));
            Ok(out)
        }
    }
}

// ------------------------------------------------------------------------- stat

#[derive(Debug, Serialize, Deserialize)]
struct WordsParams {
    #[serde(default)]
    words: Vec<String>,
}

fn parse_words(args: &[String]) -> Result<Value> {
    ser(&WordsParams { words: args.to_vec() })
}

/// `process_stat`: `-cfa` is honoured only as the single argument of a mono image with a
/// Bayer keyword, `main` only as the last of exactly the expected words (case-sensitive);
/// other words are ignored, as in the engine. The statistics are always computed with
/// `STATS_MAIN` on the engine's thread budget.
fn exec_stat(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: WordsParams = de(p)?;
    let words = &pp.words;
    // `imgstats` was the same report with the file facts on top: the alias reaches it through
    // the one command.
    if words.iter().any(|w| w == "-full") {
        return super::sequence_tools::exec_imgstats(e, &serde_json::json!({}));
    }
    let nb = words.len() + 1;
    let img = e.image()?;
    let mut nplane = img.channels();
    let mut cfa_mode = false;
    let mut argidx = 1usize;
    if nb == 2 && words[0] == "-cfa" && nplane == 1 && has_bayer_keyword(img) {
        nplane = 3;
        cfa_mode = true;
        if let Some(s) = e.selection
            && ((s.w != 0 && s.w < 2) || (s.h != 0 && s.h < 2))
        {
            return Err(Error::param(
                "selection",
                "Statistics cannot be made on CFA images with a selection smaller than a 2x2 square, aborting",
            ));
        }
        argidx = 2;
    }
    let main = nb == argidx + 1 && words[argidx - 1] == "main";
    let ushort = is_ushort(img);
    let mut out = Outcome::default();
    let mut rows = Vec::new();
    let selection = e.selection;
    let measured = crate::parx::task_range(nplane, |layer| {
        let super_layer = if cfa_mode { -(layer as i32) - 1 } else { layer as i32 };
        image_statistics(img, super_layer, selection, STATS_MAIN)
    });
    for (layer, measured) in measured.into_iter().enumerate() {
        let (st, msg) = measured?;
        if let Some(m) = msg {
            out.messages.push(m);
        }
        let Some(s) = st else {
            out.messages.push(format!("Statistics computation failed for channel {layer} (all nil?)."));
            continue;
        };
        let name = layer_name(nplane, layer);
        let k = if ushort { 1.0 } else { 65535.0 };
        let line = if !main {
            if ushort {
                format!(
                    "{name} layer: Mean: {:.6}, Median: {:.1}, Sigma: {:.6}, Min: {:.1}, Max: {:.1}, bgnoise: {:.6}",
                    s.mean, s.median, s.sigma, s.min, s.max, s.bgnoise
                )
            } else {
                format!(
                    "{name} layer: Mean: {:.1}, Median: {:.1}, Sigma: {:.1}, Min: {:.1}, Max: {:.1}, bgnoise: {:.1}",
                    s.mean * k,
                    s.median * k,
                    s.sigma * k,
                    s.min * k,
                    s.max * k,
                    s.bgnoise * k
                )
            }
        } else {
            format!(
                "{name} layer: Mean: {:.1}, Median: {:.1}, Sigma: {:.1}, Min: {:.1}, Max: {:.1}, bgnoise: {:.1}, avgDev: {:.1}, MAD: {:.1}, sqrt(BWMV): {:.1}",
                s.mean * k,
                s.median * k,
                s.sigma * k,
                s.min * k,
                s.max * k,
                s.bgnoise * k,
                s.avg_dev * k,
                s.mad * k,
                s.sqrtbwmv * k
            )
        };
        out.messages.push(line);
        rows.push(stats_json(layer, &s));
    }
    out.data = Some(json!({ "cfa": cfa_mode, "main": main, "layers": rows }));
    Ok(out)
}

// ------------------------------------------------------------------------- bg / bgnoise / entropy

/// `process_bg`: the median of `STATS_BASIC` statistics per layer, on the selection when
/// there is one.
fn exec_bg(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let mut msgs = Vec::new();
    cfa_warning(img, &mut msgs);
    let ushort = is_ushort(img);
    // get_normalized_value: 255 when the maximum of every layer is at most 255.
    let norm = if ushort {
        let mut maxi = f64::MIN;
        for c in 0..img.channels() {
            if let Samples::Words(v) = cfa::plan_plane(img, c) {
                let (_, mx) = imstats::minmax_u16(&v);
                maxi = maxi.max(f64::from(mx));
            }
        }
        if maxi <= 255.0 { 255.0 } else { 65535.0 }
    } else {
        1.0
    };
    let mut vals = Vec::new();
    let selection = e.selection;
    let measured = crate::parx::task_range(img.channels(), |c| image_statistics(img, c as i32, selection, STATS_BASIC));
    for (c, measured) in measured.into_iter().enumerate() {
        let (st, _) = measured?;
        let bg = match st {
            Some(s) => s.median,
            None => {
                msgs.push("Error: statistics computation failed.".into());
                -1.0
            }
        };
        let (us, shown) = if ushort {
            (robust::round_to_word(bg), bg / norm)
        } else {
            (robust::roundf_to_word(bg as f32 * robust::USHRT_MAX_SINGLE), bg)
        };
        msgs.push(format!("Background value (channel: #{c}): {us} ({})", fmt_e(shown, 3)));
        vals.push(shown);
    }
    Ok(Outcome { messages: msgs, data: Some(json!({ "background": vals })) })
}

/// `process_bgnoise` (`noise_worker`): `STATS_SIGMEAN` statistics of every layer (never the
/// selection).
fn exec_bgnoise(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let mut msgs = Vec::new();
    cfa_warning(img, &mut msgs);
    msgs.push("Noise standard deviation: calculating...".to_string());
    let ushort = is_ushort(img);
    let mut vals = Vec::new();
    let measured = crate::parx::task_range(img.channels(), |c| image_statistics(img, c as i32, None, STATS_SIGMEAN));
    for (c, measured) in measured.into_iter().enumerate() {
        let (st, _) = measured?;
        let Some(s) = st else {
            msgs.push("Error: statistics computation failed.".into());
            return Ok(Outcome { messages: msgs, data: None });
        };
        if ushort {
            msgs.push(format!("Background noise value (channel: #{c}): {:.3} ({})", s.bgnoise, fmt_e(s.bgnoise / s.norm_value, 3)));
            vals.push(s.bgnoise / s.norm_value);
        } else {
            msgs.push(format!("Background noise value (channel: #{c}): {:.3} ({})", s.bgnoise * 65535.0, fmt_e(s.bgnoise, 3)));
            vals.push(s.bgnoise);
        }
    }
    Ok(Outcome { messages: msgs, data: Some(json!({ "bgnoise": vals })) })
}

/// GSL `gsl_histogram_set_ranges_uniform` + `gsl_histogram_increment` on `[0, xmax)` with
/// `nbins` bins: the bin of `x`, `None` outside the range.
fn gsl_bin(ranges: &[f64], x: f64) -> Option<usize> {
    let n = ranges.len() - 1;
    if !(x >= ranges[0] && x < ranges[n]) {
        return None;
    }
    let mut i = (((x - ranges[0]) / (ranges[n] - ranges[0])) * n as f64) as usize;
    if i >= n {
        i = n - 1;
    }
    if x >= ranges[i] && x < ranges[i + 1] {
        return Some(i);
    }
    let (mut lower, mut upper) = (0usize, n);
    while upper - lower > 1 {
        let mid = (upper + lower) / 2;
        if x >= ranges[mid] {
            lower = mid;
        } else {
            upper = mid;
        }
    }
    Some(lower)
}

fn uniform_ranges(nbins: usize, xmax: f64) -> Vec<f64> {
    (0..=nbins)
        .map(|i| {
            let f1 = (nbins - i) as f64 / nbins as f64;
            let f2 = i as f64 / nbins as f64;
            f1 * 0.0 + f2 * xmax
        })
        .collect()
}

/// the engine `entropy()` of one layer: `computeHisto` (zeros skipped, range `[0, 1 + 1/size)` for
/// float data, `[0, size + 1)` for WORDs) or `computeHisto_Selection` (zeros counted, range
/// `[0, 1]` or `[0, size]`), probabilities over the whole image size.
fn entropy_layer(img: &Image, c: usize, sel: Option<Selection>) -> f32 {
    let (rx, ry) = (img.width(), img.height());
    let byte = cfa::plan_depth(img) == Depth::Byte;
    let samples = cfa::plan_plane(img, c);
    let size = if byte && matches!(samples, Samples::Words(_)) { 255usize } else { 65535usize };
    let nbins = size + 1;
    let float = matches!(samples, Samples::Floats(_));
    let xmax = match (sel.is_some(), float) {
        (false, true) => 1.0 + 1.0 / size as f64,
        (false, false) => (size + 1) as f64,
        (true, true) => 1.0,
        (true, false) => size as f64,
    };
    let ranges = uniform_ranges(nbins, xmax);
    let values: Vec<f64> = match (&samples, sel) {
        (Samples::Floats(v), None) => crate::parx::gather(v, |_, &x| (x != 0.0).then(|| f64::from(x))),
        (Samples::Words(v), None) => crate::parx::gather(v, |_, &x| (x != 0).then(|| f64::from(x))),
        (Samples::Floats(v), Some(s)) => imstats::select_area(v, rx, ry, s.x, s.y, s.w, s.h).into_iter().map(f64::from).collect(),
        (Samples::Words(v), Some(s)) => imstats::select_area(v, rx, ry, s.x, s.y, s.w, s.h).into_iter().map(f64::from).collect(),
    };
    // whole counts: the same in any order, on every core
    let bins = crate::parx::histogram(&values, nbins, |x| gsl_bin(&ranges, *x));
    let n = (rx * ry) as f64;
    let mut e = 0.0f32;
    for b in bins {
        let p = b as f64 / n;
        if p > 0.0 {
            e = (f64::from(e) - p * p.ln()) as f32;
        }
    }
    e
}

fn exec_entropy(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let mut msgs = Vec::new();
    cfa_warning(img, &mut msgs);
    let sel = e.selection.filter(|s| s.w > 0 && s.h > 0);
    if let Some(s) = sel
        && !s.fits(img.width(), img.height())
    {
        return Err(Error::param("selection", "the selection is outside the image (use boxselect -clear)"));
    }
    let layers = crate::parx::task_range(img.channels(), |c| entropy_layer(img, c, sel));
    let mut total = 0.0f32;
    for e in layers {
        total += e;
    }
    msgs.push(format!("Entropy: {total:.3}"));
    Ok(Outcome { messages: msgs, data: Some(json!({ "entropy": total })) })
}

// ------------------------------------------------------------------------- seqstat

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum SeqStatOption {
    Basic,
    Main,
    Full,
}

impl SeqStatOption {
    fn bits(self) -> u32 {
        match self {
            Self::Basic => STATS_BASIC,
            Self::Main => STATS_MAIN,
            Self::Full => STATS_NORM | STATS_MAIN,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct SeqStatParams {
    seq: String,
    csv: String,
    option: SeqStatOption,
    #[serde(default)]
    cfa: bool,
}

fn parse_seqstat(args: &[String]) -> Result<Value> {
    if args.len() < 2 {
        return Err(Error::param("arguments", "usage: seqstat sequencename output_file [option] [-cfa]"));
    }
    let mut p = SeqStatParams { seq: args[0].clone(), csv: args[1].clone(), option: SeqStatOption::Main, cfa: false };
    if let Some(w) = args.get(2) {
        match w.as_str() {
            "main" => p.option = SeqStatOption::Main,
            "full" => p.option = SeqStatOption::Full,
            "basic" => p.option = SeqStatOption::Basic,
            "-cfa" => p.cfa = true,
            _ => return Err(Error::param("arguments", format!("Unknown parameter {w}, aborting."))),
        }
        if let Some(w4) = args.get(3) {
            if w4 == "-cfa" {
                p.cfa = true;
            } else {
                return Err(Error::param("arguments", format!("Unknown parameter {w4}, aborting.")));
            }
        }
    }
    ser(&p)
}

fn seqstat_line(option: SeqStatOption, i: usize, layer: usize, s: &ImStats) -> String {
    let mut f = vec![s.mean, s.median, s.sigma, s.min, s.max, s.bgnoise];
    if option != SeqStatOption::Basic {
        f.extend([s.avg_dev, s.mad, s.sqrtbwmv]);
    }
    if option == SeqStatOption::Full {
        f.extend([s.location, s.scale]);
    }
    // The rows are `g_strdup_printf("%e")` of glib: two digits in the exponent on every system.
    let vals: Vec<String> = crate::parx::map_collect(&f[..], |v| astrot_seq::cfmt::fmt_e_card(*v, 6));
    format!("{}\t{}\t{}\n", i + 1, layer, vals.join("\t"))
}

/// `process_seq_stat` with `apply_stats_to_sequence`: every included frame is read like
/// `load`, its statistics are taken from the `.seq` cache when complete for the option
/// (an incomplete cached entry is reset and recomputed, as the engine's cache-only call does),
/// computed single-threaded otherwise and stored (except per-CFA-channel statistics and
/// statistics of a selection, which the engine never stores). The CSV is written with `%e`
/// numbers, then the `.seq` is rewritten with its `M` lines.
fn exec_seqstat(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqStatParams = de(v)?;
    let mut seq = super::sequence::load_sequence(e, &p.seq)?;
    let option = p.option.bits();
    let sel = e.selection.filter(|s| s.w > 0 && s.h > 0);
    let nb_data_layers = if p.cfa { 3 } else { seq.nb_layers.max(1) as usize };
    let included: Vec<usize> = (0..seq.imgparam.len()).filter(|&i| seq.imgparam[i].incl).collect();
    if included.is_empty() {
        return Err(Error::param("sequence", "No image selected for processing, aborting"));
    }
    let mut messages = vec!["Statistics: processing...".to_string()];
    let mut lines: Vec<Option<String>> = vec![None; included.len() * nb_data_layers];
    let mut failure: Option<Error> = None;
    // As many frames at once as the processors and the memory left allow.
    let samples = (seq.rx.max(1) as u64) * (seq.ry.max(1) as u64) * (seq.nb_layers.max(1) as u64);
    let room = astrot_core::host::available_memory_bytes().unwrap_or(u64::MAX) / 2 / (samples * 16).max(1);
    let workers = astrot_seq::parallel::max_threads().min(usize::try_from(room).unwrap_or(usize::MAX)).max(1);
    'frames: for (turn, batch) in included.chunks(workers).enumerate() {
        let done = astrot_seq::parallel::map_ordered(batch, workers, |&i| {
            seq.image_path(i)?;
            Some(seq.load_image(i).map(|img| {
                let is_cfa = has_bayer_keyword(&img) && p.cfa;
                let layers = if img.channels() as i32 != seq.nb_layers {
                    0
                } else if is_cfa {
                    3
                } else {
                    img.channels()
                };
                let stats: Vec<_> = (0..layers)
                    .map(|layer| {
                        let cached = !is_cfa
                            && sel.is_none()
                            && seq
                                .stats
                                .get(layer)
                                .and_then(|v| v.get(i))
                                .copied()
                                .flatten()
                                .is_some_and(|c| imstats::cache_satisfies(&c, option));
                        let super_layer = if is_cfa { -(layer as i32) - 1 } else { layer as i32 };
                        (!cached).then(|| image_statistics(&img, super_layer, sel, option))
                    })
                    .collect();
                (img.channels(), is_cfa, stats)
            }))
        });
        for (k, (&i, done)) in batch.iter().zip(done).enumerate() {
            let o = turn * workers + k;
            let Some(done) = done else {
                return Err(Error::param("sequence", format!("image {} of sequence {} not found", i + 1, seq.name)));
            };
            let (channels, is_cfa, mut stats) = match done {
                Ok(done) => done,
                Err(err) => {
                    failure = Some(err);
                    break 'frames;
                }
            };
            if channels as i32 != seq.nb_layers {
                messages.push(format!(
                    "Image #{}: number of layers ({}) is not consistent with sequence ({}), aborting",
                    i + 1,
                    channels,
                    seq.nb_layers
                ));
                failure = Some(Error::format("sequence", "number of layers is not consistent with the sequence"));
                break 'frames;
            }
            for (layer, found) in stats.iter_mut().enumerate() {
                let stored = !is_cfa && sel.is_none();
                let cached = if stored { seq.stats.get(layer).and_then(|v| v.get(i)).copied().flatten() } else { None };
                let st = match found.take() {
                    None => cached,
                    Some(found) => {
                        let (st, msg) = found?;
                        if let Some(m) = msg {
                            messages.push(m);
                        }
                        if stored {
                            // the engine resets an incomplete cached entry before recomputing into it,
                            // and keeps the reset entry if the computation fails.
                            let n = seq.number.max(0) as usize;
                            if seq.stats.len() <= layer {
                                seq.stats.resize(layer + 1, vec![None; n]);
                            }
                            if let Some(slot) = seq.stats[layer].get_mut(i) {
                                match st {
                                    Some(s) => *slot = Some(s),
                                    None if slot.is_some() => *slot = Some(ImStats::default()),
                                    None => {}
                                }
                            }
                        }
                        st
                    }
                };
                let Some(s) = st else {
                    messages.push("Error: statistics computation failed.".into());
                    failure = Some(Error::param("statistics", format!("statistics computation failed for image {}", i + 1)));
                    break 'frames;
                };
                lines[o * nb_data_layers + layer] = Some(seqstat_line(p.option, i, layer, &s));
            }
        }
    }
    if failure.is_some() {
        messages.push("Sequence processing failed.".into());
    } else {
        messages.push("Sequence processing succeeded.".into());
    }
    // stat_finalize_hook runs in every case.
    let header = match p.option {
        SeqStatOption::Basic => "image\tchan\tmean\tmedian\tsigma\tmin\tmax\tnoise\n",
        SeqStatOption::Main => "image\tchan\tmean\tmedian\tsigma\tmin\tmax\tnoise\tavgDev\tmad\tsqrtbwmv\n",
        SeqStatOption::Full => "image\tchan\tmean\tmedian\tsigma\tmin\tmax\tnoise\tavgDev\tmad\tsqrtbwmv\tlocation\tscale\n",
    };
    let mut csv = String::from(header);
    for l in lines.iter().flatten() {
        csv.push_str(l);
    }
    let dest = e.resolve(&p.csv);
    astrot_core::atomic::save(&dest, csv.as_bytes()).map_err(|err| Error::io(&dest, err))?;
    messages.push(format!("Statistic file {} was successfully created.", dest.display()));
    seq.write()?;
    if let Some(err) = failure {
        return Err(err);
    }
    Ok(Outcome { messages, data: Some(json!({ "csv": dest.display().to_string(), "images": included.len(), "layers": nb_data_layers })) })
}

// ------------------------------------------------------------------------- registry

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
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
        CommandSpec {
            origins: &[Engine, Application, Toolkit],
            aliases: &["imgstats"],
            ..s(
                "stat",
                "stat [-cfa] [main] | stat -full",
                "Per-channel statistics of the image or the selection",
                true,
                parse_words,
                exec_stat,
            )
        },
        s(
            "seqstat",
            "seqstat sequencename output_file [option] [-cfa]",
            "Statistics of every selected frame of a sequence into a CSV file (basic, main or full)",
            false,
            parse_seqstat,
            exec_seqstat,
        ),
        s(
            "boxselect",
            "boxselect [-clear] [x y width height]",
            "Show, set or clear the selection used by stat, bg, entropy, crop, fill",
            true,
            parse_boxselect,
            exec_boxselect,
        ),
        s("bg", "bg", "Background level of each channel (median, on the selection if any)", true, super::no_args, exec_bg),
        CommandSpec {
            aliases: &["noiseest"],
            ..s(
                "bgnoise",
                "bgnoise",
                "Background noise of each channel with its SNR (CFITSIO FnNoise1)",
                true,
                super::no_args,
                exec_bgnoise,
            )
        },
        s("entropy", "entropy", "Entropy of the image (or of the selection)", true, super::no_args, exec_entropy),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn strtoull_matches_glib() {
        assert_eq!(strtoull_int("12"), Some(12));
        assert_eq!(strtoull_int(" 7px"), Some(7));
        assert_eq!(strtoull_int("-3"), Some(-3));
        assert_eq!(strtoull_int("x"), None);
    }

    #[test]
    fn seqstat_arguments_follow_plan() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let p: SeqStatParams = de(&parse_seqstat(&a(&["s", "o.csv"])).unwrap()).unwrap();
        assert_eq!(p.option, SeqStatOption::Main);
        let p: SeqStatParams = de(&parse_seqstat(&a(&["s", "o.csv", "basic", "-cfa"])).unwrap()).unwrap();
        assert!(p.cfa && p.option == SeqStatOption::Basic);
        let p: SeqStatParams = de(&parse_seqstat(&a(&["s", "o.csv", "-cfa"])).unwrap()).unwrap();
        assert!(p.cfa && p.option == SeqStatOption::Main);
        assert!(parse_seqstat(&a(&["s", "o.csv", "-cfa", "basic"])).is_err());
        assert!(parse_seqstat(&a(&["s", "o.csv", "Basic"])).is_err());
    }

    #[test]
    fn csv_lines_use_c_exponent_format() {
        let s = ImStats { mean: 1234.5, median: 0.0, sigma: 1e-7, min: 1.0, max: 65535.0, bgnoise: 12.25, ..Default::default() };
        let l = seqstat_line(SeqStatOption::Basic, 0, 2, &s);
        // glib's `g_strdup_printf` writes two exponent digits on every system (measured against
        // the Windows build of the engine).
        let expected = "1\t2\t1.234500e+03\t0.000000e+00\t1.000000e-07\t1.000000e+00\t6.553500e+04\t1.225000e+01\n";
        assert_eq!(l, expected);
    }

    #[test]
    fn gsl_bins_match_uniform_ranges() {
        let r = uniform_ranges(4, 1.0);
        assert_eq!(gsl_bin(&r, 0.0), Some(0));
        assert_eq!(gsl_bin(&r, 0.25), Some(1));
        assert_eq!(gsl_bin(&r, 0.999), Some(3));
        assert_eq!(gsl_bin(&r, 1.0), None);
    }
}
