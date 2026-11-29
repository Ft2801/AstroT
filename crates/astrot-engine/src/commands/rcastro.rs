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
// -----------------------------------------------------------------------------

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use astrot_core::{Error, Image, Result};
use serde_json::{Value, json};

use super::settings::pref_value;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const MINUTE: u64 = 60_000;

/// timeout for the help / license / probe calls (`subprocess.run(..., timeout=8/30)`).
const PROBE_TIMEOUT: u64 = 30_000;
/// The processing calls stream on a worker thread without a timeout in the engine; the AstroT
/// runner shares the ten minute budget of the other AI bridges (`ai_ops`).
const RUN_TIMEOUT: u64 = 10 * MINUTE;

// ----------------------------------------------------------------- shared helpers

/// `rcastro.exe_path`, the `ASTROT_RCASTRO_EXE` override, or nothing.
fn exe_path(e: &Engine) -> Result<String> {
    let from_pref = pref_value(e, "rcastro.exe_path").filter(|s| !s.trim().is_empty());
    let exe = from_pref.or_else(|| std::env::var("ASTROT_RCASTRO_EXE").ok().filter(|s| !s.trim().is_empty()));
    match exe {
        Some(x) if Path::new(&x).is_file() => Ok(x),
        Some(x) => {
            Err(Error::param("rcastro", format!("rc-astro executable not found at '{x}'. Check the Settings path (rcastro.exe_path).")))
        }
        None => Err(Error::param(
            "rcastro",
            "RC-Astro executable not configured. Set rcastro.exe_path in Settings or the ASTROT_RCASTRO_EXE environment variable.",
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
/// Standard output and error go to one log file in a scratch directory, the same merged
/// layout of the `ai_ops` runners, and the lines are returned with the exit code.
fn spawn_capture(program: &str, args: &[String], cwd: &Path, timeout_ms: u64) -> Result<(i32, Vec<String>)> {
    let log_dir = TempDir::new("log")?;
    let log = log_dir.0.join("output.log");
    let file = std::fs::File::create(&log).map_err(|e| Error::io(&log, e))?;
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(cwd).stdout(Stdio::from(file.try_clone().map_err(|e| Error::io(&log, e))?)).stderr(Stdio::from(file));
    let mut child = cmd.spawn().map_err(|e| Error::param("rcastro", format!("could not start '{program}': {e}")))?;
    // the probes keep their short limit; a run has none when the limits are removed
    let limit = Duration::from_millis(timeout_ms);
    let deadline = if timeout_ms > PROBE_TIMEOUT { crate::limits::process_limit(limit) } else { Some(limit) }.map(|d| Instant::now() + d);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if deadline.is_some_and(|d| Instant::now() > d) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::param("rcastro", format!("rc-astro timed out after {} seconds.", timeout_ms / 1000)));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(Error::io(Path::new(program), e)),
        }
    };
    let code = status.code().unwrap_or(-1);
    let lines = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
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
        "email": words::opt(args, "email").filter(|s| !s.trim().is_empty()).map(str::to_owned),
        "key": words::opt(args, "key").filter(|s| !s.trim().is_empty()).map(str::to_owned),
        // BXT panel.
        "correct_only": words::flag(args, "correct_only"),
        "sharpen_stars": opt_num(args, "sharpen_stars", 0.0)?,
        "adjust_star_halos": opt_num(args, "adjust_star_halos", 0.0)?,
        "auto_nsr": !words::flag(args, "manual_nsr"),
        "nonstellar_psf": opt_num(args, "nonstellar_psf", 0.0)?,
        "sharpen_nonstellar": opt_num(args, "sharpen_nonstellar", 0.0)?,
        "lp": words::flag(args, "lp"),
        // SXT panel.
        "stars": !words::flag(args, "nostars"),
        "unscreen": words::flag(args, "unscreen"),
        "overlap": opt_num(args, "overlap", 0.2)?,
        // NXT panel.
        "mode": words::opt(args, "mode").unwrap_or("simple").to_lowercase(),
        "denoise": opt_num(args, "denoise", 0.0)?,
        "denoise_intensity": opt_num(args, "denoise_intensity", 0.0)?,
        "denoise_color": opt_num(args, "denoise_color", 0.0)?,
        "high_freq": opt_num(args, "high_freq", 0.0)?,
        "low_freq": opt_num(args, "low_freq", 0.0)?,
        "intensity_high_freq": opt_num(args, "intensity_high_freq", 0.0)?,
        "intensity_low_freq": opt_num(args, "intensity_low_freq", 0.0)?,
        "color_high_freq": opt_num(args, "color_high_freq", 0.0)?,
        "color_low_freq": opt_num(args, "color_low_freq", 0.0)?,
        "frequency_scale": opt_num(args, "frequency_scale", 5.0)?,
        "iterations": opt_num(args, "iterations", 2.0)?,
        // BXT and NXT ML model version; empty means Latest.
        "ml_version": words::opt(args, "ml_version").filter(|s| !s.trim().is_empty()).map(str::to_owned),
    });
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(USAGE));
    }
    let mode = p.get("mode").and_then(Value::as_str).unwrap_or("simple");
    if !matches!(mode, "simple" | "ic" | "freq" | "icfreq") {
        return Err(words::usage_err(USAGE));
    }
    Ok(p)
}

