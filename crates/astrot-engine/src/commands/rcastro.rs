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
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if Instant::now() > deadline {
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
    if !matches!(mode, "simple" | "ic" | "freq") {
        return Err(words::usage_err(USAGE));
    }
    Ok(p)
}

const USAGE: &str = "rcastro -product=bxt|sxt|nxt [-engine=auto|gpu|cpu|gpuN] [bxt: -correct_only -sharpen_stars=v -adjust_star_halos=v -manual_nsr -nonstellar_psf=v -sharpen_nonstellar=v -lp] [sxt: -nostars -unscreen -overlap=v] [nxt: -mode=simple|ic|freq -denoise=v -denoise_intensity=v -denoise_color=v -high_freq=v -low_freq=v -intensity_high_freq=v -intensity_low_freq=v -color_high_freq=v -color_low_freq=v -frequency_scale=v -iterations=v] [-ml_version=v] [-nooverwrite] | rcastro -probe | -list_devices | -download_models | -upgrade | -status -product=... | -email=e -key=k -product=...";

// ----------------------------------------------------------------- argument building

/// the engine `_BXTPanel.build_args`, with the same pins: `--correct-only` emits the single flag,
/// lunar/planetary mode skips the star sliders and always passes a manual nonstellar PSF
/// (2.0 when the slider was left at 0), and the exact flag names depend on the probed CLI
/// generation (`uses_nonstellar_psf_flag`).
fn bxt_args(p: &Value, uses_psf_flags: bool) -> Vec<String> {
    let no_auto = if uses_psf_flags { "--no-auto-nonstellar-psf" } else { "--no-auto-nonstellar-radius" };
    let nsr_flag = if uses_psf_flags { "--nonstellar-diameter" } else { "--nonstellar-radius" };
    let b = |k| p.get(k).and_then(Value::as_bool).unwrap_or(false);
    let f = |k, d| p.get(k).and_then(Value::as_f64).unwrap_or(d);
    let mut args: Vec<String> = Vec::new();
    let lp = b("lp");
    if b("correct_only") {
        args.push("--correct-only".into());
    } else if !lp {
        let ss = f("sharpen_stars", 0.0);
        if ss > 0.0 {
            args.push("--sharpen-stars".into());
            args.push(format!("{ss:.2}"));
        }
        let ash = f("adjust_star_halos", 0.0);
        if ash.abs() > 0.0 {
            args.push("--adjust-star-halos".into());
            args.push(format!("{ash:.2}"));
        }
        if !p.get("auto_nsr").and_then(Value::as_bool).unwrap_or(true) {
            // `--no-auto-nonstellar-psf --nonstellar-diameter <v>` (the engine emits the diameter
            // flag between the auto-kill switch and the value).
            args.push(no_auto.into());
            args.push(nsr_flag.to_string());
            args.push(format!("{:.1}", f("nonstellar_psf", 0.0)));
        }
    } else {
        let mut nsr = f("nonstellar_psf", 0.0);
        if nsr <= 0.0 {
            nsr = 2.0;
        }
        args.push(nsr_flag.to_string());
        args.insert(args.len() - 1, no_auto.into());
        args.push(format!("{nsr:.1}"));
    }
    if !b("correct_only") {
        let sn = f("sharpen_nonstellar", 0.0);
        if sn > 0.0 {
            args.push("--sharpen-nonstellar".into());
            args.push(format!("{sn:.2}"));
        }
    }
    if let Some(v) = p.get("ml_version").and_then(Value::as_str) {
        args.push("--ml-version".into());
        args.push(v.to_string());
    }
    if lp {
        args.push("--lp".into());
    }
    args
}

