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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The summary of an acquisition, shown when a stacking ends: frames, integration by filter and
//! by night, gain and temperature, as a text to copy.

use crate::qt::QuietScroll;
use std::path::PathBuf;

use astrot_engine::Acquisition;

use crate::app::{AstroTApp, Pending};
use crate::l10n::t;
use crate::state::WindowKind;

/// `5h 42m 00s`.
fn duration(seconds: f64) -> String {
    let s = seconds.round() as u64;
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s:02}s"),
        (h, m, s) => format!("{h}h {m:02}m {s:02}s"),
    }
}

/// `1h 30m`, without the parts that are zero.
fn short(seconds: f64) -> String {
    let m = (seconds / 60.0).round() as u64;
    match (m / 60, m % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// The text of the summary; `stacked`: the frames and the seconds the stack kept.
pub(crate) fn summary_text(a: &Acquisition, stacked: Option<(usize, f64)>) -> String {
    let mut out = Vec::new();
    let mut row = |label: &str, value: String| out.push(format!("{} {value}", t(label)));
    if !a.targets.is_empty() {
        row("Object:", a.targets.join(", "));
    }
    if !a.nights.is_empty() {
        row("Nights:", a.nights.iter().map(|n| n.0.as_str()).collect::<Vec<_>>().join(", "));
    }
    row("Frames:", a.frames.to_string());
    row("Total integration:", duration(a.seconds));
    if let Some((frames, seconds)) = stacked.filter(|s| s.0 != a.frames) {
        row("Frames stacked:", format!("{frames} ({})", duration(seconds)));
    }
    let frames = |n: usize| t(if n == 1 { "%1 frame" } else { "%1 frames" }).replace("%1", &n.to_string());
    out.push(String::new());
    out.push(t("By filter").to_string());
    for f in &a.filters {
        let name = if f.name.is_empty() { t("No filter") } else { &f.name };
        let subs: Vec<String> = f.exposures.iter().map(|(n, s)| format!("{n} x {s} s")).collect();
        let mut line = format!("  {name}: {}, {} ({})", frames(f.frames), duration(f.seconds), subs.join(" + "));
        if !f.gains.is_empty() {
            line += &format!(", {}: {}", t("Gain"), f.gains.join(", "));
        }
        if let Some((lo, hi)) = f.temperature {
            let degrees = if hi - lo < 1.0 { format!("{lo:.0} °C") } else { format!("{lo:.0} / {hi:.0} °C") };
            line += &format!(", {}: {degrees}", t("Sensor"));
        }
        out.push(line);
    }
    if a.nights.len() > 1 {
        out.push(String::new());
        out.push(t("By night").to_string());
        for (night, n, seconds) in &a.nights {
            out.push(format!("  {night}: {}, {}", frames(*n), duration(*seconds)));
        }
    }
    // With one filter the stack says how much of the time it kept.
    let kept = |f: &astrot_engine::FilterTotal| stacked.filter(|s| a.filters.len() == 1 && s.1 > 0.0).map_or(f.seconds, |s| s.1);
    let forecasts: Vec<String> = a
        .filters
        .iter()
        .filter_map(|f| {
            let steps: Vec<String> = astrot_engine::integration_forecast(kept(f))
                .into_iter()
                .map(|(more, less)| format!("+{} -{:.0}%", short(more), 100.0 * less))
                .collect();
            let name = if f.name.is_empty() { t("No filter") } else { &f.name };
            (!steps.is_empty()).then(|| format!("  {name}: {}", steps.join("   ")))
        })
        .collect();
    if !forecasts.is_empty() {
        out.push(String::new());
        out.push(t("Noise reduction if you go on (same sky and same exposures)").to_string());
        out.extend(forecasts);
    }
    if a.unread > 0 {
        out.push(String::new());
        out.push(t("Frames without a readable exposure: %1").replace("%1", &a.unread.to_string()));
    }
    out.join("\n")
}

impl AstroTApp {
    /// Opens the summary of `frames`, stacked into the file `result`.
    pub(crate) fn open_acquisition(&mut self, frames: &[PathBuf], result: &str) {
        if frames.is_empty() {
            return;
        }
        let kept = astrot_fits::read_metadata(result)
            .ok()
            .and_then(|(m, _, _)| Some((usize::try_from(m.get_i64("STACKCNT")?).ok()?, m.get_f64("LIVETIME")?)));
        let text = summary_text(&astrot_engine::acquisition_summary(frames), kept);
        // One summary at a time: the one of the last stack.
        if let Some(w) = self.state.windows.iter_mut().find(|w| matches!(w.kind, WindowKind::Acquisition { .. })) {
            let id = w.id;
            w.kind = WindowKind::Acquisition { text };
            self.state.activate(id);
        } else {
            self.state.add_window("Acquisition Summary", WindowKind::Acquisition { text }, [620.0, 420.0]);
        }
    }

    pub(crate) fn acquisition_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(WindowKind::Acquisition { text }) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        crate::qt::style(ui);
        let room = (ui.available_height() - crate::qt::ROW_H - 6.0 - 2.0 * ui.spacing().item_spacing.y).max(60.0);
        egui::Frame::NONE.fill(crate::qt::BASE).corner_radius(4).inner_margin(8).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(("acquisition", id)).max_height(room - 16.0).auto_shrink([false, false]).aside(ui, |ui| {
                // A text to select, not to edit.
                let mut shown = text.as_str();
                ui.add(
                    egui::TextEdit::multiline(&mut shown)
                        .frame(egui::Frame::NONE)
                        .desired_width(f32::INFINITY)
                        .font(egui::FontId::proportional(16.0)),
                );
            });
        });
        ui.add_space(6.0);
        crate::qt::row(ui, |ui| {
            let copy = crate::qt::button(ui, "Copy", false);
            self.note_rect(&format!("window.{id}.copy"), copy.rect);
            if copy.clicked() {
                ui.ctx().copy_text(text.clone());
            }
            crate::qt::right(ui, |ui| {
                if crate::qt::button(ui, "Close", false).clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_engine::FilterTotal;

    #[test]
    fn the_summary_lists_filters_and_nights() {
        let a = Acquisition {
            targets: vec!["M 42".into()],
            frames: 3,
            seconds: 660.0,
            filters: vec![FilterTotal {
                name: "Ha".into(),
                frames: 3,
                seconds: 660.0,
                exposures: vec![(2, 300.0), (1, 60.0)],
                gains: vec!["100".into()],
                temperature: Some((-10.1, -9.5)),
            }],
            nights: vec![("2026-01-10".into(), 2, 600.0), ("2026-01-11".into(), 1, 60.0)],
            unread: 0,
        };
        let text = summary_text(&a, Some((2, 600.0)));
        // The labels follow the language in use.
        for part in
            ["M 42", "11m 00s", "2 (10m 00s)", "(2 x 300 s + 1 x 60 s)", ": 100, ", " -10 °C", "  2026-01-11: 1 ", "+2m -9%", "+10m "]
        {
            assert!(text.contains(part), "{part:?} in\n{text}");
        }
        assert_eq!(duration(20520.0), "5h 42m 00s");
    }
}
