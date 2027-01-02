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
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

// `signals.rs` installs the Ctrl+C handler: that is the one module allowed to
// cross the safety boundary (a `sigaction`/`SetConsoleCtrlHandler` registration
// whose callbacks only store atomic flags). `forbid` cannot be lifted by an
// attribute in a descendant module, so the file-scoped lint of this binary is
// `deny`; the module itself carries `#![deny(unsafe_code)]` for its safe part.
#![deny(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![allow(clippy::print_stdout)]

mod signals;

use std::process::ExitCode;

use astrot_core::{Error, Result, SampleFormat};
use astrot_engine::Engine;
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

/// Execute one line of the command line: a `start_ls -watch_files` session runs its polling
/// loop here, before the next line, until `stop_ls`, Ctrl+C or the window asks it to stop.
fn run_line(e: &mut astrot_engine::Engine, line: &str) -> Result<()> {
    let out = e.exec_line(line)?;
    let Some(rest) = astrot_engine::live_watch_request(&out) else {
        print_outcome(&out);
        return Ok(());
    };
    print_outcome(&out);
    signals::watch_session(Some(e.live_control.clone()));
    let stopped = e.run_live_session(rest, |m| println!("log: {m}"));
    signals::watch_session(None);
    // Ctrl+C belongs to the session that received it, not to the lines that follow.
    signals::clear();
    print_outcome(&stopped?);
    Ok(())
}

/// `astrot-cli live`: run a `start_ls -watch_files` session until it stops.
fn cmd_live(args: &[String]) -> Result<()> {
    // `-session=<file>` (a script whose last line opens the session) or the options of
    // `start_ls` given here; `-frames=N` stops after N stacked frames (`-warmup=MS` waits
    // for the first frame, useful to start a session before the camera writes).
    let mut session: Option<String> = None;
    let mut ls_args: Vec<String> = vec!["-watch_files".into()];
    let (mut want, mut warmup, mut quiet) = (None::<usize>, 0u64, false);
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(v) = a.strip_prefix("-session=") {
            session = Some(v.to_string());
        } else if a == "-session" {
            i += 1;
            session = args.get(i).cloned();
        } else if a == "--quiet" {
            quiet = true;
        } else if a == "-d" {
            i += 1;
        } else if let Some(v) = a.strip_prefix("-frames=") {
            want = Some(v.parse().map_err(|_| Error::param("-frames", "expected a number"))?);
        } else if let Some(v) = a.strip_prefix("-warmup=") {
            warmup = v.parse().map_err(|_| Error::param("-warmup", "expected milliseconds"))?;
        } else if a == "-dark" || a == "-flat" {
            i += 1;
            let v = args.get(i).ok_or_else(|| Error::param(a, "missing value"))?;
            ls_args.push(format!("{a}={v}"));
        } else if a == "-rotate" || a == "-32bits" || a == "-max" || a == "-noreg" || a == "-gradient_removal" {
            ls_args.push(a.clone());
        } else if let Some(v) = a.strip_prefix("-dark=").or_else(|| a.strip_prefix("-flat=")) {
            ls_args.push(a.replace(v, v.trim()));
        } else {
            return Err(Error::param(
                "live",
                "usage: astrot-cli live (-session=<script.atsf> | [-dark=file] [-flat=file] [-rotate] [-32bits] [-max] [-noreg] [-gradient_removal]) [-frames=N] [-warmup=MS] [-d <dir>] [--quiet]",
            ));
        }
        i += 1;
    }
    let mut e = Engine::new();
    if let Some(dir) = flag_value(args, "-d") {
        e.cwd = std::path::PathBuf::from(dir);
    }
    e.enable_preferences();
    if let Some(session) = session {
        return live_script(&mut e, &session, want, warmup, quiet);
    }
    let _ = signals::install();
    if warmup > 0 {
        if !quiet {
            println!("log: waiting {warmup} ms for the first frame");
        }
        std::thread::sleep(std::time::Duration::from_millis(warmup));
    }
    let line = format!("start_ls {}", astrot_engine::words::join(&ls_args));
    let out = e.exec_line(&line)?;
    let Some(rest) = astrot_engine::live_watch_request(&out) else {
        print_outcome(&out);
        return Err(Error::param("live", "the session did not start watching the folder"));
    };
    print_outcome(&out);
    if !quiet {
        println!("log: watching for new frames; Ctrl+C stops the session");
    }
    let control = e.live_control.clone();
    signals::watch_session(Some(control.clone()));
    let mut seen = 0usize;
    let frames_wanted = want;
    let result = e.run_live_session(rest, |m| {
        seen += 1;
        if !quiet {
            println!("log: {m}");
        }
        if frames_wanted.is_some_and(|n| seen >= n) {
            control.request_stop();
        }
    });
    signals::watch_session(None);
    print_outcome(&result?);
    Ok(())
}

