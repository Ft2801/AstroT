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
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use astrot_core::cfmt::fmt_g;
use astrot_core::paths::native;
use astrot_core::{Error, Image, Result};
use astrot_ops::ai_tools::{self, MtfParams};
use serde_json::{Value, json};

use super::external_tools::{Program, ProgramPath, check_program, resolve_program};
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
/// and ONNX Runtime, like the reference's `deps/python`), else the [`DEFAULT_PYTHON`] of the path. A
/// configured interpreter that is missing is an error and not a fall back, as in the reference.
pub(super) fn python_exe(e: &Engine) -> Result<String> {
    match tool_path(e, "core.python_exe", "ASTROT_PYTHON") {
        Some(p) if Path::new(&p).exists() => Ok(p),
        Some(p) => Err(Error::param("python", format!("The configured Python interpreter was not found.\nExpected path: {p}"))),
        None => match bundled_python().or_else(super::ai_runtime::installed) {
            Some(p) => Ok(p.to_string_lossy().into_owned()),
            // the unit tests run on the Python of the path
            None if super::ai_runtime::offered() && !cfg!(test) => Err(Error::param("python", super::ai_runtime::MISSING)),
            None => Ok(DEFAULT_PYTHON.to_string()),
        },
    }
}

/// The options the bridge scripts start with: text in UTF-8 and every line at once, and for the
/// interpreter of AstroT nothing of another Python of the computer (its variables, the packages of
/// the user), which would be loaded in place of the right ones. One chosen by the user keeps them.
fn python_lead(e: &Engine) -> Vec<String> {
    let own = tool_path(e, "core.python_exe", "ASTROT_PYTHON").is_none();
    let words: &[&str] = if own { &["-u", "-X", "utf8", "-E", "-s"] } else { &["-u", "-X", "utf8"] };
    words.iter().map(|w| (*w).to_string()).collect()
}

/// [`run_tool`] for a bridge script and its arguments.
fn run_bridge(e: &Engine, python: &str, script: &[String], timeout_ms: u64, label: &str) -> Result<Vec<String>> {
    run_tool(python, &[python_lead(e), script.to_vec()].concat(), timeout_ms, label)
}

/// Whether the interpreter is one chosen by the user or part of this package.
pub(super) fn own_python(e: &Engine) -> bool {
    tool_path(e, "core.python_exe", "ASTROT_PYTHON").is_some() || bundled_python().is_some()
}

/// Whether a command runs on the AI components: the ones that start a program of their own only
/// when that program is there, since without it they stop before.
pub fn uses_ai_components(e: &Engine, command: &str) -> bool {
    let found = |pref: &str, env: &str, program: Program| resolve_program(tool_path(e, pref, env).as_deref(), program).is_ok();
    let command = e.find(command).map_or(command, |spec| spec.name);
    match command {
        "graxpert" => found("core.graxpert_path", "ASTROT_GRAXPERT_EXE", Program::GraXpert),
        "starnet" | "seqstarnet" => found("core.starnet_exe", "ASTROT_STARNET_EXE", Program::StarNet),
        _ => matches!(command, "cosmic_clarity" | "cosmic_setup" | "rar" | "pyscript"),
    }
}

/// Where a bridge script of `scripts/` is looked for: `ASTROT_SCRIPTS_DIR`, the installation
/// directory and the working directory, the three places the reference searches too.
pub(super) fn bridge_script(name: &str) -> Option<PathBuf> {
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
            let path = astrot_core::scratch::folder().join(format!("astrot-{tag}-{}-{}-{id}", std::process::id(), now_millis()));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self(native(&path.canonicalize().unwrap_or(path)))),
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

/// Start `program` and wait for it, killing it when it is silent for longer than `timeout_ms`.
///
/// The standard output and the standard error are merged, as the runners of the reference do with
/// `QProcess::MergedChannels`: every line reaches the console while the tool runs, with no window
/// of its own, and the lines are returned so that the caller can put them in the log.
/// The percentage a progress line of an external tool carries (`Working: 8.3%`, `12% finished`,
/// `Progress: 40 %`), as a fraction.
fn percentage(line: &str) -> Option<f64> {
    let at = line.rfind('%')?;
    // A share in brackets is a figure of the log, `(0.3%)`.
    if line[at + 1..].starts_with(')') {
        return None;
    }
    let before = line[..at].trim_end();
    let from =
        before.rfind(|c: char| !(c.is_ascii_digit() || c == '.')).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
    let value = before[from..].parse::<f64>().ok()?;
    (0.0..=100.0).contains(&value).then_some(value / 100.0)
}

fn run_tool(program: &str, args: &[String], timeout_ms: u64, label: &str) -> Result<Vec<String>> {
    run_tool_in(None, program, args, timeout_ms, label)
}

/// The output of a program among the messages of its command, unless the console has printed it
/// already while the program ran.
pub(super) fn add_output(messages: &mut Vec<String>, output: Vec<String>) {
    if !astrot_core::live::active() {
        messages.extend(output);
    }
}

