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

//! The dialog windows take their size at once and keep it: no window is seen resizing after it
//! opens. A dialog stays hidden while it fits its size to its rows, so from its first visible
//! frame on its geometry must not change.
#[cfg(test)]
mod probe {
    use crate::app::AstroTApp;
    use crate::state::WindowKind;

    /// The geometry of the dialog `id` in its visible frames, and the frames it was hidden.
    fn visible_frames(host: &mut crate::snapshot::Headless, app: &mut AstroTApp, id: u64, n: usize) -> (Vec<[f32; 4]>, Option<u32>) {
        let mut out = Vec::new();
        let mut hidden = None;
        for _ in 0..n {
            host.frame(app);
            let Some(w) = app.state.window(id) else { break };
            if let Some(h) = crate::mdi::window_shown(&host.ctx, id) {
                hidden = Some(h);
                out.push(w.rect);
            }
        }
        (out, hidden)
    }

    /// The first visible geometry, and every later one that differs from it.
    fn moved(rects: &[[f32; 4]]) -> Vec<[f32; 4]> {
        let Some(first) = rects.first() else { return Vec::new() };
        rects.iter().filter(|r| r.iter().zip(first).any(|(a, b)| (a - b).abs() >= 0.5)).copied().collect()
    }

    #[test]
    fn the_dialogs_keep_their_size_once_open() {
        let rgb = crate::session::synthetic_sky(400, 300, 3, 1).unwrap();
        for case in ["save_fits", "save_webp", "align", "align_ch", "softproof"] {
            let mut app = AstroTApp::new().without_splash();
            let mut host = crate::snapshot::Headless::new(1280.0, 800.0, 1.0);
            let doc = app.session.add_image("t.fit", rgb.clone(), None);
            app.show_doc(doc);
            let id = match case {
                "save_fits" | "save_webp" => {
                    let ext = if case == "save_webp" { "webp" } else { "fits" };
                    app.state.add_window(
                        "Save Options",
                        WindowKind::SaveOptions { doc, path: format!("x.{ext}"), ext: ext.into(), depth_idx: 0, burn: false },
                        [300.0, 150.0],
                    )
                }
                "align" | "align_ch" => app.open_tool("align_views").unwrap(),
                _ => app.open_tool("soft_proof").unwrap(),
            };
            if case == "align_ch"
                && let Some(WindowKind::Tool { values, .. }) = app.state.window_mut(id).map(|w| &mut w.kind)
            {
                values["align_mode"] = serde_json::json!("channels");
            }
            let (r, _) = visible_frames(&mut host, &mut app, id, 60);
            assert!(!r.is_empty(), "{case} never shows");
            assert!(moved(&r).is_empty(), "{case} resizes on screen: {r:?}");
        }
    }

    /// Every window of the menus, on a desktop screen and a laptop one: once on screen it keeps
    /// its size, and it does not need the safety net of the hidden frames to show.
    #[test]
    fn every_menu_window_opens_at_its_size() {
        for (width, height) in [(1600.0, 1000.0), (1366.0, 768.0)] {
            let mut app = AstroTApp::new().without_splash();
            let scratch = std::env::temp_dir().join(format!("astrot_size_scan_{}", std::process::id()));
            std::fs::create_dir_all(&scratch).unwrap();
            app.session.engine.cwd = scratch.clone();
            let mut host = crate::snapshot::Headless::new(width, height, 1.0);
            let rgb = crate::session::synthetic_sky(400, 300, 3, 1).unwrap();
            let doc = app.session.add_image("t.fit", rgb, None);
            app.show_doc(doc);
            for _ in 0..3 {
                host.frame(&mut app);
            }
            let mut bad = Vec::new();
            for item in crate::menus::MENU {
                // never anything that downloads
                if let crate::menus::Action::Tool(cmd) = item.action
                    && cmd.starts_with("download_")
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
                host.frame(&mut app);
                let opened: Vec<u64> = app
                    .state
                    .windows
                    .iter()
                    .filter(|w| !before.contains(&w.id) && !matches!(w.kind, WindowKind::Image { .. }))
                    .map(|w| w.id)
                    .collect();
                for id in &opened {
                    let (r, hidden) = visible_frames(&mut host, &mut app, *id, 90);
                    let moves = moved(&r);
                    if r.is_empty() {
                        bad.push(format!("{}: never shows", item.path));
                    } else if !moves.is_empty() {
                        bad.push(format!("{}: resizes on screen from {:?} to {:?}", item.path, r[0], moves.last().unwrap()));
                    } else if hidden.is_some_and(|h| h >= 60) {
                        bad.push(format!("{}: shown before its size held ({} hidden frames)", item.path, hidden.unwrap()));
                    }
                }
                let all: Vec<u64> = app.state.windows.iter().filter(|w| !before.contains(&w.id)).map(|w| w.id).collect();
                for id in all {
                    app.close_window(id);
                }
                host.frame(&mut app);
            }
            let _ = std::fs::remove_dir_all(&scratch);
            assert!(bad.is_empty(), "windows that resize on screen ({width} x {height}):\n{}", bad.join("\n"));
        }
    }

