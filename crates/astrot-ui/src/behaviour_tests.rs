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

//! The behaviour of the interface the user relies on, frame by frame as the app runs it: the
//! console that opens for a moment, the preferences of the startup, and the previews of the tools,
//! which never reach the image until Apply (closing a tool, undo and redo with a tool open).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::app::{AstroTApp, Pending};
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
        // The JS runtime is a worker thread. Yield between headless frames so fast test loops do
        // not starve it on platforms with a less eager scheduler (notably Windows).
        std::thread::sleep(std::time::Duration::from_millis(1));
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
    assert_eq!(count, astrot_engine::Engine::new().commands().len(), "every command of the engine is listed");
    assert!(
        out.iter().any(|l| l == "ran") && out.iter().any(|l| l == "error caught") && out.iter().any(|l| l == "empty refused"),
        "{out:?}"
    );
    assert_ne!(pixels(&app, doc).0, before, "App.run changed the image");
    assert!(out.iter().any(|l| l == "curves"), "a curve written as pairs runs: {out:?}");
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

/// The widgets of an open scripted dialog, depth first: (kind, id, text).
fn dialog_widgets(app: &AstroTApp) -> Vec<(String, i64, String)> {
    fn walk(w: &serde_json::Value, out: &mut Vec<(String, i64, String)>) {
        let k = w.get("k").and_then(serde_json::Value::as_str).unwrap_or_default().to_string();
        let id = w.get("wid").and_then(serde_json::Value::as_i64).unwrap_or(0);
        let t = w.get("text").and_then(serde_json::Value::as_str).unwrap_or_default().to_string();
        out.push((k, id, t));
        for c in w.get("children").and_then(|c| c.as_array()).into_iter().flatten() {
            walk(c, out);
        }
    }
    let mut out = Vec::new();
    if let Some(r) = app.js_dialog.as_ref().and_then(|d| d.root.as_ref()) {
        walk(r, &mut out);
    }
    out
}

fn press(h: &mut Headless, app: &mut AstroTApp, event: (i64, &str, f64)) {
    if let Some(d) = app.js_dialog.as_mut() {
        d.events.push((event.0, event.1.to_string(), event.2));
    }
    // The handlers run on the worker: frames until it took the events and the window got the
    // tree back (the preview of a release computes 65536-entry tables in JavaScript).
    let t0 = std::time::Instant::now();
    while t0.elapsed().as_secs() < 30 {
        h.frame(app);
        let pending = app.js_dialog.as_ref().is_some_and(|d| !d.events.is_empty());
        if !pending && t0.elapsed().as_millis() > 300 {
            break;
        }
    }
    frames(h, app, 0.5);
}

#[test]
fn the_tstar_histogram_script_runs_as_in_tstar() {
    // The reference's own JS-Scripts/MTF_HistogramTool.js: live histogram and clipping labels, the
    // preview tables of setPreviewLUT, the slider release, and OK applying the stretch.
    let mut app = app();
    let mut h = Headless::new(1200.0, 900.0, 1.0);
    let doc = ramp_doc(&mut app);
    frames(&mut h, &mut app, 0.2);
    let before = pixels(&app, doc).0;
    app.js_rt.start(include_str!("../../../JS-Scripts/MTF_HistogramTool.js").to_string());
    let t0 = std::time::Instant::now();
    while t0.elapsed().as_secs() < 60 {
        h.frame(&mut app);
        if app.js_dialog.as_ref().is_some_and(|d| d.root.is_some()) || !app.js_rt.is_running() {
            break;
        }
    }
    eprintln!("dialog open after {:.1} s", t0.elapsed().as_secs_f64());
    frames(&mut h, &mut app, 0.3);
    let widgets = dialog_widgets(&app);
    assert!(!widgets.is_empty(), "the dialog is open: {:?}", app.js_rt.output.lock().map(|o| o.clone()).unwrap_or_default());
    assert!(app.session.doc(doc).unwrap().preview_tables.is_some(), "the preview tables of setPreviewLUT are on the view");
    let sliders: Vec<i64> = widgets.iter().filter(|w| w.0 == "slider").map(|w| w.1).collect();
    let spins: Vec<i64> = widgets.iter().filter(|w| w.0 == "spinbox").map(|w| w.1).collect();
    assert_eq!((sliders.len(), spins.len()), (3, 3), "{widgets:?}");
    let low_label = |app: &AstroTApp| dialog_widgets(app).into_iter().find(|w| w.2.starts_with("Low:")).map(|w| w.2).unwrap_or_default();
    let low_before = low_label(&app);
    let rev_before = app.session.doc(doc).unwrap().revision;
    // Shadows to 0.05: the handler moves the spin box and clips the dark end.
    press(&mut h, &mut app, (sliders[0], "valueChanged", 500.0));
    let spin = app.js_dialog.as_ref().and_then(|d| d.values.get(&spins[0]).copied()).unwrap_or(-1.0);
    assert!((spin - 0.05).abs() < 1e-9, "the spin box follows the slider: {spin}");
    assert_ne!(low_label(&app), low_before, "the clipping label is live");
    // Release: the preview is drawn again with the new tables.
    press(&mut h, &mut app, (sliders[0], "sliderReleased", 500.0));
    // the script redraws the preview on its own thread: a loaded machine takes a few frames more
    let t_rel = std::time::Instant::now();
    while app.session.doc(doc).unwrap().revision <= rev_before && t_rel.elapsed().as_secs() < 30 {
        h.frame(&mut app);
    }
    assert!(app.session.doc(doc).unwrap().revision > rev_before, "the preview follows the release");
    assert_eq!(pixels(&app, doc).0, before, "nothing reaches the pixels before Apply");
    // OK: the stretch is applied and the dialog closes.
    let ok = widgets.iter().find(|w| w.0 == "button" && w.2 == "OK").map(|w| w.1).unwrap();
    press(&mut h, &mut app, (ok, "clicked", 1.0));
    let t1 = std::time::Instant::now();
    while t1.elapsed().as_secs() < 60 && app.js_rt.is_running() {
        h.frame(&mut app);
    }
    // The frame after the end of the script closes the run: the previews it left go then.
    h.frame(&mut app);
    assert!(app.js_dialog.is_none(), "OK closes the dialog");
    assert_ne!(pixels(&app, doc).0, before, "OK applies the stretch");
    assert!(app.session.doc(doc).unwrap().preview_tables.is_none(), "the preview tables are gone");
}

