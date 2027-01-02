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

use astrot_core::{Error, Image, Result, SampleFormat};
use astrot_expr::tinyexpr;
use astrot_stats::imstats::STATS_MAIN;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cfa::{self, Samples};
use super::{de, ser, statistics};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// `MAX_IMAGES` of the pixel math runner.
const MAX_IMAGES: usize = 10;
/// `T_CURRENT`: the variable standing for the loaded image.
const T_CURRENT: &str = "gfit";

#[derive(Debug, Serialize, Deserialize)]
struct PmParams {
    /// `word[1]` as tokenised.
    expression: String,
    /// `word[2..]`.
    options: Vec<String>,
}

/// The one pixel math tool. An expression with references (`-ref=`) or with the channel names of
/// the dialog (`r`, `g`, `b`, `I1`..`I10`, `R=`...) runs the reference kernel on the open image; the
/// word-list kernel, which names its inputs between dollars and writes the result as a new frame,
/// runs otherwise. `-mode=` settles the doubt when an expression is valid for both.
fn parse_pm_unified(args: &[String]) -> Result<Value> {
    let mut mode = "";
    let mut rest: Vec<String> = Vec::new();
    for a in args {
        if let Some(v) = a.strip_prefix("-mode=") {
            mode = match v.to_ascii_lowercase().as_str() {
                "tstar" | "dialog" => "tstar",
                "pipeline" | "new" => "pipeline",
                other => {
                    return Err(Error::param("mode", format!("unknown mode {other} (tstar, pipeline)")));
                }
            };
        } else {
            rest.push(a.clone());
        }
    }
    let tstar = match mode {
        "tstar" => true,
        "pipeline" => false,
        _ => {
            let has_ref = rest.iter().any(|a| a.starts_with("-ref="));
            let expr = rest.first().map(String::as_str).unwrap_or_default();
            has_ref || tstar_expression(expr)
        }
    };
    let sub = if tstar { super::process_dialogs::parse_pixel_math(&rest)? } else { parse_pm(&rest)? };
    // The rows of the window are the fields of the chosen kernel, at the top level, so the dialog
    // shows them and writes them back into the line.
    Ok(flatten(json!({ "tstar": tstar }), sub))
}

/// An expression that only the reference kernel can read: an assignment to one of its outputs, or a
/// bare channel name of its variables. `$name$` is the word list and wins over both.
fn tstar_expression(expr: &str) -> bool {
    if expr.contains('$') {
        return false;
    }
    let upper = expr.to_ascii_uppercase();
    for key in ["R=", "G=", "B="] {
        if upper.contains(key) {
            return true;
        }
    }
    expr.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|tok| {
        let t = tok.to_ascii_lowercase();
        matches!(t.as_str(), "r" | "g" | "b" | "img")
            || (t.len() > 1 && t.len() <= 3 && t.starts_with('i') && t[1..].chars().all(|c| c.is_ascii_digit()))
    })
}

fn exec_pm_unified(e: &mut Engine, p: &Value) -> Result<Outcome> {
    if p.get("tstar").and_then(Value::as_bool).unwrap_or(false) { super::process_dialogs::exec_pixel_math(e, p) } else { exec_pm(e, p) }
}

/// The fields of `sub` laid beside the keys of `head`: the canonical parameters of a consolidated
/// tool are flat, the way the rows of its window are.
fn flatten(head: Value, sub: Value) -> Value {
    let mut out = head;
    if let (Some(map), Some(inner)) = (out.as_object_mut(), sub.as_object()) {
        for (k, v) in inner {
            map.insert(k.clone(), v.clone());
        }
    }
    out
}

fn parse_pm(args: &[String]) -> Result<Value> {
    // The window writes the expression as a row (`-expression=...`); the word list gives it
    // first, unquoted.
    let mut rest: Vec<String> = args.iter().filter(|a| !a.starts_with("-expression=")).cloned().collect();
    let expression = match words::opt(args, "expression") {
        Some(v) => v.to_string(),
        None => match args.first() {
            Some(v) if !v.starts_with('-') => {
                rest.remove(0);
                v.clone()
            }
            _ => return Err(words::usage_err("pm \"expression\" [-rescale [low] [high]] [-nosum]")),
        },
    };
    ser(&PmParams { expression, options: rest })
}