/// `astrot-cli live -session=<script>`: the lines of the script that precede `start_ls`
/// run first, the session runs until it stops, then the lines that follow run.
fn live_script(e: &mut Engine, session: &str, want: Option<usize>, warmup: u64, quiet: bool) -> Result<()> {
    let text = astrot_core::textfile::read(session).map_err(|err| Error::io(session, err))?;
    let _ = signals::install();
    let steps = astrot_engine::parse_script(&text)?;
    let opening = steps
        .iter()
        .position(|s| s.words.first().is_some_and(|w| w.eq_ignore_ascii_case("start_ls")) && s.words.iter().any(|w| w == "-watch_files"))
        .ok_or_else(|| Error::param("live", "the session script has no `start_ls -watch_files` line"))?;
    for step in &steps[..opening] {
        print_outcome(&e.exec_line(&astrot_engine::words::join(&step.words))?);
    }
    if warmup > 0 {
        if !quiet {
            println!("log: waiting {warmup} ms for the first frame");
        }
        std::thread::sleep(std::time::Duration::from_millis(warmup));
    }
    let out = e.exec_line(&astrot_engine::words::join(&steps[opening].words))?;
    let Some(rest) = astrot_engine::live_watch_request(&out) else {
        print_outcome(&out);
        return Err(Error::param("live", "the session of the script is not watching the folder"));
    };
    print_outcome(&out);
    if !quiet {
        println!("log: watching for new frames; Ctrl+C stops the session");
    }
    let control = e.live_control.clone();
    signals::watch_session(Some(control.clone()));
    let mut seen = 0usize;
    let result = e.run_live_session(rest, |m| {
        seen += 1;
        if !quiet {
            println!("log: {m}");
        }
        if want.is_some_and(|n| seen >= n) {
            control.request_stop();
        }
    });
    signals::watch_session(None);
    print_outcome(&result?);
    for step in &steps[opening + 1..] {
        print_outcome(&e.exec_line(&astrot_engine::words::join(&step.words))?);
    }
    Ok(())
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
        println!("{:<14} {}{}", c.name, c.summary, alias);
    }
    println!("\n{} commands", e.commands().len());
}

fn cmd_help(name: &str) -> Result<()> {
    let e = Engine::new();
    let c = e.find(name).ok_or_else(|| Error::UnknownCommand(name.into()))?;
    println!("{}\n  usage:   {}", c.summary, c.usage);
    if !c.aliases.is_empty() {
        println!("  aliases: {}", c.aliases.join(", "));
    }
    Ok(())
}

