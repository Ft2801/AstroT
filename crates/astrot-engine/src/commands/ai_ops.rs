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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use astrot_core::cfmt::fmt_g;
use astrot_core::{Error, Image, Result};
use astrot_ops::ai_tools::{self, MtfParams};
use serde_json::{Value, json};

use super::settings::pref_value;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// One minute in milliseconds, the unit of the timeouts of the runners.
const MINUTE: u64 = 60_000;

// ----------------------------------------------------------------- shared helpers

/// A preference, or the environment variable that overrides it, or nothing.
fn tool_path(e: &Engine, pref: &str, env_var: &str) -> Option<String> {
    let from_pref = pref_value(e, pref).filter(|s| !s.trim().is_empty());
    match from_pref {
        Some(v) => Some(v),
        None => std::env::var(env_var).ok().filter(|s| !s.trim().is_empty()),
    }
}

/// The interpreter of the path when none is configured: `python` on Windows, where the
/// installers of python.org do not create a `python3`, and `python3` elsewhere.
pub(super) const DEFAULT_PYTHON: &str = if cfg!(windows) { "python" } else { "python3" };

/// Where the packages of each system put the interpreter `packaging/python/setup_python.py`
/// builds, relative to the directory of the executable, and where a development checkout keeps
/// it (`deps/python`, two levels above `target/<profile>`, three above the test binaries).
const BUNDLED_PYTHON: &[&str] = if cfg!(windows) {
    &["../python/python.exe", "python/python.exe", "../../deps/python/python.exe", "../../../deps/python/python.exe"]
} else if cfg!(target_os = "macos") {
    // The universal bundle carries one runtime per architecture; each slice of the binary
    // takes its own.
    if cfg!(target_arch = "aarch64") {
        &[
            "../Resources/python-aarch64/bin/python3",
            "../share/astrot/python/bin/python3",
            "../../deps/python/bin/python3",
            "../../../deps/python/bin/python3",
        ]
    } else {
        &[
            "../Resources/python-x86_64/bin/python3",
            "../share/astrot/python/bin/python3",
            "../../deps/python/bin/python3",
            "../../../deps/python/bin/python3",
        ]
    }
} else {
    &[
        "../share/astrot/python/bin/python3",
        "../lib/astrot/python/bin/python3",
        "../../deps/python/bin/python3",
        "../../../deps/python/bin/python3",
    ]
};

/// The interpreter AstroT ships with the AI packages, when this installation has one.
fn bundled_python() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    BUNDLED_PYTHON.iter().map(|rel| dir.join(rel)).find(|p| p.is_file())
}

/// The interpreter that runs the bridge scripts and `pyscript`: `core.python_exe`,
/// `ASTROT_PYTHON`, the interpreter shipped with AstroT (the one with numpy, tifffile, astropy
/// and ONNX Runtime, like TStar's `deps/python`), else the [`DEFAULT_PYTHON`] of the path. A
/// configured interpreter that is missing is an error and not a fall back, as in TStar.
pub(super) fn python_exe(e: &Engine) -> Result<String> {
    match tool_path(e, "core.python_exe", "ASTROT_PYTHON") {
        Some(p) if Path::new(&p).exists() => Ok(p),
        Some(p) => Err(Error::param("python", format!("The configured Python interpreter was not found.\nExpected path: {p}"))),
        None => Ok(bundled_python().map_or_else(|| DEFAULT_PYTHON.to_string(), |p| p.to_string_lossy().into_owned())),
    }
}

/// Where a bridge script of `scripts/` is looked for: `ASTROT_SCRIPTS_DIR`, the installation
/// directory and the working directory, the three places TStar searches too.
fn bridge_script(name: &str) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(d) = std::env::var("ASTROT_SCRIPTS_DIR") {
        candidates.push(PathBuf::from(d));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        // Next to the binary, then the layout of each package: `{app}\scripts` of the
        // Windows installer (the binary is in `{app}\bin`), `Contents/Resources/scripts` of
        // the macOS bundle, `share/astrot/scripts` of the Linux packages, and the `scripts`
        // of a development checkout above `target/<profile>`.
        candidates.push(dir.join("scripts"));
        candidates.push(dir.join("../scripts"));
        candidates.push(dir.join("../Resources/scripts"));
        candidates.push(dir.join("../share/astrot/scripts"));
        candidates.push(dir.join("../../scripts"));
        candidates.push(dir.join("../../../scripts"));
    }
    candidates.push(PathBuf::from("scripts"));
    candidates.into_iter().find(|d| d.join(name).is_file()).map(|d| d.join(name))
}

/// A private directory for the files exchanged with a tool, removed by [`TempDir::drop`].
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Result<Self> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        for _ in 0..32 {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("astrot-{tag}-{}-{}-{id}", std::process::id(), now_millis()));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path.canonicalize().unwrap_or(path))),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(Error::io(&path, e)),
            }
        }
        Err(Error::param("temporary directory", "Could not create a unique directory after 32 attempts."))
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn now_millis() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// Start `program` and wait for it, killing it when it runs longer than `timeout_ms`.
///
/// The standard output and the standard error are merged into one file, as the runners of TStar
/// do with `QProcess::MergedChannels`; the lines are returned so that the caller can put them
/// in the log. A poll every 100 ms is what the runners do while they look for a cancellation.
fn run_tool(program: &str, args: &[String], timeout_ms: u64, label: &str) -> Result<Vec<String>> {
    let log_dir = TempDir::new("log")?;
    let log = log_dir.path().join("output.log");
    let file = std::fs::File::create(&log).map_err(|e| Error::io(&log, e))?;
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env("PYTHONUNBUFFERED", "1")
        .stdout(Stdio::from(file.try_clone().map_err(|e| Error::io(&log, e))?))
        .stderr(Stdio::from(file));
    let mut child = cmd.spawn().map_err(|e| Error::param(label, format!("could not start '{program}': {e}")))?;
    // no deadline when the time limits of the long operations are removed (core.no_time_limits)
    let deadline = crate::limits::process_limit(Duration::from_millis(timeout_ms)).map(|d| Instant::now() + d);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if deadline.is_some_and(|d| Instant::now() > d) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::param(label, format!("{label} process timed out after {} minutes.", timeout_ms / MINUTE)));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(Error::io(Path::new(program), e)),
        }
    };
    let lines = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if !status.success() {
        let tail: String = lines.iter().rev().take(20).cloned().collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        return Err(Error::param(label, format!("{label} failed (exit code {}).\n\nLog:\n{}", status.code().unwrap_or(-1), tail)));
    }
    Ok(lines)
}

/// A native GPU library can terminate the bridge process before Python can
/// catch the error. Restart the complete external operation once on CPU, after
/// the caller removes any partial result. Keep both errors if CPU also fails.
fn run_with_cpu_retry<T>(gpu: bool, label: &str, run: impl FnMut(bool) -> Result<T>) -> Result<(T, Option<String>)> {
    match super::gpu_retry::attempt(gpu, run) {
        Ok((value, first)) => {
            Ok((value, first.map(|e| format!("WARNING: {label} GPU attempt failed; restarted on CPU. First error: {e}"))))
        }
        Err(super::gpu_retry::Failure::Single(error)) => Err(error),
        Err(super::gpu_retry::Failure::Both { gpu, cpu }) => {
            Err(Error::param(label, format!("GPU attempt failed: {gpu}\n\nCPU retry also failed: {cpu}")))
        }
    }
}

/// Remove an output before each attempt so a partial GPU result cannot be
/// mistaken for a completed CPU result.
fn remove_partial(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io(path, e)),
    }
}

// ----------------------------------------------------------------- starnet

/// TStar `JSStarNetProcess`: star removal with StarNet++. `-nostretch` sends the data as it is
/// instead of applying the auto-stretch on linear input. The external program controls its own
/// GPU; `-cpu` and process-level fallback require a separately configured CPU-only executable.
/// The one star-removal tool. `-method=net` runs the external StarNet++ binary and
/// `-method=sequence` the same removal over a whole sequence.
fn parse_starnet_unified(args: &[String]) -> Result<Value> {
    let mut method = "net";
    let mut rest: Vec<String> = Vec::new();
    for a in args {
        if let Some(v) = a.strip_prefix("-method=") {
            method = match v.to_ascii_lowercase().as_str() {
                "net" | "starnet" | "external" => "net",
                "sequence" | "seq" => "sequence",
                other => {
                    return Err(Error::param("method", format!("unknown method {other} (net, sequence)")));
                }
            };
        } else {
            rest.push(a.clone());
        }
    }
    if method == "net" && rest.first().is_some_and(|a| !a.starts_with('-')) {
        // A leading bare word is the name of a sequence: the sequence spelling of the tool.
        let sub = super::seqwrap::parse_seqstarnet(&rest)?;
        return Ok(flatten(json!({ "method": "sequence" }), sub));
    }
    let sub = match method {
        "sequence" => super::seqwrap::parse_seqstarnet(&rest)?,
        _ => parse_starnet(&rest)?,
    };
    Ok(flatten(json!({ "method": method }), sub))
}

fn exec_starnet_unified(e: &mut Engine, p: &Value) -> Result<Outcome> {
    match p.get("method").and_then(Value::as_str).unwrap_or("net") {
        "sequence" => super::seqwrap::exec_seqstarnet(e, p),
        _ => exec_starnet(e, p),
    }
}

/// The fields of `sub` laid beside the keys of `head`.
fn flatten(head: Value, sub: Value) -> Value {
    let mut out = head;
    if let (Some(map), Some(inner)) = (out.as_object_mut(), sub.as_object()) {
        for (k, v) in inner {
            map.insert(k.clone(), v.clone());
        }
    }
    out
}

fn parse_starnet(args: &[String]) -> Result<Value> {
    let linear = !words::flag(args, "nostretch");
    let mask = words::flag(args, "mask");
    let gpu = !words::flag(args, "cpu");
    let stride = opt_int(args, "stride", 256)?;
    // Siril `-upscale` is the 2x enlargement; `-upsample=` gives the factor itself.
    let upsample = if words::flag(args, "upscale") { 2.0 } else { opt_num(args, "upsample", 1.0)? };
    if !(upsample.is_finite() && (MIN_UPSAMPLE..=MAX_UPSAMPLE).contains(&upsample)) {
        return Err(Error::param("upsample", format!("the factor must be between {MIN_UPSAMPLE} and {MAX_UPSAMPLE}")));
    }
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err("starnet [-nostretch] [-stride=256] [-upscale | -upsample=1] [-mask] [-cpu]"));
    }
    Ok(json!({ "linear": linear, "mask": mask, "gpu": gpu, "stride": stride, "upsample": upsample }))
}

