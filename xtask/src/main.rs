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
//
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
//
// This file reproduces the behaviour of NumPy, SciPy and Astropy (hosted at
// https://numpy.org, https://scipy.org, https://www.astropy.org), which are
// licensed under BSD-3-Clause.  Original copyright their respective authors.
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![allow(clippy::print_stdout)]

mod checks;
mod tidy;

use std::path::PathBuf;
use std::process::{Command, ExitCode};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// The interpreter of the Python steps: `$ASTROT_PY`, else the virtual environment of
/// `~/.cache/venv` when there is one, else the interpreter of the path (`python` on Windows,
/// where the installers of python.org create no `python3`, `python3` elsewhere).
fn python() -> String {
    if let Ok(p) = std::env::var("ASTROT_PY")
        && !p.trim().is_empty()
    {
        return p;
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    if let Some(venv) = home.map(|h| h.join(".cache").join("venv")) {
        let exe = if cfg!(windows) { venv.join("Scripts").join("python.exe") } else { venv.join("bin").join("python") };
        if exe.is_file() {
            return exe.to_string_lossy().into_owned();
        }
    }
    if cfg!(windows) { "python".into() } else { "python3".into() }
}

fn step(name: &str, prog: &str, args: &[&str]) -> bool {
    println!("==> {name}: {prog} {}", args.join(" "));
    match Command::new(prog).args(args).current_dir(root()).status() {
        Ok(s) if s.success() => true,
        Ok(s) => {
            println!("!! {name} failed ({s})");
            false
        }
        Err(e) => {
            println!("!! {name} could not start: {e}");
            false
        }
    }
}

fn check(name: &str, r: Result<String, Vec<String>>) -> bool {
    println!("==> {name}");
    match r {
        Ok(msg) => {
            println!("{msg}");
            true
        }
        Err(errs) => {
            for e in errs.iter().take(200) {
                println!("  {e}");
            }
            println!("!! {name} failed ({} problems)", errs.len());
            false
        }
    }
}

/// The local tools follow the newest stable Rust as the CI does: `rustup update stable` runs once
/// a day (the stamp is `target/.rust-stable-checked`); `ASTROT_NO_RUST_UPDATE=1` skips it.
fn follow_latest_stable() {
    if std::env::var_os("ASTROT_NO_RUST_UPDATE").is_some() || std::env::var_os("GITHUB_ACTIONS").is_some() {
        return;
    }
    let stamp = root().join("target").join(".rust-stable-checked");
    let fresh = std::fs::metadata(&stamp)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < std::time::Duration::from_secs(20 * 3600));
    if fresh {
        return;
    }
    println!("==> rust: rustup update stable (once a day)");
    match Command::new("rustup").args(["update", "stable", "--no-self-update"]).status() {
        Ok(s) if s.success() => {
            let _ = std::fs::create_dir_all(root().join("target"));
            let _ = std::fs::write(&stamp, b"");
        }
        Ok(s) => println!("!! rustup update stable failed ({s}); the installed stable is used"),
        Err(e) => println!("!! rustup could not start ({e}); the installed stable is used"),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let task = args.first().cloned().unwrap_or_default();
    follow_latest_stable();
    let py = python();
    let r = root();
    let ok = match task.as_str() {
        "ci" => {
            // Do not short-circuit: independent checks run even after another failure.
            // This legacy command is smaller than dev/automation/ci.py, which also checks
            // Prettier, verified data and native packaging; use that script before a commit.
            let results = [
                ("fmt", step("fmt", "cargo", &["+stable", "fmt", "--all", "--", "--check"])),
                ("style", check("style", checks::style(&r))),
                ("layers", check("layers", checks::layers(&r))),
                ("assets", check("assets", checks::assets(&r))),
                ("headers", check("headers", checks::headers(&r))),
                ("translations", step("translations", &py, &["dev/scripts/check_l10n.py"])),
                (
                    "clippy",
                    step(
                        "clippy",
                        "cargo",
                        &["+stable", "clippy", "--locked", "--workspace", "--all-targets", "--keep-going", "--", "-D", "warnings"],
                    ),
                ),
                ("test", step("test", "cargo", &["+stable", "test", "--locked", "--workspace", "--no-fail-fast"])),
                (
                    "build binaries",
                    step(
                        "build binaries",
                        "cargo",
                        &["+stable", "build", "--locked", "--keep-going", "-p", "astrot-cli", "-p", "astrot-app"],
                    ),
                ),
            ];
            check("tidy", tidy::tidy(&r, false));
            println!("\n==> CI summary");
            for (name, passed) in &results {
                println!("  {}: {name}", if *passed { "PASS" } else { "FAIL" });
            }
            results.iter().all(|(_, passed)| *passed)
        }
        "style" => check("style", checks::style(&r)),
        "pretty" => {
            // npm installs `prettier.cmd` on Windows, which a process is not started from by name.
            let default = if cfg!(windows) { "prettier.cmd" } else { "prettier" };
            let prettier = std::env::var("PRETTIER").unwrap_or_else(|_| default.into());
            step("prettier", &prettier, &["--check", "**/*.{md,yml,yaml,html,css,js}"])
        }
        "layers" => check("layers", checks::layers(&r)),
        "assets" => check("assets", checks::assets(&r)),
        "headers" => check("headers", checks::headers(&r)),
        "tidy" if args.iter().any(|a| a == "--cache") => check("tidy", tidy::cache(&r)),
        "tidy" => check("tidy", tidy::tidy(&r, args.iter().any(|a| a == "--look"))),
        "data" => {
            let mut a = vec!["scripts/fetch_data.py"];
            a.extend(args.iter().skip(1).map(String::as_str));
            step("data", &py, &a)
        }
        "perf" => {
            let mut a = vec!["dev/scripts/perf.py"];
            a.extend(args.iter().skip(1).map(String::as_str));
            step("build release cli", "cargo", &["+stable", "build", "--release", "--locked", "-p", "astrot-cli"]) && step("perf", &py, &a)
        }
        _ => {
            println!("usage: cargo xtask <ci|style|layers|assets|headers|pretty|tidy|data|perf>");
            false
        }
    };
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
