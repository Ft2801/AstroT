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
// This file is an original work of AstroT: no code of another suite is
// incorporated in it.
// -----------------------------------------------------------------------------

//! The behaviour of the interface the user relies on, frame by frame as the app runs it: the
//! console that opens for a moment, the preferences of the startup, and the previews of the tools,
//! which never reach the image until Apply (closing a tool, undo and redo with a tool open).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::app::AstroTApp;
use crate::snapshot::Headless;
use crate::state::{LeftTab, WindowKind};

fn app() -> AstroTApp {
    let mut app = AstroTApp::new().without_splash();
    // No network in the tests: the startup check of the catalogue server stays off.
    app.session.engine.online = false;
    app
}

fn frames(h: &mut Headless, app: &mut AstroTApp, seconds: f64) {
    for _ in 0..(seconds * 30.0).ceil() as usize {
        h.frame(app);
    }
}

fn ramp_doc(app: &mut AstroTApp) -> u64 {
    let data: Vec<f32> = (0..64 * 48 * 3).map(|i| ((i * 37) % 1000) as f32 / 4000.0).collect();
    let image = astrot_core::Image::from_planar(64, 48, 3, data).unwrap();
    let doc = app.session.add_image("behaviour.fit", image, None);
    app.show_doc(doc);
    doc
}

fn pixels(app: &AstroTApp, doc: u64) -> (Vec<f32>, u64) {
    let d = app.session.doc(doc).unwrap();
    (d.image.data().to_vec(), d.revision)
}

/// Open `command` on the active image with its preview on and one strong value.
fn open_previewing(app: &mut AstroTApp, command: &str, key: &str, value: serde_json::Value) -> u64 {
    let id = app.open_tool(command).unwrap();
    if let Some(w) = app.state.window_mut(id)
        && let WindowKind::Tool { values, preview, .. } = &mut w.kind
    {
        *preview = true;
        if let Some(o) = values.as_object_mut() {
            o.insert(key.to_string(), value);
        }
    }
    id
}

#[test]
fn a_log_line_opens_the_console_for_two_seconds_then_it_closes() {
    let mut app = app();
    app.settings.console_auto_open = true;
    let mut h = Headless::new(1200.0, 800.0, 1.0);
    frames(&mut h, &mut app, 0.2);
    app.show_console_temporarily(2.0);
    frames(&mut h, &mut app, 0.5);
    assert_eq!(app.state.left_tab, Some(LeftTab::Console), "the console opens at once");
    frames(&mut h, &mut app, 2.5);
    assert_eq!(app.state.left_tab, None, "and closes after the two seconds");
}

#[test]
fn the_console_stays_closed_when_auto_open_is_off() {
    let mut app = app();
    app.settings.console_auto_open = false;
    let mut h = Headless::new(1200.0, 800.0, 1.0);
    frames(&mut h, &mut app, 0.2);
    app.show_console_temporarily(2.0);
    frames(&mut h, &mut app, 0.5);
    assert_eq!(app.state.left_tab, None);
}

#[test]
fn a_console_the_user_opened_is_not_closed_by_the_timer() {
    let mut app = app();
    app.settings.console_auto_open = true;
    let mut h = Headless::new(1200.0, 800.0, 1.0);
    frames(&mut h, &mut app, 0.2);
    app.state.left_tab = Some(LeftTab::Console);
    app.show_console_temporarily(2.0);
    frames(&mut h, &mut app, 3.0);
    assert_eq!(app.state.left_tab, Some(LeftTab::Console));
}

#[test]
fn the_startup_respects_the_welcome_and_update_switches() {
    // Both off: neither the welcome window nor the update check after the two seconds.
    // The headless app keeps the startup dialogs off: they are turned on as the app has them.
    let mut app = app();
    app.startup_dialogs_enabled = true;
    app.settings.show_welcome = false;
    app.settings.check_updates = false;
    let mut h = Headless::new(1200.0, 800.0, 1.0);
    frames(&mut h, &mut app, 3.0);
    assert!(!app.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Welcome)), "no welcome window");
    assert!(!app.update_started, "no update check");
    // The welcome switch on: the window comes up (the update check stays off).
    let mut app = self::app();
    app.startup_dialogs_enabled = true;
    app.settings.show_welcome = true;
    app.settings.check_updates = false;
    let mut h = Headless::new(1200.0, 800.0, 1.0);
    frames(&mut h, &mut app, 3.0);
    assert!(app.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Welcome)), "the welcome window opens");
    assert!(!app.update_started);
}

#[test]
fn closing_a_tool_with_its_preview_on_leaves_the_image_as_it_was() {
    let cases: [(&str, &str, serde_json::Value); 6] = [
        ("asinh", "beta", serde_json::json!(50.0)),
        ("mtf", "midtones", serde_json::json!(0.1)),
        ("ghs", "d", serde_json::json!(5.0)),
        ("saturation", "amount", serde_json::json!(2.0)),
        ("scnr", "amount", serde_json::json!(1.0)),
        ("star_stretch", "amount", serde_json::json!(8.0)),
    ];
    for (command, key, value) in cases {
        let mut app = app();
        let mut h = Headless::new(1200.0, 800.0, 1.0);
        let doc = ramp_doc(&mut app);
        frames(&mut h, &mut app, 0.2);
        let before = pixels(&app, doc);
        let tool = open_previewing(&mut app, command, key, value);
        frames(&mut h, &mut app, 1.0);
        assert_eq!(pixels(&app, doc), before, "{command}: the preview does not touch the image");
        app.close_window(tool);
        frames(&mut h, &mut app, 1.0);
        assert_eq!(pixels(&app, doc), before, "{command}: closing the tool leaves the image as it was");
        assert!(app.session.doc(doc).unwrap().preview_lut.is_none(), "{command}: no preview table stays on the display");
        assert!(!app.state.windows.iter().any(|w| w.id == tool), "{command}: the tool is closed");
    }
}