/// The limits of the StarNet scale factor (Siril `-upscale` is 2).
const MIN_UPSAMPLE: f64 = 0.5;
const MAX_UPSAMPLE: f64 = 4.0;

fn exec_starnet(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let linear = get_b(p, "linear", true);
    let stride = get_i(p, "stride", 256);
    let upsample = p.get("upsample").and_then(Value::as_f64).unwrap_or(1.0);
    if !(upsample.is_finite() && (MIN_UPSAMPLE..=MAX_UPSAMPLE).contains(&upsample)) {
        return Err(Error::param("upsample", format!("the factor must be between {MIN_UPSAMPLE} and {MAX_UPSAMPLE}")));
    }
    let gpu = get_b(p, "gpu", true);
    let gpu_exe = tool_path(e, "core.starnet_exe", "ASTROT_STARNET_EXE").filter(|x| Path::new(x).is_file());
    let cpu_exe = tool_path(e, "core.starnet_cpu_exe", "ASTROT_STARNET_CPU_EXE").filter(|x| Path::new(x).is_file());
    if !gpu && cpu_exe.is_none() {
        return Err(Error::param(
            "starnet",
            "A CPU-only StarNet executable is required for -cpu. Configure it in Settings or ASTROT_STARNET_CPU_EXE.",
        ));
    }
    if gpu && gpu_exe.is_none() && cpu_exe.is_none() {
        return Err(Error::param("starnet", "StarNet executable not configured. Please set it in Settings."));
    }

    let img = e.image()?;
    let (ow, oh, oc) = (img.width(), img.height(), img.channels());
    if oc != 1 && oc != 3 {
        return Err(Error::param("starnet", "Unsupported channel count for StarNet++."));
    }
    let interleaved = img.to_interleaved();
    let mut messages: Vec<String> = Vec::new();

    // Pad to a multiple of 32 pixels, at least 512 x 512, replicating the border.
    let (pad_w, pad_h) = ai_tools::starnet_pad(ow, oh);
    let did_pad = pad_w != ow || pad_h != oh;
    let mut working = if did_pad {
        messages.push(format!("Padding image to {pad_w}x{pad_h} for StarNet stability..."));
        ai_tools::pad_replicate(&interleaved, ow, oh, oc, pad_w, pad_h)
    } else {
        interleaved.clone()
    };

    // The auto-stretch of linear data, with its peak brought below 1 first.
    let (mtf, global_scale) = if linear {
        let dmax = working.iter().fold(0.0f32, |a, v| a.max(*v));
        let scale = if dmax > 1.0 {
            messages.push(format!("Image peak {} > 1.0. Scaling down to preserve highlights...", fmt_g(dmax as f64)));
            crate::parx::each_mut(&mut (working)[..], |v| {
                *v /= dmax;
            });
            dmax
        } else {
            1.0
        };
        messages.push("Linear data detected. Calculating auto-stretch parameters...".into());
        let mtf = ai_tools::compute_mtf_params(&working, oc);
        ai_tools::apply_mtf(&mut working, oc, &mtf);
        (mtf, scale)
    } else {
        (MtfParams::default(), 1.0)
    };

    // Siril `starnet -upscale`: the stretched image is enlarged before StarNet
    // (`cvResizeGaussian`, `OPENCV_AREA`) and the starless result reduced back before the stretch
    // is undone.
    let scaled = (upsample - 1.0).abs() > 1e-9;
    let (run_w, run_h) = if scaled {
        let size = |v: usize| ((v as f64 * upsample).round() as usize).max(1);
        (size(pad_w), size(pad_h))
    } else {
        (pad_w, pad_h)
    };
    if scaled {
        messages.push(format!("StarNet: {}x upscaling selected. Upscaling image...", fmt_g(upsample)));
        working = ai_tools::resize_area(&working, pad_w, pad_h, oc, run_w, run_h);
    }

    let dir = TempDir::new("starnet")?;
    let input_file = dir.path().join("starnet_input.tif");
    let output_file = dir.path().join("starnet_output.tif");

    // StarNet++ only reads three-channel TIFF files.
    let export = if oc == 1 { ai_tools::mono_to_rgb(&working) } else { working };
    let export_words: Vec<u16> = crate::parx::map_collect(&export[..], |v| ai_tools::word16(*v));
    messages.push("Saving temporary input TIFF (16-bit)...".into());
    astrot_io::write_tiff_words(&input_file, run_w, run_h, 3, &export_words)?;

    messages.push("Running StarNet++...".into());
    // The legacy StarNet CLI has no portable CPU switch. Only a separately
    // configured CPU-only executable can implement a reliable process retry.
    let converter = bridge_script("starnet_converter.py").ok_or_else(|| Error::param("starnet", "Converter script not found."))?;
    let raw_output = dir.path().join("starnet_output.raw");
    let python = python_exe(e)?;
    let expected_rgb = run_w * run_h * 3 * 4;
    let expected_mono = run_w * run_h * 4;
    let ((log, bytes), warning) = run_with_cpu_retry(gpu, "StarNet", |use_gpu| {
        remove_partial(&output_file)?;
        remove_partial(&raw_output)?;
        let program = if use_gpu {
            gpu_exe.as_ref().ok_or_else(|| Error::param("starnet", "GPU/default StarNet executable not configured."))?
        } else {
            cpu_exe.as_ref().ok_or_else(|| {
                Error::param(
                    "starnet",
                    "CPU retry requires a separately configured CPU-only StarNet executable in Settings or ASTROT_STARNET_CPU_EXE.",
                )
            })?
        };
        let args = ai_tools::starnet_args_for_executable(program, &input_file.to_string_lossy(), &output_file.to_string_lossy(), stride);
        let mut log = run_tool(program, &args, 10 * MINUTE, "StarNet")?;
        if !output_file.is_file() {
            return Err(Error::param("starnet", "StarNet did not produce an output file."));
        }
        let conv_args = vec![
            converter.to_string_lossy().into_owned(),
            output_file.to_string_lossy().into_owned(),
            raw_output.to_string_lossy().into_owned(),
        ];
        log.extend(run_tool(&python, &conv_args, 2 * MINUTE, "Output conversion")?);
        let bytes = std::fs::read(&raw_output).map_err(|e| Error::io(&raw_output, e))?;
        if bytes.len() != expected_rgb && bytes.len() != expected_mono {
            return Err(Error::param(
                "starnet",
                format!("Output size mismatch. Expected {expected_rgb} or {expected_mono} bytes, got {}.", bytes.len()),
            ));
        }
        if bytes.as_chunks::<4>().0.iter().any(|b| !f32::from_le_bytes([b[0], b[1], b[2], b[3]]).is_finite()) {
            return Err(Error::param("starnet", "Output contains NaN or infinite samples."));
        }
        Ok((log, bytes))
    })?;
    if let Some(warning) = warning {
        messages.push(warning);
    }
    messages.extend(log);
    let c = if bytes.len() == expected_rgb {
        3
    } else if bytes.len() == expected_mono {
        1
    } else {
        return Err(Error::param(
            "starnet",
            format!("Output size mismatch. Expected {expected_rgb} or {expected_mono} bytes, got {}.", bytes.len()),
        ));
    };
    let mut out: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    messages.push(format!("Output peak value: {}", fmt_g(out.iter().fold(-1e9f32, |a, v| a.max(*v)) as f64)));
    ai_tools::normalize_from_16bit(&mut out);
    let mut out_c = c;
    if oc == 1 && c == 3 {
        messages.push("Reverting to mono channel...".into());
        out = ai_tools::rgb_to_mono(&out);
        out_c = 1;
    }
    if scaled {
        messages.push("StarNet: re-scaling starless image to original size...".into());
        out = ai_tools::resize_area(&out, run_w, run_h, out_c, pad_w, pad_h);
    }

    // Undo what was done before the call: the stretch, the scale and the padding.
    if linear {
        messages.push("Inverting auto-stretch...".into());
        ai_tools::invert_mtf(&mut out, out_c, &mtf);
        if global_scale > 1.0 {
            messages.push(format!("Restoring global scale factor ({})...", fmt_g(global_scale as f64)));
            crate::parx::each_mut(&mut (out)[..], |v| {
                *v *= global_scale;
            });
        }
    }
    if did_pad {
        messages.push("Cropping padding to original dimensions...".into());
        out = ai_tools::crop(&out, pad_w, ow, oh, out_c);
    }

    // `StarNetDialog::onRun`: the stars removed, (original - starless) / (1 - starless), as the
    // view "<title>_starmask".
    if get_b(p, "mask", false) {
        messages.push("Generating Star Mask...".into());
        if out.len() == interleaved.len() {
            let star_mask = ai_tools::star_mask(&interleaved, &out);
            e.extra_views.push(("_starmask".into(), Image::from_interleaved(ow, oh, oc, &star_mask)?));
        } else {
            messages.push("ERR: Dimension mismatch for mask.".into());
        }
    }
    let out = Image::from_interleaved(ow, oh, out_c, &out)?;
    let img = e.image_mut()?;
    img.replace_data(ow, oh, out_c, out.into_data())?;
    Ok(Outcome { messages, data: Some(json!({ "channels": out_c, "stride": stride })) })
}

// ----------------------------------------------------------------- graxpert

/// TStar `JSGraXpertProcess`: background extraction (the default) or denoising by GraXpert.
fn parse_graxpert(args: &[String]) -> Result<Value> {
    let denoise = words::flag(args, "denoise");
    let gpu = !words::flag(args, "cpu");
    let smoothing = opt_num(args, "smoothing", 1.0)?;
    let strength = opt_num(args, "strength", 0.5)?;
    let ai_version = words::opt(args, "ai_version").unwrap_or("Latest (auto)").to_string();
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err("graxpert [-denoise] [-smoothing=1] [-strength=0.5] [-ai_version=...] [-cpu]"));
    }
    Ok(json!({ "denoise": denoise, "smoothing": smoothing, "strength": strength, "ai_version": ai_version, "gpu": gpu }))
}

