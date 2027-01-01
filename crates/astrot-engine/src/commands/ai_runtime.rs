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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! The AI components: the Python runtime that Cosmic Clarity, GraXpert, StarNet++, the Aberration
//! Remover and `pyscript` run on. The portable packages and the Linux ones hold it; the setup of
//! Windows and the disk image of macOS leave it out, and it is taken the first time it is needed
//! from the portable package of the same version, checked against the digest of the release, into
//! a folder of the user that an update of AstroT does not touch.
//!
//! ```text
//! ai_runtime                 whether the components are on this computer, and where
//! ai_runtime get             download and install them, or check the installed ones
//! ai_runtime get -file=zip   install them from a portable package already downloaded
//! ai_runtime remove          delete them
//! ```

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use astrot_core::{Error, Result, live};
use astrot_net::models::{Bundle, Download, Http, Policy, Provider, Store};
use astrot_net::update;
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const NAME: &str = "ai_runtime";
/// What the packages without the components say when a tool needs them.
pub(super) const MISSING: &str = "The AI components are not on this computer yet. Download them from Process > AI Processing > Download AI Components, or with the command ai_runtime get.";
/// The systems whose installer leaves the components out.
const OFFERED: bool = cfg!(any(windows, target_os = "macos"));
const PYTHON: &str = if cfg!(windows) { "python.exe" } else { "bin/python3" };
/// The file that says which packages a runtime holds.
const IDENTITY_FILE: &str = "astrot-components.txt";
/// The runtime inside the portable package, and how many folders are above it.
const INSIDE: (&str, usize) = if cfg!(windows) {
    ("AstroT/python", 2)
} else if cfg!(target_arch = "aarch64") {
    ("AstroT.app/Contents/Resources/python-aarch64", 4)
} else {
    ("AstroT.app/Contents/Resources/python-x86_64", 4)
};
/// What the scripts of AstroT import: a runtime that loads them is whole.
const CHECK: &str = "import numpy, tifffile, imagecodecs, onnxruntime, cv2; from astropy.io import fits";

/// Where the AI components are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiComponents {
    /// A Python chosen by the user, or part of this package.
    Included,
    /// Downloaded, with the packages this version uses.
    Installed(PathBuf),
    /// Downloaded by another version, with other packages: they still run.
    Outdated(PathBuf),
    /// To be downloaded.
    Missing,
}

/// The folder of the components: `ASTROT_AI_DIR`, else `AstroT/ai` in the data folder of the user.
fn root() -> PathBuf {
    let chosen = std::env::var("ASTROT_AI_DIR").ok().filter(|d| !d.trim().is_empty()).map(PathBuf::from);
    chosen.unwrap_or_else(|| astrot_core::dirs::data_home().unwrap_or_else(std::env::temp_dir).join("AstroT").join("ai"))
}

/// The packages this version of AstroT is made with, as one word.
fn identity() -> &'static str {
    static IDENTITY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    IDENTITY.get_or_init(identity_of_lists)
}

fn identity_of_lists() -> String {
    let setup = include_str!("../../../../packaging/python/setup_python.py");
    let version = setup.lines().find(|l| l.starts_with("PYTHON_VERSION")).unwrap_or_default();
    let lists = [
        version,
        include_str!("../../../../packaging/python/requirements.txt"),
        include_str!("../../../../packaging/python/cosmic-requirements.txt"),
    ];
    astrot_net::hash::sha256_hex(lists.join("\n").replace('\r', "").as_bytes())
}

/// The interpreter of the downloaded components.
pub(super) fn installed() -> Option<PathBuf> {
    Some(root().join("python").join(PYTHON)).filter(|p| p.is_file())
}

/// Whether AstroT offers the components on this system.
pub(super) fn offered() -> bool {
    OFFERED
}

/// Where the AI components are for this session.
pub fn ai_components(e: &Engine) -> AiComponents {
    if !OFFERED || super::ai_ops::own_python(e) {
        return AiComponents::Included;
    }
    let Some(python) = installed() else { return AiComponents::Missing };
    let mark = std::fs::read_to_string(root().join("python").join(IDENTITY_FILE)).unwrap_or_default();
    if mark.trim() == identity() { AiComponents::Installed(python) } else { AiComponents::Outdated(python) }
}

fn fail(text: impl Into<String>) -> Error {
    Error::param(NAME, text.into())
}

/// The program that unpacks: Windows and macOS both bring `tar` with the zip format.
fn tar() -> Command {
    let mut cmd = if cfg!(windows) {
        let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:/Windows"), PathBuf::from);
        Command::new(system.join("System32").join("tar.exe"))
    } else {
        Command::new("/usr/bin/tar")
    };
    super::proc::no_window(&mut cmd);
    cmd
}

