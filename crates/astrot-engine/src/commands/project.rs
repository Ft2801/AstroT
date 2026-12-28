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

use std::path::Path;

use astrot_core::{Error, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// Marker at the root of a reference stacking project (`StackingProject::resolveProjectFilePath`).
pub(super) const PROJECT_FILE: &str = ".astrot_project.json";

/// The subfolders of the reference project, in creation order.
const PROJECT_DIRS: [&str; 6] = ["biases", "darks", "flats", "lights", "process", "output"];

fn current_isodate() -> String {
    // RFC 3339 of the reference (`Qt::ISODate`): substitute with a compact timestamp that is
    // stable enough for the JSON document (no ISODate formatter in the crate deps).
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let days = seconds / 86_400;
    let time = seconds % 86_400;
    let (mut y, mut m, mut d) = (1970i64, 1u32, days as i64 + 1);
    // Days -> civil date (the only no-dependency path that survives the tests).
    loop {
        let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let days_in_year = if leap { 366 } else { 365 };
        if d > days_in_year {
            d -= days_in_year;
            y += 1;
        } else {
            const DAYS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
            let mut month_len = DAYS[(m - 1) as usize];
            if m == 2 && leap {
                month_len = 29;
            }
            if d > month_len {
                d -= month_len;
                m += 1;
            } else {
                break;
            }
        }
    }
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", time / 3600, (time % 3600) / 60, time % 60)
}

/// Path relative to `root` where possible, absolute otherwise (`QDir::relativeFilePath`). A relative
/// one is stored with `/`, which every system reads: a project can move from one to another.
fn relativize(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => rel.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/"),
        Err(_) => path.to_string_lossy().to_string(),
    }
}

fn parse(new: bool, args: &[String]) -> Result<Value> {
    let positional = words::positionals(args);
    let dir = positional.first().map(|s| (*s).to_owned());
    let mut masters = json!({});
    if new {
        for a in args.iter().filter(|a| a.starts_with("-masters=")) {
            let value = a.trim_start_matches("-masters=");
            for pair in value.split(',') {
                let Some((k, v)) = pair.split_once(':') else {
                    return Err(Error::param("new_project", format!("masters entry '{pair}' must be kind:path")));
                };
                if !matches!(k, "bias" | "dark" | "flat") {
                    return Err(Error::param("new_project", format!("unknown master kind '{k}' (bias|dark|flat expected)")));
                }
                masters[k] = json!(v);
            }
        }
    }
    // dialog_defaults parses the empty defaults string of the ParamTable, so an empty command
    // line must not fail here: the exec validates the mandatory directory instead.
    match positional.len() {
        0 => Ok(json!({ "dir": "", "masters": masters })),
        1 => Ok(json!({ "dir": dir.unwrap_or_default(), "masters": masters })),
        _ => Err(words::usage_err(if new { "new_project <dir> [-masters=bias:path,dark:path,flat:path]" } else { "open_project <dir>" })),
    }
}

pub(crate) fn parse_new_project(args: &[String]) -> Result<Value> {
    parse(true, args)
}

fn parse_open_project(args: &[String]) -> Result<Value> {
    parse(false, args)
}

/// `StackingProject::create`: root, subdirectories, `.`project`.json`.
pub(crate) fn exec_new_project(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let dir_rel = p.get("dir").and_then(Value::as_str).unwrap_or_default();
    if dir_rel.trim().is_empty() {
        return Err(words::usage_err("new_project <dir> [-masters=bias:path,dark:path,flat:path]"));
    }
    let root = e.resolve(dir_rel);
    if root.join(PROJECT_FILE).is_file() {
        return Err(Error::param(
            "new_project",
            format!("A project already exists at this location ({}).", root.join(PROJECT_FILE).display()),
        ));
    }
    if !root.is_dir() {
        std::fs::create_dir_all(&root).map_err(|e| Error::io(&root, e))?;
    }
    for sub in PROJECT_DIRS {
        let d = root.join(sub);
        if !d.is_dir() {
            std::fs::create_dir_all(&d).map_err(|e| Error::io(&d, e))?;
        }
    }
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Project".into());
    let mut masters = json!({});
    if let Some(obj) = p.get("masters").and_then(Value::as_object) {
        for (k, v) in obj {
            let master_path = e.resolve(v.as_str().unwrap_or(""));
            if !master_path.is_file() {
                return Err(Error::param("new_project", format!("master {k} frame not found: {}", master_path.display())));
            }
            masters[k] = json!(relativize(&root, &master_path));
        }
    }
    let doc = json!({ "version": 1, "name": name, "created": current_isodate(), "masters": masters });
    let file = root.join(PROJECT_FILE);
    astrot_core::atomic::save(&file, serde_json::to_string_pretty(&doc).unwrap_or_else(|_| doc.to_string()))
        .map_err(|e| Error::io(&file, e))?;
    e.cwd = root.clone();
    let messages = vec![format!("Project created and activated: {}", root.display())];
    Ok(Outcome { messages, data: Some(json!({ "root": root.to_string_lossy(), "name": name })) })
}