    /// Puts `text` in the fields of a window that hold a name or a path.
    fn fill_names(app: &mut AstroTApp, id: u64, text: &str) {
        fn leaves(v: &serde_json::Value, at: &str, out: &mut Vec<String>) {
            match v {
                serde_json::Value::String(_) => out.push(at.to_string()),
                serde_json::Value::Array(a) if a.is_empty() => out.push(at.to_string()),
                serde_json::Value::Array(a) => a.iter().enumerate().for_each(|(i, v)| leaves(v, &format!("{at}/{i}"), out)),
                serde_json::Value::Object(m) => m.iter().for_each(|(k, v)| leaves(v, &format!("{at}/{k}"), out)),
                _ => {}
            }
        }
        let Some(kind) = app.state.window(id).map(|w| w.kind.clone()) else { return };
        if let WindowKind::Tool { command, .. } = &kind {
            use astrot_engine::ParamKind;
            let params = app.session.engine.find(command).map_or(&[][..], |s| s.params);
            let Some(WindowKind::Tool { values, .. }) = app.state.window_mut(id).map(|w| &mut w.kind) else { return };
            for p in params {
                if matches!(p.kind, ParamKind::Text { multiline: false, .. } | ParamKind::Path { .. }) {
                    values[p.key] = serde_json::json!(text);
                }
            }
            return;
        }
        let mut json = serde_json::to_value(&kind).unwrap();
        let mut paths = Vec::new();
        leaves(&json, "", &mut paths);
        for path in paths {
            let old = json.pointer(&path).unwrap().clone();
            let tries = if old.is_string() {
                vec![serde_json::json!(text)]
            } else {
                vec![serde_json::json!([text, text]), serde_json::json!([[text, true]]), serde_json::json!([["dark", text]])]
            };
            // the name of a variant is no free text, and a list may hold something else
            let fits = tries.into_iter().any(|new| {
                *json.pointer_mut(&path).unwrap() = new;
                serde_json::from_value::<WindowKind>(json.clone()).is_ok()
            });
            if !fits {
                *json.pointer_mut(&path).unwrap() = old;
            }
        }
        if let (Ok(kind), Some(w)) = (serde_json::from_value(json), app.state.window_mut(id)) {
            w.kind = kind;
        }
    }