/// The output of one example script of the Scripts combo, run to its end on `app`.
fn run_example(h: &mut Headless, app: &mut AstroTApp, name: &str) -> Vec<String> {
    let src = crate::jsconsole_data::EXAMPLE_SCRIPTS.iter().find(|(n, _)| *n == name).map(|(_, t)| *t).unwrap();
    // The worker reads the view list the interface publishes on every frame: render one
    // before starting, as in the real console where the windows are on screen before Run
    // is pressed. Without it the worker can read the still-empty list on a fast scheduler.
    h.frame(app);
    app.js_rt.start(src.to_string());
    let t0 = std::time::Instant::now();
    while t0.elapsed().as_secs() < 120 && app.js_rt.is_running() {
        h.frame(app);
    }
    h.frame(app);
    let out: Vec<String> = app.js_rt.output.lock().map(|o| o.iter().map(|(_, t)| t.clone()).collect()).unwrap_or_default();
    assert!(!out.iter().any(|l| l.contains("Error")), "{name}: {out:#?}");
    out
}

#[test]
fn every_example_script_runs_and_does_what_it_says() {
    let mut h = Headless::new(1200.0, 800.0, 1.0);
    let fresh = app;
    let names: Vec<&str> = crate::jsconsole_data::EXAMPLE_SCRIPTS.iter().map(|(n, _)| *n).collect();
    assert_eq!(names.len(), 8, "{names:?}");

    // Workflows on a colour image: each step lands in the pixels.
    for name in ["Auto_Stretch_Workflow.js", "Background_And_Color.js"] {
        let mut app = fresh();
        let doc = ramp_doc(&mut app);
        let before = pixels(&app, doc).0;
        let out = run_example(&mut h, &mut app, name);
        assert_ne!(pixels(&app, doc).0, before, "{name} changes the image: {out:#?}");
        assert!(out.iter().any(|l| l.starts_with("Median")), "{name}: {out:#?}");
    }

    // Read-only report: statistics of every channel, the image untouched.
    let mut app = fresh();
    let doc = ramp_doc(&mut app);
    let before = pixels(&app, doc);
    let out = run_example(&mut h, &mut app, "Image_Report.js");
    assert_eq!(pixels(&app, doc), before, "the report changes nothing");
    assert_eq!(out.iter().filter(|l| l.contains(": min ")).count(), 3, "{out:#?}");
    assert_eq!(out.iter().filter(|l| l.trim_start().starts_with("Peak ")).count(), 3, "{out:#?}");

    // Tools explorer: tools listed with their parameters, menu entries counted.
    let out = run_example(&mut h, &mut app, "Tools_Explorer.js");
    assert!(out.iter().any(|l| l.contains("tools listed")) && out.iter().any(|l| l.contains("menu entries")), "{out:#?}");

    // A standalone copy processed and saved beside the file; the window keeps its pixels.
    let dir = std::env::temp_dir().join(format!("astrot_examples_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = fresh();
    let data: Vec<f32> = (0..64 * 48 * 3).map(|i| ((i * 37) % 1000) as f32 / 4000.0).collect();
    let doc = app.session.add_image("copy.fit", astrot_core::Image::from_planar(64, 48, 3, data).unwrap(), Some(dir.join("copy.fit")));
    app.show_doc(doc);
    let before = pixels(&app, doc);
    let out = run_example(&mut h, &mut app, "Process_Copy_And_Save.js");
    assert_eq!(pixels(&app, doc), before, "the window is not touched: {out:#?}");
    let saved = dir.join("copy_web.tif");
    assert!(saved.is_file(), "{out:#?}");
    let back = astrot_io::load(&saved).unwrap();
    assert_eq!((back.width(), back.height(), back.channels()), (64, 48, 3));
    assert!(app.session.docs.iter().any(|d| d.title.contains("copy_web")), "the result opens in a window");
    std::fs::remove_dir_all(&dir).ok();

    // Narrowband: three mono windows found by title, combined into a new colour window.
    let mut app = fresh();
    for (i, t) in ["Ha.fit", "OIII.fit", "SII.fit"].iter().enumerate() {
        let data: Vec<f32> = (0..64 * 48).map(|k| ((k * (i + 3)) % 500) as f32 / 1000.0).collect();
        let d = app.session.add_image(*t, astrot_core::Image::from_planar(64, 48, 1, data).unwrap(), None);
        app.show_doc(d);
    }
    let n = app.session.docs.len();
    let out = run_example(&mut h, &mut app, "Narrowband_Combine.js");
    assert!(out.iter().any(|l| l.starts_with("Combining SHO")), "{out:#?}");
    assert_eq!(app.session.docs.len(), n + 1, "one new window: {out:#?}");
    assert_eq!(app.session.docs.last().unwrap().image.channels(), 3);

    // Interactive arcsinh: the slider previews on the display only, Apply stretches.
    let mut app = fresh();
    let doc = ramp_doc(&mut app);
    let before = pixels(&app, doc).0;
    let src = crate::jsconsole_data::EXAMPLE_SCRIPTS.iter().find(|(n, _)| *n == "Interactive_Arcsinh_Preview.js").unwrap().1;
    // One frame first so the worker sees the open window (see run_example).
    h.frame(&mut app);
    app.js_rt.start(src.to_string());
    let t0 = std::time::Instant::now();
    while t0.elapsed().as_secs() < 60 && !app.js_dialog.as_ref().is_some_and(|d| d.root.is_some()) && app.js_rt.is_running() {
        h.frame(&mut app);
    }
    frames(&mut h, &mut app, 0.3);
    let widgets = dialog_widgets(&app);
    let slider = widgets.iter().find(|w| w.0 == "slider").map(|w| w.1).expect("the dialog is open");
    press(&mut h, &mut app, (slider, "valueChanged", 200.0));
    assert!(app.session.doc(doc).unwrap().preview_tables.is_some(), "the slider previews");
    assert_eq!(pixels(&app, doc).0, before, "the preview leaves the data alone");
    let apply = widgets.iter().find(|w| w.0 == "button" && w.2 == "Apply").map(|w| w.1).unwrap();
    press(&mut h, &mut app, (apply, "clicked", 1.0));
    let t1 = std::time::Instant::now();
    while t1.elapsed().as_secs() < 60 && app.js_rt.is_running() {
        h.frame(&mut app);
    }
    assert_ne!(pixels(&app, doc).0, before, "Apply stretches");
    assert!(app.session.doc(doc).unwrap().preview_tables.is_none(), "the preview is cleared");
}

#[test]
fn a_script_invokes_any_menu_entry() {
    let mut app = app();
    let mut h = Headless::new(1200.0, 800.0, 1.0);
    ramp_doc(&mut app);
    let n = app.state.windows.len();
    let out = run_js(
        &mut h,
        &mut app,
        "Console.log(App.menus().length > 100); Console.log(App.menu('Process/Stretch Tools/Auto Stretch'));          try { App.menu('No/Such/Entry'); } catch (e) { Console.log('refused'); }",
    );
    assert!(out.len() >= 3, "the script produced three log lines: {out:?}");
    assert_eq!(&out[..3], &["true", "Process/Stretch Tools/Auto Stretch", "refused"], "{out:?}");
    assert_eq!(app.state.windows.len(), n + 1, "the tool window opened");
}

#[test]
fn every_widget_has_tstars_set_methods() {
    let mut app = app();
    let mut h = Headless::new(800.0, 600.0, 1.0);
    let out = run_js(
        &mut h,
        &mut app,
        "var l = new Label('a'); l.setText('b'); l.setAlignment(4); l.setToolTip('t'); l.setEnabled(false);\n\
         var s = new Slider(); s.setMin(1); s.setMax(9); s.setValue(5); s.setOnSliderReleased(function(){});\n\
         var p = new SpinBox(); p.setPrecision(3); p.setSuffix(' px'); var c = new CheckBox('x'); c.setChecked(true);\n\
         var b = new PushButton('go'); b.setCheckable(true); var d = new Dialog(); d.setDialogWidth(500); d.setWindowTitle('T');\n\
         var h2 = new ScriptHistogram(); h2.setMinHeightHint(90); h2.setShowCurve(false); var z = new HorizontalSizer(); z.setSpacing(3);\n\
         Console.log([l.text, l.alignment, l.toolTip, l.enabled, s.min, s.max, s.value, typeof s.onSliderReleased, p.precision, p.suffix, c.checked, b.checkable, d.width, d.windowTitle, h2.minHeight, h2.showCurve, z.spacing].join('|'));",
    );
    assert!(out.iter().any(|l| l == "b|4|t|false|1|9|5|function|3| px|true|true|500|T|90|false|3"), "{out:?}");
}

#[test]
fn every_tool_of_the_engine_runs_from_javascript_with_its_parameters() {
    let mut app = app();
    let mut h = Headless::new(1200.0, 800.0, 1.0);
    let doc = ramp_doc(&mut app);
    // A grey image to recombine as luminance: a parameter that takes an image.
    let lum = astrot_core::Image::from_planar(64, 48, 1, vec![0.3; 64 * 48]).unwrap();
    let lum_doc = app.session.add_image("lum.fit", lum, None);
    frames(&mut h, &mut app, 0.2);
    app.state.active = app.state.image_window_of(doc);
    let before = pixels(&app, doc).0;
    let src = format!(
        "var n = Tools.list(); Console.log('tools ' + n.length + ' ' + (n.indexOf('planet_wavelets') >= 0));\n\
         var hf = Tools.params('planet_wavelets').filter(function (p) {{ return p.key === 'hf'; }})[0];\n\
         Console.log('hf ' + hf.type + ' ' + hf.min + ' ' + hf.max + ' ' + hf.default);\n\
         var t = new Tool('planet_wavelets'); t.hf = 20; t.noise = 0; var main = App.windows().filter(function (v) {{ return v.id === {doc}; }})[0];\n\
         t.executeOn(main); Console.log('wavelets done');\n\
         Tools.run('asinh', {{ beta: 30 }}, main); Console.log('asinh done');\n\
         var rl = Tools.create('recombine_luminance'); rl.file = App.windows().filter(function (v) {{ return v.id === {lum_doc}; }})[0]; rl.executeOn(main); Console.log('luminance done');\n\
         try {{ new Tool('no_such_tool'); }} catch (e) {{ Console.log('unknown refused'); }}"
    );
    let out = run_js(&mut h, &mut app, &src);
    let count: usize = out.iter().find_map(|l| l.strip_prefix("tools ")?.split(' ').next()?.parse().ok()).unwrap_or(0);
    assert!(count > 400, "{out:?}");
    assert!(out.iter().any(|l| l.starts_with("hf number 0 200 10")), "{out:?}");
    for done in ["wavelets done", "asinh done", "luminance done", "unknown refused"] {
        assert!(out.iter().any(|l| l == done), "{done}: {out:?}");
    }
    assert_ne!(pixels(&app, doc).0, before);
    assert_eq!(app.session.doc(doc).unwrap().undo.len(), 3, "each tool is one step of the history");
}

/// Every text of the Script section: the quick start, the entries, the notes, the headings, and
/// the summaries, labels and tool tips of the tools.
fn script_section_texts() -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = Vec::new();
    for s in crate::jsconsole_data::QUICK_START {
        out.push(("quick".into(), s));
    }
    for e in crate::jsconsole_data::API_ENTRIES {
        out.push((format!("entry {}", e.name), e.desc));
        for (n, d) in e.methods.iter().chain(e.props.iter()) {
            out.push((format!("{} {}", e.name, n), d));
        }
    }
    for (k, n) in crate::jsconsole_data::PROPERTY_NOTES {
        out.push((format!("note {k}"), n));
    }
    for h in [
        "AstroT Scripting API Reference",
        "Search:",
        "Quick start",
        "Global objects",
        "Processes (scripting API)",
        "Properties",
        "Methods",
        "Property",
        "Type",
        "Default",
        "Description",
        "Runs the tool:",
        "Tools: every tool with every parameter",
        "Use them with new Tool(name) or Tools.run(name, values, view); the keys are those below.",
        "Command:",
        "No parameters.",
        "Key",
        "Range or options",
        "Example (double-click to insert)",
        "Double-click an example to insert it into the editor.",
        "number",
        "integer",
        "boolean",
        "image",
        "list",
        "text",
        "choice",
        "file",
    ] {
        out.push(("heading".into(), h));
    }
    let e = astrot_engine::Engine::new();
    for c in e.commands() {
        out.push((format!("tool {}", c.name), c.summary));
        for p in c.params {
            out.push((format!("tool {} label", c.name), p.label.trim().trim_end_matches(':')));
            out.push((format!("tool {} tip", c.name), p.tooltip));
        }
    }
    out.retain(|(_, s)| !s.trim().is_empty());
    out
}

#[test]
#[ignore = "report"]
fn report_untranslated_script_texts() {
    let texts = script_section_texts();
    let mut missing: Vec<String> = Vec::new();
    for (k, s) in &texts {
        let it = |x: &str| crate::l10n::tr(crate::l10n::Lang::It, x).to_string();
        if it(s) == *s && it(&format!("{s}:")) == format!("{s}:") {
            missing.push(format!("{k}\t{s}"));
        }
    }
    missing.sort();
    missing.dedup();
    let groups = ["quick", "entry", "note", "heading", "tool"];
    for g in groups {
        eprintln!(
            "{g}: {}",
            missing.iter().filter(|m| m.starts_with(g) || (g == "entry" && !groups.iter().any(|x| m.starts_with(x)))).count()
        );
    }
    let unique: std::collections::BTreeSet<&str> = missing.iter().map(|m| m.split('\t').nth(1).unwrap_or("")).collect();
    eprintln!("unique texts without Italian: {} of {}", unique.len(), texts.len());
    std::fs::write(std::env::temp_dir().join("astrot_script_untranslated.txt"), unique.into_iter().collect::<Vec<_>>().join("\n")).ok();
}

/// Every tool window opens tall enough for all its rows: after the frames of the automatic fit,
/// no scroll area of a tool hides content unless the window already fills the workspace.
#[test]
fn every_tool_window_opens_with_all_its_rows_visible() {
    // A desktop screen and a laptop one.
    tool_windows_fit(1600.0, 1000.0);
    tool_windows_fit(1366.0, 768.0);
}

fn tool_windows_fit(width: f32, height: f32) {
    use crate::menus;
    let mut app = crate::AstroTApp::new().without_splash();
    let scratch = std::env::temp_dir().join(format!("astrot_fit_scan_{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    app.session.engine.cwd = scratch.clone();
    let mut host = crate::Headless::new(width, height, 1.0);
    let data: Vec<f32> = (0..96 * 64 * 3).map(|i| 0.05 + ((i * 37) % 101) as f32 / 400.0).collect();
    let doc = app.session.add_image("fit", astrot_core::Image::from_planar(96, 64, 3, data).unwrap(), None);
    app.show_doc(doc);
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let mut hidden_rows = Vec::new();
    for item in menus::MENU {
        let menus::Action::Tool(cmd) = item.action else { continue };
        if cmd.starts_with("download_") {
            continue;
        }
        let before: Vec<u64> = app.state.windows.iter().map(|w| w.id).collect();
        let _ = app.invoke_menu(item);
        for _ in 0..20 {
            host.frame(&mut app);
        }
        let opened: Vec<u64> = app.state.windows.iter().map(|w| w.id).filter(|id| !before.contains(id)).collect();
        for id in &opened {
            let hidden: f32 = host.ctx.data(|d| d.get_temp(egui::Id::unique(("tool.hidden", *id)))).unwrap_or(0.0);
            // A window at its cap (95 % of the workspace) has no more room to give: its rows scroll.
            let full = app.state.window(*id).is_some_and(|w| w.rect[3] >= (app.state.mdi_size[1] * crate::state::MAX_HEIGHT).floor() - 1.0);
            if hidden > 1.0 && !full {
                let r = app.state.window(*id).map(|w| w.rect).unwrap_or_default();
                hidden_rows.push(format!("{} ({cmd}): {hidden:.0} px hidden, window {r:?}, workspace {:?}", item.path, app.state.mdi_size));
            }
        }
        for id in opened {
            app.close_window(id);
        }
        host.frame(&mut app);
    }
    let _ = std::fs::remove_dir_all(&scratch);
    assert!(
        hidden_rows.is_empty(),
        "windows that open with hidden rows ({width} x {height}):
{}",
        hidden_rows.join(
            "
"
        )
    );
}

/// A pull of a few pixels of the bottom edge changes the height of a tool window by those pixels,
/// and brings no scroll bar in when the window gets taller. A window whose rows all show has none.
#[test]
fn the_edge_of_a_tool_window_moves_with_the_pointer() {
    use crate::menus;
    let mut app = app();
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    let data: Vec<f32> = (0..96 * 64 * 3).map(|i| 0.05 + ((i * 37) % 101) as f32 / 400.0).collect();
    let doc = app.session.add_image("edge", astrot_core::Image::from_planar(96, 64, 3, data).unwrap(), None);
    app.show_doc(doc);
    let bars_key = egui::Id::unique("qt.bars");
    let mut wrong = Vec::new();
    for item in menus::MENU {
        let menus::Action::Tool(cmd) = item.action else { continue };
        if cmd.starts_with("download_") {
            continue;
        }
        let before: Vec<u64> = app.state.windows.iter().map(|w| w.id).collect();
        let _ = app.invoke_menu(item);
        for _ in 0..24 {
            host.frame(&mut app);
        }
        let opened: Vec<u64> = app.state.windows.iter().map(|w| w.id).filter(|id| !before.contains(id)).collect();
        for id in &opened {
            let bars = |host: &mut Headless, app: &mut AstroTApp| {
                host.ctx.data_mut(|d| d.remove::<Vec<String>>(bars_key));
                host.frame(app);
                host.ctx.data(|d| d.get_temp::<Vec<String>>(bars_key)).unwrap_or_default()
            };
            let cap = (app.state.mdi_size[1] * crate::state::MAX_HEIGHT).floor() - 1.0;
            let Some(start) = app.state.window(*id).map(|w| w.rect) else { continue };
            let shown = bars(&mut host, &mut app);
            // Rows taller than the workspace scroll in any window.
            let fits = |shown: &[String], h: f32| {
                shown.iter().any(|s| s.trim_end_matches(" px").parse::<f32>().is_ok_and(|hidden| h + hidden < cap))
            };
            if fits(&shown, start[3]) {
                wrong.push(format!("{cmd}: a bar at rest {shown:?} in {start:?}"));
            }
            if app.state.window(*id).is_none_or(|w| crate::mdi::sized_by_content(&w.kind)) {
                continue;
            }
            for dy in [8.0f32, -5.0] {
                let Some(from) = app.state.window(*id).map(|w| w.rect) else { continue };
                let Some(outer) = app.widget_rects.get(&format!("window.{id}")).copied() else { continue };
                let at = egui::pos2(outer[0] + outer[2] / 2.0, outer[1] + outer[3] - 2.0);
                let button = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                let to = at + egui::vec2(0.0, dy);
                for events in [
                    vec![egui::Event::PointerMoved(at)],
                    vec![button(at, true)],
                    vec![egui::Event::PointerMoved(at + egui::vec2(0.0, dy / 2.0))],
                    vec![egui::Event::PointerMoved(to)],
                    vec![],
                    vec![button(to, false)],
                ] {
                    host.queue(events);
                    host.frame(&mut app);
                }
                for _ in 0..4 {
                    host.frame(&mut app);
                }
                let now = app.state.window(*id).map(|w| w.rect).unwrap_or_default();
                let moved = now[3] - from[3];
                // Pulled up, a window stops at the height of its rows.
                let fine = if dy > 0.0 { (moved - dy).abs() <= 3.0 } else { moved <= 1.0 && moved >= dy - 3.0 };
                if !fine {
                    wrong.push(format!("{cmd}: pulled by {dy}, the height went {} -> {}", from[3], now[3]));
                }
                let shown = bars(&mut host, &mut app);
                if dy > 0.0 && fits(&shown, now[3]) {
                    wrong.push(format!("{cmd}: a bar {shown:?} once taller"));
                }
            }
        }
        for id in opened {
            app.close_window(id);
        }
        host.frame(&mut app);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The tools of two images open on the active one and on the one used before it, and stay so.
#[test]
fn a_tool_of_two_images_shows_two() {
    for (tool, keys) in [("blend", ["base", "file"]), ("star_recomposition", ["starless", "file"]), ("blink_comparator", ["view1", "file"])]
    {
        let mut app = app();
        let mut host = Headless::new(1200.0, 800.0, 1.0);
        for k in 0..3 {
            let doc = app.session.add_image(format!("n{k}"), astrot_core::Image::filled(64, 48, 3, 0.3).unwrap(), None);
            app.show_doc(doc);
        }
        let docs: Vec<u64> = app.session.docs.iter().map(|d| d.id).collect();
        let id = app.open_tool(tool).unwrap();
        frames(&mut host, &mut app, 1.0);
        let Some(WindowKind::Tool { values, .. }) = app.state.window(id).map(|w| &w.kind) else { panic!("{tool}") };
        assert_eq!(keys.map(|k| values[k].as_u64()), [Some(docs[2]), Some(docs[1])], "{tool}: {values}");
    }
}

/// Enter presses the main button of the active tool, Esc closes it, and neither is taken while a
/// field is being written.
#[test]
fn enter_applies_a_tool_and_escape_closes_it() {
    let mut app = app();
    app.state.left_tab = None;
    let mut host = Headless::new(1200.0, 800.0, 1.0);
    let doc = app.session.add_image("n", astrot_core::Image::filled(64, 48, 1, 0.3).unwrap(), None);
    app.show_doc(doc);
    // egui takes a second press without a release for a key held down
    let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    let width = |app: &AstroTApp| app.session.doc(doc).map(|d| d.image.width());
    let tool = app.open_tool("binning").unwrap();
    frames(&mut host, &mut app, 1.0);
    host.ctx.memory_mut(|m| m.request_focus(egui::Id::unique("a field")));
    host.queue(vec![key(egui::Key::Enter, true)]);
    frames(&mut host, &mut app, 0.3);
    assert_eq!(width(&app), Some(64), "the key was for the field");
    host.ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique("a field")));
    frames(&mut host, &mut app, 0.1);
    host.queue(vec![key(egui::Key::Enter, true)]);
    frames(&mut host, &mut app, 0.3);
    assert_eq!(width(&app), Some(64), "a key held down is not a press");
    host.queue(vec![key(egui::Key::Enter, false)]);
    host.frame(&mut app);
    host.queue(vec![key(egui::Key::Enter, true)]);
    let start = std::time::Instant::now();
    while width(&app) != Some(32) || app.job.is_some() {
        assert!(start.elapsed().as_secs() < 20, "Enter did not apply");
        host.frame(&mut app);
    }
    let tool = if app.state.window(tool).is_some() { tool } else { app.open_tool("binning").unwrap() };
    app.state.activate(tool);
    frames(&mut host, &mut app, 1.0);
    host.queue(vec![key(egui::Key::Escape, true)]);
    frames(&mut host, &mut app, 1.0);
    assert!(app.state.window(tool).is_none(), "Esc did not close");
    assert!(app.session.doc(doc).is_some(), "the image stays");
}

/// A tool with a Preview box opens with it checked, and its first preview has no error.
#[test]
fn a_tool_opens_with_its_preview() {
    let mut app = app();
    let mut host = Headless::new(1200.0, 800.0, 1.0);
    let data = (0..3 * 96 * 64).map(|i| 0.1 + 0.3 * ((i * 7919) % 101) as f32 / 101.0).collect();
    let doc = app.session.add_image("n", astrot_core::Image::from_planar(96, 64, 3, data).unwrap(), None);
    app.show_doc(doc);
    let names: Vec<&str> = app.session.engine.commands().iter().map(|s| s.name).collect();
    let mut wrong = Vec::new();
    let mut opened = 0;
    for name in names.into_iter().filter(|n| crate::tstar_dialogs::layout_for(n).map_or_else(|| crate::mdi::previewable(n), |l| l.preview))
    {
        let from = app.session.log.len();
        let Ok(id) = app.open_tool(name) else { continue };
        let on = matches!(app.state.window(id).map(|w| &w.kind), Some(WindowKind::Tool { preview: true, .. }));
        frames(&mut host, &mut app, 0.5);
        let start = std::time::Instant::now();
        while !app.preview_jobs.is_empty() && start.elapsed().as_secs() < 20 {
            host.frame(&mut app);
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        opened += 1;
        let errors: Vec<_> =
            app.session.log[from.min(app.session.log.len())..].iter().filter(|l| l.level == crate::session::LogLevel::Error).collect();
        if !on || !errors.is_empty() {
            wrong.push(format!("{name}: on {on}, {errors:?}"));
        }
        app.close_window(id);
        app.show_doc(doc);
    }
    assert!(opened > 15, "{opened}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The files picked with Browse are added to the list of the tool, each the way its command reads it.
#[test]
fn browse_adds_the_files_to_a_list() {
    for (command, key, wanted) in [("hdr", "files", "a.fit\nb.fit"), ("supernova_scan", "search", "a.fit,b.fit")] {
        let mut app = app();
        let mut host = Headless::new(1200.0, 800.0, 1.0);
        ramp_doc(&mut app);
        let id = app.open_tool(command).unwrap();
        for path in ["a.fit", "b.fit"] {
            app.pending.push(Pending::ToolFilePicked { browser: 0, window: id, key: format!("list:{key}"), path: path.into() });
        }
        frames(&mut host, &mut app, 0.2);
        let Some(WindowKind::Tool { values, .. }) = app.state.window(id).map(|w| &w.kind) else { panic!("{command}") };
        assert_eq!(values[key].as_str(), Some(wanted), "{command}");
    }
}

/// The box drawn for a crop leaves the image once the crop is done, with Apply and with Batch Crop.
#[test]
fn the_crop_box_goes_once_the_crop_is_done() {
    for (button, others) in [("apply", 1), ("batch_crop", 2)] {
        let mut app = app();
        // the console would lie over the window
        app.settings.console_auto_open = false;
        app.state.left_tab = None;
        let mut host = Headless::new(1200.0, 800.0, 1.0);
        let docs: Vec<u64> =
            (0..2).map(|k| app.session.add_image(format!("n{k}"), astrot_core::Image::filled(400, 300, 1, 0.3).unwrap(), None)).collect();
        for doc in &docs {
            app.show_doc(*doc);
        }
        let tool = app.open_tool("crop_rotate").unwrap();
        for (key, value) in [("cx", 200.0), ("cy", 150.0), ("crop_w", 100.0), ("crop_h", 80.0), ("angle", 5.0)] {
            if let Some(WindowKind::Tool { values, .. }) = app.state.window_mut(tool).map(|w| &mut w.kind) {
                values[key] = serde_json::json!(value);
            }
        }
        frames(&mut host, &mut app, 1.0);
        let r = app.widget_rects[&format!("window.{tool}.{button}")];
        let at = egui::pos2(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [vec![egui::Event::PointerMoved(at)], vec![press(true)], vec![press(false)]] {
            host.queue(events);
            host.frame(&mut app);
        }
        let cropped = |app: &AstroTApp| docs.iter().filter(|d| app.session.doc(**d).is_some_and(|d| d.image.width() < 400)).count();
        let start = std::time::Instant::now();
        while cropped(&app) < others || app.job.is_some() {
            assert!(start.elapsed().as_secs() < 30, "{button}: the crop never came");
            host.frame(&mut app);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        frames(&mut host, &mut app, 0.2);
        assert_eq!(cropped(&app), others, "{button}");
        let Some(WindowKind::Tool { values, .. }) = app.state.window(tool).map(|w| &w.kind) else { panic!("{button}: the tool closed") };
        for key in ["cx", "cy", "crop_w", "crop_h", "angle"] {
            assert_eq!(values[key].as_f64(), Some(0.0), "{button}: {key} is still there");
        }
    }
}

/// A batch crop leaves an image that the rectangle does not reach as it is, and says so.
#[test]
fn a_batch_crop_skips_the_images_it_does_not_reach() {
    let mut app = app();
    let mut add = |w, h| app.session.add_image(format!("{w}"), astrot_core::Image::filled(w, h, 1, 0.3).unwrap(), None);
    let (large, small) = (add(400, 300), add(100, 80));
    let mut values = serde_json::json!({ "cx": 300.0, "cy": 200.0, "crop_w": 100.0, "crop_h": 80.0, "angle": 0.0 });
    assert!(app.batch_crop(&mut values));
    let size = |doc| app.session.doc(doc).map(|d| [d.image.width(), d.image.height()]).unwrap();
    assert_eq!([size(large), size(small)], [[100, 80], [100, 80]]);
    assert!(app.session.doc(small).unwrap().undo.is_empty());
    assert!(app.session.log.iter().any(|l| l.text == "Batch Crop: the rectangle is outside 100, which is left as it is"));
}

/// Every image has a color profile: its own, or the one of the workspace for its channels.
#[test]
fn an_image_without_a_profile_takes_the_one_of_the_workspace() {
    let mut app = app();
    let profile = |app: &AstroTApp, doc: u64| app.session.doc(doc).unwrap().image.meta.icc_profile.clone().unwrap();
    for channels in [1usize, 3] {
        let doc = app.session.add_image("n", astrot_core::Image::filled(8, 6, channels, 0.3).unwrap(), None);
        assert!(astrot_color::icc::describes(&profile(&app, doc), channels));
    }
    let own = astrot_color::icc::default_bytes("AdobeRGB", 3).unwrap();
    let mut image = astrot_core::Image::filled(8, 6, 3, 0.3).unwrap();
    image.meta.icc_profile = Some(own.clone());
    let doc = app.session.add_image("own", image, None);
    assert_eq!(profile(&app, doc), own);
    // A colour image made mono takes a grey profile.
    app.session.apply(doc, "extract_luminance", &serde_json::json!({})).unwrap();
    assert_eq!(app.session.doc(doc).unwrap().image.channels(), 1);
    assert!(astrot_color::icc::describes(&profile(&app, doc), 1));
}

/// A large image keeps a picture on screen while the one of its new size is drawn.
#[test]
fn a_large_view_is_never_empty_when_its_size_changes() {
    let mut app = app();
    let mut host = Headless::new(1200.0, 800.0, 1.0);
    let doc = app.session.add_image("large", astrot_core::Image::filled(3200, 3000, 1, 0.3).unwrap(), None);
    app.show_doc(doc);
    let window = app.state.image_window_of(doc).unwrap();
    let picture = format!("window.{window}.image");
    let start = std::time::Instant::now();
    while !app.widget_rects.contains_key(&picture) {
        assert!(start.elapsed().as_secs() < 60, "the first picture never came");
        host.frame(&mut app);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.session.apply(doc, "crop", &serde_json::json!({ "x": 0, "y": 0, "w": 3100, "h": 2900 })).unwrap();
    let start = std::time::Instant::now();
    loop {
        host.frame(&mut app);
        assert!(app.widget_rects.contains_key(&picture), "the view went empty");
        if app.textures.get(&window).is_some_and(|t| t.image_size == [3100, 2900]) {
            break;
        }
        assert!(start.elapsed().as_secs() < 60, "the new picture never came");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A notch of the wheel over a number moves it by one step, however long the scroll animation is.
#[test]
fn a_notch_of_the_wheel_is_one_step() {
    let mut host = Headless::new(400.0, 200.0, 1.0);
    let mut value = 5.0;
    let mut place = egui::Rect::NOTHING;
    let mut turn = |host: &mut Headless, value: &mut f64, events: Vec<egui::Event>| {
        host.queue(events);
        host.frame_ui(|ui| {
            place = crate::qt::spin(ui, value, 0.0, 100.0, 0, 1.0, 80.0).rect;
        });
        place.center()
    };
    let at = turn(&mut host, &mut value, vec![]);
    turn(&mut host, &mut value, vec![egui::Event::PointerMoved(at)]);
    let wheel = |unit, y: f32| egui::Event::MouseWheel {
        unit,
        delta: egui::vec2(0.0, y),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    };
    use egui::MouseWheelUnit::{Line, Point};
    turn(&mut host, &mut value, vec![wheel(Line, 1.0)]);
    for _ in 0..20 {
        turn(&mut host, &mut value, vec![]);
    }
    assert_eq!(value, 6.0);
    turn(&mut host, &mut value, vec![wheel(Line, -1.0), wheel(Line, -1.0)]);
    assert_eq!(value, 4.0);
    for _ in 0..4 {
        turn(&mut host, &mut value, vec![wheel(Point, 10.0)]);
    }
    assert_eq!(value, 5.0);
}

/// The four buttons of the toolbar that turn the image: Flip Horiz swaps the columns, Flip Vert
/// the rows, and the two quarter turns run without asking for an angle.
#[test]
fn toolbar_flips_and_quarter_turns() {
    let run = |button: &str| {
        let mut app = app();
        let mut img = astrot_core::Image::new(3, 2, 1).unwrap();
        for (i, v) in img.plane_mut(0).unwrap().iter_mut().enumerate() {
            *v = i as f32 / 10.0;
        }
        let doc = app.session.add_image("t.fit", img, None);
        app.show_doc(doc);
        let (_, _, action) = crate::menus::TOOLBAR.iter().find(|(id, _, _)| *id == button).unwrap();
        let crate::menus::Action::Run(cmd) = action else { panic!("{button} is not a command") };
        app.run_on_active(cmd, &serde_json::Value::Object(Default::default())).unwrap_or_else(|e| panic!("{button}: {e}"));
        let out = &app.session.doc(doc).unwrap().image;
        (out.width(), out.height(), out.plane(0).unwrap().to_vec())
    };
    // stored rows: [0.0 0.1 0.2] [0.3 0.4 0.5]
    let (w, h, p) = run("flip_horiz");
    assert_eq!((w, h), (3, 2));
    assert_eq!(p, vec![0.2, 0.1, 0.0, 0.5, 0.4, 0.3], "Flip Horiz swaps the columns");
    let (w, h, p) = run("flip_vert");
    assert_eq!((w, h), (3, 2));
    assert_eq!(p, vec![0.3, 0.4, 0.5, 0.0, 0.1, 0.2], "Flip Vert swaps the rows");
    for b in ["rotate_left", "rotate_right"] {
        let (w, h, _) = run(b);
        assert_eq!((w, h), (2, 3), "{b} turns the frame");
    }
}

/// The Browse button of every folder and executable row of the Settings: the chosen path lands in
/// its row.
#[test]
fn settings_browse_fills_the_row() {
    let mut app = app();
    let mut h = Headless::new(1400.0, 900.0, 1.0);
    let id = app.open_settings_window();
    frames(&mut h, &mut app, 0.2);
    for (key, read) in [
        (
            "settings_project_root_dir",
            (|d: &crate::settings::AppSettings| d.project_root.clone()) as fn(&crate::settings::AppSettings) -> String,
        ),
        ("settings_astap_database_dir", |d| d.astap_database.clone()),
        ("settings_scripts_dir_dir", |d| d.scripts_dir.clone()),
        ("settings_graxpert_path", |d| d.graxpert_path.clone()),
    ] {
        let dir = std::env::temp_dir().display().to_string();
        app.pending.push(crate::app::Pending::PickToolFile { window: id, key: key.into() });
        frames(&mut h, &mut app, 0.1);
        let browser = app.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Browser { .. })).map(|w| w.id).expect("browser");
        let mode = match &app.state.window(browser).unwrap().kind {
            WindowKind::Browser { mode, .. } => *mode,
            _ => unreachable!(),
        };
        app.browse_chosen(mode, dir.clone(), Some(browser));
        frames(&mut h, &mut app, 0.2);
        let Some(WindowKind::Settings { draft }) = app.state.window(id).map(|w| &w.kind) else { panic!("settings closed") };
        assert_eq!(read(draft), dir, "{key}");
    }
}

/// The Settings window edits a copy: what it does not show keeps the value it has when OK is
/// pressed, not the one of when the window was opened.
#[test]
fn the_settings_window_keeps_what_it_does_not_show() {
    let mut app = AstroTApp::new();
    app.settings_persist = false;
    let id = app.open_settings_window();
    let masters = astrot_core::paths::native_text("/masters");
    app.settings.masters_dir = masters.clone();
    app.settings.start_panel = vec!["x".into()];
    app.settings.first_steps_done = true;
    let Some(WindowKind::Settings { draft }) = app.state.window(id).map(|w| w.kind.clone()) else { panic!("no settings") };
    app.apply_settings(id, crate::settings::AppSettings { hide_magnifier: !app.settings.hide_magnifier, ..*draft });
    assert_eq!((app.settings.masters_dir.as_str(), app.settings.start_panel.len()), (masters.as_str(), 1));
    assert!(app.settings.first_steps_done);
}

/// The complete sweep of the interface: every entry of the menus and every button of the toolbar
/// on a fresh session with a star field open, and every tool window it opens applied with its
/// default values. Each entry gets one line: the error, the new views, whether the image changed.
/// Run with `--ignored`; the report goes to `local/ui_sweep.txt` (or the temp folder).
#[test]
#[ignore = "report"]
fn report_full_ui_sweep() {
    use crate::menus::{self, Action, UiAction};
    let mut entries: Vec<(String, menus::MenuItem)> = menus::MENU.iter().map(|m| (m.path.to_string(), *m)).collect();
    for (id, label, action) in menus::TOOLBAR {
        entries.push((format!("Toolbar/{label} ({id})"), menus::MenuItem { path: label, action: *action, separator_before: false }));
    }
    let mut report = Vec::new();
    let scratch = std::env::temp_dir().join(format!("astrot_ui_sweep_{}", std::process::id()));
    for (path, item) in entries {
        let skip = match item.action {
            Action::Tool(c) | Action::Run(c) => c.starts_with("download_"),
            Action::Ui(a) => {
                matches!(a, UiAction::OpenLogFolder | UiAction::CheckForUpdates | UiAction::DownloadAiComponents | UiAction::ProjectDelete)
            }
        };
        if skip {
            report.push(format!("SKIP      {path}"));
            continue;
        }
        let _ = std::fs::remove_dir_all(&scratch);
        std::fs::create_dir_all(&scratch).unwrap();
        let mut app = app();
        app.session.engine.cwd = scratch.clone();
        let mut h = Headless::new(1600.0, 1000.0, 1.0);
        let sky = crate::session::synthetic_sky(256, 192, 3, 7).unwrap();
        let doc = app.session.add_image("sky.fit", sky, None);
        app.show_doc(doc);
        frames(&mut h, &mut app, 0.1);
        let before = app.session.doc(doc).unwrap().image.clone();
        let docs_before = app.session.docs.len();
        let log_before = app.session.log.len();
        let windows_before: Vec<u64> = app.state.windows.iter().map(|w| w.id).collect();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut errors = Vec::new();
            if let Err(e) = app.invoke_menu(&item) {
                errors.push(format!("invoke: {e}"));
            }
            frames(&mut h, &mut app, 0.2);
            let opened: Vec<(u64, String)> = app
                .state
                .windows
                .iter()
                .filter(|w| !windows_before.contains(&w.id))
                .map(|w| (w.id, format!("{:?}", std::mem::discriminant(&w.kind))))
                .collect();
            let tools: Vec<u64> = app
                .state
                .windows
                .iter()
                .filter(|w| !windows_before.contains(&w.id) && matches!(w.kind, WindowKind::Tool { .. }))
                .map(|w| w.id)
                .collect();
            for id in &tools {
                if let Err(e) = app.apply_tool_in(*id, false) {
                    errors.push(format!("apply: {e}"));
                }
                // the tool runs on a worker thread: wait for it in real time
                for _ in 0..3000 {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    h.frame(&mut app);
                    if app.job.is_none() {
                        break;
                    }
                }
                frames(&mut h, &mut app, 0.3);
            }
            (errors, opened.len(), tools.len())
        }));
        let (mut errors, opened, tools) = match outcome {
            Ok(v) => v,
            Err(p) => {
                let msg =
                    p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                report.push(format!("PANIC     {path}: {msg}"));
                continue;
            }
        };
        for l in &app.session.log[log_before.min(app.session.log.len())..] {
            if matches!(l.level, crate::session::LogLevel::Error) {
                errors.push(format!("log: {}", l.text.lines().next().unwrap_or("")));
            }
        }
        errors.dedup();
        let after = app.session.doc(doc).map(|d| d.image.clone());
        let changed = match &after {
            Some(a) => {
                a.width() != before.width()
                    || a.height() != before.height()
                    || a.channels() != before.channels()
                    || a.data() != before.data()
            }
            None => true,
        };
        let new_docs = app.session.docs.len().saturating_sub(docs_before);
        let kind = match item.action {
            Action::Tool(c) => format!("tool {c}"),
            Action::Run(c) => format!("run {c}"),
            Action::Ui(a) => format!("ui {a:?}"),
        };
        let status = if !errors.is_empty() {
            "ERROR"
        } else if changed || new_docs > 0 {
            "OK"
        } else {
            "NOCHANGE"
        };
        report.push(format!(
            "{status:<9} {path} [{kind}] windows={opened} tools={tools} changed={changed} new_views={new_docs}{}",
            if errors.is_empty() { String::new() } else { format!(" :: {}", errors.join(" | ")) }
        ));
    }
    let _ = std::fs::remove_dir_all(&scratch);
    let local = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/ui_sweep.txt");
    let target = if local.parent().is_some_and(|p| p.is_dir()) { local } else { std::env::temp_dir().join("ui_sweep.txt") };
    std::fs::write(&target, report.join("\n")).unwrap();
    eprintln!("{} entries -> {}", report.len(), target.display());
}

#[test]
fn the_history_saved_as_a_script_gives_the_same_image_on_another_one() {
    let mut app = app();
    let mut h = Headless::new(1200.0, 800.0, 1.0);
    let a = ramp_doc(&mut app);
    for line in ["asinh 20", "satu 1.5", "fmedian 3 1"] {
        let words = astrot_engine::words::split(line).unwrap();
        let (cmd, params) = app.session.engine.parse_words(&words[0], &words[1..]).unwrap();
        app.session.apply(a, &cmd, &params).unwrap();
    }
    let script = crate::app::history_script("behaviour.fit", &crate::app::applied_steps(app.session.doc(a).unwrap()));
    assert_eq!(script.matches("Tools.run(").count(), 3, "{script}");
    let b = ramp_doc(&mut app);
    let win = app.state.windows.iter().rev().find(|w| matches!(w.kind, WindowKind::Image { doc, .. } if doc == b)).map(|w| w.id).unwrap();
    app.state.activate(win);
    frames(&mut h, &mut app, 0.2);
    let out = run_js(&mut h, &mut app, &script);
    assert!(!out.iter().any(|l| l.to_ascii_lowercase().contains("error")), "{out:?}");
    assert_eq!(pixels(&app, b).0, pixels(&app, a).0, "the script repeats the history exactly");
    assert_eq!(app.session.doc(b).unwrap().history.len(), 3);
}

/// The values a tool takes from its image follow the image that is selected, the others stay.
#[test]
fn a_tool_takes_the_values_of_the_image_it_turns_to() {
    let mut app = app();
    let mut h = Headless::new(1400.0, 900.0, 1.0);
    let docs = [(83.8, -5.4), (10.7, 41.3)].map(|(ra, dec)| {
        let doc = ramp_doc(&mut app);
        let d = app.session.docs.iter_mut().find(|d| d.id == doc).unwrap();
        d.image.meta.set("RA", astrot_core::CardValue::Real(ra), "");
        d.image.meta.set("DEC", astrot_core::CardValue::Real(dec), "");
        doc
    });
    let view = |app: &AstroTApp, doc: u64| app.state.image_window_of(doc).unwrap();
    let values = |app: &AstroTApp, id: u64| match &app.state.window(id).unwrap().kind {
        WindowKind::Tool { values, .. } => values.clone(),
        _ => unreachable!(),
    };
    app.state.activate(view(&app, docs[0]));
    let id = app.open_tool("platesolve").unwrap();
    frames(&mut h, &mut app, 0.3);
    assert_eq!(values(&app, id)["ra"], 83.8);
    app.state.activate(view(&app, docs[1]));
    frames(&mut h, &mut app, 0.3);
    assert_eq!((values(&app, id)["ra"].as_f64(), values(&app, id)["dec"].as_f64()), (Some(10.7), Some(41.3)));
}

/// The X of a window stops the lines it runs.
#[test]
fn closing_a_window_stops_its_work() {
    let mut app = app();
    let _one = crate::linejobs::one_operation();
    app.background_jobs = true;
    ramp_doc(&mut app);
    let id = app.open_tool("platesolve").unwrap();
    let told = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let heard = told.clone();
    app.run_lines_then(id, vec!["pwd".into(); 50], move |_, out| *heard.borrow_mut() = out);
    assert!(app.runs_for(id));
    app.close_window(id);
    assert!(app.state.window(id).is_none());
    let ctx = egui::Context::default();
    let start = std::time::Instant::now();
    while app.engine_busy() && start.elapsed().as_secs() < 20 {
        app.pump_line_job(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!app.engine_busy(), "the lines left are not run");
    assert!(told.borrow().iter().any(|l| l.starts_with("error: ")), "who waits for them knows it");
}
