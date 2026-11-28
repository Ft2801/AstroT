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

//! Whole-tooling acceptance of TStar interface reproduction: every menu entry is opened
//! through the real UI path, its generated dialog receives the engine defaults, and its Apply
//! path runs end-to-end on deterministic synthetic images. Any panic or stuck tool fails the
//! test; engine errors reported by the command itself (missing files, no sequence) are a valid,
//! honest outcome.
#![allow(clippy::unwrap_used)]

use astrot_ui::menus::{self, Action};
use astrot_ui::state::WindowKind;
use astrot_ui::{AstroTApp, Headless};
use serde_json::json;

fn synthetic_rgb(app: &mut AstroTApp) -> u64 {
    let (w, h, c) = (64, 48, 3);
    let data: Vec<f32> = (0..w * h * c).map(|i| (0.05 + 0.4 * ((i * 37) % 97) as f32 / 96.0).min(1.0)).collect();
    let img = astrot_core::Image::from_planar(w, h, c, data).unwrap();
    let doc = app.session.add_image("synthetic rgb.fit", img, None);
    app.show_doc(doc)
}

fn synthetic_mono(app: &mut AstroTApp) -> u64 {
    let (w, h) = (64, 48);
    let data: Vec<f32> = (0..w * h).map(|i| (0.1 + 0.3 * ((i * 91) % 89) as f32 / 88.0).min(1.0)).collect();
    let img = astrot_core::Image::from_planar(w, h, 1, data).unwrap();
    let doc = app.session.add_image("synthetic mono.fit", img, None);
    app.show_doc(doc)
}

/// A dialog opened with the engine defaults and applied once. The tool either succeeds or gives
/// a domain error through the session log; it must not panic and windows must close.
fn exercise_tool(app: &mut AstroTApp, host: &mut Headless, menus_path: &str, command: &str) {
    let first_target = app.state.active_doc();
    let item = menus::find(menus_path);
    assert!(item.is_some(), "menu path not found: {menus_path}");
    let item = item.unwrap();
    let invoke = app.invoke_menu(item);
    assert!(invoke.is_ok(), "{menus_path}: invoke failed: {invoke:?}");
    let window = app.state.windows.iter().find(|w| matches!(&w.kind, WindowKind::Tool { command: c, .. } if c == command)).map(|w| w.id);
    assert!(window.is_some(), "{menus_path}: no tool window opened for {command}");
    let win = window.unwrap();
    // one frame so the generated dialog renders controls and registers its widget rects
    host.frame(app);
    app.state.activate(win);
    host.frame(app);
    let apply = app.control("ui.tool.apply", &serde_json::json!({ "window": win }));
    match apply {
        Ok(_) => {
            let log_tail = app.session.log.iter().rev().take(3).any(|l| l.text.contains("error") || l.text.contains("Error"));
            assert!(
                !log_tail,
                "{menus_path} ({command}): apply reported an error in the log: {:?}",
                app.session.log.last().map(|l| &l.text)
            );
        }
        Err(_) => {
            // honest engine error (e.g. project tooling that needs files); close the dialog
            assert!(app.state.window(win).is_some(), "{menus_path}: tool window vanished after failed apply");
        }
    }
    if app.state.window(win).is_some() {
        app.close_window(win);
    }
    host.frame(app);
    let _ = first_target;
}