/// GraXpert uses an output derived from the input name, sometimes with a
/// different extension. All matching files live in the private staging folder.
fn graxpert_outputs(input: &Path, dir: &Path) -> Result<Vec<PathBuf>> {
    let stem = format!("{}_GraXpert.", input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))? {
        let path = entry.map_err(|e| Error::io(dir, e))?.path();
        if path.is_file() && path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with(&stem)) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

fn exec_graxpert(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let denoise = get_b(p, "denoise", false);
    let smoothing = get_f(p, "smoothing", 1.0) as f64;
    let strength = get_f(p, "strength", 0.5) as f64;
    let ai_version = p.get("ai_version").and_then(Value::as_str).unwrap_or("Latest (auto)").to_string();
    let gpu = get_b(p, "gpu", true);
    let exe =
        tool_path(e, "core.graxpert_path", "ASTROT_GRAXPERT_EXE").ok_or_else(|| Error::param("graxpert", "GraXpert path not set."))?;

    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let interleaved = img.to_interleaved();
    let mut messages: Vec<String> = Vec::new();

    let python = python_exe(e)?;
    let bridge = bridge_script("graxpert_bridge.py")
        .ok_or_else(|| Error::param("graxpert", "Bridge script not found at: scripts/graxpert_bridge.py"))?;
    let dir = TempDir::new("graxpert")?;

    // The pixels are handed to the bridge as raw float32, which turns them into a TIFF.
    let raw_input = dir.path().join("input.raw");
    write_f32(&raw_input, &interleaved)?;
    let input_file = dir.path().join("input.tiff");
    let save_args = vec![
        bridge.to_string_lossy().into_owned(),
        "save".to_string(),
        input_file.to_string_lossy().into_owned(),
        w.to_string(),
        h.to_string(),
        c.to_string(),
        raw_input.to_string_lossy().into_owned(),
    ];
    let log = run_tool(&python, &save_args, MINUTE, "Bridge")?;
    messages.extend(log);

    messages.push("Running GraXpert...".into());
    let raw_result = dir.path().join("result.raw");
    let ((log, (ow, oh, oc), out), warning) = run_with_cpu_retry(gpu, "GraXpert", |use_gpu| {
        // Never reuse an incomplete output left by a failed GPU process.
        for partial in graxpert_outputs(&input_file, dir.path())? {
            remove_partial(&partial)?;
        }
        remove_partial(&raw_result)?;
        let args = ai_tools::graxpert_args(&input_file.to_string_lossy(), denoise, smoothing, strength, &ai_version, use_gpu);
        let mut log = run_tool(&exe, &args, 10 * MINUTE, "GraXpert")?;
        let preferred = PathBuf::from(ai_tools::graxpert_output(&input_file.to_string_lossy()));
        let output = if preferred.is_file() {
            preferred
        } else {
            graxpert_outputs(&input_file, dir.path())?
                .into_iter()
                .next()
                .ok_or_else(|| Error::param("graxpert", "GraXpert output file not found."))?
        };
        let load_args = vec![
            bridge.to_string_lossy().into_owned(),
            "load".to_string(),
            output.to_string_lossy().into_owned(),
            raw_result.to_string_lossy().into_owned(),
        ];
        let conversion_log = run_tool(&python, &load_args, MINUTE, "Bridge")?;
        let (ow, oh, oc) = parse_result_marker(&conversion_log)?;
        let out = read_f32(&raw_result)?;
        if out.len() != ow * oh * oc {
            return Err(Error::param(
                "graxpert",
                format!("Bridge returned {0} samples, expected {1} for {2}x{3}x{4}.", out.len(), ow * oh * oc, ow, oh, oc),
            ));
        }
        ensure_finite("graxpert", &out)?;
        log.extend(conversion_log);
        Ok((log, (ow, oh, oc), out))
    })?;
    if let Some(warning) = warning {
        messages.push(warning);
    }
    messages.extend(log);
    let out = Image::from_interleaved(ow, oh, oc, &out)?;
    let img = e.image_mut()?;
    img.replace_data(ow, oh, oc, out.into_data())?;
    messages.push(format!("GraXpert: {ow}x{oh} {oc}ch"));
    Ok(Outcome { messages, data: Some(json!({ "width": ow, "height": oh, "channels": oc })) })
}

/// The `RESULT: <w> <h> <c>` line the bridge prints after loading a result.
fn parse_result_marker(log: &[String]) -> Result<(usize, usize, usize)> {
    let line = log.iter().rev().find(|l| l.trim_start().starts_with("RESULT:")).map(|l| l.trim());
    let Some(line) = line else {
        return Err(Error::param("graxpert", format!("Bridge failed to provide result marker: {}", log.join("\n"))));
    };
    let parts: Vec<&str> = line[7..].split_whitespace().collect();
    if parts.len() < 3 {
        return Err(Error::param("graxpert", format!("Bridge failed to parse dimensions: {line}")));
    }
    let parse = |s: &str| s.parse::<usize>().map_err(|_| Error::param("graxpert", format!("Bridge returned invalid dimensions: {line}")));
    let (w, h, c) = (parse(parts[0])?, parse(parts[1])?, parse(parts[2])?);
    if w == 0 || h == 0 {
        return Err(Error::param("graxpert", format!("Bridge returned invalid dimensions: {line}")));
    }
    Ok((w, h, c))
}

// ----------------------------------------------------------------- rar

/// TStar `JSRARProcess` with `RARRunner::run`: the Residual Aberration Removal, an ONNX model
/// run by the python worker of the tool on tiles of the image.
fn rar_provider(value: &str) -> Result<&'static str> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" | "gpu" => Ok("Auto"),
        "cpu" => Ok("CPU"),
        "cuda" => Ok("CUDA"),
        "directml" => Ok("DirectML"),
        "coreml" => Ok("CoreML"),
        "webgpu" => Ok("WebGPU"),
        _ => Err(Error::param("provider", "Expected Auto, CPU, CUDA, DirectML, CoreML or WebGPU.")),
    }
}

fn parse_rar(args: &[String]) -> Result<Value> {
    let model = words::opt(args, "model").unwrap_or_default().to_string();
    let patch = opt_int(args, "patch", 512)?;
    let overlap = opt_int(args, "overlap", 64)?;
    let provider = rar_provider(words::opt(args, "provider").unwrap_or("Auto"))?;
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err("rar [-model=file.onnx] [-patch=512] [-overlap=64] [-provider=Auto|CPU|CUDA|DirectML|CoreML|WebGPU]"));
    }
    Ok(json!({ "model": model, "patch": patch, "overlap": overlap, "provider": provider }))
}

/// Path to the verified RAR ONNX model in the local model store, if already downloaded.
pub(crate) fn installed_rar_model_path() -> Option<String> {
    let bundle = astrot_net::models::bundle("rar")?;
    let store = astrot_net::models::Store::at_default();
    if !store.is_installed(bundle) {
        return None;
    }
    let dl = bundle.downloads.first()?;
    let path = store.path_of(bundle, dl);
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

/// The local model store that holds the RAR model, when the model of this run comes from it.
/// The Intel macOS bridge needs it: ONNX Runtime 1.23.2 loads only the models of the store.
fn rar_model_store() -> Option<std::path::PathBuf> {
    let bundle = astrot_net::models::bundle("rar")?;
    let store = astrot_net::models::Store::at_default();
    store.is_installed(bundle).then(|| store.root().to_path_buf())
}

fn exec_rar(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let model = p
        .get("model")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(installed_rar_model_path)
        .or_else(|| std::env::var("ASTROT_RAR_MODEL").ok().filter(|s| !s.is_empty()))
        .ok_or_else(|| Error::param("rar", "Model file not found: (no model configured)."))?;
    if !Path::new(&model).exists() {
        return Err(Error::param("rar", format!("Model file not found: {model}")));
    }
    let worker = std::env::var("ASTROT_RAR_WORKER")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| bridge_script("rar_worker.py").map(|s| s.to_string_lossy().into_owned()))
        .filter(|w| Path::new(w).is_file())
        .ok_or_else(|| Error::param("rar", "Worker script (rar_worker.py) not found."))?;
    let patch = get_i(p, "patch", 512);
    let overlap = get_i(p, "overlap", 64);
    let provider = rar_provider(p.get("provider").and_then(Value::as_str).unwrap_or("Auto"))?;

    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let interleaved = img.to_interleaved();
    let mut messages: Vec<String> = Vec::new();

    let dir = TempDir::new("rar")?;
    // The worker reads a float32 TIFF and answers with raw float32: no quantisation either way.
    let input_file = dir.path().join("rar_input.tif");
    let output_file = dir.path().join("rar_output.raw");
    let stage = Image::from_interleaved(w, h, c, &interleaved)?;
    let opts = astrot_io::SaveOptions {
        format: Some(astrot_io::FileFormat::Tiff),
        sample: astrot_core::SampleFormat::F32,
        ..astrot_io::SaveOptions::default()
    };
    messages.push("Saving temporary input file...".into());
    astrot_io::save(&input_file, &stage, &opts)?;

    let python = python_exe(e)?;
    messages.push("Starting Aberration Removal AI worker...".into());
    let expected = w * h * c * 4;
    let ((log, out), warning) = run_with_cpu_retry(provider != "CPU", "AI worker", |use_gpu| {
        remove_partial(&output_file)?;
        let choice = if use_gpu { provider } else { "CPU" };
        // Intel macOS keeps ONNX Runtime 1.23.2, which loads only the models of
        // the store: the bridge refuses a model outside this folder there.
        let store = rar_model_store();
        let a = ai_tools::rar_args(
            &worker,
            &input_file.to_string_lossy(),
            &output_file.to_string_lossy(),
            &model,
            patch,
            overlap,
            choice,
            store.as_deref(),
        );
        let log = run_tool(&python, &a, 20 * MINUTE, "AI worker")?;
        let size = std::fs::metadata(&output_file).map_err(|e| Error::io(&output_file, e))?.len();
        if size != expected as u64 {
            return Err(Error::param("rar", format!("Result size mismatch. Expected {expected} bytes, got {size}.")));
        }
        let out = read_f32(&output_file)?;
        ensure_finite("rar", &out)?;
        Ok((log, out))
    })?;
    if let Some(warning) = warning {
        messages.push(warning);
    }
    messages.extend(log);
    messages.push(format!("Loaded RAW result: {expected} bytes."));
    let out = Image::from_interleaved(w, h, c, &out)?;
    let img = e.image_mut()?;
    img.replace_data(w, h, c, out.into_data())?;
    Ok(Outcome { messages, data: Some(json!({ "patch": patch, "overlap": overlap, "provider": provider })) })
}