/// [`run_tool`] with the folder the program starts in.
fn run_tool_in(folder: Option<&Path>, program: &str, args: &[String], timeout_ms: u64, label: &str) -> Result<Vec<String>> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if let Some(folder) = folder {
        cmd.current_dir(folder);
    }
    // no deadline when the time limits of the long operations are removed (core.no_time_limits)
    let silence = crate::limits::process_limit(Duration::from_millis(timeout_ms));
    let minutes = silence.unwrap_or_default().as_secs() / 60;
    let title = label.to_string();
    let (status, lines) = super::proc::run_live_watch(
        cmd,
        program,
        label,
        silence,
        || Error::param(label, format!("{label} was stopped: it gave no sign of life for {minutes} minutes.")),
        move |line| {
            if let Some(done) = percentage(line) {
                astrot_core::live::progress(&title, done);
            }
        },
    )?;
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
    match super::gpu_retry::attempt(gpu, |e| matches!(e, Error::Cancelled), run) {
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

/// `JSStarNetProcess`: star removal with StarNet++. `-nostretch` sends the data as it is
/// instead of applying the auto-stretch on linear input. The external program uses
/// the graphics card, or the processor when there is none.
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
    let stride = opt_int(args, "stride", 256)?;
    // The engine `-upscale` is the 2x enlargement; `-upsample=` gives the factor itself.
    let upsample = if words::flag(args, "upscale") { 2.0 } else { opt_num(args, "upsample", 1.0)? };
    if !(upsample.is_finite() && (MIN_UPSAMPLE..=MAX_UPSAMPLE).contains(&upsample)) {
        return Err(Error::param("upsample", format!("the factor must be between {MIN_UPSAMPLE} and {MAX_UPSAMPLE}")));
    }
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err("starnet [-stretch|-nostretch] [-stride=256] [-upscale | -upsample=1] [-mask] [-nostarmask]"));
    }
    // The files a script reads after this line: `starless_<name>` and `starmask_<name>`.
    let files = if words::flag(args, "nostarmask") { "starless" } else { "both" };
    Ok(json!({ "linear": linear, "mask": mask, "stride": stride, "upsample": upsample, "files": files }))
}

/// Writes `image` in the working folder as `<prefix><name of the loaded file>`; an image that comes
/// from no file has no name to give.
fn save_beside(e: &mut Engine, prefix: &str, image: Image) -> Result<Vec<String>> {
    let Some(stem) = e.image_path.as_deref().and_then(astrot_core::paths::image_stem) else {
        return Ok(Vec::new());
    };
    let (shown, path) = (e.image.replace(image), e.image_path.clone());
    let saved = e.exec_json("save", &json!({ "path": format!("{prefix}{stem}") }));
    e.image = shown;
    e.image_path = path;
    Ok(saved?.messages)
}

/// The limits of the StarNet scale factor (the engine `-upscale` is 2).
const MIN_UPSAMPLE: f64 = 0.5;
const MAX_UPSAMPLE: f64 = 4.0;

fn exec_starnet(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let linear = get_b(p, "linear", true);
    let stride = get_i(p, "stride", 256);
    let upsample = p.get("upsample").and_then(Value::as_f64).unwrap_or(1.0);
    if !(upsample.is_finite() && (MIN_UPSAMPLE..=MAX_UPSAMPLE).contains(&upsample)) {
        return Err(Error::param("upsample", format!("the factor must be between {MIN_UPSAMPLE} and {MAX_UPSAMPLE}")));
    }
    let mut messages: Vec<String> = Vec::new();
    let program = match resolve_program(tool_path(e, "core.starnet_exe", "ASTROT_STARNET_EXE").as_deref(), Program::StarNet) {
        Ok((exe, note)) => {
            messages.extend(note);
            exe
        }
        Err(problem) => return Err(Error::param("starnet", problem)),
    };

    let img = e.image()?;
    let (ow, oh, oc) = (img.width(), img.height(), img.channels());
    if oc != 1 && oc != 3 {
        return Err(Error::param("starnet", "Unsupported channel count for StarNet++."));
    }
    let interleaved = img.to_interleaved();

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

    // The engine `starnet -upscale`: the stretched image is enlarged before StarNet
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
    let converter = bridge_script("starnet_converter.py").ok_or_else(|| Error::param("starnet", "Converter script not found."))?;
    let raw_output = dir.path().join("starnet_output.raw");
    let python = python_exe(e)?;
    let expected_rgb = run_w * run_h * 3 * 4;
    let expected_mono = run_w * run_h * 4;
    let program = &program;
    let run = || {
        remove_partial(&output_file)?;
        remove_partial(&raw_output)?;
        let args = ai_tools::starnet_args_for_executable(program, &input_file.to_string_lossy(), &output_file.to_string_lossy(), stride);
        // the older StarNet reads its weights from the current folder: it starts from its own
        let home = Path::new(program).parent().filter(|d| d.is_dir());
        let mut log = run_tool_in(home, program, &args, 10 * MINUTE, "StarNet")?;
        if !output_file.is_file() {
            return Err(Error::param("starnet", "StarNet did not produce an output file."));
        }
        let conv_args = vec![
            converter.to_string_lossy().into_owned(),
            output_file.to_string_lossy().into_owned(),
            raw_output.to_string_lossy().into_owned(),
        ];
        log.extend(run_bridge(e, &python, &conv_args, 2 * MINUTE, "Output conversion")?);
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
    };
    let (log, bytes) = run()?;
    add_output(&mut messages, log);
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
    let mut out: Vec<f32> = crate::parx::map_collect(bytes.as_chunks::<4>().0, |b| f32::from_le_bytes(*b));
    messages.push(format!("Output peak value: {}", fmt_g(f64::from(crate::parx::extremes(&out).1.max(-1e9)))));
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
            let star_mask = e.image()?.with_data(ow, oh, oc, Image::from_interleaved(ow, oh, oc, &star_mask)?.into_data())?;
            e.extra_views.push(("_starmask".into(), star_mask));
        } else {
            messages.push("ERR: Dimension mismatch for mask.".into());
        }
    }
    let files = p.get("files").and_then(Value::as_str).unwrap_or_default();
    if files == "both" && out.len() == interleaved.len() {
        let mut stars = e.image()?.clone();
        stars.replace_data(ow, oh, oc, Image::from_interleaved(ow, oh, oc, &ai_tools::star_mask(&interleaved, &out))?.into_data())?;
        messages.extend(save_beside(e, "starmask_", stars)?);
    }
    let out = Image::from_interleaved(ow, oh, out_c, &out)?;
    let img = e.image_mut()?;
    img.replace_data(ow, oh, out_c, out.into_data())?;
    if !files.is_empty() {
        let starless = e.image()?.clone();
        messages.extend(save_beside(e, "starless_", starless)?);
    }
    Ok(Outcome { messages, data: Some(json!({ "channels": out_c, "stride": stride })) })
}

