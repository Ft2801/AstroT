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
// This file is an original work of AstroT: no code of another suite is
// incorporated in it.
// -----------------------------------------------------------------------------
//! The external programs the AI tools start, looked for where their installers put them on each
//! system, so that an installed program works without its path being typed in the Settings.
//!
//! Cosmic Clarity is not an external program: its unmodified package ships in the Python of
//! AstroT, and on first use its own installer and downloader prepare the AI runtime and the models
//! in its per-user folders (`scripts/cosmic_setup.py`), with their progress on the console.

use std::path::{Path, PathBuf};
use std::process::Command;

use astrot_core::{Error, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The paths found on this computer; `None` where a program is not installed in a usual place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolPaths {
    pub graxpert: Option<String>,
    pub starnet: Option<String>,
    pub astap_exe: Option<String>,
    pub astap_db: Option<String>,
    pub rcastro: Option<String>,
    /// The folder of the Cosmic Clarity models, once downloaded.
    pub cosmic_models: Option<String>,
    /// The AI runtime (PyTorch) of Cosmic Clarity, once installed.
    pub cosmic_runtime: Option<String>,
}

/// Every program at once, for the Settings window: it fills the fields that are still empty.
pub fn discover_tools() -> ToolPaths {
    let engine = Engine::new();
    let s = |p: Option<PathBuf>| p.map(|p| p.to_string_lossy().into_owned());
    ToolPaths {
        graxpert: s(graxpert()),
        starnet: s(starnet()),
        astap_exe: super::ai_ops::astap_executable(&engine).or_else(|| s(on_path(names(&["astap_cli", "astap"])))),
        astap_db: super::ai_ops::astap_database(&engine),
        rcastro: s(rcastro()),
        cosmic_models: s(cosmic_models_dir()),
        cosmic_runtime: s(cosmic_runtime_dir()),
    }
}

// ----------------------------------------------------------------- search

fn home() -> Option<PathBuf> {
    astrot_core::dirs::home()
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The executable names of a program on this system: `.exe` added on Windows.
fn names(stems: &[&str]) -> Vec<String> {
    stems.iter().map(|s| if cfg!(windows) { format!("{s}.exe") } else { (*s).to_string() }).collect()
}

/// The file of `dir` called one of `names`, the case of the letters ignored (a Linux folder may
/// hold `GraXpert` or `graxpert`).
fn file_in(dir: &Path, names: &[String]) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut hits: Vec<(usize, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            let rank = names.iter().position(|n| n.to_lowercase() == name)?;
            let path = e.path();
            path.is_file().then_some((rank, path))
        })
        .collect();
    hits.sort();
    hits.into_iter().next().map(|(_, p)| p)
}

/// The sub-folders of `dir` whose name starts with one of `prefixes`, the case ignored.
fn dirs_named(dir: &Path, prefixes: &[&str]) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            prefixes.iter().any(|p| name.starts_with(&p.to_lowercase()))
        })
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    out.sort();
    out
}

/// The program on the `PATH`.
fn on_path(names: Vec<String>) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).find_map(|dir| names.iter().map(|n| dir.join(n)).find(|p| p.is_file()))
}

