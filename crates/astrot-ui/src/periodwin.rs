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

//! The Period Analysis window: the light curves of one night or more, their periodogram and the curve
//! folded on the period. The work is done by `light_period`.

use crate::qt::QuietScroll;
use std::path::PathBuf;

use astrot_engine::period::Folded;
use astrot_engine::timeseries::axis_step;
use egui::{Color32, Pos2, Rect, RichText, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending};
use crate::l10n::t;
use crate::qt;
use crate::seqtools::{field, progress_column, q};
use crate::state::WindowKind;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeriodForm {
    pub files: Vec<String>,
    /// Shortest and longest period in days; 0: from the points.
    pub from: f64,
    pub to: f64,
    pub harmonics: f64,
    /// The nights brought to one level; as the curves need until it is chosen.
    pub align: Option<bool>,
    /// The folded curve instead of the periodogram.
    pub fold: bool,
    pub folded: Option<Folded>,
    pub log: Vec<String>,
}

impl Default for PeriodForm {
    fn default() -> Self {
        Self { files: Vec::new(), from: 0.0, to: 0.0, harmonics: 2.0, align: None, fold: true, folded: None, log: Vec::new() }
    }
}

const NIGHTS: [Color32; 8] = [
    Color32::from_rgb(0x4a, 0x9e, 0xff),
    Color32::from_rgb(0xff, 0x9f, 0x40),
    Color32::from_rgb(0x50, 0xd8, 0x90),
    Color32::from_rgb(0xff, 0x6a, 0x8a),
    Color32::from_rgb(0xe8, 0xd0, 0x4a),
    Color32::from_rgb(0xb0, 0x8a, 0xff),
    Color32::from_rgb(0x40, 0xd0, 0xd8),
    Color32::from_rgb(0xc8, 0xc8, 0xc8),
];

impl PeriodForm {
    /// The command; with `period` the curves are only folded on it, with `out` the files are written.
    fn line(&self, period: Option<f64>, out: Option<&str>) -> String {
        let mut line = "light_period".to_string();
        for f in &self.files {
            line += &format!(" {}", q(f));
        }
        for (key, v) in [("from", self.from), ("to", self.to)] {
            if v > 0.0 {
                line += &format!(" -{key}={v}");
            }
        }
        line += &format!(" -harmonics={}", self.harmonics as usize);
        match self.align {
            Some(true) => line += " -align",
            Some(false) => line += " -noalign",
            None => {}
        }
        if let Some(p) = period {
            line += &format!(" -period={p:.9}");
        }
        if let Some(o) = out {
            line += &format!(" {}", q(&format!("-out={o}")));
        }
        line
    }

    fn add(&mut self, files: impl IntoIterator<Item = String>) {
        for f in files {
            if !self.files.contains(&f) {
                self.files.push(f);
                self.folded = None;
            }
        }
    }
}

enum Ask {
    Add,
    Find,
    Fold(f64),
    Save,
}