// ----------------------------------------------------------------- graxpert

/// `JSGraXpertProcess`: background extraction (the default) or denoising by GraXpert.
fn parse_graxpert(args: &[String]) -> Result<Value> {
    let denoise = words::flag(args, "denoise");
    let gpu = !words::flag(args, "cpu");
    let smoothing = opt_num(args, "smoothing", 0.1)?;
    let strength = opt_num(args, "strength", 0.1)?;
    let ai_version = words::opt(args, "ai_version").unwrap_or("Latest (auto)").to_string();
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err("graxpert [-denoise] [-smoothing=0.1] [-strength=0.1] [-ai_version=...] [-cpu]"));
    }
    Ok(json!({ "denoise": denoise, "smoothing": smoothing, "strength": strength, "ai_version": ai_version, "gpu": gpu }))
}

/// GraXpert uses an output derived from the input name, sometimes with a
/// different extension. All matching files live in the private staging folder.
fn graxpert_outputs(input: &Path, dir: &Path) -> Result<Vec<PathBuf>> {
    let stem = format!("{}_GraXpert.", astrot_core::paths::image_stem(input).unwrap_or_default());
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
    let smoothing = get_f(p, "smoothing", 0.1) as f64;
    let strength = get_f(p, "strength", 0.1) as f64;
    let ai_version = p.get("ai_version").and_then(Value::as_str).unwrap_or("Latest (auto)").to_string();
    let gpu = get_b(p, "gpu", true);
    let (exe, note) = resolve_program(tool_path(e, "core.graxpert_path", "ASTROT_GRAXPERT_EXE").as_deref(), Program::GraXpert)
        .map_err(|problem| Error::param("graxpert", problem))?;

    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let mut interleaved = img.to_interleaved();
    let mut messages: Vec<String> = note.into_iter().collect();
    // GraXpert squeezes an image that leaves 0..1 into it and gives it back squeezed: it is done
    // here instead, and undone on the result.
    let range = unit_range(&mut interleaved);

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
    let log = run_bridge(e, &python, &save_args, MINUTE, "Bridge")?;
    add_output(&mut messages, log);

    messages.push("Running GraXpert...".into());
    let raw_result = dir.path().join("result.raw");
    let ((log, (ow, oh, oc), mut out), warning) = run_with_cpu_retry(gpu, "GraXpert", |use_gpu| {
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
        let conversion_log = run_bridge(e, &python, &load_args, MINUTE, "Bridge")?;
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
    add_output(&mut messages, log);
    if let Some((low, span)) = range {
        crate::parx::each_mut(&mut out[..], |v| *v = *v * span + low);
    }
    let out = Image::from_interleaved(ow, oh, oc, &out)?;
    let img = e.image_mut()?;
    img.replace_data(ow, oh, oc, out.into_data())?;
    messages.push(format!("GraXpert: {ow}x{oh} {oc}ch"));
    Ok(Outcome { messages, data: Some(json!({ "width": ow, "height": oh, "channels": oc })) })
}

/// Brings data that leaves 0..1 into it; gives the minimum and the span to undo it with.
fn unit_range(data: &mut [f32]) -> Option<(f32, f32)> {
    let (low, high) = crate::parx::extremes(data);
    let span = high - low;
    if (low >= 0.0 && high <= 1.0) || !span.is_finite() || span <= 0.0 {
        return None;
    }
    crate::parx::each_mut(data, |v| *v = ((*v - low) / span).clamp(0.0, 1.0));
    Some((low, span))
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

/// `JSRARProcess` with `RARRunner::run`: the Aberration Remover, an ONNX model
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
        .ok_or_else(|| Error::param("rar", "The model of the Aberration Remover is not on this computer: download it with the button of its window, or with the command download_rar."))?;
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
        let log = run_bridge(e, &python, &a, 20 * MINUTE, "AI worker")?;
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
    add_output(&mut messages, log);
    messages.push(format!("Loaded RAW result: {expected} bytes."));
    let out = Image::from_interleaved(w, h, c, &out)?;
    let img = e.image_mut()?;
    img.replace_data(w, h, c, out.into_data())?;
    Ok(Outcome { messages, data: Some(json!({ "patch": patch, "overlap": overlap, "provider": provider })) })
}

// ----------------------------------------------------------------- cosmic_clarity

/// The modes of Cosmic Clarity in the order of the dialog, each a sub-command of its `cc`
/// command line.
const COSMIC_SUBCOMMANDS: [&str; 7] = ["sharpen", "denoise", "both", "superres", "satellite", "darkstar", "correct"];
const COSMIC_USAGE: &str = "cosmic_clarity [-mode=sharpen|denoise|both|superres|satellite|darkstar|correct] [-sharpenmode=Both] [-psf=3] [-stellar=0.5] [-nonstellar=0.5] [-noautopsf] [-separate_sharpen] [-stellarcorrect=sharpen_only|correct_only|correct_sharpen] [-luma=0.5] [-color=0.5] [-denoisemode=full|luminance] [-separate_denoise] [-tempstretch] [-scale=2x|3x|4x] [-satmode=full|luminance] [-sensitivity=0.1] [-noclip] [-starmode=unscreen|additive] [-processing=hybrid_luma_color|mono_per_channel|color_only] [-cpu]";

/// One option of a fixed list, the case of the letters ignored; the spelling of the list is kept.
fn one_of(args: &[String], key: &str, default: &str, allowed: &[&str]) -> Result<String> {
    let v = words::opt(args, key).unwrap_or(default);
    allowed
        .iter()
        .find(|a| a.eq_ignore_ascii_case(v))
        .map(|a| (*a).to_string())
        .ok_or_else(|| Error::param(key, format!("{v} is not one of {}, aborting.", allowed.join(", "))))
}

/// Sharpening, denoising, both, super-resolution, satellite trail removal, star removal
/// (DarkStar) or aberration correction with the Cosmic Clarity models.
fn parse_cosmic_clarity(args: &[String]) -> Result<Value> {
    let mode = match words::opt(args, "mode").unwrap_or("sharpen").to_ascii_lowercase().as_str() {
        "sharpen" => 0,
        "denoise" => 1,
        "both" => 2,
        "superres" | "super-resolution" | "superresx" => 3,
        "satellite" | "satellite_removal" => 4,
        "darkstar" | "starremoval" => 5,
        "correct" | "aberration" => 6,
        other => {
            return Err(Error::param("mode", format!("{other} is not one of {}, aborting.", COSMIC_SUBCOMMANDS.join(", "))));
        }
    };
    let sat_sensitivity = opt_num(args, "sensitivity", 0.1)?;
    if !(0.01..=0.5).contains(&sat_sensitivity) {
        return Err(Error::param("sensitivity", "the clipping sensitivity is between 0.01 and 0.5, aborting."));
    }
    let psf = opt_num(args, "psf", 3.0)?;
    if !(1.0..=8.0).contains(&psf) {
        return Err(Error::param("psf", "the non-stellar PSF is between 1 and 8, aborting."));
    }
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(COSMIC_USAGE));
    }
    Ok(json!({
        "mode": mode,
        "sharpenmode": one_of(args, "sharpenmode", "Both", &["Both", "Stellar Only", "Non-Stellar Only"])?,
        "stellar": opt_num(args, "stellar", 0.5)?,
        "nonstellar": opt_num(args, "nonstellar", 0.5)?,
        "psf": psf,
        "autopsf": !words::flag(args, "noautopsf"),
        "separate_sharpen": words::flag(args, "separate_sharpen"),
        "stellarcorrect": one_of(args, "stellarcorrect", "sharpen_only", &["sharpen_only", "correct_only", "correct_sharpen"])?,
        "denoisemode": one_of(args, "denoisemode", "full", &["full", "luminance"])?,
        "luma": opt_num(args, "luma", 0.5)?,
        "color": opt_num(args, "color", 0.5)?,
        "separate_denoise": words::flag(args, "separate_denoise"),
        "tempstretch": words::flag(args, "tempstretch"),
        "scale": one_of(args, "scale", "2x", &["2x", "3x", "4x"])?,
        "satmode": one_of(args, "satmode", "full", &["full", "luminance"])?,
        "sat_clip": !words::flag(args, "noclip"),
        "sat_sensitivity": sat_sensitivity,
        "starmode": one_of(args, "starmode", "unscreen", &["unscreen", "additive"])?,
        "processing": one_of(args, "processing", "hybrid_luma_color", &["hybrid_luma_color", "mono_per_channel", "color_only"])?,
        "gpu": !words::flag(args, "cpu"),
    }))
}

