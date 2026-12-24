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
    // `ASTROT_SCAN_LANG` (it, es, fr, de) picks the language of the windows, Italian by default.
    app.settings.language = std::env::var("ASTROT_SCAN_LANG").map(|t| Lang::from_tag(&t)).unwrap_or(Lang::It);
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
        // The windows with tabs paint every tab, not only the first one.
        for tab in 0..3 {
            let mut switched = false;
            for w in app.state.windows.iter_mut() {
                match &mut w.kind {
                    WindowKind::Stacking(f) => {
                        f.tab = tab;
                        switched = true;
                    }
                    WindowKind::Bundles(f) => {
                        f.tab = tab;
                        switched = true;
                    }
                    _ => {}
                }
            }
            if !switched {
                break;
            }
            for _ in 0..3 {
                host.frame(&mut app);
            }
            record(&host, &format!("{} [tab {tab}]", item.path), &mut seen);
        }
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

/// The four languages every painted label must be translated into (`System` and `En` paint the
/// origin, so they say nothing about a missing row).
const TRANSLATED: [Lang; 4] = [Lang::It, Lang::Es, Lang::Fr, Lang::De];

/// The report of the scan: the count and the lines of each defect, in file order.
fn report_of(defects: &BTreeMap<&'static str, Vec<String>>) -> String {
    let mut out = String::new();
    for (title, lines) in defects {
        out.push_str(&format!("# {title}: {}\n{}\n\n", lines.len(), lines.join("\n")));
    }
    out
}

#[test]
#[ignore = "a report for the translators: cargo test -p astrot-ui --lib l10n_scan -- --ignored"]
fn every_painted_label_is_translated() {
    // Every painted label must have a row in all four languages, not only in Italian: a label
    // that only Italian translates is an English label in the Spanish, French and German
    // windows. Two kinds of defect are reported separately:
    //  - in no table: no row has the text at all, so no language can translate it;
    //  - missing for a language: the row exists but that language keeps the English origin.
    let table: BTreeSet<String> = crate::l10n::all_rows().map(|r| r.0.to_ascii_lowercase()).collect();
    let mut defects: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    defects.insert("In no table (no language can translate it)", Vec::new());
    defects.insert("Missing for a language (the row keeps the English origin)", Vec::new());
    for (text, origins) in scan() {
        let first = origins.iter().next().cloned().unwrap_or_default();
        let in_table =
            table.contains(&text.to_ascii_lowercase()) || table.contains(&text.trim_end_matches(':').trim_end().to_ascii_lowercase());
        if !in_table {
            defects.get_mut("In no table (no language can translate it)").unwrap().push(format!("{text}\t{first}"));
            continue;
        }
        let mut missing = Vec::new();
        for lang in TRANSLATED {
            let translated = tr(lang, &text);
            if translated == text {
                missing.push(lang.tag().to_string());
            }
        }
        if !missing.is_empty() {
            defects
                .get_mut("Missing for a language (the row keeps the English origin)")
                .unwrap()
                .push(format!("{text}\t{first}\t{}", missing.join(",")));
        }
    }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../local/l10n_scan_{}.txt", std::env::var("ASTROT_SCAN_LANG").unwrap_or_else(|_| "it".into())));
    std::fs::write(&out, report_of(&defects)).unwrap();
}

/// The lines of `local/log_lines.txt` (log lines gathered from real sessions) that a language
/// leaves in English, in `local/log_untranslated.txt`.
#[test]
#[ignore = "a report for the translators: cargo test -p astrot-ui --lib l10n_scan -- --ignored"]
fn every_logged_line_is_translated() {
    let local = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local");
    let Ok(lines) = std::fs::read_to_string(local.join("log_lines.txt")) else { return };
    let mut out = Vec::new();
    for line in lines.lines().map(str::trim).filter(|l| is_label(l)) {
        let missing: Vec<&str> =
            TRANSLATED.iter().filter(|l| tr(**l, line) == line && crate::l10n::t_dyn_in(**l, line) == line).map(|l| l.tag()).collect();
        if !missing.is_empty() {
            out.push(format!("{}\t{line}", missing.join(",")));
        }
    }
    std::fs::write(local.join("log_untranslated.txt"), out.join("\n")).unwrap();
}
