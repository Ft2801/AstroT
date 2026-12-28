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

use astrot_core::cfmt::fmt_g;
use astrot_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::sequence::load_sequence;
use super::settings_table::{Kind, S, SETTINGS};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

#[derive(Debug, Serialize, Deserialize)]
struct WordsParams {
    words: Vec<String>,
}

fn parse_words(args: &[String]) -> Result<Value> {
    ser(&WordsParams { words: args.to_vec() })
}

/// `process_getref`: the reference image of a sequence (0-based index, as the engine prints it).
fn exec_getref(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: WordsParams = de(v)?;
    let name = p.words.first().ok_or_else(|| Error::param("getref", "a sequence name is required"))?;
    let seq = load_sequence(e, name).map_err(|_| Error::param("getref", "Error: cannot open sequence"))?;
    let mut messages = Vec::new();
    let mut r = seq.reference_image;
    if r < 0 {
        messages.push("Reference image is undefined, the following would be used:".into());
        r = seq.find_refimage() as i32;
    }
    let i = r.max(0) as usize;
    let file = seq.image_path(i).and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned())).unwrap_or_default();
    messages.push(format!("Image {r}: '{file}'"));
    if seq.imgparam.get(i).is_some_and(|ip| !ip.incl) {
        messages.push("Warning: this image is excluded from the sequence main processing list".into());
    }
    Ok(Outcome { messages, data: Some(json!({"reference": r, "file": file})) })
}

/// `process_set_mem`: ratio of the available memory used for stacking.
fn exec_setmem(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: WordsParams = de(v)?;
    let arg = p.words.first().map(String::as_str).unwrap_or("");
    let ratio = match super::misc::strtod_prefix(arg) {
        Some(r) if (0.05..=4.0).contains(&r) => r,
        _ => {
            return Err(Error::param(
                "setmem",
                "The accepted range for the ratio of memory used for stacking is [0.05, 4], with values below the available memory recommended",
            ));
        }
    };
    let mut messages = Vec::new();
    if ratio > 1.0 {
        messages.push(format!(
            "Setting the ratio of memory used for stacking above 1 will require the use of on-disk memory, which can be very slow and is unrecommended ({} requested)",
            fmt_g(ratio)
        ));
    }
    e.prefs.insert("core.mem_ratio".into(), fmt_g(ratio));
    e.prefs.insert("core.mem_mode".into(), "0".into());
    astrot_seq::parallel::set_memory_ratio(ratio);
    e.save_preferences();
    messages.push(format!("Usable memory for stacking changed to {}", fmt_g(ratio)));
    Ok(Outcome { messages, data: Some(json!({"ratio": ratio})) })
}

/// `process_set_compress`: FITS tile compression settings (the engine master
/// `command.c` `process_set_compress`): without `-type` the stored
/// preferences apply, the quantization may be 0 only for the GZIP algorithms.
fn exec_setcompress(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: WordsParams = de(v)?;
    let w1 = p.words.first().map(String::as_str).unwrap_or("");
    let b: Vec<u8> = w1.bytes().collect();
    let c0 = b.first().copied().unwrap_or(0);
    let c1 = b.get(1).copied().unwrap_or(0);
    if c0 != b'0' && c0 != b'1' && c0 != b'y' && c0 != b'n' && c1 != 0 {
        return Err(Error::param("setcompress", format!("Invalid argument {w1}, aborting.")));
    }
    let compress = c0 == b'1' || c0 == b'y';
    if !compress {
        e.prefs.insert("compression.enabled".into(), "false".into());
        e.save_preferences();
        return Ok(Outcome { messages: vec!["No compression enabled.".into()], data: Some(json!({"compress": false})) });
    }
    // Method 3 is Hcompress: the `hcompress` crate writes the CFITSIO
    // HCOMPRESS_1 tiles (lossless integer H-transform, `SCALE = 0`).
    let names = ["rice", "GZIP1", "GZIP2", "hcompress"];
    let stored = |e: &Engine| {
        let method = e.prefs.get("compression.method").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(3);
        let q = e.prefs.get("compression.quantization").and_then(|v| v.parse::<f64>().ok()).unwrap_or(16.0);
        (method, q)
    };
    let (method, q) = match (p.words.get(1), p.words.get(2)) {
        (Some(t), qs) if t.starts_with("-type=") => {
            let ty = &t[6..];
            let method = names
                .iter()
                .position(|n| n.eq_ignore_ascii_case(ty) || (ty.len() >= 4 && n.to_ascii_lowercase().starts_with(&ty.to_ascii_lowercase())))
                .ok_or_else(|| Error::param("setcompress", "Wrong type of compression. Choices are rice, gzip1, gzip2, hcompress"))?;
            let q = match qs.map_or_else(|| Some(stored(e).1), |qs| super::misc::strtod_prefix(qs)) {
                Some(q) if !(q == 0.0 && method == 0) => q,
                _ => return Err(Error::param("setcompress", "Quantization can only be equal to 0 for GZIP1 and GZIP2 algorithms.")),
            };
            (method, q)
        }
        // Take the values from the preferences, like the engine does.
        _ => stored(e),
    };
    e.prefs.insert("compression.enabled".into(), "true".into());
    e.prefs.insert("compression.method".into(), method.to_string());
    e.prefs.insert("compression.quantization".into(), format!("{q}"));
    e.save_preferences();
    Ok(Outcome {
        messages: vec![format!("Compression enabled with the {} algorithm and a quantization value of {q:.2}", names[method])],
        data: Some(json!({"compress": true, "method": method, "quantization": q})),
    })
}