/// Takes the runtime out of a portable package into `folder`, with its progress.
fn unpack(archive: &Path, folder: &Path) -> Result<()> {
    let pattern = format!("{}/*", INSIDE.0);
    let list = astrot_core::children::output(tar().arg("-tf").arg(archive).arg(&pattern))
        .map_err(|err| fail(format!("tar could not be started: {err}")))?;
    let total = list.stdout.iter().filter(|b| **b == b'\n').count();
    if total == 0 {
        return Err(fail(format!("{} is not the portable package of AstroT for this system: no AI components in it", archive.display())));
    }
    std::fs::create_dir_all(folder).map_err(|err| Error::io(folder, err))?;
    let mut cmd = tar();
    cmd.arg("-xvf").arg(archive).arg("-C").arg(folder).args(["--strip-components", &INSIDE.1.to_string()]).arg(&pattern);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = astrot_core::children::spawn(&mut cmd).map_err(|err| fail(format!("tar could not be started: {err}")))?;
    let (pid, stop) = (child.id(), astrot_core::stop::token());
    let (mut done, mut shown, mut said, mut stopped) = (0usize, 0usize, String::new(), false);
    if let Some(out) = child.stderr.take() {
        for line in BufReader::new(out).split(b'\n').map_while(std::result::Result::ok) {
            if stop.requested() && !stopped {
                stopped = true;
                astrot_core::children::stop(pid);
            }
            if line.starts_with(b"x ") {
                done += 1;
                if done * 100 / total > shown {
                    shown = done * 100 / total;
                    live::progress("Unpacking the AI components", (shown.min(100)) as f64 / 100.0);
                }
            } else if said.is_empty() {
                // the first complaint is the reason, the last only says that there was one
                said = String::from_utf8_lossy(&line).trim().to_string();
            }
        }
    }
    let status = child.wait();
    astrot_core::children::release(pid);
    if stopped {
        return Err(fail("stopped"));
    }
    match status {
        Ok(s) if s.success() => Ok(()),
        _ => Err(fail(format!("the AI components could not be unpacked: {said}"))),
    }
}

/// Whether an interpreter loads what the tools need.
fn works(python: &Path) -> std::result::Result<(), String> {
    let mut cmd = Command::new(python);
    super::proc::no_window(&mut cmd).args(["-I", "-c", CHECK]);
    let out = astrot_core::children::output(&mut cmd).map_err(|err| err.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr).trim().lines().last().unwrap_or_default().to_string();
    Err(if text.is_empty() { format!("exit code {}", out.status.code().unwrap_or(-1)) } else { text })
}

/// A rename, tried again for a while: the antivirus may still be reading what was just written.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut left = 20;
    loop {
        match std::fs::rename(from, to) {
            Err(_) if left > 0 => {
                left -= 1;
                std::thread::sleep(Duration::from_millis(500));
            }
            other => return other,
        }
    }
}

