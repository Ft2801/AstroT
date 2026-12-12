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

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use astrot_core::{Error, Image, Result};
use serde_json::{Value, json};

use super::settings::pref_value;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const MINUTE: u64 = 60_000;

/// The sharpening BlurXTerminator applies by default (`--sharpen-stars`, `--sharpen-nonstellar`).
pub(crate) const BXT_SHARPEN: f64 = 0.5;
/// The strength NoiseXTerminator denoises with by default (every `--denoise*` option).
pub(crate) const NXT_DENOISE: f64 = 0.9;
/// The exit code of the CLI for a product that is not activated on this computer (`EX_NOPERM`).
const EXIT_NOT_LICENSED: i32 = 77;

/// timeout for the help / license / probe calls (`subprocess.run(..., timeout=8/30)`).
const PROBE_TIMEOUT: u64 = 30_000;
/// The processing calls stream on a worker thread without a timeout in the engine; the AstroT
/// runner shares the ten minute budget of the other AI bridges (`ai_ops`).
const RUN_TIMEOUT: u64 = 10 * MINUTE;

// ----------------------------------------------------------------- shared helpers

/// `rcastro.exe_path`, the `ASTROT_RCASTRO_EXE` override, or nothing.
fn exe_path(e: &Engine) -> Result<String> {
    let from_pref = pref_value(e, "rcastro.exe_path").filter(|s| !s.trim().is_empty());
    let exe = from_pref
        .or_else(|| std::env::var("ASTROT_RCASTRO_EXE").ok().filter(|s| !s.trim().is_empty()))
        .or_else(|| super::external_tools::rcastro().map(|p| p.to_string_lossy().into_owned()));
    match exe {
        Some(x) if Path::new(&x).is_file() => Ok(x),
        Some(x) => {
            Err(Error::param("rcastro", format!("RCAstro executable not found at '{x}'. Check the Settings path (rcastro.exe_path).")))
        }
        None => Err(Error::param(
            "rcastro",
            "RCAstro executable not configured. Set rcastro.exe_path in Settings or the ASTROT_RCASTRO_EXE environment variable.",
        )),
    }
}

fn pref_bool(e: &Engine, key: &str, default: bool) -> bool {
    match pref_value(e, key) {
        Some(v) => matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes" | "on"),
        None => default,
    }
}

fn pref_i64(e: &Engine, key: &str, default: i64) -> i64 {
    pref_value(e, key).and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

/// the engine `_host_args`: `--host <tag>` once the cached schemaVersion is 6 or newer. The tag is
/// the AstroT counterpart of the version string of the plugin.
fn host_args(e: &Engine) -> Vec<String> {
    if pref_i64(e, "rcastro.schema_version", 0) >= 6 {
        vec!["--host".into(), format!("AstroT-{}", env!("CARGO_PKG_VERSION"))]
    } else {
        Vec::new()
    }
}

/// Run `program` capturing the merged output (the engine `capture_output=True`), with a timeout.
/// Standard output and error are merged, as in the `ai_ops` runners: every line reaches the
/// console while it runs, with no window of its own, and the lines are returned with the exit code.
fn spawn_capture(program: &str, args: &[String], cwd: &Path, timeout_ms: u64) -> Result<(i32, Vec<String>)> {
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(cwd);
    // the probes keep their short limit; a run has none when the limits are removed
    let limit = Duration::from_millis(timeout_ms);
    let deadline = if timeout_ms > PROBE_TIMEOUT { crate::limits::process_limit(limit) } else { Some(limit) }.map(|d| Instant::now() + d);
    let (status, lines) = super::proc::run_live(cmd, program, "rcastro", deadline, || {
        Error::param("rcastro", format!("RCAstro timed out after {} seconds.", timeout_ms / 1000))
    })?;
    let code = status.code().unwrap_or(-1);
    Ok((code, lines))
}

/// A private scratch directory, removed on drop (the engine `tempfile.mkdtemp`).
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Result<Self> {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let path = std::env::temp_dir().join(format!("astrot-rcastro-{tag}-{}-{nanos}", std::process::id()));
        let path =
            if path.exists() { path } else { std::fs::create_dir_all(&path).map(|_| path.clone()).map_err(|e| Error::io(&path, e))? };
        Ok(Self(path.canonicalize().unwrap_or(path)))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ----------------------------------------------------------------- parse

/// The product ids the CLI and the engine dialog share.
fn product_of(p: &Value) -> Result<&'static str> {
    match p.get("product").and_then(Value::as_str).unwrap_or("bxt") {
        "bxt" => Ok("bxt"),
        "sxt" => Ok("sxt"),
        "nxt" => Ok("nxt"),
        other => Err(Error::param("rcastro", format!("unknown product '{other}': use bxt, sxt or nxt"))),
    }
}

fn opt_num(args: &[String], key: &str, default: f64) -> Result<f64> {
    match words::opt(args, key) {
        Some(s) => words::num(s, key),
        None => Ok(default),
    }
}

fn parse(args: &[String]) -> Result<Value> {
    let product = match words::opt(args, "product") {
        Some(s) => {
            let s = s.to_lowercase();
            match s.as_str() {
                "bxt" | "sxt" | "nxt" => s,
                _ => return Err(words::usage_err(USAGE)),
            }
        }
        None => "bxt".to_string(),
    };
    let engine = words::opt(args, "engine").unwrap_or("auto").to_lowercase();
    if engine.is_empty() {
        return Err(words::usage_err(USAGE));
    }
    let p = json!({
        "product": product,
        "engine": engine,
        "overwrite": !words::flag(args, "nooverwrite"),
        "high_perf_gpu": !words::flag(args, "nohighperfgpu"),
        // Management sub-actions (no image needed).
        "probe": words::flag(args, "probe"),
        "list_devices": words::flag(args, "list_devices"),
        "download_models": words::flag(args, "download_models"),
        "upgrade": words::flag(args, "upgrade"),
        "status": words::flag(args, "status"),
        // BXT panel.
        "correct_only": words::flag(args, "correct_only"),
        "sharpen_stars": opt_num(args, "sharpen_stars", BXT_SHARPEN)?,
        "adjust_star_halos": opt_num(args, "adjust_star_halos", 0.0)?,
        "auto_nsr": !words::flag(args, "manual_nsr"),
        "nonstellar_psf": opt_num(args, "nonstellar_psf", 0.0)?,
        "sharpen_nonstellar": opt_num(args, "sharpen_nonstellar", BXT_SHARPEN)?,
        "lp": words::flag(args, "lp"),
        // SXT panel.
        "stars": !words::flag(args, "nostars"),
        "unscreen": words::flag(args, "unscreen"),
        "overlap": opt_num(args, "overlap", 0.2)?,
        // NXT panel.
        "mode": words::opt(args, "mode").unwrap_or("simple").to_lowercase(),
        "denoise": opt_num(args, "denoise", NXT_DENOISE)?,
        "denoise_intensity": opt_num(args, "denoise_intensity", NXT_DENOISE)?,
        "denoise_color": opt_num(args, "denoise_color", NXT_DENOISE)?,
        "high_freq": opt_num(args, "high_freq", NXT_DENOISE)?,
        "low_freq": opt_num(args, "low_freq", NXT_DENOISE)?,
        "intensity_high_freq": opt_num(args, "intensity_high_freq", NXT_DENOISE)?,
        "intensity_low_freq": opt_num(args, "intensity_low_freq", NXT_DENOISE)?,
        "color_high_freq": opt_num(args, "color_high_freq", NXT_DENOISE)?,
        "color_low_freq": opt_num(args, "color_low_freq", NXT_DENOISE)?,
        "frequency_scale": opt_num(args, "frequency_scale", 5.0)?,
        "iterations": opt_num(args, "iterations", 2.0)?,
        // BXT and NXT ML model version; empty means Latest.
        "ml_version": words::opt(args, "ml_version").filter(|s| !s.trim().is_empty()).map(str::to_owned),
    });
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(USAGE));
    }
    if words::opt(args, "email").is_some() || words::opt(args, "key").is_some() {
        return Err(Error::param("rcastro", ACTIVATE_HINT));
    }
    let mode = p.get("mode").and_then(Value::as_str).unwrap_or("simple");
    if !matches!(mode, "simple" | "ic" | "freq" | "icfreq") {
        return Err(words::usage_err(USAGE));
    }
    Ok(p)
}

