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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera); it
// reproduces no third-party source, only the behaviour the applications it
// replaces expose.
// -----------------------------------------------------------------------------

//! Every command run with the defaults of its window on images of working sizes (colour, mono,
//! with NaN samples, smaller than the kernels): no command may stop on an internal error, the
//! error the engine reports when it recovered from a panic.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::panic::{AssertUnwindSafe, catch_unwind};

fn image(w: usize, h: usize, c: usize, nan: bool) -> astrot_core::Image {
    let data: Vec<f32> = (0..w * h * c)
        .map(|i| {
            if nan && i % 97 == 0 {
                return f32::NAN;
            }
            let star = if (i / c) % 211 == 0 { 0.6 } else { 0.0 };
            ((i * 7919) % 1000) as f32 / 1000.0 * 0.3 + star
        })
        .collect();
    astrot_core::Image::from_planar(w, h, c, data).unwrap()
}

#[test]
fn no_command_fails_internally_with_its_window_defaults() {
    let names: Vec<&'static str> = astrot_engine::Engine::new().commands().iter().map(|c| c.name).collect();
    let images = [image(257, 191, 3, false), image(200, 150, 1, false), image(129, 97, 3, true), image(8, 8, 3, false)];
    let dir = std::env::temp_dir().join(format!("astrot-defaults-hunt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut failures = Vec::new();
    for name in names {
        // The downloaders reach the network; the commands that end the session or start an
        // interpreter are covered by their own tests.
        if name.starts_with("download") || matches!(name, "exit" | "close" | "pyscript" | "python" | "help" | "helpbrowser") {
            continue;
        }
        let defaults = astrot_engine::Engine::new().dialog_defaults(name).unwrap_or(serde_json::json!({}));
        for img in &images {
            let mut e = astrot_engine::Engine::new();
            e.online = false;
            e.cwd = dir.clone();
            // the projects the commands write go to the scratch folder, not to the user's project root
            e.prefs.insert("paths/project_root".into(), dir.join("projects").display().to_string());
            e.image = Some(img.clone());
            let values = defaults.clone();
            let outcome = catch_unwind(AssertUnwindSafe(move || e.exec_json(name, &values).err().map(|x| x.to_string())));
            match outcome {
                Err(_) => failures.push(format!("{name} {}x{}x{}: panic", img.width(), img.height(), img.channels())),
                Ok(Some(m)) if m.contains("internal error") => {
                    failures.push(format!("{name} {}x{}x{}: {m}", img.width(), img.height(), img.channels()))
                }
                _ => {}
            }
        }
    }
    std::fs::remove_dir_all(&dir).ok();
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The values a window sends: the defaults of the command with every row of the window set to the
/// default of the row (what the interface does when the window opens).
fn window_values(name: &str) -> serde_json::Value {
    use astrot_engine::ParamKind;
    let e = astrot_engine::Engine::new();
    let mut v = e.dialog_defaults(name).unwrap_or(serde_json::json!({}));
    let Some(spec) = e.find(name) else { return v };
    if let serde_json::Value::Object(map) = &mut v {
        for p in spec.params {
            let x = match p.kind {
                ParamKind::Float { default, .. } => serde_json::json!(default),
                ParamKind::Int { default, .. } => serde_json::json!(default),
                ParamKind::Bool { default } => serde_json::json!(default),
                ParamKind::Choice { default, .. } => serde_json::json!(default),
                ParamKind::IntChoice { default, .. } => serde_json::json!(default),
                ParamKind::Text { default, .. } => serde_json::json!(default),
                ParamKind::View { .. } => serde_json::Value::Null,
                ParamKind::Path { .. } => serde_json::json!(""),
                ParamKind::Info { .. } => continue,
            };
            map.insert(p.key.to_string(), x);
        }
    }
    v
}

#[test]
fn every_window_sends_values_its_command_reads() {
    let names: Vec<&'static str> = astrot_engine::Engine::new().commands().iter().map(|c| c.name).collect();
    let img = image(257, 191, 3, false);
    let dir = std::env::temp_dir().join(format!("astrot-window-values-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut failures = Vec::new();
    for name in names {
        if name.starts_with("download") || matches!(name, "exit" | "close" | "pyscript" | "python" | "help" | "helpbrowser") {
            continue;
        }
        if astrot_engine::Engine::new().find(name).is_none_or(|s| s.params.is_empty()) {
            continue;
        }
        let values = window_values(name);
        let mut e = astrot_engine::Engine::new();
        e.online = false;
        e.cwd = dir.clone();
        // the projects the commands write go to the scratch folder, not to the user's project root
        e.prefs.insert("paths/project_root".into(), dir.join("projects").display().to_string());
        e.image = Some(img.clone());
        let outcome = catch_unwind(AssertUnwindSafe(move || e.exec_json(name, &values).err().map(|x| x.to_string())));
        let m = match outcome {
            Err(_) => "panic".to_string(),
            Ok(Some(m)) => m,
            Ok(None) => continue,
        };
        // A value of the window the command cannot read, or an empty file field taken as a file
        // name (the working directory itself, or `.fit` with no name).
        let dirs = dir.to_string_lossy().to_string();
        let shape = ["invalid type", "missing field", "unknown variant", "internal error", "panic", "expected a", "invalid length"];
        let empty_file =
            [format!("{dirs}\\."), format!("{dirs}/."), format!("{dirs}\\:"), format!("{dirs}:"), format!("{dirs}\\ "), format!("{dirs} ")];
        if shape.iter().any(|s| m.contains(s)) || empty_file.iter().any(|s| m.contains(s.as_str())) || m.ends_with(dirs.as_str()) {
            failures.push(format!("{name}: {m}"));
        }
    }
    std::fs::remove_dir_all(&dir).ok();
    assert!(failures.is_empty(), "{} commands:\n{}", failures.len(), failures.join("\n"));
}