/// `g_regex_replace("\\$T(?![A-Za-z0-9_])", ..., "gfit")`.
fn replace_t(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'$' && b.get(i + 1) == Some(&b'T') && !b.get(i + 2).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
            out.push_str(T_CURRENT);
            i += 2;
        } else {
            let ch = s[i..].chars().next().unwrap_or('\u{fffd}');
            out.push(ch);
            i += ch.len_utf8().max(1);
        }
    }
    out
}

/// The variable names between `$` pairs (an even number of `$`), unique, in order of first
/// appearance.
fn variable_names(s: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (k, part) in s.split('$').enumerate() {
        if k % 2 == 1 && !names.iter().any(|n| n == part) {
            names.push(part.to_string());
        }
    }
    names
}

/// `g_ascii_strtod` with the engine's range check of the `-rescale` values.
fn rescale_value(w: Option<&String>) -> Result<f32> {
    let bad = || Error::param("rescale", "Rescale can only be done in the [0, 1] range.");
    let w = w.ok_or_else(bad)?;
    let v = super::misc::strtod_prefix(w).ok_or_else(bad)? as f32;
    if !(0.0..=1.0).contains(&v) {
        return Err(bad());
    }
    Ok(v)
}

/// The range of `-rescale`, when asked for, and whether the exposures are added up (`-nosum`): in
/// any order, with both limits of the range or none.
fn options_of(words: &[String]) -> Result<(Option<(f32, f32)>, bool)> {
    let (mut rescale, mut do_sum) = (None, true);
    let mut left = words.iter().peekable();
    while let Some(w) = left.next() {
        match w.as_str() {
            "-nosum" => do_sum = false,
            "-rescale" if left.peek().is_some_and(|next| !next.starts_with('-')) => {
                rescale = Some((rescale_value(left.next())?, rescale_value(left.next())?));
            }
            "-rescale" => rescale = Some((0.0, 1.0)),
            other => return Err(Error::param("arguments", format!("Unknown parameter {other}, aborting."))),
        }
    }
    Ok((rescale, do_sum))
}

/// A loaded pixel math operand in the engine's memory order (float, as `force_float` reads it).
struct Operand {
    image: Image,
    planes: Vec<Vec<f32>>,
}

/// The full scale of the words of a frame: 255 for an 8-bit one.
fn word_scale(img: &Image) -> f32 {
    if img.meta.source_format == Some(SampleFormat::U8) { 255.0 } else { 65535.0 }
}

fn load_operand(e: &Engine, name: &str) -> Result<Operand> {
    let path = super::io::find_input(e, name)?;
    let mut image = astrot_io::load(&path)?;
    let planes: Vec<Vec<f32>> = (0..image.channels())
        .map(|c| match cfa::plan_plane(&image, c) {
            Samples::Floats(v) => v,
            Samples::Words(v) => {
                let inv = 1.0f32 / word_scale(&image);
                crate::parx::map_collect(&v[..], |&w| f32::from(w) * inv)
            }
        })
        .collect();
    if !image.meta.plan_float && image.meta.source_format != Some(SampleFormat::F32) {
        // Statistics functions see the float data `force_float` produced.
        for (c, p) in planes.iter().enumerate() {
            cfa::set_plan_plane(&mut image, c, &Samples::Floats(p.clone()));
        }
        image.meta.plan_float = true;
    }
    Ok(Operand { image, planes })
}