const USAGE: &str = "rcastro -product=bxt|sxt|nxt [-engine=auto|gpu|cpu|gpuN] [bxt: -correct_only -sharpen_stars=v -adjust_star_halos=v -manual_nsr -nonstellar_psf=v -sharpen_nonstellar=v -lp] [sxt: -nostars -unscreen -overlap=v] [nxt: -mode=simple|ic|freq|icfreq -denoise=v -denoise_intensity=v -denoise_color=v -high_freq=v -low_freq=v -intensity_high_freq=v -intensity_low_freq=v -color_high_freq=v -color_low_freq=v -frequency_scale=v -iterations=v] [-ml_version=v] [-nooverwrite] | rcastro -probe | -list_devices | -download_models | -upgrade | -status -product=...";

/// Where the licenses are activated: by the CLI itself, once per computer; AstroT never sees them.
const ACTIVATE_HINT: &str = "Activate the RCAstro licenses with RCAstro itself, once per computer (in a terminal: rc-astro license, or rc-astro bxt|sxt|nxt --activate); AstroT only checks their status with rcastro -status -product=...";

// ----------------------------------------------------------------- argument building

/// The parameter schemas `<product> --json` describes (schemaVersion 4), the fixtures of the tests
/// of [`build_command_args`]; a CLI without `--json` gets [`long_flag_args`].
#[cfg(test)]
const BXT_SCHEMA: &str = r#"{"schemaVersion":4,"key":"bxt","name":"RCAstro BlurXTerminator","mlVersion":4,"parameters":[{"label":"Tile Overlap","name":"overlap","flag":"--overlap","description":"Fractional overlap between adjacent tiles","type":"float","precision":2,"default":0.2,"min":0.0,"max":0.5},{"label":"Sharpen Stars","name":"ss","flag":"--ss","description":"Amount of stellar sharpening","type":"float","precision":2,"default":0.5,"min":0.0,"max":0.7},{"label":"Adjust Star Halos","name":"ash","flag":"--ash","description":"Reduce or enlarge star halos","type":"float","precision":2,"default":0.0,"min":-0.5,"max":0.5},{"label":"PSF Diameter","name":"nsd","flag":"--nsd","description":"Manual nonstellar PSF diameter (must be 0.0 when auto-nonstellar-psf is true)","type":"float","precision":1,"default":0.0,"min":0.0,"max":8.0,"disabledIf":"ansp","disabledValue":0.0,"unit":"pixels"},{"label":"Automatic PSF","name":"ansp","flag":"--ansp","description":"Estimate the nonstellar PSF automatically from stars in the image","type":"bool","default":true},{"label":"Sharpen Nonstellar","name":"sn","flag":"--sn","description":"Amount of nonstellar sharpening","type":"float","precision":2,"default":0.5,"min":0.0,"max":1.0}],"groups":[{"name":"stellarGroup","label":"Stellar Adjustments","params":["ss","ash"]},{"name":"nonstellarGroup","label":"Nonstellar Adjustments","params":["ansp","nsd","sn"]},{"name":"optionsGroup","label":"Options","params":[],"modes":["correctOnlyMode"]},{"name":"engineGroup","label":"Engine","params":["overlap"]}],"modes":[{"flag":"--correct-only","name":"correctOnlyMode","label":"Correct Only","description":"Correct PSF aberrations without sharpening","pins":{"ansp":true,"ash":0.0,"nsd":0.0,"sn":0.0,"ss":0.0}}]}"#;
#[cfg(test)]
const SXT_SCHEMA: &str = r#"{"schemaVersion":4,"key":"sxt","name":"RCAstro StarXTerminator","mlVersion":11,"parameters":[{"label":"Tile Overlap","name":"overlap","flag":"--overlap","description":"Fractional overlap between adjacent tiles","type":"float","precision":2,"default":0.2,"min":0.0,"max":0.5},{"label":"Output Difference","name":"difference","flag":"--difference","description":"Also write the difference image (original minus starless) beside the starless output","type":"bool","default":false},{"label":"Unscreen","name":"unscreen","flag":"--unscreen","description":"Unscreen the difference image; requires Output Difference","type":"bool","default":false,"disabledIf":"!difference","disabledValue":false}],"groups":[{"name":"optionsGroup","label":"Options","params":["difference","unscreen"]},{"name":"engineGroup","label":"Engine","params":["overlap"]}]}"#;
#[cfg(test)]
const NXT_SCHEMA: &str = r#"{"schemaVersion":4,"key":"nxt","name":"RCAstro NoiseXTerminator","mlVersion":3,"parameters":[{"label":"Tile Overlap","name":"overlap","flag":"--overlap","description":"Fractional overlap between adjacent tiles","type":"float","precision":2,"default":0.2,"min":0.0,"max":0.5},{"label":"Denoise","name":"dn","flag":"--dn","description":"Denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"!csep && !fsep"},{"label":"Color Separation","name":"csep","guiOnly":true,"description":"Process luminance and color independently","type":"bool","default":false},{"label":"Denoise Intensity","name":"di","flag":"--di","description":"Intensity denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && !fsep"},{"label":"Denoise Color","name":"dc","flag":"--dc","description":"Chrominance denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && !fsep"},{"label":"Frequency Separation","name":"fsep","guiOnly":true,"description":"Apply denoising in a frequency-separated manner","type":"bool","default":false},{"label":"Denoise High Frequency","name":"dhf","flag":"--dhf","description":"High-frequency (small scale) denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"!csep && fsep"},{"label":"Denoise Low Frequency","name":"dlf","flag":"--dlf","description":"Low-frequency (large scale) denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"!csep && fsep"},{"label":"Denoise Intensity High Frequency","name":"dihf","flag":"--dihf","description":"High-frequency (small scale) intensity denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && fsep"},{"label":"Denoise Intensity Low Frequency","name":"dilf","flag":"--dilf","description":"Low-frequency (large scale) intensity denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && fsep"},{"label":"Denoise Color High Frequency","name":"dchf","flag":"--dchf","description":"High-frequency (small scale) color denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && fsep"},{"label":"Denoise Color Low Frequency","name":"dclf","flag":"--dclf","description":"Low-frequency (large scale) color denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && fsep"},{"label":"Frequency Scale","name":"fs","flag":"--fs","description":"Pixel scale of the low/high frequency transition band","type":"float","precision":1,"default":5.0,"min":1.0,"max":100.0,"logarithmic":true,"visibleIf":"fsep","unit":"pixels"},{"label":"Iterations","name":"it","flag":"--it","description":"Number of denoising iterations to perform","type":"int","default":2,"min":1,"max":5}],"groups":[{"name":"optionsGroup","label":"Options","params":["csep","fsep"]},{"name":"denoiseGroup","label":"Denoise","params":["dn","di","dc","dhf","dlf","dihf","dilf","dchf","dclf","fs"]},{"name":"engineGroup","label":"Engine","params":["it","overlap"]}]}"#;