// ----------------------------------------------------------------- cosmic_clarity

/// TStar `JSCosmicClarityProcess`: sharpening, denoising, both, or super-resolution with the
/// Cosmic Clarity models, driven through the ONNX bridge of the tool.
fn parse_cosmic_clarity(args: &[String]) -> Result<Value> {
    let mode = match words::opt(args, "mode").unwrap_or("sharpen").to_ascii_lowercase().as_str() {
        "sharpen" => 0,
        "denoise" => 1,
        "both" => 2,
        "superres" | "super-resolution" | "superresx" => 3,
        "satellite" | "satellite_removal" => 4,
        other => {
            return Err(Error::param("mode", format!("{other} is not sharpen, denoise, both, superres or satellite, aborting.")));
        }
    };
    let sat_mode = words::opt(args, "satmode").unwrap_or("full").to_ascii_lowercase();
    if !matches!(sat_mode.as_str(), "full" | "luminance") {
        return Err(Error::param("satmode", format!("{sat_mode} is not full or luminance, aborting.")));
    }
    let sat_sensitivity = opt_num(args, "sensitivity", 0.1)?;
    if !(0.01..=0.5).contains(&sat_sensitivity) {
        return Err(Error::param("sensitivity", "the clipping sensitivity is between 0.01 and 0.5, aborting."));
    }
    let sharpen_mode = words::opt(args, "sharpenmode").unwrap_or("Both").to_string();
    let denoise_mode = words::opt(args, "denoisemode").unwrap_or("full").to_string();
    let scale = words::opt(args, "scale").unwrap_or("2x").to_string();
    let gpu = !words::flag(args, "cpu");
    let auto_psf = !words::flag(args, "noautopsf");
    let separate_sharpen = words::flag(args, "separate_sharpen");
    let separate_denoise = words::flag(args, "separate_denoise");
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(
            "cosmic_clarity [-mode=sharpen|denoise|both|superres|satellite] [-sharpenmode=Both] [-psf=3] [-stellar=0.5] [-nonstellar=0.5] [-luma=0.5] [-color=0.5] [-denoisemode=full|luminance] [-scale=2x|3x|4x] [-satmode=full|luminance] [-sensitivity=0.1] [-noclip] [-cpu]",
        ));
    }
    Ok(json!({
        "mode": mode,
        "sharpenmode": sharpen_mode,
        "stellar": opt_num(args, "stellar", 0.5)?,
        "nonstellar": opt_num(args, "nonstellar", 0.5)?,
        "psf": opt_num(args, "psf", 3.0)?,
        "autopsf": auto_psf,
        "separate_sharpen": separate_sharpen,
        "denoisemode": denoise_mode,
        "luma": opt_num(args, "luma", 0.5)?,
        "color": opt_num(args, "color", 0.5)?,
        "separate_denoise": separate_denoise,
        "scale": scale,
        "satmode": sat_mode,
        "sat_clip": !words::flag(args, "noclip"),
        "sat_sensitivity": sat_sensitivity,
        "gpu": gpu,
    }))
}

/// TStar `CosmicClarityWorker::process`: the parameters file the bridge is given, with the keys
/// of TStar in the order `QJsonDocument` writes them.
fn cosmic_params_json(p: &Value, w: usize, h: usize, c: usize, models_dir: &str) -> String {
    let mode = get_i(p, "mode", 0);
    let mode = ["sharpen", "denoise", "both", "superres", "satellite"][mode.clamp(0, 4) as usize];
    let scale = ai_tools::cosmic_scale(p.get("scale").and_then(Value::as_str).unwrap_or("2x"));
    let b = |k: &str, d: bool| get_b(p, k, d);
    let f = |k: &str, d: f64| get_f(p, k, d) as f64;
    let mut params = json!({
        "auto_psf": b("autopsf", true),
        "channels": c,
        "denoise_color": f("color", 0.5),
        "denoise_luma": f("luma", 0.5),
        "denoise_mode": p.get("denoisemode").and_then(Value::as_str).unwrap_or("full"),
        "height": h,
        "mode": mode,
        "models_dir": models_dir,
        "nonstellar_amount": f("nonstellar", 0.5),
        "nonstellar_psf": f("psf", 3.0),
        "scale": scale,
        "separate_channels_denoise": b("separate_denoise", false),
        "separate_channels_sharpen": b("separate_sharpen", false),
        "sharpen_mode": p.get("sharpenmode").and_then(Value::as_str).unwrap_or("Both"),
        "stellar_amount": f("stellar", 0.5),
        "use_gpu": b("gpu", true),
        "width": w,
    });
    if mode == "satellite" {
        params["sat_clip_trail"] = json!(b("sat_clip", true));
        params["sat_mode"] = json!(p.get("satmode").and_then(Value::as_str).unwrap_or("full"));
        params["sat_sensitivity"] = json!(f("sat_sensitivity", 0.1));
    }
    serde_json::to_string_pretty(&params).unwrap_or_else(|_| params.to_string())
}

fn exec_cosmic_clarity(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let models_dir = super::downloads::cosmic_models_dir(e);
    if !models_dir.is_dir() {
        return Err(Error::param("cosmic_clarity", "Cosmic Clarity models not found. Please download them in Settings."));
    }
    let models_dir = models_dir.to_string_lossy().into_owned();
    let bridge = tool_path(e, "core.cosmic_bridge", "ASTROT_COSMIC_BRIDGE")
        .or_else(|| bridge_script("cosmic_bridge.py").map(|p| p.to_string_lossy().into_owned()))
        .filter(|b| Path::new(b).is_file())
        .ok_or_else(|| Error::param("cosmic_clarity", "Bridge script (cosmic_bridge.py) not found."))?;

    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let interleaved = img.to_interleaved();
    let mut messages: Vec<String> = Vec::new();

    let python = python_exe(e)?;
    // A private directory prevents simultaneous jobs from deleting or reading
    // each other's files, and makes a failed GPU attempt safe to restart.
    let dir = TempDir::new("cosmic")?;
    let params_file = dir.path().join("params.json");
    let raw_in = dir.path().join("input.raw");
    write_f32(&raw_in, &interleaved)?;
    let raw_out = dir.path().join("output.raw");
    let (out_w, out_h) = if get_i(p, "mode", 0) == 3 {
        let s = ai_tools::cosmic_scale(p.get("scale").and_then(Value::as_str).unwrap_or("2x")) as usize;
        (w * s, h * s)
    } else {
        (w, h)
    };
    let expected = out_w * out_h * c;

    messages.push("Launching Cosmic Clarity (ONNX)...".into());
    let mut args = vec![
        bridge,
        "process".to_string(),
        params_file.to_string_lossy().into_owned(),
        raw_in.to_string_lossy().into_owned(),
        raw_out.to_string_lossy().into_owned(),
    ];
    // Intel macOS keeps ONNX Runtime 1.23.2, which loads only the models of the
    // store; the folder is told explicitly, never inferred by the bridge.
    args.push(format!("--models-dir={models_dir}"));
    let ((log, out), warning) = run_with_cpu_retry(get_b(p, "gpu", true), "Cosmic Clarity", |use_gpu| {
        remove_partial(&raw_out)?;
        let mut attempt_params = p.as_object().cloned().unwrap_or_default();
        attempt_params.insert("gpu".into(), json!(use_gpu));
        let params = cosmic_params_json(&Value::Object(attempt_params), w, h, c, &models_dir);
        std::fs::write(&params_file, params).map_err(|e| Error::io(&params_file, e))?;
        let log = run_tool(&python, &args, 20 * MINUTE, "Cosmic Clarity")?;
        let bytes = std::fs::metadata(&raw_out).map_err(|e| Error::io(&raw_out, e))?.len();
        if bytes != (expected * 4) as u64 {
            return Err(Error::param("cosmic_clarity", format!("Size mismatch: expected {} bytes, got {bytes}.", expected * 4)));
        }
        let out = read_f32(&raw_out)?;
        ensure_finite("cosmic_clarity", &out)?;
        Ok((log, out))
    })?;
    if let Some(warning) = warning {
        messages.push(warning);
    }
    messages.extend(log);
    let out = Image::from_interleaved(out_w, out_h, c, &out)?;
    let img = e.image_mut()?;
    img.replace_data(out_w, out_h, c, out.into_data())?;
    for f in [&params_file, &raw_in, &raw_out] {
        let _ = std::fs::remove_file(f);
    }
    messages.push(format!("Done: {out_w}x{out_h} {c}ch"));
    Ok(Outcome { messages, data: Some(json!({ "width": out_w, "height": out_h, "channels": c })) })
}

// ----------------------------------------------------------------- small helpers

fn write_f32(path: &Path, data: &[f32]) -> Result<()> {
    let mut bytes = Vec::with_capacity(data.len() * 4);
    for v in data {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, bytes).map_err(|e| Error::io(path, e))
}

fn read_f32(path: &Path) -> Result<Vec<f32>> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    if bytes.len() % 4 != 0 {
        return Err(Error::format("raw", format!("{} is not a float32 file", path.display())));
    }
    Ok(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
}

fn ensure_finite(label: &str, samples: &[f32]) -> Result<()> {
    if samples.iter().any(|v| !v.is_finite()) {
        return Err(Error::param(label, "Output contains NaN or infinite samples."));
    }
    Ok(())
}

fn opt_num(args: &[String], key: &str, default: f64) -> Result<f64> {
    match words::opt(args, key) {
        Some(v) => words::num(v, key),
        None => Ok(default),
    }
}

fn opt_int(args: &[String], key: &str, default: i64) -> Result<i64> {
    match words::opt(args, key) {
        Some(v) => words::int(v, key),
        None => Ok(default),
    }
}

fn get_f(p: &Value, key: &str, default: f64) -> f32 {
    p.get(key).and_then(Value::as_f64).unwrap_or(default) as f32
}