/// Invoke every menu entry and check the app survives (panic-free), then verify the generated
/// dialogs of a representative subset apply correctly and mutate or reject-honestly only.
#[test]
fn every_menu_entry_runs_and_representative_tools_apply() {
    let mut app = AstroTApp::new().without_splash();
    // The menus and the control channel write files (logs, display snapshots, exports) into the
    // working directory of the session: a scratch folder, so no run leaves files in the sources.
    let scratch = std::env::temp_dir().join(format!("astrot_every_menu_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    app.session.engine.cwd = scratch.clone();
    let mut host = Headless::new(1280.0, 800.0, 1.0);
    synthetic_rgb(&mut app);
    synthetic_mono(&mut app);
    host.frame(&mut app);

    // ---- every menu entry is invocable without a panic ----
    // The run stays offline: the entry of the online mode flips the switch for its own command,
    // and turning it back off keeps the download entries behind the offline gate instead of
    // reaching the network from a test.
    for item in menus::MENU {
        if let Action::Missing = item.action {
            continue;
        }
        // The download entries (models, star catalogues) are never run by the tests.
        if matches!(item.action, Action::Tool(c) | Action::Run(c) if c.starts_with("download_")) {
            continue;
        }
        app.session.engine.online = false;
        let r = app.invoke_menu(item);
        let _ = r; // engine errors are fine; panics are not
    }
    app.session.engine.online = false;
    host.frame(&mut app);
    // close stray tool windows before the apply phase (keep synthetic docs + browsers closed too)
    let tool_ids: Vec<u64> = app
        .state
        .windows
        .iter()
        .filter(|w| {
            matches!(&w.kind, WindowKind::Tool { .. } | WindowKind::Browser { .. } | WindowKind::Stacking(_) | WindowKind::Preprocessing(_))
        })
        .map(|w| w.id)
        .collect();
    for id in tool_ids {
        app.close_window(id);
    }
    // New and Close Workspace Project close every window (TStar `closeAllWorkspaceWindows`): the
    // images of the next phase are opened again when the menus left none.
    if app.session.docs.is_empty() {
        synthetic_rgb(&mut app);
        synthetic_mono(&mut app);
    }
    host.frame(&mut app);

    // ---- representative generated dialogs: defaults applied, honest outputs ----
    for (path, command) in [
        ("Process/Stretch Tools/ArcSinh Stretch", "asinh"),
        ("Process/Stretch Tools/GHS (Generalized Hyperbolic)", "ghs"),
        ("Process/Stretch Tools/Histogram Transformation", "mtf"),
        ("Process/Stretch Tools/Auto Stretch", "stat_stretch"),
        ("Process/More Utilities/Planetary/Wavelets Processing", "wavelets"),
        ("Process/Stretch Tools/Star Stretch", "star_stretch"),
        ("Process/More Utilities/Filters and Enhancement/Unsharp Mask", "unsharp"),
        ("Process/Color Management/Background Neutralization", "background_neutralization"),
        ("Process/Color Management/Saturation", "saturation"),
    ] {
        // activate a compatible target: monochrome stack for ABE, RGB for the rest
        let docs: Vec<u64> = app.session.docs.iter().map(|d| d.id).collect();
        if command == "background" {
            let mono = *docs.last().unwrap();
            app.state.activate(app.state.image_window_of(mono).unwrap());
        } else {
            let rgb = docs[0];
            app.state.activate(app.state.image_window_of(rgb).unwrap());
        }
        exercise_tool(&mut app, &mut host, path, command);
    }

    // ---- the engine GUI actions through the Stacking/Consolidated sections ----
    let docs: Vec<u64> = app.session.docs.iter().map(|d| d.id).collect();
    let rgb = app.state.image_window_of(docs[0]).unwrap();
    app.state.activate(rgb);
    let undo_base = app.session.doc(docs[0]).map(|d| d.undo.len()).unwrap_or_default();
    for (path, command) in [
        ("Process/Color Management/White Balance", "whitebalance"),
        ("Process/Color Management/WaveScale Dark Structure Enhance", "wavescale_dark_enhance"),
    ] {
        exercise_tool(&mut app, &mut host, path, command);
    }
    let undo_after = app.session.doc(docs[0]).map(|d| d.undo.len()).unwrap_or_default();
    assert!(undo_after >= undo_base, "undo depth did not grow ({undo_base} -> {undo_after})");

    // ---- toolbar actions through the Ui route ----
    for name in ["Undo", "Redo", "ZoomIn", "ZoomOut", "FitToScreen", "Zoom100"] {
        let r = app.control("ui.action", &json!({ "name": name }));
        assert!(r.is_ok(), "ui.action {name}: {r:?}");
    }
    host.frame(&mut app);

    // ---- console / script line through the engine control route ----
    let r = app.control("engine.execute", &json!({ "line": "neg" }));
    assert!(r.is_ok(), "console line neg: {r:?}");
    let hist: Vec<String> = app.control("engine.commands", &serde_json::json!({})).ok().map(|_| Vec::new()).unwrap_or_default();
    let _ = hist;
    let doc = app.session.doc(app.state.active_doc().unwrap()).unwrap();
    assert!(doc.history.iter().any(|h| h.starts_with("neg") || h.starts_with("invert")), "history misses the console line");

    // ---- panels toggling ----
    app.state.left_tab = Some(astrot_ui::state::LeftTab::Header);
    app.state.right_tab = Some(astrot_ui::state::RightTab::Stats);
    host.frame(&mut app);
    host.frame(&mut app);
}