/// The arguments of `cc <mode>` for the parameters of the dialog: only the options of the mode.
fn cosmic_cli_args(p: &Value, input: &str, output: &str, gpu: bool) -> Vec<String> {
    let mode = get_i(p, "mode", 0).clamp(0, 6) as usize;
    let s = |k: &str, d: &str| p.get(k).and_then(Value::as_str).unwrap_or(d).to_string();
    let n = |k: &str, d: f64| format!("{}", get_f(p, k, d));
    let b = |k: &str, d: bool| get_b(p, k, d);
    let mut a: Vec<String> = ["cc", COSMIC_SUBCOMMANDS[mode], "-i", input, "-o", output].map(String::from).to_vec();
    a.push(if gpu { "--gpu" } else { "--no-gpu" }.into());
    let mut opt = |k: &str, v: String| {
        a.push(k.into());
        a.push(v);
    };
    if mode == 0 || mode == 2 {
        opt("--sharpening-mode", s("sharpenmode", "Both"));
        opt("--stellar-amount", n("stellar", 0.5));
        opt("--nonstellar-amount", n("nonstellar", 0.5));
        opt("--nonstellar-psf", n("psf", 3.0));
        opt("--stellar-correct-mode", s("stellarcorrect", "sharpen_only"));
    }
    if mode == 1 || mode == 2 {
        opt("--denoise-luma", n("luma", 0.5));
        opt("--denoise-color", n("color", 0.5));
        opt("--denoise-mode", s("denoisemode", "full"));
    }
    match mode {
        3 => opt("--scale", s("scale", "2x").trim_end_matches(['x', 'X']).to_string()),
        4 => {
            opt("--mode", s("satmode", "full"));
            opt("--sensitivity", n("sat_sensitivity", 0.1));
        }
        5 => {
            opt("--star-removal-mode", s("starmode", "unscreen"));
            opt("--processing-path", s("processing", "hybrid_luma_color"));
        }
        _ => {}
    }
    if mode == 0 || mode == 2 {
        a.push(if b("autopsf", true) { "--auto-psf" } else { "--no-auto-psf" }.into());
        if b("separate_sharpen", false) {
            a.push("--sharpen-channels-separately".into());
        }
    }
    if (mode == 1 || mode == 2) && b("separate_denoise", false) {
        a.push("--separate-channels".into());
    }
    if mode == 4 {
        a.push(if b("sat_clip", true) { "--clip-trail" } else { "--no-clip-trail" }.into());
    }
    if matches!(mode, 0 | 1 | 2 | 6) && b("tempstretch", false) {
        a.push("--temp-stretch".into());
    }
    a
}