/// The folders the installers of each system use, where the program folder is looked for.
fn install_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let home = home();
    if cfg!(windows) {
        for var in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
            roots.extend(env_dir(var));
        }
        roots.extend([PathBuf::from("C:/Program Files"), PathBuf::from("C:/Program Files (x86)")]);
        if let Some(local) = env_dir("LOCALAPPDATA") {
            roots.push(local.join("Programs"));
            roots.push(local);
        }
        roots.push(PathBuf::from("C:/"));
        if let Some(h) = &home {
            roots.extend([h.join("Downloads"), h.join("Desktop"), h.join("Documents")]);
        }
    } else if cfg!(target_os = "macos") {
        roots.push(PathBuf::from("/Applications"));
        if let Some(h) = &home {
            roots.push(h.join("Applications"));
        }
        roots.extend(["/opt", "/usr/local", "/opt/homebrew"].map(PathBuf::from));
        if let Some(h) = &home {
            roots.extend([h.join("Downloads"), h.clone()]);
        }
    } else {
        roots.extend(["/opt", "/usr/local", "/usr/share"].map(PathBuf::from));
        if let Some(h) = &home {
            roots.extend([h.join("Applications"), h.join(".local/share"), h.join("Downloads"), h.clone()]);
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    roots.retain(|r| seen.insert(r.to_string_lossy().to_lowercase()));
    roots
}

/// The folders where a program in `folder` keeps its executable: the folder itself, its `bin` and
/// `CLI`, the inside of a macOS application bundle.
fn exe_dirs(folder: &Path) -> [PathBuf; 4] {
    [folder.to_path_buf(), folder.join("bin"), folder.join("CLI"), folder.join("Contents/MacOS")]
}

/// The first executable called one of `stems` in a folder of the usual roots whose name starts
/// with one of `prefixes` (one level of nesting more, the form of an unpacked archive), then in
/// the roots themselves, then the bin folders of the system and the `PATH`.
fn find_program(stems: &[&str], prefixes: &[&str]) -> Option<PathBuf> {
    let names = names(stems);
    let roots = install_roots();
    for root in &roots {
        for folder in dirs_named(root, prefixes) {
            let nested = dirs_named(&folder, prefixes);
            for dir in std::iter::once(folder.clone()).chain(nested).flat_map(|f| exe_dirs(&f)) {
                if let Some(hit) = file_in(&dir, &names) {
                    return Some(hit);
                }
            }
        }
    }
    let mut flat: Vec<PathBuf> = Vec::new();
    if let Some(h) = home() {
        flat.extend([h.join("Downloads"), h.join(".local/bin")]);
    }
    if !cfg!(windows) {
        flat.extend(["/usr/local/bin", "/usr/bin", "/opt/homebrew/bin", "/snap/bin"].map(PathBuf::from));
    }
    flat.iter().find_map(|d| file_in(d, &names)).or_else(|| on_path(names))
}

/// GraXpert: `GraXpert.exe` of its installer, the single `GraXpert-win64.exe`, the macOS bundle,
/// the Linux binary.
pub(crate) fn graxpert() -> Option<PathBuf> {
    find_program(&["GraXpert", "GraXpert-win64", "GraXpert-linux", "graxpert"], &["graxpert"])
}

/// StarNet: `starnet2` of the version 2 command line, else the older `starnet++`.
pub(crate) fn starnet() -> Option<PathBuf> {
    find_program(&["starnet2", "starnet++", "StarNetv2CLI"], &["starnet"])
}

/// The command line of RCAstro, in the folder its installer creates.
pub(crate) fn rcastro() -> Option<PathBuf> {
    find_program(&["rc-astro", "rcastro"], &["rc-astro", "rcastro"])
}

// ----------------------------------------------------------------- Cosmic Clarity

/// The module whose `cc` command line runs the Cosmic Clarity models.
pub(crate) const COSMIC_MODULE: &str = "setiastro.saspro";

/// The per-user data folder of the Cosmic Clarity package, where its `locations.json` is.
fn cosmic_data_root() -> Option<PathBuf> {
    if cfg!(windows) {
        env_dir("LOCALAPPDATA").or_else(|| home().map(|h| h.join("AppData/Local"))).map(|b| b.join("SASpro"))
    } else if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/Application Support/SASpro"))
    } else {
        env_dir("XDG_DATA_HOME").or_else(|| home().map(|h| h.join(".local/share"))).map(|b| b.join("SASpro"))
    }
}

/// The files of the Cosmic Clarity models that must all be present, either form.
const CORE_MODELS: [&str; 4] =
    ["deep_sharp_stellar_AI4", "deep_nonstellar_sharp_conditional_psf_AI4", "deep_denoise_mono_AI4", "deep_denoise_color_AI4"];

fn has_core_models(dir: &Path) -> bool {
    CORE_MODELS.iter().all(|m| dir.join(format!("{m}.pth")).is_file() || dir.join(format!("{m}.onnx")).is_file())
}