/// the engine `_SXTPanel.build_args`: only the non-default overlap goes to the CLI; the
/// stars-only and unscreen outputs are derived from (original, starless) by AstroT itself,
/// the same way the engine 2.x does (`_compute_stars`) since the CLI renamed its outputs.
fn sxt_args(p: &Value) -> Vec<String> {
    let mut args = Vec::new();
    let overlap = p.get("overlap").and_then(Value::as_f64).unwrap_or(0.2);
    if (overlap - 0.2).abs() > 0.005 {
        args.push("--overlap".into());
        args.push(format!("{overlap:.2}"));
    }
    args
}

/// the engine `_NXTPanel.build_args`: the active mode's sliders (values above zero only), the
/// frequency scale when it differs from 5.0 and the iterations when they differ from 2.0.
fn nxt_args(p: &Value) -> Vec<String> {
    let f = |k| p.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let mut args: Vec<String> = Vec::new();
    let mut push = |flag: &str, v: f64| {
        if v > 0.0 {
            args.push(flag.to_string());
            args.push(format!("{v:.2}"));
        }
    };
    match p.get("mode").and_then(Value::as_str).unwrap_or("simple") {
        "ic" => {
            push("--denoise-intensity", f("denoise_intensity"));
            push("--denoise-color", f("denoise_color"));
        }
        "freq" => {
            push("--denoise-high-freq", f("high_freq"));
            push("--denoise-low-freq", f("low_freq"));
            push("--denoise-intensity-high-freq", f("intensity_high_freq"));
            push("--denoise-intensity-low-freq", f("intensity_low_freq"));
            push("--denoise-color-high-freq", f("color_high_freq"));
            push("--denoise-color-low-freq", f("color_low_freq"));
            let fs = p.get("frequency_scale").and_then(Value::as_f64).unwrap_or(5.0);
            if (fs - 5.0).abs() > 0.05 {
                args.push("--frequency-scale".into());
                args.push(format!("{fs:.1}"));
            }
        }
        _ => push("--denoise", f("denoise")),
    }
    let it = p.get("iterations").and_then(Value::as_f64).unwrap_or(2.0);
    if (it - 2.0).abs() > 0.05 {
        args.push("--iterations".into());
        args.push(format!("{it:.1}"));
    }
    if let Some(v) = p.get("ml_version").and_then(Value::as_str) {
        args.push("--ml-version".into());
        args.push(v.to_string());
    }
    args
}