/// The schema of `product` as the tests build it.
#[cfg(test)]
fn builtin_schema(product: &str) -> Value {
    let text = match product {
        "bxt" => BXT_SCHEMA,
        "sxt" => SXT_SCHEMA,
        _ => NXT_SCHEMA,
    };
    serde_json::from_str::<Value>(text).unwrap_or_else(|_| json!({}))
}

/// The schema the CLI describes for `product` and the chosen model (`<product> --ml-version N
/// --json`), or nothing for a CLI that cannot describe itself.
fn product_schema(e: &Engine, exe: &str, product: &str, ml_version: &str) -> Option<Value> {
    let mut args = vec!["--no-banner".to_string(), product.to_string()];
    args.extend(host_args(e));
    if ml_version != "0" {
        args.extend(["--ml-version".to_string(), ml_version.to_string()]);
    }
    args.push("--json".to_string());
    spawn_capture(exe, &args, Path::new("."), PROBE_TIMEOUT).ok().and_then(|(_, lines)| {
        let text = lines.join("\n");
        let i = text.find('{')?;
        let v: Value = serde_json::from_str(&text[i..]).ok()?;
        v.get("parameters").and_then(Value::as_array).is_some_and(|a| !a.is_empty()).then_some(v)
    })
}

/// The engine's `format_ml_version`: a whole number as an integer, a fractional one with its decimal;
/// anything else is `0` (the latest model).
fn format_ml_version(v: Option<&str>) -> String {
    match v.and_then(|s| s.trim().parse::<f64>().ok()) {
        Some(f) if f == f.trunc() => format!("{}", f as i64),
        Some(f) => format!("{f}"),
        None => "0".into(),
    }
}

/// The engine's `truthy`: a boolean by its state, anything else true when it is a non-zero number.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => s.trim().parse::<f64>().map(|f| f != 0.0).unwrap_or(!s.is_empty()),
        Value::Null => false,
        _ => true,
    }
}

/// The recursive descent of the engine's `eval_condition`.
struct Cond<'a> {
    tokens: &'a [String],
    pos: usize,
    state: &'a std::collections::HashMap<String, bool>,
}

impl Cond<'_> {
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.pos).map(String::as_str)
    }
    fn or(&mut self) -> Option<bool> {
        let mut v = self.and()?;
        while self.peek() == Some("||") {
            self.pos += 1;
            let r = self.and()?;
            v = v || r;
        }
        Some(v)
    }
    fn and(&mut self) -> Option<bool> {
        let mut v = self.not()?;
        while self.peek() == Some("&&") {
            self.pos += 1;
            let r = self.not()?;
            v = v && r;
        }
        Some(v)
    }
    fn not(&mut self) -> Option<bool> {
        if self.peek() == Some("!") {
            self.pos += 1;
            return self.not().map(|v| !v);
        }
        self.atom()
    }
    fn atom(&mut self) -> Option<bool> {
        let tok = self.peek()?.to_string();
        self.pos += 1;
        match tok.as_str() {
            "(" => {
                // A missing closing parenthesis is tolerated, as in the script.
                let v = self.or()?;
                if self.peek() == Some(")") {
                    self.pos += 1;
                }
                Some(v)
            }
            ")" | "&&" | "||" => None,
            name => Some(self.state.get(name).copied().unwrap_or(false)),
        }
    }
}

/// The engine's `eval_condition`: identifiers combined with `!`, `&&`, `||` and parentheses; an unknown
/// identifier is false, an empty expression true, a malformed one false.
fn eval_condition(expr: &str, state: &std::collections::HashMap<String, bool>) -> bool {
    if expr.trim().is_empty() {
        return true;
    }
    let chars: Vec<char> = expr.chars().collect();
    let mut tokens: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '&' && chars.get(i + 1) == Some(&'&') {
            tokens.push("&&".into());
            i += 2;
        } else if c == '|' && chars.get(i + 1) == Some(&'|') {
            tokens.push("||".into());
            i += 2;
        } else if matches!(c, '!' | '(' | ')') {
            tokens.push(c.to_string());
            i += 1;
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            tokens.push(chars[start..i].iter().collect());
        } else {
            i += 1;
        }
    }
    let mut c = Cond { tokens: &tokens, pos: 0, state };
    match c.or() {
        Some(v) if c.pos == tokens.len() => v,
        _ => false,
    }
}

/// The engine's `_format_param_arg`: one parameter as CLI tokens with its verbatim flag.
fn format_param_arg(p: &Value, value: &Value) -> Vec<String> {
    let flag = p.get("flag").and_then(Value::as_str).unwrap_or_default().to_string();
    match p.get("type").and_then(Value::as_str).unwrap_or("float") {
        "bool" => {
            if truthy(value) {
                vec![flag]
            } else {
                vec![format!("{flag}=false")]
            }
        }
        "int" => vec![flag, format!("{}", value.as_f64().unwrap_or(0.0).round() as i64)],
        "enum" => vec![flag, value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string())],
        _ => {
            let precision = p.get("precision").and_then(Value::as_u64).unwrap_or(2) as usize;
            vec![flag, format!("{:.*}", precision, value.as_f64().unwrap_or(0.0))]
        }
    }
}

/// The engine's `build_command_args`: an engaged mode emits its flag and pins its parameters; a
/// parameter without a flag (window-only), disabled by `disabledIf` or hidden by `visibleIf` is
/// left out, every other one is written with its current value (its default when unset).
fn build_command_args(values: &serde_json::Map<String, Value>, schema: &Value, mode: Option<&str>) -> Vec<String> {
    let params: Vec<&Value> = schema.get("parameters").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    let modes: Vec<&Value> = schema.get("modes").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    let mut effective = values.clone();
    let mut pinned: Vec<String> = Vec::new();
    let mut args = Vec::new();
    if let Some(m) = mode.and_then(|name| modes.iter().find(|m| m.get("name").and_then(Value::as_str) == Some(name))) {
        if let Some(pins) = m.get("pins").and_then(Value::as_object) {
            for (k, v) in pins {
                effective.insert(k.clone(), v.clone());
                pinned.push(k.clone());
            }
        }
        if let Some(flag) = m.get("flag").and_then(Value::as_str) {
            args.push(flag.to_string());
        }
    }
    let value_of = |p: &Value| -> Value {
        let name = p.get("name").and_then(Value::as_str).unwrap_or_default();
        effective.get(name).cloned().unwrap_or_else(|| p.get("default").cloned().unwrap_or(Value::Null))
    };
    let state: std::collections::HashMap<String, bool> =
        params.iter().map(|p| (p.get("name").and_then(Value::as_str).unwrap_or_default().to_string(), truthy(&value_of(p)))).collect();
    for p in &params {
        let name = p.get("name").and_then(Value::as_str).unwrap_or_default();
        if pinned.iter().any(|x| x == name) {
            continue;
        }
        if p.get("flag").and_then(Value::as_str).is_none_or(str::is_empty) || p.get("guiOnly").is_some_and(truthy) {
            continue;
        }
        if let Some(c) = p.get("disabledIf").and_then(Value::as_str)
            && eval_condition(c, &state)
        {
            continue;
        }
        if let Some(c) = p.get("visibleIf").and_then(Value::as_str)
            && !eval_condition(c, &state)
        {
            continue;
        }
        args.extend(format_param_arg(p, &value_of(p)));
    }
    args
}