/// The interactive command line: every command of the engine, typed one per line on one session
/// (the loaded image, the working directory and the sequence stay from a line to the next).
/// From a terminal it shows a prompt; from a pipe or a redirected file it runs the lines it reads
/// (`astrot-cli < process.atsf`) and stops at the first error. It ends on `exit`, `quit` or the end
/// of the input.
fn cmd_shell() -> Result<()> {
    use std::io::{BufRead, IsTerminal, Write};
    let interactive = std::io::stdin().is_terminal();
    let mut e = Engine::new();
    e.enable_preferences();
    let _ = signals::install();
    if interactive {
        println!("AstroT {} command line", env!("CARGO_PKG_VERSION"));
        println!("Working directory: {}", e.cwd.display());
        println!("Type `help` for the list of commands, `help <command>` for one of them, `exit` to quit.");
    }
    let stdin = std::io::stdin();
    loop {
        if interactive {
            print!("astrot> ");
            let _ = std::io::stdout().flush();
        }
        let mut line = String::new();
        match stdin.lock().read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(err) => return Err(Error::param("stdin", err.to_string())),
        }
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or_default().to_ascii_lowercase();
        let result = match first.as_str() {
            "exit" | "quit" => break,
            "help" | "?" => match words.next() {
                Some(name) => cmd_help(name),
                None => {
                    cmd_commands(false);
                    println!("`help <command>` shows the usage of one command; `exit` quits.");
                    Ok(())
                }
            },
            "commands" => {
                cmd_commands(false);
                Ok(())
            }
            _ => run_line(&mut e, line),
        };
        // Ctrl+C stops the command that was running, not the command line.
        signals::clear();
        if let Err(err) = result {
            // From a pipe the error ends the run, and the caller prints it.
            if !interactive {
                return Err(err);
            }
            eprintln!("error: {err}");
        }
    }
    Ok(())
}

fn cmd_exec(lines: &[String]) -> Result<()> {
    let mut e = Engine::new();
    e.enable_preferences();
    let _ = signals::install();
    for l in lines {
        run_line(&mut e, l)?;
    }
    Ok(())
}

fn cmd_script(args: &[String]) -> Result<()> {
    check_args("script", args, &["-d"], &[], 1)?;
    let file = args.first().ok_or_else(|| Error::param("script", "missing script file"))?;
    let text = astrot_core::textfile::read(file).map_err(|e| Error::io(file, e))?;
    let mut e = Engine::new();
    e.enable_preferences();
    if let Some(i) = args.iter().position(|a| a == "-d") {
        let dir = args.get(i + 1).ok_or_else(|| Error::param("-d", "missing directory"))?;
        e.cwd = std::path::PathBuf::from(dir);
    }
    let _ = signals::install();
    // Messages of the lines that ran are printed even when a later line fails (as the engine logs).
    for line in astrot_engine::parse_script(&text)? {
        run_line(&mut e, &astrot_engine::words::join(&line.words))?;
    }
    Ok(())
}

/// Refuses what a subcommand does not know: an option misspelt must not be ignored. `valued` take
/// the word that follows them, `alone` take none, and at most `names` words name files.
fn check_args(sub: &str, args: &[String], valued: &[&str], alone: &[&str], names: usize) -> Result<()> {
    let mut given = 0;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if valued.contains(&a.as_str()) {
            if it.next().is_none() {
                return Err(Error::param(a.as_str(), "missing value"));
            }
        } else if a.len() > 1 && a.starts_with('-') {
            if !alone.contains(&a.as_str()) {
                return Err(Error::param(sub, format!("unknown option {a}; `astrot-cli {sub} --help` lists them")));
            }
        } else {
            given += 1;
            if given > names {
                return Err(Error::param(sub, format!("`{a}` is one word too many; `astrot-cli {sub} --help` shows the usage")));
            }
        }
    }
    Ok(())
}

fn flag_value<'a>(args: &'a [String], f: &str) -> Option<&'a String> {
    args.iter().position(|a| a == f).and_then(|i| args.get(i + 1))
}

