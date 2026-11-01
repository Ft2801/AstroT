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
// -----------------------------------------------------------------------------

//! Interaction behaviour shared with TStar, driven through real pointer events on the headless
//! host: window resize from every edge and corner, title drags, sidebars and the console.

#![allow(clippy::unwrap_used, clippy::panic, clippy::type_complexity)]

use astrot_ui::{AstroTApp, Headless};
use egui::{Event, PointerButton, Pos2};

fn image_window(app: &mut AstroTApp) -> u64 {
    let (w, h) = (640, 480);
    let data: Vec<f32> = (0..w * h).map(|i| (i % 97) as f32 / 96.0).collect();
    let img = astrot_core::Image::from_planar(w, h, 1, data).unwrap();
    let doc = app.session.add_image("drag.fit", img, None);
    app.show_doc(doc)
}

fn press(host: &mut Headless, app: &mut AstroTApp, at: Pos2) {
    host.queue([Event::PointerMoved(at)]);
    host.frame(app);
    host.queue([Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
    host.frame(app);
}

/// Drags in several steps, the way a real mouse reports the movement.
fn drag(host: &mut Headless, app: &mut AstroTApp, from: Pos2, to: Pos2) {
    press(host, app, from);
    for k in 1..=6 {
        let p = from + (to - from) * (k as f32 / 6.0);
        host.queue([Event::PointerMoved(p)]);
        host.frame(app);
    }
    host.queue([Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
    host.frame(app);
    host.frame(app);
}

fn rect_of(app: &AstroTApp, name: &str) -> [f32; 4] {
    *app.widget_rects.get(name).unwrap_or_else(|| panic!("{name} not drawn"))
}

fn setup() -> (AstroTApp, Headless, u64) {
    let mut app = AstroTApp::new();
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    let id = image_window(&mut app);
    for _ in 0..3 {
        host.frame(&mut app);
    }
    if let Some(w) = app.state.window_mut(id) {
        w.rect = [200.0, 150.0, 500.0, 420.0];
        w.fit = false;
    }
    host.frame(&mut app);
    (app, host, id)
}

#[test]
fn a_window_resizes_from_every_edge_and_corner_by_the_whole_drag() {
    // (grab point inside the 8 px band relative to the outer rect, movement, expected change of x, y, w, h)
    let cases: [(&str, fn([f32; 4]) -> Pos2, egui::Vec2, [f32; 4]); 8] = [
        ("right", |r| Pos2::new(r[0] + r[2] - 3.0, r[1] + r[3] / 2.0), egui::vec2(120.0, 0.0), [0.0, 0.0, 120.0, 0.0]),
        ("left", |r| Pos2::new(r[0] + 3.0, r[1] + r[3] / 2.0), egui::vec2(-90.0, 0.0), [-90.0, 0.0, 90.0, 0.0]),
        ("bottom", |r| Pos2::new(r[0] + r[2] / 2.0, r[1] + r[3] - 3.0), egui::vec2(0.0, 80.0), [0.0, 0.0, 0.0, 80.0]),
        ("top", |r| Pos2::new(r[0] + r[2] / 2.0, r[1] + 3.0), egui::vec2(0.0, -70.0), [0.0, -70.0, 0.0, 70.0]),
        ("bottom-right", |r| Pos2::new(r[0] + r[2] - 3.0, r[1] + r[3] - 3.0), egui::vec2(60.0, 50.0), [0.0, 0.0, 60.0, 50.0]),
        ("top-left", |r| Pos2::new(r[0] + 3.0, r[1] + 3.0), egui::vec2(-40.0, -30.0), [-40.0, -30.0, 40.0, 30.0]),
        ("top-right", |r| Pos2::new(r[0] + r[2] - 3.0, r[1] + 3.0), egui::vec2(50.0, -20.0), [0.0, -20.0, 50.0, 20.0]),
        ("bottom-left", |r| Pos2::new(r[0] + 3.0, r[1] + r[3] - 3.0), egui::vec2(-30.0, 40.0), [-30.0, 0.0, 30.0, 40.0]),
    ];
    for (name, grab, delta, expect) in cases {
        let (mut app, mut host, id) = setup();
        let outer = rect_of(&app, &format!("window.{id}"));
        let before = app.state.window(id).unwrap().rect;
        let from = grab(outer);
        drag(&mut host, &mut app, from, from + delta);
        let after = app.state.window(id).unwrap().rect;
        for k in 0..4 {
            assert!(
                (after[k] - before[k] - expect[k]).abs() < 0.5,
                "{name}: component {k} moved by {} instead of {} (before {before:?}, after {after:?})",
                after[k] - before[k],
                expect[k]
            );
        }
    }
}

#[test]
fn a_window_never_shrinks_under_the_tstar_minimum() {
    let (mut app, mut host, id) = setup();
    let outer = rect_of(&app, &format!("window.{id}"));
    let from = Pos2::new(outer[0] + outer[2] - 3.0, outer[1] + outer[3] - 3.0);
    drag(&mut host, &mut app, from, from - egui::vec2(800.0, 800.0));
    let r = app.state.window(id).unwrap().rect;
    assert_eq!((r[2], r[3]), (astrot_ui::mdi::MIN_WINDOW_WIDTH, astrot_ui::mdi::MIN_WINDOW_HEIGHT));
    assert_eq!((r[0], r[1]), (200.0, 150.0), "the anchored corner stays put");
}

#[test]
fn the_title_bar_moves_the_window() {
    let (mut app, mut host, id) = setup();
    let title = rect_of(&app, &format!("window.{id}.title"));
    let from = Pos2::new(title[0] + 60.0, title[1] + title[3] / 2.0);
    drag(&mut host, &mut app, from, from + egui::vec2(110.0, 70.0));
    let r = app.state.window(id).unwrap().rect;
    assert_eq!(r, [310.0, 220.0, 500.0, 420.0]);
}

fn click(host: &mut Headless, app: &mut AstroTApp, at: Pos2) {
    press(host, app, at);
    host.queue([Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
    host.frame(app);
}

fn center(r: [f32; 4]) -> Pos2 {
    Pos2::new(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

fn panel_width(app: &AstroTApp, name: &str) -> f32 {
    app.widget_rects.get(name).map(|r| r[2]).unwrap_or(0.0)
}

#[test]
fn the_left_sidebar_slides_open_and_closed_in_250_ms() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    host.frame(&mut app);
    let tab = rect_of(&app, "tab.Console");
    click(&mut host, &mut app, center(tab));
    host.frame(&mut app);
    // Part way through the animation the panel is narrower than its 350 px.
    let mid = panel_width(&app, "panel.left");
    assert!(mid > 0.0 && mid < 350.0, "mid-animation width {mid}");
    for _ in 0..10 {
        host.frame(&mut app);
    }
    assert_eq!(panel_width(&app, "panel.left"), 350.0);
    // The same tab collapses it again, with the same animation.
    let at = center(rect_of(&app, "tab.Console"));
    click(&mut host, &mut app, at);
    host.frame(&mut app);
    let closing = panel_width(&app, "panel.left");
    assert!(closing > 0.0 && closing < 350.0, "the collapse is animated ({closing})");
    for _ in 0..10 {
        host.frame(&mut app);
    }
    assert!(!app.widget_rects.contains_key("panel.left"));
}

#[test]
fn the_left_sidebar_handle_resizes_the_panel_within_100_and_800() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    app.state.left_tab = Some(astrot_ui::state::LeftTab::History);
    for _ in 0..12 {
        host.frame(&mut app);
    }
    let handle = rect_of(&app, "panel.left.handle");
    let from = center(handle);
    drag(&mut host, &mut app, from, from + egui::vec2(150.0, 0.0));
    assert_eq!(app.state.left_width, 500.0);
    assert_eq!(panel_width(&app, "panel.left"), 500.0, "the drag applies at once, without animation");
    let from = center(rect_of(&app, "panel.left.handle"));
    drag(&mut host, &mut app, from, from - egui::vec2(900.0, 0.0));
    assert_eq!(app.state.left_width, 100.0);
}

#[test]
fn the_right_sidebar_opens_each_page_at_its_tstar_width_and_resizes() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    host.frame(&mut app);
    for (tab, width) in [("tab.Previews", 175.0), ("tab.Search", 262.5), ("tab.Stats", 262.5), ("tab.Script", 525.0)] {
        let at = center(rect_of(&app, tab));
        click(&mut host, &mut app, at);
        for _ in 0..10 {
            host.frame(&mut app);
        }
        assert_eq!(panel_width(&app, "panel.right"), width, "{tab}");
    }
    let at = center(rect_of(&app, "tab.Stats"));
    click(&mut host, &mut app, at);
    for _ in 0..10 {
        host.frame(&mut app);
    }
    let from = center(rect_of(&app, "panel.right.handle"));
    drag(&mut host, &mut app, from, from - egui::vec2(60.0, 0.0));
    assert_eq!(panel_width(&app, "panel.right"), 322.5);
    assert_eq!(app.state.right_width, 215.0);
}

#[test]
fn a_log_line_opens_the_console_for_two_seconds() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = true;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    // The startup messages (the update check) settle first.
    for _ in 0..90 {
        host.frame(&mut app);
    }
    app.state.left_tab = None;
    app.state.console_temp = false;
    host.frame(&mut app);
    app.session.log(astrot_ui::session::LogLevel::Success, "done");
    host.frame(&mut app);
    assert_eq!(app.state.left_tab, Some(astrot_ui::state::LeftTab::Console));
    for _ in 0..30 {
        host.frame(&mut app);
    }
    assert_eq!(app.state.left_tab, Some(astrot_ui::state::LeftTab::Console), "still open after one second");
    for _ in 0..45 {
        host.frame(&mut app);
    }
    assert_eq!(app.state.left_tab, None, "collapsed after two seconds");
    // A panel the user opened is not replaced by the console.
    app.state.left_tab = Some(astrot_ui::state::LeftTab::History);
    app.session.log(astrot_ui::session::LogLevel::Info, "more");
    host.frame(&mut app);
    assert_eq!(app.state.left_tab, Some(astrot_ui::state::LeftTab::History));
}

#[test]
fn collapsing_a_view_lists_it_in_previews_and_a_click_restores_it() {
    let (mut app, mut host, id) = setup();
    app.settings.console_auto_open = false;
    let at = center(rect_of(&app, &format!("window.{id}.shade")));
    click(&mut host, &mut app, at);
    host.frame(&mut app);
    assert!(app.state.window(id).unwrap().shaded);
    assert_eq!(app.state.right_tab, Some(astrot_ui::state::RightTab::Previews), "the first collapsed view opens Previews");
    for _ in 0..10 {
        host.frame(&mut app);
    }
    let at = center(rect_of(&app, &format!("previews.{id}")));
    click(&mut host, &mut app, at);
    host.frame(&mut app);
    assert!(!app.state.window(id).unwrap().shaded);
    assert_eq!(app.state.right_tab, None, "the empty list closes the sidebar");
}

#[test]
fn progress_lines_replace_each_other_in_the_console() {
    let mut s = astrot_ui::session::Session::new();
    s.log(astrot_ui::session::LogLevel::Info, "Starting");
    s.log(astrot_ui::session::LogLevel::Info, "Progress: 10%");
    s.log(astrot_ui::session::LogLevel::Info, "Progress: 50%");
    s.log(astrot_ui::session::LogLevel::Info, "tile 3/12");
    s.log(astrot_ui::session::LogLevel::Success, "Process Complete");
    let texts: Vec<&str> = s.log.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(texts, ["Starting", "tile 3/12", "Process Complete"]);
    assert!(s.log.iter().all(|l| l.stamp.len() == 8 && l.stamp.as_bytes()[2] == b':'));
}

fn two_views() -> (AstroTApp, Headless, u64, u64) {
    let (mut app, mut host, a) = setup();
    app.settings.console_auto_open = false;
    let b = image_window(&mut app);
    if let Some(w) = app.state.window_mut(b) {
        w.rect = [800.0, 150.0, 420.0, 380.0];
    }
    for _ in 0..3 {
        host.frame(&mut app);
    }
    (app, host, a, b)
}

#[test]
fn dragging_name_onto_the_workspace_duplicates_the_view() {
    let (mut app, mut host, a, _) = two_views();
    let views = app.state.windows.len();
    let from = center(rect_of(&app, &format!("window.{a}.name")));
    drag(&mut host, &mut app, from, Pos2::new(1300.0, 850.0));
    assert_eq!(app.state.windows.len(), views + 1);
    let new = app.state.windows.last().unwrap();
    assert_eq!(new.title, "drag.fit (2)");
    assert!(app.session.log.iter().any(|l| l.text == "View Duplicated: drag.fit (2)"));
    // A drop on another window is no duplicate (only the workspace accepts it).
    let from = center(rect_of(&app, &format!("window.{a}.name")));
    let other = rect_of(&app, &format!("window.{}", app.state.windows[1].id));
    drag(&mut host, &mut app, from, center(other));
    assert_eq!(app.state.windows.len(), views + 1);
}

#[test]
fn dragging_link_onto_a_view_links_pan_and_zoom_and_a_click_unlinks() {
    let (mut app, mut host, a, b) = two_views();
    if let Some(w) = app.state.window_mut(a) {
        w.fit = false;
        w.zoom = 2.0;
        w.pan = [30.0, -12.0];
    }
    host.frame(&mut app);
    let from = center(rect_of(&app, &format!("window.{a}.link")));
    let to = center(rect_of(&app, &format!("window.{b}.image")));
    drag(&mut host, &mut app, from, to);
    let (wa, wb) = (app.state.window(a).unwrap().clone(), app.state.window(b).unwrap().clone());
    assert!(wa.linked && wb.linked);
    assert_eq!((wb.zoom, wb.pan, wb.fit), (2.0, [30.0, -12.0], false));
    // Panning the active view moves the linked one.
    app.state.activate(b);
    if let Some(w) = app.state.window_mut(b) {
        w.pan = [5.0, 5.0];
    }
    host.frame(&mut app);
    assert_eq!(app.state.window(a).unwrap().pan, [5.0, 5.0]);
    // A click on LINKED unlinks; the group of one left is no group.
    let at = center(rect_of(&app, &format!("window.{b}.link")));
    click(&mut host, &mut app, at);
    assert!(!app.state.window(a).unwrap().linked && !app.state.window(b).unwrap().linked);
}

#[test]
fn dragging_adapt_onto_a_window_gives_it_the_same_size() {
    let (mut app, mut host, a, b) = two_views();
    let from = center(rect_of(&app, &format!("window.{a}.adapt")));
    let to = center(rect_of(&app, &format!("window.{b}")));
    drag(&mut host, &mut app, from, to);
    let (ra, rb) = (app.state.window(a).unwrap().rect, app.state.window(b).unwrap().rect);
    assert_eq!((rb[2], rb[3]), (ra[2], ra[3]));
    assert_eq!((rb[0], rb[1]), (800.0, 150.0), "the target keeps its place");
}

#[test]
fn double_clicking_name_renames_the_view() {
    let (mut app, mut host, a, _) = two_views();
    let at = center(rect_of(&app, &format!("window.{a}.name")));
    for _ in 0..2 {
        click(&mut host, &mut app, at);
    }
    host.frame(&mut app);
    assert!(app.rename_pending(), "the Rename View dialog is open");
    host.queue([Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
    host.queue([Event::Text("Orion".into())]);
    host.frame(&mut app);
    host.queue([Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    host.frame(&mut app);
    host.frame(&mut app);
    assert!(!app.rename_pending());
    assert_eq!(app.state.window(a).unwrap().title, "Orion");
}

#[test]
fn shift_drag_on_an_image_opens_the_selection_as_a_new_view() {
    let (mut app, mut host, a) = setup();
    app.settings.console_auto_open = false;
    if let Some(w) = app.state.window_mut(a) {
        w.fit = false;
        w.zoom = 1.0;
        w.pan = [0.0, 0.0];
    }
    host.frame(&mut app);
    let img = rect_of(&app, &format!("window.{a}.image"));
    let from = Pos2::new(img[0] + 100.0, img[1] + 80.0);
    let to = from + egui::vec2(60.0, 40.0);
    let shift = egui::Modifiers::SHIFT;
    host.queue([Event::PointerMoved(from)]);
    host.frame(&mut app);
    host.queue([Event::ModifiersChanged(shift)]);
    host.queue([Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: shift }]);
    host.frame(&mut app);
    for k in 1..=4 {
        host.queue([Event::PointerMoved(from + (to - from) * (k as f32 / 4.0))]);
        host.frame(&mut app);
    }
    host.queue([Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: shift }]);
    host.frame(&mut app);
    host.frame(&mut app);
    let new = app.state.windows.last().unwrap();
    assert_eq!(new.title, "drag_selection");
    let astrot_ui::state::WindowKind::Image { doc } = new.kind else { panic!("not an image") };
    let d = app.session.doc(doc).unwrap();
    assert_eq!((d.image.width(), d.image.height()), (60, 40));
    assert_eq!(d.history, ["Crop from Selection (ROI)"]);
    assert_eq!(app.state.window(a).unwrap().pan, [0.0, 0.0], "the selection does not pan the view");
}

#[test]
fn titles_follow_the_tstar_rules() {
    assert_eq!(astrot_ui::mdi::unique_title("M42.fit"), "M42.fit (2)");
    assert_eq!(astrot_ui::mdi::unique_title("M42.fit (2)"), "M42.fit (3)");
    assert_eq!(astrot_ui::mdi::child_title("M42.fits*", "_selection"), "M42_selection");
    assert_eq!(astrot_ui::mdi::child_title("stack.result", "_rar"), "stack.result_rar");
}

#[test]
fn every_menu_opens_with_the_tstar_entries_in_the_tstar_order() {
    let leaves = |prefix: &str| -> Vec<&'static str> {
        astrot_ui::menus::children(prefix).into_iter().filter(|(_, sub, _)| !sub).map(|(l, _, _)| l).collect()
    };
    let starts = |prefix: &str, want: &[&str]| {
        let got = leaves(prefix);
        assert_eq!(&got[..want.len().min(got.len())], want, "{prefix}");
    };
    let subs: Vec<&str> = astrot_ui::menus::children("Process").into_iter().filter(|(_, sub, _)| *sub).map(|(l, _, _)| l).collect();
    assert_eq!(subs, ["Stretch Tools", "Color Management", "AI Processing", "Channel Operations", "Utilities", "Effects"]);
    starts(
        "Project",
        &[
            "New Workspace Project...",
            "Open Workspace Project...",
            "Save Workspace Project",
            "Save Workspace Project As...",
            "Close Workspace Project",
            "Delete Workspace Project...",
        ],
    );
    starts(
        "Process/Stretch Tools",
        &[
            "Auto Stretch",
            "ArcSinh Stretch",
            "Curves Transformation",
            "Histogram Transformation",
            "GHS (Generalized Hyperbolic)",
            "Star Stretch",
        ],
    );
    starts(
        "Process/Color Management",
        &[
            "Auto Background Extraction (ABE)",
            "Catalog Background Extraction (CBE)",
            "Photometric Color Calibration",
            "Spectrophotometric Color Calibration (SPCC)",
            "Background Neutralization",
            "SCNR (Remove Green)",
            "Magenta Correction",
            "PCC Distribution",
            "Saturation",
            "Selective Color Correction",
            "Temperature / Tint",
        ],
    );
    starts("Process/AI Processing", &["Cosmic Clarity", "GraXpert", "StarNet++", "Aberration Remover"]);
    starts(
        "Process/Channel Operations",
        &[
            "Extract Channels",
            "Combine Channels",
            "Align Channels",
            "Extract Luminance",
            "Recombine Luminance",
            "Remove Pedestal (Auto)",
            "Star Recomposition",
            "Image Blending",
            "Perfect Palette Picker",
            "Debayer",
            "Continuum Subtraction",
            "Narrowband Normalization",
            "NB -> RGB Stars",
        ],
    );
    starts(
        "Process/Utilities",
        &[
            "Plate Solving",
            "Pixel Math",
            "Binning",
            "Upscale",
            "Star Analysis",
            "Wavescale HDR",
            "FITS Header Editor",
            "Image Annotator",
            "Correction Brush",
            "CLAHE",
            "Star Halo Removal",
            "Morphology",
            "Aberration Inspector (9-Points)",
            "Multiscale Decomposition",
            "Blink Comparator",
            "WCS Mosaic Builder",
        ],
    );
    starts("Process/Effects", &["RawEditor (Light and Color)", "AstroSpike (Diffraction Spikes)"]);
    starts(
        "Stacking",
        &[
            "New Project...",
            "Open Project...",
            "Convert RAW to FITS...",
            "Preprocessing (Calibration)...",
            "Registration (Star Alignment)...",
            "Stacking...",
            "Run Script...",
        ],
    );
    starts("Mask", &["Create Mask...", "Apply Mask...", "Remove Mask", "Invert Mask", "Show Overlay"]);
    starts("View", &["Tile Images (Smart Grid)", "Tile Images Vertical", "Tile Images Horizontal"]);
    assert!(!astrot_ui::menus::MENU_BUTTONS.contains(&"Help"), "TStar has no Help menu: Help and About sit in the left sidebar");
}

#[test]
fn the_close_button_fades_the_window_out_before_it_closes() {
    let (mut app, mut host, id) = setup();
    let at = center(rect_of(&app, &format!("window.{id}.close")));
    click(&mut host, &mut app, at);
    assert!(app.state.window(id).is_some(), "the window fades out first (150 ms)");
    for _ in 0..8 {
        host.frame(&mut app);
    }
    assert!(app.state.window(id).is_none(), "then it is closed");
}

#[test]
fn the_view_menu_tiles_like_tstar() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    let ids: Vec<u64> = (0..3).map(|_| image_window(&mut app)).collect();
    host.frame(&mut app);
    let [aw, ah] = app.state.mdi_size;
    let tile = |app: &mut AstroTApp, path: &str| {
        let item = astrot_ui::menus::find(path).unwrap();
        app.invoke_menu(item).unwrap();
    };
    tile(&mut app, "View/Tile Images Vertical");
    let h = (ah / 3.0).floor();
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(app.state.window(*id).unwrap().rect, [0.0, i as f32 * h, aw.floor(), h], "vertical stacks the views");
    }
    tile(&mut app, "View/Tile Images Horizontal");
    let w = (aw / 3.0).floor();
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(app.state.window(*id).unwrap().rect, [i as f32 * w, 0.0, w, ah.floor()], "horizontal puts them side by side");
    }
    tile(&mut app, "View/Tile Images (Smart Grid)");
    let (w, h) = ((aw / 2.0).floor(), (ah / 2.0).floor());
    assert_eq!(app.state.window(ids[2]).unwrap().rect, [0.0, h, w, h], "three views make a 2x2 grid");
    assert!(app.session.log.iter().any(|l| l.text == "Tiled 3 images in 2x2 layout."));
}

#[test]
fn background_neutralization_takes_the_rectangle_drawn_on_the_image() {
    let (mut app, mut host, id) = setup();
    app.settings.console_auto_open = false;
    if let Some(w) = app.state.window_mut(id) {
        w.fit = false;
        w.zoom = 1.0;
        w.pan = [0.0, 0.0];
    }
    app.invoke_menu(astrot_ui::menus::find("Process/Color Management/Background Neutralization").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    // The image window stays on top of the place where the drag happens.
    app.state.activate(id);
    if let Some(w) = app.state.window_mut(tool) {
        w.rect[0] = 900.0;
    }
    host.frame(&mut app);
    let img = rect_of(&app, &format!("window.{id}.image"));
    let from = center(rect_of(&app, &format!("window.{id}"))) - egui::vec2(20.0, 20.0);
    drag(&mut host, &mut app, from, from + egui::vec2(50.0, 20.0));
    let astrot_ui::state::WindowKind::Tool { values, .. } = &app.state.window(tool).unwrap().kind else { panic!("tool") };
    let (x0, y0) = ((from.x - img[0]).round() as i64, (from.y - img[1]).round() as i64);
    assert_eq!((values["left"].as_i64(), values["top"].as_i64()), (Some(x0), Some(y0)));
    assert_eq!((values["width"].as_i64(), values["height"].as_i64()), (Some(50), Some(20)));
    assert_eq!(app.state.window(id).unwrap().pan, [0.0, 0.0], "the drag selects instead of panning");
}

#[test]
fn every_ported_tstar_dialog_opens_with_its_title_and_buttons() {
    for (path, title) in [
        ("Process/Stretch Tools/ArcSinh Stretch", "Arcsinh Stretch"),
        ("Process/Stretch Tools/Auto Stretch", "Statistical Stretch"),
        ("Process/Stretch Tools/Star Stretch", "Star Stretch"),
        ("Process/Color Management/SCNR (Remove Green)", "SCNR"),
        ("Process/Color Management/Magenta Correction", "Magenta Correction"),
        ("Process/Color Management/Saturation", "Color Saturation"),
        ("Process/Color Management/Temperature / Tint", "Temperature / Tint"),
        ("Process/Color Management/Background Neutralization", "Background Neutralization"),
        ("Process/Utilities/Binning", "Image Binning"),
        ("Process/Utilities/Upscale", "Image Upscale"),
        ("Process/Channel Operations/Extract Luminance", "Extract Luminance"),
        ("Process/Channel Operations/Recombine Luminance", "Recombine Luminance"),
        ("Process/Channel Operations/Debayer", "Debayer"),
        ("Process/Color Management/Catalog Background Extraction (CBE)", "Catalog Background Extraction"),
        ("Process/AI Processing/GraXpert", "GraXpert"),
        ("Process/AI Processing/Cosmic Clarity", "Cosmic Clarity"),
        ("Process/AI Processing/StarNet++", "Remove Stars (StarNet)"),
        ("Process/AI Processing/Aberration Remover", "Aberration Remover"),
        ("Process/Stretch Tools/Histogram Transformation", "Histogram Stretch"),
        ("Process/Stretch Tools/Curves Transformation", "Curves Transformation"),
        ("Process/Stretch Tools/GHS (Generalized Hyperbolic)", "Generalized Hyperbolic Stretch"),
        ("Process/Color Management/Photometric Color Calibration", "Photometric Color Calibration"),
        ("Process/Color Management/Spectrophotometric Color Calibration (SPCC)", "Spectrophotometric Color Calibration"),
        ("Process/Utilities/Plate Solving", "Plate Solving"),
        ("Process/Color Management/Auto Background Extraction (ABE)", "Auto Background Extraction"),
        ("Process/Utilities/Wavescale HDR", "Wavescale HDR"),
        ("Process/Utilities/Star Halo Removal", "Star Halo Removal"),
        ("Process/Utilities/Morphology", "Morphological Operations"),
        ("Process/Utilities/CLAHE", "CLAHE (Contrast Limited Adaptive Histogram Equalization)"),
        ("Process/Color Management/Selective Color Correction", "Selective Color Correction"),
        ("Process/Utilities/Pixel Math", "Pixel Math (Pro)"),
        ("Process/Utilities/WCS Mosaic Builder", "WCS Mosaic Builder"),
        ("Process/Effects/RawEditor (Light and Color)", "RawEditor (Light and Color)"),
        ("Process/Effects/AstroSpike (Diffraction Spikes)", "AstroSpike"),
        ("Process/Channel Operations/Perfect Palette Picker", "Perfect Palette Picker"),
        ("Process/Channel Operations/Narrowband Normalization", "Narrowband Normalization"),
        ("Process/Channel Operations/Star Recomposition", "Star Recomposition"),
        ("Process/Channel Operations/Image Blending", "Image Blending"),
        ("Process/Utilities/Aberration Inspector (9-Points)", "Aberration Inspector"),
    ] {
        let mut app = AstroTApp::new();
        app.settings.console_auto_open = false;
        let mut host = Headless::new(1600.0, 1000.0, 1.0);
        image_window(&mut app);
        host.frame(&mut app);
        app.invoke_menu(astrot_ui::menus::find(path).unwrap()).unwrap();
        for _ in 0..3 {
            host.frame(&mut app);
        }
        let w = app.state.windows.last().unwrap();
        assert_eq!(w.title, title, "{path}");
        assert!(app.widget_rects.contains_key(&format!("window.{}.apply", w.id)), "{path}: Apply is drawn");
        // Centred in the workspace (`centerToolWindow`).
        let [aw, _] = app.state.mdi_size;
        assert!((w.rect[0] + w.rect[2] / 2.0 - aw / 2.0).abs() <= 1.0, "{path}: centred");
    }
}

#[test]
fn the_curves_graph_adds_drags_and_removes_points() {
    let (mut app, mut host, _) = setup();
    app.settings.console_auto_open = false;
    app.invoke_menu(astrot_ui::menus::find("Process/Stretch Tools/Curves Transformation").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let points = |app: &AstroTApp| -> Vec<f64> {
        let astrot_ui::state::WindowKind::Tool { values, .. } = &app.state.window(tool).unwrap().kind else { panic!("tool") };
        values["points"].as_str().unwrap().split(',').map(|t| t.parse().unwrap()).collect()
    };
    assert_eq!(points(&app), [0.0, 0.0, 1.0, 1.0], "the identity of CurvesGraph::reset");
    let g = rect_of(&app, &format!("window.{tool}.graph"));
    // A click at a quarter of the width and three quarters of the height adds (0.25, 0.75).
    let at = Pos2::new(g[0] + g[2] * 0.25, g[1] + g[3] * 0.25);
    click(&mut host, &mut app, at);
    let p = points(&app);
    assert_eq!(p.len(), 6);
    assert!((p[2] - 0.25).abs() < 0.01 && (p[3] - 0.75).abs() < 0.01, "{p:?}");
    // A drag moves it, a right click takes it away.
    drag(&mut host, &mut app, at, at + egui::vec2(0.0, g[3] * 0.25));
    let p = points(&app);
    assert!((p[3] - 0.5).abs() < 0.02, "{p:?}");
    let at = Pos2::new(g[0] + g[2] * 0.25, g[1] + g[3] * 0.5);
    host.queue([Event::PointerMoved(at)]);
    host.frame(&mut app);
    host.queue([Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed: true, modifiers: Default::default() }]);
    host.frame(&mut app);
    host.queue([Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed: false, modifiers: Default::default() }]);
    host.frame(&mut app);
    assert_eq!(points(&app).len(), 4);
}

#[test]
fn auto_stretch_of_the_histogram_dialog_sets_the_three_points() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    let (w, h) = (200, 150);
    let data: Vec<f32> = (0..w * h).map(|i| 0.02 + 0.01 * ((i * 7919) % 100) as f32 / 100.0).collect();
    let doc = app.session.add_image("faint.fit", astrot_core::Image::from_planar(w, h, 1, data).unwrap(), None);
    app.show_doc(doc);
    host.frame(&mut app);
    app.invoke_menu(astrot_ui::menus::find("Process/Stretch Tools/Histogram Transformation").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..3 {
        host.frame(&mut app);
    }
    assert!(app.widget_rects.contains_key(&format!("window.{tool}.histogram")));
    let at = center(rect_of(&app, &format!("window.{tool}.autostretch")));
    click(&mut host, &mut app, at);
    let astrot_ui::state::WindowKind::Tool { values, .. } = &app.state.window(tool).unwrap().kind else { panic!("tool") };
    let mid = values["midtones"].as_f64().unwrap();
    assert!(mid < 0.2, "a faint frame gets a low midtone balance, got {mid}");
}

#[test]
fn the_pcc_run_button_takes_the_row_cancel_leaves() {
    let (mut app, mut host, _) = setup();
    app.settings.console_auto_open = false;
    app.invoke_menu(astrot_ui::menus::find("Process/Color Management/Photometric Color Calibration").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let cancel = rect_of(&app, &format!("window.{tool}.cancel"));
    let run = rect_of(&app, &format!("window.{tool}.apply"));
    assert!((cancel[2] - 75.0).abs() < 1.0, "Cancel keeps its size: {cancel:?}");
    assert!(run[2] > cancel[2] * 3.0, "Run PCC expands: {run:?}");
    assert!((run[1] - cancel[1]).abs() < 0.5, "one row");
}

#[test]
fn drawing_an_extra_slider_keeps_a_value_off_its_step_grid() {
    let (mut app, mut host, _) = setup();
    app.invoke_menu(astrot_ui::menus::find("Process/Color Management/Photometric Color Calibration").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..4 {
        host.frame(&mut app);
    }
    let astrot_ui::state::WindowKind::Tool { values, .. } = &app.state.window(tool).unwrap().kind else { panic!("tool") };
    // The radius slider steps by 0.05 from 0.01: drawing it must not move 1.0 to 1.01.
    assert_eq!(values["radius"], 1.0);
}

#[test]
fn the_spcc_dialog_keeps_its_rows_and_buttons_inside_the_window() {
    let (mut app, mut host, _) = setup();
    app.settings.console_auto_open = false;
    app.invoke_menu(astrot_ui::menus::find("Process/Color Management/Spectrophotometric Color Calibration (SPCC)").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..6 {
        host.frame(&mut app);
    }
    let win = app.state.window(tool).unwrap().rect;
    let run = rect_of(&app, &format!("window.{tool}.apply"));
    let close = rect_of(&app, &format!("window.{tool}.cancel"));
    let idle = rect_of(&app, &format!("window.{tool}.idle"));
    let viewer = rect_of(&app, &format!("window.{tool}.spectral_viewer"));
    // Close on the left, then the stretch, Reset, the disabled Cancel and Step 2 on the right.
    assert!(close[0] < viewer[0] && run[0] > idle[0], "{close:?} {idle:?} {run:?}");
    // The row spans the window between its margins (rects on screen, the window in the workspace).
    let span = run[0] + run[2] - close[0];
    assert!(span > win[2] - 30.0 && span <= win[2], "the row spans the window: {close:?} {run:?} {win:?}");
    let top = viewer[1] - 40.0;
    assert!(run[1] + run[3] <= top + win[3], "the buttons stay inside the window: {run:?} {win:?}");
    let astrot_ui::state::WindowKind::Tool { values, .. } = &app.state.window(tool).unwrap().kind else { panic!("tool") };
    assert_eq!(values["white_ref"], "", "the white reference stays the engine default until chosen");
}

#[test]
fn plate_solving_reads_the_optics_of_the_header_and_calculates_the_scale() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    let mut img = astrot_core::Image::from_planar(64, 64, 1, vec![0.2; 64 * 64]).unwrap();
    img.meta.set("FOCALLEN", astrot_core::CardValue::Real(400.0), "");
    img.meta.set("XPIXSZ", astrot_core::CardValue::Real(3.76), "");
    let doc = app.session.add_image("solve.fit", img, None);
    app.show_doc(doc);
    host.frame(&mut app);
    app.invoke_menu(astrot_ui::menus::find("Process/Utilities/Plate Solving").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let value = |app: &AstroTApp, key: &str| {
        let astrot_ui::state::WindowKind::Tool { values, .. } = &app.state.window(tool).unwrap().kind else { panic!("tool") };
        values[key].as_f64().unwrap()
    };
    // `updateScaleFromMetadata`: 3.76 * 206.265 / 400 = 1.939 arcsec/px, and the search radius 3.0.
    assert!((value(&app, "pixelscale") - 1.939).abs() < 1e-9, "{}", value(&app, "pixelscale"));
    assert_eq!(value(&app, "radius"), 3.0);
    // Calculate gives the same scale again; Search Simbad without a name does nothing.
    let calc = rect_of(&app, &format!("window.{tool}.calculate"));
    click(&mut host, &mut app, Pos2::new(calc[0] + calc[2] / 2.0, calc[1] + calc[3] / 2.0));
    assert!((value(&app, "pixelscale") - 1.939).abs() < 1e-9);
    let simbad = rect_of(&app, &format!("window.{tool}.simbad"));
    click(&mut host, &mut app, Pos2::new(simbad[0] + simbad[2] / 2.0, simbad[1] + simbad[3] / 2.0));
    assert_eq!(value(&app, "ra"), 0.0);
}

#[test]
fn abe_draws_exclusion_polygons_clears_them_and_applies() {
    let (mut app, mut host, id) = setup();
    app.settings.console_auto_open = false;
    if let Some(w) = app.state.window_mut(id) {
        w.fit = false;
        w.zoom = 1.0;
        w.pan = [0.0, 0.0];
    }
    app.invoke_menu(astrot_ui::menus::find("Process/Color Management/Auto Background Extraction (ABE)").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    app.state.activate(id);
    if let Some(w) = app.state.window_mut(tool) {
        w.rect[0] = 900.0;
    }
    host.frame(&mut app);
    let exclusions = |app: &AstroTApp| {
        let astrot_ui::state::WindowKind::Tool { values, .. } = &app.state.window(tool).unwrap().kind else { panic!("tool") };
        values["exclude"].as_array().map_or(0, Vec::len)
    };
    let values = |app: &AstroTApp| {
        let astrot_ui::state::WindowKind::Tool { values, .. } = &app.state.window(tool).unwrap().kind else { panic!("tool") };
        values.clone()
    };
    // The values ABEDialog opens on.
    let v = values(&app);
    assert_eq!(
        (v["degree"].as_i64(), v["samples"].as_i64(), v["down"].as_i64(), v["patch"].as_i64()),
        (Some(2), Some(100), Some(4), Some(15))
    );
    assert_eq!((v["rbf"].as_bool(), v["normalize"].as_bool(), v["show_bg"].as_bool()), (Some(true), Some(true), Some(false)));
    // A lasso of several points becomes one polygon, and the drag does not pan.
    let c = center(rect_of(&app, &format!("window.{id}")));
    press(&mut host, &mut app, c);
    for d in [(30.0, 0.0), (30.0, 30.0), (0.0, 30.0), (-10.0, 10.0), (0.0, 2.0)] {
        host.queue([Event::PointerMoved(c + egui::vec2(d.0, d.1))]);
        host.frame(&mut app);
    }
    host.queue([Event::PointerButton { pos: c, button: PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
    host.frame(&mut app);
    host.frame(&mut app);
    assert_eq!(exclusions(&app), 1);
    assert_eq!(app.state.window(id).unwrap().pan, [0.0, 0.0], "the lasso does not pan");
    // Clear Selections drops it.
    host.frame(&mut app);
    let at = center(rect_of(&app, &format!("window.{tool}.clear_exclusions")));
    click(&mut host, &mut app, at);
    assert_eq!(exclusions(&app), 0);
    // Apply runs the engine and the dialog stays open.
    let at = center(rect_of(&app, &format!("window.{tool}.apply")));
    click(&mut host, &mut app, at);
    for _ in 0..3 {
        host.frame(&mut app);
    }
    assert!(app.state.window(tool).is_some(), "ABEDialog stays open after Apply");
    assert!(app.session.docs.first().unwrap().revision > 0, "the image changed");
}

#[test]
fn morphology_writes_a_new_view_when_asked_and_zooms_its_viewer() {
    let (mut app, mut host, _) = setup();
    app.settings.console_auto_open = false;
    app.invoke_menu(astrot_ui::menus::find("Process/Utilities/Morphology").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let docs = app.session.docs.len();
    // The zoom buttons step by 1.15 from the fit.
    let zin = center(rect_of(&app, &format!("window.{tool}.zoom_in")));
    let before = app.session.docs.first().unwrap().revision;
    click(&mut host, &mut app, zin);
    // "Apply to: Create new view" leaves the image and opens a new one.
    if let Some(astrot_ui::state::WindowKind::Tool { values, .. }) = app.state.window_mut(tool).map(|w| &mut w.kind) {
        assert_eq!(values["apply_to"], "0", "the dialog opens on Overwrite active view");
        values["apply_to"] = serde_json::json!("1");
    }
    host.frame(&mut app);
    let apply = center(rect_of(&app, &format!("window.{tool}.apply")));
    click(&mut host, &mut app, apply);
    for _ in 0..3 {
        host.frame(&mut app);
    }
    assert_eq!(app.session.docs.len(), docs + 1, "a new view");
    assert_eq!(app.session.docs.first().unwrap().revision, before, "the source is left alone");
}

#[test]
fn pixel_math_reads_the_open_views_as_references() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    let a = app.session.add_image("a.fit", astrot_core::Image::from_planar(8, 8, 1, vec![0.4; 64]).unwrap(), None);
    let b = app.session.add_image("b.fit", astrot_core::Image::from_planar(8, 8, 1, vec![0.2; 64]).unwrap(), None);
    app.show_doc(b);
    app.show_doc(a);
    host.frame(&mut app);
    app.invoke_menu(astrot_ui::menus::find("Process/Utilities/Pixel Math").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..3 {
        host.frame(&mut app);
    }
    // I1 is the last activated view (a), I2 the one before it (b).
    if let Some(astrot_ui::state::WindowKind::Tool { values, .. }) = app.state.window_mut(tool).map(|w| &mut w.kind) {
        assert_eq!(values["expression"], "", "the expression opens empty");
        values["expression"] = serde_json::json!("I1 + I2");
    }
    host.frame(&mut app);
    let apply = center(rect_of(&app, &format!("window.{tool}.apply")));
    click(&mut host, &mut app, apply);
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let v = app.session.doc(a).unwrap().image.planes().next().unwrap()[0];
    assert!((v - 0.6).abs() < 1e-5, "{v}");
}

#[test]
fn multiscale_shows_its_layers_and_sends_the_result_to_a_new_image() {
    let (mut app, mut host, _) = setup();
    app.settings.console_auto_open = false;
    app.invoke_menu(astrot_ui::menus::find("Process/Utilities/Multiscale Decomposition").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..3 {
        host.frame(&mut app);
    }
    assert_eq!(app.state.window(tool).unwrap().title, "Multiscale Decomposition");
    let values = |app: &AstroTApp| {
        let astrot_ui::state::WindowKind::Tool { values, .. } = &app.state.window(tool).unwrap().kind else { panic!("tool") };
        values.clone()
    };
    // Four layers by default, one configuration each.
    assert_eq!(values(&app)["cfgs"].as_array().map(Vec::len), Some(4));
    let docs = app.session.docs.len();
    let before = app.session.docs.first().unwrap().revision;
    let send = center(rect_of(&app, &format!("window.{tool}.new_image")));
    click(&mut host, &mut app, send);
    for _ in 0..3 {
        host.frame(&mut app);
    }
    assert_eq!(app.session.docs.len(), docs + 1, "Send to New Image opens a new view");
    assert_eq!(app.session.docs.first().unwrap().revision, before, "the source is left alone");
}

#[test]
fn the_correction_brush_heals_its_copy_and_applies_it_to_the_document() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    let (w, h) = (64, 64);
    let mut data = vec![0.2f32; w * h];
    data[32 * w + 32] = 1.0;
    let doc = app.session.add_image("brush.fit", astrot_core::Image::from_planar(w, h, 1, data).unwrap(), None);
    app.show_doc(doc);
    host.frame(&mut app);
    app.invoke_menu(astrot_ui::menus::find("Process/Utilities/Correction Brush").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..4 {
        host.frame(&mut app);
    }
    if let Some(astrot_ui::state::WindowKind::Tool { values, .. }) = app.state.window_mut(tool).map(|w| &mut w.kind) {
        values["method"] = serde_json::json!("Standard");
    }
    host.frame(&mut app);
    // The image fills the canvas at its fit: its centre is the centre of the canvas.
    let canvas = rect_of(&app, &format!("window.{tool}.brush_canvas"));
    let rev = app.session.doc(doc).unwrap().revision;
    click(&mut host, &mut app, center(canvas));
    host.frame(&mut app);
    assert_eq!(app.session.doc(doc).unwrap().revision, rev, "the document waits for Apply to Document");
    let apply = center(rect_of(&app, &format!("window.{tool}.brush_apply")));
    click(&mut host, &mut app, apply);
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let v = app.session.doc(doc).unwrap().image.planes().next().unwrap()[32 * w + 32];
    let log: Vec<String> = app.session.log.iter().map(|l| format!("{l:?}")).collect();
    assert!(v < 0.5, "the hot pixel is healed: {v} {log:?}");
}

#[test]
fn the_annotation_tool_draws_on_its_image_with_undo_redo_and_clear() {
    let (mut app, mut host, id) = setup();
    app.settings.console_auto_open = false;
    if let Some(w) = app.state.window_mut(id) {
        w.fit = false;
        w.zoom = 1.0;
        w.pan = [0.0, 0.0];
    }
    let doc = app.session.docs.first().unwrap().id;
    app.invoke_menu(astrot_ui::menus::find("Process/Utilities/Image Annotator").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    app.state.activate(id);
    if let Some(w) = app.state.window_mut(tool) {
        w.rect[0] = 900.0;
    }
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let circle = center(rect_of(&app, &format!("window.{tool}.tool_circle")));
    click(&mut host, &mut app, circle);
    app.state.activate(id);
    host.frame(&mut app);
    let c = center(rect_of(&app, &format!("window.{id}")));
    drag(&mut host, &mut app, c, c + egui::vec2(30.0, 0.0));
    assert_eq!(app.annotation_shape_count(doc), 1, "the drag draws a circle");
    assert_eq!(app.state.window(id).unwrap().pan, [0.0, 0.0], "drawing does not pan");
    for (name, count) in [("annot_undo", 0), ("annot_redo", 1), ("annot_clear", 0)] {
        let at = center(rect_of(&app, &format!("window.{tool}.{name}")));
        click(&mut host, &mut app, at);
        host.frame(&mut app);
        assert_eq!(app.annotation_shape_count(doc), count, "{name}");
    }
}

#[test]
fn the_blink_comparator_switches_between_its_two_views() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    let a = app.session.add_image("first.fit", astrot_core::Image::from_planar(8, 8, 1, vec![0.2; 64]).unwrap(), None);
    let b = app.session.add_image("second.fit", astrot_core::Image::from_planar(8, 8, 1, vec![0.6; 64]).unwrap(), None);
    app.show_doc(a);
    app.show_doc(b);
    host.frame(&mut app);
    app.invoke_menu(astrot_ui::menus::find("Process/Utilities/Blink Comparator").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..3 {
        host.frame(&mut app);
    }
    assert_eq!(app.state.window(tool).unwrap().title, "Blink Comparator");
    if let Some(astrot_ui::state::WindowKind::Tool { values, .. }) = app.state.window_mut(tool).map(|w| &mut w.kind) {
        values["view1"] = serde_json::json!(a);
        values["view2"] = serde_json::json!(b);
    }
    host.frame(&mut app);
    let canvas = rect_of(&app, &format!("window.{tool}.blink_canvas"));
    let probe = |host: &mut Headless, app: &mut AstroTApp| {
        let img = host.snapshot(app, 1);
        let c = center(canvas);
        img.pixel(c.x as usize, c.y as usize).unwrap()[0]
    };
    let first = probe(&mut host, &mut app);
    let switch = center(rect_of(&app, &format!("window.{tool}.blink_switch")));
    click(&mut host, &mut app, switch);
    let second = probe(&mut host, &mut app);
    assert!(second > first + 40, "Manual blink shows View 2: {first} -> {second}");
}

#[test]
fn nb_to_rgb_stars_has_push_and_clear_instead_of_apply() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    image_window(&mut app);
    host.frame(&mut app);
    app.invoke_menu(astrot_ui::menus::find("Process/Channel Operations/NB -> RGB Stars").unwrap()).unwrap();
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let tool = app.state.windows.last().unwrap().id;
    assert_eq!(app.state.window(tool).unwrap().title, "NB -> RGB Stars");
    for name in ["push", "clear", "previewbtn", "channel_preview", "zoom_fit"] {
        assert!(app.widget_rects.contains_key(&format!("window.{tool}.{name}")), "{name} is drawn");
    }
}

#[test]
fn continuum_subtraction_runs_the_pipeline_for_a_loaded_pair() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    let (w, h) = (96usize, 96usize);
    let stars = [(20.0f32, 20.0f32), (70.0, 30.0), (40.0, 75.0), (80.0, 80.0)];
    let mk = |gain: f32| -> Vec<f32> {
        (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                0.1 + stars.iter().map(|(cx, cy)| gain * (-((x - cx).powi(2) + (y - cy).powi(2)) / 4.0).exp()).sum::<f32>()
            })
            .collect()
    };
    let nb = app.session.add_image("ha.fit", astrot_core::Image::from_planar(w, h, 1, mk(0.5)).unwrap(), None);
    let cont = app.session.add_image("red.fit", astrot_core::Image::from_planar(w, h, 1, mk(0.4)).unwrap(), None);
    app.show_doc(nb);
    app.show_doc(cont);
    host.frame(&mut app);
    app.invoke_menu(astrot_ui::menus::find("Process/Channel Operations/Continuum Subtraction").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..3 {
        host.frame(&mut app);
    }
    assert_eq!(app.state.window(tool).unwrap().title, "Continuum Subtraction");
    if let Some(astrot_ui::state::WindowKind::Tool { values, .. }) = app.state.window_mut(tool).map(|w| &mut w.kind) {
        values["ha"] = serde_json::json!(nb);
        values["red"] = serde_json::json!(cont);
    }
    host.frame(&mut app);
    let execute = center(rect_of(&app, &format!("window.{tool}.continuum_run")));
    click(&mut host, &mut app, execute);
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let made = app.session.docs.iter().any(|d| d.title.starts_with("Ha (starry)_ContSub"));
    assert!(made, "the starry result opens as a view: {:?}", app.session.docs.iter().map(|d| d.title.clone()).collect::<Vec<_>>());
}

#[test]
fn star_analysis_measures_the_stars_of_the_target_and_follows_the_threshold() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    let (w, h) = (128usize, 128usize);
    let stars = [(30.0f32, 30.0f32), (90.0, 40.0), (60.0, 100.0)];
    let d: Vec<f32> = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32, (i / w) as f32);
            0.08 + stars.iter().map(|(cx, cy)| 0.7 * (-((x - cx).powi(2) + (y - cy).powi(2)) / 5.0).exp()).sum::<f32>()
        })
        .collect();
    let doc = app.session.add_image("f.fit", astrot_core::Image::from_planar(w, h, 1, d).unwrap(), None);
    app.show_doc(doc);
    host.frame(&mut app);
    app.invoke_menu(astrot_ui::menus::find("Process/Utilities/Star Analysis").unwrap()).unwrap();
    for _ in 0..4 {
        host.frame(&mut app);
    }
    let tool = app.state.windows.last().unwrap().id;
    assert_eq!(app.state.window(tool).unwrap().title, "Star Analysis");
    let (status, listed) = app.tool_status(tool).unwrap();
    assert!(status.starts_with("Star Analysis: Found 3 stars"), "{status}");
    assert_eq!(listed, 3);
}

#[test]
fn align_channels_registers_the_checked_views_onto_the_reference() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    let (w, h) = (160usize, 160usize);
    let field = |dx: f32, dy: f32| -> Vec<f32> {
        let mut d: Vec<f32> = (0..w * h).map(|i| 0.02 + ((i * 2654435761usize) % 1000) as f32 * 0.00002).collect();
        for k in 0..40usize {
            let (sx, sy) = (12.0 + ((k * 37) % 136) as f32 + dx, 12.0 + ((k * 61) % 136) as f32 + dy);
            let amp = 0.4 + ((k * 13) % 7) as f32 * 0.08;
            for y in 0..h {
                for x in 0..w {
                    let r2 = (x as f32 - sx).powi(2) + (y as f32 - sy).powi(2);
                    d[y * w + x] += amp * (-r2 / (2.0 * 1.8 * 1.8)).exp();
                }
            }
        }
        d
    };
    let reference = app.session.add_image("ref.fit", astrot_core::Image::from_planar(w, h, 1, field(0.0, 0.0)).unwrap(), None);
    let moved = app.session.add_image("moved.fit", astrot_core::Image::from_planar(w, h, 1, field(4.0, -3.0)).unwrap(), None);
    app.show_doc(reference);
    app.show_doc(moved);
    host.frame(&mut app);
    app.invoke_menu(astrot_ui::menus::find("Process/Channel Operations/Align Channels").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    for _ in 0..3 {
        host.frame(&mut app);
    }
    assert_eq!(app.state.window(tool).unwrap().title, "Align Channels");
    if let Some(astrot_ui::state::WindowKind::Tool { values, .. }) = app.state.window_mut(tool).map(|w| &mut w.kind) {
        values["file"] = serde_json::json!(reference);
        values["t1"] = serde_json::json!(moved);
        values["rotation"] = serde_json::json!(false);
    }
    host.frame(&mut app);
    let diff = |app: &AstroTApp| -> f32 {
        let a = app.session.doc(moved).unwrap().image.plane(0).unwrap().to_vec();
        let b = app.session.doc(reference).unwrap().image.plane(0).unwrap().to_vec();
        a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum()
    };
    let before = diff(&app);
    let align = center(rect_of(&app, &format!("window.{tool}.align_run")));
    click(&mut host, &mut app, align);
    for _ in 0..3 {
        host.frame(&mut app);
    }
    assert!(diff(&app) < before * 0.25, "the moved view lands on the reference");
}

#[test]
fn image_registration_aligns_the_frames_of_the_folder_and_fills_the_table() {
    let dir = std::env::temp_dir().join(format!("astrot_reg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = (160usize, 160usize);
    for (n, (dx, dy)) in [(0.0f32, 0.0f32), (3.0, -2.0), (-4.0, 3.0)].into_iter().enumerate() {
        let mut d: Vec<f32> = (0..w * h).map(|i| 0.02 + ((i * 2654435761usize) % 1000) as f32 * 0.00002).collect();
        for k in 0..40usize {
            let (sx, sy) = (12.0 + ((k * 37) % 136) as f32 + dx, 12.0 + ((k * 61) % 136) as f32 + dy);
            let amp = 0.4 + ((k * 13) % 7) as f32 * 0.08;
            for y in 0..h {
                for x in 0..w {
                    let r2 = (x as f32 - sx).powi(2) + (y as f32 - sy).powi(2);
                    d[y * w + x] += amp * (-r2 / (2.0 * 1.8 * 1.8)).exp();
                }
            }
        }
        let img = astrot_core::Image::from_planar(w, h, 1, d).unwrap();
        astrot_io::save(dir.join(format!("l_{n:02}.fit")), &img, &astrot_io::SaveOptions::default()).unwrap();
    }
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    app.session.engine.cwd = dir.clone();
    let mut host = Headless::new(1600.0, 1100.0, 1.0);
    host.frame(&mut app);
    app.invoke_menu(astrot_ui::menus::find("Stacking/Registration (Star Alignment)...").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    assert_eq!(app.state.window(tool).unwrap().title, "Image Registration");
    if let Some(astrot_ui::state::WindowKind::Registration(f)) = app.state.window_mut(tool).map(|w| &mut w.kind) {
        f.scan();
        f.allow_rotation = false;
        assert_eq!(f.files.len(), 3);
    }
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let start = center(rect_of(&app, &format!("window.{tool}.start")));
    click(&mut host, &mut app, start);
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let Some(astrot_ui::state::WindowKind::Registration(f)) = app.state.window(tool).map(|w| w.kind.clone()) else { panic!() };
    assert!(f.results.iter().filter(|r| r.is_some()).count() >= 2, "{:?} {:?}", f.results, f.log);
}

#[test]
fn script_runner_runs_the_text_with_its_variables() {
    let mut app = AstroTApp::new();
    app.settings.console_auto_open = false;
    let mut host = Headless::new(1600.0, 1100.0, 1.0);
    host.frame(&mut app);
    app.invoke_menu(astrot_ui::menus::find("Stacking/Run Script...").unwrap()).unwrap();
    let tool = app.state.windows.last().unwrap().id;
    assert_eq!(app.state.window(tool).unwrap().title, "Script Runner");
    if let Some(astrot_ui::state::WindowKind::ScriptRunner(f)) = app.state.window_mut(tool).map(|w| &mut w.kind) {
        f.text = "cd ${WHERE}".into();
        f.vars.push(("WHERE".into(), std::env::temp_dir().display().to_string()));
    }
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let run = center(rect_of(&app, &format!("window.{tool}.run")));
    click(&mut host, &mut app, run);
    for _ in 0..3 {
        host.frame(&mut app);
    }
    let Some(astrot_ui::state::WindowKind::ScriptRunner(f)) = app.state.window(tool).map(|w| w.kind.clone()) else { panic!() };
    assert!(f.log.iter().any(|(k, l)| k == "ok" && l.contains("finished")), "{:?}", f.log);
    assert_eq!(app.session.engine.cwd, std::env::temp_dir());
}