/// The values of the AstroT window under the parameter names of the schema, and the mode it
/// engages: BXT's sliders, SXT's overlap (the stars image is derived here, so the CLI returns the
/// starless one), NXT's denoise bands with the separations the mode selects.
fn schema_values(product: &str, p: &Value) -> (serde_json::Map<String, Value>, Option<&'static str>) {
    let f = |k: &str, d: f64| json!(p.get(k).and_then(Value::as_f64).unwrap_or(d));
    let b = |k: &str, d: bool| p.get(k).and_then(Value::as_bool).unwrap_or(d);
    let mut v = serde_json::Map::new();
    let mut mode = None;
    match product {
        "bxt" => {
            v.insert("overlap".into(), f("overlap", 0.2));
            v.insert("ss".into(), f("sharpen_stars", BXT_SHARPEN));
            v.insert("ash".into(), f("adjust_star_halos", 0.0));
            v.insert("ansp".into(), json!(b("auto_nsr", true)));
            v.insert("nsd".into(), f("nonstellar_psf", 0.0));
            v.insert("sn".into(), f("sharpen_nonstellar", BXT_SHARPEN));
            if b("correct_only", false) {
                mode = Some("correctOnlyMode");
            }
        }
        "sxt" => {
            v.insert("overlap".into(), f("overlap", 0.2));
            v.insert("difference".into(), json!(false));
            v.insert("unscreen".into(), json!(false));
        }
        _ => {
            let m = p.get("mode").and_then(Value::as_str).unwrap_or("simple");
            v.insert("overlap".into(), f("overlap", 0.2));
            v.insert("csep".into(), json!(matches!(m, "ic" | "icfreq")));
            v.insert("fsep".into(), json!(matches!(m, "freq" | "icfreq")));
            for (k, src) in [
                ("dn", "denoise"),
                ("di", "denoise_intensity"),
                ("dc", "denoise_color"),
                ("dhf", "high_freq"),
                ("dlf", "low_freq"),
                ("dihf", "intensity_high_freq"),
                ("dilf", "intensity_low_freq"),
                ("dchf", "color_high_freq"),
                ("dclf", "color_low_freq"),
            ] {
                v.insert(k.into(), f(src, NXT_DENOISE));
            }
            v.insert("fs".into(), f("frequency_scale", 5.0));
            v.insert("it".into(), f("iterations", 2.0));
        }
    }
    (v, mode)
}

/// The options of a CLI that cannot describe itself (`--json`), with the long flags of its help:
/// `--sharpen-stars` and `--sharpen-nonstellar` always written (left out, the CLI would sharpen at
/// its own default when the slider says 0), the nonstellar PSF options under their 1.0.0 names
/// (`--no-auto-nonstellar-psf`, `--nonstellar-diameter`) or the older radius ones, and the
/// `--denoise*` strengths of the NoiseXTerminator mode only (two options on one band are refused).
fn long_flag_args(product: &str, p: &Value, psf_names: bool) -> Vec<String> {
    let f = |k: &str, d: f64| p.get(k).and_then(Value::as_f64).unwrap_or(d);
    let b = |k: &str, d: bool| p.get(k).and_then(Value::as_bool).unwrap_or(d);
    let num = |a: &mut Vec<String>, flag: &str, v: f64, digits: usize| {
        a.push(flag.to_string());
        a.push(format!("{v:.digits$}"));
    };
    let mut a: Vec<String> = Vec::new();
    match product {
        "bxt" => {
            if b("correct_only", false) {
                a.push("--correct-only".into());
                return a;
            }
            let lp = b("lp", false);
            if !lp {
                num(&mut a, "--sharpen-stars", f("sharpen_stars", BXT_SHARPEN), 2);
                let ash = f("adjust_star_halos", 0.0);
                if ash != 0.0 {
                    num(&mut a, "--adjust-star-halos", ash, 2);
                }
            }
            if lp || !b("auto_nsr", true) {
                let (off, size) = if psf_names {
                    ("--no-auto-nonstellar-psf", "--nonstellar-diameter")
                } else {
                    ("--no-auto-nonstellar-radius", "--nonstellar-radius")
                };
                let psf = f("nonstellar_psf", 0.0);
                a.push(off.into());
                num(&mut a, size, if lp && psf <= 0.0 { 2.0 } else { psf }, 1);
            }
            num(&mut a, "--sharpen-nonstellar", f("sharpen_nonstellar", BXT_SHARPEN), 2);
            if lp {
                a.push("--lp".into());
            }
        }
        "sxt" => {
            let overlap = f("overlap", 0.2);
            if (overlap - 0.2).abs() > 0.005 {
                num(&mut a, "--overlap", overlap, 2);
            }
        }
        _ => {
            let mode = p.get("mode").and_then(Value::as_str).unwrap_or("simple");
            let bands: &[(&str, &str)] = match mode {
                "ic" => &[("--denoise-intensity", "denoise_intensity"), ("--denoise-color", "denoise_color")],
                "freq" => &[("--denoise-high-freq", "high_freq"), ("--denoise-low-freq", "low_freq")],
                "icfreq" => &[
                    ("--denoise-intensity-high-freq", "intensity_high_freq"),
                    ("--denoise-intensity-low-freq", "intensity_low_freq"),
                    ("--denoise-color-high-freq", "color_high_freq"),
                    ("--denoise-color-low-freq", "color_low_freq"),
                ],
                _ => &[("--denoise", "denoise")],
            };
            for (flag, key) in bands {
                num(&mut a, flag, f(key, NXT_DENOISE), 2);
            }
            let fs = f("frequency_scale", 5.0);
            if matches!(mode, "freq" | "icfreq") && (fs - 5.0).abs() > 0.05 {
                num(&mut a, "--frequency-scale", fs, 1);
            }
            let it = f("iterations", 2.0);
            if (it - 2.0).abs() > 0.05 {
                num(&mut a, "--iterations", it, 0);
            }
        }
    }
    a
}