fn get_i(p: &Value, key: &str, default: i64) -> i64 {
    p.get(key).and_then(Value::as_i64).unwrap_or(default)
}

/// A parameter read back as a double, which is what the arguments of an external solver are.
fn get_d(p: &Value, key: &str, default: f64) -> f64 {
    p.get(key).and_then(Value::as_f64).unwrap_or(default)
}

fn get_b(p: &Value, key: &str, default: bool) -> bool {
    p.get(key).and_then(Value::as_bool).unwrap_or(default)
}

// ----------------------------------------------------------------- registry

// ---- plate solving ---------------------------------------------------------
// Ported from TStar: src/astrometry/AstapSolver.cpp builds the ASTAP command line and reads the
// two sidecars the solver writes, src/scripting/JSProcesses.cpp (JSPlateSolvingProcess::executeOn)
// copies the solution into the metadata of the image and syncs it with the header.

/// The radius, in degrees, of the blind solve: the whole sky.
const BLIND_RADIUS_DEG: f64 = 180.0;

/// The timeout of one ASTAP attempt. TStar gives the solver two minutes per attempt.
const ASTAP_TIMEOUT: u64 = 2 * MINUTE;

/// The luminance that is handed to the solver. TStar averages the first three channels, clamps the
/// result to the visible range and stretches it over the full range of the temporary 16 bit TIFF,
/// so that a faint plate is not solved on its pedestal alone.
fn astap_luminance(img: &astrot_core::Image) -> (usize, usize, Vec<f32>) {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let planes: Vec<&[f32]> = img.planes().collect();
    let samples = c.min(3);
    let n = w * h;
    let mut mono = vec![0f32; n];
    crate::parx::each_mut_enum(&mut mono[..n], |i, mono_at| {
        let mut v = 0f32;
        for plane in planes.iter().take(samples) {
            v += plane[i];
        }
        v /= samples as f32;
        (*mono_at) = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    });
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for v in &mono {
        min_v = min_v.min(*v);
        max_v = max_v.max(*v);
    }
    let range = max_v - min_v;
    if range > 1e-6 {
        crate::parx::each_mut(&mut mono[..], |v| {
            *v = (*v - min_v) / range;
        });
    }
    (w, h, mono)
}

/// The number at the beginning of `text`: an optional sign, digits, an optional fraction and an
/// optional exponent, which is what the expression TStar uses to read a header accepts.
fn leading_number(text: &str) -> Option<f64> {
    let t = text.trim_start();
    let bytes = t.as_bytes();
    let mut end = 0usize;
    if matches!(bytes.first(), Some(b'+') | Some(b'-')) {
        end = 1;
    }
    let digits = end;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        end += 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
    }
    if end < bytes.len() && (bytes[end] == b'e' || bytes[end] == b'E') {
        let mut e = end + 1;
        if e < bytes.len() && (bytes[e] == b'+' || bytes[e] == b'-') {
            e += 1;
        }
        if e < bytes.len() && bytes[e].is_ascii_digit() {
            e += 1;
            while e < bytes.len() && bytes[e].is_ascii_digit() {
                e += 1;
            }
            end = e;
        }
    }
    // The expression requires at least one digit after the optional sign.
    if end <= digits || t[..end].chars().all(|c| !c.is_ascii_digit()) {
        return None;
    }
    t[..end].parse::<f64>().ok()
}

/// One keyword of a FITS style header, `KEY     =              value / comment`. TStar takes the
/// first number that follows the equals sign and reads a keyword that is not there as zero.
fn fits_keyword_value(content: &str, key: &str) -> f64 {
    let mut search = 0usize;
    while let Some(at) = content[search..].find(key) {
        let start = search + at + key.len();
        let rest = content[start..].trim_start();
        if let Some(after) = rest.strip_prefix('=')
            && let Some(v) = leading_number(after.trim_start())
        {
            return v;
        }
        search = start + 1;
        if search >= content.len() {
            break;
        }
    }
    0.0
}

/// The solution ASTAP wrote, in the top down raw memory coordinates TStar keeps, which is why the
/// second axis is reflected and the two derivatives along Y change sign.
struct PlateSolution {
    crval1: f64,
    crval2: f64,
    crpix1: f64,
    crpix2: f64,
    cd1_1: f64,
    cd1_2: f64,
    cd2_1: f64,
    cd2_2: f64,
}

/// One sidecar of the solver. ASTAP solved a TIFF with the bottom up FITS convention, so the
/// reference pixel of the second axis is mirrored and the two derivatives along Y are negated,
/// exactly as `AstapSolver::parseAstapIni` and `parseAstapWCS` do it.
fn parse_astap_sidecar(path: &Path, height: usize, plain_wcs: bool) -> Option<PlateSolution> {
    let content = std::fs::read_to_string(path).ok()?;
    if !plain_wcs && content.contains("PLTSOLVD=F") {
        return None;
    }
    let sol = PlateSolution {
        crval1: fits_keyword_value(&content, "CRVAL1"),
        crval2: fits_keyword_value(&content, "CRVAL2"),
        crpix1: fits_keyword_value(&content, "CRPIX1"),
        crpix2: height as f64 - fits_keyword_value(&content, "CRPIX2") + 1.0,
        cd1_1: fits_keyword_value(&content, "CD1_1"),
        cd1_2: -fits_keyword_value(&content, "CD1_2"),
        cd2_1: fits_keyword_value(&content, "CD2_1"),
        cd2_2: -fits_keyword_value(&content, "CD2_2"),
    };
    // A zero first element means the matrix was never filled in, which is how both parsers tell a
    // solution from a header that carries no astrometry.
    if sol.cd1_1 == 0.0 { None } else { Some(sol) }
}

/// One coordinate of the centre given to `platesolve` (Siril `parse_wcs_image_center_coord`):
/// decimal degrees, or sexagesimal with `:` or spaces (hours for the right ascension).
fn centre_coordinate(text: &str, hours: bool) -> Option<f64> {
    let text = text.trim();
    if let Ok(v) = text.parse::<f64>() {
        return Some(v);
    }
    let negative = text.starts_with('-');
    let mut parts = text.trim_start_matches(['+', '-']).split([':', ' ', 'h', 'm', 's', 'd']).filter(|p| !p.is_empty());
    let a: f64 = parts.next()?.parse().ok()?;
    let b: f64 = parts.next().map_or(Some(0.0), |p| p.parse().ok())?;
    let c: f64 = parts.next().map_or(Some(0.0), |p| p.parse().ok())?;
    let v = a + b / 60.0 + c / 3600.0;
    let v = if hours { v * 15.0 } else { v };
    Some(if negative { -v } else { v })
}

/// `platesolve` takes the options of the suite (`-ra= -dec= -pixelscale= -fov= -solver=`) and the
/// line of the reference: `platesolve [-force] [ra,dec] [-focal=] [-pixelsize=] [-noflip] [-order=]
/// [-radius=] [-limitmag=[+-]] [-nocache] [-catalog=] [-nocrop] [-downscale] [-disto=]
/// [-localasnet [-blindpos] [-blindres]]`.
fn parse_platesolve(args: &[String]) -> Result<Value> {
    let bad = |a: &str| Error::param("platesolve", format!("Invalid argument to {a}, aborting."));
    let mut centre: Option<(f64, f64)> = None;
    // the SIP order of the settings of the reference, 3
    let (mut focal, mut pixel_size, mut order, mut limitmag, mut limitmag_delta) = (None, None, 3_i64, 0.0_f64, 0.0_f64);
    let (mut downscale, mut nocrop, mut localasnet, mut blindpos, mut blindres) = (false, false, false, false, false);
    let (mut catalog, mut disto): (Option<String>, Option<String>) = (None, None);
    let mut notes: Vec<String> = Vec::new();
    let mut rest: Vec<String> = Vec::new();
    for a in args {
        if !a.starts_with('-') && a.contains(',') {
            let (ra, dec) = a.split_once(',').ok_or_else(|| bad(a))?;
            let (Some(ra), Some(dec)) = (centre_coordinate(ra, ra.contains([':', 'h', ' '])), centre_coordinate(dec, false)) else {
                return Err(Error::param("platesolve", "Could not parse target coordinates"));
            };
            centre = Some((ra, dec));
        } else if let Some(v) = a.strip_prefix("-focal=") {
            focal = Some(v.parse::<f64>().ok().filter(|f| *f > 0.0).ok_or_else(|| bad(a))?);
        } else if let Some(v) = a.strip_prefix("-pixelsize=") {
            pixel_size = Some(v.parse::<f64>().ok().filter(|f| *f > 0.0).ok_or_else(|| bad(a))?);
        } else if let Some(v) = a.strip_prefix("-order=") {
            order = v.parse::<i64>().ok().filter(|o| (1..=5).contains(o)).ok_or_else(|| bad(a))?;
        } else if let Some(v) = a.strip_prefix("-limitmag=") {
            // a signed value moves the magnitude the solver would choose
            let m: f64 = v.parse().map_err(|_| bad(a))?;
            if v.starts_with(['+', '-']) {
                limitmag_delta = m;
            } else {
                limitmag = m;
            }
        } else if matches!(a.as_str(), "-force" | "-noflip" | "-nocache" | "-noreg") {
            // every call solves anew; the frame is never flipped by the solver
        } else if a == "-downscale" {
            downscale = true;
        } else if a == "-nocrop" {
            nocrop = true;
        } else if a == "-blindpos" {
            blindpos = true;
        } else if a == "-blindres" {
            blindres = true;
        } else if a.eq_ignore_ascii_case("-localasnet") {
            if catalog.is_some() {
                notes.push("Specifying a catalog has no effect for astrometry.net solving".into());
            }
            localasnet = true;
        } else if let Some(v) = a.strip_prefix("-catalog=") {
            if !matches!(v, "tycho2" | "nomad" | "gaia" | "localgaia" | "ppmxl" | "bsc" | "apass") {
                return Err(bad(a));
            }
            catalog = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-disto=") {
            if v.is_empty() {
                return Err(bad(a));
            }
            disto = Some(v.to_string());
        } else {
            rest.push(a.clone());
        }
    }
    if focal.is_some() != pixel_size.is_some() {
        return Err(Error::param("platesolve", "-focal= and -pixelsize= must be given together, aborting."));
    }
    let args = rest.as_slice();
    let (ra, dec) = match centre {
        Some(c) => c,
        None => (opt_num(args, "ra", 0.0)?, opt_num(args, "dec", 0.0)?),
    };
    let radius = opt_num(args, "radius", 4.0)?;
    // `get_resolution`: RADCONV x pixel size / focal length
    let pixel_scale = match (focal, pixel_size) {
        (Some(f), Some(px)) => (3600.0 * 180.0 / std::f64::consts::PI) / 1.0e3 * px / f,
        _ => opt_num(args, "pixelscale", 0.0)?,
    };
    let fov = opt_num(args, "fov", 0.0)?;
    // The solver of the suite is the one of Siril (Gaia online); ASTAP is the alternative when it
    // is installed.
    let solver = match words::opt(args, "solver").unwrap_or("native").to_ascii_lowercase().as_str() {
        "astap" => "astap",
        "native" => "native",
        other => return Err(Error::param("solver", format!("{other} is not astap or native, aborting."))),
    };
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(
            "platesolve [ra,dec] [-focal=] [-pixelsize=] [-order=] [-limitmag=[+-]] [-ra=<deg>] [-dec=<deg>] [-radius=<deg>] [-pixelscale=<arcsec/px>] [-fov=<deg>] [-solver=astap|native]",
        ));
    }
    if !localasnet {
        // the solver of the reference cannot be blind
        if blindpos {
            notes.push("Siril internal solver cannot be set blind in position".into());
            blindpos = false;
        }
        if blindres {
            notes.push("Siril internal solver cannot be set blind in resolution".into());
            blindres = false;
        }
    }
    Ok(json!({
        "ra": ra, "dec": dec, "radius": radius, "pixelscale": pixel_scale, "fov": fov, "solver": solver,
        "order": order, "limitmag": limitmag, "limitmag_delta": limitmag_delta,
        "downscale": downscale, "nocrop": nocrop, "catalog": catalog, "disto": disto,
        "localasnet": localasnet, "blindpos": blindpos, "blindres": blindres, "notes": notes,
    }))
}