impl AstroTApp {
    /// Opens the window, with the curve just measured when there is one.
    pub(crate) fn open_period(&mut self, curve: Option<PathBuf>) -> u64 {
        let id = match self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Period(_))).map(|w| w.id) {
            Some(id) => {
                self.state.activate(id);
                id
            }
            None => self.state.add_window("Period Analysis", WindowKind::Period(Box::default()), [1140.0, 680.0]),
        };
        if let (Some(f), Some(c)) = (self.period_form(id), curve) {
            f.add([c.display().to_string()]);
        }
        id
    }

    fn period_form(&mut self, id: u64) -> Option<&mut PeriodForm> {
        match self.state.window_mut(id).map(|w| &mut w.kind) {
            Some(WindowKind::Period(f)) => Some(f),
            _ => None,
        }
    }

    fn period_run(&mut self, id: u64, period: Option<f64>, out: Option<&str>) {
        if self.engine_busy() {
            self.session.log(crate::session::LogLevel::Warning, "Another command is running: wait for it to finish.");
            return;
        }
        let Some(f) = self.period_form(id) else { return };
        let line = f.line(period, out);
        f.log = vec![format!("> {line}")];
        self.session.engine.folded = None;
        self.run_lines_then(id, vec![line], move |app, out| {
            let found = app.session.engine.folded.take();
            let Some(f) = app.period_form(id) else { return };
            f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
            if found.is_some() {
                f.folded = found;
            }
        });
    }

    fn period_dialog(&mut self, id: u64) {
        if !self.native_dialogs || self.file_sheet.is_some() {
            return;
        }
        let last = self.period_form(id).and_then(|f| f.files.last().cloned()).unwrap_or_default();
        let start = std::path::Path::new(&last).parent().filter(|p| p.is_dir()).map(|p| p.display().to_string());
        let start = start.unwrap_or_else(|| self.session.engine.cwd.display().to_string());
        let shown = crate::filedlg::run(crate::state::BrowserMode::Pick, t("Select File"), &start, "");
        self.file_dialog(
            shown,
            Box::new(move |app, chosen| {
                if let Some(f) = app.period_form(id) {
                    f.add(chosen);
                }
            }),
        );
    }

    pub(crate) fn period_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(mut f) = self.period_form(id).map(|f| f.clone()) else { return };
        qt::style(ui);
        let running = self.runs_for(id);
        let all = ui.available_rect_before_wrap();
        let gap = ui.spacing().item_spacing.x + 4.0;
        let split = (all.right() - 430.0).max(all.left() + 300.0);
        let left = Rect::from_min_max(all.min, Pos2::new(split - gap, all.bottom()));
        let side = Rect::from_min_max(Pos2::new(split, all.top()), all.max);
        let mut ask = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| ask = self.period_view(ui, id, &mut f, running));
        ui.scope_builder(egui::UiBuilder::new().max_rect(side), |ui| {
            if let Some(a) = self.period_side(ui, id, &mut f, running) {
                ask = Some(a);
            }
        });
        ui.advance_cursor_after_rect(all);
        let (now, first) = (f.folded.as_ref().map(|s| s.period), f.files.first().cloned().unwrap_or_default());
        if let Some(form) = self.period_form(id) {
            *form = f;
        }
        match ask {
            Some(Ask::Add) => self.period_dialog(id),
            Some(Ask::Find) => self.period_run(id, None, None),
            Some(Ask::Fold(p)) => self.period_run(id, Some(p), None),
            Some(Ask::Save) => {
                let out = std::path::Path::new(&first).with_file_name("folded_curve").display().to_string();
                self.period_run(id, now, Some(&out));
            }
            None => {}
        }
    }

    fn period_view(&mut self, ui: &mut egui::Ui, id: u64, f: &mut PeriodForm, running: bool) -> Option<Ask> {
        let mut ask = None;
        qt::row(ui, |ui| {
            for (fold, text) in [(true, "Folded Curve"), (false, "Periodogram")] {
                let r = ui.add_enabled(f.folded.is_some(), egui::Button::selectable(f.fold == fold, t(text)));
                self.note_rect(&format!("window.{id}.view.{fold}"), r.rect);
                if r.clicked() {
                    f.fold = fold;
                }
            }
            if let Some(s) = &f.folded {
                ui.separator();
                qt::label(ui, "Period:");
                for (k, text, tip) in [
                    (0.5, "Half", "Folds the curves on half of the period"),
                    (
                        2.0,
                        "Double",
                        "Folds the curves on twice the period: a binary star with two equal eclipses and an asteroid, which shows two sides in a turn, are often found at half of the true one",
                    ),
                ] {
                    let r = ui.add_enabled(!running, egui::Button::new(t(text))).on_hover_text(t(tip));
                    self.note_rect(&format!("window.{id}.{}", text.to_lowercase()), r.rect);
                    if r.clicked() {
                        ask = Some(Ask::Fold(s.period * k));
                    }
                }
            }
        });
        let (area, resp) = ui.allocate_exact_size(ui.available_size().max(Vec2::splat(120.0)), egui::Sense::click());
        self.note_rect(&format!("window.{id}.canvas"), area);
        ui.painter().rect_filled(area, 4.0, qt::BASE);
        match &f.folded {
            None => {
                let text = "Add the curves of the star measured in the Light Curve window, one for each night or folder, or tables with the date, the magnitude and the error. The period is looked for by itself; a few nights apart give it with more precision than one long night.";
                let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink(12.0)));
                inside.add(egui::Label::new(t(text)).wrap());
            }
            Some(s) if f.fold => draw_folded(ui, area, &resp, s),
            Some(s) => {
                if let Some(p) = draw_spectrum(ui, area, &resp, s).filter(|_| !running) {
                    ask = Some(Ask::Fold(p));
                }
            }
        }
        ask
    }

    fn period_side(&mut self, ui: &mut egui::Ui, id: u64, f: &mut PeriodForm, running: bool) -> Option<Ask> {
        let mut ask = None;
        ui.add_enabled_ui(!running, |ui| {
            qt::group(ui, "Light Curves", |ui| {
                const ROWS: f32 = 5.0;
                let row = qt::ROW_H + ui.spacing().item_spacing.y;
                let mut gone = None;
                let height = ROWS * row;
                egui::ScrollArea::vertical().id_salt(("period.files", id)).max_height(height).min_scrolled_height(height).auto_shrink([false, false]).aside(
                    ui,
                    |ui| {
                        if f.files.is_empty() {
                            qt::note(ui, "light_curve.csv from the Light Curve window, or another table with its dates in the first column.");
                        }
                        for (i, file) in f.files.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui.button("\u{d7}").on_hover_text(t("Leave this curve out")).clicked() {
                                    gone = Some(i);
                                }
                                qt::name_label(ui, file);
                            });
                        }
                    },
                );
                if let Some(i) = gone {
                    f.files.remove(i);
                    f.folded = None;
                }
                let r = ui.button(t("Add a Curve..."));
                self.note_rect(&format!("window.{id}.add"), r.rect);
                if r.clicked() {
                    ask = Some(Ask::Add);
                }
            });
            qt::group(ui, "Search", |ui| {
                let labels = ["Shortest period:", "Longest period:", "Waves in a period:"];
                let w = labels.iter().map(|l| qt::text_width(ui, t(l))).fold(0.0, f32::max).ceil() + 8.0;
                let days = format!(" {}", t("days"));
                let range = f.folded.as_ref().map(|s| s.range);
                for (label, v, own) in [("Shortest period:", &mut f.from, range.map(|r| r.0)), ("Longest period:", &mut f.to, range.map(|r| r.1))] {
                    field(ui, w, label, |ui| {
                        qt::spin_suffix(ui, v, (0.0, 1000.0, 4, 0.01), 140.0, &days).on_hover_text(t("0 takes it from the points"));
                        if let Some(o) = own {
                            qt::name_label(ui, &format!("{} {o:.4}", t("In use:")));
                        }
                    });
                }
                field(ui, w, "Waves in a period:", |ui| {
                    let r = qt::spin(ui, &mut f.harmonics, 1.0, 8.0, 0, 1.0, 80.0);
                    r.on_hover_text(t("How sharp the shape of the curve can be: 1 a plain wave, 2 most of the stars and the asteroids, 4 or more the narrow eclipses"));
                });
                let mut align = f.align.or(f.folded.as_ref().map(|s| s.aligned)).unwrap_or(false);
                let r = qt::check(ui, &mut align, "Bring the nights to one level");
                self.note_rect(&format!("window.{id}.align"), r.rect);
                if r.on_hover_text(t("For nights measured with other comparison stars, whose magnitudes do not start from the same zero. Not for a star that changes slowly from night to night")).changed() {
                    f.align = Some(align);
                }
            });
            if let Some(s) = &f.folded {
                qt::group(ui, "Period", |ui| {
                    egui::Grid::new(("period.told", id)).num_columns(2).spacing(Vec2::new(14.0, 4.0)).show(ui, |ui| {
                        let time = if s.heliocentric { "HJD" } else { "JD" };
                        for (name, value) in [
                            ("Period:", format!("{:.6} \u{b1} {:.6} {}  ({:.4} h)", s.period, s.error, t("days"), s.period * 24.0)),
                            ("Minimum light:", format!("{time} {:.5}", s.epoch)),
                            ("Amplitude:", format!("{:.3} mag", s.amplitude)),
                            ("Chance of error:", if s.chance < 1e-4 { "< 0.01 %".to_string() } else { format!("{:.2} %", 100.0 * s.chance) }),
                        ] {
                            ui.label(t(name));
                            ui.label(RichText::new(value).strong());
                            ui.end_row();
                        }
                    });
                });
            }
        });
        let bar = self.run_bar(id, if f.folded.is_some() { 1.0 } else { 0.0 });
        progress_column(
            ui,
            ("period", id),
            &f.log,
            |ui| {
                ui.add(bar);
            },
            |ui| {
                let mut act = |text: &str, main: bool, on: bool, key: &str, what: Ask| {
                    let mut button = egui::Button::new(RichText::new(t(text)).color(Color32::WHITE)).min_size(egui::vec2(110.0, 0.0));
                    if main {
                        button = button.fill(qt::HIGHLIGHT);
                    }
                    let r = ui.add_enabled(on && !running, button);
                    self.note_rect(&format!("window.{id}.{key}"), r.rect);
                    if r.clicked() {
                        ask = Some(what);
                    }
                };
                act("Find the Period", true, !f.files.is_empty(), "find", Ask::Find);
                act("Save", false, f.folded.is_some(), "save", Ask::Save);
                if running {
                    self.stop_button(ui, &format!("window.{id}.stop"));
                } else if ui.button(t("Close")).clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            },
        );
        ask
    }
}