/// The lunar / planetary mode of BXT when the schema of the CLI offers one.
fn lp_mode(schema: &Value) -> Option<String> {
    schema.get("modes").and_then(Value::as_array)?.iter().find_map(|m| {
        let name = m.get("name").and_then(Value::as_str)?;
        let low = format!("{name} {}", m.get("label").and_then(Value::as_str).unwrap_or_default()).to_ascii_lowercase();
        (low.contains("lunar") || low.contains("planet")).then(|| name.to_string())
    })
}

/// The imageless calls of the engine dialog: probe (`--help` + `--json` like
/// `_probe_version`), `--device` list, models download, `update --install`, license
/// activation and status (one product panel each, as `_LicensePanel`).
/// What the CLI supports, read from `--help`, `--json` and `bxt --help`, kept in the preferences
/// of this session so every run writes the options this CLI understands.
fn probe(e: &mut Engine, exe: &str) -> Result<(Vec<String>, Value)> {
    let mut messages: Vec<String> = Vec::new();
    let mut data = json!({});
    let (code, lines) = spawn_capture(exe, &["--no-banner".into(), "--help".into()], Path::new("."), PROBE_TIMEOUT)?;
    let text = lines.join("\n");
    if code != 0 && text.trim().is_empty() {
        return Err(Error::param("rcastro", format!("{exe} did not answer --help (exit code {code}): is it the RCAstro command line?")));
    }
    let uses_device = text.contains("--device") || !text.contains("--engine");
    data["uses_device_flag"] = json!(uses_device);
    let version = lines.iter().find_map(|l| {
        let low = l.to_lowercase();
        (low.contains("version") && low.chars().any(|c| c.is_ascii_digit())).then(|| l.trim().to_string())
    });
    let triplet: Vec<u64> = version
        .as_deref()
        .map(|v| v.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).take(3).filter_map(|s| s.parse().ok()).collect())
        .unwrap_or_default();
    // Without a readable version the CLI is taken as current.
    let at_least = |v: [u64; 3]| triplet.len() != 3 || triplet.as_slice() >= v.as_slice();
    data["supports_ml_version"] = json!(at_least([0, 9, 8]));
    data["uses_nonstellar_psf_flag"] = json!(at_least([1, 0, 0]));
    if let Some(v) = &version {
        messages.push(format!("RCAstro: {v}"));
    }
    let (code, jlines) = spawn_capture(exe, &["--no-banner".into(), "--json".into()], Path::new("."), PROBE_TIMEOUT)?;
    let mut schema_version = 0;
    if code == 0 {
        let text = jlines.join("\n");
        if let Some(i) = text.find('{')
            && let Ok(j) = serde_json::from_str::<Value>(&text[i..])
        {
            schema_version = j.get("schemaVersion").and_then(Value::as_i64).unwrap_or(0);
            if let Some(v) = j.get("cliVersion").and_then(Value::as_str) {
                messages.push(format!("RCAstro CLI {v}"));
            }
            if let Some(products) = j.get("products").and_then(Value::as_array) {
                for key in ["bxt", "nxt"] {
                    let vers: Vec<String> = products
                        .iter()
                        .filter(|x| x.get("key").and_then(Value::as_str) == Some(key))
                        .flat_map(|x| x.get("mlVersions").and_then(Value::as_array).cloned().unwrap_or_default())
                        .filter_map(|v| v.as_str().map(str::to_owned).or_else(|| v.as_f64().map(|f| format!("{f}"))))
                        .map(|s| s.trim_end_matches(".0").to_owned())
                        .collect();
                    if !vers.is_empty() {
                        messages.push(format!("{key} ML versions: {}", vers.join(", ")));
                        data[format!("{key}_ml_versions")] = json!(vers);
                    }
                }
            }
        }
    }
    data["schema_version"] = json!(schema_version);
    // `--lp` is in the help of `bxt`, not in the global one.
    let (_, bxt) = spawn_capture(exe, &["--no-banner".into(), "bxt".into(), "--help".into()], Path::new("."), PROBE_TIMEOUT)?;
    let bxt = bxt.join("\n");
    data["bxt_lp_supported"] = json!(bxt.contains("--lp") || bxt.contains("--lunar-planetary"));
    if bxt.contains("nonstellar-radius") && !bxt.contains("nonstellar-diameter") {
        data["uses_nonstellar_psf_flag"] = json!(false);
    }
    messages.push(format!(
        "Device option {}, nonstellar PSF options {}, model choice {}.",
        if uses_device { "--device" } else { "--engine" },
        if data["uses_nonstellar_psf_flag"] == json!(true) { "of 1.0.0" } else { "before 1.0.0" },
        if data["supports_ml_version"] == json!(true) { "available" } else { "not available" },
    ));
    for key in ["uses_device_flag", "supports_ml_version", "uses_nonstellar_psf_flag", "bxt_lp_supported", "schema_version"] {
        e.prefs.insert(format!("rcastro.{key}"), data[key].to_string());
    }
    e.prefs.insert("rcastro.probed_exe".into(), exe.to_string());
    Ok((messages, data))
}

/// The [`probe`] once per executable and session, before the first call that depends on it.
fn ensure_probed(e: &mut Engine, exe: &str, messages: &mut Vec<String>) {
    if e.prefs.get("rcastro.probed_exe").map(String::as_str) == Some(exe) {
        return;
    }
    if let Err(err) = probe(e, exe) {
        messages.push(format!("RCAstro could not be probed ({err}); the options of the current CLI are used."));
    }
}

/// The error of a failed run: the license for exit code 77, the model or the end of the log
/// otherwise.
fn failure(label: &str, product: &str, code: i32, lines: &[String]) -> Error {
    let mut tail: Vec<&str> = lines.iter().rev().filter(|l| !l.trim().is_empty()).take(8).map(String::as_str).collect();
    tail.reverse();
    let low = tail.join("\n").to_lowercase();
    let reason = if code == EXIT_NOT_LICENSED || (low.contains("licen") && (low.contains("not ") || low.contains("expired"))) {
        format!("{label} is not activated on this computer. {ACTIVATE_HINT}")
    } else if low.contains("model") && (low.contains("download") || low.contains("missing") || low.contains("not found")) {
        format!(
            "{label} could not use its AI model: download the models (Settings > RCAstro > Download All Models, or rcastro -download_models)."
        )
    } else {
        format!("{label} failed (exit code {code}). Check the license with rcastro -status -product={product}.")
    };
    Error::param("rcastro", format!("{reason}\nLast lines of RCAstro:\n{}", tail.join("\n")))
}