// ----------------------------------------------------------------- management sub-actions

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

    // The panel arguments, then the device, the 32-bit depth and the host tag, in exactly the
    // order the engine appends them (output naming `input-<product>.tif` comes from the CLI).
    let uses_psf_flags = pref_bool(e, "rcastro.uses_nonstellar_psf_flag", true);
    let mut panel_args = match product {
        "bxt" => bxt_args(p, uses_psf_flags),
        "sxt" => sxt_args(p),
        _ => nxt_args(p),
    };
    // The ML version flags would be rejected by a CLI older than 0.9.8 (the ml support bit of
    // the probe); the panel hides them in that case, the command drops them.
    if !pref_bool(e, "rcastro.supports_ml_version", true) {
        let mut kept = Vec::with_capacity(panel_args.len());
        let mut skip = false;
        for a in panel_args {
            if a == "--ml-version" {
                skip = true;
                continue;
            }
            if skip {
                skip = false;
                continue;
            }
            kept.push(a);
        }
        panel_args = kept;
    }

    let mut args = vec!["--no-banner".into(), product.to_string(), input.to_string_lossy().into_owned()];
    args.extend(panel_args);
    let device_flag = if pref_bool(e, "rcastro.uses_device_flag", true) { "--device" } else { "--engine" };
    args.push(device_flag.to_string());
    args.push(engine_name.clone());
    args.push("--depth".into());
    args.push("32F".into());
    if p.get("overwrite").and_then(Value::as_bool).unwrap_or(true) {
        args.push("--overwrite".into());
    }
    if engine_name != "cpu" && pref_bool(e, "rcastro.high_perf_gpu", true) {
        // the engine `_prefer_high_perf_gpu` is a Windows registry write: on other platforms it is
        // a documented no-op, kept as nothing here too.
        messages.push("High-performance GPU preference honoured by the OS where supported.".into());
    }
    args.extend(host_args(e));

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

    #[test]
    fn bxt_correct_only_emits_single_flag() {
        let p = json!({ "product": "bxt", "correct_only": true, "sharpen_stars": 0.5, "ml_version": null });
        let args = bxt_args(&p, true);
        assert_eq!(args, vec!["--correct-only".to_string()]);
    }

    #[test]
    fn bxt_sliders_and_psf_flags_match_the_reference() {
        let p = json!({ "product": "bxt", "sharpen_stars": 0.45, "adjust_star_halos": -0.2, "auto_nsr": false, "nonstellar_psf": 2.5, "sharpen_nonstellar": 0.3, "ml_version": "5", "correct_only": false, "lp": false });
        let args = bxt_args(&p, true);
        assert_eq!(
            args,
            vec![
                "--sharpen-stars",
                "0.45",
                "--adjust-star-halos",
                "-0.20",
                "--no-auto-nonstellar-psf",
                "--nonstellar-diameter",
                "2.5",
                "--sharpen-nonstellar",
                "0.30",
                "--ml-version",
                "5"
            ]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>()
        );
        // The older CLI keeps the radius flags.
        let args = bxt_args(&p, false);
        assert!(args.windows(2).any(|w| w[0] == "--no-auto-nonstellar-radius"));
        assert!(args.windows(2).any(|w| w[0] == "--nonstellar-radius"));
    }

    #[test]
    fn bxt_lp_mode_pins_stars_and_forces_manual_psf() {
        let p =
            json!({ "product": "bxt", "lp": true, "sharpen_stars": 0.4, "auto_nsr": true, "nonstellar_psf": 0.0, "correct_only": false });
        let args = bxt_args(&p, true);
        assert!(!args.iter().any(|a| a == "--sharpen-stars"));
        assert!(args.windows(2).any(|w| w[0] == "--nonstellar-diameter" && w[1] == "2.0"));
        assert_eq!(args.last().unwrap(), "--lp");
    }

    #[test]
    fn sxt_overlap_only_when_non_default() {
        assert!(sxt_args(&json!({"overlap": 0.2})).is_empty());
        assert_eq!(sxt_args(&json!({"overlap": 0.35})), vec!["--overlap".to_string(), "0.35".to_string()]);
    }

    #[test]
    fn nxt_freq_mode_reaches_all_six_bands() {
        let p = json!({ "mode": "freq", "high_freq": 0.1, "low_freq": 0.2, "intensity_high_freq": 0.3, "intensity_low_freq": 0.4, "color_high_freq": 0.5, "color_low_freq": 0.6, "frequency_scale": 12.0, "iterations": 3.0 });
        let args = nxt_args(&p);
        for flag in [
            "--denoise-high-freq",
            "--denoise-low-freq",
            "--denoise-intensity-high-freq",
            "--denoise-intensity-low-freq",
            "--denoise-color-high-freq",
            "--denoise-color-low-freq",
            "--frequency-scale",
            "--iterations",
        ] {
            assert!(args.iter().any(|a| a == flag), "missing {flag}");
        }
    }

    #[test]
    fn nxt_simple_and_ic_modes() {
        let args = nxt_args(&json!({ "mode": "simple", "denoise": 0.7, "iterations": 2.0 }));
        assert_eq!(args, vec!["--denoise".to_string(), "0.70".to_string()]);
        let args =
            nxt_args(&json!({ "mode": "ic", "denoise_intensity": 0.7, "denoise_color": 0.3, "iterations": 2.0, "frequency_scale": 5.0 }));
        assert_eq!(args, vec!["--denoise-intensity".to_string(), "0.70".to_string(), "--denoise-color".to_string(), "0.30".to_string()]);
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
