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
// -----------------------------------------------------------------------------

use std::path::PathBuf;

use astrot_core::Result;
use astrot_core::path_parse::{self, Mode, Status};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

/// `parse expression [-r]`: the mode of reading looks for the name on the disk, the one of
/// writing builds it from the header.
#[derive(Debug, Serialize, Deserialize)]
struct ParseParams {
    expression: String,
    read: bool,
}

fn parse_parse(args: &[String]) -> Result<Value> {
    let read = match args.len() {
        1 => false,
        2 => {
            if args[1] != "-r" {
                return Err(astrot_core::Error::param("parse", format!("Invalid argument {}, aborting.", args[1])));
            }
            true
        }
        _ => return Err(crate::words::usage_err("parse expression [-r]")),
    };
    ser(&ParseParams { expression: args[0].clone(), read })
}

fn exec_parse(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: ParseParams = de(v)?;
    let mode = if p.read { Mode::Read } else { Mode::Write };
    let meta = e.image.as_ref().map(|i| &i.meta);
    let parsed = path_parse::path_parse(meta, e.sequence.as_deref(), &e.prefs, &p.expression, mode, &e.cwd);
    // `process_parse` logs what went wrong while it was walking the tokens, then the two lines.
    let mut messages = parsed.messages;
    messages.push(format!("String in: {}", p.expression));
    // the engine prints the name it was given back, and `(null)` when the parse was stopped.
    messages.push(format!("String out: {}", parsed.out.as_deref().unwrap_or("(null)")));
    Ok(Outcome {
        messages,
        data: Some(json!({
            "expression": p.expression,
            "out": parsed.out,
            "status": status_code(parsed.status, mode),
        })),
    })
}

/// The number the engine leaves in its `status`: the warnings of the mode that never fails are the
/// errors of the other ones with their sign turned.
fn status_code(status: Status, mode: Mode) -> i32 {
    status as i32 * if mode == Mode::WriteNofail && (status as i32) > 0 { -1 } else { 1 }
}

/// `pyscript [-async] script.py [arguments]`.
#[derive(Debug, Serialize, Deserialize)]
struct PyscriptParams {
    #[serde(default)]
    r#async: bool,
    script: String,
    #[serde(default, deserialize_with = "crate::commands::de_words")]
    arguments: Vec<String>,
}

fn parse_pyscript(args: &[String]) -> Result<Value> {
    let (r#async, rest) = match args.first().map(String::as_str) {
        Some("-async") => (true, &args[1..]),
        _ => (false, args),
    };
    let Some((script, arguments)) = rest.split_first() else {
        return Err(crate::words::usage_err("pyscript [-async] script [args]"));
    };
    ser(&PyscriptParams { r#async, script: script.clone(), arguments: arguments.to_vec() })
}

/// the engine looks for the script where it was named, then in the directories of `gui.script_path`
/// (`find_file_in_directory`), then in the repository of the scripts.
fn find_script(e: &Engine, name: &str) -> Option<PathBuf> {
    let direct = e.resolve(name);
    if direct.exists() {
        return Some(direct);
    }
    e.prefs.get("gui.script_path").into_iter().flat_map(|v| v.split(';')).map(|d| PathBuf::from(d.trim()).join(name)).find(|p| p.exists())
}

/// `pyscript`: the script is given to the Python interpreter of the session (`core.python_exe`,
/// `ASTROT_PYTHON` or the one of the path, the same the AI bridges run), in the working directory
/// of the session, with its arguments. The reference runs it in an embedded interpreter that
/// carries a Python module of its own, which is not reproduced: a script that calls the engine
/// through that module finds it missing, one that works on files runs unchanged.
fn exec_pyscript(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: PyscriptParams = de(v)?;
    let Some(script) = find_script(e, &p.script) else {
        return Err(astrot_core::Error::Io {
            path: PathBuf::from(&p.script),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "script not found"),
        });
    };
    let interpreter = super::ai_ops::python_exe(e)?;
    let output = std::process::Command::new(&interpreter)
        .arg(&script)
        .args(&p.arguments)
        .current_dir(&e.cwd)
        .output()
        .map_err(|err| astrot_core::Error::param("pyscript", format!("Python could not be started ({interpreter}): {err}")))?;
    let mut messages: Vec<String> = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines().chain(String::from_utf8_lossy(&output.stderr).lines()) {
        if !line.trim().is_empty() {
            messages.push(line.to_string());
        }
    }
    let code = output.status.code().unwrap_or(-1);
    if !output.status.success() {
        messages.push(format!("The Python script {} ended with status {code}", script.display()));
        return Err(astrot_core::Error::param("pyscript", messages.join("\n")));
    }
    Ok(Outcome { messages, data: Some(json!({ "script": script.to_string_lossy(), "status": code })) })
}

/// `reloadscripts`: the list of the scripts of the window menu.
fn parse_reloadscripts(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(crate::words::usage_err("reloadscripts"));
    }
    ser(&())
}