fn exec_management(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let exe = exe_path(e)?;
    let mut messages: Vec<String> = Vec::new();

    if p.get("probe").and_then(Value::as_bool).unwrap_or(false) {
        let (messages, data) = probe(e, &exe)?;
        return Ok(Outcome { messages, data: Some(data) });
    }

    if p.get("list_devices").and_then(Value::as_bool).unwrap_or(false) {
        ensure_probed(e, &exe, &mut messages);
        let flag = if pref_bool(e, "rcastro.uses_device_flag", true) { "--device" } else { "--engine" };
        let (code, mut lines) = spawn_capture(&exe, &["--no-banner".to_string(), flag.to_string()], Path::new("."), PROBE_TIMEOUT)?;
        messages.push(format!("RCAstro device list exit code {code}"));
        messages.append(&mut lines);
        return Ok(Outcome { messages, data: None });
    }

    if p.get("download_models").and_then(Value::as_bool).unwrap_or(false) {
        messages.push("Downloading RCAstro models for the activated products...".into());
        let mut args = vec!["--no-banner".into(), "download-models".into()];
        args.extend(host_args(e));
        let (code, mut lines) = spawn_capture(&exe, &args, Path::new("."), RUN_TIMEOUT)?;
        messages.append(&mut lines);
        if code != 0 {
            return Err(Error::param("rcastro", format!("The download of the RCAstro models failed (exit code {code}): see the Console.")));
        }
        messages.push("The RCAstro models are downloaded.".into());
        return Ok(Outcome { messages, data: Some(json!({ "exit": code })) });
    }

    if p.get("upgrade").and_then(Value::as_bool).unwrap_or(false) {
        messages.push("Upgrading the RCAstro CLI...".into());
        let mut args = vec!["update".into(), "--install".into()];
        args.extend(host_args(e));
        let cwd = Path::new(&exe).parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        let (code, mut lines) = spawn_capture(&exe, &args, &cwd, RUN_TIMEOUT)?;
        messages.push(format!("Upgrade exit code {code}"));
        messages.append(&mut lines);
        return Ok(Outcome { messages, data: Some(json!({ "exit": code })) });
    }

    // The license status of one product; the activation is the CLI's own, so no credential passes
    // through AstroT.
    let product = product_of(p)?;
    let mut args = vec!["--no-banner".into(), product.to_string(), "--license".into()];
    args.extend(host_args(e));
    let label = match product {
        "bxt" => "BlurXTerminator",
        "sxt" => "StarXTerminator",
        _ => "NoiseXTerminator",
    };
    messages.push(format!("{label} license status..."));
    let (code, lines) = spawn_capture(&exe, &args, Path::new("."), PROBE_TIMEOUT)?;
    // the engine strips the ASCII art banner (lines starting with / _ \ |) from the status text.
    let cleaned: Vec<String> = lines
        .into_iter()
        .filter(|l| {
            let t = l.trim_start();
            !(t.is_empty() || matches!(t.chars().next(), Some('/' | '_' | '\\' | '|')))
        })
        .collect();
    messages.extend(cleaned.clone());
    if code == EXIT_NOT_LICENSED {
        messages.push(format!("{label} is not activated on this computer. {ACTIVATE_HINT}"));
    } else if code != 0 {
        messages.push(format!("exit code {code}"));
    }
    Ok(Outcome { messages, data: Some(json!({ "product": product, "exit": code })) })
}

// ----------------------------------------------------------------- processing

/// The staging of the engine `RCAstroDialog._run_product`: 32-bit float TIFF, RGB replicated
/// from mono, clipped to 0..1, named `input.tif` in the scratch directory.
fn stage_input(dir: &TempDir, img: &Image) -> Result<PathBuf> {
    let (w, h, oc) = (img.width(), img.height(), img.channels());
    let inter = img.to_interleaved();
    let mut rgb: Vec<f32> = match oc {
        1 => {
            let mut out = Vec::with_capacity(w * h * 3);
            for v in inter {
                out.extend([v, v, v]);
            }
            out
        }
        3 => inter,
        c => return Err(Error::param("rcastro", format!("Unsupported channel count {c} for the RCAstro tools."))),
    };
    crate::parx::each_mut(&mut (rgb)[..], |v| {
        *v = v.clamp(0.0, 1.0);
    });
    let input = dir.0.join("input.tif");
    astrot_io::save(&input, &Image::from_interleaved(w, h, 3, &rgb)?, &astrot_io::SaveOptions::default())?;
    Ok(input)
}

/// the engine `_compute_stars`: the stars-only image of SXT from (original, starless), with the
/// optional unscreen that inverts the screen recombination, `T = (O - S) / max(1 - S, 1e-6)`,
/// clipped to 0..1 like every colour plane of the result.
fn compute_stars(original: &[f32], starless: &[f32], unscreen: bool) -> Vec<f32> {
    original
        .iter()
        .zip(starless)
        .map(|(o, s)| {
            let o = o.clamp(0.0, 1.0);
            let s = s.clamp(0.0, 1.0);
            if unscreen { ((o - s) / (1.0 - s).max(1e-6)).clamp(0.0, 1.0) } else { (o - s).clamp(0.0, 1.0) }
        })
        .collect()
}

/// Whether the parameters ask for one of the calls that need no image (probe, devices, models,
/// upgrade, license status) instead of processing the current image.
pub(crate) fn is_management(p: &Value) -> bool {
    ["probe", "list_devices", "download_models", "upgrade", "status"].iter().any(|k| p.get(*k).and_then(Value::as_bool).unwrap_or(false))
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    if is_management(p) {
        return exec_management(e, p);
    }

    let exe = exe_path(e)?;
    let product = product_of(p)?;
    // the device of the window, else the one of the Settings
    let engine_name = match p.get("engine").and_then(Value::as_str).map(str::trim) {
        Some(d) if !d.is_empty() && d != "auto" => d.to_string(),
        _ => pref_value(e, "rcastro.engine").map(|d| d.trim().to_string()).filter(|d| !d.is_empty()).unwrap_or_else(|| "auto".into()),
    };
    let label = match product {
        "bxt" => "BlurXTerminator",
        "sxt" => "StarXTerminator",
        _ => "NoiseXTerminator",
    };
    let mut messages: Vec<String> = Vec::new();
    let dir = TempDir::new("run")?;
    let (w, h, oc, original_inter, input) = {
        let src = e.image()?;
        (src.width(), src.height(), src.channels(), src.to_interleaved(), stage_input(&dir, src)?)
    };
    let output = dir.0.join(format!("input-{product}.tif"));
    ensure_probed(e, &exe, &mut messages);

    // The options of the window: from the schema the CLI describes for the chosen model, else
    // with the long flags of its help.
    let chosen = p.get("ml_version").and_then(Value::as_str).filter(|s| !s.trim().is_empty());
    let ml = format_ml_version(chosen);
    let lp_wanted = product == "bxt" && p.get("lp").and_then(Value::as_bool).unwrap_or(false);
    let no_lp = || Error::param("rcastro", "this RCAstro has no lunar / planetary mode for BlurXTerminator (CLI 2.6.6 or newer)");
    let panel_args = match product_schema(e, &exe, product, &ml) {
        Some(schema) => {
            let (values, mode) = schema_values(product, p);
            let lp = if lp_wanted { Some(lp_mode(&schema).ok_or_else(no_lp)?) } else { None };
            build_command_args(&values, &schema, lp.as_deref().or(mode))
        }
        None => {
            if lp_wanted && !pref_bool(e, "rcastro.bxt_lp_supported", true) {
                return Err(no_lp());
            }
            long_flag_args(product, p, pref_bool(e, "rcastro.uses_nonstellar_psf_flag", true))
        }
    };
    let device_flag = if pref_bool(e, "rcastro.uses_device_flag", true) { "--device" } else { "--engine" };
    let mut args = vec!["--no-banner".to_string(), product.to_string()];
    args.extend(host_args(e));
    args.extend(["-o".to_string(), output.to_string_lossy().into_owned()]);
    if p.get("overwrite").and_then(Value::as_bool).unwrap_or(true) {
        args.push("--overwrite".into());
    }
    // Latest is the CLI's own choice: the option only for a model picked in the window.
    if ml != "0" {
        if !pref_bool(e, "rcastro.supports_ml_version", true) {
            return Err(Error::param(
                "rcastro",
                "this RCAstro cannot choose the model version (CLI 0.9.8 or newer): leave the model on Latest",
            ));
        }
        args.extend(["--ml-version".to_string(), ml.clone()]);
    }
    args.extend([device_flag.to_string(), engine_name, "--depth".to_string(), "32F".to_string()]);
    args.extend(panel_args);
    args.push(input.to_string_lossy().into_owned());

    messages.push(format!("Running {label}..."));
    let program = Path::new(&exe).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    messages.push(format!("Command: {program} {}", args.join(" ")));
    let (code, lines) = spawn_capture(&exe, &args, &dir.0, RUN_TIMEOUT)?;
    if code != 0 {
        return Err(failure(label, product, code, &lines));
    }
    if !output.is_file() {
        return Err(Error::param("rcastro", format!("{label} finished but wrote no output image ({}).", output.display())));
    }

    let mut out_img = astrot_io::load(&output)?;
    if out_img.channels() == 3 && oc == 1 {
        out_img = Image::from_interleaved(w, h, 1, &astrot_ops::ai_tools::rgb_to_mono(&out_img.to_interleaved()))?;
    }
    if out_img.width() != w || out_img.height() != h {
        return Err(Error::param(
            "rcastro",
            format!("{label} output has unexpected dimensions {}x{}, expected {w}x{h}.", out_img.width(), out_img.height()),
        ));
    }
    let out_data = out_img.to_interleaved();

    // The stars-only image of SXT, derived from the original and the starless result and opened
    // as a new image beside it (`<name>_stars`).
    let mut data = json!({ "product": product, "channels": oc });
    if product == "sxt" && p.get("stars").and_then(Value::as_bool).unwrap_or(false) {
        let unscreen = p.get("unscreen").and_then(Value::as_bool).unwrap_or(false);
        // For a mono source the RGB result was already re-mixed to mono above, so the two
        // interleaved buffers line up one to one either way.
        let star_inter = compute_stars(&original_inter, &out_data, unscreen);
        let star_img = Image::from_interleaved(w, h, oc, &star_inter)?;
        e.extra_views.push(("_stars".into(), star_img));
        data["stars"] = json!(true);
    }

    let img = e.image_mut()?;
    img.replace_data(w, h, oc, Image::from_interleaved(out_img.width(), out_img.height(), out_img.channels(), &out_data)?.into_data())?;
    messages.push(format!("{label} done."));
    Ok(Outcome { messages, data: Some(data) })
}