/// Cosmic Clarity run by its own `cc` command line in the bundled Python: the image goes out as a
/// float32 TIFF and comes back as a float32 TIFF, the log on the console. On first use the AI
/// runtime and the models are installed automatically ([`super::external_tools::cosmic_setup`]).
const COSMIC_NO_RUNTIME: &str = "The AI runtime of Cosmic Clarity is incomplete: click Repair in Settings > Cosmic Clarity (or run cosmic_setup -repair), then run Cosmic Clarity again.";

pub(super) fn exec_cosmic_clarity(e: &mut Engine, p: &Value) -> Result<Outcome> {
    // the image is checked before anything is installed
    e.image()?;
    let python = python_exe(e)?;
    super::ai_runtime::tie_cosmic_runtime(Path::new(&python));
    if !super::external_tools::cosmic_ready() {
        super::external_tools::cosmic_setup(e, false)?;
    }
    let lead: Vec<String> = ["-u", "-X", "utf8", "-I", "-m", super::external_tools::COSMIC_MODULE].map(String::from).to_vec();
    let mut messages: Vec<String> = Vec::new();
    if let Some(models) = super::external_tools::cosmic_models_dir() {
        messages.push(format!("Models: {}", models.display()));
    }

    let dir = TempDir::new("cosmic")?;
    let input = dir.path().join("cc_input.tif");
    let output = dir.path().join("cc_output.tif");
    let opts = astrot_io::SaveOptions {
        format: Some(astrot_io::FileFormat::Tiff),
        sample: astrot_core::SampleFormat::F32,
        ..astrot_io::SaveOptions::default()
    };
    astrot_io::save(&input, e.image()?, &opts)?;
    let (in_path, out_path) = (input.to_string_lossy().into_owned(), output.to_string_lossy().into_owned());

    // Without its AI runtime the suite fails the same way on the CPU: no second attempt then.
    let mut no_runtime = false;
    let attempt = run_with_cpu_retry(get_b(p, "gpu", true), "Cosmic Clarity", |use_gpu| {
        if no_runtime {
            return Err(Error::Message(COSMIC_NO_RUNTIME.into()));
        }
        remove_partial(&output)?;
        let mut args = lead.clone();
        args.extend(cosmic_cli_args(p, &in_path, &out_path, use_gpu));
        let log = run_tool(&python, &args, 60 * MINUTE, "Cosmic Clarity").map_err(|err| {
            if err.to_string().contains("runtime is not installed or is incomplete") {
                no_runtime = true;
                Error::Message(COSMIC_NO_RUNTIME.into())
            } else {
                err
            }
        })?;
        if !output.is_file() {
            return Err(Error::param("cosmic_clarity", "Cosmic Clarity wrote no output image."));
        }
        let out = astrot_io::load_as_stored(&output)?;
        ensure_finite("cosmic_clarity", out.data())?;
        Ok((log, out))
    });
    let ((log, out), warning) = match attempt {
        Err(_) if no_runtime => return Err(Error::Message(COSMIC_NO_RUNTIME.into())),
        other => other?,
    };
    if let Some(warning) = warning {
        messages.push(warning);
    }
    add_output(&mut messages, log.into_iter().filter(|l| !l.starts_with("PROGRESS:")).collect());
    let (w, h, c) = (out.width(), out.height(), out.channels());
    let img = e.image_mut()?;
    let before = (img.width(), img.height());
    img.replace_data(w, h, c, out.into_data())?;
    if before != (w, h) {
        // super-resolution: the solution follows the enlarged pixels
        super::geometry::scale_wcs(&mut img.meta, before, (w, h));
    }
    messages.push(format!("Done: {w}x{h} {c}ch"));
    Ok(Outcome { messages, data: Some(json!({ "width": w, "height": h, "channels": c })) })
}