// ------------------------------------------------------------------------- set / get

fn find_setting(group: &str, key: &str) -> Option<&'static S> {
    SETTINGS.iter().find(|s| s.group == group && s.key == key)
}

fn home_dir() -> String {
    astrot_core::dirs::home().map(|h| h.display().to_string()).unwrap_or_default()
}

/// The current value of a setting as the engine prints it (`None` = "(not set)").
pub(crate) fn pref_value(e: &Engine, name: &str) -> Option<String> {
    let (group, key) = name.split_once('.')?;
    let s = find_setting(group, key)?;
    current_value(e, s)
}

fn current_value(e: &Engine, s: &S) -> Option<String> {
    let name = format!("{}.{}", s.group, s.key);
    match name.as_str() {
        "core.wd" => return Some(e.cwd.display().to_string()),
        "core.extension" => {
            if let Some(v) = e.prefs.get("core.extension") {
                return Some(v.clone());
            }
            return Some(format!(".{}", e.fits_ext));
        }
        "core.force_16bit" => {
            return Some(if e.save_format == astrot_core::SampleFormat::U16 { "true" } else { "false" }.into());
        }
        _ => {}
    }
    if let Some(v) = e.prefs.get(&name) {
        return Some(v.clone());
    }
    s.default.map(|d| d.replace("{cwd}", &e.cwd.display().to_string()).replace("{home}", &home_dir()))
}

/// A boolean preference (`true` unless the stored value is `false`), with its default.
pub(crate) fn pref_bool(e: &Engine, name: &str) -> bool {
    pref_value(e, name).as_deref() == Some("true")
}