/// Preset format: `[{"command": "asinh", "params": {...}}, ...]` (the engine CommandSpec style).
fn cmd_preset(args: &[String]) -> Result<()> {
    check_args("preset", args, &["-i", "-o"], &[], 1)?;
    let file = args.first().ok_or_else(|| Error::param("preset", "missing preset file"))?;
    let text = astrot_core::textfile::read(file).map_err(|e| Error::io(file, e))?;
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
        astrot_io::save_as_shown(o, e.image()?, &astrot_io::SaveOptions::default())?;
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
    check_args("convert", args, &["-f"], &[], 2)?;
    let (src, dst) = match args {
        [a, b, ..] => (a, b),
        _ => return Err(Error::param("convert", "usage: astrot-cli convert <in> <out> [-f 8|16|32|32f|64f]")),
    };
    let sample = match flag_value(args, "-f") {
        Some(f) => SampleFormat::parse(f).ok_or_else(|| Error::param("-f", "unknown sample format"))?,
        None => SampleFormat::F32,
    };
    let img = astrot_io::load(src)?;
    astrot_io::save_as_shown(dst, &img, &astrot_io::SaveOptions { sample, ..Default::default() })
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
    if missing > 0 { Err(Error::param("data", format!("{missing} artifact(s) missing"))) } else { Ok(()) }
}

/// Render the reference's viewer display transform of an image to PNG (what the image window shows).
/// `render <in> <out.png> [--mode linear|auto|histogram|arcsinh|sqrt|log] [--unlinked]
///  [--median 0.25] [--invert] [--false-color] [--channel rgb|r|g|b] [--max WxH]`
fn cmd_render(args: &[String]) -> Result<()> {
    check_args("render", args, &["--mode", "--median", "--channel", "--max"], &["--unlinked", "--invert", "--false-color", "--table"], 2)?;
    use astrot_stretch::display::{ChannelView, DisplayMode, DisplayOptions};
    let (src, dst) = match args {
        [a, b, ..] => (a, b),
        _ => return Err(Error::param("render", "usage: astrot-cli render <in> <out.png> [options]")),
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
        lock: None,
    };
    let img = astrot_io::load(std::path::Path::new(src))?;
    let d = astrot_ui::viewcolor::render(&img, &opt);
    // The rows on screen as the interface and `savepng` show them: a bottom-up image is drawn
    // with its last row on top.
    let mut rgba = d.rgba;
    if !img.meta.display_top_down {
        let row = d.width * 4;
        rgba = rgba.chunks_exact(row).rev().flatten().copied().collect();
    }
    let png = astrot_ui::Rgba { width: d.width, height: d.height, data: rgba }.to_png().map_err(|e| Error::param("png", e))?;
    astrot_core::atomic::save(dst, png).map_err(|e| Error::Io { path: dst.into(), source: e })?;
    println!("wrote {dst} ({}x{}, step {})", d.width, d.height, d.step);
    Ok(())
}

