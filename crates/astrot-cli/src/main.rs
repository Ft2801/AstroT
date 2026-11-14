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
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![allow(clippy::print_stdout)]

use std::process::ExitCode;

use astrot_core::{Error, Result, SampleFormat};
use astrot_engine::{Engine, Origin};
use serde_json::{Value, json};

fn print_outcome(o: &astrot_engine::Outcome) {
    for m in &o.messages {
        println!("log: {m}");
    }
    // A command that reports data prints it as one JSON line, which a caller can parse.
    if let Some(data) = &o.data {
        println!("{}", serde_json::to_string(data).unwrap_or_default());
    }
}

fn origins(o: &[Origin]) -> String {
    o.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>().join(",")
}

fn cmd_commands(json_out: bool) {
    let e = Engine::new();
    if json_out {
        let v: Vec<Value> = e
            .commands()
            .iter()
            .map(|c| {
                json!({
                    "name": c.name, "aliases": c.aliases, "usage": c.usage, "summary": c.summary,
                    "origins": c.origins.iter().map(|o| format!("{o:?}")).collect::<Vec<_>>(),
                    "needs_image": c.needs_image, "records_history": c.records_history,
                    "params_doc": c.params_doc(), "params": c.params
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
        return;
    }
    for c in e.commands() {
        let alias = if c.aliases.is_empty() { String::new() } else { format!(" (aliases: {})", c.aliases.join(", ")) };
        println!("{:<14} {}{}  [{}]", c.name, c.summary, alias, origins(c.origins));
    }
    println!("\n{} commands", e.commands().len());
}

fn cmd_help(name: &str) -> Result<()> {
    let e = Engine::new();
    let c = e.find(name).ok_or_else(|| Error::UnknownCommand(name.into()))?;
    println!("{}\n  usage:   {}\n  origins: {}", c.summary, c.usage, origins(c.origins));
    if !c.aliases.is_empty() {
        println!("  aliases: {}", c.aliases.join(", "));
    }
    Ok(())
}

fn cmd_exec(lines: &[String]) -> Result<()> {
    let mut e = Engine::new();
    e.enable_preferences();
    for l in lines {
        print_outcome(&e.exec_line(l)?);
    }
    Ok(())
}

fn cmd_script(args: &[String]) -> Result<()> {
    let file = args.first().ok_or_else(|| Error::param("script", "missing script file"))?;
    let text = std::fs::read_to_string(file).map_err(|e| Error::io(file, e))?;
    let mut e = Engine::new();
    e.enable_preferences();
    if let Some(i) = args.iter().position(|a| a == "-d") {
        let dir = args.get(i + 1).ok_or_else(|| Error::param("-d", "missing directory"))?;
        e.cwd = std::path::PathBuf::from(dir);
    }
    // Messages of the lines that ran are printed even when a later line fails (as the engine logs).
    let (outs, err) = e.run_script_partial(&text);
    for o in &outs {
        print_outcome(o);
    }
    match err {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

fn flag_value<'a>(args: &'a [String], f: &str) -> Option<&'a String> {
    args.iter().position(|a| a == f).and_then(|i| args.get(i + 1))
}

/// Preset format: `[{"command": "asinh", "params": {...}}, ...]` (the engine CommandSpec style).
fn cmd_preset(args: &[String]) -> Result<()> {
    let file = args.first().ok_or_else(|| Error::param("preset", "missing preset file"))?;
    let text = std::fs::read_to_string(file).map_err(|e| Error::io(file, e))?;
    let steps: Value = serde_json::from_str(&text).map_err(|e| Error::format("JSON", e.to_string()))?;
    let steps = steps.as_array().ok_or_else(|| Error::format("JSON", "preset must be an array"))?;
    let mut e = Engine::new();
    e.enable_preferences();
    if let Some(i) = flag_value(args, "-i") {
        e.image = Some(astrot_io::load(i)?);
    }
    for s in steps {
        let name = s.get("command").and_then(Value::as_str).ok_or_else(|| Error::format("JSON", "step without `command`"))?;
        let params = s.get("params").cloned().unwrap_or_else(|| json!({}));
        print_outcome(&e.exec_json(name, &params)?);
    }
    if let Some(o) = flag_value(args, "-o") {
        astrot_io::save(o, e.image()?, &astrot_io::SaveOptions::default())?;
    }
    Ok(())
}

fn cmd_info(path: &str) -> Result<()> {
    let mut e = Engine::new();
    e.enable_preferences();
    e.image = Some(astrot_io::load(path)?);
    print_outcome(&e.exec_line("info")?);
    print_outcome(&e.exec_line("stat")?);
    Ok(())
}

fn cmd_convert(args: &[String]) -> Result<()> {
    let (src, dst) = match args {
        [a, b, ..] => (a, b),
        _ => return Err(Error::param("convert", "usage: astrot convert <in> <out> [-f 8|16|32|32f|64f]")),
    };
    let sample = match flag_value(args, "-f") {
        Some(f) => SampleFormat::parse(f).ok_or_else(|| Error::param("-f", "unknown sample format"))?,
        None => SampleFormat::F32,
    };
    let img = astrot_io::load(src)?;
    astrot_io::save(dst, &img, &astrot_io::SaveOptions { sample, ..Default::default() })
}

/// Print the canonical name and JSON parameters of console lines without executing them.
fn cmd_parse(lines: &[String]) -> Result<()> {
    let e = Engine::new();
    for line in lines {
        let w = astrot_engine::words::split(line)?;
        let Some((name, args)) = w.split_first() else { continue };
        let (canon, params) = e.parse_words(name, args)?;
        println!("{canon} {params}");
    }
    Ok(())
}

/// Report the runtime data folder and which `data.lock` artefacts are present.
fn cmd_data() -> Result<()> {
    const LOCK: &str = include_str!("../../../data.lock");
    let dir = astrot_core::datadir::find("sample_data.fits").or_else(|| astrot_core::datadir::find("messier.csv"));
    match &dir {
        Some(d) => println!("data folder: {}", d.display()),
        None => println!("data folder: not found (run `cargo xtask data`; searched: {:?})", astrot_core::datadir::candidates()),
    }
    let mut missing = 0;
    for line in LOCK.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let cols: Vec<&str> = line.split('\t').collect();
        let (Some(name), Some(dest)) = (cols.first(), cols.get(5)) else { continue };
        let present = dir.as_ref().map(|d| d.join(dest).exists()).unwrap_or(false);
        if !present {
            missing += 1;
        }
        println!("{} {name:<28} {dest}", if present { "ok     " } else { "MISSING" });
    }
    if missing > 0 { Err(Error::param("data", format!("{missing} artefact(s) missing"))) } else { Ok(()) }
}

/// Render TStar's viewer display transform of an image to PNG (what the image window shows).
/// `render <in> <out.png> [--mode linear|auto|histogram|arcsinh|sqrt|log] [--unlinked]
///  [--median 0.25] [--invert] [--false-color] [--channel rgb|r|g|b] [--max WxH]`
fn cmd_render(args: &[String]) -> Result<()> {
    use astrot_stretch::display::{ChannelView, DisplayMode, DisplayOptions};
    let (src, dst) = match args {
        [a, b, ..] => (a, b),
        _ => return Err(Error::param("render", "usage: render <in> <out.png> [options]")),
    };
    let mode = match flag_value(args, "--mode").map(|s| s.to_ascii_lowercase()).as_deref() {
        None | Some("auto") | Some("autostretch") => DisplayMode::AutoStretch,
        Some("linear") => DisplayMode::Linear,
        Some("histogram") => DisplayMode::Histogram,
        Some("arcsinh") | Some("asinh") => DisplayMode::ArcSinh,
        Some("sqrt") => DisplayMode::Sqrt,
        Some("log") => DisplayMode::Log,
        Some(m) => return Err(Error::param("--mode", format!("unknown display mode {m}"))),
    };
    let channel_view = match flag_value(args, "--channel").map(|s| s.to_ascii_lowercase()).as_deref() {
        None | Some("rgb") => ChannelView::Rgb,
        Some("r") => ChannelView::R,
        Some("g") => ChannelView::G,
        Some("b") => ChannelView::B,
        Some(c) => return Err(Error::param("--channel", format!("unknown channel {c}"))),
    };
    let (max_width, max_height) = match flag_value(args, "--max") {
        Some(s) => {
            let (a, b) = s.split_once('x').ok_or_else(|| Error::param("--max", "expected WIDTHxHEIGHT"))?;
            (astrot_engine::words::uint(a, "width")? as usize, astrot_engine::words::uint(b, "height")? as usize)
        }
        None => (0, 0),
    };
    let target_median = match flag_value(args, "--median") {
        Some(m) => astrot_engine::words::num(m, "median")? as f32,
        None => 0.25,
    };
    let opt = DisplayOptions {
        mode,
        linked: !args.iter().any(|a| a == "--unlinked"),
        target_median,
        inverted: args.iter().any(|a| a == "--invert"),
        false_color: args.iter().any(|a| a == "--false-color"),
        channel_view,
        max_width,
        max_height,
        // `--table`: the 16-bit table of the view with the 24-bit AutoStretch off.
        hd: !args.iter().any(|a| a == "--table"),
    };
    let img = astrot_io::load(std::path::Path::new(src))?;
    let d = astrot_stretch::display::render(&img, &opt);
    let png = astrot_ui::Rgba { width: d.width, height: d.height, data: d.rgba }.to_png().map_err(|e| Error::param("png", e))?;
    std::fs::write(dst, png).map_err(|e| Error::Io { path: dst.into(), source: e })?;
    println!("wrote {dst} ({}x{}, step {})", d.width, d.height, d.step);
    Ok(())
}

/// Drive the real AstroT UI headlessly with a JSON-lines tour (control-protocol requests) and
/// write PNG snapshots (`ui.screenshot {"path": ...}` lines, plus the final frame to `-o`).
fn cmd_snapshot(args: &[String]) -> Result<()> {
    let script = flag_value(args, "--script").map(String::as_str);
    let out = flag_value(args, "-o").map(String::as_str).unwrap_or("snapshot.png");
    let (w, h) = match flag_value(args, "--size") {
        Some(s) => {
            let (a, b) = s.split_once('x').ok_or_else(|| Error::param("--size", "expected WIDTHxHEIGHT"))?;
            (astrot_engine::words::num(a, "width")? as f32, astrot_engine::words::num(b, "height")? as f32)
        }
        None => (1280.0, 800.0),
    };
    let scale = match flag_value(args, "--scale") {
        Some(s) => astrot_engine::words::num(s, "scale")? as f32,
        None => 1.0,
    };
    let mut app = astrot_ui::AstroTApp::new();
    let mut host = astrot_ui::Headless::new(w, h, scale);
    host.frame(&mut app);
    host.frame(&mut app);
    let write = |img: &astrot_ui::Rgba, path: &str| -> Result<()> {
        let png = img.to_png().map_err(|e| Error::param("png", e))?;
        std::fs::write(path, png).map_err(|e| Error::Io { path: path.into(), source: e })?;
        println!("wrote {path} ({}x{})", img.width, img.height);
        Ok(())
    };
    if let Some(script) = script {
        let text = std::fs::read_to_string(script).map_err(|e| Error::Io { path: script.into(), source: e })?;
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with("//") || line.starts_with('#') {
                continue;
            }
            let req: astrot_ui::Request = serde_json::from_str(line).map_err(|e| Error::Script { line: n + 1, reason: e.to_string() })?;
            match app.control(&req.method, &req.params) {
                Ok(astrot_ui::Dispatch::Done(v)) => println!("{} -> {}", req.method, v.to_string().chars().take(160).collect::<String>()),
                Ok(astrot_ui::Dispatch::Host(astrot_ui::HostRequest::Events(ev))) => {
                    host.queue(ev);
                    host.frame(&mut app);
                }
                Ok(astrot_ui::Dispatch::Host(astrot_ui::HostRequest::Frames(k))) => {
                    for _ in 0..k {
                        host.frame(&mut app);
                    }
                }
                Ok(astrot_ui::Dispatch::Host(astrot_ui::HostRequest::Screenshot { path })) => {
                    host.frame(&mut app);
                    host.frame(&mut app);
                    write(&host.render(), path.as_deref().unwrap_or(out))?;
                }
                Err(e) => return Err(Error::Script { line: n + 1, reason: format!("{}: {e}", req.method) }),
            }
            host.frame(&mut app);
        }
    }
    let img = host.snapshot(&mut app, 2);
    write(&img, out)
}

fn run(args: &[String]) -> Result<()> {
    let Some((sub, rest)) = args.split_first() else {
        println!(
            "astrot-cli {} (AstroT, professional astrophotography processing suite): run `astrot-cli commands`",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    };
    match sub.as_str() {
        "--version" | "-V" => {
            println!("astrot-cli {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "commands" => {
            cmd_commands(rest.iter().any(|a| a == "--json"));
            Ok(())
        }
        "help" => cmd_help(rest.first().map(String::as_str).unwrap_or("help")),
        "exec" => cmd_exec(rest),
        "parse" => cmd_parse(rest),
        "script" => cmd_script(rest),
        "preset" => cmd_preset(rest),
        "info" => cmd_info(rest.first().ok_or_else(|| Error::param("info", "missing image"))?),
        "convert" => cmd_convert(rest),
        "snapshot" => cmd_snapshot(rest),
        "render" => cmd_render(rest),
        "data" => cmd_data(),
        other => Err(Error::UnknownCommand(other.to_string())),
    }
}

fn main() -> ExitCode {
    // Last-resort guard: report escaped panics clearly; dispatch and file
    // import/export are additionally wrapped in catch_unwind, so user data is kept.
    std::panic::set_hook(Box::new(|info| eprintln!("astrot-cli: internal error, please report: {info}")));
    // A log file only when a warning, an error or a panic is written.
    astrot_core::logger::init(astrot_core::logger::Config::cli(env!("CARGO_PKG_VERSION")));
    astrot_core::logger::install_panic_hook();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The console of the reference: every line is printed while the commands run.
    astrot_core::live::install(|kind, line| match kind {
        astrot_core::live::Kind::Log => println!("log: {line}"),
        astrot_core::live::Kind::Progress => println!("progress: {line}"),
        astrot_core::live::Kind::Raw => println!("{line}"),
    });
    let code = match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            astrot_core::logger::error("CLI", &format!("{}: {e}", args.join(" ")));
            ExitCode::FAILURE
        }
    };
    astrot_core::logger::shutdown();
    code
}