/// The marks and the numbers of the two axes of a plot; the value of `y` at its bottom comes first.
fn axes(painter: &egui::Painter, plot: Rect, (x0, x1): (f64, f64), (y0, y1): (f64, f64), below: &str, above: &str) {
    let (grid, ink) = (Stroke::new(1.0, Color32::from_gray(60)), Color32::from_gray(200));
    let font = egui::FontId::proportional(crate::theme::TEXT);
    let marks = |a: f64, b: f64, most: f32| -> Vec<(f64, String)> {
        let (low, high) = (a.min(b), a.max(b));
        let (step, decimals) = axis_step(high - low, f64::from(most).max(2.0));
        let first = (low / step - 1e-6).ceil() as i64;
        let last = (high / step + 1e-6).floor() as i64;
        (first..=last).map(|k| (k as f64 * step, format!("{:.decimals$}", k as f64 * step))).collect()
    };
    for (v, text) in marks(y0, y1, plot.height() / 60.0) {
        let y = plot.bottom() - ((v - y0) / (y1 - y0)) as f32 * plot.height();
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], grid);
        painter.text(Pos2::new(plot.left() - 6.0, y), egui::Align2::RIGHT_CENTER, text, font.clone(), ink);
    }
    for (v, text) in marks(x0, x1, plot.width() / 100.0) {
        let x = plot.left() + ((v - x0) / (x1 - x0)) as f32 * plot.width();
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], grid);
        painter.text(Pos2::new(x, plot.bottom() + 5.0), egui::Align2::CENTER_TOP, text, font.clone(), ink);
    }
    painter.rect_stroke(plot, 0.0, Stroke::new(1.0, Color32::from_gray(110)), egui::StrokeKind::Inside);
    painter.text(Pos2::new(plot.center().x, plot.bottom() + 40.0), egui::Align2::CENTER_BOTTOM, below, font.clone(), ink);
    painter.text(plot.left_top() - Vec2::new(60.0, 9.0), egui::Align2::LEFT_BOTTOM, above, font, ink);
}