const USAGE: &str = "rcastro -product=bxt|sxt|nxt [-engine=auto|gpu|cpu|gpuN] [bxt: -correct_only -sharpen_stars=v -adjust_star_halos=v -manual_nsr -nonstellar_psf=v -sharpen_nonstellar=v -lp] [sxt: -nostars -unscreen -overlap=v] [nxt: -mode=simple|ic|freq|icfreq -denoise=v -denoise_intensity=v -denoise_color=v -high_freq=v -low_freq=v -intensity_high_freq=v -intensity_low_freq=v -color_high_freq=v -color_low_freq=v -frequency_scale=v -iterations=v] [-ml_version=v] [-nooverwrite] | rcastro -probe | -list_devices | -download_models | -upgrade | -status -product=... | -email=e -key=k -product=...";

// ----------------------------------------------------------------- argument building

/// The built-in parameter schemas of Siril's RC-Astro scripts (`DEFAULT_SCHEMA` of
/// `BlurXTerminator.py`, `StarXTerminator.py`, `NoiseXTerminator.py`, schemaVersion 4): used only
/// when the CLI cannot describe itself with `<product> --json`.
const BXT_SCHEMA: &str = r#"{"schemaVersion":4,"key":"bxt","name":"RC-Astro BlurXTerminator","mlVersion":4,"parameters":[{"label":"Tile Overlap","name":"overlap","flag":"--overlap","description":"Fractional overlap between adjacent tiles","type":"float","precision":2,"default":0.2,"min":0.0,"max":0.5},{"label":"Sharpen Stars","name":"ss","flag":"--ss","description":"Amount of stellar sharpening","type":"float","precision":2,"default":0.5,"min":0.0,"max":0.7},{"label":"Adjust Star Halos","name":"ash","flag":"--ash","description":"Reduce or enlarge star halos","type":"float","precision":2,"default":0.0,"min":-0.5,"max":0.5},{"label":"PSF Diameter","name":"nsd","flag":"--nsd","description":"Manual nonstellar PSF diameter (must be 0.0 when auto-nonstellar-psf is true)","type":"float","precision":1,"default":0.0,"min":0.0,"max":8.0,"disabledIf":"ansp","disabledValue":0.0,"unit":"pixels"},{"label":"Automatic PSF","name":"ansp","flag":"--ansp","description":"Estimate the nonstellar PSF automatically from stars in the image","type":"bool","default":true},{"label":"Sharpen Nonstellar","name":"sn","flag":"--sn","description":"Amount of nonstellar sharpening","type":"float","precision":2,"default":0.5,"min":0.0,"max":1.0}],"groups":[{"name":"stellarGroup","label":"Stellar Adjustments","params":["ss","ash"]},{"name":"nonstellarGroup","label":"Nonstellar Adjustments","params":["ansp","nsd","sn"]},{"name":"optionsGroup","label":"Options","params":[],"modes":["correctOnlyMode"]},{"name":"engineGroup","label":"Engine","params":["overlap"]}],"modes":[{"flag":"--correct-only","name":"correctOnlyMode","label":"Correct Only","description":"Correct PSF aberrations without sharpening","pins":{"ansp":true,"ash":0.0,"nsd":0.0,"sn":0.0,"ss":0.0}}]}"#;
const SXT_SCHEMA: &str = r#"{"schemaVersion":4,"key":"sxt","name":"RC-Astro StarXTerminator","mlVersion":11,"parameters":[{"label":"Tile Overlap","name":"overlap","flag":"--overlap","description":"Fractional overlap between adjacent tiles","type":"float","precision":2,"default":0.2,"min":0.0,"max":0.5},{"label":"Output Difference","name":"difference","flag":"--difference","description":"Also write the difference image (original minus starless) beside the starless output","type":"bool","default":false},{"label":"Unscreen","name":"unscreen","flag":"--unscreen","description":"Unscreen the difference image; requires Output Difference","type":"bool","default":false,"disabledIf":"!difference","disabledValue":false}],"groups":[{"name":"optionsGroup","label":"Options","params":["difference","unscreen"]},{"name":"engineGroup","label":"Engine","params":["overlap"]}]}"#;
const NXT_SCHEMA: &str = r#"{"schemaVersion":4,"key":"nxt","name":"RC-Astro NoiseXTerminator","mlVersion":3,"parameters":[{"label":"Tile Overlap","name":"overlap","flag":"--overlap","description":"Fractional overlap between adjacent tiles","type":"float","precision":2,"default":0.2,"min":0.0,"max":0.5},{"label":"Denoise","name":"dn","flag":"--dn","description":"Denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"!csep && !fsep"},{"label":"Color Separation","name":"csep","guiOnly":true,"description":"Process luminance and color independently","type":"bool","default":false},{"label":"Denoise Intensity","name":"di","flag":"--di","description":"Intensity denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && !fsep"},{"label":"Denoise Color","name":"dc","flag":"--dc","description":"Chrominance denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && !fsep"},{"label":"Frequency Separation","name":"fsep","guiOnly":true,"description":"Apply denoising in a frequency-separated manner","type":"bool","default":false},{"label":"Denoise High Frequency","name":"dhf","flag":"--dhf","description":"High-frequency (small scale) denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"!csep && fsep"},{"label":"Denoise Low Frequency","name":"dlf","flag":"--dlf","description":"Low-frequency (large scale) denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"!csep && fsep"},{"label":"Denoise Intensity High Frequency","name":"dihf","flag":"--dihf","description":"High-frequency (small scale) intensity denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && fsep"},{"label":"Denoise Intensity Low Frequency","name":"dilf","flag":"--dilf","description":"Low-frequency (large scale) intensity denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && fsep"},{"label":"Denoise Color High Frequency","name":"dchf","flag":"--dchf","description":"High-frequency (small scale) color denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && fsep"},{"label":"Denoise Color Low Frequency","name":"dclf","flag":"--dclf","description":"Low-frequency (large scale) color denoise strength","type":"float","precision":2,"default":0.0,"min":0.0,"max":1.0,"visibleIf":"csep && fsep"},{"label":"Frequency Scale","name":"fs","flag":"--fs","description":"Pixel scale of the low/high frequency transition band","type":"float","precision":1,"default":5.0,"min":1.0,"max":100.0,"logarithmic":true,"visibleIf":"fsep","unit":"pixels"},{"label":"Iterations","name":"it","flag":"--it","description":"Number of denoising iterations to perform","type":"int","default":2,"min":1,"max":5}],"groups":[{"name":"optionsGroup","label":"Options","params":["csep","fsep"]},{"name":"denoiseGroup","label":"Denoise","params":["dn","di","dc","dhf","dlf","dihf","dilf","dchf","dclf","fs"]},{"name":"engineGroup","label":"Engine","params":["it","overlap"]}]}"#;