/// An integer preference.
pub(crate) fn pref_int(e: &Engine, name: &str) -> i64 {
    pref_value(e, name).and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Hands the FFTW preferences to the transforms: the planner flags of `core.fftwf_strategy`
/// (raw FFTW flags, 0 = `FFTW_MEASURE`), the time limit of `core.fftw_timelimit` and the
/// threads of `core.fftw_multithreaded`.
pub(crate) fn publish_fftw(e: &Engine) {
    let strategy = u32::try_from(pref_int(e, "core.fftwf_strategy")).unwrap_or(0);
    let timelimit = pref_value(e, "core.fftw_timelimit").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(60.0);
    astrot_ops::fftwf::configure(strategy, timelimit, pref_bool(e, "core.fftw_multithreaded"));
}

/// The kernel size from which the deconvolutions convolve in the Fourier domain
/// (`core.fftw_conv_fft_cutoff`, 15 by default).
pub(crate) fn fft_cutoff(e: &Engine) -> usize {
    usize::try_from(pref_int(e, "core.fftw_conv_fft_cutoff")).unwrap_or(15)
}

fn print_setting(e: &Engine, s: &S, details: bool) -> String {
    let mut out = format!("{}.{} = {}", s.group, s.key, current_value(e, s).unwrap_or_else(|| "(not set)".into()));
    if details {
        if let Some((a, b)) = s.range {
            out.push_str(&format!(" [{a}, {b}]"));
        }
        out.push_str(&format!(" ({}), {}", s.kind.name(), s.desc));
    }
    out
}

/// GLib `g_key_file_parse_value_as_boolean`.
fn glib_bool(v: &str) -> Option<bool> {
    match v.trim_end_matches(|c: char| c.is_ascii_whitespace()) {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// GLib `g_key_file_parse_value_as_integer`: `strtol` base 10, trailing white space allowed.
fn glib_int(v: &str) -> std::result::Result<i64, String> {
    let t = v.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let digits_end = t
        .char_indices()
        .take_while(|&(i, c)| c.is_ascii_digit() || (i == 0 && (c == '+' || c == '-')))
        .map(|(i, c)| i + c.len_utf8())
        .last()
        .unwrap_or(0);
    let (num, rest) = t.split_at(digits_end);
    let ok_rest = rest.chars().next().is_none_or(|c| c.is_ascii_whitespace());
    match num.parse::<i64>() {
        Ok(n) if ok_rest && !v.is_empty() => {
            if i32::try_from(n).is_err() {
                Err(format!("Integer value \u{201c}{v}\u{201d} out of range"))
            } else {
                Ok(n)
            }
        }
        _ => Err(format!("Value \u{201c}{v}\u{201d} cannot be interpreted as a number.")),
    }
}

/// GLib `g_key_file_parse_value_as_double`: `g_ascii_strtod` over the whole value.
fn glib_double(v: &str) -> std::result::Result<f64, String> {
    let t = v.trim_start_matches(|c: char| c.is_ascii_whitespace());
    t.parse::<f64>().map_err(|_| format!("Value \u{201c}{v}\u{201d} cannot be interpreted as a float number."))
}

/// `get_key_data`: store one value; `Err` carries the engine's message (if any).
fn set_one(e: &mut Engine, s: &S, raw: &str) -> std::result::Result<(), Option<String>> {
    let name = format!("{}.{}", s.group, s.key);
    let err = |m: String| Some(format!("error in config file for {name}: {m} (value: {raw})"));
    // `g_key_file_get_boolean` / `_integer` / `_double` replace the parser's message.
    let (group, key) = (s.group, s.key);
    let uninterpretable = || {
        err(format!(
            "Key file contains key \u{201c}{key}\u{201d} in group \u{201c}{group}\u{201d} which has a value that cannot be interpreted."
        ))
    };
    let value = match s.kind {
        Kind::Bool => match glib_bool(raw) {
            Some(b) => b.to_string(),
            None => return Err(err(format!("Key file contains key \u{201c}{key}\u{201d} which has a value that cannot be interpreted."))),
        },
        Kind::Int => {
            let n = glib_int(raw).map_err(|_| uninterpretable())?;
            if let Some((a, b)) = s.range {
                let (lo, hi) = (a.parse::<i64>().unwrap_or(i64::MIN), b.parse::<i64>().unwrap_or(i64::MAX));
                if (lo != 0 || hi != 0) && (n < lo || n > hi) {
                    return Err(Some(format!("value {n} is out of range [{lo}, {hi}] for {name}")));
                }
            }
            n.to_string()
        }
        Kind::Double => {
            let x = glib_double(raw).map_err(|_| uninterpretable())?;
            if let Some((a, b)) = s.range {
                let (lo, hi) = (a.parse::<f64>().unwrap_or(f64::MIN), b.parse::<f64>().unwrap_or(f64::MAX));
                if (lo != 0.0 || hi != 0.0) && (x < lo || x > hi) {
                    return Err(Some(format!("value {x:.6} is out of range [{lo:.6}, {hi:.6}] for {name}")));
                }
            }
            fmt_g(x)
        }
        Kind::Str | Kind::Dir => {
            if raw.is_empty() {
                return Err(None);
            }
            if s.kind == Kind::Dir && !e.cwd.join(raw).is_dir() {
                return Err(Some(format!("directory `{raw}' for config key {name} doesn't exist, not using it.")));
            }
            raw.to_string()
        }
        Kind::List => raw.split(';').filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ; "),
    };
    match name.as_str() {
        "core.wd" => e.cwd = e.cwd.join(&value),
        "core.extension" => {
            e.fits_ext = value.trim_start_matches('.').to_string();
            e.prefs.insert(name, value);
        }
        "core.force_16bit" => {
            e.save_format = if value == "true" { astrot_core::SampleFormat::U16 } else { astrot_core::SampleFormat::F32 };
        }
        _ => {
            e.prefs.insert(name, value);
        }
    }
    Ok(())
}

/// The `GError` message of a failed open: GLib reports the plain `strerror` text.
fn os_error(err: &std::io::Error) -> String {
    let text = err.to_string();
    match text.find(" (os error ") {
        Some(cut) => text[..cut].to_string(),
        None => text,
    }
}

/// The groups of a key file: name, then the `key=value` pairs in file order.
type KeyGroups = Vec<(String, Vec<(String, String)>)>;

/// `GKeyFile`: groups in order of first appearance, duplicate groups merged into one key list.
fn parse_key_file(text: &str) -> std::result::Result<KeyGroups, String> {
    let mut groups: KeyGroups = Vec::new();
    let mut current: Option<usize> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let Some(name) = rest.strip_suffix(']') else {
                return Err(format!("Key file contains line \u{201c}{line}\u{201d} which is not a key-value pair, group, or comment"));
            };
            let name = name.trim().to_string();
            let index = match groups.iter().position(|(g, _)| *g == name) {
                Some(index) => index,
                None => {
                    groups.push((name, Vec::new()));
                    groups.len() - 1
                }
            };
            current = Some(index);
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("Key file contains line \u{201c}{line}\u{201d} which is not a key-value pair, group, or comment"));
        };
        let Some(index) = current else {
            return Err("Key file does not start with a group".to_string());
        };
        let mut out = String::with_capacity(value.len());
        let mut chars = value.trim().chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('s') => out.push(' '),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        }
        groups[index].1.push((key.trim().to_string(), out));
    }
    Ok(groups)
}