// ----------------------------------------------------------------- registration

pub(crate) fn specs() -> Vec<CommandSpec> {
    macro_rules! s {
        ($name:literal, $usage:expr, $summary:literal, $needs_image:literal, $parse:expr, $exec:expr $(,)?) => {
            CommandSpec {
                name: $name,
                aliases: &["blurxterminator", "starxterminator", "noisexterminator", "rc-astro", "rc_astro"],
                usage: $usage,
                summary: $summary,
                origins: &[Origin::Toolkit],
                needs_image: $needs_image,
                records_history: true,
                parse: $parse,
                exec: $exec,
                params: &[],
            }
        };
    }
    vec![s!(
        "rcastro",
        USAGE,
        "RCAstro: BlurX/StarX/NoiseXTerminator through the external RCAstro CLI, with license status, model download and CLI upgrade",
        false,
        parse,
        exec,
    )]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_rejects_unknown_product() {
        let args = vec!["-product=odx".into()];
        assert!(parse(&args).is_err());
    }

    #[test]
    fn parse_defaults_and_positionals() {
        let p = parse(&[]).expect("parse");
        assert_eq!(p["product"], json!("bxt"));
        assert_eq!(p["engine"], json!("auto"));
        assert_eq!(p["overlap"], json!(0.2));
        assert!(p["auto_nsr"].as_bool().unwrap());
        assert!(parse(&["extra.tif".into()]).is_err());
    }

    /// The options of every product and mode are the ones the engine's RCAstro scripts build from
    /// the same values (`build_command_args`, run on the built-in schemas to make this table).
    #[test]
    fn the_options_are_the_ones_of_the_siril_scripts() {
        let (values, mode) = schema_values("bxt", &json!({ "product": "bxt" }));
        assert_eq!(
            build_command_args(&values, &builtin_schema("bxt"), mode),
            vec!["--overlap", "0.20", "--ss", "0.50", "--ash", "0.00", "--ansp", "--sn", "0.50"],
            "bxt_default"
        );
        let (values, mode) = schema_values(
            "bxt",
            &json!({ "product": "bxt", "overlap": 0.25, "sharpen_stars": 0.45, "adjust_star_halos": -0.2, "auto_nsr": false, "nonstellar_psf": 2.5, "sharpen_nonstellar": 0.3 }),
        );
        assert_eq!(
            build_command_args(&values, &builtin_schema("bxt"), mode),
            vec!["--overlap", "0.25", "--ss", "0.45", "--ash", "-0.20", "--nsd", "2.5", "--ansp=false", "--sn", "0.30"],
            "bxt_manual_psf"
        );
        let (values, mode) = schema_values(
            "bxt",
            &json!({ "product": "bxt", "correct_only": true, "adjust_star_halos": 0.1, "auto_nsr": false, "nonstellar_psf": 3.0 }),
        );
        assert_eq!(
            build_command_args(&values, &builtin_schema("bxt"), mode),
            vec!["--correct-only", "--overlap", "0.20"],
            "bxt_correct_only"
        );
        let (values, mode) = schema_values("sxt", &json!({ "product": "sxt" }));
        assert_eq!(
            build_command_args(&values, &builtin_schema("sxt"), mode),
            vec!["--overlap", "0.20", "--difference=false"],
            "sxt_default"
        );
        let (values, mode) = schema_values("nxt", &json!({ "mode": "simple", "denoise": 0.7, "iterations": 2.0 }));
        assert_eq!(
            build_command_args(&values, &builtin_schema("nxt"), mode),
            vec!["--overlap", "0.20", "--dn", "0.70", "--it", "2"],
            "nxt_simple"
        );
        let (values, mode) =
            schema_values("nxt", &json!({ "mode": "ic", "denoise_intensity": 0.7, "denoise_color": 0.3, "iterations": 2.0 }));
        assert_eq!(
            build_command_args(&values, &builtin_schema("nxt"), mode),
            vec!["--overlap", "0.20", "--di", "0.70", "--dc", "0.30", "--it", "2"],
            "nxt_ic"
        );
        let (values, mode) =
            schema_values("nxt", &json!({ "mode": "freq", "high_freq": 0.1, "low_freq": 0.2, "frequency_scale": 12.0, "iterations": 3.0 }));
        assert_eq!(
            build_command_args(&values, &builtin_schema("nxt"), mode),
            vec!["--overlap", "0.20", "--dhf", "0.10", "--dlf", "0.20", "--fs", "12.0", "--it", "3"],
            "nxt_freq"
        );
        let (values, mode) = schema_values(
            "nxt",
            &json!({ "mode": "icfreq", "intensity_high_freq": 0.3, "intensity_low_freq": 0.4, "color_high_freq": 0.5, "color_low_freq": 0.6, "frequency_scale": 8.0 }),
        );
        assert_eq!(
            build_command_args(&values, &builtin_schema("nxt"), mode),
            vec!["--overlap", "0.20", "--dihf", "0.30", "--dilf", "0.40", "--dchf", "0.50", "--dclf", "0.60", "--fs", "8.0", "--it", "2"],
            "nxt_icfreq"
        );
    }

    /// The conditions of the schema read as the engine's `eval_condition` reads them.
    #[test]
    fn conditions_read_as_in_the_siril_scripts() {
        let state: std::collections::HashMap<String, bool> = [("a".to_string(), true), ("b".to_string(), false)].into_iter().collect();
        assert!(eval_condition("a", &state), "a");
        assert!(!eval_condition("!a", &state), "!a");
        assert!(!eval_condition("a && b", &state), "a && b");
        assert!(eval_condition("a || b", &state), "a || b");
        assert!(eval_condition("!(a && b)", &state), "!(a && b)");
        assert!(eval_condition("(a", &state), "(a");
        assert!(!eval_condition("c", &state), "c");
        assert!(eval_condition("", &state), "");
        assert!(eval_condition("a && !b || b", &state), "a && !b || b");
    }

    #[test]
    fn ml_versions_are_written_as_rc_astro_reads_them() {
        assert_eq!(format_ml_version(Some("3")), "3");
        assert_eq!(format_ml_version(Some("3.0")), "3");
        assert_eq!(format_ml_version(Some("3.1")), "3.1");
        assert_eq!(format_ml_version(None), "0");
        assert_eq!(format_ml_version(Some("latest")), "0");
    }

    #[test]
    fn stars_math_matches_the_reference() {
        let original = vec![0.8f32, 0.5, 0.2];
        let starless = vec![0.3f32, 0.5, 0.4];
        let stars = compute_stars(&original, &starless, false);
        assert!((stars[0] - 0.5).abs() < 1e-5);
        assert_eq!(stars[1], 0.0);
        assert_eq!(stars[2], 0.0); // clipped, like every result plane
        let unscreened = compute_stars(&original, &starless, true);
        assert!((unscreened[0] - (0.8f32 - 0.3) / (1.0 - 0.3)).abs() < 1e-5);
        assert_eq!(unscreened[2], 0.0);
        // The floored denominator on saturated starless pixels.
        let clamped = compute_stars(&[1.0], &[1.0], true);
        assert_eq!(clamped[0], 0.0);
    }

    #[test]
    fn management_modes_do_not_need_an_image() {
        let p = parse(&["-status".into(), "-product=sxt".into()]).expect("parse");
        assert!(p["status"].as_bool().unwrap());
        assert!(is_management(&p));
        assert!(!is_management(&parse(&[]).expect("parse")));
    }

    /// From the console the tools work on the current image; the management calls need none.
    #[test]
    fn the_console_binds_the_current_image() {
        let e = crate::Engine::new();
        assert!(e.works_on_image("rcastro", &parse(&[]).expect("parse")));
        assert!(e.works_on_image("blurxterminator", &parse(&["-product=nxt".into()]).expect("parse")));
        for m in ["-status", "-probe", "-list_devices", "-download_models", "-upgrade"] {
            assert!(!e.works_on_image("rcastro", &parse(&[m.into()]).expect("parse")), "{m}");
        }
    }

    /// The licenses are the CLI's own: AstroT takes no credential, not even on its command line,
    /// and the refusal does not repeat it.
    #[test]
    fn credentials_are_refused() {
        for line in ["-email=a@b.c", "-key=K123", "-email=a@b.c -key=K123 -product=sxt"] {
            let args: Vec<String> = line.split(' ').map(String::from).collect();
            let err = parse(&args).expect_err(line).to_string();
            assert!(err.contains("rc-astro license") && !err.contains("a@b.c") && !err.contains("K123"), "{err}");
        }
    }

    /// The command line sharpens and denoises as the CLI does by default, not at zero.
    #[test]
    fn the_defaults_are_the_ones_of_the_cli() {
        let p = parse(&[]).expect("parse");
        assert_eq!(p["sharpen_stars"], json!(BXT_SHARPEN));
        assert_eq!(p["sharpen_nonstellar"], json!(BXT_SHARPEN));
        assert_eq!(long_flag_args("bxt", &p, true), vec!["--sharpen-stars", "0.50", "--sharpen-nonstellar", "0.50"]);
        let p = parse(&["-product=nxt".into()]).expect("parse");
        assert_eq!(long_flag_args("nxt", &p, true), vec!["--denoise", "0.90"]);
        let p = parse(&["-product=nxt".into(), "-mode=freq".into(), "-high_freq=0.4".into()]).expect("parse");
        assert_eq!(long_flag_args("nxt", &p, true), vec!["--denoise-high-freq", "0.40", "--denoise-low-freq", "0.90"]);
        let (values, mode) = schema_values("nxt", &parse(&["-product=nxt".into()]).expect("parse"));
        assert_eq!(build_command_args(&values, &builtin_schema("nxt"), mode), vec!["--overlap", "0.20", "--dn", "0.90", "--it", "2"]);
    }

    /// The nonstellar PSF options under the names of each CLI generation (renamed in 1.0.0).
    #[test]
    fn the_psf_options_follow_the_cli_version() {
        let p = json!({ "auto_nsr": false, "nonstellar_psf": 3.0, "sharpen_stars": 0.4, "sharpen_nonstellar": 0.6 });
        assert_eq!(
            long_flag_args("bxt", &p, true),
            vec!["--sharpen-stars", "0.40", "--no-auto-nonstellar-psf", "--nonstellar-diameter", "3.0", "--sharpen-nonstellar", "0.60"]
        );
        assert_eq!(
            long_flag_args("bxt", &p, false),
            vec!["--sharpen-stars", "0.40", "--no-auto-nonstellar-radius", "--nonstellar-radius", "3.0", "--sharpen-nonstellar", "0.60"]
        );
        assert_eq!(long_flag_args("bxt", &json!({ "correct_only": true, "sharpen_stars": 0.4 }), true), vec!["--correct-only"]);
        let lp = long_flag_args("bxt", &json!({ "lp": true }), true);
        assert_eq!(lp, vec!["--no-auto-nonstellar-psf", "--nonstellar-diameter", "2.0", "--sharpen-nonstellar", "0.50", "--lp"]);
    }

    #[test]
    fn a_failure_names_the_license_or_the_model() {
        let err = failure("StarXTerminator", "sxt", EXIT_NOT_LICENSED, &["Error".into()]).to_string();
        assert!(err.contains("not activated"), "{err}");
        let err = failure("BlurXTerminator", "bxt", 1, &["ML model not found, download it".into()]).to_string();
        assert!(err.contains("Download All Models"), "{err}");
        let err = failure("NoiseXTerminator", "nxt", 2, &["boom".into()]).to_string();
        assert!(err.contains("exit code 2") && err.contains("boom"), "{err}");
    }
}