/// The built-in schema of `product`.
fn builtin_schema(product: &str) -> Value {
    let text = match product {
        "bxt" => BXT_SCHEMA,
        "sxt" => SXT_SCHEMA,
        _ => NXT_SCHEMA,
    };
    serde_json::from_str::<Value>(text).unwrap_or_else(|_| json!({}))
}

/// The schema of `product`: the one the CLI describes for the chosen model (`<product> --host
/// --ml-version N --json`, Siril's `fetch_schema`), or the built-in one.
fn product_schema(e: &Engine, exe: &str, product: &str, ml_version: &str, messages: &mut Vec<String>) -> Value {
    let mut args = vec![product.to_string()];
    args.extend(host_args(e));
    args.extend(["--ml-version".to_string(), ml_version.to_string(), "--json".to_string()]);
    let live = spawn_capture(exe, &args, Path::new("."), PROBE_TIMEOUT).ok().and_then(|(_, lines)| {
        let text = lines.join("\n");
        let i = text.find('{')?;
        let v: Value = serde_json::from_str(&text[i..]).ok()?;
        (v.get("key").and_then(Value::as_str) == Some(product) || v.get("parameters").is_some()).then_some(v)
    });
    match live {
        Some(v) => v,
        None => {
            messages.push(format!("Could not read the {product} parameter schema; using built-in defaults."));
            builtin_schema(product)
        }
    }
}