/// `readinitfile` and `read_keyfile`: apply every known key of the file, log the reference
/// messages for the values it cannot use, and leave the session usable either way.
fn import_settings_file(e: &mut Engine, name: &str) -> Result<Outcome> {
    let path = e.resolve(name);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) => {
            return Err(Error::param("set", format!("Settings could not be loaded from {name}: {}", os_error(&err))));
        }
    };
    let groups = match parse_key_file(&text) {
        Ok(groups) => groups,
        Err(message) => return Err(Error::param("set", format!("Settings could not be loaded from {name}: {message}"))),
    };
    let mut messages = Vec::new();
    let mut applied = 0usize;
    for (group, keys) in groups {
        for (key, value) in keys {
            let Some(setting) = find_setting(&group, &key) else {
                messages.push(format!("unknown settings variable {group}.{key}"));
                continue;
            };
            match set_one(e, setting, &value) {
                Ok(()) => applied += 1,
                Err(Some(message)) => messages.push(message),
                Err(None) => {}
            }
        }
    }
    if applied == 0 {
        messages.push("Warning: nothing could be read from the settings file".to_string());
    }
    Ok(Outcome { messages, data: Some(json!({ "read": applied })) })
}

/// `process_set` for `set` and `get`.
fn exec_set_get(e: &mut Engine, v: &Value, is_get: bool) -> Result<Outcome> {
    let p: WordsParams = de(v)?;
    let cmd = if is_get { "get" } else { "set" };
    let input = p.words.first().cloned().unwrap_or_default();
    let mut messages = Vec::new();
    if input.starts_with('-') {
        if is_get {
            let details = match input.as_str() {
                "-a" => false,
                "-A" => true,
                _ => return Err(Error::param(cmd, "get { -a | -A | variable }")),
            };
            messages.extend(SETTINGS.iter().map(|s| print_setting(e, s, details)));
            return Ok(Outcome { messages, data: None });
        }
        return match input.strip_prefix("-import=") {
            Some("") => Err(Error::param(cmd, format!("Missing argument to {input}, aborting."))),
            Some(v) => import_settings_file(e, v),
            None => Err(Error::param(cmd, "set { -import=inifilepath | variable=value }")),
        };
    }
    let Some(sep) = input.char_indices().skip(1).find(|&(_, c)| c == '.').map(|(i, _)| i) else {
        return Err(Error::param(cmd, "syntax: group.key=value"));
    };
    let (group, rest) = (&input[..sep], &input[sep + 1..]);
    if is_get {
        match find_setting(group, rest) {
            Some(s) => messages.push(print_setting(e, s, false)),
            None => messages.push(format!("Unknown settings variable {group}.{rest}")),
        }
        return Ok(Outcome { messages, data: None });
    }
    // GLib key file "[group]\nkey=value\n": a line without '=' makes the whole file invalid.
    let Some((key, value)) = rest.split_once('=') else {
        return Err(Error::param(cmd, format!("invalid setting line `{rest}': nothing could be set")));
    };
    let key = key.trim_end_matches(|c: char| c.is_ascii_whitespace());
    let value = value.trim_matches(|c: char| c.is_ascii_whitespace());
    let Some(s) = find_setting(group, key) else {
        return Err(Error::param(cmd, format!("unknown settings variable {group}.{key}")));
    };
    match set_one(e, s, value) {
        Ok(()) => Ok(Outcome { messages, data: None }),
        Err(Some(m)) => Err(Error::param(cmd, m)),
        Err(None) => Err(Error::param(cmd, format!("empty value for {group}.{key}: nothing could be set"))),
    }
}