/// Drive the real AstroT UI headlessly with a JSON-lines tour (control-protocol requests) and
/// write PNG snapshots (`ui.screenshot {"path": ...}` lines, plus the final frame to `-o`).
fn cmd_snapshot(args: &[String]) -> Result<()> {
    check_args("snapshot", args, &["--script", "-o", "--size", "--scale"], &[], 0)?;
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
        astrot_core::atomic::save(path, png).map_err(|e| Error::Io { path: path.into(), source: e })?;
        println!("wrote {path} ({}x{})", img.width, img.height);
        Ok(())
    };
    if let Some(script) = script {
        let text = astrot_core::textfile::read(script).map_err(|e| Error::Io { path: script.into(), source: e })?;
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

/// What `astrot-cli --help` prints.
const USAGE: &str = "\
AstroT command line

usage: astrot-cli [subcommand]      without a subcommand the interactive command line opens

  commands [--json]                 every engine command, as text or JSON
  help <command>                    usage and options of one engine command
  exec \"line\" ...                   run engine command lines in order
  script <file.atsf>                run a command script
  preset <file.json>                apply a preset
  shell                             the interactive command line
  parse <line>                      parse a command line without running it
  info <image>                      the metadata of an image
  convert <in> <out> [-f 8|16|32|32f|64f]
  render <in> <out.png> [options]   render an image to a display file
  live [options]                    live stacking
  snapshot [options]                draw the interface without a window
  data                              check the runtime data
  --version                         the version

`astrot-cli <subcommand> --help` shows the options of one of them.";

/// What `astrot-cli <subcommand> --help` prints; `None` for a word that is no subcommand.
fn usage_of(sub: &str) -> Option<&'static str> {
    Some(match sub {
        "commands" => "usage: astrot-cli commands [--json]\n\n  --json   the list as JSON, with the parameters of each command",
        "help" => "usage: astrot-cli help [command]",
        "exec" => "usage: astrot-cli exec \"line\" ...\n\nEach argument is one command line, quoted: astrot-cli exec \"load M42\" \"stat\"",
        "script" => "usage: astrot-cli script <file.atsf> [-d folder]\n\n  -d folder   the working folder of the script",
        "preset" => {
            "usage: astrot-cli preset <file.json> [-i image] [-o image]\n\n  -i image   the image the preset starts from\n  -o image   where the result is saved"
        }
        "shell" => "usage: astrot-cli shell",
        "parse" => "usage: astrot-cli parse \"line\" ...",
        "info" => "usage: astrot-cli info <image>",
        "convert" => {
            "usage: astrot-cli convert <in> <out> [-f 8|16|32|32f|64f]\n\nThe extension of <out> gives the format.\n\n  -f format   the samples of the file written; 32f when it is not given"
        }
        "render" => {
            "usage: astrot-cli render <in> <out.png> [options]\n\n  --mode linear|auto|histogram|arcsinh|sqrt|log\n  --median 0.25      the target of auto\n  --unlinked         each channel on its own\n  --channel rgb|r|g|b\n  --max WxH          the largest size\n  --invert\n  --false-color\n  --table            the 16-bit table of the view"
        }
        "live" => {
            "usage: astrot-cli live (-session=<script.atsf> | [-dark=file] [-flat=file] [-rotate] [-32bits] [-max] [-noreg] [-gradient_removal]) [-frames=N] [-warmup=MS] [-d folder] [--quiet]\n\nWatches the working folder and stacks each new frame until Ctrl+C."
        }
        "snapshot" => {
            "usage: astrot-cli snapshot [--script tour.jsonl] [-o file.png] [--size WxH] [--scale S]\n\n  --script file   the requests to play, one JSON object per line\n  -o file         the picture written; snapshot.png when it is not given\n  --size WxH      the size of the window; 1280x800 when it is not given\n  --scale S       the scale of the interface"
        }
        "data" => "usage: astrot-cli data",
        _ => return None,
    })
}

fn run(args: &[String]) -> Result<()> {
    // Without arguments (a double click, or `astrot-cli` typed alone) the command line opens.
    let Some((sub, rest)) = args.split_first() else { return cmd_shell() };
    // the help of a subcommand comes before its work: nothing is run and nothing is written
    if rest.iter().any(|a| a == "--help" || a == "-h")
        && let Some(usage) = usage_of(sub)
    {
        println!("{usage}");
        return Ok(());
    }
    match sub.as_str() {
        "--version" | "-V" => {
            println!("astrot-cli {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "--help" | "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        "help" if rest.is_empty() => {
            println!("{USAGE}");
            Ok(())
        }
        "commands" => {
            check_args("commands", rest, &[], &["--json"], 0)?;
            cmd_commands(rest.iter().any(|a| a == "--json"));
            Ok(())
        }
        "help" => cmd_help(rest.first().map(String::as_str).unwrap_or_default()),
        "shell" => cmd_shell(),
        "exec" => cmd_exec(rest),
        "parse" => cmd_parse(rest),
        "script" => cmd_script(rest),
        "preset" => cmd_preset(rest),
        "info" => check_args("info", rest, &[], &[], 1)
            .and_then(|()| cmd_info(rest.first().ok_or_else(|| Error::param("info", "missing image"))?)),
        "convert" => cmd_convert(rest),
        "live" => cmd_live(rest),
        "snapshot" => cmd_snapshot(rest),
        "render" => cmd_render(rest),
        "data" => cmd_data(),
        other => Err(Error::UnknownCommand(other.to_string())),
    }
}

fn main() -> ExitCode {
    let code = run_cli();
    astrot_core::scratch::end();
    code
}

/// A reader that closes the output before the end (`astrot-cli commands | head`) is not an error:
/// the command line ends there, as the other tools do.
fn leave_when_nobody_reads() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if info.payload().downcast_ref::<String>().is_some_and(|m| m.starts_with("failed printing to std")) {
            astrot_core::scratch::end();
            std::process::exit(0);
        }
        previous(info);
    }));
}