// ----------------------------------------------------------------- small helpers

fn write_f32(path: &Path, data: &[f32]) -> Result<()> {
    let bytes = crate::parx::map_collect(data, |v| v.to_le_bytes());
    std::fs::write(path, bytes.as_flattened()).map_err(|e| Error::io(path, e))
}

fn read_f32(path: &Path) -> Result<Vec<f32>> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    if bytes.len() % 4 != 0 {
        return Err(Error::format("raw", format!("{} is not a float32 file", path.display())));
    }
    Ok(crate::parx::map_collect(bytes.as_chunks::<4>().0, |b| f32::from_le_bytes(*b)))
}

fn ensure_finite(label: &str, samples: &[f32]) -> Result<()> {
    if crate::parx::any(samples, |v| !v.is_finite()) {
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
// Ported from the reference: src/astrometry/AstapSolver.cpp builds the ASTAP command line and reads the
// two sidecars the solver writes, src/scripting/JSProcesses.cpp (JSPlateSolvingProcess::executeOn)
// copies the solution into the metadata of the image and syncs it with the header.

/// The radius, in degrees, of the blind solve: the whole sky.
const BLIND_RADIUS_DEG: f64 = 180.0;

/// The timeout of one ASTAP attempt. The reference gives the solver two minutes per attempt.
const ASTAP_TIMEOUT: u64 = 2 * MINUTE;

/// The luminance that is handed to the solver. The reference averages the first three channels, clamps the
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
    let (min_v, max_v) = crate::parx::extremes(&mono);
    let range = max_v - min_v;
    if range > 1e-6 {
        crate::parx::each_mut(&mut mono[..], |v| {
            *v = (*v - min_v) / range;
        });
    }
    (w, h, mono)
}

/// The number at the beginning of `text`: an optional sign, digits, an optional fraction and an
/// optional exponent, which is what the expression the reference uses to read a header accepts.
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

/// One keyword of a FITS style header, `KEY     =              value / comment`. The reference takes the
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

/// The solution ASTAP wrote, in the top down raw memory coordinates the reference keeps, which is why the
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

/// One coordinate of the centre given to `platesolve` (the engine `parse_wcs_image_center_coord`):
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
    // The solver of the suite is the one of the engine (Gaia online); ASTAP is the alternative when it
    // is installed.
    let solver = match words::opt(args, "solver").unwrap_or("native").to_ascii_lowercase().as_str() {
        "astap" => "astap",
        "native" => "native",
        other => return Err(Error::param("solver", format!("{other} is not astap or native, aborting."))),
    };
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(
            "platesolve [ra,dec] [-force] [-noflip] [-focal=] [-pixelsize=] [-order=] [-limitmag=[+-]] [-catalog=] [-disto=] [-downscale] [-nocrop] [-nocache] [-noreg] [-localasnet [-blindpos] [-blindres]] [-ra=<deg>] [-dec=<deg>] [-radius=<deg>] [-pixelscale=<arcsec/px>] [-fov=<deg>] [-solver=astap|native]",
        ));
    }
    if !localasnet {
        // the solver of the reference cannot be blind
        if blindpos {
            notes.push("The internal solver cannot be set blind in position".into());
            blindpos = false;
        }
        if blindres {
            notes.push("The internal solver cannot be set blind in resolution".into());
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

/// `AstapSolver::containsAstapCatalogs`: a folder (or one of its sub-folders) holds ASTAP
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

/// `AstapSolver::getAstapExecutable`: the executable set in the Settings (the command line
/// variant next to a configured GUI binary is preferred), else the copy shipped next to the
/// application, else the usual installations of each system.
pub(crate) fn astap_executable(e: &Engine) -> Option<String> {
    // The program of the Settings, or the one inside the folder or the macOS bundle they name. An
    // installer or a file that is gone does not hide the installed program.
    if let Some(p) = tool_path(e, "core.astap_exe", "ASTROT_ASTAP_EXE")
        && let ProgramPath::Ready(path) = check_program(&p, Program::Astap)
    {
        let p = path.to_string_lossy().into_owned();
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
            r"C:\Program Files\astap\astap_cli.exe",
            r"C:\Program Files (x86)\astap\astap_cli.exe",
            r"C:\Program Files\astap\astap.exe",
            r"C:\Program Files (x86)\astap\astap.exe",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "/Applications/ASTAP.app/Contents/MacOS/astap_cli",
            "/Applications/ASTAP.app/Contents/MacOS/astap",
            "/usr/local/bin/astap_cli",
            "/opt/homebrew/bin/astap_cli",
            "/usr/local/opt/astap/bin/astap",
            "/usr/local/opt/astap/astap",
            "/usr/local/bin/astap",
            "/opt/homebrew/bin/astap",
        ]
    } else {
        &[
            "/opt/astap/astap_cli",
            "/opt/astap/astap",
            "/usr/local/bin/astap_cli",
            "/usr/local/bin/astap",
            "/usr/bin/astap_cli",
            "/usr/bin/astap",
        ]
    };
    candidates.extend(system.iter().map(PathBuf::from));
    candidates
        .into_iter()
        .find(|p| p.is_file())
        // any other folder of the system or of the `PATH`
        .or_else(|| super::external_tools::find_program(&["astap_cli", "astap"], &["astap"]))
        .map(|p| native(&p).to_string_lossy().into_owned())
}

/// `AstapSolver::getAstapDatabasePath`: the folder set in the Settings when it holds the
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
        candidates.extend([r"C:\Program Files\astap", r"C:\Program Files (x86)\astap", r"C:\ASTAP"].map(PathBuf::from));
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
    candidates.iter().find_map(|p| usable(p)).map(|p| native(&p).to_string_lossy().into_owned())
}