fn plot_of(area: Rect) -> Rect {
    Rect::from_min_max(area.min + Vec2::new(70.0, 38.0), area.max - Vec2::new(18.0, 48.0))
}

/// Two turns of the folded curve, a colour for each night, with the wave.
fn draw_folded(ui: &egui::Ui, area: Rect, resp: &egui::Response, s: &Folded) {
    let (painter, plot) = (ui.painter_at(area), plot_of(area));
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for m in s.points.iter().map(|p| p.mag).chain(s.wave.iter().map(|w| w.1)) {
        (lo, hi) = (lo.min(m), hi.max(m));
    }
    let pad = ((hi - lo) * 0.06).max(0.001);
    let y = (hi + pad, lo - pad);
    axes(&painter, plot, (0.0, 2.0), y, t("Phase"), t("Magnitude"));
    let at = |phase: f64, mag: f64| {
        Pos2::new(plot.left() + (phase / 2.0) as f32 * plot.width(), plot.bottom() - ((mag - y.0) / (y.1 - y.0)) as f32 * plot.height())
    };
    let size = if s.points.len() > 600 { 1.8 } else { 2.8 };
    let mut near: Option<(f32, usize)> = None;
    for turn in [0.0, 1.0] {
        for (i, p) in s.points.iter().enumerate() {
            let c = NIGHTS[p.curve % NIGHTS.len()];
            let q = at(p.phase + turn, p.mag);
            if s.points.len() <= 600 && p.err > 0.0 {
                let ends = [at(p.phase + turn, p.mag - p.err), at(p.phase + turn, p.mag + p.err)];
                painter.line_segment(ends, Stroke::new(1.0, c.gamma_multiply(0.4)));
            }
            painter.circle_filled(q, size, c);
            if let Some(d) = resp.hover_pos().map(|h| h.distance(q)).filter(|d| *d < 12.0 && near.is_none_or(|n| *d < n.0)) {
                near = Some((d, i));
            }
        }
        let wave: Vec<Pos2> = s.wave.iter().map(|w| at(w.0 + turn, w.1)).collect();
        painter.add(egui::Shape::line(wave, Stroke::new(1.5, Color32::from_white_alpha(170))));
    }
    if let Some((_, i)) = near {
        let p = &s.points[i];
        let time = if s.heliocentric { "HJD" } else { "JD" };
        resp.clone().on_hover_text_at_pointer(format!(
            "{time} {:.5}\n{:.4} \u{b1} {:.4}\n{} {:.3}",
            p.jd,
            p.mag,
            p.err,
            t("Phase"),
            p.phase
        ));
    }
}

