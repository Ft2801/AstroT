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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use std::path::{Path, PathBuf};

use astrot_core::{Card, CardValue, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const FITS_EXTENSIONS: &[&str] = &["fit", "fits", "fts", "fz"];

/// The extension of a file, both parts of it for a compressed FITS (`fit.fz`).
fn extension_of(file: &Path) -> &str {
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let Some((stem, ext)) = name.rsplit_once('.') else { return "" };
    match stem.rsplit_once('.') {
        Some((base, inner)) if ext.eq_ignore_ascii_case("fz") && ["fit", "fits", "fts"].iter().any(|e| inner.eq_ignore_ascii_case(e)) => {
            &name[base.len() + 1..]
        }
        _ => ext,
    }
}

// ------------------------------------------------------------------ file discovery

/// A `*`/`?` glob, case-insensitive, matched against the whole file name.
fn glob_match(pattern: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match p.first() {
            None => n.is_empty(),
            Some('*') => (0..=n.len()).any(|i| go(&p[1..], &n[i..])),
            Some('?') => !n.is_empty() && go(&p[1..], &n[1..]),
            Some(c) => n.first().is_some_and(|d| d.eq_ignore_ascii_case(c)) && go(&p[1..], &n[1..]),
        }
    }
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    go(&p, &n)
}

fn is_fits_name(name: &str) -> bool {
    Path::new(name).extension().and_then(|e| e.to_str()).is_some_and(|e| FITS_EXTENSIONS.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

fn collect_files(dir: &Path, mask: &str, out: &mut Vec<PathBuf>, depth: usize) -> Result<()> {
    if depth > 32 {
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)?.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if astrot_core::disk::hidden(name) {
            continue;
        }
        if path.is_dir() {
            collect_files(&path, mask, out, depth + 1)?;
        } else if is_fits_name(name) && glob_match(mask, name) {
            out.push(path);
        }
    }
    Ok(())
}

fn fits_files(e: &Engine, folder: Option<&str>, mask: &str) -> Result<Vec<PathBuf>> {
    let dir = match folder {
        Some(f) if !f.trim().is_empty() => e.resolve(&super::io::expand_home(f.trim())),
        _ => e.cwd.clone(),
    };
    if !dir.is_dir() {
        return Err(Error::param("folder", format!("{} is not a folder", dir.display())));
    }
    let mut files = Vec::new();
    collect_files(&dir, mask, &mut files, 0)?;
    Ok(files)
}

// ------------------------------------------------------------------ template rendering

/// `CardValue` rendered the way the template sees it.
fn value_text(value: &CardValue) -> String {
    match value {
        CardValue::None => String::new(),
        CardValue::Logical(b) => if *b { "T" } else { "F" }.to_string(),
        CardValue::Int(i) => i.to_string(),
        CardValue::Real(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{f:.1}")
            } else {
                format!("{f}")
            }
        }
        CardValue::Str(s) => s.trim().to_string(),
    }
}

/// Split a token body on the pipes that are not inside brackets or escaped.
fn split_top_level_pipes(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut escaped = false;
    for ch in text.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' {
            current.push(ch);
            escaped = true;
            continue;
        }
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = (depth - 1).max(0),
            _ => {}
        }
        if ch == '|' && depth == 0 {
            parts.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    parts.push(current);
    parts
}

fn apply_filters(text: &str, filters: &[String]) -> String {
    let mut out = text.to_string();
    for filter in filters {
        let f = filter.trim();
        if let Some(pattern) = f.strip_prefix("re:") {
            match regex::Regex::new(pattern) {
                Ok(re) => {
                    out = match re.captures(&out) {
                        None => String::new(),
                        Some(caps) => match (1..caps.len()).find_map(|i| caps.get(i)) {
                            Some(group) => group.as_str().to_string(),
                            None => caps.get(0).map(|m| m.as_str().to_string()).unwrap_or_default(),
                        },
                    };
                }
                Err(e) => {
                    // The dialog swallows a bad pattern in its preview; a command reports it.
                    out = format!("re:error({e})");
                }
            }
        } else if f == "lower" {
            out = out.to_lowercase();
        } else if f == "upper" {
            out = out.to_uppercase();
        } else if f == "strip" {
            out = out.trim().to_string();
        } else if let Some(range) = f.strip_prefix("slice:") {
            let (a, b) = range.split_once(':').unwrap_or((range, ""));
            let chars: Vec<char> = out.chars().collect();
            let parse =
                |s: &str, default: usize| -> usize { if s.trim().is_empty() { default } else { s.trim().parse().unwrap_or(default) } };
            let start = parse(a, 0).min(chars.len());
            let end = parse(b, chars.len()).min(chars.len());
            out = if end > start { chars[start..end].iter().collect() } else { String::new() };
        }
    }
    out
}

/// Day of year of a `YYYY-MM-DD` date (1 for January 1st).
fn day_of_year(year: i64, month: u32, day: u32) -> u32 {
    const DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let mut n = day;
    for (i, d) in DAYS.iter().enumerate().take(month.saturating_sub(1) as usize) {
        n += if i == 1 && leap { d + 1 } else { *d };
    }
    n
}