// ----------------------------------------------------------------------------- ASTAP location

/// TStar `AstapSolver::containsAstapCatalogs`: a folder (or one of its sub-folders) holds ASTAP
/// star catalogues (the D05/D20/D50/D80, H17/H18, V50, W08 sets and their sky-zone files).
fn contains_astap_catalogs(dir: &Path) -> bool {
    fn looks_like_catalogue(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        let ext = Path::new(&lower).extension().and_then(|e| e.to_str()).unwrap_or("");
        let known_ext = matches!(ext, "dat" | "290" | "50" | "opt")
            || ext.ends_with('c') && !ext.is_empty()
            || (ext.starts_with('g') || ext.starts_with('h')) && ext.len() > 1
            || (!ext.is_empty() && ext.chars().all(|c| c.is_ascii_digit()));
        let known_prefix =
            ["d05_", "d20_", "d50_", "d80_", "h17_", "h18_", "v50_", "w08_", "g05_", "tyc"].iter().any(|p| lower.starts_with(p));
        known_prefix || (known_ext && lower.chars().next().is_some_and(|c| "dhgqvwt".contains(c)))
    }
    let files_in = |d: &Path| -> bool {
        std::fs::read_dir(d).ok().is_some_and(|rd| {
            rd.flatten().any(|e| e.file_type().is_ok_and(|t| t.is_file()) && looks_like_catalogue(&e.file_name().to_string_lossy()))
        })
    };
    if !dir.is_dir() {
        return false;
    }
    files_in(dir) || std::fs::read_dir(dir).ok().is_some_and(|rd| rd.flatten().any(|e| e.path().is_dir() && files_in(&e.path())))
}

/// The folder of the running executable.
fn app_dir() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// TStar `AstapSolver::getAstapExecutable`: the executable set in the Settings (the command line
/// variant next to a configured GUI binary is preferred), else the copy shipped next to the
/// application, else the usual installations of each system.
pub(crate) fn astap_executable(e: &Engine) -> Option<String> {
    if let Some(p) = tool_path(e, "core.astap_exe", "ASTROT_ASTAP_EXE") {
        let path = PathBuf::from(&p);
        // a macOS application bundle: the binary inside it
        if p.trim_end_matches('/').ends_with(".app") {
            let inner = path.join("Contents/MacOS/astap");
            if inner.is_file() {
                return Some(inner.to_string_lossy().into_owned());
            }
        }
        if path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("astap.exe")) {
            let cli = path.with_file_name("astap_cli.exe");
            if cli.is_file() {
                return Some(cli.to_string_lossy().into_owned());
            }
        }
        return Some(p);
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = app_dir() {
        if cfg!(windows) {
            candidates.extend([dir.join("deps/astap_cli.exe"), dir.join("deps/astap.exe")]);
        } else if cfg!(target_os = "macos") {
            candidates.extend([
                dir.join("../Resources/deps/astap"),
                dir.join("../Resources/deps/astap_cli"),
                dir.join("../Resources/astap"),
                dir.join("astap"),
            ]);
        } else {
            candidates.extend([dir.join("deps/astap_cli"), dir.join("deps/astap")]);
        }
    }
    let system: &[&str] = if cfg!(windows) {
        &[
            "C:/Program Files/astap/astap_cli.exe",
            "C:/Program Files (x86)/astap/astap_cli.exe",
            "C:/Program Files/astap/astap.exe",
            "C:/Program Files (x86)/astap/astap.exe",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "/Applications/ASTAP.app/Contents/MacOS/astap",
            "/usr/local/opt/astap/bin/astap",
            "/usr/local/opt/astap/astap",
            "/usr/local/bin/astap",
            "/opt/homebrew/bin/astap",
        ]
    } else {
        &["/opt/astap/astap_cli", "/opt/astap/astap", "/usr/local/bin/astap_cli", "/usr/local/bin/astap", "/usr/bin/astap"]
    };
    candidates.extend(system.iter().map(PathBuf::from));
    candidates.into_iter().find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned())
}