/// The power of every period, the best ones marked; the period of a click.
fn draw_spectrum(ui: &egui::Ui, area: Rect, resp: &egui::Response, s: &Folded) -> Option<f64> {
    let (painter, plot) = (ui.painter_at(area), plot_of(area));
    let (long, short) = (s.range.1.recip(), s.range.0.recip());
    let top = s.spectrum.iter().map(|p| p.1).fold(0.05, f64::max) * 1.08;
    axes(&painter, plot, (long, short), (0.0, top), t("Turns in a day"), t("Part of the variation explained"));
    let at = |period: f64, power: f64| {
        let x = (period.recip() - long) / (short - long);
        Pos2::new(plot.left() + x as f32 * plot.width(), plot.bottom() - (power / top) as f32 * plot.height())
    };
    let line: Vec<Pos2> = s.spectrum.iter().map(|p| at(p.0, p.1)).collect();
    painter.add(egui::Shape::line(line, Stroke::new(1.0, NIGHTS[0])));
    let now = at(s.period, 0.0).x;
    if plot.x_range().contains(now) {
        painter.line_segment([Pos2::new(now, plot.top()), Pos2::new(now, plot.bottom())], Stroke::new(1.0, Color32::from_white_alpha(120)));
    }
    let mut peak = None;
    for (period, power) in &s.peaks {
        let q = at(*period, *power);
        painter.circle_stroke(q, 5.0, Stroke::new(1.5, NIGHTS[1]));
        if resp.hover_pos().is_some_and(|h| h.distance(q) < 12.0) && peak.is_none() {
            peak = Some(*period);
            painter.circle_filled(q, 5.0, NIGHTS[1]);
        }
    }
    let hover = resp.hover_pos().filter(|h| plot.contains(*h))?;
    let under = (long + f64::from((hover.x - plot.left()) / plot.width()) * (short - long)).recip();
    let shown = peak.unwrap_or(under);
    resp.clone().on_hover_text_at_pointer(format!(
        "{:.5} {} ({:.3} h)\n{}",
        shown,
        t("days"),
        shown * 24.0,
        t("Click a peak to fold the curves on it")
    ));
    peak.filter(|_| resp.clicked())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_curves_are_folded_and_the_period_doubled() {
        let dir = std::env::temp_dir().join(format!("astrot_periodwin_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut text = String::from("jd,magnitude,error\n");
        for k in 0..90 {
            let jd = 2_461_000.3 + f64::from(k) * 0.003 + if k >= 45 { 1.0 } else { 0.0 };
            text += &format!("{jd:.5},{:.4},0.005\n", 11.0 + 0.2 * (std::f64::consts::TAU * jd / 0.09).sin());
        }
        let file = dir.join("curve.csv");
        std::fs::write(&file, text).unwrap();
        let mut app = AstroTApp::new();
        let id = app.open_period(Some(file.clone()));
        assert_eq!(app.open_period(Some(file)), id);
        let f = app.period_form(id).unwrap();
        assert_eq!(f.files.len(), 1, "a curve is there once");
        app.period_run(id, None, None);
        let s = app.period_form(id).unwrap().folded.clone().unwrap();
        assert!((s.period - 0.09).abs() < 1e-3 && !s.aligned && s.curves.len() == 2, "{s:?}");
        let out = dir.join("folded_curve").display().to_string();
        app.period_run(id, Some(s.period * 2.0), Some(&out));
        let f = app.period_form(id).unwrap();
        assert!((f.folded.as_ref().unwrap().period - 2.0 * s.period).abs() < 1e-8 && dir.join("folded_curve.png").is_file(), "{:?}", f.log);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