    /// The width every window of the menus takes with images, folders and paths of this name.
    fn widths_with(name: &str) -> std::collections::BTreeMap<String, f32> {
        let mut app = AstroTApp::new().without_splash();
        let scratch = std::env::temp_dir().join(format!("astrot_names_{}_{}", name.len(), std::process::id())).join(name);
        std::fs::create_dir_all(&scratch).unwrap();
        let frame = astrot_core::Image::from_planar(8, 8, 1, vec![0.1; 64]).unwrap();
        for k in 0..2 {
            astrot_io::save(scratch.join(format!("{name}_{k}.fit")), &frame, &astrot_io::SaveOptions::default()).unwrap();
            std::fs::write(scratch.join(format!("{name}_{k}.atsf")), "stat\n").unwrap();
        }
        app.session.engine.cwd = scratch.clone();
        app.settings.scripts_dir = scratch.display().to_string();
        let mut host = crate::snapshot::Headless::new(1920.0, 1080.0, 1.0);
        for k in 0..3 {
            let sky = crate::session::synthetic_sky(400, 300, if k == 2 { 3 } else { 1 }, 1 + k as u64).unwrap();
            let doc = app.session.add_image(format!("{name}_{k}.fit"), sky, None);
            app.show_doc(doc);
        }
        host.frame(&mut app);
        let mut out = std::collections::BTreeMap::new();
        use crate::menus::UiAction;
        let others = [UiAction::Settings, UiAction::OpenFile, UiAction::SaveFile, UiAction::SetHome, UiAction::ScriptRunnerWindow];
        let others = others.map(|a| crate::menus::MenuItem { path: "", action: crate::menus::Action::Ui(a), ..crate::menus::MENU[0] });
        for item in crate::menus::MENU.iter().chain(&others) {
            if matches!(item.action, crate::menus::Action::Tool(c) | crate::menus::Action::Run(c) if c.starts_with("download_")) {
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
            host.frame(&mut app);
            let new = |app: &AstroTApp| -> Vec<u64> { app.state.windows.iter().map(|w| w.id).filter(|id| !before.contains(id)).collect() };
            for id in new(&app) {
                if matches!(app.state.window(id).map(|w| &w.kind), Some(WindowKind::Image { .. })) {
                    continue;
                }
                let path = scratch.join(format!("{name}_0.fit")).display().to_string();
                fill_names(&mut app, id, &path);
                for _ in 0..25 {
                    host.frame(&mut app);
                }
                if let Some(w) = app.state.window(id) {
                    let need = app.content_need.get(&id).map_or(0.0, |n| n[0]);
                    out.insert(format!("{} {:?}", item.path, item.action), w.rect[2].max(need));
                }
            }
            for id in new(&app) {
                app.close_window(id);
            }
            host.frame(&mut app);
        }
        let _ = std::fs::remove_dir_all(scratch.parent().unwrap());
        out
    }

    /// No window and no panel writes text smaller than the rest of the interface.
    #[test]
    fn no_text_is_smaller_than_the_interface() {
        use crate::state::{RightTab, ScriptPanelTab};
        let mut app = AstroTApp::new().without_splash();
        let mut host = crate::snapshot::Headless::new(1920.0, 1080.0, 1.0);
        let rgb = crate::session::synthetic_sky(200, 150, 3, 1).unwrap();
        let doc = app.session.add_image("t.fit", rgb, None);
        app.show_doc(doc);
        let mut small = std::collections::BTreeSet::new();
        let mut note = |host: &crate::snapshot::Headless, origin: &str| {
            for (text, size) in host.texts_under(crate::theme::TEXT) {
                small.insert(format!("{origin}: {size} {text:?}"));
            }
        };
        for tab in [RightTab::Previews, RightTab::Search, RightTab::Stats, RightTab::Script] {
            app.state.right_tab = Some(tab);
            for page in [ScriptPanelTab::Console, ScriptPanelTab::ApiReference] {
                app.state.script_panel_tab = page;
                for _ in 0..20 {
                    host.frame(&mut app);
                }
                note(&host, &format!("{tab:?}"));
            }
        }
        app.state.right_tab = None;
        for item in crate::menus::MENU {
            if matches!(item.action, crate::menus::Action::Tool(c) | crate::menus::Action::Run(c) if c.starts_with("download_")) {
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
            // A window finds its size in its first frames, laid out more than once each; it must
            // have settled by the last ones. (The debug builds of egui write it on the screen.)
            for i in 0..10 {
                host.frame(&mut app);
                if i > 5 {
                    note(&host, item.path);
                }
            }
            let opened: Vec<u64> = app.state.windows.iter().map(|w| w.id).filter(|id| !before.contains(id)).collect();
            for id in opened {
                app.close_window(id);
            }
            host.frame(&mut app);
        }
        assert!(small.is_empty(), "small texts:\n{}", small.into_iter().collect::<Vec<_>>().join("\n"));
    }

    /// In no window a text is cut at the side or written over another one.
    #[test]
    fn texts_fit_their_windows() {
        let bad = misplaced_texts(None);
        assert!(bad.is_empty(), "{} texts:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    #[ignore = "changes the language every other test paints in: run it alone"]
    fn texts_fit_their_windows_in_every_language() {
        use crate::l10n::Lang;
        let all = [Lang::En, Lang::It, Lang::Es, Lang::Fr, Lang::De];
        let bad: Vec<String> = all.into_iter().flat_map(|l| misplaced_texts(Some(l))).collect();
        assert!(bad.is_empty(), "{} texts:\n{}", bad.len(), bad.join("\n"));
    }

    /// The texts cut at the side or written over another one in the windows of the menus.
    fn misplaced_texts(lang: Option<crate::l10n::Lang>) -> Vec<String> {
        let mut bad = std::collections::BTreeSet::new();
        {
            let mut app = AstroTApp::new().without_splash();
            if let Some(lang) = lang {
                app.settings.language = lang;
            }
            let tag = lang.map_or("", |l| l.tag());
            app.settings.console_auto_open = false;
            let mut host = crate::snapshot::Headless::new(1920.0, 1080.0, 1.0);
            let rgb = crate::session::synthetic_sky(200, 150, 3, 1).unwrap();
            let doc = app.session.add_image("t.fit", rgb, None);
            app.show_doc(doc);
            host.frame(&mut app);
            let others = [crate::menus::UiAction::Settings, crate::menus::UiAction::ScriptRunnerWindow];
            let others = others.map(|a| crate::menus::MenuItem { path: "", action: crate::menus::Action::Ui(a), ..crate::menus::MENU[0] });
            for item in crate::menus::MENU.iter().chain(&others) {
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
                for _ in 0..25 {
                    host.frame(&mut app);
                }
                let opened: Vec<u64> = app.state.windows.iter().map(|w| w.id).filter(|id| !before.contains(id)).collect();
                for id in opened {
                    if let Some(w) = app.state.window(id).filter(|w| !matches!(w.kind, WindowKind::Image { .. })) {
                        let rect = |name: String| {
                            let [x, y, w, h] = app.widget_rects.get(&name).copied().unwrap_or_default();
                            egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h))
                        };
                        let texts = host.texts_in(rect(format!("window.{}", w.id)), rect(format!("window.{}.title", w.id)));
                        bad.extend(misplaced(&texts, &format!("{tag} {}", item.path)));
                    }
                    app.close_window(id);
                }
                host.frame(&mut app);
            }
            bad.extend(misplaced_in_panels(&mut app, &mut host, tag));
        }
        bad.into_iter().collect()
    }

    /// The texts of a window cut at the side or written over another one.
    fn misplaced(texts: &[(&str, egui::Rect, egui::Rect)], origin: &str) -> Vec<String> {
        let mut bad = Vec::new();
        for (i, (t, r, clip)) in texts.iter().enumerate() {
            let name = format!("{origin} {:?}", t.chars().take(60).collect::<String>());
            // a path scrolls in its field, and a bold text is the same one painted twice
            if t.contains(['\\', '/']) && t.len() > 30 {
                continue;
            }
            if (r.max.x > clip.max.x + 1.0 || r.min.x < clip.min.x - 1.0) && clip.intersects(*r) {
                bad.push(format!("{name} cut by {:.0}", (r.max.x - clip.max.x).max(clip.min.x - r.min.x)));
            }
            for (u, s, c) in &texts[i + 1..] {
                let over = r.intersect(*clip).intersect(s.intersect(*c));
                if t != u && over.width() > 2.0 && over.height() > 4.0 {
                    bad.push(format!("{name} over {u:?} {:.0}x{:.0}", over.width(), over.height()));
                }
            }
        }
        bad
    }

    /// The same for the side panels, at their width and at a narrow one, where the last rows must
    /// not go below the panel either.
    fn misplaced_in_panels(app: &mut AstroTApp, host: &mut crate::snapshot::Headless, tag: &str) -> Vec<String> {
        use crate::state::{LeftTab, RightTab, ScriptPanelTab};
        let mut bad = Vec::new();
        let width = app.state.right_width;
        // The image window keeps its own side tabs out of the panels' texts, which cover it.
        for w in &mut app.state.windows {
            (w.rect[0], w.rect[1]) = (700.0, 200.0);
        }
        let right = [RightTab::Previews, RightTab::Search, RightTab::Stats, RightTab::Script].map(|t| (Some(t), None));
        let left = [LeftTab::Console, LeftTab::Header, LeftTab::History].map(|t| (None, Some(t)));
        for narrow in [1.0, 0.75] {
            app.state.right_width = width * narrow;
            for (r, l) in right.iter().chain(&left) {
                (app.state.right_tab, app.state.left_tab) = (*r, *l);
                for page in [ScriptPanelTab::Console, ScriptPanelTab::ApiReference] {
                    app.state.script_panel_tab = page;
                    for _ in 0..30 {
                        host.frame(app);
                    }
                    let [x, y, w, h] = app.widget_rects[if r.is_some() { "panel.right" } else { "panel.left" }];
                    let panel = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
                    let mut texts = host.texts_in(panel, egui::Rect::NOTHING);
                    texts.retain(|(_, _, clip)| panel.expand(1.0).contains_rect(*clip));
                    let origin = format!("{tag} {r:?} {l:?} {page:?} x{narrow}");
                    bad.extend(misplaced(&texts, &origin));
                    // The other panels are lists that scroll down to the edge.
                    let fixed = matches!(r, Some(RightTab::Stats | RightTab::Script));
                    let low = texts.iter().filter(|(_, t, clip)| fixed && clip.max.y > panel.max.y - 1.0 && t.max.y > panel.max.y);
                    bad.extend(low.map(|(t, r, _)| format!("{origin} {t:?} cut by {:.0} below", r.max.y - panel.max.y)));
                    assert!(!texts.is_empty() || *r == Some(RightTab::Previews), "{origin} has no text");
                }
            }
        }
        bad
    }

    /// The name of a file or of a folder is cut in its field, its list or its label: it never
    /// makes a window wider.
    #[test]
    fn long_names_never_widen_a_window() {
        let short = widths_with("M42");
        let long = widths_with("masterLight_BIN-1_6248x4176_EXPOSURE-120.00s_FILTER-R_mono");
        let wider: Vec<String> =
            long.iter().filter_map(|(k, w)| short.get(k).filter(|s| *w > **s + 1.0).map(|s| format!("{k}: {s} -> {w}"))).collect();
        assert!(long.len() > 100, "{} windows", long.len());
        assert!(wider.is_empty(), "windows that a long name widens:\n{}", wider.join("\n"));
    }

    /// Every window of the menus and every dialog with controls has the help button, and every
    /// line of the help reads in Italian too.
    #[test]
    fn every_window_has_its_help() {
        let mut app = AstroTApp::new().without_splash();
        let mut host = crate::snapshot::Headless::new(1600.0, 1000.0, 1.0);
        let rgb = crate::session::synthetic_sky(200, 150, 3, 1).unwrap();
        let doc = app.session.add_image("t.fit", rgb, None);
        app.show_doc(doc);
        host.frame(&mut app);
        let mut missing = Vec::new();
        for item in crate::menus::MENU {
            if let crate::menus::Action::Tool(cmd) = item.action
                && cmd.starts_with("download_")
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
            host.frame(&mut app);
            let opened: Vec<u64> = app.state.windows.iter().filter(|w| !before.contains(&w.id)).map(|w| w.id).collect();
            for id in opened {
                if let Some(w) = app.state.window(id).cloned()
                    && app.help_text(&w).is_none_or(|h| h.trim().is_empty())
                {
                    missing.push(format!("{} ({})", item.path, w.title));
                }
                app.close_window(id);
            }
            host.frame(&mut app);
        }
        assert!(
            missing.is_empty(),
            "windows without help:
{}",
            missing.join(
                "
"
            )
        );
        // the help of the other dialogs, in Italian
        app.settings.language = crate::l10n::Lang::En;
        let kinds = [
            WindowKind::SaveOptions { doc, path: "x.fits".into(), ext: "fits".into(), depth_idx: 0, burn: false },
            WindowKind::Combine(Box::default()),
            WindowKind::Palette { filter: String::new() },
            WindowKind::MaskPreview { source: doc, target: doc },
            WindowKind::Pdf { path: String::new(), page: 0, scale: 1.0 },
        ];
        for kind in kinds {
            let id = app.state.add_window("Save Options", kind, [300.0, 200.0]);
            let w = app.state.window(id).cloned().unwrap();
            let help = app.help_text(&w).expect("help");
            // the list of the controls comes from the table of `control_tips`, which has its own test
            let told = help.split("\n### ").next().unwrap_or_default();
            for line in told.lines().filter(|l| !l.trim().is_empty()) {
                let text = line.trim_start_matches("## ").trim_start_matches("- ");
                assert!(crate::l10n::tr(crate::l10n::Lang::It, text) != text, "help line without Italian: {text}");
            }
            app.close_window(id);
        }
    }
}
