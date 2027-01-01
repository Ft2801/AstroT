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

//! Every control of every window says what it does: the pointer is put on each of them and its
//! tooltip must open.
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod probe {
    use crate::app::AstroTApp;
    use crate::snapshot::Headless;
    use crate::state::WindowKind;

    /// The interactive widgets of the last frame inside `area`, topmost layer order.
    fn controls(host: &Headless, area: egui::Rect) -> Vec<(egui::Id, egui::Rect)> {
        host.ctx.viewport(|v| {
            let mut out = Vec::new();
            for (_, widgets) in v.this_pass.widgets.layers() {
                for w in widgets {
                    let r = w.interact_rect;
                    if w.sense.interactive()
                        && r.width() > 4.0
                        && r.height() > 4.0
                        && area.contains(r.center())
                        && r.width() < area.width() * 0.98
                    {
                        out.push((w.id, r));
                    }
                }
            }
            out
        })
    }

    /// Whether the pointer rests on something that explains itself.
    fn told(host: &Headless) -> bool {
        host.ctx.viewport(|v| !v.this_pass.tooltips.widget_tooltips.is_empty())
    }

    /// The controls of the window `id` without a tooltip, with the texts of their row.
    fn silent(host: &mut Headless, app: &mut AstroTApp, id: u64, seen: &mut std::collections::BTreeSet<Vec<String>>) -> Vec<String> {
        let rect = |app: &AstroTApp, name: String| {
            let [x, y, w, h] = app.widget_rects.get(&name).copied().unwrap_or_default();
            egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h))
        };
        let window = rect(app, format!("window.{id}"));
        let title = rect(app, format!("window.{id}.title"));
        let area = egui::Rect::from_min_max(egui::pos2(window.min.x + 5.0, title.max.y + 2.0), window.max - egui::vec2(5.0, 5.0));
        let texts: Vec<(String, egui::Rect)> = host.texts_in(window, title).into_iter().map(|(t, r, _)| (t.to_string(), r)).collect();
        let mut out = Vec::new();
        for (_, r) in controls(host, area) {
            // the arrows of a number and the bars of a list, and the plain texts
            if (r.width() < 19.0 && r.height() < 12.0) || r.width() < 11.0 || !(16.0..32.0).contains(&r.height()) {
                continue;
            }
            let labels = crate::control_tips::labels_among(&texts, r);
            if !labels.is_empty() && !seen.insert(labels.clone()) {
                continue;
            }
            // off everything first, for the tooltip of the control before to close
            for (at, frames) in [(egui::pos2(2.0, 2.0), 2), (r.center(), 10)] {
                host.queue([egui::Event::PointerMoved(at)]);
                for _ in 0..frames {
                    host.frame(app);
                }
            }
            if told(host) {
                continue;
            }
            let near = |v: &[f32; 4]| (v[0] - r.min.x).abs() < 2.0 && (v[1] - r.min.y).abs() < 2.0 && (v[2] - r.width()).abs() < 3.0;
            let name =
                app.widget_rects.iter().find(|(_, v)| near(v)).map(|(n, _)| n.replace(&format!("window.{id}."), "")).unwrap_or_default();
            let key = app.state.window(id).map(|w| crate::control_tips::window_key(&w.kind).to_string()).unwrap_or_default();
            // the buttons whose name says it all, the paragraphs and the rows of the lists
            const PLAIN: [&str; 38] = [
                "aaa (0)",
                "No sequence loaded",
                "0 files",
                "Run Script",
                "Browse...",
                "...",
                "Undo",
                "Redo",
                "Close",
                "Cancel",
                "Clear All",
                "Remove",
                "Delete",
                "Add",
                "Up",
                "Down",
                "Select All",
                "Deselect All",
                "Play",
                "Pause",
                "Export...",
                "Save",
                "OK",
                "Refresh",
                "Load...",
                "Save...",
                "Open",
                "< Prev",
                "Next >",
                "+",
                "-",
                "Fit",
                "1:1",
                "Set",
                "Stop",
                "D",
                "R",
                "t.fit",
            ];
            let plain = |l: &str| PLAIN.iter().any(|p| crate::l10n::t(p) == l || *p == l);
            let shown = labels.first().map_or("", |l| l.trim());
            let counted = shown.contains("(0)")
                || (["calibration", "stacking"].contains(&key.as_str()) && shown.starts_with(|c: char| c.is_ascii_digit()));
            let by_name =
                |n: &str| ["reset", "cancel", "apply", "preview", "previewbtn", "ok", "start", "run", "continuum_run"].contains(&n);
            let paragraph = shown.len() > 50 || ["pm", "commands"].contains(&key.as_str());
            if by_name(&name)
                || plain(shown)
                || counted
                || paragraph
                || (labels.is_empty() && ["astrospike", "raw_editor"].contains(&key.as_str()))
            {
                continue;
            }
            out.push(format!(
                "{key} [{name}] {} {:.0}x{:.0} at {:.0},{:.0}",
                labels.join(" | "),
                r.width(),
                r.height(),
                r.min.x - window.min.x,
                r.min.y - window.min.y
            ));
        }
        host.queue([egui::Event::PointerMoved(egui::pos2(2.0, 2.0))]);
        host.frame(app);
        out
    }

    /// The tabs of the windows that have some.
    const TABS: [&str; 15] = [
        "Analysis",
        "Comet",
        "View Bundles",
        "Workflow",
        "Deconvolution",
        "PSF Estimator",
        "TV Denoise",
        "Classical Filters",
        "NoiseXTerminator",
        "StarXTerminator",
        "The channels of one colour image",
        "Layers (one to eight frames)",
        "Ellipse",
        "Frames of a Folder",
        "Flux histogram",
    ];

    /// Presses the control with the text `name` in the window `id`, if there is one.
    fn press(host: &mut Headless, app: &mut AstroTApp, id: u64, name: &str) -> bool {
        let [x, y, w, h] = app.widget_rects.get(&format!("window.{id}")).copied().unwrap_or_default();
        let window = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
        let Some(pos) = host.texts_in(window, window).into_iter().find(|t| t.0 == name).map(|t| t.1.center()) else { return false };
        host.queue([egui::Event::PointerMoved(pos)]);
        host.frame(app);
        for pressed in [true, false] {
            let button = egui::PointerButton::Primary;
            host.queue([egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::default() }]);
            host.frame(app);
        }
        for _ in 0..4 {
            host.frame(app);
        }
        true
    }

    /// Every other value of the lists and of the switches of the tool in the window `id`.
    fn choices(app: &AstroTApp, id: u64) -> Vec<(&'static str, serde_json::Value)> {
        use astrot_engine::ParamKind as K;
        let Some(WindowKind::Tool { command, .. }) = app.state.window(id).map(|w| &w.kind) else { return Vec::new() };
        let params = app.session.engine.find(command).map_or(&[][..], |s| s.params);
        let mut out: Vec<(&'static str, serde_json::Value)> = Vec::new();
        for p in params {
            match &p.kind {
                K::Bool { default } => out.push((p.key, (!default).into())),
                K::Choice { options, default } => out.extend(options.iter().filter(|o| o.0 != *default).map(|o| (p.key, o.0.into()))),
                K::IntChoice { options, default } => {
                    out.extend(options.iter().filter(|o| o.0 != *default).map(|o| (p.key, o.0.into())));
                }
                _ => {}
            }
        }
        out
    }

    /// Gives a value to a tool and returns the one it had.
    fn set(app: &mut AstroTApp, id: u64, key: &str, value: serde_json::Value) -> Option<serde_json::Value> {
        let Some(WindowKind::Tool { values, .. }) = app.state.window_mut(id).map(|w| &mut w.kind) else { return None };
        values.as_object_mut()?.insert(key.to_string(), value).or(Some(serde_json::Value::Null))
    }

    #[test]
    fn every_control_says_what_it_does_1() {
        every_control_says_what_it_does(0);
    }

    #[test]
    fn every_control_says_what_it_does_2() {
        every_control_says_what_it_does(1);
    }

    #[test]
    fn every_control_says_what_it_does_3() {
        every_control_says_what_it_does(2);
    }

    #[test]
    fn every_control_says_what_it_does_4() {
        every_control_says_what_it_does(3);
    }

    /// The windows of one part out of four, at the same time as the others.
    fn every_control_says_what_it_does(part: usize) {
        let mut app = AstroTApp::new().without_splash();
        // `ASTROT_LANG=it`: the windows in another language
        let lang = std::env::var("ASTROT_LANG").unwrap_or_default();
        let langs = [crate::l10n::Lang::It, crate::l10n::Lang::Es, crate::l10n::Lang::Fr, crate::l10n::Lang::De];
        app.settings.language = langs.into_iter().find(|l| l.tag() == lang).unwrap_or(crate::l10n::Lang::En);
        app.settings.console_auto_open = false;
        let mut host = Headless::new(1920.0, 1900.0, 1.0);
        let rgb = crate::session::synthetic_sky(200, 150, 3, 1).unwrap();
        let doc = app.session.add_image("t.fit", rgb, None);
        app.show_doc(doc);
        host.frame(&mut app);
        let quick = |ctx: &egui::Context| {
            ctx.all_styles_mut(|s| {
                s.interaction.tooltip_delay = 0.0;
                s.interaction.show_tooltips_only_when_still = false;
            });
        };
        let others = [crate::menus::UiAction::Settings, crate::menus::UiAction::ScriptRunnerWindow];
        let others = others.map(|a| crate::menus::MenuItem { path: "", action: crate::menus::Action::Ui(a), ..crate::menus::MENU[0] });
        let mut bad = Vec::new();
        for (at, item) in crate::menus::MENU.iter().chain(&others).enumerate() {
            if at % 4 != part {
                continue;
            }
            if matches!(item.action, crate::menus::Action::Tool(c) | crate::menus::Action::Run(c) if c.starts_with("download_"))
                || item.path.starts_with("Project/")
            {
                continue;
            }
            let before: Vec<u64> = app.state.windows.iter().map(|w| w.id).collect();
            // a question over the whole window, not a window of its own
            if item.action == crate::menus::Action::Ui(crate::menus::UiAction::DownloadAiComponents) {
                continue;
            }
            if app.invoke_menu(item).is_err() {
                continue;
            }
            for _ in 0..20 {
                quick(&host.ctx);
                host.frame(&mut app);
            }
            let opened: Vec<u64> = app.state.windows.iter().map(|w| w.id).filter(|id| !before.contains(id)).collect();
            for id in opened {
                if app.state.window(id).is_some_and(|w| !matches!(w.kind, WindowKind::Image { .. })) {
                    let mut seen = std::collections::BTreeSet::new();
                    let mut found = silent(&mut host, &mut app, id, &mut seen);
                    // the rows that come with a tab, with a choice of a list or with a switch
                    for tab in TABS {
                        if press(&mut host, &mut app, id, tab) {
                            found.extend(silent(&mut host, &mut app, id, &mut seen));
                        }
                    }
                    for (key, value) in choices(&app, id) {
                        let Some(before) = set(&mut app, id, key, value) else { continue };
                        for _ in 0..4 {
                            host.frame(&mut app);
                        }
                        found.extend(silent(&mut host, &mut app, id, &mut seen));
                        set(&mut app, id, key, before);
                    }
                    bad.extend(found.into_iter().map(|t| format!("{}: {t}", item.path)));
                }
                app.close_window(id);
            }
            host.frame(&mut app);
        }
        assert!(bad.is_empty(), "{} controls without a tooltip:\n{}", bad.len(), bad.join("\n"));
    }
}
