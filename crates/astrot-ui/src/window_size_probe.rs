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
// This file is an original work of AstroT: no code of another suite is
// incorporated in it.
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
        for case in ["save_fits", "save_webp", "gps", "gps_seq", "align", "align_ch", "softproof"] {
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
                "gps" | "gps_seq" => app.open_tool("gps").unwrap(),
                "align" | "align_ch" => app.open_tool("align_views").unwrap(),
                _ => app.open_tool("soft_proof").unwrap(),
            };
            if let Some(WindowKind::Tool { values, .. }) = app.state.window_mut(id).map(|w| &mut w.kind) {
                if case == "gps_seq" {
                    values["on"] = serde_json::json!("sequence");
                }
                if case == "align_ch" {
                    values["align_mode"] = serde_json::json!("channels");
                }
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
            WindowKind::Combine { r: None, g: None, b: None, fit: false },
            WindowKind::Palette { filter: String::new() },
            WindowKind::MaskPreview { source: doc, target: doc },
            WindowKind::Pdf { path: String::new(), page: 0, scale: 1.0 },
        ];
        for kind in kinds {
            let id = app.state.add_window("Save Options", kind, [300.0, 200.0]);
            let w = app.state.window(id).cloned().unwrap();
            let help = app.help_text(&w).expect("help");
            for line in help.lines().filter(|l| !l.trim().is_empty()) {
                let text = line.trim_start_matches("## ").trim_start_matches("- ");
                assert!(crate::l10n::tr(crate::l10n::Lang::It, text) != text, "help line without Italian: {text}");
            }
            app.close_window(id);
        }
    }
}