/// A small `strftime` for the tokens the templates use: `%Y %m %d %H %M %S %j` and `%%`.
fn strftime(date: &str, fmt: &str) -> Option<String> {
    let text = date.trim().trim_end_matches('Z');
    let text = text.split(['+']).next().unwrap_or(text);
    let (date_part, time_part) = text.split_once(['T', ' ']).unwrap_or((text, ""));
    let mut d = date_part.split('-');
    let year: i64 = d.next()?.parse().ok()?;
    let month: u32 = d.next()?.parse().ok()?;
    let day: u32 = d.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut t = time_part.split(':');
    let hour: u32 = t.next().unwrap_or("0").parse().unwrap_or(0);
    let minute: u32 = t.next().unwrap_or("0").parse().unwrap_or(0);
    let second: f64 = t.next().unwrap_or("0").parse().unwrap_or(0.0);
    let mut out = String::new();
    let mut chars = fmt.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('Y') => out.push_str(&format!("{year:04}")),
            Some('m') => out.push_str(&format!("{month:02}")),
            Some('d') => out.push_str(&format!("{day:02}")),
            Some('H') => out.push_str(&format!("{hour:02}")),
            Some('M') => out.push_str(&format!("{minute:02}")),
            Some('S') => out.push_str(&format!("{:02}", second.trunc() as u32)),
            Some('j') => out.push_str(&format!("{:03}", day_of_year(year, month, day))),
            Some('%') => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    Some(out)
}

/// `format(value, spec)` for the numeric specs of the templates (`:.0f`, `:8.2f`, `:d`).
fn format_number(value: f64, spec: &str) -> Option<String> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Some(value_text(&CardValue::Real(value)));
    }
    if let Some(precision) = spec.strip_prefix('.') {
        if let Some(n) = precision.strip_suffix('f') {
            return Some(format!("{:.*}", n.parse::<usize>().ok()?, value));
        }
        if let Some(n) = precision.strip_suffix('e') {
            return Some(format!("{:.*e}", n.parse::<usize>().ok()?, value));
        }
    }
    if spec == "d" {
        return Some(format!("{}", value as i64));
    }
    if let Some(width_precision) = spec.strip_suffix('f') {
        let (width, precision) = width_precision.split_once('.')?;
        let width: usize = width.trim().parse().ok()?;
        let precision: usize = precision.parse().ok()?;
        return Some(format!("{value:>width$.precision$}"));
    }
    if let Some(width) = spec.strip_suffix('d') {
        let width: usize = width.trim().parse().ok()?;
        return Some(format!("{:>width$}", value as i64));
    }
    None
}

/// Render one template against the cards of a file.
fn render_pattern(pattern: &str, cards: &[Card], index: usize, start: u32, file: &Path) -> Result<String> {
    let token = regex::Regex::new(r"\{((?:[^{}]|\{[^{}]*\})+)\}").map_err(|e| Error::param("pattern", e.to_string()))?;
    let source = pattern.to_string();
    let mut failure: Option<Error> = None;
    let rendered = token
        .replace_all(&source, |caps: &regex::Captures| {
            let body = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let apply_filters = |text: &str, filters: &[String]| in_a_name(&apply_filters(text, filters));
            let parts = split_top_level_pipes(body);
            let key_fmt = parts.first().cloned().unwrap_or_default();
            let filters = if parts.len() > 1 { parts[1..].to_vec() } else { Vec::new() };
            if let Some(width) = key_fmt.strip_prefix('#') {
                let number = index + start as usize;
                let text = if width.is_empty() {
                    number.to_string()
                } else {
                    match width.parse::<usize>() {
                        Ok(w) => format!("{number:0w$}"),
                        Err(_) => number.to_string(),
                    }
                };
                return text;
            }
            if key_fmt.eq_ignore_ascii_case("ext") {
                return apply_filters(extension_of(file), &filters);
            }
            let (key, fmt) = key_fmt.split_once(':').unwrap_or((key_fmt.as_str(), ""));
            let upper = key.trim().to_ascii_uppercase();
            let card = cards.iter().find(|c| c.key.eq_ignore_ascii_case(&upper));
            let value = card.map(|c| value_text(&c.value)).unwrap_or_default();
            let is_date = matches!(upper.as_str(), "DATE-OBS" | "DATE");
            let is_time = matches!(upper.as_str(), "TIME-OBS" | "UTSTART" | "UTC-START");
            if !fmt.is_empty() && is_date {
                let out = strftime(&value, fmt).unwrap_or_else(|| value.clone());
                return apply_filters(&out, &filters);
            }
            if !fmt.is_empty() && is_time {
                let out = strftime(&format!("1970-01-01T{value}"), fmt).unwrap_or_else(|| value.clone());
                return apply_filters(&out, &filters);
            }
            if !fmt.is_empty() {
                let number = match &card.map(|c| &c.value) {
                    Some(CardValue::Int(i)) => Some(*i as f64),
                    Some(CardValue::Real(f)) => Some(*f),
                    Some(CardValue::Str(s)) => s.trim().parse::<f64>().ok(),
                    _ => None,
                };
                if let Some(n) = number
                    && let Some(text) = format_number(n, fmt)
                {
                    return apply_filters(&text, &filters);
                }
            }
            apply_filters(&value, &filters)
        })
        .into_owned();
    match failure.take() {
        Some(e) => Err(e),
        None => Ok(rendered),
    }
}

/// A value as a part of a file name: the characters a name cannot hold, such as the `:` of a date
/// and the `/` of `NGC 7000/IC 5070`, become dashes.
fn in_a_name(text: &str) -> String {
    text.replace(['<', '>', ':', '"', '/', '\\', '|', '?', '*'], "-")
}

/// `batch_renamer.py` `_slugify`: spaces become underscores, everything that is not a letter,
/// a digit, a dot, an underscore or a dash is dropped.
fn slugify(text: &str) -> String {
    text.replace(' ', "_").chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')).collect()
}