#[test]
fn undo_and_redo_with_a_tool_open_never_burn_its_preview() {
    let mut app = app();
    let mut h = Headless::new(1200.0, 800.0, 1.0);
    let doc = ramp_doc(&mut app);
    frames(&mut h, &mut app, 0.2);
    let original = pixels(&app, doc).0;
    app.exec_console_line("asinh 20").unwrap();
    let applied = pixels(&app, doc).0;
    assert_ne!(original, applied);
    let tool = open_previewing(&mut app, "asinh", "beta", serde_json::json!(50.0));
    frames(&mut h, &mut app, 1.0);
    app.ui_action(crate::menus::UiAction::Undo).unwrap();
    frames(&mut h, &mut app, 1.0);
    assert_eq!(pixels(&app, doc).0, original, "undo gives back the image before the command, not the preview");
    app.ui_action(crate::menus::UiAction::Redo).unwrap();
    frames(&mut h, &mut app, 1.0);
    assert_eq!(pixels(&app, doc).0, applied, "redo gives back the command alone");
    app.close_window(tool);
    frames(&mut h, &mut app, 1.0);
    assert_eq!(pixels(&app, doc).0, applied, "closing the tool after undo/redo changes nothing");
    assert_eq!(app.session.doc(doc).unwrap().undo.len(), 1, "the preview never added a step to the history");
}

/// Run `src` in the JavaScript console of `app`, frame after frame, until it ends.
fn run_js(h: &mut Headless, app: &mut AstroTApp, src: &str) -> Vec<String> {
    app.js_rt.start(src.to_string());
    for _ in 0..600 {
        h.frame(app);
        if !app.js_rt.is_running() {
            break;
        }
    }
    h.frame(app);
    app.js_rt.output.lock().map(|o| o.iter().map(|(_, t)| t.clone()).collect()).unwrap_or_default()
}

#[test]
fn the_javascript_console_reaches_every_command_of_the_engine() {
    let mut app = app();
    let mut h = Headless::new(1200.0, 800.0, 1.0);
    let doc = ramp_doc(&mut app);
    frames(&mut h, &mut app, 0.2);
    let before = pixels(&app, doc).0;
    let out = run_js(
        &mut h,
        &mut app,
        "var n = App.commands(); Console.log('count ' + n.length + ' ' + (n.indexOf('planet_wavelets') >= 0) + ' ' + (n.indexOf('stack') >= 0));\n\
         App.run('asinh 20'); Console.log('ran');\n\
         try { App.run('no_such_command 1'); } catch (e) { Console.log('error caught'); }\n\
         try { App.run(''); } catch (e) { Console.log('empty refused'); }
         var c = new Curves(); c.points = [[0, 0], [0.5, 0.7], [1, 1]]; c.executeOn(App.activeWindow()); Console.log('curves');",
    );
    assert!(out.iter().any(|l| l.starts_with("count ") && l.ends_with(" true true")), "{out:?}");
    let count: usize = out.iter().find_map(|l| l.strip_prefix("count ")?.split(' ').next()?.parse().ok()).unwrap_or(0);
    assert!(count > 400, "every command of the engine is listed: {count}");
    assert!(
        out.iter().any(|l| l == "ran") && out.iter().any(|l| l == "error caught") && out.iter().any(|l| l == "empty refused"),
        "{out:?}"
    );
    assert_ne!(pixels(&app, doc).0, before, "App.run changed the image");
    assert!(out.iter().any(|l| l == "curves"), "a curve written as TStar's pairs runs: {out:?}");
    assert_eq!(app.session.doc(doc).unwrap().undo.len(), 2, "each command is one step of the history");
}

#[test]
fn every_process_of_the_javascript_console_runs_with_its_defaults() {
    // External programs, models, catalogues or a second image: they report what is missing.
    let needs_more = [
        "cosmic_clarity",
        "graxpert",
        "starnet",
        "rar",
        "platesolve",
        "pcc",
        "spcc",
        "rgbcomp",
        "nb_normalization",
        "nb_rgb_stars",
        "continuum_subtract",
        "recombine_luminance",
        "star_recomposition",
        "image_blend",
        "align_channels",
        "blink_comparator",
        "debayer",
        "cbe",
        "astrospike",
    ];
    let mut failures = Vec::new();
    for spec in crate::jsconsole_data::PROCESSES {
        // The window-only classes (`@ui:`) say so instead of running.
        if needs_more.contains(&spec.cmd) || spec.cmd.starts_with('@') {
            continue;
        }
        let mut app = app();
        let mut h = Headless::new(1200.0, 800.0, 1.0);
        ramp_doc(&mut app);
        frames(&mut h, &mut app, 0.1);
        let src = format!(
            "try {{ var p = new {id}(); p.executeOn(App.activeWindow()); Console.log('ok'); }} catch (e) {{ Console.log('fail ' + e); }}",
            id = spec.id
        );
        let out = run_js(&mut h, &mut app, &src);
        if !out.iter().any(|l| l == "ok") {
            failures.push(format!("{} ({}): {:?}", spec.id, spec.cmd, out.iter().filter(|l| l.starts_with("fail")).collect::<Vec<_>>()));
        }
    }
    assert!(failures.is_empty(), "{} processes:\n{}", failures.len(), failures.join("\n"));
}
