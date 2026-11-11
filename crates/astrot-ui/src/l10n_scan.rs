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

//! The texts every window of the interface paints in Italian, measured on the real windows:
//! each menu entry is opened on a colour and a mono image, rendered headless, and every painted
//! text is checked against the translation tables. A text that is the English key of a row is an
//! English label in an Italian window.

#![cfg(test)]
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};

use crate::l10n::{Lang, tr};
use crate::state::WindowKind;
use crate::{AstroTApp, Headless, menus};

fn image(app: &mut AstroTApp, channels: usize) -> u64 {
    let (w, h) = (96, 64);
    let data: Vec<f32> = crate::parx::collect_range(w * h * channels, |i| 0.05 + ((i * 37) % 101) as f32 / 400.0);
    let img = astrot_core::Image::from_planar(w, h, channels, data).unwrap();
    let doc = app.session.add_image(format!("scan{channels}"), img, None);
    app.show_doc(doc)
}

/// Whether a painted text is a label at all (not a number, a path, a value or a symbol).
fn is_label(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_ascii_alphabetic()).count();
    letters >= 3 && !text.contains(['\\', '/']) && !text.starts_with('-')
}

/// The painted texts of every window, with the menu entries that showed them.
fn scan() -> BTreeMap<String, BTreeSet<String>> {
    let mut app = AstroTApp::new().without_splash();
    app.settings.language = Lang::It;
    let scratch = std::env::temp_dir().join(format!("astrot_l10n_scan_{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    app.session.engine.cwd = scratch.clone();
    let mut host = Headless::new(1600.0, 1000.0, 1.0);
    image(&mut app, 3);
    image(&mut app, 1);
    let mut seen: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let record = |host: &Headless, origin: &str, seen: &mut BTreeMap<String, BTreeSet<String>>| {
        for t in host.texts() {
            for line in t.lines() {
                let line = line.trim();
                if is_label(line) {
                    seen.entry(line.to_string()).or_default().insert(origin.to_string());
                }
            }
        }
    };
    for _ in 0..3 {
        host.frame(&mut app);
    }
    record(&host, "main window", &mut seen);
    for item in menus::MENU {
        if matches!(item.action, menus::Action::Missing) {
            continue;
        }
        // The download entries are never run by a test.
        if matches!(item.action, menus::Action::Tool(c) | menus::Action::Run(c) if c.starts_with("download_")) {
            continue;
        }
        let before: BTreeSet<u64> = app.state.windows.iter().map(|w| w.id).collect();
        let _ = app.invoke_menu(item);
        for _ in 0..4 {
            host.frame(&mut app);
        }
        record(&host, item.path, &mut seen);
        let opened: Vec<u64> = app
            .state
            .windows
            .iter()
            .filter(|w| !before.contains(&w.id) || !matches!(w.kind, WindowKind::Image { .. }))
            .map(|w| w.id)
            .collect();
        for id in opened {
            app.close_window(id);
        }
        // Keep the two images of the scan and drop the views the entries created.
        let images: Vec<u64> = app.state.image_windows();
        for id in images.into_iter().skip(2) {
            app.close_window(id);
        }
        host.frame(&mut app);
    }
    let _ = std::fs::remove_dir_all(&scratch);
    seen
}

#[test]
#[ignore = "a report for the translators: cargo test -p astrot-ui --lib l10n_scan -- --ignored"]
fn every_painted_label_is_italian() {
    let italian: BTreeSet<String> = crate::l10n::all_rows().map(|r| r.1.to_ascii_lowercase()).collect();
    let mut english = Vec::new();
    let mut unknown = Vec::new();
    for (text, origins) in scan() {
        let first = origins.iter().next().cloned().unwrap_or_default();
        if tr(Lang::It, &text) != text {
            english.push(format!("{text}\t{first}"));
        } else if !italian.contains(&text.to_ascii_lowercase())
            && !italian.contains(&text.trim_end_matches(':').trim_end().to_ascii_lowercase())
        {
            unknown.push(format!("{text}\t{first}"));
        }
    }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/l10n_scan.txt");
    let report = format!(
        "# English keys painted untranslated: {}\n{}\n\n# Texts in no table: {}\n{}\n",
        english.len(),
        english.join("\n"),
        unknown.len(),
        unknown.join("\n")
    );
    std::fs::write(&out, report).unwrap();
}