/// `parse_image_functions` for channel `c`: returns the expression with the statistics
/// functions replaced by their values.
fn image_functions(expr: &str, c: usize, loaded: Option<&Image>, vars: &[(String, &Image)]) -> Result<String> {
    let mut result = expr.to_string();
    while let Some((start, open, close)) = first_call(&result) {
        let function = result[start..open].to_string();
        let param = result[open + 1..close].to_string();
        let full = result[start..=close].to_string();
        let target = if param == T_CURRENT { loaded } else { vars.iter().find(|(n, _)| *n == param).map(|(_, i)| *i) };
        let mut st = astrot_stats::imstats::ImStats {
            median: 0.0,
            mean: 0.0,
            min: 0.0,
            max: 0.0,
            bgnoise: 0.0,
            avg_dev: 0.0,
            mad: 0.0,
            sigma: 0.0,
            sqrtbwmv: 0.0,
            ..Default::default()
        };
        let (mut w, mut h) = (0.0, 0.0);
        if let Some(img) = target {
            match statistics::image_statistics(img, c as i32, None, STATS_MAIN)? {
                (Some(s), _) => st = s,
                (None, _) => return Ok(result),
            }
            w = img.width() as f64;
            h = img.height() as f64;
        }
        let value = match function.as_str() {
            "mean" => st.mean,
            "med" | "median" => st.median,
            "min" => st.min,
            "max" => st.max,
            "noise" => st.bgnoise,
            "adev" => st.avg_dev,
            "bwmv" => st.sqrtbwmv * st.sqrtbwmv,
            "mad" | "mdev" => st.mad,
            "sdev" => st.sigma,
            "width" | "w" => w,
            "height" | "h" => h,
            _ => break,
        };
        let Some(pos) = result.find(&full) else { break };
        result = format!("{}{}{}", &result[..pos], astrot_seq::cfmt::fmt_g(value), &result[pos + full.len()..]);
    }
    Ok(result)
}

/// First match of `(\w+)\((\w+)\)`: (start of the name, `(` index, `)` index).
fn first_call(s: &str) -> Option<(usize, usize, usize)> {
    let b = s.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut i = 0;
    while i < b.len() {
        if !word(b[i]) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < b.len() && word(b[j]) {
            j += 1;
        }
        if b.get(j) == Some(&b'(') {
            let mut k = j + 1;
            while k < b.len() && word(b[k]) {
                k += 1;
            }
            if k > j + 1 && b.get(k) == Some(&b')') {
                return Some((i, j, k));
            }
        }
        i = j;
    }
    None
}

/// `merge_fits_headers_to_result2` on the keywords AstroT keeps: the exposures of the frames that
/// make `out`, summed with `do_sum`.
pub fn merge_headers(out: &mut Image, sources: &[&Image], do_sum: bool) {
    use astrot_core::CardValue;
    let Some(first) = sources.first() else { return };
    let num = |m: &astrot_core::Metadata, k: &str| m.get_f64(k);
    let exposure_of = |m: &astrot_core::Metadata| num(m, "EXPTIME").or_else(|| num(m, "EXPOSURE")).unwrap_or(0.0);
    let stackcnt_of = |m: &astrot_core::Metadata| num(m, "STACKCNT").map_or(1.0, |v| v.max(1.0));
    let livetime_of = |m: &astrot_core::Metadata| num(m, "LIVETIME").filter(|v| *v > 0.0).unwrap_or_else(|| exposure_of(m));
    let mut meta = first.meta.clone();
    let mut stackcnt = stackcnt_of(&first.meta);
    let mut livetime = livetime_of(&first.meta);
    let mut exposure = exposure_of(&first.meta);
    let mut filter = first.meta.get_str("FILTER").map(str::to_string);
    let date_key = |m: &astrot_core::Metadata| {
        m.get_str("DATE-OBS")
            .and_then(astrot_stack::dates::parse_fits_date)
            .map(|d| (d.year, d.month, d.day, d.hour, d.minute, d.second, d.micro))
    };
    let mut date = date_key(&first.meta);
    let mut date_card = first.meta.card("DATE-OBS").cloned();
    let mut expstart = num(&first.meta, "EXPSTART").unwrap_or(0.0);
    let mut expend = num(&first.meta, "EXPEND").unwrap_or(0.0);
    for m in sources.iter().skip(1).map(|i| &i.meta) {
        // The earliest DATE-OBS, the earliest exposure start and the latest end.
        if let (Some(d), Some(c)) = (date, date_key(m))
            && d > c
        {
            date = Some(c);
            date_card = m.card("DATE-OBS").cloned();
        }
        let s = num(m, "EXPSTART").unwrap_or(0.0);
        if expstart > s {
            expstart = s;
        }
        let x = num(m, "EXPEND").unwrap_or(0.0);
        if expend < x {
            expend = x;
        }
        if filter.as_deref() != m.get_str("FILTER") {
            filter = Some("mixed".into());
        }
        if do_sum {
            stackcnt += stackcnt_of(m);
            livetime += livetime_of(m);
        }
        exposure += exposure_of(m);
    }
    exposure /= sources.len() as f64;
    meta.set("STACKCNT", CardValue::Int(stackcnt as i64), "Stack frames");
    if livetime > 0.0 {
        meta.set("LIVETIME", CardValue::Real(livetime), "[s] Exposure time after deadtime correction");
    }
    if exposure > 0.0 {
        let key = if meta.card("EXPTIME").is_some() || meta.card("EXPOSURE").is_none() { "EXPTIME" } else { "EXPOSURE" };
        meta.set(key, CardValue::Real(exposure), "[s] Exposure time duration");
    }
    if let Some(f) = filter.filter(|_| sources.len() > 1) {
        meta.set("FILTER", CardValue::Str(f), "Active filter name");
    }
    if let Some(c) = date_card {
        meta.set("DATE-OBS", c.value, &c.comment);
    }
    for (key, v, comment) in [
        ("EXPSTART", expstart, "[JD] Exposure start time (standard Julian date)"),
        ("EXPEND", expend, "[JD] Exposure end time (standard Julian date)"),
    ] {
        if v > 0.0 {
            meta.set(key, CardValue::Real(v), comment);
        } else {
            meta.cards.retain(|c| c.key != key);
        }
    }
    meta.source_format = out.meta.source_format;
    meta.plan_float = out.meta.plan_float;
    meta.display_top_down = first.meta.display_top_down;
    out.meta = meta;
}