// ------------------------------------------------------------------ batch_rename

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RenameParams {
    pattern: String,
    #[serde(default)]
    folder: Option<String>,
    #[serde(default = "default_mask")]
    mask: String,
    #[serde(default)]
    dest: Option<String>,
    #[serde(default = "default_start")]
    start: u32,
    #[serde(default)]
    lower: bool,
    #[serde(default)]
    slug: bool,
    #[serde(default = "default_true")]
    keep_ext: bool,
    #[serde(default)]
    apply: bool,
}

fn default_mask() -> String {
    "*".to_string()
}

fn default_start() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

fn parse_batch_rename(args: &[String]) -> Result<Value> {
    let usage = "batch_rename -pattern=<template> [-folder=] [-mask=] [-dest=] [-start=] [-lower] [-slug] [-noext] [-apply]";
    let mut p = RenameParams {
        pattern: String::new(),
        folder: None,
        mask: default_mask(),
        dest: None,
        start: default_start(),
        lower: false,
        slug: false,
        keep_ext: true,
        apply: false,
    };
    for a in args {
        match a.as_str() {
            "-lower" => {
                p.lower = true;
                continue;
            }
            "-slug" => {
                p.slug = true;
                continue;
            }
            "-noext" => {
                p.keep_ext = false;
                continue;
            }
            "-apply" => {
                p.apply = true;
                continue;
            }
            _ => {}
        }
        let Some((k, v)) = a.strip_prefix('-').and_then(|o| o.split_once('=')) else {
            return Err(crate::words::usage_err(usage));
        };
        match k {
            "pattern" => p.pattern = v.to_string(),
            "folder" => p.folder = Some(v.to_string()),
            "mask" => p.mask = v.to_string(),
            "dest" => p.dest = Some(v.to_string()),
            "start" => p.start = words::uint(v, "start")? as u32,
            _ => return Err(crate::words::usage_err(usage)),
        }
    }
    if p.pattern.trim().is_empty() {
        return Err(Error::param("pattern", usage));
    }
    if p.mask.trim().is_empty() {
        return Err(Error::param("mask", "the mask cannot be empty"));
    }
    ser(&p)
}

/// A rename, or a copy and a removal when the two folders are on different disks.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to).or_else(|_| std::fs::copy(from, to).and_then(|_| std::fs::remove_file(from)))
}

fn exec_batch_rename(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: RenameParams = de(v)?;
    let files = fits_files(e, p.folder.as_deref(), &p.mask)?;
    if files.is_empty() {
        return Err(Error::param("folder", "no FITS file matches the mask"));
    }
    let dest = p.dest.as_deref().map(str::trim).filter(|d| !d.is_empty()).map(|d| e.resolve(&super::io::expand_home(d)));
    if let Some(d) = &dest
        && !d.is_dir()
    {
        return Err(Error::param("dest", format!("{} is not a folder", d.display())));
    }
    let mut planned: Vec<(PathBuf, PathBuf)> = Vec::new();
    let headers = astrot_seq::parallel::map_ordered(&files, 16, |file| astrot_fits::read_header_cards(file));
    for ((i, file), cards) in files.iter().enumerate().zip(headers) {
        let cards = cards.map_err(|err| Error::param("folder", format!("{}: {err}", file.display())))?;
        let mut base = render_pattern(&p.pattern, &cards, i, p.start, file)?;
        if p.keep_ext && !p.pattern.contains("{ext}") && !extension_of(file).is_empty() {
            base.push('.');
            base.push_str(extension_of(file));
        }
        if p.lower {
            base = base.to_lowercase();
        }
        if p.slug {
            base = slugify(&base);
        }
        if base.is_empty() {
            return Err(Error::param("pattern", format!("the template renders an empty name for {}", file.display())));
        }
        let folder = dest.clone().unwrap_or_else(|| file.parent().unwrap_or(Path::new(".")).to_path_buf());
        planned.push((file.clone(), folder.join(base)));
    }
    let mut rows = Vec::with_capacity(planned.len());
    let mut collisions = 0usize;
    let mut overwrites = 0usize;
    let mut takers: std::collections::HashMap<PathBuf, usize> = std::collections::HashMap::new();
    for (_, new) in &planned {
        *takers.entry(astrot_core::paths::name_key(new)).or_default() += 1;
    }
    // A name that another file of the batch has now is free once that file has moved.
    let sources: std::collections::HashSet<PathBuf> = planned.iter().map(|(old, _)| astrot_core::paths::name_key(old)).collect();
    for (old, new) in &planned {
        let status = if takers.get(&astrot_core::paths::name_key(new)).is_some_and(|n| *n > 1) {
            collisions += 1;
            "name collision"
        } else if new.exists() && !sources.contains(&astrot_core::paths::name_key(new)) {
            overwrites += 1;
            "will overwrite"
        } else {
            "ok"
        };
        rows.push(json!({ "from": old.display().to_string(), "to": new.display().to_string(), "status": status }));
    }
    if !p.apply {
        let mut out = Outcome::msg(format!(
            "Batch rename preview: {} file(s), {} collision(s), {} overwrite(s)",
            planned.len(),
            collisions,
            overwrites
        ));
        out.data = Some(json!({ "applied": false, "rows": rows }));
        return Ok(out);
    }
    if collisions > 0 {
        return Err(Error::param("pattern", "Two or more files would map to the same name. Adjust your pattern."));
    }
    let mut renamed = 0usize;
    let mut failures = 0usize;
    let mut failed = |old: &Path, err: &dyn std::fmt::Display| {
        failures += 1;
        let from = old.display().to_string();
        if let Some(row) = rows.iter_mut().find(|row| row["from"] == from) {
            row["status"] = json!(format!("ERROR: {err}"));
        }
    };
    // The files that take the name of another one of the batch wait under a name of their own
    // until all of them have left theirs: none is written over.
    let mut moves: Vec<(&Path, PathBuf, &Path)> = Vec::new();
    for (i, (old, new)) in planned.iter().enumerate() {
        if old == new {
            continue;
        }
        if !sources.contains(&astrot_core::paths::name_key(new)) || astrot_core::paths::name_key(new) == astrot_core::paths::name_key(old) {
            moves.push((old, old.clone(), new));
            continue;
        }
        let waiting = old.with_file_name(format!(".astrot_rename_{}_{i}", std::process::id()));
        match std::fs::rename(old, &waiting) {
            Ok(()) => moves.push((old, waiting, new)),
            Err(err) => failed(old, &err),
        }
    }
    // the plain moves first: they free the names that the waiting files take
    moves.sort_by_key(|(old, now, _)| *old != now.as_path());
    for (old, now, new) in moves {
        let moved = if sources.contains(&astrot_core::paths::name_key(new))
            && astrot_core::paths::name_key(new) != astrot_core::paths::name_key(old)
            && new.exists()
        {
            Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists))
        } else {
            new.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| move_file(&now, new))
        };
        match moved {
            Ok(()) => renamed += 1,
            Err(err) => {
                if now != old && !old.exists() {
                    let _ = std::fs::rename(&now, old);
                }
                failed(old, &err);
            }
        }
    }
    let mut out = Outcome::msg(format!("Renamed {renamed} file(s), {failures} error(s)"));
    out.data = Some(json!({ "applied": true, "renamed": renamed, "failed": failures, "rows": rows }));
    Ok(out)
}

