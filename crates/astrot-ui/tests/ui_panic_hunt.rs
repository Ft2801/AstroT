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

//! Never-crash hunt for the interface: hostile control requests and random pointer / key
//! input on the real UI (headless). Any panic fails the test.
#![allow(clippy::unwrap_used)]

use astrot_ui::{AstroTApp, Dispatch, Headless, HostRequest};
use serde_json::{Value, json};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[(self.next() as usize) % v.len()]
    }
}

fn synthetic(app: &mut AstroTApp, channels: usize) -> u64 {
    let (w, h) = (64, 48);
    let data: Vec<f32> = (0..w * h * channels).map(|i| ((i * 37) % 101) as f32 / 120.0).collect();
    let img = astrot_core::Image::from_planar(w, h, channels, data).unwrap();
    let doc = app.session.add_image(format!("synthetic{channels}"), img, None);
    app.show_doc(doc);
    doc
}

fn values() -> Vec<Value> {
    vec![
        Value::Null,
        json!({}),
        json!([]),
        json!(-1),
        json!(1e308),
        json!("\u{0}"),
        json!({"path": ""}),
        json!({"path": "/nonexistent/x.fit"}),
        json!({"path": "display.mode", "value": "AutoStretch"}),
        json!({"path": "display.target_median", "value": -5.0}),
        json!({"path": "windows.0.rect", "value": [1e9, -1e9, 0.0, -3.0]}),
        json!({"path": "windows.0.zoom", "value": 0.0}),
        json!({"path": "Process/Stretch Tools/ArcSinh Stretch"}),
        json!({"path": "Process/Utilities/Binning"}),
        json!({"path": "Process/Channel Operations/Extract Channels"}),
        json!({"path": "View/Tile Images (Smart Grid)"}),
        json!({"window": 1}),
        json!({"window": 2, "key": "beta", "value": "NaN"}),
        json!({"window": 2, "key": "beta", "value": 1e30}),
        json!({"window": 2, "key": "preview", "value": true}),
        json!({"window": 99999}),
        json!({"line": "asinh -human 20"}),
        json!({"line": "rotate 90 -nocrop"}),
        json!({"line": "resample 0.0001 -interp=cubic"}),
        json!({"line": "crop 1 1 100000 100000"}),
        json!({"line": "\"unterminated"}),
        json!({"command": "neg"}),
        json!({"command": "fmul", "params": {"factor": -1}}),
        json!({"name": "ZoomIn"}),
        json!({"name": "Undo"}),
        json!({"name": "Redo"}),
        json!({"name": "CombineChannels"}),
        json!({"x": 600, "y": 18, "action": "click"}),
        json!({"x": -5, "y": 1e9, "action": "scroll", "dy": 50}),
        json!({"key": "Z", "modifiers": ["ctrl"]}),
        json!({"key": "Z", "modifiers": ["ctrl", "shift"]}),
        json!({"text": "abc"}),
        json!({"n": 3}),
    ]
}

const METHODS: &[&str] = &[
    "engine.commands",
    "engine.execute",
    "doc.open",
    "doc.save",
    "doc.list",
    "ui.inspect",
    "ui.set",
    "ui.menus",
    "ui.menu.invoke",
    "ui.action",
    "ui.tool.set",
    "ui.tool.apply",
    "ui.window.activate",
    "ui.window.close",
    "ui.pointer",
    "ui.key",
    "ui.text",
    "ui.screenshot",
    "ui.frames",
    "no.such.method",
];

