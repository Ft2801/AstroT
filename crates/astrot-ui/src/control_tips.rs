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

//! The texts of the controls the windows draw by themselves: what each one does, by window and by
//! the label on screen. One place shows them, under the pointer, and the `?` of the window lists
//! the same texts, so the two never say different things.

use crate::app::AstroTApp;
use crate::state::WindowKind;
use egui::{LayerId, Rect, Ui};

/// The windows (the name [`window_key`] gives, more than one with `|`, `*` for all of them), the
/// label of the control in English, then its text in English, Italian, Spanish, French and German.
pub(crate) type Row = (&'static str, &'static str, [&'static str; 5]);

/// The name of a window in the table: the command of a tool, or a word for the others.
pub(crate) fn window_key(kind: &WindowKind) -> &str {
    match kind {
        WindowKind::Tool { command, .. } => command,
        WindowKind::Combine(_) => "combine",
        WindowKind::Stacking(_) => "stacking",
        WindowKind::Preprocessing(_) => "calibration",
        WindowKind::Registration(_) => "registration",
        WindowKind::PlanetStacking(_) => "planet",
        WindowKind::ScriptRunner(_) => "scriptrunner",
        WindowKind::ScriptBrowser(_) => "scripts",
        WindowKind::LiveStack(_) => "live",
        WindowKind::Bundles(_) => "bundles",
        WindowKind::Compare(_) => "compare",
        WindowKind::AnimExport(_) => "animation",
        WindowKind::WebExport(_) => "web",
        WindowKind::SurfaceMosaic(_) => "surface_mosaic",
        WindowKind::Batch(_) => "batch",
        WindowKind::Nights(_) => "nights",
        WindowKind::SortFrames(_) => "sort",
        WindowKind::LightCurve(_) => "light",
        WindowKind::Solar(_) => "solar",
        WindowKind::Moving(_) => "moving",
        WindowKind::Period(_) => "period",
        WindowKind::Pdf { .. } => "pdf",
        WindowKind::Palette { .. } => "commands",
        WindowKind::Settings { .. } => "settings",
        WindowKind::SaveOptions { .. } => "save",
        _ => "",
    }
}

/// A label without the marks around its words.
fn bare(label: &str) -> &str {
    label.trim().trim_end_matches([':', '*', '.', '\u{2026}', ' '])
}

fn belongs(windows: &str, key: &str) -> bool {
    windows == "*" || windows.split('|').any(|w| w == key)
}

/// The text of the control of the window `key` whose label on screen is `label`.
pub(crate) fn lookup(key: &str, label: &str) -> Option<&'static str> {
    let find = |label: &str| {
        let mut rows = crate::control_tips_data::ROWS.iter().filter(|r| belongs(r.0, key));
        rows.find(|r| bare(crate::l10n::t(r.1)) == bare(label))
    };
    // a note after the name, such as "(optional)", is not part of it
    let row = find(label).or_else(|| find(label.split_once(" (")?.0))?;
    Some(row.2[crate::l10n::current_lang().column()])
}

/// The controls of the stacking windows and of Settings whose text is in `seqtools`.
const LISTED: &[(&str, &[&str])] = &[
    (
        "stacking",
        &[
            "Method:",
            "Rejection:",
            "ESD Outliers:",
            "ESD Significance:",
            "Normalization:",
            "Weighting:",
            "Kernel:",
            "Feather blending:",
            "FWHM max:",
            "Background max:",
            "Roundness min:",
            "Stars min:",
            "Drop frames outside the bounds",
            "32-bit output",
            "Normalize output to [0,1]",
            "Equalize RGB channels",
            "Maximize framing",
            "Create rejection maps",
            "Fast normalization",
            "Normalize on overlaps",
            "Debayer (CFA Images)",
            "Align on the comet",
        ],
    ),
    (
        "calibration",
        &[
            "Use Bias calibration",
            "Use Dark calibration",
            "Use Flat calibration",
            "Optimize dark scaling",
            "Equalize CFA",
            "Cosmetic correction:",
            "Hot sigma:",
            "Fix banding",
            "Fix bad lines",
            "Prefix:",
        ],
    ),
    (
        "registration",
        &["Detection Sigma:", "Min Stars:", "Max Stars:", "Allow Rotation", "High Precision (subpixel)", "Auto", "Set Reference"],
    ),
    (
        "planet",
        &[
            "Profile:",
            "Alignment:",
            "Engine:",
            "AP selection:",
            "Show Alignment Points",
            "Half box:",
            "Min structure:",
            "Min brightness:",
            "Min contrast:",
            "No normalization",
        ],
    ),
    (
        "settings",
        &[
            "Color profile:",
            "Convert profiles:",
            "Display stretch:",
            "Best frames:",
            "Threads (0 = all cores):",
            "Save format:",
            "Scripts folder:",
        ],
    ),
];

/// The rows of a window, for its help: the label in the language of the interface and the text.
pub(crate) fn rows_of(key: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    let column = crate::l10n::current_lang().column();
    let listed = LISTED.iter().filter(move |(w, _)| *w == key).flat_map(|(_, labels)| labels.iter());
    let listed = listed.filter_map(|l| Some((bare(crate::l10n::t(l)), crate::seqtools::tip_text(l)?)));
    crate::control_tips_data::ROWS
        .iter()
        .filter(move |r| r.0 != "*" && belongs(r.0, key))
        .map(move |r| (bare(crate::l10n::t(r.1)), r.2[column]))
        .chain(listed)
}

/// The labels a control may go by, the likeliest first: the text written on it, the label before it
/// in its row, the one just above it. A text further away belongs to another control.
pub(crate) fn labels_among(texts: &[(String, Rect)], control: Rect) -> Vec<String> {
    let letters = |t: &str| t.chars().any(char::is_alphabetic);
    let on = control.expand(1.0);
    let inside = texts.iter().rev().find(|(_, r)| on.contains(r.center())).map(|(t, _)| t.clone());
    let valued = inside.as_deref().is_none_or(|t| !letters(t));
    let mut left: Vec<&(String, Rect)> =
        texts.iter().filter(|(_, r)| control.y_range().contains(r.center().y) && r.max.x <= control.min.x + 2.0).collect();
    left.sort_by(|a, b| b.1.max.x.total_cmp(&a.1.max.x));
    let before = left.into_iter().map(|(t, _)| t).find(|t| letters(t)).filter(|t| valued || t.trim_end().ends_with(':'));
    let above = texts
        .iter()
        .filter(|(t, r)| {
            let gap = control.min.y - r.max.y;
            (-3.0..28.0).contains(&gap) && (r.min.x - control.min.x).abs() < 12.0 && t.trim_end().ends_with(':')
        })
        .map(|(t, _)| t)
        .next_back()
        .filter(|_| before.is_none());
    inside.into_iter().chain(before.cloned()).chain(above.cloned()).collect()
}

/// The texts painted so far on `layer` inside `window`.
fn texts_of(ctx: &egui::Context, layer: LayerId, window: Rect) -> Vec<(String, Rect)> {
    let mut texts = Vec::new();
    ctx.graphics(|g| {
        for clipped in g.get(layer).into_iter().flat_map(|list| list.all_entries()) {
            visit(&clipped.shape, &mut |text, at| {
                if !text.trim().is_empty() && window.contains(at.center()) && clipped.clip_rect.intersects(at) {
                    texts.push((text.to_string(), at));
                }
            });
        }
    });
    texts
}

fn visit(shape: &egui::Shape, found: &mut impl FnMut(&str, Rect)) {
    match shape {
        egui::Shape::Text(t) => found(t.galley.text(), t.visual_bounding_rect()),
        egui::Shape::Vec(all) => all.iter().for_each(|s| visit(s, found)),
        _ => {}
    }
}

impl AstroTApp {
    /// The text of the control under the pointer in the window `id`, if the control has not
    /// already shown one of its own.
    pub(crate) fn control_tip(&self, ui: &Ui, id: u64, window: Rect) {
        let ctx = ui.ctx();
        let Some(pointer) = ctx.input(|i| i.pointer.hover_pos()).filter(|p| window.contains(*p)) else { return };
        let layer = ui.layer_id();
        let control = ctx.viewport(|v| {
            if !v.this_pass.tooltips.widget_tooltips.is_empty() {
                return None;
            }
            let on = |w: &&egui::WidgetRect| w.sense.interactive() && w.interact_rect.contains(pointer);
            let small = |w: &&egui::WidgetRect| w.rect.height() < 32.0 && w.rect.width() < window.width() * 0.97;
            v.this_pass.widgets.get_layer(layer).filter(on).last().filter(small).map(|w| (w.id, w.rect))
        });
        let Some((widget, rect)) = control else { return };
        let Some(key) = self.state.window(id).map(|w| window_key(&w.kind)) else { return };
        let labels = labels_among(&texts_of(ctx, layer, window), rect);
        let params = self.session.engine.find(key).map_or(&[][..], |s| s.params);
        let of_param = |label: &String| {
            let p = params.iter().find(|p| !p.label.is_empty() && bare(crate::l10n::t(p.label)) == bare(label))?;
            crate::tooltips::for_param(key, p)
        };
        let of_row = |label: &String| {
            let known = LISTED.iter().find(|(w, _)| *w == key)?.1.iter().find(|l| bare(crate::l10n::t(l)) == bare(label))?;
            crate::seqtools::tip_text(known)
        };
        let find = |l: &String| lookup(key, l).or_else(|| of_row(l)).map(str::to_string).or_else(|| of_param(l));
        let text = labels.iter().find_map(find);
        if let (Some(text), Some(response)) = (text, ctx.read_response(widget)) {
            crate::tooltips::attach(response, &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_has_its_window_and_its_five_texts() {
        let engine = astrot_engine::Engine::new();
        let windows = [
            "combine",
            "stacking",
            "calibration",
            "registration",
            "planet",
            "scriptrunner",
            "scripts",
            "live",
            "bundles",
            "compare",
            "animation",
            "web",
            "batch",
            "nights",
            "sort",
            "light",
            "solar",
            "moving",
            "period",
            "pdf",
            "commands",
            "settings",
            "save",
        ];
        let mut seen = std::collections::BTreeSet::new();
        for (names, label, texts) in crate::control_tips_data::ROWS {
            for name in names.split('|') {
                assert!(windows.contains(&name) || engine.find(name).is_some(), "no window {name}");
                assert!(seen.insert((name, *label)), "{name}: {label} is there twice");
            }
            for (i, text) in texts.iter().enumerate() {
                assert!(text.ends_with('.') && !texts[..i].contains(text), "{names}: {text}");
            }
        }
        for label in LISTED.iter().flat_map(|(_, l)| l.iter()) {
            assert!(crate::seqtools::tip_text(label).is_some(), "{label} has no text");
        }
    }

    #[test]
    fn a_control_never_takes_the_text_of_its_neighbour() {
        let at = |x: f32, y: f32, w: f32| Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, 14.0));
        let texts = [
            ("Folder:", at(0.0, 0.0, 50.0)),
            ("night 1", at(70.0, 0.0, 60.0)),
            ("Browse...", at(160.0, 0.0, 60.0)),
            ("Mode:", at(0.0, 20.0, 40.0)),
        ]
        .map(|(t, r)| (t.to_string(), r));
        assert_eq!(labels_among(&texts, at(60.0, 0.0, 90.0)), ["night 1", "Folder:"]);
        assert_eq!(labels_among(&texts, at(155.0, 0.0, 70.0)), ["Browse..."]);
        assert_eq!(labels_among(&texts, at(0.0, 38.0, 90.0)), ["Mode:"]);
    }
}