// ------------------------------------------------------------------ header_batch

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HeaderBatchParams {
    key: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    comment: String,
    #[serde(default)]
    delete: bool,
    #[serde(default)]
    all_hdus: bool,
    #[serde(default = "default_true")]
    add_if_missing: bool,
    #[serde(default)]
    folder: Option<String>,
    #[serde(default = "default_mask")]
    mask: String,
}

fn parse_header_batch(args: &[String]) -> Result<Value> {
    let usage = "header_batch -key=<keyword> [-value=<text>] [-comment=<text>] [-delete] [-allhdus] [-noadd] [-folder=] [-mask=]";
    let mut p = HeaderBatchParams {
        key: String::new(),
        value: String::new(),
        comment: String::new(),
        delete: false,
        all_hdus: false,
        add_if_missing: true,
        folder: None,
        mask: default_mask(),
    };
    for a in args {
        match a.as_str() {
            "-delete" => {
                p.delete = true;
                continue;
            }
            "-allhdus" => {
                p.all_hdus = true;
                continue;
            }
            "-noadd" => {
                p.add_if_missing = false;
                continue;
            }
            _ => {}
        }
        let Some((k, v)) = a.strip_prefix('-').and_then(|o| o.split_once('=')) else {
            return Err(crate::words::usage_err(usage));
        };
        match k {
            "key" => p.key = v.to_string(),
            "value" => p.value = v.to_string(),
            "comment" => p.comment = v.to_string(),
            "folder" => p.folder = Some(v.to_string()),
            "mask" => p.mask = v.to_string(),
            _ => return Err(crate::words::usage_err(usage)),
        }
    }
    if p.key.trim().is_empty() {
        return Err(Error::param("key", usage));
    }
    if p.delete && (!p.value.is_empty() || !p.comment.is_empty()) {
        return Err(Error::param("arguments", "the delete mode takes no value or comment"));
    }
    ser(&p)
}

/// The value text typed the way `BatchFITSHeaderDialog._parse_val` types it.
fn typed_batch_value(text: &str) -> CardValue {
    let t = text.trim();
    if t.is_empty() {
        return CardValue::Str(String::new());
    }
    let lower = t.to_ascii_lowercase();
    if lower == "true" || lower == "t" {
        return CardValue::Logical(true);
    }
    if lower == "false" || lower == "f" {
        return CardValue::Logical(false);
    }
    if lower == "nan" {
        return CardValue::Real(f64::NAN);
    }
    let int_text = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X"));
    if let Some(hex) = int_text
        && let Ok(i) = i64::from_str_radix(hex, 16)
    {
        return CardValue::Int(i);
    }
    if let Ok(i) = t.parse::<i64>() {
        return CardValue::Int(i);
    }
    if let Ok(f) = t.parse::<f64>() {
        return CardValue::Real(f);
    }
    if t.len() >= 2 && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\''))) {
        return CardValue::Str(t[1..t.len() - 1].to_string());
    }
    CardValue::Str(t.to_string())
}

fn exec_header_batch(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: HeaderBatchParams = de(v)?;
    let key = p.key.trim().to_ascii_uppercase();
    // the cards of a long keyword are kept without the word that announces them
    let key = match key.strip_prefix("HIERARCH ") {
        Some(long) => long.trim().to_string(),
        None => super::header_edit::check_key(&key)?,
    };
    let files = fits_files(e, p.folder.as_deref(), &p.mask)?;
    if files.is_empty() {
        return Err(Error::param("folder", "no FITS file matches the mask"));
    }
    let mut updated = 0usize;
    let mut failed = 0usize;
    let mut rows = Vec::with_capacity(files.len());
    let edited = astrot_seq::parallel::map_ordered(&files, astrot_seq::parallel::max_threads(), |file| apply_header_edit(file, &p, &key));
    for (file, (outcome, note)) in files.iter().zip(edited) {
        match outcome {
            Ok(changed) => {
                if changed > 0 {
                    updated += 1;
                }
                rows.push(json!({ "file": file.display().to_string(), "status": if changed > 0 { "updated" } else { "unchanged" } }));
            }
            Err(err) => {
                failed += 1;
                rows.push(json!({ "file": file.display().to_string(), "status": format!("ERROR: {err}"), "note": note }));
            }
        }
    }
    let mut out = Outcome::msg(format!("Updated {updated} file(s); {failed} error(s)."));
    out.data = Some(json!({ "updated": updated, "failed": failed, "files": rows }));
    Ok(out)
}