/// `MainWindow::openExistingProject` + `StackingProject::load`.
fn exec_open_project(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let dir_rel = p.get("dir").and_then(Value::as_str).unwrap_or_default();
    if dir_rel.trim().is_empty() {
        return Err(words::usage_err("open_project <dir>"));
    }
    let root = e.resolve(dir_rel);
    let file = root.join(PROJECT_FILE);
    if !file.is_file() {
        return Err(Error::param("open_project", format!("No valid project found at: {}", root.display())));
    }
    let text = std::fs::read_to_string(&file).map_err(|e| Error::io(&file, e))?;
    let doc: Value = serde_json::from_str(&text).map_err(|err| Error::param("open_project", format!("invalid project file: {err}")))?;
    let mut messages: Vec<String> = Vec::new();
    // The subdirectory layout is (re)derived like the reference does after a load.
    for sub in PROJECT_DIRS {
        let d = root.join(sub);
        if !d.is_dir() {
            std::fs::create_dir_all(&d).map_err(|e| Error::io(&d, e))?;
        }
    }
    let mut masters = json!({});
    if let Some(obj) = doc.get("masters").and_then(Value::as_object) {
        for (k, v) in obj {
            let master = root.join(v.as_str().unwrap_or(""));
            masters[k] = json!(master.to_string_lossy());
            if !master.is_file() {
                messages.push(format!("warning: master {k} not found: {}", master.display()));
            }
        }
    }
    e.cwd = root.clone();
    messages.push(format!("Project loaded: {}", doc.get("name").and_then(Value::as_str).unwrap_or("")));
    Ok(Outcome { messages, data: Some(json!({ "root": root.to_string_lossy(), "masters": masters })) })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    fn s(
        n: &'static str,
        u: &'static str,
        summary: &'static str,
        parse: fn(&[String]) -> Result<Value>,
        exec: fn(&mut Engine, &Value) -> Result<Outcome>,
    ) -> CommandSpec {
        CommandSpec {
            name: n,
            aliases: &[],
            usage: u,
            summary,
            origins: &[Origin::Application],
            needs_image: false,
            records_history: false,
            parse,
            exec,
            params: &[],
        }
    }
    vec![s(
        "open_project",
        "open_project <dir>",
        "Open an existing stacking project and activate its directory",
        parse_open_project,
        exec_open_project,
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine_at(root: &Path) -> Engine {
        let mut e = Engine::new();
        e.cwd = root.to_path_buf();
        e
    }

    #[test]
    fn scaffold_is_exactly_the_reference_layout() {
        let root = std::env::temp_dir().join(format!("astrot_proj_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut e = engine_at(&root);
        let out = exec_new_project(&mut e, &json!({"dir": "p1", "masters": {}})).expect("create");
        assert!(out.messages[0].contains("Project created and activated"));
        for sub in PROJECT_DIRS {
            assert!(root.join("p1").join(sub).is_dir(), "missing {sub}");
        }
        let doc: Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("p1").join(PROJECT_FILE)).expect("project file")).expect("json");
        assert_eq!(doc["version"], json!(1));
        assert_eq!(doc["name"], json!("p1"));
        assert_eq!(e.cwd, root.join("p1"));
        // Re-creating refuses, like the dialog does.
        let mut e = engine_at(&root);
        assert!(exec_new_project(&mut e, &json!({"dir": "p1", "masters": {}})).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn masters_are_stored_relative_to_the_project_root() {
        let root = std::env::temp_dir().join(format!("astrot_projrel_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("p2").join("masters")).expect("prep");
        let bias = root.join("p2").join("masters").join("mb.fit");
        std::fs::write(&bias, b"SIMPLE").expect("write");
        let mut e = engine_at(&root);
        exec_new_project(&mut e, &json!({"dir": "p2", "masters": {"bias": "p2/masters/mb.fit"}})).expect("create");
        let doc: Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("p2").join(PROJECT_FILE)).expect("project file")).expect("json");
        assert_eq!(doc["masters"]["bias"], json!("masters/mb.fit"));
        // The master paths stop at a missing file, exactly like the dialog validation.
        let mut e = engine_at(&root);
        let bad = exec_new_project(&mut e, &json!({"dir": "p3", "masters": {"dark": "p3/not-there.fit"}}));
        assert!(bad.is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn load_reads_project_and_fills_missing_dirs() {
        let root = std::env::temp_dir().join(format!("astrot_projopen_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("prep");
        std::fs::write(
            root.join(PROJECT_FILE),
            r#"{ "version": 1, "name": "M42", "created": "2026-10-22T00:00:00", "masters": {"bias": "masters/m.fit"} }"#,
        )
        .expect("write");
        let mut e = engine_at(&root);
        let out = exec_open_project(&mut e, &json!({"dir": "."})).expect("open");
        assert!(out.messages.iter().any(|m| m.contains("Project loaded: M42")));
        assert!(out.messages.iter().any(|m| m.starts_with("warning: master bias not found")));
        assert!(root.join("lights").is_dir(), "the layout is derived on load");
        assert_eq!(e.cwd, root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stop_without_project_file_says_so() {
        let root = std::env::temp_dir().join(format!("astrot_projempty_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("prep");
        let mut e = engine_at(&root);
        let err = exec_open_project(&mut e, &json!({"dir": "."}));
        assert!(err.is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