fn locations(root: &Path) -> Value {
    std::fs::read_to_string(root.join("locations.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

/// The folders that hold the runtimes (`py3NN`): the environment variable of the package, the
/// folder chosen in its settings, `runtime` of its data folder.
fn runtime_bases(root: &Path, locations: &Value) -> Vec<PathBuf> {
    let chosen = locations.get("runtime_dir").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(PathBuf::from);
    env_dir("SASPRO_RUNTIME_DIR").into_iter().chain(chosen).chain([root.join("runtime")]).collect()
}

/// The runtime of the interpreter that runs Cosmic Clarity: `py312` for the bundled Python 3.12.
const RUNTIME_TAG: &str = "py312";

/// The file the runtime installer writes once PyTorch is in place.
const RUNTIME_MARKER: &str = "torch_installed.json";

/// The runtime folder of Cosmic Clarity with its AI engine installed.
pub(crate) fn cosmic_runtime_dir() -> Option<PathBuf> {
    let root = cosmic_data_root()?;
    runtime_bases(&root, &locations(&root)).into_iter().map(|b| b.join(RUNTIME_TAG)).find(|d| d.join(RUNTIME_MARKER).is_file())
}

/// The folder that holds the downloaded Cosmic Clarity models: the one chosen in the settings of
/// the package, else `models` beside the runtime.
pub(crate) fn cosmic_models_dir() -> Option<PathBuf> {
    let root = cosmic_data_root()?;
    let loc = locations(&root);
    let chosen = loc.get("models_dir").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(PathBuf::from);
    chosen
        .into_iter()
        .chain(runtime_bases(&root, &loc).into_iter().map(|b| b.join(RUNTIME_TAG).join("models")))
        .find(|d| has_core_models(d))
}

/// Whether Cosmic Clarity can run now, without its first-use preparation.
pub(crate) fn cosmic_ready() -> bool {
    cosmic_runtime_dir().is_some() && cosmic_models_dir().is_some()
}

/// Installs what Cosmic Clarity lacks (`repair`: reinstalls its AI runtime first), its output on
/// the console as it comes. Needs the network.
pub(crate) fn cosmic_setup(e: &Engine, repair: bool) -> Result<Vec<String>> {
    e.require_online("cosmic_setup")?;
    if std::env::var_os("ASTROT_NO_NETWORK").is_some() {
        return Err(Error::param("cosmic_setup", "network disabled (ASTROT_NO_NETWORK is set)"));
    }
    let python = super::ai_ops::python_exe(e)?;
    let script = super::ai_ops::bridge_script("cosmic_setup.py")
        .ok_or_else(|| Error::param("cosmic_setup", "Setup script not found at: scripts/cosmic_setup.py"))?;
    let mut cmd = Command::new(&python);
    cmd.args(["-X", "utf8", "-I"]).arg(&script);
    if repair {
        cmd.arg("--repair");
    }
    astrot_core::live::log("Preparing Cosmic Clarity: AI runtime and models are installed once, then reused.");
    let (status, lines) = super::proc::run_live(cmd, &python, "Cosmic Clarity setup", None, || {
        Error::param("cosmic_setup", "Cosmic Clarity setup timed out.")
    })?;
    if !status.success() {
        let tail: Vec<&str> = lines.iter().rev().filter(|l| !l.trim().is_empty()).take(12).map(String::as_str).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        return Err(Error::param(
            "cosmic_setup",
            format!("Cosmic Clarity setup failed (exit code {}).\n\nLog:\n{}", status.code().unwrap_or(-1), tail.join("\n")),
        ));
    }
    Ok(lines)
}

// ----------------------------------------------------------------- commands

fn parse_none(args: &[String]) -> Result<Value> {
    if !words::positionals(args).is_empty() {
        return Err(Error::param("args", "this command takes no argument"));
    }
    Ok(json!({}))
}

fn parse_setup(args: &[String]) -> Result<Value> {
    let repair = words::flag(args, "repair");
    if words::positionals(args).iter().any(|a| !a.starts_with('-')) {
        return Err(Error::param("args", "usage: cosmic_setup [-repair]"));
    }
    Ok(json!({ "repair": repair }))
}

/// `cosmic_setup`: installs the AI runtime and the models of Cosmic Clarity if missing;
/// `-repair` reinstalls the AI runtime.
fn exec_cosmic_setup(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let repair = p.get("repair").and_then(Value::as_bool).unwrap_or(false);
    let lines = cosmic_setup(e, repair)?;
    let messages = lines
        .into_iter()
        .filter(|l| !l.trim().is_empty() && !l.contains('\r'))
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Ok(Outcome { messages, data: Some(json!({ "runtime": s_path(cosmic_runtime_dir()), "models": s_path(cosmic_models_dir()) })) })
}

fn s_path(p: Option<PathBuf>) -> Option<String> {
    p.map(|p| p.to_string_lossy().into_owned())
}

/// `find_tools`: the programs found on this computer.
fn exec_find_tools(_e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let t = discover_tools();
    let show = |k: &str, v: &Option<String>| format!("{k}: {}", v.as_deref().unwrap_or("not found"));
    let messages = vec![
        show("GraXpert", &t.graxpert),
        show("StarNet", &t.starnet),
        show("ASTAP", &t.astap_exe),
        show("ASTAP database", &t.astap_db),
        show("RCAstro", &t.rcastro),
        show("Cosmic Clarity models", &t.cosmic_models),
        show("Cosmic Clarity AI runtime", &t.cosmic_runtime),
    ];
    let data = json!({
        "graxpert": t.graxpert, "starnet": t.starnet, "astap_exe": t.astap_exe, "astap_db": t.astap_db, "rcastro": t.rcastro,
        "cosmic_models": t.cosmic_models, "cosmic_runtime": t.cosmic_runtime,
    });
    Ok(Outcome { messages, data: Some(data) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "find_tools",
            aliases: &[],
            usage: "find_tools",
            summary: "Looks for GraXpert, StarNet, ASTAP and RCAstro where they are usually installed, and the Cosmic Clarity models and runtime",
            origins: &[Origin::Application, Origin::Engine],
            needs_image: false,
            records_history: false,
            parse: parse_none,
            exec: exec_find_tools,
            params: &[],
        },
        CommandSpec {
            name: "cosmic_setup",
            aliases: &["saspro_models", "download_models"],
            usage: "cosmic_setup [-repair]",
            summary: "Installs the AI runtime and the models of Cosmic Clarity if missing; -repair reinstalls the AI runtime",
            origins: &[Origin::Application, Origin::Engine],
            needs_image: false,
            records_history: false,
            parse: parse_setup,
            exec: exec_cosmic_setup,
            params: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("astrot-ext-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_file_is_found_whatever_the_case_of_its_name() {
        let d = scratch("case");
        std::fs::write(d.join("GraXpert.EXE"), b"").unwrap();
        let hit = file_in(&d, &["graxpert.exe".to_string()]).unwrap();
        assert_eq!(hit.file_name().unwrap().to_string_lossy(), "GraXpert.EXE");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_first_name_wins_over_a_later_one() {
        let d = scratch("rank");
        std::fs::write(d.join("starnet++"), b"").unwrap();
        std::fs::write(d.join("starnet2"), b"").unwrap();
        let hit = file_in(&d, &["starnet2".to_string(), "starnet++".to_string()]).unwrap();
        assert!(hit.ends_with("starnet2"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn folders_are_matched_by_prefix() {
        let d = scratch("prefix");
        std::fs::create_dir_all(d.join("StarNetv2CLI_Win")).unwrap();
        std::fs::create_dir_all(d.join("other")).unwrap();
        let hits = dirs_named(&d, &["starnet"]);
        assert_eq!(hits.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_models_need_every_core_file_in_either_form() {
        let d = scratch("models");
        for m in &CORE_MODELS[..3] {
            std::fs::write(d.join(format!("{m}.pth")), b"").unwrap();
        }
        assert!(!has_core_models(&d));
        std::fs::write(d.join(format!("{}.onnx", CORE_MODELS[3])), b"").unwrap();
        assert!(has_core_models(&d));
        let _ = std::fs::remove_dir_all(&d);
    }
}