fn exec_pm(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: PmParams = de(v)?;
    let unquoted = words::shell_unquote(&p.expression).ok_or_else(|| Error::param("expression", "the expression has unbalanced quotes"))?;
    let cleaned = replace_t(&unquoted);
    let has_gfit = cleaned != unquoted;
    if has_gfit && e.image.is_none() {
        return Err(Error::NoImage);
    }
    let count = cleaned.matches('$').count();
    if count == 0 && !has_gfit {
        return Err(Error::param(
            "expression",
            "You need to add at least a loaded image or one image as variable. Use $ tokens to surround the file names .",
        ));
    }
    if !count.is_multiple_of(2) {
        return Err(Error::param("expression", "There is an unmatched $. Please check the expression."));
    }
    let (rescale, do_sum) = options_of(&p.options)?;
    let names = variable_names(&cleaned);
    if names.len() > MAX_IMAGES {
        return Err(Error::param("expression", format!("A maximum of {MAX_IMAGES} images can be used in a single expression.")));
    }
    let mut operands = Vec::with_capacity(names.len());
    let mut dims: Option<(usize, usize, usize)> = None;
    for n in &names {
        let op = load_operand(e, n)?;
        let d = (op.image.width(), op.image.height(), op.image.channels());
        if let Some(first) = dims.filter(|x| *x != d) {
            return Err(Error::param("expression", super::unlike(first, d)));
        }
        dims.get_or_insert(d);
        operands.push(op);
    }
    if has_gfit {
        let g = e.image()?;
        let d = (g.width(), g.height(), g.channels());
        if let Some(first) = dims.filter(|x| *x != d) {
            return Err(Error::param("expression", super::unlike(first, d)));
        }
        dims.get_or_insert(d);
    }
    let Some((width, height, channels)) = dims else {
        return Err(Error::param("expression", "no image in the expression"));
    };
    // Second unquoting, then `$name$` becomes `var_N` and blanks go away.
    let expression = words::shell_unquote(&cleaned).ok_or_else(|| Error::param("expression", "the expression has unbalanced quotes"))?;
    let mut renamed = String::with_capacity(expression.len());
    for (k, chunk) in expression.splitn(count + 1, '$').enumerate() {
        if k % 2 == 1 && k < count {
            let idx = names.iter().position(|n| n == chunk).map_or(k.div_ceil(2), |i| i + 1);
            renamed.push_str(&format!("var_{idx}"));
        } else {
            renamed.push_str(chunk);
        }
    }
    renamed.retain(|c| !matches!(c, ' ' | '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r'));
    let var_names: Vec<String> = (1..=operands.len()).map(|j| format!("var_{j}")).collect();

    let gfit = if has_gfit { e.image.as_ref() } else { None };
    let stats_vars: Vec<(String, &Image)> = var_names.iter().cloned().zip(operands.iter().map(|o| &o.image)).collect();
    let exprs: Vec<String> = (0..channels).map(|c| image_functions(&renamed, c, e.image.as_ref(), &stats_vars)).collect::<Result<_>>()?;
    let used: Vec<bool> = crate::parx::map_collect(&var_names[..], |n| exprs.iter().any(|x| x.contains(n.as_str())));
    let mut lookup: Vec<&str> = var_names.iter().map(String::as_str).collect();
    if has_gfit {
        lookup.push(T_CURRENT);
    }
    let mut nodes = Vec::with_capacity(channels);
    for x in &exprs {
        match tinyexpr::compile(x, &lookup) {
            Ok(n) => nodes.push(n),
            Err(at) => return Err(Error::param("expression", format!("Error in pixel math expression '{x}' at character {at}"))),
        }
    }

    // Evaluation, sample by sample in the engine's memory order.
    let force16 = e.save_format == SampleFormat::U16;
    let gplanes: Vec<Vec<f64>> = match gfit {
        Some(g) => (0..channels)
            .map(|c| match cfa::plan_plane(g, c) {
                Samples::Words(v) => crate::parx::map_collect(&v[..], |&w| f64::from(w) / f64::from(word_scale(g))),
                Samples::Floats(v) => crate::parx::map_collect(&v[..], |&x| f64::from(x)),
            })
            .collect(),
        None => Vec::new(),
    };
    let npix = width * height;
    let nvars = lookup.len();
    let mut out_f: Vec<Vec<f32>> = Vec::with_capacity(channels);
    for (c, node) in nodes.iter().enumerate() {
        let mut plane = vec![0.0f32; npix];
        crate::parx::chunks_mut_enum_init(
            &mut plane[..],
            width.max(1),
            || vec![0.0f64; nvars],
            |row, out, x| {
                for (i, slot) in (row * width.max(1)..).zip(out.iter_mut()) {
                    for (k, op) in operands.iter().enumerate() {
                        x[k] = f64::from(op.planes[c][i]);
                    }
                    if let Some(gp) = gplanes.get(c) {
                        x[nvars - 1] = gp[i];
                    }
                    let v = node.eval(x) as f32;
                    *slot = if force16 { f32::from(astrot_stats::robust::roundf_to_word(v * 65535.0)) } else { v };
                }
            },
        );
        out_f.push(plane);
    }
    if let Some((lo, hi)) = rescale {
        let (mut minimum, mut maximum) = (f32::MAX, -f32::MAX);
        // a sample that is not a number starts the search again: only then its order counts
        if out_f.iter().any(|plane| crate::parx::any(plane, |v| v.is_nan())) {
            for v in out_f.iter().flatten() {
                maximum = if maximum > *v { maximum } else { *v };
                minimum = if minimum < *v { minimum } else { *v };
            }
        } else {
            for (lo, hi) in out_f.iter().map(|plane| crate::parx::extremes(plane)) {
                (minimum, maximum) = (minimum.min(lo), maximum.max(hi));
            }
        }
        for plane in &mut out_f {
            crate::parx::each_mut(plane, |v| {
                *v = if force16 {
                    let (lo, hi) = (lo * 65535.0, hi * 65535.0);
                    f32::from(astrot_stats::robust::roundf_to_word((hi - lo) * (*v - minimum) / (maximum - minimum) + lo))
                } else {
                    ((hi - lo) * (*v - minimum)) / (maximum - minimum) + lo
                };
            });
        }
    }

    // The result image: data type from set16bits, headers from the operands (or `$T`).
    let template = operands.first().map(|o| &o.image).or(gfit).ok_or(Error::NoImage)?;
    let mut out = Image::new(width, height, channels)?;
    out.meta = template.meta.clone();
    out.meta.plan_float = !force16;
    out.meta.source_format = Some(if force16 { SampleFormat::U16 } else { SampleFormat::F32 });
    let sources: Vec<&Image> = operands.iter().zip(&used).filter(|(_, u)| **u).map(|(o, _)| &o.image).collect();
    if sources.is_empty() {
        if let Some(g) = e.image.as_ref() {
            let (sf, fl) = (out.meta.source_format, out.meta.plan_float);
            out.meta = g.meta.clone();
            out.meta.source_format = sf;
            out.meta.plan_float = fl;
        }
    } else {
        merge_headers(&mut out, &sources, do_sum);
    }
    for (c, plane) in out_f.into_iter().enumerate() {
        let s = if force16 { Samples::Words(crate::parx::map_collect(&plane, |v| *v as u16)) } else { Samples::Floats(plane) };
        cfa::set_plan_plane(&mut out, c, &s);
    }
    let summary = json!({ "expression": exprs.first(), "images": names, "rescale": rescale, "sum": do_sum });
    e.image = Some(out);
    e.image_path = Some(std::path::PathBuf::from("Pixel Math result"));
    Ok(Outcome { messages: Vec::new(), data: Some(summary) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "pm",
        aliases: &["pixel_math", "pixelmath"],
        usage: "pm \"expression\" [-rescale [low] [high]] [-nosum] | pm \"expression\" [-ref=file]... [-mode=tstar|pipeline]",
        summary: "Pixel Math: an expression over $file$ and $T, or over the channels r, g, b and the references I1 to I10",
        origins: &[Origin::Engine, Origin::Application],
        needs_image: false,
        records_history: false,
        parse: parse_pm_unified,
        exec: exec_pm_unified,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_star_reduction_is_the_same_with_files_and_with_references() {
        let dir = std::env::temp_dir().join(format!("astrot_star_reduction_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        // from black to white, the stars never under their background
        let (w, h) = (97, 53);
        let starless: Vec<f32> = (0..w * h * 3).map(|i| ((i * 7919) % 1001) as f32 / 1000.0).collect();
        let whole: Vec<f32> = starless.iter().enumerate().map(|(i, v)| v + (1.0 - v) * ((i * 31) % 11) as f32 / 10.0).collect();
        let opts = astrot_io::SaveOptions { sample: SampleFormat::F32, ..Default::default() };
        for (name, data) in [("a.fit", &whole), ("starless_a.fit", &starless)] {
            astrot_io::save(dir.join(name), &Image::from_planar(w, h, 3, data.clone()).unwrap(), &opts).unwrap();
        }
        e.exec_line("load a").unwrap();
        e.exec_line("pm \"~((~mtf(~0.20,$a$)/~mtf(~0.20,$starless_a$))*~$starless_a$)\"").unwrap();
        let files = e.image.clone().unwrap();
        e.exec_line("load a").unwrap();
        e.exec_line("pixel_math \"~((~mtf(~0.2, I1) / ~mtf(~0.2, I2)) * ~I2)\" -ref=a.fit -ref=starless_a.fit").unwrap();
        let refs = e.image.clone().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(files.data().iter().zip(refs.data()).all(|(a, b)| a.clamp(0.0, 1.0).to_bits() == b.to_bits()));
        assert!(refs.data() != &whole[..]);
    }

    #[test]
    fn an_eight_bit_frame_keeps_its_level() {
        let mut e = Engine::new();
        let mut img = Image::filled(4, 3, 1, 102.0 / 255.0).expect("the frame");
        img.meta.source_format = Some(SampleFormat::U8);
        e.image = Some(img);
        e.exec_line("pm \"$T*0.5\"").expect("pm");
        assert!(e.image.as_ref().unwrap().data().iter().all(|v| (v - 0.2).abs() < 1e-4), "{:?}", e.image.as_ref().unwrap().data()[0]);
    }

    #[test]
    fn t_replacement_and_variables() {
        assert_eq!(replace_t("$T*2+$Tx+$T_1"), "gfit*2+$Tx+$T_1");
        assert_eq!(variable_names("$a.fit$*2+$b$-$a.fit$"), vec!["a.fit", "b"]);
        assert_eq!(first_call("2*sqrt(var_1)+mean(gfit)"), Some((2, 6, 12)));
        assert_eq!(first_call("max(a,b)"), None);
    }
}