fn apply_header_edit(file: &Path, p: &HeaderBatchParams, key: &str) -> (Result<usize>, String) {
    let value = typed_batch_value(&p.value);
    let comment = p.comment.clone();
    let delete = p.delete;
    let all = p.all_hdus;
    let add_if_missing = p.add_if_missing;
    let result = astrot_fits::rewrite_header_file(file, |index, cards| {
        if index > 0 && !all {
            return Ok(false);
        }
        if delete {
            let before = cards.len();
            if key == "HISTORY" || key == "COMMENT" {
                cards.retain(|c| {
                    if c.key != key {
                        return true;
                    }
                    if !p.value.is_empty() && value_text(&c.value) != value_text(&value) {
                        return true;
                    }
                    if p.value.is_empty() && comment.is_empty() {
                        return false;
                    }
                    !(comment.is_empty() || c.comment == comment)
                });
            } else {
                if let Some(i) = cards.iter().position(|c| c.key == key) {
                    cards.remove(i);
                }
            }
            return Ok(cards.len() != before);
        }
        let exists = cards.iter().any(|c| c.key == key);
        if !exists && !add_if_missing {
            return Ok(false);
        }
        if let Some(c) = cards.iter_mut().find(|c| c.key == key) {
            c.value = value.clone();
            if !comment.is_empty() {
                c.comment = comment.clone();
            }
        } else {
            cards.push(Card::new(key.to_string(), value.clone(), comment.clone()));
        }
        Ok(true)
    });
    match result {
        Ok(changed) => (Ok(changed), String::new()),
        Err(err) => (Err(err), file.display().to_string()),
    }
}

// ------------------------------------------------------------------ copy_astrometry

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CopyAstrometryParams {
    from: String,
    /// An open view chosen in the window instead of a disk file; `resolve_views` writes its
    /// temporary FITS path here. Null (no view selected) deserializes to None.
    #[serde(default)]
    from_view: Option<String>,
    #[serde(default)]
    nosip: bool,
}

fn parse_copy_astrometry(args: &[String]) -> Result<Value> {
    let usage = "copy_astrometry -from=<file> [-nosip]";
    let mut from: Option<String> = None;
    let mut from_view: Option<String> = None;
    let mut nosip = false;
    for a in args {
        if a == "-nosip" {
            nosip = true;
            continue;
        }
        let Some((k, v)) = a.strip_prefix('-').and_then(|o| o.split_once('=')) else {
            return Err(crate::words::usage_err(usage));
        };
        match k {
            "from" => from = Some(v.to_string()),
            "from_view" => from_view = Some(v.to_string()),
            _ => return Err(crate::words::usage_err(usage)),
        }
    }
    let from = from.ok_or_else(|| Error::param("from", usage))?;
    ser(&CopyAstrometryParams { from, from_view, nosip })
}

/// True for a card that belongs to the astrometric solution (`copyastro.py` keeps every WCS
/// card, which the caller selects by keyword).
fn is_wcs_key(key: &str, nosip: bool) -> bool {
    let k = key.to_ascii_uppercase();
    let sip = ["A_", "B_", "AP_", "BP_", "SIP"].iter().any(|p| k.starts_with(p));
    if sip {
        return !nosip;
    }
    [
        "CRVAL", "CRPIX", "CTYPE", "CUNIT", "CDELT", "CD1_", "CD2_", "PC1_", "PC2_", "CROTA", "PV1_", "PV2_", "WCSAXES", "RADESYS",
        "RADECSYS", "EQUINOX", "EPOCH", "LONPOLE", "LATPOLE", "WCSNAME",
    ]
    .iter()
    .any(|p| k.starts_with(p))
}

fn exec_copy_astrometry(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: CopyAstrometryParams = de(v)?;
    // An open view chosen in the window wins over the disk file: `resolve_views` has written its
    // temporary FITS (with the meta that carries the solution) into `from_view`.
    let from = p.from_view.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or_else(|| p.from.trim());
    if from.is_empty() {
        return Err(Error::param("from", "no source image given"));
    }
    let file = super::io::find_input(e, &super::io::expand_home(from))?;
    let mut source = match astrot_io::detect(&file) {
        Some(f) if f != astrot_io::FileFormat::Fits => astrot_io::load(&file)?.meta.cards,
        _ => astrot_fits::read_header_cards(&file)?,
    };
    if p.nosip {
        source.retain(|c| is_wcs_key(&c.key, true));
        for card in &mut source {
            // `copyastro.py` reads the two CTYPE values and drops the `-SIP` suffix they carry.
            let is_sip = card.value.as_str().is_some_and(|v| v.trim().ends_with("-SIP"));
            if is_sip {
                if card.key.starts_with("CTYPE1") {
                    card.value = CardValue::Str("RA---TAN".to_string());
                } else if card.key.starts_with("CTYPE2") {
                    card.value = CardValue::Str("DEC--TAN".to_string());
                }
            }
        }
    } else {
        source.retain(|c| is_wcs_key(&c.key, false));
    }
    let has_pointing = source.iter().any(|c| c.key == "CRVAL1") && source.iter().any(|c| c.key == "CRVAL2");
    if !has_pointing {
        return Err(Error::param("from", format!("{from} carries no astrometric solution (no CRVAL1/CRVAL2)")));
    }
    let cards_out = source.clone();
    let n = cards_out.len();
    let img = e.image_mut()?;
    for card in cards_out {
        if let Some(existing) = img.meta.cards.iter_mut().find(|c| c.key == card.key) {
            existing.value = card.value;
            existing.comment = card.comment;
        } else {
            img.meta.cards.push(card);
        }
    }
    let mut out = Outcome::msg(format!("Copied the astrometric solution of {from}: {n} card(s)"));
    out.data = Some(json!({ "from": from, "cards": n, "sip": !p.nosip }));
    Ok(out)
}