fn exec_set(e: &mut Engine, v: &Value) -> Result<Outcome> {
    exec_set_get(e, v, false)
}

fn exec_get(e: &mut Engine, v: &Value) -> Result<Outcome> {
    exec_set_get(e, v, true)
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, usage, summary, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Engine],
        needs_image: false,
        records_history: false,
        parse: parse_words,
        exec,
        params: &[],
    };
    vec![
        s("getref", "getref sequencename", "Print the reference image of a sequence", exec_getref),
        s("setmem", "setmem ratio", "Ratio of the available memory used for stacking, in [0.05, 4]", exec_setmem),
        s("set", "set { -import=inifilepath | variable=value }", "Set a preference by its group.key=value name", exec_set),
        s("get", "get { -a | -A | variable }", "Print preferences by their script names", exec_get),
        s(
            "setcompress",
            "setcompress 0/1 [-type=rice|gzip1|gzip2|hcompress] [q]",
            "FITS compression setting (the save commands write tile-compressed files)",
            exec_setcompress,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_settings_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn key_files_follow_glib_group_order_and_escapes() {
        // Duplicate groups are merged in order of first appearance, keys keep their file order.
        let groups = parse_key_file("[core]\nr=1\n[stack]\nminimize_memory=0\n[core]\nz=2\n").unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, "core");
        assert_eq!(groups[0].1, vec![("r".to_string(), "1".to_string()), ("z".to_string(), "2".to_string())]);
        assert_eq!(groups[1].0, "stack");
        // `\s`, `\n`, `\t` and `\r` are the escapes GLib expands; `;` does not start a comment.
        assert_eq!(parse_key_file("[core]\nk=\\sx\\t\n").unwrap()[0].1[0].1, " x\t");
        assert!(parse_key_file("; not a comment\n").is_err());
        assert_eq!(parse_key_file("k=1\n").unwrap_err(), "Key file does not start with a group");
        assert!(parse_key_file("[core]\nno equals sign\n").unwrap_err().contains("is not a key-value pair"));
    }

    #[test]
    fn import_applies_known_keys_and_reports_the_rest() {
        let dir = scratch("import");
        std::fs::write(
            dir.join("cfg.ini"),
            "# comment\n[core]\nmax_slice_size=1024\nextension=.fts\nforce_16bit=true\n[stack]\nminimal=1\n[core]\nnot_a_key=1\n",
        )
        .unwrap();
        let mut engine = Engine::new();
        engine.cwd = dir.clone();
        let out = engine.exec_line("set -import=cfg.ini").expect("a readable settings file");
        assert_eq!(engine.fits_ext, "fts");
        assert_eq!(engine.save_format, astrot_core::SampleFormat::U16);
        assert_eq!(engine.prefs.get("core.max_slice_size").map(String::as_str), Some("1024"));
        assert_eq!(engine.prefs.get("core.extension").map(String::as_str), Some(".fts"));
        // The two unknown variables come before the applied keys, in group order, as in the engine.
        assert_eq!(
            out.messages,
            vec!["unknown settings variable core.not_a_key".to_string(), "unknown settings variable stack.minimal".to_string()]
        );
        assert_eq!(engine.exec_line("get core.extension").unwrap().messages, vec!["core.extension = .fts"]);
    }

    #[test]
    fn import_refuses_what_glib_refuses_and_keeps_the_values_in_range() {
        let dir = scratch("import_errors");
        let mut engine = Engine::new();
        engine.cwd = dir.clone();
        std::fs::write(dir.join("range.ini"), "[core]\nmax_slice_size=99999999\n").unwrap();
        let out = engine.exec_line("set -import=range.ini").expect("an out of range value is not fatal");
        assert_eq!(
            out.messages,
            vec![
                "value 99999999 is out of range [512, 32769] for core.max_slice_size".to_string(),
                "Warning: nothing could be read from the settings file".to_string()
            ]
        );
        let missing = engine.exec_line("set -import=absent.ini").unwrap_err().to_string();
        assert!(missing.contains("Settings could not be loaded from absent.ini: "), "{missing}");
        // The reason is the text of the system, in English on Unix only.
        #[cfg(unix)]
        assert!(missing.contains("Settings could not be loaded from absent.ini: No such file or directory"), "{missing}");
        std::fs::write(dir.join("bad.ini"), "[core]\nextension.fit\n").unwrap();
        let bad = engine.exec_line("set -import=bad.ini").unwrap_err().to_string();
        assert!(bad.contains("Key file contains line \u{201c}extension.fit\u{201d} which is not a key-value pair"), "{bad}");
        assert!(engine.exec_line("set -import=").unwrap_err().to_string().contains("Missing argument to -import="));
    }

    /// `setcompress` persists the preferences exactly like the engine's
    /// `process_set_compress` (defaults from prefs when the arguments are
    /// missing) and the compressed save path then issues a `.fz` file.
    #[test]
    fn setcompress_stores_and_restores_preferences() {
        let mut engine = Engine::new();
        let out = engine.exec_line("setcompress 1 -type=gzip2 32").expect("valid compression");
        assert_eq!(out.messages, vec!["Compression enabled with the GZIP2 algorithm and a quantization value of 32.00".to_string()]);
        assert_eq!(engine.prefs.get("compression.enabled").map(String::as_str), Some("true"));
        assert_eq!(engine.prefs.get("compression.method").map(String::as_str), Some("2"));
        assert_eq!(engine.prefs.get("compression.quantization").map(String::as_str), Some("32"));
        // Without arguments: values come from the stored preferences.
        let out = engine.exec_line("setcompress 1").unwrap();
        assert_eq!(out.messages, vec!["Compression enabled with the GZIP2 algorithm and a quantization value of 32.00".to_string()]);
        let out = engine.exec_line("setcompress 0").unwrap();
        assert_eq!(out.messages, vec!["No compression enabled.".to_string()]);
        assert_eq!(engine.prefs.get("compression.enabled").map(String::as_str), Some("false"));
        // the engine's own quirk (`word[1][1] != '\0'` in the guard): a single
        // out-of-range digit is treated as false, only multi-digit is rejected.
        let out = engine.exec_line("setcompress 2").unwrap();
        assert_eq!(out.messages, vec!["No compression enabled.".to_string()]);
        assert!(engine.exec_line("setcompress 21").unwrap_err().to_string().contains("Invalid argument 21, aborting."));
        assert!(
            engine
                .exec_line("setcompress 1 -type=lz4 16")
                .unwrap_err()
                .to_string()
                .contains("Wrong type of compression. Choices are rice, gzip1, gzip2, hcompress")
        );
        assert!(
            engine
                .exec_line("setcompress 1 -type=rice 0")
                .unwrap_err()
                .to_string()
                .contains("Quantization can only be equal to 0 for GZIP1 and GZIP2 algorithms.")
        );
        // Hcompress is method 3 and is stored like the others; the prefix rule
        // of the reference accepts `hcomp` (four characters and more).
        let out = engine.exec_line("setcompress 1 -type=hcompress 16").expect("hcompress is a method");
        assert_eq!(out.messages, vec!["Compression enabled with the hcompress algorithm and a quantization value of 16.00".to_string()]);
        assert_eq!(engine.prefs.get("compression.method").map(String::as_str), Some("3"));
        let plan = crate::commands::io::fits_compress_plan(&engine).expect("the plan").expect("compression on");
        assert_eq!(plan.ctype, astrot_io::CompressType::HCompress);
        let out = engine.exec_line("setcompress 1 -type=hcomp 8").expect("prefix accepted");
        assert_eq!(out.data.unwrap()["method"], 3);
        assert_eq!(engine.prefs.get("compression.quantization").map(String::as_str), Some("8"));
        // Without arguments the stored method (3) is reused, as the engine does.
        let out = engine.exec_line("setcompress 1").unwrap();
        assert_eq!(out.messages, vec!["Compression enabled with the hcompress algorithm and a quantization value of 8.00".to_string()]);
    }
}