/// TStar `AstapSolver::getAstapDatabasePath`: the folder set in the Settings when it holds the
/// catalogues (or its `Databases` sub-folder does), else the folder of the ASTAP executable,
/// else the usual installation folders of each system.
pub(crate) fn astap_database(e: &Engine) -> Option<String> {
    let usable = |p: &Path| -> Option<PathBuf> {
        if contains_astap_catalogs(p) {
            Some(p.to_path_buf())
        } else if contains_astap_catalogs(&p.join("Databases")) {
            Some(p.join("Databases"))
        } else {
            None
        }
    };
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = tool_path(e, "core.astap_db", "ASTROT_ASTAP_DB") {
        candidates.push(PathBuf::from(p));
    }
    if let Some(dir) = astap_executable(e).and_then(|x| Path::new(&x).parent().map(Path::to_path_buf)) {
        candidates.push(dir.clone());
        if cfg!(target_os = "macos") {
            candidates.extend([dir.join("../Resources/Databases"), dir.join("../Resources")]);
        }
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    if cfg!(windows) {
        candidates.extend(["C:/Program Files/astap", "C:/Program Files (x86)/astap", "C:/ASTAP"].map(PathBuf::from));
        if let Some(h) = &home {
            candidates.push(h.join("Documents/ASTAP"));
        }
        if let Some(dir) = app_dir() {
            candidates.extend([dir.join("deps"), dir]);
        }
    } else if cfg!(target_os = "macos") {
        if let Some(dir) = app_dir() {
            candidates.extend([dir.join("../Resources/deps"), dir.join("deps")]);
        }
        candidates
            .extend(["/usr/local/opt/astap", "/opt/homebrew/opt/astap", "/Applications/ASTAP.app/Contents/Resources"].map(PathBuf::from));
        if let Some(h) = &home {
            candidates.push(h.join("Library/Application Support/ASTAP"));
        }
    } else {
        candidates.extend(["/opt/astap", "/usr/share/astap", "/usr/local/share/astap"].map(PathBuf::from));
    }
    candidates.iter().find_map(|p| usable(p)).map(|p| p.to_string_lossy().into_owned())
}

fn exec_platesolve(e: &mut Engine, p: &Value) -> Result<Outcome> {
    if p.get("solver").and_then(Value::as_str) == Some("native") {
        return super::native_solve::exec(e, p);
    }
    let exe = astap_executable(e).ok_or_else(|| {
        Error::param("platesolve", "ASTAP was not found: install it, or set its executable in Settings (the native solver needs none).")
    })?;

    let ra = get_d(p, "ra", 0.0);
    let dec = get_d(p, "dec", 0.0);
    let radius = get_d(p, "radius", 4.0);
    let pixel_scale = get_d(p, "pixelscale", 0.0);
    let fov_given = get_d(p, "fov", 0.0);

    let (w, h, mono) = {
        let img = e.image()?;
        astap_luminance(img)
    };
    if w == 0 || h == 0 {
        return Err(Error::param("platesolve", "There is no image to solve."));
    }

    let mut messages: Vec<String> =
        vec![format!("Starting ASTAP solver. Center: {}, {} Radius: {} deg", fmt_g(ra), fmt_g(dec), fmt_g(radius))];

    // The scale of the field, from the shorter side and the pixel scale. TStar narrows very wide
    // fields a little, because the solver is more stable with a smaller search window.
    let mut fov = if pixel_scale > 0.0 { w.min(h) as f64 * pixel_scale / 3600.0 } else { 0.0 };
    if fov_given > 0.0 {
        fov = fov_given;
    } else if fov > 12.0 {
        let reduced = fov * 0.92;
        messages.push(format!(
            "Large field detected: reducing the search window from {} to {} deg for stability",
            fmt_g(fov),
            fmt_g(reduced)
        ));
        fov = reduced;
    }
    if fov > 0.0 {
        messages.push(format!("Calculated field of view (height): {} deg ({}x{} px, {} arcsec/px)", fmt_g(fov), w, h, fmt_g(pixel_scale)));
    }

    // The image the solver is given: a 16 bit TIFF of the stretched luminance, in a private
    // directory, next to the two sidecars ASTAP writes its solution into.
    let dir = TempDir::new("astap")?;
    let tiff = dir.path().join("astap_solve.tif");
    let ini = dir.path().join("astap_solve.ini");
    let wcs = dir.path().join("astap_solve.wcs");
    let mono_img = astrot_core::Image::from_planar(w, h, 1, mono)?;
    let save_opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::U16, ..Default::default() };
    astrot_io::save(&tiff, &mono_img, &save_opts)
        .map_err(|err| Error::param("platesolve", format!("Failed to save the temporary image: {err}")))?;

    let mut common: Vec<String> = vec![
        "-f".to_string(),
        tiff.to_string_lossy().into_owned(),
        "-progress".to_string(),
        "-z".to_string(),
        "0".to_string(),
        "-s".to_string(),
        "500".to_string(),
    ];
    match astap_database(e) {
        Some(db) => {
            messages.push(format!("ASTAP star database: {db}"));
            common.push("-d".to_string());
            common.push(db);
        }
        None => messages.push("Note: ASTAP database not configured, the solver will use its own search paths.".to_string()),
    }
    let extra: Vec<String> = pref_value(e, "paths.astap_extra").unwrap_or_default().split_whitespace().map(str::to_string).collect();

    // The attempts, in the order TStar tries them: the hinted solve with the scale of the field,
    // the same without it, and finally the blind solve over the whole sky.
    let hinted = ra != 0.0 || dec != 0.0;
    let hint: Vec<String> = if hinted {
        vec![
            "-ra".to_string(),
            format!("{:.6}", ra / 15.0),
            "-spd".to_string(),
            format!("{:.6}", dec + 90.0),
            "-r".to_string(),
            format!("{:.2}", radius),
        ]
    } else {
        Vec::new()
    };
    let blind: Vec<String> = vec!["-r".to_string(), format!("{:.1}", BLIND_RADIUS_DEG)];
    let scale: Vec<String> = if fov > 0.0 { vec!["-fov".to_string(), format!("{fov:.4}")] } else { Vec::new() };
    let mut attempts: Vec<(String, Vec<String>)> = Vec::new();
    if hinted {
        attempts.push(("hinted solve (with scale)".to_string(), [hint.clone(), scale.clone(), extra.clone()].concat()));
        if !scale.is_empty() {
            attempts.push(("hinted solve (no scale)".to_string(), [hint, extra.clone()].concat()));
        }
        attempts.push(("blind solve".to_string(), [blind, extra.clone()].concat()));
    } else {
        attempts.push(("blind solve (with scale)".to_string(), [blind.clone(), scale.clone(), extra.clone()].concat()));
        if !scale.is_empty() {
            attempts.push(("blind solve".to_string(), [blind, extra.clone()].concat()));
        }
    }

    let mut solution: Option<PlateSolution> = None;
    for (label, args) in attempts {
        messages.push(format!("ASTAP attempt: {label}"));
        let _ = std::fs::remove_file(&ini);
        let _ = std::fs::remove_file(&wcs);
        let mut argv = common.clone();
        argv.extend(args);
        match run_tool(&exe, &argv, ASTAP_TIMEOUT, "ASTAP") {
            Ok(log) => messages.extend(log),
            Err(err) => {
                messages.push(err.to_string());
                continue;
            }
        }
        if let Some(sol) = parse_astap_sidecar(&ini, h, false) {
            solution = Some(sol);
            break;
        }
        if let Some(sol) = parse_astap_sidecar(&wcs, h, true) {
            solution = Some(sol);
            break;
        }
    }

    let Some(sol) = solution else {
        return Err(Error::param("platesolve", "ASTAP failed to solve the image."));
    };

    messages.push(format!(
        "Plate solved: RA {} deg, Dec {} deg, reference pixel {}, {}",
        fmt_g(sol.crval1),
        fmt_g(sol.crval2),
        fmt_g(sol.crpix1),
        fmt_g(sol.crpix2)
    ));

    // The solution goes into the metadata and the header, the way JSPlateSolvingProcess does it.
    {
        let img = e.image_mut()?;
        img.meta.set("RA", astrot_core::CardValue::Real(sol.crval1), "Right ascension of the centre (deg)");
        img.meta.set("DEC", astrot_core::CardValue::Real(sol.crval2), "Declination of the centre (deg)");
        img.meta.set("CRVAL1", astrot_core::CardValue::Real(sol.crval1), "Right ascension of the reference pixel");
        img.meta.set("CRVAL2", astrot_core::CardValue::Real(sol.crval2), "Declination of the reference pixel");
        img.meta.set("CRPIX1", astrot_core::CardValue::Real(sol.crpix1), "Reference pixel axis 1");
        img.meta.set("CRPIX2", astrot_core::CardValue::Real(sol.crpix2), "Reference pixel axis 2");
        img.meta.set("CD1_1", astrot_core::CardValue::Real(sol.cd1_1), "PC matrix 1_1");
        img.meta.set("CD1_2", astrot_core::CardValue::Real(sol.cd1_2), "PC matrix 1_2");
        img.meta.set("CD2_1", astrot_core::CardValue::Real(sol.cd2_1), "PC matrix 2_1");
        img.meta.set("CD2_2", astrot_core::CardValue::Real(sol.cd2_2), "PC matrix 2_2");
        img.meta.push_history(format!(
            "Plate solve: RA {} deg, Dec {} deg, CRPIX {} {}, CD {} {} {} {}",
            fmt_g(sol.crval1),
            fmt_g(sol.crval2),
            fmt_g(sol.crpix1),
            fmt_g(sol.crpix2),
            fmt_g(sol.cd1_1),
            fmt_g(sol.cd1_2),
            fmt_g(sol.cd2_1),
            fmt_g(sol.cd2_2)
        ));
    }

    Ok(Outcome {
        messages,
        data: Some(json!({
            "ra": sol.crval1,
            "dec": sol.crval2,
            "crpix1": sol.crpix1,
            "crpix2": sol.crpix2,
            "cd1_1": sol.cd1_1,
            "cd1_2": sol.cd1_2,
            "cd2_1": sol.cd2_1,
            "cd2_2": sol.cd2_2,
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, usage, summary, needs_image, parse, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Application, Engine],
        needs_image,
        records_history: true,
        parse,
        exec,
        params: &[],
    };
    vec![
        s(
            "platesolve",
            "platesolve [ra,dec] [-focal=] [-pixelsize=] [-order=] [-limitmag=[+-]] [-ra=<deg>] [-dec=<deg>] [-radius=<deg>] [-pixelscale=<arcsec/px>] [-fov=<deg>] [-solver=astap|native]",
            "Solves the field with ASTAP and writes the solution into the header",
            true,
            parse_platesolve,
            exec_platesolve,
        ),
        CommandSpec {
            aliases: &["removestars", "seqstarnet", "starremoval", "star_removal"],
            needs_image: false,
            ..s(
                "starnet",
                "starnet [-method=net|sequence] [-nostretch] [-stride=256] [-upscale | -upsample=1] [-mask] [-cpu] | starnet seqname",
                "Star removal: the external StarNet++ engine on the image or on a whole sequence",
                true,
                parse_starnet_unified,
                exec_starnet_unified,
            )
        },
        s(
            "graxpert",
            "graxpert [-denoise] [-smoothing=1] [-strength=0.5] [-ai_version=...] [-cpu]",
            "AstroT GraXpert: background extraction or denoising by the external GraXpert tool",
            true,
            parse_graxpert,
            exec_graxpert,
        ),
        CommandSpec {
            aliases: &["aberrationremover"],
            ..s(
                "rar",
                "rar [-model=file.onnx] [-patch=512] [-overlap=64] [-provider=Auto|CPU|CUDA|DirectML|CoreML|WebGPU]",
                "AstroT Residual Aberration Removal: the aberration taken away by an ONNX model run by the worker of the tool",
                true,
                parse_rar,
                exec_rar,
            )
        },
        s(
            "cosmic_clarity",
            "cosmic_clarity [-mode=sharpen|denoise|both|superres|satellite] [-sharpenmode=Both] [-psf=3] [-stellar=0.5] [-nonstellar=0.5] [-luma=0.5] [-color=0.5] [-denoisemode=full|luminance] [-scale=2x|3x|4x] [-satmode=full|luminance] [-sensitivity=0.1] [-noclip] [-cpu]",
            "AstroT Cosmic Clarity: sharpening, denoising or super-resolution by the Cosmic Clarity models",
            true,
            parse_cosmic_clarity,
            exec_cosmic_clarity,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rar_auto_default_and_explicit_cpu_are_preserved() {
        assert_eq!(parse_rar(&[]).unwrap()["provider"], "Auto");
        assert_eq!(parse_rar(&["-provider=CPU".into()]).unwrap()["provider"], "CPU");
        assert_eq!(parse_rar(&["-provider=directml".into()]).unwrap()["provider"], "DirectML");
        assert!(parse_rar(&["-provider=typo".into()]).is_err());
        let params: Value = serde_json::from_str(&cosmic_params_json(&parse_cosmic_clarity(&[]).unwrap(), 1, 1, 1, "/m")).unwrap();
        assert_eq!(params["use_gpu"], true);
        let params: Value =
            serde_json::from_str(&cosmic_params_json(&parse_cosmic_clarity(&["-cpu".into()]).unwrap(), 1, 1, 1, "/m")).unwrap();
        assert_eq!(params["use_gpu"], false);
    }

    #[test]
    fn starnet_upscale_is_the_two_times_factor() {
        assert_eq!(parse_starnet(&[]).unwrap()["upsample"], 1.0);
        assert_eq!(parse_starnet(&["-upscale".into()]).unwrap()["upsample"], 2.0, "Siril -upscale");
        assert_eq!(parse_starnet(&["-upsample=1.5".into()]).unwrap()["upsample"], 1.5);
        assert!(parse_starnet(&["-upsample=9".into()]).is_err(), "a factor above 4 is refused");
        assert!(parse_starnet(&["-upsample=0".into()]).is_err(), "a factor below 0.5 is refused");
    }

    #[test]
    fn private_directories_are_unique_under_concurrency_and_are_cleaned() {
        let threads: Vec<_> = (0..16).map(|_| std::thread::spawn(|| TempDir::new("parallel-test").unwrap())).collect();
        let dirs: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        let paths: Vec<_> = dirs.iter().map(|d| d.path().to_path_buf()).collect();
        let unique: std::collections::HashSet<_> = paths.iter().collect();
        assert_eq!(unique.len(), paths.len());
        for path in &paths {
            std::fs::write(path.join("partial"), b"scratch").unwrap();
        }
        drop(dirs);
        assert!(paths.iter().all(|p| !p.exists()));
    }

    #[test]
    fn nan_and_infinite_output_are_errors() {
        assert!(ensure_finite("test", &[0.0, 1.0]).is_ok());
        assert!(ensure_finite("test", &[f32::NAN]).is_err());
        assert!(ensure_finite("test", &[f32::INFINITY]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn native_process_death_discards_partial_and_retries_cpu() {
        let dir = TempDir::new("crash-test").unwrap();
        let output = dir.path().join("output");
        let (value, warning) = run_with_cpu_retry(true, "Test", |gpu| {
            remove_partial(&output)?;
            if gpu {
                let args = vec![
                    "-c".into(),
                    "printf partial > \"$1\"; kill -KILL $$".into(),
                    "test".into(),
                    output.to_string_lossy().into_owned(),
                ];
                run_tool("sh", &args, 5_000, "Test GPU")?;
                unreachable!("the child is killed")
            } else {
                assert!(!output.exists(), "the CPU must not see partial GPU output");
                std::fs::write(&output, b"cpu result").map_err(|e| Error::io(&output, e))?;
                Ok(std::fs::read(&output).map_err(|e| Error::io(&output, e))?)
            }
        })
        .unwrap();
        assert_eq!(value, b"cpu result");
        assert!(warning.unwrap().contains("restarted on CPU"));
    }

    #[test]
    fn an_astap_database_folder_is_recognised_by_its_catalogue_files() {
        let dir = scratch("astapdb");
        std::fs::write(dir.join("readme.txt"), b"x").unwrap();
        assert!(!contains_astap_catalogs(&dir));
        let sub = dir.join("Databases");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("d50_0101.1476"), b"x").unwrap();
        assert!(contains_astap_catalogs(&dir), "one level down");
        assert!(contains_astap_catalogs(&sub));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_aiops_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    #[test]
    fn platesolve_reads_the_line_of_siril() {
        let args = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        let v = parse_platesolve(&args("-force 83.82,-5.39 -focal=400 -pixelsize=3.76 -order=3 -limitmag=+1.5 -nocache"))
            .expect("the siril line");
        assert_eq!(v["ra"], json!(83.82));
        assert_eq!(v["dec"], json!(-5.39));
        let scale = v["pixelscale"].as_f64().expect("scale");
        assert!((scale - 206.264_806_247 * 3.76 / 400.0).abs() < 1e-9, "{scale}");
        assert_eq!(v["order"], json!(3));
        assert_eq!(v["limitmag_delta"], json!(1.5));
        let v = parse_platesolve(&args("05:35:16.8,-05:23:24 -limitmag=14")).expect("sexagesimal");
        assert!((v["ra"].as_f64().expect("ra") - 83.82).abs() < 1e-9);
        assert!((v["dec"].as_f64().expect("dec") + (5.0 + 23.0 / 60.0 + 24.0 / 3600.0)).abs() < 1e-9);
        assert_eq!(v["limitmag"], json!(14.0));
        let v = parse_platesolve(&args("-ra=10 -dec=20 -pixelscale=1.5")).expect("the options of the suite");
        assert_eq!((v["ra"].clone(), v["pixelscale"].clone()), (json!(10.0), json!(1.5)));
        assert!(parse_platesolve(&args("-focal=400")).is_err(), "the focal length alone");
        assert!(parse_platesolve(&args("-order=9")).is_err());
        // the options of the reference implementation
        let v = parse_platesolve(&args("-catalog=gaia -nocrop -downscale -disto=d.fit")).expect("read");
        assert_eq!(
            (v["catalog"].clone(), v["nocrop"].clone(), v["downscale"].clone(), v["disto"].clone()),
            (json!("gaia"), json!(true), json!(true), json!("d.fit"))
        );
        assert!(parse_platesolve(&args("-catalog=hipparcos")).is_err());
        let v = parse_platesolve(&args("-blindpos")).expect("read");
        assert_eq!(v["blindpos"], json!(false), "the internal solver cannot be blind");
        let v = parse_platesolve(&args("-localasnet -blindpos -blindres")).expect("read");
        assert_eq!((v["blindpos"].clone(), v["blindres"].clone()), (json!(true), json!(true)));
        assert_eq!(parse_platesolve(&[]).expect("read")["order"], json!(3), "the SIP order of the settings");
    }

    #[test]
    fn cosmic_clarity_reports_a_missing_models_directory_without_faking_output() {
        let mut e = crate::Engine::new();
        e.image = Some(astrot_core::Image::from_planar(8, 8, 1, vec![0.5; 64]).expect("frame"));
        e.prefs.insert("core.cosmic_models_dir".into(), "/definitely/not/a/models/dir".into());
        let err = e.exec_line("cosmic_clarity -mode=sharpen").expect_err("no models, no run");
        let text = err.to_string();
        assert!(text.contains("Cosmic Clarity models not found"), "{text}");
        // The image is untouched: no synthetic smoothing has been substituted for the AI model.
        let data = e.image().expect("image").data();
        assert!(data.iter().all(|&v| (v - 0.5).abs() < 1e-6), "the frame is left alone");
    }

    #[test]
    fn cosmic_clarity_needs_a_bridge_script_and_validates_the_mode() {
        let dir = scratch("cosmic");
        let mut e = crate::Engine::new();
        e.image = Some(astrot_core::Image::from_planar(8, 8, 1, vec![0.5; 64]).expect("frame"));
        e.prefs.insert("core.cosmic_models_dir".into(), dir.to_string_lossy().into_owned());
        e.prefs.insert("core.cosmic_bridge".into(), "/definitely/not/cosmic_bridge.py".into());
        let err = e.exec_line("cosmic_clarity").expect_err("no bridge, no run");
        assert!(err.to_string().contains("Bridge script"), "{}", err);
        assert!(e.exec_line("cosmic_clarity -mode=smooth").is_err(), "a made-up mode is refused");
        assert!(e.exec_line("cosmic_clarity -scale=7x").is_err(), "a made-up scale is refused");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// SASPro Cosmic Clarity Satellite: the satellite pass writes its mode, the clipping of the
    /// trail and its sensitivity; the other modes keep the keys TStar writes.
    #[test]
    fn cosmic_params_json_carries_the_satellite_fields_only_for_the_satellite_mode() {
        let p = parse_cosmic_clarity(&["-mode=satellite".into(), "-satmode=luminance".into(), "-sensitivity=0.2".into(), "-noclip".into()])
            .expect("the parse");
        let text = cosmic_params_json(&p, 10, 10, 3, "/m");
        assert!(text.contains("\"mode\": \"satellite\""), "{text}");
        assert!(text.contains("\"sat_mode\": \"luminance\""), "{text}");
        assert!(text.contains("\"sat_clip_trail\": false"), "{text}");
        assert!(text.contains(&format!("\"sat_sensitivity\": {}", ((0.2f32) as f64))), "{text}");
        assert!(serde_json::from_str::<Value>(&text).is_ok(), "the file is valid JSON: {text}");
        let other = cosmic_params_json(&parse_cosmic_clarity(&["-mode=sharpen".into()]).expect("parse"), 10, 10, 3, "/m");
        assert!(!other.contains("sat_"), "{other}");
        assert!(parse_cosmic_clarity(&["-mode=satellite".into(), "-sensitivity=0.9".into()]).is_err());
    }

    #[test]
    fn cosmic_params_json_carries_the_dialog_fields() {
        let p = parse_cosmic_clarity(&[
            "-mode=superres".into(),
            "-scale=4x".into(),
            "-stellar=0.8".into(),
            "-nonstellar=0.3".into(),
            "-luma=0.7".into(),
            "-color=0.2".into(),
            "-cpu".into(),
        ])
        .expect("the parse");
        let json_text = cosmic_params_json(&p, 100, 50, 3, "/models");
        assert!(json_text.contains("\"mode\": \"superres\""), "{json_text}");
        assert!(json_text.contains("\"scale\": 4"), "{json_text}");
        // The dialog factors are f32 under the hood: compare against their f32 expansion.
        let f32_of = |v: f64| ((v as f32) as f64).to_string();
        assert!(json_text.contains(&format!("\"stellar_amount\": {}", f32_of(0.8))), "{json_text}");
        assert!(json_text.contains(&format!("\"nonstellar_amount\": {}", f32_of(0.3))), "{json_text}");
        assert!(json_text.contains(&format!("\"denoise_luma\": {}", f32_of(0.7))), "{json_text}");
        assert!(json_text.contains(&format!("\"denoise_color\": {}", f32_of(0.2))), "{json_text}");
        assert!(json_text.contains("\"use_gpu\": false"), "{json_text}");
        assert!(json_text.contains("\"models_dir\": \"/models\""), "{json_text}");
        assert!(json_text.contains("\"width\": 100"), "{json_text}");
        assert!(json_text.contains("\"height\": 50"), "{json_text}");
        assert!(json_text.contains("\"channels\": 3"), "{json_text}");
    }

    #[test]
    fn cosmic_params_json_escapes_model_paths() {
        let p = parse_cosmic_clarity(&[]).expect("default params");
        let path = r#"C:\Users\A "quoted"\AstroT\models"#;
        let text = cosmic_params_json(&p, 10, 8, 1, path);
        let parsed: Value = serde_json::from_str(&text).expect("valid JSON on Windows");
        assert_eq!(parsed["models_dir"], path);
    }

    #[test]
    fn the_bridge_script_is_shipped_next_to_the_other_bridges() {
        // starnet_converter.py and graxpert_bridge.py are found through `scripts/`; the Cosmic
        // Clarity bridge must answer the same lookup.
        let repo_bridge = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/cosmic_bridge.py");
        let found =
            if repo_bridge.is_file() { repo_bridge } else { bridge_script("cosmic_bridge.py").expect("the bridge script resolves") };
        let text = std::fs::read_to_string(&found).expect("readable");
        assert!(text.contains("onnxruntime"), "the bridge really runs the models");
        assert!(text.contains("process <params.json>"), "the bridge speaks the engine protocol");
    }
}