fn run_cli() -> ExitCode {
    // The session log first (a file only when a warning, an error or a panic is written), so a
    // panic escaped during the start-up still lands in a file. The hook of the logger writes the
    // payload, place, thread and backtrace and chains to the previous hook; dispatch and file
    // import/export are additionally wrapped in catch_unwind, so user data is kept.
    astrot_core::logger::init(astrot_core::logger::Config::cli(env!("CARGO_PKG_VERSION")));
    astrot_core::logger::install_panic_hook();
    leave_when_nobody_reads();
    // Ctrl+C stops a live stacking loop instead of killing the session outright.
    let _ = signals::install();
    astrot_core::host::raise_file_limit();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The console of the reference: every line is printed while the commands run, and every
    // line but the progress reports (which replace each other) goes to the log file as well.
    astrot_core::live::install(|kind, line| {
        let file = |line: &str| astrot_core::logger::log(astrot_core::logger::Level::Info, "CLI", line);
        match kind {
            astrot_core::live::Kind::Log => {
                println!("log: {line}");
                file(line);
            }
            astrot_core::live::Kind::Progress => println!("progress: {line}"),
            astrot_core::live::Kind::Raw => {
                println!("{line}");
                file(line);
            }
            astrot_core::live::Kind::Rewrite => {
                use std::io::Write as _;
                print!("\r{line}");
                let _ = std::io::stdout().flush();
            }
            astrot_core::live::Kind::RewriteEnd => {
                println!("\r{line}");
                file(line);
            }
        }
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }

    /// `--help` after a subcommand only prints: nothing is read, run or written.
    #[test]
    fn the_help_of_a_subcommand_does_nothing_else() {
        let subcommands =
            ["commands", "help", "exec", "script", "preset", "shell", "parse", "info", "convert", "render", "live", "snapshot", "data"];
        for sub in subcommands {
            assert!(USAGE.contains(&format!("\n  {sub} ")), "{sub} is not in the list");
            assert!(usage_of(sub).unwrap().starts_with(&format!("usage: astrot-cli {sub}")), "{sub}");
            for help in ["--help", "-h"] {
                run(&words(&format!("{sub} {help}"))).unwrap();
            }
        }
        assert!(!std::path::Path::new("snapshot.png").exists());
        assert!(run(&words("nothing --help")).is_err());
    }

    #[test]
    fn wrong_options_are_errors() {
        for line in [
            "snapshot --hlep",
            "snapshot picture.png",
            "snapshot -o",
            "convert a.fit b.fit -g 16",
            "convert a.fit b.fit c.fit",
            "render a.fit b.png --inverted",
            "script a.atsf -x",
            "preset a.json -x",
            "info a.fit b.fit",
            "commands --jsn",
        ] {
            let said = run(&words(line)).unwrap_err().to_string();
            assert!(said.contains("--help") || said.contains("missing value"), "{line}: {said}");
        }
    }
}