/// the engine refreshes the menu of its scripts; headlessly it answers that there is no such menu.
/// AstroT builds the same list here, from the script directories of the session, so that the
/// front end and a script can see what `pyscript` would find. A script is a `.ssf` or `.py`
/// file, and its title is the `#` comment of its first line, as the menu shows it.
fn exec_reloadscripts(e: &mut Engine, _v: &Value) -> Result<Outcome> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(paths) = e.prefs.get("gui.script_path") {
        dirs.extend(paths.split(';').map(|d| PathBuf::from(d.trim())).filter(|d| !d.as_os_str().is_empty()));
    }
    let home_scripts = astrot_core::dirs::home().map(|h| h.join(".astrot").join("scripts")).unwrap_or_default();
    if home_scripts.is_dir() {
        dirs.push(home_scripts);
    }
    let mut scripts: Vec<Value> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for dir in &dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_script =
                path.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("ssf") || x.eq_ignore_ascii_case("py"));
            if !is_script {
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            if !seen.insert(name.clone()) {
                continue;
            }
            let title = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| {
                    text.lines()
                        .find(|l| l.trim_start().starts_with('#'))
                        .map(|l| l.trim_start().trim_start_matches('#').trim().to_string())
                })
                .unwrap_or_else(|| name.clone());
            scripts.push(json!({ "name": name, "title": title, "path": path.to_string_lossy() }));
        }
    }
    Ok(Outcome { messages: vec![format!("{} scripts found", scripts.len())], data: Some(json!({ "scripts": scripts })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "parse",
            aliases: &[],
            usage: "parse expression [-r]",
            summary: "Pipeline parse: the name a sentence of keywords stands for",
            origins: &[Origin::Engine],
            needs_image: false,
            records_history: false,
            parse: parse_parse,
            exec: exec_parse,
            params: &[],
        },
        CommandSpec {
            name: "pyscript",
            aliases: &[],
            usage: "pyscript [-async] script [args]",
            summary: "Pipeline pyscript: run a Python script with the interpreter of the machine",
            origins: &[Origin::Engine],
            needs_image: false,
            records_history: false,
            parse: parse_pyscript,
            exec: exec_pyscript,
            params: &[],
        },
        CommandSpec {
            name: "reloadscripts",
            aliases: &[],
            usage: "reloadscripts",
            summary: "Pipeline reloadscripts: the list of the scripts of the session (`.ssf` and `.py`, with the title of their first comment)",
            origins: &[Origin::Engine],
            needs_image: false,
            records_history: false,
            parse: parse_reloadscripts,
            exec: exec_reloadscripts,
            params: &[],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::CardValue;

    #[test]
    fn reloadscripts_lists_the_scripts_of_the_session() {
        let mut e = Engine::new();
        let dir = std::env::temp_dir().join(format!("astrot-scripts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("one.ssf"), "# A first script\nrequires 1.0.0\n").unwrap();
        std::fs::write(dir.join("two.py"), "print('two')\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "not a script\n").unwrap();
        e.prefs.insert("gui.script_path".into(), dir.display().to_string());
        let out = e.exec_line("reloadscripts").expect("the list");
        let data = out.data.expect("the data");
        let names: Vec<&str> = data["scripts"].as_array().unwrap().iter().filter_map(|s| s["name"].as_str()).collect();
        assert!(names.contains(&"one.ssf") && names.contains(&"two.py"), "{names:?}");
        assert!(!names.contains(&"notes.txt"), "{names:?}");
        let title = data["scripts"].as_array().unwrap().iter().find(|s| s["name"] == "one.ssf").unwrap();
        assert_eq!(title["title"], "A first script");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pyscript_runs_the_interpreter_and_keeps_its_output() {
        let mut e = Engine::new();
        let dir = std::env::temp_dir().join(format!("astrot-pyscript-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        e.cwd = dir.clone();
        std::fs::write(dir.join("hello.py"), "import sys\nprint('hello from python', sys.argv[1])\n").unwrap();
        std::fs::write(dir.join("bad.py"), "raise SystemExit(3)\n").unwrap();
        let out = e.exec_line("pyscript hello.py world").expect("the script runs");
        assert!(out.messages.iter().any(|m| m == "hello from python world"), "{out:?}");
        assert_eq!(out.data.as_ref().expect("the data")["status"], 0);
        let err = e.exec_line("pyscript bad.py").expect_err("a failing script fails the command");
        assert!(err.to_string().contains("status 3"), "{err}");
        assert!(e.exec_line("pyscript nosuch.py").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An engine with the header of a light frame and the directory of the test.
    fn engine(dir: &std::path::Path) -> Engine {
        let mut e = Engine::new();
        e.cwd = dir.to_path_buf();
        e.sequence = Some("m42".to_string());
        let mut img = astrot_core::Image::new(4, 4, 1).expect("the image");
        img.meta.set("FILTER", CardValue::Str("Ha".to_string()), "the filter");
        img.meta.set("EXPTIME", CardValue::Real(30.0), "the exposure");
        img.meta.set("DATE-OBS", CardValue::Str("2024-03-11T23:30:00".to_string()), "the date");
        e.image = Some(img);
        e
    }

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("astrot_parse_cmd_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("the directory");
        d
    }

    #[test]
    fn the_name_of_a_frame_is_built_from_its_header() {
        let d = dir("write");
        let mut e = engine(&d);
        let out = e.exec_line("parse light_$FILTER:%s$_$EXPTIME:%03d$s").expect("the line runs");
        assert_eq!(out.messages, vec!["String in: light_$FILTER:%s$_$EXPTIME:%03d$s", "String out: light_Ha_030s"]);
        let data = out.data.as_ref().expect("the data");
        assert_eq!(data["out"], "light_Ha_030s");
        assert_eq!(data["status"], 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_name_without_a_dollar_comes_back_as_it_was() {
        let d = dir("plain");
        let mut e = engine(&d);
        let out = e.exec_line("parse bias.fit").expect("the line runs");
        assert_eq!(out.messages[1], "String out: bias.fit");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_mode_of_reading_looks_for_the_file() {
        let d = dir("read");
        std::fs::write(d.join("bias_2024-03-11.fit"), b"x").expect("the file");
        std::fs::write(d.join("bias_2024-03-12.fit"), b"x").expect("the file");
        let mut e = engine(&d);
        let out = e.exec_line("parse bias_$*DATE-OBS:dm12$.fit -r").expect("the line runs");
        // The parser joins the directory with the separator of the host (`.\` on Windows).
        let found = std::path::Path::new(".").join("bias_2024-03-11.fit");
        assert_eq!(out.messages[1], format!("String out: {}", found.display()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_keyword_that_is_not_there_stops_the_line() {
        let d = dir("missing");
        let mut e = engine(&d);
        let out = e.exec_line("parse $NOPE:%s$").expect("the line runs");
        assert_eq!(out.messages, vec!["Error code: 4 - Key not found: NOPE - aborting", "String in: $NOPE:%s$", "String out: (null)"]);
        assert_eq!(out.data.as_ref().expect("the data")["out"], Value::Null);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_parse_refuses() {
        let d = dir("refuse");
        let mut e = engine(&d);
        assert!(e.exec_line("parse").is_err());
        assert!(e.exec_line("parse a b c").is_err());
        // Only the second word may be the flag, as in the engine.
        assert!(e.exec_line("parse a -q").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_python_script_is_found_before_it_is_run() {
        let d = dir("script");
        std::fs::write(d.join("do.py"), b"print(1)").expect("the file");
        let mut e = engine(&d);
        let out = e.exec_line("pyscript do.py").expect("the interpreter runs the script");
        assert!(out.messages.iter().any(|m| m == "1"), "{out:?}");
        assert!(e.exec_line("pyscript nope.py").is_err());
        assert!(e.exec_line("pyscript").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