#[test]
fn hostile_control_requests_and_input_never_panic() {
    let mut app = AstroTApp::new();
    // Nothing may open on the desktop of the machine running the tests (log folder, browser).
    app.system_open_enabled = false;
    // The hunt never reaches the network: a random click on a download entry would fetch and
    // launch an installer on the machine running the tests.
    app.session.engine.online = false;
    // The menus and the control channel write files (logs, display snapshots, exports) into the
    // working directory of the session: a scratch folder, so no run leaves files in the sources.
    let scratch = std::env::temp_dir().join(format!("astrot_panic_hunt_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    app.session.engine.cwd = scratch.clone();
    // the projects the commands write go to the scratch folder, not to the user's project root
    app.session.engine.prefs.insert("paths/project_root".into(), scratch.join("projects").display().to_string());
    let mut host = Headless::new(900.0, 640.0, 1.0);
    synthetic(&mut app, 3);
    synthetic(&mut app, 1);
    host.frame(&mut app);
    let vals = values();
    let mut rng = Lcg(20261015);
    for i in 0..1500 {
        let m = *rng.pick(METHODS);
        let p = rng.pick(&vals).clone();
        if let Ok(Dispatch::Host(HostRequest::Events(ev))) = app.control(m, &p) {
            host.queue(ev);
        }
        // random raw pointer input as well
        let x = (rng.next() % 900) as f32;
        let y = (rng.next() % 640) as f32;
        let ev =
            astrot_ui::control::pointer_events(&json!({"x": x, "y": y, "action": *rng.pick(&["click", "move", "down", "up", "scroll"])}));
        if let Ok(ev) = ev {
            host.queue(ev);
        }
        if i % 3 == 0 {
            host.frame(&mut app);
        }
        if app.session.docs.is_empty() {
            synthetic(&mut app, 3);
        }
    }
    host.frame(&mut app);
    let img = host.render();
    assert_eq!((img.width, img.height), (900, 640));
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn tour_applies_tstar_tools_through_menus() {
    let mut app = AstroTApp::new();
    // Nothing may open on the desktop of the machine running the tests (log folder, browser).
    app.system_open_enabled = false;
    // The hunt never reaches the network: a random click on a download entry would fetch and
    // launch an installer on the machine running the tests.
    app.session.engine.online = false;
    // The menus and the control channel write files (logs, display snapshots, exports) into the
    // working directory of the session: a scratch folder, so no run leaves files in the sources.
    let scratch = std::env::temp_dir().join(format!("astrot_tour_menus_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    app.session.engine.cwd = scratch.clone();
    // the projects the commands write go to the scratch folder, not to the user's project root
    app.session.engine.prefs.insert("paths/project_root".into(), scratch.join("projects").display().to_string());
    let mut host = Headless::new(1100.0, 720.0, 1.0);
    let doc = synthetic(&mut app, 3);
    host.frame(&mut app);
    for (menu, key, value) in [
        ("Process/Stretch Tools/ArcSinh Stretch", "beta", json!(15.0)),
        ("Process/Stretch Tools/Histogram Transformation", "midtones", json!(0.3)),
        ("Process/Color Management/SCNR (Remove Green)", "amount", json!(0.8)),
        ("Process/Stretch Tools/GHS (Generalized Hyperbolic)", "d", json!(2.0)),
        ("Process/Stretch Tools/Auto Stretch", "target_median", json!(0.2)),
    ] {
        app.control("ui.menu.invoke", &json!({ "path": menu })).unwrap();
        let win = app.state.active.unwrap();
        app.control("ui.tool.set", &json!({"window": win, "key": key, "value": value})).unwrap();
        app.control("ui.tool.set", &json!({"window": win, "key": "preview", "value": true})).unwrap();
        host.frame(&mut app);
        app.control("ui.tool.apply", &json!({ "window": win })).unwrap();
        host.frame(&mut app);
    }
    let d = app.session.doc(doc).unwrap();
    assert_eq!(d.history.len(), 5, "{:?}", d.history);
    assert!(d.history[0].starts_with("asinh") && d.history[2].starts_with("scnr") && d.history[4].starts_with("stat_stretch"));
    // undo everything back to the original through the toolbar action
    for _ in 0..5 {
        app.control("ui.action", &json!({"name": "Undo"})).unwrap();
    }
    assert_eq!(app.session.doc(doc).unwrap().undo.len(), 0);
    let img = host.snapshot(&mut app, 2);
    assert!(img.data.len() == 1100 * 720 * 4);
}