pub(crate) fn exec_platesolve(e: &mut Engine, p: &Value) -> Result<Outcome> {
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

    // The scale of the field, from the shorter side and the pixel scale. The reference narrows very wide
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

    // The attempts, in the order the reference tries them: the hinted solve with the scale of the field,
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
    // 0 makes ASTAP look for the field itself, and not take it from a header that may be wrong
    let any_scale = vec!["-fov".to_string(), "0".to_string()];
    let mut attempts: Vec<(String, Vec<String>)> = Vec::new();
    if hinted {
        attempts.push(("hinted solve (with scale)".to_string(), [hint.clone(), scale.clone(), extra.clone()].concat()));
        if !scale.is_empty() {
            attempts.push(("hinted solve (no scale)".to_string(), [hint, any_scale.clone(), extra.clone()].concat()));
        }
        attempts.push(("blind solve".to_string(), [blind, any_scale, extra.clone()].concat()));
    } else {
        attempts.push(("blind solve (with scale)".to_string(), [blind.clone(), scale.clone(), extra.clone()].concat()));
        if !scale.is_empty() {
            attempts.push(("blind solve".to_string(), [blind, any_scale, extra.clone()].concat()));
        }
    }

    let mut solution: Option<PlateSolution> = None;
    for (label, args) in attempts {
        messages.push(format!("ASTAP attempt: {label}"));
        astrot_core::live::flush(&mut messages);
        let _ = std::fs::remove_file(&ini);
        let _ = std::fs::remove_file(&wcs);
        let mut argv = common.clone();
        argv.extend(args);
        match run_tool(&exe, &argv, ASTAP_TIMEOUT, "ASTAP") {
            Ok(log) => add_output(&mut messages, log),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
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
        // The new solution replaces the old one whole: a distortion or a matrix of an earlier
        // solve left beside it would bend the new one.
        super::cfa::free_wcs_cards(&mut img.meta);
        img.meta.set("CTYPE1", astrot_core::CardValue::Str("RA---TAN".into()), "TAN (gnomonic) projection");
        img.meta.set("CTYPE2", astrot_core::CardValue::Str("DEC--TAN".into()), "TAN (gnomonic) projection");
        img.meta.set("RA", astrot_core::CardValue::Real(sol.crval1), "Right ascension of the center (deg)");
        img.meta.set("DEC", astrot_core::CardValue::Real(sol.crval2), "Declination of the center (deg)");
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
            "platesolve [ra,dec] [-force] [-noflip] [-focal=] [-pixelsize=] [-order=] [-limitmag=[+-]] [-catalog=] [-disto=] [-downscale] [-nocrop] [-nocache] [-noreg] [-localasnet [-blindpos] [-blindres]] [-ra=<deg>] [-dec=<deg>] [-radius=<deg>] [-pixelscale=<arcsec/px>] [-fov=<deg>] [-solver=astap|native]",
            "Solves the field with the native solver, ASTAP or a local astrometry.net and writes the solution into the header",
            true,
            parse_platesolve,
            exec_platesolve,
        ),
        CommandSpec {
            aliases: &["removestars", "seqstarnet", "starremoval", "star_removal"],
            needs_image: false,
            ..s(
                "starnet",
                "starnet [-method=net|sequence] [-stretch|-nostretch] [-stride=256] [-upscale | -upsample=1] [-mask] [-nostarmask] | starnet seqname",
                "Star removal: the external StarNet++ engine on the image or on a whole sequence",
                true,
                parse_starnet_unified,
                exec_starnet_unified,
            )
        },
        s(
            "graxpert",
            "graxpert [-denoise] [-smoothing=0.1] [-strength=0.1] [-ai_version=...] [-cpu]",
            "GraXpert: background extraction or denoising by the external GraXpert tool",
            true,
            parse_graxpert,
            exec_graxpert,
        ),
        CommandSpec {
            aliases: &["aberrationremover"],
            ..s(
                "rar",
                "rar [-model=file.onnx] [-patch=512] [-overlap=64] [-provider=Auto|CPU|CUDA|DirectML|CoreML|WebGPU]",
                "Aberration Remover: the aberration taken away by an ONNX model run by the worker of the tool",
                true,
                parse_rar,
                exec_rar,
            )
        },
        s(
            "cosmic_clarity",
            COSMIC_USAGE,
            "Cosmic Clarity: sharpening, denoising, super-resolution, satellite and star removal, aberration correction",
            true,
            parse_cosmic_clarity,
            exec_cosmic_clarity,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An image that leaves 0..1 goes out inside it and comes back as it was; the others stay.
    #[test]
    fn a_range_beyond_one_is_undone() {
        let before = [-0.25f32, 0.5, 1.75];
        let mut data = before;
        let (low, span) = unit_range(&mut data).unwrap();
        assert_eq!(data, [0.0, 0.375, 1.0]);
        for (v, b) in data.iter().zip(before) {
            assert!((v * span + low - b).abs() < 1e-6);
        }
        assert!(unit_range(&mut [0.0, 1.0]).is_none());
        assert!(unit_range(&mut [2.0, 2.0]).is_none());
    }

    #[test]
    fn the_percentage_of_a_tool_is_read_from_its_lines() {
        for (line, value) in
            [("Working: 8.3%", 0.083), ("12% finished", 0.12), ("Progress: 40 %", 0.4), ("Working: 100.0%", 1.0), ("100%|####| 5/5", 1.0)]
        {
            assert!(percentage(line).is_some_and(|v| (v - value).abs() < 1e-9), "{line}: {:?}", percentage(line));
        }
        for line in ["Done!", "above_one=0 (0%)", "size 250%", "%", "\u{e9}%"] {
            assert_eq!(percentage(line), None, "{line}");
        }
    }

    #[test]
    fn rar_auto_default_and_explicit_cpu_are_preserved() {
        assert_eq!(parse_rar(&[]).unwrap()["provider"], "Auto");
        assert_eq!(parse_rar(&["-provider=CPU".into()]).unwrap()["provider"], "CPU");
        assert_eq!(parse_rar(&["-provider=directml".into()]).unwrap()["provider"], "DirectML");
        assert!(parse_rar(&["-provider=typo".into()]).is_err());
        assert_eq!(parse_cosmic_clarity(&[]).unwrap()["gpu"], true);
        assert_eq!(parse_cosmic_clarity(&["-cpu".into()]).unwrap()["gpu"], false);
    }

    #[test]
    fn starnet_upscale_is_the_two_times_factor() {
        assert_eq!(parse_starnet(&[]).unwrap()["upsample"], 1.0);
        assert_eq!(parse_starnet(&["-upscale".into()]).unwrap()["upsample"], 2.0, "the engine's -upscale");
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
            .expect("the platesolve line");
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

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn cosmic_clarity_validates_its_options() {
        assert!(parse_cosmic_clarity(&args("-mode=smooth")).is_err(), "a made-up mode is refused");
        assert!(parse_cosmic_clarity(&args("-scale=7x")).is_err(), "a made-up scale is refused");
        assert!(parse_cosmic_clarity(&args("-mode=satellite -sensitivity=0.9")).is_err());
        assert!(parse_cosmic_clarity(&args("-psf=9")).is_err());
        assert!(parse_cosmic_clarity(&args("-starmode=screen")).is_err());
        let v = parse_cosmic_clarity(&args("-mode=darkstar -starmode=ADDITIVE")).expect("the case is ignored");
        assert_eq!((v["mode"].clone(), v["starmode"].clone()), (json!(5), json!("additive")));
    }

    #[test]
    fn cosmic_clarity_offline_and_unprepared_leaves_the_image_alone() {
        let mut e = crate::Engine::new();
        e.image = Some(astrot_core::Image::from_planar(8, 8, 1, vec![0.5; 64]).expect("frame"));
        e.online = false;
        if let Err(err) = e.exec_line("cosmic_clarity -mode=sharpen") {
            let text = err.to_string();
            assert!(["offline", "Cosmic Clarity", "AI components"].iter().any(|t| text.contains(t)), "{text}");
        }
        let data = e.image().expect("image").data();
        assert!(data.iter().all(|&v| (v - 0.5).abs() < 1e-6), "the frame is left alone");
    }

    fn cli(line: &str, gpu: bool) -> Vec<String> {
        cosmic_cli_args(&parse_cosmic_clarity(&args(line)).expect("the parse"), "in.tif", "out.tif", gpu)
    }

    #[test]
    fn cosmic_cli_carries_only_the_options_of_the_mode() {
        let a = cli("-mode=sharpen -stellar=0.8 -noautopsf -separate_sharpen -tempstretch", true);
        assert_eq!(&a[..7], ["cc", "sharpen", "-i", "in.tif", "-o", "out.tif", "--gpu"]);
        for want in
            ["--stellar-amount", "0.8", "--no-auto-psf", "--sharpen-channels-separately", "--temp-stretch", "--stellar-correct-mode"]
        {
            assert!(a.iter().any(|x| x == want), "{want} in {a:?}");
        }
        assert!(!a.iter().any(|x| x.starts_with("--denoise")), "{a:?}");
        let d = cli("-mode=denoise -luma=0.7 -denoisemode=luminance -separate_denoise -cpu", false);
        assert!(d.contains(&"--no-gpu".to_string()) && d.contains(&"--separate-channels".to_string()), "{d:?}");
        assert!(!d.iter().any(|x| x.starts_with("--sharpening")), "{d:?}");
        let s = cli("-mode=superres -scale=4x", true);
        assert_eq!(&s[7..], ["--scale", "4"]);
        let sat = cli("-mode=satellite -satmode=luminance -sensitivity=0.2 -noclip", true);
        assert_eq!(&sat[7..], ["--mode", "luminance", "--sensitivity", "0.2", "--no-clip-trail"]);
        let ds = cli("-mode=darkstar -starmode=additive -processing=color_only", true);
        assert_eq!(&ds[7..], ["--star-removal-mode", "additive", "--processing-path", "color_only"]);
        let c = cli("-mode=correct", true);
        assert_eq!(c.len(), 7, "{c:?}");
    }
}