/// Deletes what an interrupted installation left.
fn clean(root: &Path) {
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        if entry.file_name().to_str().is_some_and(|n| n.starts_with("new-") || n.starts_with("old-")) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Installs the components of a portable package: the ones in place stay until the new ones are
/// whole and have been tried.
fn install(archive: &Path) -> Result<PathBuf> {
    let root = root();
    std::fs::create_dir_all(&root).map_err(|err| Error::io(&root, err))?;
    clean(&root);
    let (new, old, place) =
        (root.join(format!("new-{}", std::process::id())), root.join(format!("old-{}", std::process::id())), root.join("python"));
    let done = (|| {
        unpack(archive, &new)?;
        live::log("Checking the AI components...");
        works(&new.join(PYTHON)).map_err(|err| fail(format!("the AI components do not start: {err}")))?;
        std::fs::write(new.join(IDENTITY_FILE), identity()).map_err(|err| Error::io(&new, err))?;
        if place.exists() {
            rename(&place, &old)
                .map_err(|err| fail(format!("the AI components are in use: close the tools that run and try again ({err})")))?;
        }
        rename(&new, &place).map_err(|err| {
            let _ = std::fs::rename(&old, &place);
            Error::io(&place, err)
        })
    })();
    clean(&root);
    done.map(|()| place.join(PYTHON))
}

/// The portable package of this version, or of the latest one, downloaded and checked. What an
/// interrupted download has brought is kept, and the next one goes on from there.
fn fetch() -> Result<PathBuf> {
    let timeout = Duration::from_secs(20);
    let unreachable = |err: String| fail(format!("the AI components could not be downloaded: {err}"));
    let (release, sums) = update::release_with_checksums(Some(env!("CARGO_PKG_VERSION")), timeout)
        .or_else(|_| update::release_with_checksums(None, timeout))
        .map_err(unreachable)?;
    let asset = update::portable_asset(&release).ok_or_else(|| fail("the release holds no portable package for this system"))?;
    let digest =
        update::expected_sha256(&sums, &asset.name).ok_or_else(|| fail("the release publishes no checksum for its portable package"))?;
    let store = Store::new(root());
    let kept = |name: &str| name.strip_suffix(".part").unwrap_or(name) == asset.name;
    let folder = root().join("download");
    for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        if !entry.file_name().to_str().is_some_and(kept) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    // The manifest of the models holds fixed texts: these few last as long as the program.
    let fixed = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let package = Download {
        file: fixed(asset.name.clone()),
        url: fixed(asset.url.clone()),
        mirror: None,
        bytes: astrot_net::content_length(&asset.url, timeout),
        sha256: Some(fixed(digest)),
    };
    let bundle = Bundle {
        id: "download",
        title: "AI components",
        provider: Provider::AstroT,
        license: "GPL-3.0-or-later",
        homepage: update::REPOSITORY,
        downloads: &[],
    };
    live::log(&match package.bytes {
        Some(bytes) => format!("Downloading the AI components ({} MB)...", bytes / 1_000_000),
        None => "Downloading the AI components...".to_string(),
    });
    let mut shown = 0;
    let policy = Policy { attempts: 6, ..Policy::default() };
    let outcome = astrot_net::models::download_file(&store, &bundle, &package, &Http::default(), &policy, &mut |p| {
        let Some(total) = p.total.filter(|t| *t > 0) else { return };
        let step = p.done * 200 / total;
        if step != shown {
            shown = step;
            live::progress("Downloading the AI components", p.done as f64 / total as f64);
        }
    })
    .map_err(|err| {
        fail(format!(
            "the AI components could not be downloaded: {err}. Try again and the download goes on from where it stopped, or download the portable package from {} and run ai_runtime get \"-file=its path\"",
            release.page
        ))
    })?;
    Ok(outcome.path)
}

/// The AI runtime of Cosmic Clarity remembers the folder of the Python it was made with. When that
/// Python is no longer there (an update, a portable copy that was moved) it is tied to `python`,
/// of the same version, instead of being downloaded again.
pub(super) fn tie_cosmic_runtime(python: &Path) {
    let Some(env) = super::external_tools::cosmic_runtime_dir().map(|d| d.join("venv")) else { return };
    if let Err(err) = tie_environment(&env, python) {
        live::log(&format!("The AI runtime of Cosmic Clarity could not be tied to {}: {err}", python.display()));
    }
}

/// Whether the environment had to be tied again.
fn tie_environment(env: &Path, python: &Path) -> std::io::Result<bool> {
    let file = env.join("pyvenv.cfg");
    let Ok(text) = std::fs::read_to_string(&file) else { return Ok(false) };
    let value = |line: &str, key: &str| line.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string());
    let home = text.lines().find_map(|l| value(l, "home"));
    let name = if cfg!(windows) { "python.exe" } else { "python3" };
    if home.is_none_or(|h| Path::new(&h).join(name).is_file()) || !python.is_file() {
        return Ok(false);
    }
    let Some(folder) = python.parent() else { return Ok(false) };
    let lines: Vec<String> = text
        .lines()
        .filter(|l| value(l, "command").is_none())
        .map(|l| {
            if value(l, "home").is_some() {
                format!("home = {}", folder.display())
            } else if value(l, "executable").is_some() {
                format!("executable = {}", python.display())
            } else {
                l.to_string()
            }
        })
        .collect();
    #[cfg(unix)]
    for entry in std::fs::read_dir(env.join("bin"))?.flatten() {
        // `python` and its other names are links to the old interpreter or to one another
        let link = entry.path();
        let named = entry.file_name().to_str().is_some_and(|n| n.starts_with("python"));
        if named && link.is_symlink() && !link.exists() {
            std::fs::remove_file(&link)?;
            std::os::unix::fs::symlink(python, &link)?;
        }
    }
    std::fs::write(&file, lines.join("\n") + "\n")?;
    Ok(true)
}

fn usage() -> &'static str {
    "ai_runtime [status|get|remove] [-file=portable.zip]"
}

fn parse(args: &[String]) -> Result<Value> {
    let (mut action, mut file) = (None, None);
    for a in args {
        if let Some(path) = a.strip_prefix("-file=").filter(|p| !p.is_empty()) {
            file = Some(path.to_string());
        } else if action.is_none() && matches!(a.as_str(), "status" | "get" | "remove") {
            action = Some(a.clone());
        } else {
            return Err(words::usage_err(usage()));
        }
    }
    let action = action.unwrap_or_else(|| "status".into());
    if file.is_some() && action != "get" {
        return Err(words::usage_err(usage()));
    }
    Ok(json!({ "action": action, "file": file }))
}