// ------------------------------------------------------------------ registration

const fn t(
    name: &'static str,
    usage: &'static str,
    summary: &'static str,
    parse: fn(&[String]) -> Result<Value>,
    exec: fn(&mut Engine, &Value) -> Result<Outcome>,
) -> CommandSpec {
    CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Origin::Application, Origin::Toolkit],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    }
}

pub(super) fn specs() -> Vec<CommandSpec> {
    let mut v = vec![
        t(
            "batch_rename",
            "batch_rename -pattern=<template> [-folder=] [-mask=] [-dest=] [-start=] [-lower] [-slug] [-noext] [-apply]",
            "Rename FITS files from their header keywords (`{KEY}`, `{KEY:fmt}`, `{#03}`, `{ext}`, filters after a pipe)",
            parse_batch_rename,
            exec_batch_rename,
        ),
        t(
            "header_batch",
            "header_batch -key=<keyword> [-value=<text>] [-comment=<text>] [-delete] [-allhdus] [-noadd] [-folder=] [-mask=]",
            "Add, replace or delete one header card in every FITS file of a folder",
            parse_header_batch,
            exec_header_batch,
        ),
        t(
            "copy_astrometry",
            "copy_astrometry -from=<file> [-nosip]",
            "Copy the astrometric solution (WCS cards) of another image onto the loaded image",
            parse_copy_astrometry,
            exec_copy_astrometry,
        ),
    ];
    // `copy_astrometry` needs the loaded image; the two batch tools are the reference Toolkit commands on files.
    for c in &mut v {
        if c.name == "copy_astrometry" {
            c.needs_image = true;
        } else {
            c.origins = &[Origin::Toolkit];
        }
    }
    v
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use astrot_core::Image;

    #[test]
    fn a_relative_path_starts_from_the_working_folder() {
        let dir = std::env::temp_dir().join(format!("astrot_relative_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("in")).unwrap();
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let mut img = Image::new(8, 6, 1).unwrap();
        for (k, v) in [("CTYPE1", "RA---TAN"), ("CTYPE2", "DEC--TAN")] {
            img.meta.set(k, CardValue::Str(v.into()), "");
        }
        let numbers = [("CRVAL1", 83.8), ("CRVAL2", 22.0), ("CRPIX1", 4.5), ("CRPIX2", 3.5)];
        for (k, v) in numbers.into_iter().chain([("CD1_1", -7e-4), ("CD1_2", 0.0), ("CD2_1", 0.0), ("CD2_2", 7e-4)]) {
            img.meta.set(k, CardValue::Real(v), "");
        }
        img.meta.set("OBJECT", CardValue::Str("M1".into()), "");
        for name in ["in/a.fit", "in/b.xisf"] {
            astrot_io::save(dir.join(name), &img, &astrot_io::SaveOptions::default()).unwrap();
        }
        let mut e = Engine::new();
        e.cwd = dir.clone();
        for line in ["copy_astrometry -from=in/a.fit", "copy_astrometry -from=in/b.xisf", "header_import -from=in/a.fit"] {
            e.image = Some(Image::new(8, 6, 1).unwrap());
            e.exec_line(line).unwrap_or_else(|err| panic!("{line}: {err}"));
            assert_eq!(e.image.as_ref().unwrap().meta.get_f64("CRVAL1"), Some(83.8), "{line}");
        }
        e.exec_line("header_batch -key=OBSERVER -value=Me -folder=in").unwrap();
        assert_eq!(astrot_fits::read_metadata(dir.join("in/a.fit")).unwrap().0.get_str("OBSERVER").map(str::trim), Some("Me"));
        e.exec_line("batch_rename -pattern={OBJECT} -folder=in -dest=out -apply").unwrap();
        assert!(dir.join("out/M1.fit").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_compressed_file_keeps_both_parts_of_its_extension() {
        for (name, ext) in [("a.fit.fz", "fit.fz"), ("m.31.FITS.FZ", "FITS.FZ"), ("a.fit", "fit"), ("a.b.fz", "fz"), ("a", "")] {
            assert_eq!(extension_of(Path::new(name)), ext, "{name}");
        }
    }

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_fileops_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    fn write_fits(path: &Path, header: &[(&str, CardValue)], value: f32) {
        let mut img = Image::new(4, 3, 1).expect("image");
        for s in img.data_mut() {
            *s = value;
        }
        for (key, v) in header {
            img.meta.cards.push(Card::new(*key, v.clone(), ""));
        }
        astrot_fits::write_image(path, &img, astrot_core::SampleFormat::F32).expect("the frame");
    }

    #[test]
    fn tokens_render_keywords_counters_and_extensions() {
        let cards = vec![
            Card::new("FILTER", CardValue::Str("Ha".into()), ""),
            Card::new("EXPOSURE", CardValue::Real(180.0), ""),
            Card::new("DATE-OBS", CardValue::Str("2026-03-04T21:15:30.25".into()), ""),
            Card::new("OBJECT", CardValue::Str("NGC 7000".into()), ""),
        ];
        let path = Path::new("light_001.fit");
        let out = render_pattern("LIGHT_{FILTER}_{EXPOSURE:.0f}s_{#03}.{ext}", &cards, 4, 1, path).expect("render");
        assert_eq!(out, "LIGHT_Ha_180s_005.fit");
        let out = render_pattern("{OBJECT|upper|slice:0:3}-{DATE-OBS:%Y%m%d}-{DATE-OBS:%j}", &cards, 0, 1, path).expect("render");
        assert_eq!(out, "NGC-20260304-063");
        // A missing keyword renders nothing, and a filter on it stays empty.
        assert_eq!(render_pattern("x{GAIN|lower}y", &cards, 0, 1, path).expect("render"), "xy");
    }

    #[test]
    fn regex_and_text_filters_follow_the_pipe_rules() {
        let cards = vec![Card::new("OBJECT", CardValue::Str("Sh2-101 Tulip".into()), "")];
        let path = Path::new("a.fit");
        assert_eq!(render_pattern("{OBJECT|re:(Sh2-\\d+)}", &cards, 0, 1, path).expect("render"), "Sh2-101");
        // `re.search` finds the first digits of the name, here the "2" of "Sh2".
        assert_eq!(render_pattern("{OBJECT|re:\\d+}", &cards, 0, 1, path).expect("render"), "2");
        assert_eq!(render_pattern("{OBJECT|re:(?P<a>x)?}", &cards, 0, 1, path).expect("render"), "");
        assert_eq!(render_pattern("{OBJECT|lower|slice:1:}", &cards, 0, 1, path).expect("render"), "h2-101 tulip");
    }

    #[test]
    fn the_preview_reports_collisions_and_the_apply_refuses_them() {
        let dir = temp_dir("rename");
        for i in 0..3 {
            write_fits(&dir.join(format!("a{i}.fit")), &[("FILTER", CardValue::Str("Ha".into()))], 0.1 + i as f32);
        }
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let v = parse_batch_rename(&args(&["-pattern=light.fit", "-mask=*.fit"])).expect("parse");
        let out = e.exec_json("batch_rename", &v).expect("preview");
        let rows = out.data.as_ref().and_then(|d| d["rows"].as_array()).expect("rows");
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r["status"] == "name collision"));
        let err = e.exec_json("batch_rename", &parse_batch_rename(&args(&["-pattern=light.fit", "-mask=*.fit", "-apply"])).expect("parse"));
        assert!(err.is_err(), "collisions must be refused");
        assert!(dir.join("a0.fit").is_file(), "nothing moved on a refusal");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_apply_renames_and_keeps_the_pixels() {
        let dir = temp_dir("apply");
        // The engine saves the exposure under its primary name, EXPTIME (EXPOSURE is an alias).
        write_fits(&dir.join("a0.fit"), &[("FILTER", CardValue::Str("Ha".into())), ("EXPOSURE", CardValue::Real(60.0))], 0.25);
        write_fits(&dir.join("a1.fit"), &[("FILTER", CardValue::Str("OIII".into())), ("EXPOSURE", CardValue::Real(120.0))], 0.5);
        let before = std::fs::read(dir.join("a1.fit")).expect("bytes");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let v = parse_batch_rename(&args(&["-pattern={FILTER}_{EXPTIME:.0f}s", "-start=1", "-lower", "-apply"])).expect("parse");
        let out = e.exec_json("batch_rename", &v).expect("rename");
        assert_eq!(out.data.as_ref().and_then(|d| d["renamed"].as_u64()), Some(2));
        assert!(dir.join("ha_60s.fit").is_file());
        assert!(dir.join("oiii_120s.fit").is_file());
        assert_eq!(std::fs::read(dir.join("oiii_120s.fit")).expect("bytes"), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_names_of_the_batch_can_take_the_place_of_each_other() {
        let dir = temp_dir("chain");
        for i in 1..=3 {
            write_fits(&dir.join(format!("img_{i}.fit")), &[("SWAP", CardValue::Int(4 - i))], i as f32 / 10.0);
        }
        let bytes = |n: i64| std::fs::read(dir.join(format!("img_{n}.fit"))).expect("bytes");
        let before = [bytes(1), bytes(2), bytes(3)];
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let mut rename = |words: &[&str]| {
            let out = e.exec_json("batch_rename", &parse_batch_rename(&args(words)).expect("parse")).expect("rename");
            let data = out.data.expect("data");
            assert!(data["rows"].as_array().expect("rows").iter().all(|r| r["status"] == "ok"), "{data}");
            data["renamed"].as_u64()
        };
        // every file takes the name of the next one
        assert_eq!(rename(&["-pattern=img_{#}", "-start=2", "-apply"]), Some(3));
        assert_eq!([bytes(2), bytes(3), bytes(4)], before);
        assert_eq!(rename(&["-pattern=img_{#}", "-start=1", "-apply"]), Some(3));
        // the first and the last swap their names
        assert_eq!(rename(&["-pattern=img_{SWAP}", "-apply"]), Some(2));
        assert_eq!([bytes(3), bytes(2), bytes(1)], before);
        assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 3, "nothing is left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn header_batch_adds_updates_and_deletes_on_disk() {
        let dir = temp_dir("header");
        for i in 0..2 {
            write_fits(&dir.join(format!("f{i}.fit")), &[("OBJECT", CardValue::Str("M 31".into()))], 0.1);
        }
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let add = parse_header_batch(&args(&["-key=GAIN", "-value=139", "-comment=e-/ADU"])).expect("parse");
        let out = e.exec_json("header_batch", &add).expect("add");
        assert_eq!(out.data.as_ref().and_then(|d| d["updated"].as_u64()), Some(2));
        let cards = astrot_fits::read_header_cards(dir.join("f0.fit")).expect("header");
        let gain = cards.iter().find(|c| c.key == "GAIN").expect("GAIN card");
        assert_eq!(gain.value.as_i64(), Some(139));
        assert_eq!(gain.comment, "e-/ADU");
        // what describes the data of the file stays as it is, and so does the file
        let whole = std::fs::read(dir.join("f0.fit")).expect("bytes");
        for words in [["-key=NAXIS1", "-value=7"], ["-key=BITPIX", "-value=8"], ["-key=SIMPLE", "-delete"], ["-key=MY KEY", "-value=1"]] {
            assert!(e.exec_json("header_batch", &parse_header_batch(&args(&words)).expect("parse")).is_err(), "{words:?}");
        }
        assert_eq!(std::fs::read(dir.join("f0.fit")).expect("bytes"), whole);
        // Replace keeps one card only.
        let set = parse_header_batch(&args(&["-key=GAIN", "-value=200"])).expect("parse");
        e.exec_json("header_batch", &set).expect("update");
        let cards = astrot_fits::read_header_cards(dir.join("f1.fit")).expect("header");
        assert_eq!(cards.iter().filter(|c| c.key == "GAIN").count(), 1);
        assert_eq!(cards.iter().find(|c| c.key == "GAIN").and_then(|c| c.value.as_i64()), Some(200));
        // Delete removes it.
        let del = parse_header_batch(&args(&["-key=GAIN", "-delete"])).expect("parse");
        e.exec_json("header_batch", &del).expect("delete");
        let cards = astrot_fits::read_header_cards(dir.join("f0.fit")).expect("header");
        assert!(cards.iter().all(|c| c.key != "GAIN"));
        // Pixels survive a rewrite.
        let img = astrot_fits::read_image(dir.join("f0.fit"), astrot_fits::ReadOptions::default()).expect("read");
        assert!(img.data().iter().all(|v| (*v - 0.1).abs() < 1e-7));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_astrometry_merges_the_wcs_and_can_drop_sip() {
        let source = vec![
            ("CRVAL1", CardValue::Real(202.47)),
            ("CRVAL2", CardValue::Real(47.2)),
            ("CTYPE1", CardValue::Str("RA---TAN-SIP".into())),
            ("CTYPE2", CardValue::Str("DEC--TAN-SIP".into())),
            ("CRPIX1", CardValue::Real(320.0)),
            ("A_ORDER", CardValue::Int(2)),
            ("A_0_2", CardValue::Real(1e-5)),
        ];
        let mut e = Engine::new();
        e.image = Some(Image::new(8, 6, 1).expect("image"));
        e.image.as_mut().expect("image").meta.cards.push(Card::new("OBJECT", CardValue::Str("target".into()), ""));
        let dir = temp_dir("wcs");
        let path = dir.join("solved.fit");
        write_fits(&path, &source, 0.0);
        let ok = parse_copy_astrometry(&args(&[&format!("-from={}", path.display())])).expect("parse");
        let out = e.exec_json("copy_astrometry", &ok).expect("copy");
        // The source file holds every SIP term of order 2 (the engine writes them all, zeros
        // included): CTYPE1/2, CRPIX1, CRVAL1/2, A_ORDER and six A terms.
        assert_eq!(out.data.as_ref().and_then(|d| d["cards"].as_u64()), Some(12));
        let cards = &e.image.as_ref().expect("image").meta.cards;
        assert!(cards.iter().any(|c| c.key == "A_0_2"));
        assert!(cards.iter().any(|c| c.key == "OBJECT"), "the target header keeps its own cards");
        // Without SIP the polynomial goes and the projection is forced to TAN.
        let mut e2 = Engine::new();
        e2.image = Some(Image::new(8, 6, 1).expect("image"));
        let no = parse_copy_astrometry(&args(&[&format!("-from={}", path.display()), "-nosip"])).expect("parse");
        let out = e2.exec_json("copy_astrometry", &no).expect("copy");
        assert_eq!(out.data.as_ref().and_then(|d| d["cards"].as_u64()), Some(5));
        let cards = &e2.image.as_ref().expect("image").meta.cards;
        assert!(cards.iter().all(|c| c.key != "A_0_2" && c.key != "A_ORDER"));
        assert_eq!(cards.iter().find(|c| c.key == "CTYPE1").and_then(|c| c.value.as_str()), Some("RA---TAN"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_astrometry_refuses_a_source_without_pointing() {
        let dir = temp_dir("wcsbad");
        let path = dir.join("plain.fit");
        write_fits(&path, &[("OBJECT", CardValue::Str("M 31".into()))], 0.0);
        let mut e = Engine::new();
        e.image = Some(Image::new(8, 6, 1).expect("image"));
        let v = parse_copy_astrometry(&args(&[&format!("-from={}", path.display())])).expect("parse");
        assert!(e.exec_json("copy_astrometry", &v).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