/// Siril's `format_ml_version`: a whole number as an integer, a fractional one with its decimal;
/// anything else is `0` (the latest model).
fn format_ml_version(v: Option<&str>) -> String {
    match v.and_then(|s| s.trim().parse::<f64>().ok()) {
        Some(f) if f == f.trunc() => format!("{}", f as i64),
        Some(f) => format!("{f}"),
        None => "0".into(),
    }
}

/// Siril's `truthy`: a boolean by its state, anything else true when it is a non-zero number.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => s.trim().parse::<f64>().map(|f| f != 0.0).unwrap_or(!s.is_empty()),
        Value::Null => false,
        _ => true,
    }
}

/// The recursive descent of Siril's `eval_condition`.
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

/// Siril's `eval_condition`: identifiers combined with `!`, `&&`, `||` and parentheses; an unknown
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

/// Siril's `_format_param_arg`: one parameter as CLI tokens with its verbatim flag.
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

/// Siril's `build_command_args`: an engaged mode emits its flag and pins its parameters; a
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
            v.insert("ss".into(), f("sharpen_stars", 0.5));
            v.insert("ash".into(), f("adjust_star_halos", 0.0));
            v.insert("ansp".into(), json!(b("auto_nsr", true)));
            v.insert("nsd".into(), f("nonstellar_psf", 0.0));
            v.insert("sn".into(), f("sharpen_nonstellar", 0.5));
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
                v.insert(k.into(), f(src, 0.0));
            }
            v.insert("fs".into(), f("frequency_scale", 5.0));
            v.insert("it".into(), f("iterations", 2.0));
        }
    }
    (v, mode)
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
fn exec_management(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let exe = exe_path(e)?;
    let mut messages: Vec<String> = Vec::new();
    let mut data = json!({});

    // --probe: refresh the same caches the engine keeps in QSettings.
    if p.get("probe").and_then(Value::as_bool).unwrap_or(false) {
        let (code, lines) = spawn_capture(&exe, &["--no-banner".into(), "--help".into()], Path::new("."), PROBE_TIMEOUT)?;
        messages.push(format!("rc-astro help probe exit code {code}"));
        let text = lines.join("\n");
        let mut ver: Option<String> = None;
        for l in lines.iter() {
            let low = l.to_lowercase();
            if low.contains("version") && (low.contains("build") || low.chars().any(|c| c.is_ascii_digit())) {
                ver = Some(l.trim().to_string());
                break;
            }
        }
        messages.push(format!("Device flag support: {}", text.contains("--device")));
        data["uses_device_flag"] = json!(text.contains("--device"));
        if let Some(v) = &ver {
            messages.push(format!("Version: {v}"));
            let triplet: Vec<u64> =
                v.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).take(3).filter_map(|s| s.parse().ok()).collect();
            if triplet.len() == 3 {
                data["supports_ml_version"] = json!(triplet >= vec![0, 9, 8]);
                data["uses_nonstellar_psf_flag"] = json!(triplet >= vec![1, 0, 0]);
                data["bxt_lp_supported"] = json!(triplet >= vec![2, 6, 6]);
            }
        }
        // `--no-banner --json` is what the engine reads the schemaVersion and the model lists
        // from; absence means an older CLI.
        let (code, jlines) = spawn_capture(&exe, &["--no-banner".into(), "--json".into()], Path::new("."), PROBE_TIMEOUT)?;
        if code == 0 {
            let text = jlines.join("\n");
            if let Some(i) = text.find('{') {
                if let Ok(j) = serde_json::from_str::<Value>(&text[i..]) {
                    if let Some(sv) = j.get("schemaVersion").and_then(Value::as_i64) {
                        data["schema_version"] = json!(sv);
                        messages.push(format!("schemaVersion: {sv} (host tag {})", if sv >= 6 { "enabled" } else { "disabled" }));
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
        }
        return Ok(Outcome { messages, data: Some(data) });
    }

    if p.get("list_devices").and_then(Value::as_bool).unwrap_or(false) {
        let flag = if pref_bool(e, "rcastro.uses_device_flag", true) { "--device" } else { "--engine" };
        let (code, mut lines) = spawn_capture(&exe, &[flag.to_string()], Path::new("."), PROBE_TIMEOUT)?;
        let mut out = vec![format!("rc-astro device list exit code {code}")];
        out.append(&mut lines);
        return Ok(Outcome { messages: out, data: None });
    }

    if p.get("download_models").and_then(Value::as_bool).unwrap_or(false) {
        messages.push("Downloading RC-Astro models for the activated products...".into());
        let mut args = vec!["--no-banner".into(), "download".into(), "models".into(), "--all-products".into()];
        args.extend(host_args(e));
        let (code, mut lines) = spawn_capture(&exe, &args, Path::new("."), RUN_TIMEOUT)?;
        messages.push(format!("Download exit code {code}"));
        messages.append(&mut lines);
        return Ok(Outcome { messages, data: Some(json!({ "exit": code })) });
    }

    if p.get("upgrade").and_then(Value::as_bool).unwrap_or(false) {
        messages.push("Upgrading the RC-Astro CLI...".into());
        let mut args = vec!["update".into(), "--install".into()];
        args.extend(host_args(e));
        let cwd = Path::new(&exe).parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        let (code, mut lines) = spawn_capture(&exe, &args, &cwd, RUN_TIMEOUT)?;
        messages.push(format!("Upgrade exit code {code}"));
        messages.append(&mut lines);
        return Ok(Outcome { messages, data: Some(json!({ "exit": code })) });
    }

    // License activation / status of one product panel (`_LicensePanel._run_cli`).
    let product = product_of(p)?;
    let email = p.get("email").and_then(Value::as_str);
    let key = p.get("key").and_then(Value::as_str);
    let extra: Vec<String> = match (email, key) {
        (Some(em), Some(k)) => vec!["--activate".into(), em.into(), k.into()],
        (None, None) => vec!["--license".into()],
        _ => return Err(Error::param("rcastro", "license activation needs both -email= and -key= (or neither for a status check)")),
    };
    let mut args = vec!["--no-banner".into(), product.to_string()];
    args.extend(extra);
    args.extend(host_args(e));
    let label = match product {
        "bxt" => "BlurXTerminator",
        "sxt" => "StarXTerminator",
        _ => "NoiseXTerminator",
    };
    messages.push(format!("{label} license call..."));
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
    if code != 0 {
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
        c => return Err(Error::param("rcastro", format!("Unsupported channel count {c} for the RC-Astro tools."))),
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

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let management = ["probe", "list_devices", "download_models", "upgrade", "status"]
        .iter()
        .any(|k| p.get(*k).and_then(Value::as_bool).unwrap_or(false))
        || p.get("email").and_then(Value::as_str).is_some()
        || p.get("key").and_then(Value::as_str).is_some();
    if management {
        return exec_management(e, p);
    }

    let exe = exe_path(e)?;
    let product = product_of(p)?;
    let engine_name = p.get("engine").and_then(Value::as_str).unwrap_or("auto").to_string();
    let src_img = e.image()?;
    let (w, h, oc) = (src_img.width(), src_img.height(), src_img.channels());
    let original_inter = src_img.to_interleaved();
    let mut messages: Vec<String> = Vec::new();

    let label = match product {
        "bxt" => "BlurXTerminator",
        "sxt" => "StarXTerminator",
        _ => "NoiseXTerminator",
    };

    let dir = TempDir::new("run")?;
    let input = stage_input(&dir, src_img)?;
    let output = dir.0.join(format!("input-{product}.tif"));

    // Siril's `run_bxt` / `run_sxt` / `run_nxt`: the product, the host tag, the output, the model,
    // the device and the depth, the options built from the schema, then the input.
    let ml = format_ml_version(p.get("ml_version").and_then(Value::as_str));
    let schema = product_schema(e, &exe, product, &ml, &mut messages);
    let (values, mode) = schema_values(product, p);
    let lp = if product == "bxt" && p.get("lp").and_then(Value::as_bool).unwrap_or(false) {
        match lp_mode(&schema) {
            Some(m) => Some(m),
            None => return Err(Error::param("rcastro", "this rc-astro has no lunar / planetary mode for BlurXTerminator")),
        }
    } else {
        None
    };
    let panel_args = build_command_args(&values, &schema, lp.as_deref().or(mode));
    let device_flag = if pref_bool(e, "rcastro.uses_device_flag", true) { "--device" } else { "--engine" };
    let mut args = vec![product.to_string()];
    args.extend(host_args(e));
    args.extend(["--no-banner".to_string(), "-o".to_string(), output.to_string_lossy().into_owned()]);
    if p.get("overwrite").and_then(Value::as_bool).unwrap_or(true) {
        args.push("--overwrite".into());
    }
    if pref_bool(e, "rcastro.supports_ml_version", true) {
        args.extend(["--ml-version".to_string(), ml.clone()]);
    }
    args.extend([device_flag.to_string(), engine_name.clone(), "--depth".to_string(), "32F".to_string()]);
    args.extend(panel_args);
    args.push(input.to_string_lossy().into_owned());
    if engine_name != "cpu" && pref_bool(e, "rcastro.high_perf_gpu", true) {
        // the engine `_prefer_high_perf_gpu` is a Windows registry write: on other platforms it is
        // a documented no-op, kept as nothing here too.
        messages.push("High-performance GPU preference honoured by the OS where supported.".into());
    }

    messages.push(format!("Running {label}..."));
    messages.push(format!("Command: {}", args.join(" ")));
    let (code, mut lines) = spawn_capture(&exe, &args, &dir.0, RUN_TIMEOUT)?;
    messages.append(&mut lines);
    messages.push(format!("Process finished with return code {code}."));
    if code != 0 {
        return Err(Error::param(
            "rcastro",
            format!("{label} failed (return code {code}). Tip: run 'rcastro -status -product={product}' to verify the activation."),
        ));
    }
    if !output.is_file() {
        return Err(Error::param("rcastro", format!("{label} did not produce the expected output file ({}).", output.display())));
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

    // The stars-only image of SXT, derived exactly like the engine and saved next to the input in
    // the working directory (the engine pushes it as a new document; the engine is file based, so
    // it becomes <stem>-Stars.<fits-ext> beside the source and the name goes to the log).
    let mut data = json!({ "product": product, "channels": oc });
    if product == "sxt" && p.get("stars").and_then(Value::as_bool).unwrap_or(false) {
        let unscreen = p.get("unscreen").and_then(Value::as_bool).unwrap_or(false);
        // For a mono source the RGB result was already re-mixed to mono above, so the two
        // interleaved buffers line up one to one either way.
        let star_inter = compute_stars(&original_inter, &out_data, unscreen);
        let star_img = Image::from_interleaved(w, h, oc, &star_inter)?;
        let stem =
            e.image_path.as_ref().and_then(|x| x.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "output".into());
        let name = format!("{stem}-Stars.{}", e.fits_ext);
        let path = e.resolve(&name);
        astrot_fits::write_image(&path, &star_img, astrot_core::SampleFormat::F32)?;
        messages.push(format!("Stars-only image{} written to {}", if unscreen { " (unscreened)" } else { "" }, path.display()));
        data["stars"] = json!(name);
    }

    let img = e.image_mut()?;
    img.replace_data(w, h, oc, Image::from_interleaved(out_img.width(), out_img.height(), out_img.channels(), &out_data)?.into_data())?;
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
        "RC-Astro: BlurX/StarX/NoiseXTerminator through the external rc-astro CLI, with license activation, status, model download and CLI upgrade management",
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

    /// The options of every product and mode are the ones Siril's RC-Astro scripts build from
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

    /// The conditions of the schema read as Siril's `eval_condition` reads them.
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
        let p = parse(&["-email=a@b.c".into(), "-key=K".into()]).expect("parse");
        assert_eq!(p["email"], json!("a@b.c"));
    }
}