fn get(e: &Engine, file: Option<&str>) -> Result<String> {
    let state = ai_components(e);
    if state == AiComponents::Included {
        return Ok("The AI components are part of this AstroT: there is nothing to download.".into());
    }
    if let (AiComponents::Installed(python), None) = (&state, file) {
        live::log("Checking the AI components...");
        if works(python).is_ok() {
            tie_cosmic_runtime(python);
            return Ok("The AI components are already on this computer, and they work.".into());
        }
    }
    let python = match file {
        Some(file) => {
            let path = e.resolve(file);
            if !path.is_file() {
                return Err(Error::io(&path, std::io::Error::from(std::io::ErrorKind::NotFound)));
            }
            install(&path)?
        }
        None => {
            e.require_online(NAME)?;
            if std::env::var_os("ASTROT_NO_NETWORK").is_some() {
                return Err(fail("network disabled (ASTROT_NO_NETWORK is set)"));
            }
            let python = install(&fetch()?)?;
            let _ = std::fs::remove_dir_all(root().join("download"));
            python
        }
    };
    tie_cosmic_runtime(&python);
    Ok("The AI components are ready.".into())
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let message = match p.get("action").and_then(Value::as_str) {
        Some("get") => get(e, p.get("file").and_then(Value::as_str))?,
        Some("remove") => {
            let dir = root();
            if dir.is_dir() {
                std::fs::remove_dir_all(&dir).map_err(|err| Error::io(&dir, err))?;
            }
            "The downloaded AI components were deleted.".to_string()
        }
        _ => match ai_components(e) {
            AiComponents::Included => "The AI components are part of this AstroT: there is nothing to download.".to_string(),
            AiComponents::Installed(_) => "The AI components are on this computer.".to_string(),
            AiComponents::Outdated(_) => {
                "The AI components on this computer are of another version: ai_runtime get updates them.".to_string()
            }
            AiComponents::Missing => MISSING.to_string(),
        },
    };
    let (state, python) = match ai_components(e) {
        AiComponents::Included => ("included", super::ai_ops::python_exe(e).ok()),
        AiComponents::Installed(p) => ("installed", Some(p.display().to_string())),
        AiComponents::Outdated(p) => ("outdated", Some(p.display().to_string())),
        AiComponents::Missing => ("missing", None),
    };
    Ok(Outcome { messages: vec![message], data: Some(json!({ "state": state, "python": python, "dir": root().display().to_string() })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: NAME,
        aliases: &[],
        usage: usage(),
        summary: "AI components of Cosmic Clarity, GraXpert, StarNet++, the Aberration Remover and the Python scripts: tell whether they are on this computer, download them, install them from a portable package, or delete them",
        origins: &[Origin::Application],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_string()).collect()
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("astrot-ai-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn wrong_words_are_errors() {
        assert_eq!(parse(&[]).unwrap()["action"], "status");
        assert_eq!(parse(&args(&["get", "-file=C:/a b.zip"])).unwrap()["file"], "C:/a b.zip");
        for bad in [&["install"][..], &["get", "remove"], &["remove", "-file=x.zip"], &["get", "-file="], &["get", "-force"]] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_identity_is_the_same_at_every_call() {
        assert_eq!(identity().len(), 64);
        assert_eq!(identity(), identity());
    }

    /// The environment of Cosmic Clarity follows the Python that replaced its own, and is left
    /// alone while its own is there.
    #[test]
    fn an_environment_is_tied_to_the_new_python_only_when_its_own_is_gone() {
        let dir = scratch("tie");
        let name = if cfg!(windows) { "python.exe" } else { "python3" };
        let (old, new, env) = (dir.join("old"), dir.join("new one"), dir.join("venv"));
        for d in [&old, &new, &env.join("bin")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(old.join(name), "x").unwrap();
        std::fs::write(new.join(name), "x").unwrap();
        let cfg = format!("home = {}\ninclude-system-site-packages = false\nversion = 3.12.16\n", old.display());
        std::fs::write(env.join("pyvenv.cfg"), &cfg).unwrap();
        assert!(!tie_environment(&env, &new.join(name)).unwrap());
        assert_eq!(std::fs::read_to_string(env.join("pyvenv.cfg")).unwrap(), cfg);
        std::fs::remove_dir_all(&old).unwrap();
        assert!(tie_environment(&env, &new.join(name)).unwrap());
        let text = std::fs::read_to_string(env.join("pyvenv.cfg")).unwrap();
        assert!(text.starts_with(&format!("home = {}\n", new.display())) && text.contains("version = 3.12.16"), "{text}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
