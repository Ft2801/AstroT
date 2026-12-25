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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The tool windows of the reference, one layout per dialog (`src/dialogs/*.cpp`): the same rows, groups,
//! labels, ranges, defaults and buttons, bound to the parameters of the engine command. The
//! parameters a dialog of the reference does not show (the options the engine takes from the engine and
//! reference versions of the tool) follow the reference layout, before the buttons.

use astrot_engine::{Param, ParamKind};
use egui::Ui;
use serde_json::{Value, json};

use crate::qt::{self, QuietScroll};

/// One element of the button row of a dialog (`QHBoxLayout` of push buttons and stretches).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Btn {
    Reset,
    Cancel,
    Close,
    /// `Apply`; `true` when it is the default button of the dialog.
    Apply(bool),
    /// `addStretch()`.
    Stretch,
    /// The Preview checkbox of the window.
    PreviewCheck,
    /// A "Preview" push button that turns the preview on.
    PreviewButton,
    /// The checkbox of a boolean parameter (text, key).
    Check(&'static str, &'static str),
    /// `setFixedWidth` of the push buttons of the row.
    Width(f32),
    /// The button that runs the tool when the dialog names it otherwise ("Extract", "Align").
    Run(&'static str),
    /// A button that runs a console line of its own (label, line): "Clear Cache".
    Exec(&'static str, &'static str),
    /// `Apply` with the green face of `GHSDialog` (`#3a7d44`).
    ApplyGreen,
    /// A run button that takes the width the other buttons leave (`QSizePolicy::Expanding`).
    RunWide(&'static str),
    /// A button of the dialog itself (label, action): "Clear Selections".
    Action(&'static str, &'static str),
    /// A run button with a bold label (the Apply of `SPCCDialog`, whose only step it is).
    RunBold(&'static str),
    /// A button enabled only while the tool runs, which AstroT cannot stop: the reference's Cancel of
    /// the long calibrations, drawn disabled.
    Idle(&'static str),
}

/// What the buttons asked for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clicked {
    pub apply: bool,
    pub close: bool,
    /// The Cancel button of a window whose command is running.
    pub stop: bool,
    pub reset: bool,
    /// Where the buttons are (the names of the control protocol and of the tests).
    pub rects: Vec<(&'static str, egui::Rect)>,
    /// The console line of an [`Btn::Exec`] button that was clicked.
    pub exec: Option<&'static str>,
    /// The action of an [`Btn::Action`] button that was clicked.
    pub action: Option<&'static str>,
}

/// The parameters of one window while its layout draws: reads and writes the values, remembers
/// which keys the reference layout showed, and draws the remaining ones after it.
#[derive(Debug)]
pub struct Form<'a> {
    pub values: &'a mut Value,
    pub params: &'static [Param],
    pub shown: Vec<&'static str>,
    pub changed: bool,
    pub id: u64,
    /// Canonical command name; used with the parameter key for field-specific help lookup.
    pub command: String,
    /// The Preview checkbox of the window.
    pub preview: bool,
    /// Where the layout put its Preview checkbox.
    pub preview_rect: Option<egui::Rect>,
    /// The key of a file field whose Browse... button was clicked.
    pub pick: Option<&'static str>,
    /// A console line a button of the layout asked to run.
    pub exec: Option<&'static str>,
    /// Named areas of the layout (`window.<id>.<name>` for the control protocol and the tests).
    pub notes: Vec<(&'static str, egui::Rect)>,
    /// An action of the dialog that needs the image ("auto_stretch").
    pub action: Option<&'static str>,
    /// The argument of the action (the object name of "simbad").
    pub arg: Option<String>,
    /// Lines the dialog adds to its log.
    pub log: Vec<String>,
    /// The buttons the layout drew inside its own rows (a column of the dialog).
    pub inner_clicked: Option<Clicked>,
    /// Ranges of the dialog that differ from the engine's (key, min, max, step).
    pub ranges: Vec<(&'static str, f64, f64, f64)>,
    /// Decimals of the dialog that differ from the engine's (`QDoubleSpinBox::setDecimals`).
    pub decimals: Vec<(&'static str, usize)>,
    /// Names of the buttons of the row that are greyed out.
    pub disabled: Vec<&'static str>,
    /// The command of the window is running: its Cancel button stops it.
    pub running: bool,
}

impl<'a> Form<'a> {
    pub fn new(id: u64, command: &str, values: &'a mut Value, params: &'static [Param]) -> Self {
        Self {
            values,
            params,
            shown: Vec::new(),
            changed: false,
            id,
            command: command.to_owned(),
            preview: false,
            preview_rect: None,
            pick: None,
            exec: None,
            notes: Vec::new(),
            action: None,
            arg: None,
            log: Vec::new(),
            inner_clicked: None,
            ranges: Vec::new(),
            decimals: Vec::new(),
            disabled: Vec::new(),
            running: false,
        }
    }

    fn spec(&self, key: &str) -> Option<&'static Param> {
        self.params.iter().find(|p| p.key == key)
    }

    fn with_tooltip(&self, response: egui::Response, key: &str) -> egui::Response {
        match self.spec(key).and_then(|p| crate::tooltips::for_param(&self.command, p)) {
            Some(text) => crate::tooltips::attach(response, &text),
            None => response,
        }
    }

    pub(crate) fn mark(&mut self, key: &'static str) {
        if !self.shown.contains(&key) {
            self.shown.push(key);
        }
    }

    pub fn f(&self, key: &str) -> f64 {
        let default = match self.spec(key).map(|p| p.kind) {
            Some(ParamKind::Float { default, .. }) => default,
            Some(ParamKind::Int { default, .. }) => default as f64,
            Some(ParamKind::IntChoice { default, .. }) => default as f64,
            _ => 0.0,
        };
        self.values.get(key).and_then(Value::as_f64).unwrap_or(default)
    }

    pub fn b(&self, key: &str) -> bool {
        let default = matches!(self.spec(key).map(|p| p.kind), Some(ParamKind::Bool { default: true }));
        self.values.get(key).and_then(Value::as_bool).unwrap_or(default)
    }

    pub fn s(&self, key: &str) -> String {
        let default = match self.spec(key).map(|p| p.kind) {
            Some(ParamKind::Choice { default, .. }) | Some(ParamKind::Text { default, .. }) => default.to_string(),
            _ => String::new(),
        };
        self.values.get(key).and_then(Value::as_str).map(str::to_string).unwrap_or(default)
    }

    pub fn set(&mut self, key: &str, v: Value) {
        if self.values.get(key) != Some(&v) {
            if let Some(map) = self.values.as_object_mut() {
                map.insert(key.to_string(), v);
            }
            self.changed = true;
        }
    }

    /// The range, decimals and step of a numeric parameter: the engine's own, unless the dialog
    /// gives its own decimals and step.
    fn numeric(&self, key: &str) -> (f64, f64, usize, f64, bool) {
        let (min, max, decimals, step, int) = self.numeric_spec(key);
        let decimals = self.decimals.iter().find(|d| d.0 == key).map_or(decimals, |d| d.1);
        (min, max, decimals, step, int)
    }

    fn numeric_spec(&self, key: &str) -> (f64, f64, usize, f64, bool) {
        if let Some((_, min, max, step)) = self.ranges.iter().find(|r| r.0 == key) {
            let int = matches!(self.spec(key).map(|p| p.kind), Some(ParamKind::Int { .. }));
            let decimals = match self.spec(key).map(|p| p.kind) {
                Some(ParamKind::Float { decimals, .. }) => decimals as usize,
                _ => 0,
            };
            return (*min, *max, decimals, *step, int);
        }
        match self.spec(key).map(|p| p.kind) {
            Some(ParamKind::Float { min, max, step, decimals, .. }) => (min, max, decimals as usize, step, false),
            Some(ParamKind::Int { min, max, .. }) => (min as f64, max as f64, 0, 1.0, true),
            _ => (0.0, 1.0, 2, 0.01, false),
        }
    }

    fn store_number(&mut self, key: &str, v: f64, int: bool) {
        self.set(key, if int { json!(v.round() as i64) } else { json!(v) });
    }

    /// The spin box of `key` (`QDoubleSpinBox` / `QSpinBox`), `width` px wide.
    pub fn spin(&mut self, ui: &mut Ui, key: &'static str, width: f32) {
        self.mark(key);
        let (min, max, decimals, step, int) = self.numeric(key);
        let mut v = self.f(key);
        let response = qt::spin(ui, &mut v, min, max, decimals, step, width);
        let response = self.with_tooltip(response, key);
        if response.changed() {
            self.store_number(key, v, int);
        }
    }

    /// The slider of `key` over the full width (`QSlider` under its row).
    pub fn slider(&mut self, ui: &mut Ui, key: &'static str) {
        self.mark(key);
        let (min, max, _, _, int) = self.numeric(key);
        let mut v = self.f(key);
        let response = qt::slider(ui, &mut v, min, max);
        let response = self.with_tooltip(response, key);
        if response.changed() {
            self.store_number(key, v, int);
        }
    }

    /// `QHBoxLayout { QLabel, addStretch, spin }`.
    pub fn label_spin(&mut self, ui: &mut Ui, label: &str, key: &'static str) {
        qt::row(ui, |ui| {
            qt::label(ui, label);
            qt::right(ui, |ui| self.spin(ui, key, 90.0));
        });
    }

    /// `QHBoxLayout { QLabel, QSlider, spin }`: the slider takes the room between them.
    pub fn label_slider_spin(&mut self, ui: &mut Ui, label: &str, key: &'static str) {
        qt::row(ui, |ui| {
            qt::label(ui, label);
            qt::right(ui, |ui| {
                self.spin(ui, key, 70.0);
                self.slider(ui, key);
            });
        });
    }

    /// `QCheckBox` bound to `key`.
    pub fn check(&mut self, ui: &mut Ui, text: &str, key: &'static str) {
        self.mark(key);
        let mut v = self.b(key);
        let response = qt::check(ui, &mut v, text);
        let response = self.with_tooltip(response, key);
        if response.changed() {
            self.set(key, json!(v));
        }
    }

    /// The `QComboBox` of a choice parameter, with the labels of the dialog when it gives them.
    pub fn combo(&mut self, ui: &mut Ui, key: &'static str, labels: Option<&[(&str, &str)]>, width: f32) {
        self.mark(key);
        let options: Vec<(String, String)> = match (labels, self.spec(key).map(|p| p.kind)) {
            (Some(l), _) => crate::parx::map_collect(l, |(v, t)| (v.to_string(), t.to_string())),
            (None, Some(ParamKind::Choice { options, .. })) => crate::parx::map_collect(options, |(v, t)| (v.to_string(), t.to_string())),
            (None, Some(ParamKind::IntChoice { options, .. })) => {
                crate::parx::map_collect(options, |(v, t)| (v.to_string(), t.to_string()))
            }
            _ => Vec::new(),
        };
        let int = matches!(self.spec(key).map(|p| p.kind), Some(ParamKind::IntChoice { .. }));
        let mut current = if int { (self.f(key) as i64).to_string() } else { self.s(key) };
        let (selected, response) = qt::combo_with_response(ui, ("tstar.combo", self.id, key), &mut current, &options, width);
        self.with_tooltip(response, key);
        if selected {
            let v = if int { json!(current.parse::<i64>().unwrap_or(0)) } else { json!(current) };
            self.set(key, v);
        }
    }

    /// `QHBoxLayout { QLabel, combo }`; with `stretch` the combo goes to the right edge.
    pub fn label_combo(&mut self, ui: &mut Ui, label: &str, key: &'static str, labels: Option<&[(&str, &str)]>, stretch: bool) {
        qt::row(ui, |ui| {
            qt::label(ui, label);
            if stretch {
                qt::right(ui, |ui| self.combo(ui, key, labels, 160.0));
            } else {
                let w = ui.available_width();
                self.combo(ui, key, labels, w - 8.0);
            }
        });
    }

    /// The `Preview` checkbox of the dialog.
    pub fn preview_check(&mut self, ui: &mut Ui) {
        let r = qt::check(ui, &mut self.preview, "Preview");
        self.preview_rect = Some(r.rect);
        self.changed |= r.changed();
    }

    /// A `QLabel` showing the value of `key` ("Stretch Amount: 5.00").
    pub fn value_label(&self, ui: &mut Ui, text: &str, key: &str, decimals: usize) {
        qt::label(ui, &format!("{} {:.*}", crate::l10n::t(text), decimals, self.f(key)));
    }

    /// The parameters the reference layout did not show.
    pub fn rest(&self) -> Vec<&'static Param> {
        self.params.iter().filter(|p| !self.shown.contains(&p.key)).collect()
    }
}

impl Form<'_> {
    /// The button row of a dialog, laid out as its `QHBoxLayout`: without a stretch the push
    /// buttons share the width of the row (a `QPushButton` grows), with stretches they keep
    /// their size and the stretches share the room left. The row may also hold the Preview box,
    /// a checkbox of a parameter and a Preview push button.
    pub fn buttons(&mut self, ui: &mut Ui, row: &[Btn], apply_enabled: bool) -> Clicked {
        let mut c = Clicked::default();
        let is_button = |b: &Btn| {
            matches!(
                b,
                Btn::Reset
                    | Btn::Cancel
                    | Btn::Close
                    | Btn::Apply(_)
                    | Btn::ApplyGreen
                    | Btn::Run(_)
                    | Btn::RunWide(_)
                    | Btn::RunBold(_)
                    | Btn::Idle(_)
                    | Btn::Exec(..)
                    | Btn::Action(..)
                    | Btn::PreviewButton
            )
        };
        let stretches = row.iter().filter(|b| **b == Btn::Stretch).count();
        let n_buttons = row.iter().filter(|b| is_button(b)).count().max(1) as f32;
        let fixed = row.iter().find_map(|b| if let Btn::Width(w) = b { Some(*w) } else { None });
        qt::row(ui, |ui| {
            // Measure the widths of the elements that are not stretches, then share the rest.
            // The row ends on the visible edge of the window (its clip less the margin of the
            // content), even when a wide row above has stretched the room of the layout.
            let avail = ui.available_width().min(ui.clip_rect().right() - 8.0 - ui.cursor().min.x).max(60.0);
            // A push button is its text plus the padding of the style on both sides.
            let pad = 2.0 * ui.spacing().button_padding.x;
            // The font the buttons draw their text with, so the widths add up to the row.
            let font = egui::TextStyle::Button.resolve(ui.style());
            let painter = ui.painter().clone();
            let text_w = |t: &str| painter.layout_no_wrap(crate::l10n::t(t).to_string(), font.clone(), egui::Color32::WHITE).size().x;
            let others: f32 = row
                .iter()
                .map(|b| match b {
                    Btn::PreviewCheck => text_w("Preview") + 24.0,
                    Btn::Check(t, _) => text_w(t) + 24.0,
                    _ => 0.0,
                })
                .sum();
            let items = row.iter().filter(|b| !matches!(b, Btn::Stretch | Btn::Width(_))).count() as f32;
            let spacing = qt::SPACING * (items - 1.0).max(0.0);
            let btn_w = match fixed {
                Some(w) => w,
                None if stretches == 0 => ((avail - others - spacing) / n_buttons).max(60.0),
                None => 75.0,
            };
            let used = btn_w * if row.iter().any(is_button) { n_buttons } else { 0.0 } + others + spacing;
            // The expanding button takes what the fixed ones leave.
            let n_wide = row.iter().filter(|b| matches!(b, Btn::RunWide(_))).count() as f32;
            let btn_w = if n_wide > 0.0 { fixed.unwrap_or(75.0) } else { btn_w };
            let wide_w = if n_wide > 0.0 { ((avail - others - spacing - btn_w * (n_buttons - n_wide)) / n_wide).max(75.0) } else { btn_w };
            let label_of = |b: &Btn| -> Option<&'static str> {
                match b {
                    Btn::Reset => Some("Reset"),
                    Btn::Cancel => Some("Cancel"),
                    Btn::Close => Some("Close"),
                    Btn::Apply(_) | Btn::ApplyGreen => Some("Apply"),
                    Btn::PreviewButton => Some("Preview"),
                    Btn::Run(t) | Btn::RunWide(t) | Btn::RunBold(t) | Btn::Idle(t) | Btn::Exec(t, _) | Btn::Action(t, _) => Some(t),
                    _ => None,
                }
            };
            // A button with a longer text than the common width takes what its text needs.
            let label_w = |b: &Btn| match b {
                Btn::RunWide(_) => 0.0,
                _ => label_of(b).map_or(0.0, |t| (text_w(t) + pad - btn_w).max(0.0)),
            };
            let used = used + row.iter().map(label_w).sum::<f32>();
            let gap = if stretches > 0 { ((avail - used) / stretches as f32 - qt::SPACING).max(0.0) } else { 0.0 };
            // Without a stretch the push buttons share the row as a `QHBoxLayout` shares it: each one
            // its size hint, plus an equal part of what is left.
            let shared = stretches == 0 && fixed.is_none() && n_wide == 0.0;
            let hints: f32 = row.iter().filter_map(label_of).map(|t| text_w(t) + pad).sum();
            let share_extra = ((avail - others - spacing - hints) / n_buttons).max(0.0);
            for b in row {
                let (name, text, _default) = match b {
                    Btn::Stretch => {
                        ui.add_space(gap);
                        continue;
                    }
                    Btn::Width(_) => continue,
                    Btn::PreviewCheck => {
                        self.preview_check(ui);
                        continue;
                    }
                    Btn::Check(t, key) => {
                        self.check(ui, t, key);
                        continue;
                    }
                    Btn::PreviewButton => ("previewbtn", "Preview", false),
                    Btn::Reset => ("reset", "Reset", false),
                    Btn::Cancel => ("cancel", "Cancel", false),
                    Btn::Close => ("cancel", "Close", false),
                    Btn::Apply(d) => ("apply", "Apply", *d),
                    Btn::Run(t) | Btn::RunWide(t) | Btn::RunBold(t) => ("apply", *t, false),
                    Btn::Idle(t) => ("idle", *t, false),
                    Btn::ApplyGreen => ("apply", "Apply", false),
                    Btn::Exec(t, _) => ("exec", *t, false),
                    Btn::Action(t, a) => (*a, *t, false),
                };
                let enabled = !self.disabled.contains(&name)
                    && (!matches!(b, Btn::Apply(_) | Btn::ApplyGreen | Btn::Run(_) | Btn::RunWide(_) | Btn::RunBold(_)) || apply_enabled)
                    && (!matches!(b, Btn::Idle(_)) || (self.running && !astrot_core::stop::requested()));
                let w = if matches!(b, Btn::RunWide(_)) { wide_w } else { btn_w };
                let w = if shared { text_w(text) + pad + share_extra } else { w.max(text_w(text) + pad) };
                let label = egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE);
                let label = if matches!(b, Btn::RunBold(_)) { label.strong() } else { label };
                let button = egui::Button::new(label).min_size(egui::vec2(w, qt::ROW_H));
                let r = ui.add_enabled(enabled, button);
                match b {
                    Btn::Reset => c.reset = r.clicked(),
                    Btn::Idle(_) => c.stop = r.clicked(),
                    Btn::Cancel if self.running => c.stop = r.clicked(),
                    Btn::Cancel | Btn::Close => c.close = r.clicked(),
                    Btn::Apply(_) | Btn::ApplyGreen | Btn::Run(_) | Btn::RunWide(_) | Btn::RunBold(_) => c.apply = r.clicked(),
                    Btn::Exec(_, line) if r.clicked() => c.exec = Some(line),
                    Btn::Action(_, a) if r.clicked() => c.action = Some(a),
                    Btn::PreviewButton if r.clicked() => {
                        self.preview = true;
                        self.changed = true;
                    }
                    _ => {}
                }
                c.rects.push((name, r.rect));
            }
        });
        c
    }

    /// The width of the label column of a `QFormLayout` holding `labels`.
    pub fn form_width(ui: &Ui, labels: &[&str]) -> f32 {
        let font = egui::FontId::proportional(13.0);
        labels
            .iter()
            .map(|l| ui.painter().layout_no_wrap(crate::l10n::t(l).to_string(), font.clone(), egui::Color32::WHITE).size().x)
            .fold(0.0, f32::max)
            + qt::SPACING
    }

    /// A row of a `QFormLayout`: the label in the label column, then `field`.
    pub fn form_row(&mut self, ui: &mut Ui, label_w: f32, label: &str, field: impl FnOnce(&mut Self, &mut Ui)) {
        qt::row(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(label_w, qt::ROW_H), egui::Sense::hover());
            // translated once: the column was measured on this text
            let label = crate::l10n::t(label);
            ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(13.0), egui::Color32::WHITE);
            field(self, ui);
        });
    }

    /// `addRow(label, spin)` of a `QFormLayout` (the spin box keeps its size hint).
    pub fn form_spin(&mut self, ui: &mut Ui, label_w: f32, label: &str, key: &'static str) {
        self.form_row(ui, label_w, label, |f, ui| f.spin(ui, key, 90.0));
    }

    /// Two numbers on one row, each in a half of the width: `label_w` is the wider label of both
    /// columns.
    pub fn form_pair(&mut self, ui: &mut Ui, label_w: f32, a: (&str, &'static str), b: (&str, &'static str)) {
        ui.columns(2, |cols| {
            self.form_spin(&mut cols[0], label_w, a.0, a.1);
            self.form_spin(&mut cols[1], label_w, b.0, b.1);
        });
    }

    /// `addRow(label, combo)` of a `QFormLayout` (the combo takes the field column).
    pub fn form_combo(&mut self, ui: &mut Ui, label_w: f32, label: &str, key: &'static str) {
        self.form_row(ui, label_w, label, |f, ui| {
            let w = ui.available_width();
            f.combo(ui, key, None, w - 8.0);
        });
    }

    /// A checkable `QGroupBox` bound to the boolean `key`: the box in the title turns the
    /// content on and off.
    pub fn group_check(&mut self, ui: &mut Ui, title: &str, key: &'static str, add: impl FnOnce(&mut Self, &mut Ui)) {
        self.mark(key);
        let mut on = self.b(key);
        ui.add_space(8.0);
        let frame = egui::Frame::NONE
            .stroke(egui::Stroke::new(1.0, qt::GROUP_FRAME))
            .corner_radius(egui::CornerRadius::same(3))
            .inner_margin(egui::Margin { left: 9, right: 9, top: 14, bottom: 9 });
        let out = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_enabled_ui(on, |ui| add(self, ui));
        });
        let r = out.response.rect;
        let title_rect = egui::Rect::from_min_size(
            egui::pos2(r.min.x + 6.0, r.min.y - 10.0),
            egui::vec2(ui.available_width().min(r.width() - 12.0), 20.0),
        );
        ui.painter().rect_filled(
            egui::Rect::from_min_size(title_rect.min, egui::vec2(Self::form_width(ui, &[title]) + 26.0, 20.0)),
            egui::CornerRadius::ZERO,
            qt::WINDOW,
        );
        // The title lives on the top line of the frame: a child ui, so the layout of the dialog
        // goes on below the group.
        let mut title_ui =
            ui.new_child(egui::UiBuilder::new().max_rect(title_rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let response = qt::check(&mut title_ui, &mut on, title);
        let response = self.with_tooltip(response, key);
        if response.changed() {
            self.set(key, json!(on));
        }
    }

    /// A row of a `QGridLayout` of sliders: the label column, the slider, then the value in a
    /// 40 px label (`format` turns the value into its text).
    pub fn grid_slider(&mut self, ui: &mut Ui, label_w: f32, label: &str, key: &'static str, format: fn(f64) -> String) {
        qt::row(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(label_w, qt::ROW_H), egui::Sense::hover());
            // translated once: the column was measured on this text
            let label = crate::l10n::t(label);
            ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(13.0), egui::Color32::WHITE);
            let text = format(self.f(key));
            // the value column is as wide as the longest value of the range ("360 deg"), so the
            // sliders of the rows stay aligned and no value is cut
            let (min, max, ..) = self.numeric(key);
            let font = egui::FontId::proportional(13.0);
            let width = |s: String| ui.painter().layout_no_wrap(s, font.clone(), egui::Color32::WHITE).size().x;
            let value_w = width(format(min)).max(width(format(max))).max(34.0) + 6.0;
            qt::right(ui, |ui| {
                let (vr, _) = ui.allocate_exact_size(egui::vec2(value_w, qt::ROW_H), egui::Sense::hover());
                ui.painter().text(
                    vr.left_center(),
                    egui::Align2::LEFT_CENTER,
                    text,
                    egui::FontId::proportional(13.0),
                    egui::Color32::WHITE,
                );
                self.slider(ui, key);
            });
        });
    }
}

/// The layout of a reference dialog: its rows, then its button row.
#[derive(Debug)]
pub struct Layout {
    /// Title of the sub-window (`setupToolSubwindow(..., title)`).
    pub title: &'static str,
    /// Size of the sub-window: the explicit `sub->resize`, or the DialogBase size plus the
    /// 6 x 36 px of the sub-window chrome.
    pub size: [f32; 2],
    /// The Preview box starts checked.
    pub preview: bool,
    pub body: fn(&mut Form, &mut Ui, &DialogCtx),
    pub buttons: &'static [Btn],
    /// The values the dialog of the reference opens on, where they differ from the defaults of the engine
    /// command (also what Reset restores).
    pub init: Option<fn(&mut Value)>,
    /// Rows under the buttons (`SPCCDialog`: the status line and the progress bar), with their
    /// height.
    pub footer: Option<(Body, f32)>,
}

/// The rows a layout draws.
pub type Body = fn(&mut Form, &mut Ui, &DialogCtx);

/// One entry of [`layout_for`].
type Entry = (&'static str, [f32; 2], bool, fn(&mut Form, &mut Ui, &DialogCtx), &'static [Btn]);

use Btn::{Apply, Cancel, Close, PreviewButton, PreviewCheck, Reset, Stretch, Width};

/// `Reset | stretch | Cancel | Apply (default)`.
const RESET_CANCEL_APPLY: &[Btn] = &[Reset, Stretch, Cancel, Apply(true)];
/// `stretch | Close | Apply`.
const CLOSE_APPLY: &[Btn] = &[Stretch, Close, Apply(false)];
/// `Close | Apply` sharing the row.
const CLOSE_APPLY_WIDE: &[Btn] = &[Close, Apply(false)];
/// `Cancel | Apply` sharing the row.
const CANCEL_APPLY_WIDE: &[Btn] = &[Cancel, Apply(false)];

/// What a layout may read besides its parameters.
#[derive(Debug)]
pub struct DialogCtx {
    /// The histogram panel of the GHS dialog (frame, ghost, curve, clipping counts).
    pub ghs: Option<crate::ghsdialog::PanelData>,
    /// Height the rows after the layout took in the last frame (the options of the engine and
    /// the buttons), for the layouts that fill the window.
    pub reserve: f32,
    /// Histogram of the target, per channel (the dialogs that draw one).
    pub hist: Option<std::sync::Arc<Vec<Vec<f32>>>>,
    /// The open views (id, title) and the target of the window.
    pub views: Vec<(u64, String)>,
    pub target: Option<u64>,
    /// The Bayer pattern of the target header (`DebayerDialog::detectPatternFromHeader`).
    pub bayer: Option<String>,
    /// Low and high clipped fractions of the preview, when the dialog shows them.
    pub clip: Option<(f64, f64)>,
    /// Size of the target image.
    pub image_size: Option<(usize, usize)>,
    /// Whether row 0 of the target is the top row (false for bottom-origin FITS frames).
    pub image_top_down: bool,
    /// The lists of the SPCC database, `None` when it is not installed.
    pub spcc: Option<std::sync::Arc<astrot_engine::SpccLists>>,
    /// What the last run of the window left (the dialogs that stay open after it).
    pub result: Option<ToolResult>,
    /// The tool of the window runs on the worker thread.
    pub running: bool,
    /// The window is the active one: the keys are for it.
    pub active: bool,
    /// The open images that carry a plate solution (WCS Mosaic Builder).
    pub wcs_views: Vec<(u64, String)>,
    /// The size of every open view (the status labels of the channel dialogs).
    pub view_dims: Vec<(u64, usize, usize, usize)>,
    /// The clock of the interface, in seconds (the timers of the dialogs).
    pub time: f64,
    /// The optics and the pointing of the header, for the Plate Solving dialog.
    pub hints: Option<SolveHints>,
    /// The open images in the order of `getImageRefsForPixelMath` (last activated first), at most
    /// ten: `I1`, `I2`, ...
    pub image_refs: Vec<String>,
    /// RA and Dec of the plate solution of the target (`CRVAL1`, `CRVAL2`), for the dialogs
    /// [`reads_wcs`] names.
    pub wcs_center: Option<[f64; 2]>,
    /// The name of the ICC profile the target carries (the Color Profile window).
    pub icc_name: Option<String>,
    /// The cards of the target header as (key, value, comment), for the Header Editor.
    pub header_cards: Vec<(String, String, String)>,
    /// AstroSpike: the stars over the threshold and all the stars detected, `None` while the
    /// detection thread runs.
    pub spike_count: Option<(usize, usize)>,
    /// A photometric calibration left the star colours its chart draws.
    pub pcc_chart: bool,
}

/// The outcome of the last run of a dialog that stays open after it.
#[derive(Clone, Debug, Default)]
pub struct ToolResult {
    /// The data of the engine outcome.
    pub data: Option<Value>,
    /// The status line.
    pub status: String,
    /// The log of the dialog (`QTextEdit` of `PlateSolvingDialog`).
    pub log: Vec<String>,
    /// Runs applied to the image since the window opened (what Reset takes back).
    pub applied: usize,
    /// What the last run depended on (the window re-runs when it changes).
    pub key: String,
}

/// The dialogs that keep their window open after a run, with their results.
pub fn stays_open(command: &str) -> bool {
    matches!(command, "pcc" | "spcc" | "platesolve" | "abe")
}

/// The stretch dialogs, which stay open after Apply for the next round, back on their neutral
/// values (the curve of the stretched image starts again from the identity).
pub fn iterative(command: &str) -> bool {
    matches!(command, "mtf" | "asinh" | "curves" | "star_stretch" | "stat_stretch")
}

/// The dialogs whose tool draws exclusion polygons on its image (`ImageViewer::setAbeMode`).
pub fn draws_exclusions(command: &str) -> bool {
    command == "abe"
}

/// The dialogs that list the SPCC database.
pub fn lists_spcc(command: &str) -> bool {
    command == "spcc"
}

/// The dialogs that report the plate solution of their image.
pub fn reads_wcs(command: &str) -> bool {
    matches!(command, "pcc")
}

/// The dialogs that draw the histogram of their image.
pub fn draws_histogram(command: &str) -> bool {
    matches!(command, "curves" | "mtf" | "veralux_curves")
}

/// The reference layout of `command`, when it has one.
pub fn layout_for(command: &str) -> Option<Layout> {
    let (title, size, preview, body, buttons): Entry = match command {
        "asinh" => ("ArcSinh Stretch", [420.0, 300.0], true, arcsinh, RESET_CANCEL_APPLY),
        "scnr" => ("SCNR", [356.0, 196.0], false, scnr, CLOSE_APPLY),
        "magenta_correction" => ("Magenta Correction", [386.0, 216.0], false, magenta, CLOSE_APPLY),
        "binning" => ("Image Binning", [206.0, 116.0], false, binning, CLOSE_APPLY_WIDE),
        "resample" => ("Image Upscale", [366.0, 156.0], false, upscale, CLOSE_APPLY_WIDE),
        "star_stretch" => ("Star Stretch", [456.0, 236.0], true, star_stretch, RESET_CANCEL_APPLY),
        "stat_stretch" => {
            ("Statistical Stretch", [500.0, 550.0], false, stat_stretch, &[Width(100.0), PreviewButton, Stretch, Cancel, Apply(true)])
        }
        "planet_wavelets" => ("Planetary Wavelets", [470.0, 680.0], false, planet_wavelets, RESET_CANCEL_APPLY),
        "wavelets" => ("Wavelets Processing", [470.0, 330.0], true, wavelets, &[PreviewCheck, Stretch, Reset, Cancel, Apply(false)]),
        "saturation" => ("Color Saturation", [546.0, 286.0], true, saturation, &[PreviewCheck, Stretch, Reset, Cancel, Apply(false)]),
        // The protection of shadows and highlights is a row of the body, so the window is as
        // narrow as the other color tools.
        "temperature_tint" => {
            ("Temperature & Tint", [480.0, 186.0], true, temperature_tint, &[PreviewCheck, Stretch, Reset, Cancel, Apply(false)])
        }
        // CropRotateDialog: DialogBase "Rotate & Crop Tool" 350 x 150, Close | Batch Crop | Apply.
        "crop_rotate" => {
            ("Rotate & Crop Tool", [356.0, 190.0], false, crop_rotate, &[Close, Btn::Action("Batch Crop", "batch_crop"), Apply(false)])
        }
        "background_neutralization" => ("Background Neutralization", [356.0, 136.0], false, background_neutralization, CANCEL_APPLY_WIDE),
        "extract_luminance" => ("Extract Luminance", [400.0, 350.0], false, extract_luminance, &[Stretch, Close, Btn::Run("Extract")]),
        "recombine_luminance" => ("Recombine Luminance", [450.0, 200.0], false, recombine_luminance, CLOSE_APPLY),
        "spcc" => (
            "Spectrophotometric Color Calibration",
            [600.0, 900.0],
            false,
            spcc,
            &[Close, Stretch, Reset, Btn::Idle("Cancel"), Btn::RunBold("Apply")],
        ),
        "platesolve" => ("Plate Solving", [406.0, 616.0], false, platesolve, &[Close, Stretch, Btn::Idle("Cancel"), Btn::Run("Solve")]),
        "abe" => (
            "Auto Background Extraction",
            [306.0, 296.0],
            false,
            abe,
            &[Btn::Action("Clear Selections", "clear_exclusions"), Close, Apply(false)],
        ),
        "wcs_mosaic_builder" => ("WCS Mosaic Builder", [606.0, 486.0], false, wcs_mosaic, &[Stretch, Cancel, Apply(false)]),
        "nb_normalization" => ("Narrowband Normalization", [1106.0, 636.0], false, nb_normalization_dialog, &[]),
        "nb_rgb_stars" => ("NB -> RGB Stars", [946.0, 640.0], false, nb_rgb_stars_dialog, &[]),
        "star_recomposition" => ("Star Recomposition", [906.0, 536.0], false, star_recomposition_dialog, &[]),
        "blend" => ("Image Blending", [1006.0, 636.0], false, image_blending_dialog, &[]),
        "astrometric_distortion" => ("Astrometric Distortion & Histogram", [1100.0, 620.0], false, astrometric_distortion_dialog, &[]),
        "focal_plane" => {
            ("Focal Plane and Sensor Tilt Analysis", [1120.0, 660.0], false, crate::opticsview::focal_plane_dialog, &[Stretch, Close])
        }
        "dither_analysis" => ("Dither Analysis", [1080.0, 680.0], false, crate::ditherpanel::dither_dialog, &[Stretch, Close]),
        "snr_tool" => ("SNR Tool", [1080.0, 660.0], false, crate::regioncanvas::snr_dialog, &[Stretch, Close]),
        "magnitude_measure" => ("Magnitude Tool", [1100.0, 800.0], false, crate::regioncanvas::magnitude_dialog, &[Stretch, Close]),
        "psf_viewer" => ("Star Analysis", [860.0, 600.0], false, crate::psfpanel::psf_viewer_dialog, &[Stretch, Close]),
        "aberration_inspector" => ("Aberration Inspector", [460.0, 560.0], false, aberration_inspector_dialog, &[]),
        "convert_raw_fits" => {
            ("Convert RAW Files to FITS", [606.0, 560.0], false, convert_raw_dialog, &[Stretch, Close, Btn::Run("Convert")])
        }
        "align_views" => (
            "Align Channels",
            [436.0, 480.0],
            false,
            align_channels_dialog,
            &[Btn::Action("Refresh List", "refresh_align"), Stretch, Close, Btn::Action("Align", "align_run")],
        ),
        "continuum_subtract" => (
            "Continuum Subtraction",
            [736.0, 736.0],
            false,
            continuum_dialog,
            &[
                Btn::Action("Clear All", "clear_continuum"),
                Btn::Action("Refresh", "refresh_continuum"),
                Stretch,
                Close,
                Btn::Action("Execute", "continuum_run"),
            ],
        ),
        "perfectpalette" => ("Perfect Palette Picker", [1006.0, 686.0], false, perfect_palette_picker, &[]),
        "astrospike" => ("AstroSpike", [1306.0, 736.0], false, astrospike, &[]),
        "raw_editor" => ("RawEditor (Light and Color)", [1206.0, 786.0], false, raw_editor, &[Stretch, Cancel, Btn::ApplyGreen]),
        "blink_comparator" => ("Blink Comparator", [906.0, 636.0], false, blink_comparator, &[]),
        // `setMinimumWidth(400)`: the rows of the translations need a little more.
        "annotate" => ("Annotation Tool", [540.0, 436.0], false, annotate, &[]),
        "correction_brush" => (
            "Correction Brush",
            [906.0, 686.0],
            false,
            correction_brush,
            &[
                Btn::Action("Undo", "brush_undo"),
                Btn::Action("Redo", "brush_redo"),
                Stretch,
                Close,
                Btn::Action("Apply to Document", "brush_apply"),
            ],
        ),
        "multiscale_decomp" => ("Multiscale Decomposition", [1256.0, 686.0], false, multiscale, &[]),
        "pm" => ("Pixel Math (Pro)", [760.0, 710.0], false, pixel_math, &[Stretch, Cancel, Apply(false)]),
        "selective_color" => ("Selective Color Correction", [1156.0, 736.0], false, selective_color, &[]),
        "clahe" => (
            "CLAHE (Contrast Limited Adaptive Histogram Equalization)",
            [806.0, 636.0],
            true,
            clahe,
            &[PreviewCheck, Stretch, Reset, Close, Apply(false)],
        ),
        "nbextract" => (
            "Narrowband Extraction",
            [560.0, 620.0],
            false,
            narrowband_extraction,
            &[Stretch, Close, Btn::Action("Step 3: Extract Channels", "nb_extract")],
        ),
        "freqsep" => (
            "Frequency Separation",
            [1120.0, 720.0],
            true,
            frequency_separation,
            &[
                Btn::Action("Push LF", "push_lf"),
                Btn::Action("Push HF", "push_hf"),
                Btn::Action("Combine to New View", "push_combined"),
                PreviewCheck,
                Stretch,
                Reset,
                Close,
                Apply(false),
            ],
        ),
        "star_halo_removal" => {
            ("Star Halo Removal", [906.0, 676.0], true, star_halo_removal, &[PreviewCheck, Stretch, Reset, Cancel, Apply(false)])
        }
        "morphology" => {
            ("Morphological Operations", [906.0, 676.0], true, morphology, &[PreviewCheck, Stretch, Reset, Cancel, Apply(false)])
        }
        "wavescale_hdr" => ("Wavescale HDR", [1106.0, 640.0], false, wavescale_hdr, &[]),
        "wavescale_dark_enhance" => ("WaveScale Dark Structure Enhance", [1106.0, 620.0], false, wavescale_dark, &[]),
        "selective_lum" => ("Selective Luminance Correction", [1156.0, 700.0], false, rows_and_preview, &[]),
        "planetproj" => ("Planet Projection", [1156.0, 640.0], false, rows_and_preview, &[]),
        "veralux_curves" => ("VeraLux Curves", [650.0, 660.0], true, veralux_curves, &[Reset, PreviewCheck, Stretch, Cancel, Apply(false)]),
        "solar_process" => ("Solar Post-Processing", [1300.0, 820.0], false, solar_process_dialog, &[]),
        "pcc" => ("Photometric Color Calibration", [480.0, 380.0], false, pcc, &[Cancel, Btn::RunWide("Run PCC")]),
        "denoise" => ("Denoise", [420.0, 330.0], false, denoise, &[Stretch, Close, Apply(false)]),
        // HeaderEditorDialog: 700 x 600, the Add/Update row, the table of the cards and its buttons.
        "header_edit" => (
            "Header Editor",
            [776.0, 640.0],
            false,
            header_editor,
            &[
                Btn::Action("Delete Selected", "hdr_delete"),
                Btn::Action("Import...", "hdr_import"),
                Btn::Action("Save Changes", "hdr_save"),
                Close,
            ],
        ),
        // ColorProfileDialog: 450 x 350, Apply and Cancel.
        "icctool" => ("Color Profile Management", [456.0, 410.0], false, color_profile, &[Stretch, Cancel, Apply(false)]),
        // DeconvolutionDialog: the algorithms are the engine's kernels, the PSF is built here or taken
        // from the session.
        "deconv" => ("Convolution / Deconvolution", [660.0, 610.0], false, deconvolution, &[Stretch, Close, Apply(false)]),
        // PCCDistributionDialog: 800 x 400, the two scatter plots paint the whole window.
        "pcc_distribution" => ("PCC Distribution", [806.0, 436.0], false, pcc_distribution, &[]),
        "debayer" => ("Debayer", [356.0, 236.0], false, debayer, &[Stretch, Cancel, Apply(false)]),
        "ghs" => ("Generalized Hyperbolic Stretch", [450.0, 650.0], true, ghs, &[PreviewCheck, Reset, Stretch, Btn::ApplyGreen]),
        "mtf" => ("Histogram Stretch", [520.0, 600.0], true, histogram, &[PreviewCheck, Reset, Stretch, Cancel, Apply(false)]),
        "curves" => ("Curves Transformation", [650.0, 500.0], true, curves, &[Reset, PreviewCheck, Stretch, Cancel, Apply(false)]),
        "graxpert" => ("GraXpert", [356.0, 286.0], false, graxpert, &[Stretch, Cancel, Btn::Run("OK")]),
        "cosmic_clarity" => ("Cosmic Clarity", [506.0, 536.0], false, cosmic_clarity, &[Stretch, Cancel, Btn::Run("OK")]),
        "starnet" => ("Remove Stars (StarNet)", [406.0, 212.0], false, starnet, &[Stretch, Close, Btn::Run("Run")]),
        "rar" => ("Aberration Remover", [406.0, 336.0], false, rar, &[Stretch, Close, Btn::Run("Run")]),
        "cbe" => (
            "Catalog Background Extraction",
            [420.0, 200.0],
            false,
            cbe,
            &[Btn::Exec("Clear Cache", "hips_clear_cache"), Stretch, Cancel, Close, Apply(false)],
        ),
        _ => return None,
    };
    let init: Option<fn(&mut Value)> = match command {
        // `CurvesGraph::reset`: the identity, two end points.
        "curves" => Some(|v| v["points"] = json!("0,0,1,1")),
        // `SelectiveColorDialog::onReset`, run when the dialog opens: the Red preset, smoothness 10,
        // minimum chroma 0.05.
        "selective_color" => Some(|v| {
            v["preset"] = json!("Red");
            v["huestart"] = json!(340.0);
            v["hueend"] = json!(20.0);
            v["smoothness"] = json!(10.0);
            v["minchroma"] = json!(0.05);
        }),
        // Every catalogue but the constellations and the Caldwell list (which renames the NGC and
        // IC objects), the grid and the compass at the centre, the Select tool and yellow.
        "annotate" => Some(|v| {
            v["tool"] = json!(0);
            v["color"] = json!("Yellow");
            for (key, ..) in ANNOT_CATALOGS {
                v[*key] = json!(!matches!(*key, "cat_constellations" | "cat_caldwell"));
            }
            v["wcs_grid"] = json!(true);
            v["show_compass"] = json!(true);
            v["compass_pos"] = json!("Center");
        }),
        // `m_rlIterSpin` opens on 30 in the reference; the engine uses 10 for Richardson-Lucy.
        "deconv" => Some(|v| {
            v["method"] = json!("rl");
            v["psf_source"] = json!("parametric");
            v["iters"] = json!(10);
        }),
        // The rectangle of the crop is the turned one; the box is drawn on the image.
        "crop_rotate" => Some(|v| {
            v["rotated"] = json!(true);
            v["aspect"] = json!("-1");
        }),
        // `m_exprEdit` opens empty, on its placeholder.
        "pm" => Some(|v| v["expression"] = json!("")),
        // `m_applyTargetCombo` opens on "Overwrite active view".
        "star_halo_removal" | "morphology" => Some(|v| v["apply_to"] = json!("0")),
        "starnet" => Some(|v| {
            v["linear"] = json!(true);
            // The window opens its result; the files are for the scripts.
            v["files"] = json!("");
        }),
        _ => None,
    };
    let footer: Option<(Body, f32)> = match command {
        "spcc" => Some((spcc_footer, 2.0 * qt::ROW_H + 2.0 * qt::SPACING)),
        _ => None,
    };
    Some(Layout { title, size, preview, body, buttons, init, footer })
}

/// The Low / High line of the stretch dialogs (`updateClippingStats`): `#ff8888` and `#8888ff`,
/// "0.00%" until the preview has measured the stretched frame, then four decimals.
fn clip_line(ui: &mut Ui, clip: Option<(f64, f64)>) {
    let text = |name: &str, v: Option<f64>| match v {
        Some(v) => format!("{}: {:.4}%", crate::l10n::t(name), v * 100.0),
        None => format!("{}: 0.00%", crate::l10n::t(name)),
    };
    qt::row(ui, |ui| {
        ui.label(egui::RichText::new(text("Low", clip.map(|c| c.0))).color(egui::Color32::from_rgb(0xff, 0x88, 0x88)));
        ui.add_space(10.0);
        ui.label(egui::RichText::new(text("High", clip.map(|c| c.1))).color(egui::Color32::from_rgb(0x88, 0x88, 0xff)));
    });
}

/// `ArcsinhStretchDialog` (420x300): "Stretch factor:" with its spin box and the slider
/// below, "Black Point:" the same, the Low / High clipping line, "Human-weighted luminance",
/// then the Preview box.
fn arcsinh(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    ui.spacing_mut().item_spacing.y = 10.0;
    f.label_spin(ui, "Stretch factor:", "beta");
    f.slider(ui, "beta");
    f.label_spin(ui, "Black Point:", "offset");
    f.slider(ui, "offset");
    clip_line(ui, ctx.clip);
    f.check(ui, "Human-weighted luminance", "human_luminance");
    f.preview_check(ui);
}

/// `HeaderEditorDialog`: the "Add/Update Key" row (keyword, value, comment and Set), the
/// table of the cards of the image, and the view the header is imported from. The buttons under it
/// delete the selected card, import a header, and save the file.
fn header_editor(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    ui.spacing_mut().item_spacing.y = 8.0;
    for key in ["key", "value", "comment", "delete", "from"] {
        f.mark(key);
    }
    let selected_id = egui::Id::unique(("hdr.selected", f.id));
    let mut selected: Option<usize> = ui.data(|d| d.get_temp(selected_id)).flatten();
    qt::group(ui, crate::l10n::t("Add/Update Key"), |ui| {
        qt::row(ui, |ui| {
            let total = ui.available_width() - qt::button_room(ui, "Set") - 3.0 * qt::SPACING;
            f.line_edit(ui, "key", (total * 0.2).max(80.0), "KEYWORD");
            // A FITS keyword has eight characters at most.
            let key: String = f.s("key").chars().take(8).collect();
            if key != f.s("key") {
                f.set("key", json!(key));
            }
            f.line_edit(ui, "value", (total * 0.4).max(100.0), "Value");
            f.line_edit(ui, "comment", (total * 0.4).max(100.0), "Comment");
            if qt::button(ui, "Set", false).clicked() {
                f.action = Some("hdr_set");
            }
        });
    });
    // The table: Key, Value, Comment; a click picks a card and fills the three rows above.
    let table_h = (ui.available_height() - 2.0 * qt::ROW_H - 4.0 * qt::SPACING).max(120.0);
    let widths = [110.0, (ui.available_width() - 110.0) * 0.45, (ui.available_width() - 110.0) * 0.55 - 24.0];
    egui::Frame::NONE.fill(egui::Color32::from_gray(26)).stroke(egui::Stroke::new(1.0, qt::GROUP_FRAME)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        qt::row(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (w, name) in widths.iter().zip(["Key", "Value", "Comment"]) {
                let (r, _) = ui.allocate_exact_size(egui::vec2(*w, qt::ROW_H), egui::Sense::hover());
                ui.painter().text(
                    r.left_center() + egui::vec2(4.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    crate::l10n::t(name),
                    egui::FontId::proportional(13.0),
                    egui::Color32::WHITE,
                );
            }
        });
        egui::ScrollArea::vertical().id_salt(("hdr.table", f.id)).max_height(table_h).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, (key, value, comment)) in ctx.header_cards.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::click());
                let on = selected == Some(i);
                if on {
                    ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, qt::HIGHLIGHT);
                } else if i % 2 == 1 {
                    ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, egui::Color32::from_gray(32));
                }
                let mut x = rect.left();
                for (w, text) in widths.iter().zip([key, value, comment]) {
                    let cell = egui::Rect::from_min_size(egui::pos2(x + 4.0, rect.top()), egui::vec2(*w - 6.0, rect.height()));
                    ui.painter().with_clip_rect(cell).text(
                        cell.left_center(),
                        egui::Align2::LEFT_CENTER,
                        // the cards are data of the file: keywords, values and comments as written
                        text.as_str(),
                        egui::FontId::proportional(crate::theme::TEXT),
                        egui::Color32::WHITE,
                    );
                    x += *w;
                }
                if resp.clicked() {
                    selected = Some(i);
                    f.set("key", json!(key));
                    f.set("value", json!(value));
                    f.set("comment", json!(comment));
                    f.set("_sel", json!(key));
                }
            }
        });
    });
    ui.data_mut(|d| d.insert_temp(selected_id, selected));
    qt::row(ui, |ui| {
        qt::label(ui, "Import header from:");
        let w = ui.available_width() - 8.0;
        let others: Vec<(u64, String)> = ctx.views.iter().filter(|(id, _)| Some(*id) != ctx.target).cloned().collect();
        f.view_combo(ui, "from", &others, w);
    });
}

/// `ColorProfileDialog`: the profile the image carries, the action (assign or convert) and
/// the destination profile, with an ICC file for the custom one. The rendering intent is the one
/// of the conversion of the reference.
fn color_profile(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    ui.spacing_mut().item_spacing.y = 8.0;
    f.mark("action");
    qt::group(ui, crate::l10n::t("Current Image"), |ui| {
        qt::row(ui, |ui| {
            qt::label(ui, "Embedded Profile:");
            let text = match (&ctx.icc_name, ctx.target) {
                (_, None) => "No active image.".to_string(),
                (Some(name), _) => name.clone(),
                (None, _) => crate::l10n::t("sRGB (Workspace Default)").to_string(),
            };
            ui.label(egui::RichText::new(text).color(egui::Color32::WHITE));
        });
    });
    qt::group(ui, crate::l10n::t("Action"), |ui| {
        let current = f.s("action");
        for (value, text) in [
            ("assign", "Assign Profile (keep pixel values, change interpretation)"),
            ("convert", "Convert to Profile (change pixel values to match visual intent)"),
        ] {
            if ui.radio(current == value, crate::l10n::t(text)).clicked() {
                f.set("action", json!(value));
            }
        }
    });
    qt::group(ui, crate::l10n::t("Destination Profile"), |ui| {
        let lw = Form::form_width(ui, &["Profile:", "ICC File:", "Rendering intent:"]);
        f.form_combo(ui, lw, "Profile:", "profile");
        let custom = f.s("profile") == "custom";
        ui.add_enabled_ui(custom, |ui| {
            qt::row(ui, |ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(lw, qt::ROW_H), egui::Sense::hover());
                ui.painter().text(
                    r.left_center(),
                    egui::Align2::LEFT_CENTER,
                    crate::l10n::t("ICC File:"),
                    egui::FontId::proportional(13.0),
                    egui::Color32::WHITE,
                );
                let w = ui.available_width() - qt::button_room(ui, "Browse...") - 4.0;
                f.line_edit(ui, "file", w, "");
                if qt::button(ui, "Browse...", false).clicked() {
                    f.pick = Some("file");
                }
            });
        });
        ui.add_enabled_ui(f.s("action") == "convert", |ui| {
            f.mark("intent");
            f.form_row(ui, lw, "Rendering intent:", |f, ui| {
                let w = ui.available_width() - 8.0;
                let options: Vec<(String, String)> = [
                    ("perceptual", "Perceptual"),
                    ("relative", "Relative Colorimetric"),
                    ("saturation", "Saturation"),
                    ("absolute", "Absolute Colorimetric"),
                ]
                .iter()
                .map(|(v, t)| (v.to_string(), t.to_string()))
                .collect();
                let mut cur = f.s("intent");
                if qt::combo(ui, ("tstar.combo", f.id, "intent"), &mut cur, &options, w) {
                    f.set("intent", json!(cur));
                }
            });
        });
    });
}

/// The Denoise window: the NL-Bayes of the reference with its modulation, the SOS iterations and
/// their step, the Anscombe transform and the DA3D final stage. The transform cannot be combined
/// with the DA3D stage or with more than one SOS iteration, so the rows follow that rule.
fn denoise(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    let tab_id = egui::Id::unique(("denoise.tab", f.id));
    let mut tab: usize = ui.data(|d| d.get_temp(tab_id)).unwrap_or(0);
    qt::row(ui, |ui| {
        for (i, name) in ["NL-Bayes", "Classical Filters"].iter().enumerate() {
            if ui.add(egui::Button::selectable(tab == i, crate::l10n::t(name))).clicked() {
                tab = i;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(tab_id, tab));
    // The tab tells Apply which command runs.
    f.set("_tab", json!(tab));
    ui.spacing_mut().item_spacing.y = 8.0;
    if tab == 1 {
        for key in ["modulation", "sos", "rho", "vst", "da3d", "indep", "nocosmetic"] {
            f.mark(key);
        }
        let lw = Form::form_width(ui, &["Method:", "Threshold mode:", "Max Iterations:", "Sigma colour:", "Noise σ (0=auto):"]);
        classical_denoise_tab(f, ui, lw);
        raw_slider(f, ui, lw, "Strength:", "dn_strength", (0.0, 1.0), 2, 1.0);
        return;
    }
    let vst = f.b("vst");
    let da3d = f.b("da3d");
    let sos = f.f("sos");
    qt::group(ui, crate::l10n::t("NL-Bayes"), |ui| {
        f.label_slider_spin(ui, "Modulation:", "modulation");
        ui.add_enabled_ui(!vst, |ui| {
            f.label_spin(ui, "SOS iterations:", "sos");
            f.label_slider_spin(ui, "Rho:", "rho");
        });
    });
    qt::group(ui, crate::l10n::t("Options"), |ui| {
        ui.add_enabled_ui(!da3d && sos <= 1.0, |ui| f.check(ui, "Anscombe transform (VST)", "vst"));
        ui.add_enabled_ui(!vst, |ui| f.check(ui, "DA3D final stage", "da3d"));
        f.check(ui, "Denoise each channel on its own", "indep");
        f.check(ui, "No cosmetic correction", "nocosmetic");
    });
    if vst {
        f.set("sos", json!(1));
        f.set("da3d", json!(false));
    }
}

/// `DeconvolutionDialog`: the "Deconvolution" tab (PSF, algorithm and the rows of the kernel
/// it names) and the "PSF Estimator" tab, which builds the kernel of the session from the stars of
/// the image with the engine `makepsf`.
fn deconvolution(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    for key in [
        "method",
        "psf_source",
        "psf_radius",
        "psf_kurtosis",
        "psf_aspect",
        "psf_rotation",
        "iters",
        "sigma",
        "alpha",
        "reg",
        "mul",
        "gdstep",
        "sb_iters",
        "wiener_alpha",
        "vc_iters",
        "relax",
        "ls_radial",
        "ls_angular",
        "ls_op",
        "ls_blend",
        "strength",
    ] {
        f.mark(key);
    }
    let tab_id = egui::Id::unique(("deconv.tab", f.id));
    let mut tab: usize = ui.data(|d| d.get_temp(tab_id)).unwrap_or(1);
    qt::row(ui, |ui| {
        for (i, name) in ["Convolution", "Deconvolution", "PSF Estimator"].iter().enumerate() {
            if ui.add(egui::Button::selectable(tab == i, crate::l10n::t(name))).clicked() {
                tab = i;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(tab_id, tab));
    // The tab tells Apply which tool runs: convolution or deconvolution.
    f.set("_tab", json!(tab));
    ui.spacing_mut().item_spacing.y = 8.0;
    let lw = Form::form_width(ui, &["Regularization (alpha):", "Split Bregman iterations:", "PSF Source:"]);
    if tab == 0 {
        qt::group(ui, crate::l10n::t("Convolution"), |ui| {
            ui.columns(2, |c| {
                raw_spin(f, &mut c[0], lw, "Radius:", "cv_radius", (0.1, 200.0), 1, 0.1, 5.0);
                raw_spin(f, &mut c[1], lw, "Kurtosis (σ):", "cv_kurtosis", (0.1, 10.0), 1, 0.1, 2.0);
                raw_spin(f, &mut c[0], lw, "Aspect Ratio:", "cv_aspect", (0.1, 10.0), 1, 0.1, 1.0);
                raw_spin(f, &mut c[1], lw, "Rotation:", "cv_rotation", (0.0, 360.0), 0, 1.0, 0.0);
            });
        });
        strength_row(f, ui, lw);
        return;
    }
    if tab == 2 {
        qt::group(ui, crate::l10n::t("Stellar PSF"), |ui| {
            ui.label(
                egui::RichText::new(
                    crate::l10n::t("Measures the stars of the image and keeps their mean profile as the PSF of the session. Choose \"PSF of the session\" in the Deconvolution tab to use it."),
                )
                .color(egui::Color32::GRAY),
            );
            qt::row(ui, |ui| {
                if qt::button(ui, "Estimate PSF from Stars", true).clicked() {
                    f.action = Some("deconv_psf_stars");
                }
                if qt::button(ui, "Save PSF...", false).clicked() {
                    f.action = Some("deconv_psf_save");
                }
                if qt::button(ui, "Clear PSF", false).clicked() {
                    f.action = Some("deconv_psf_clear");
                }
            });
        });
        return;
    }
    qt::group(ui, crate::l10n::t("PSF"), |ui| {
        f.form_combo(ui, lw, "PSF Source:", "psf_source");
        if f.s("psf_source") != "kernel" {
            f.form_pair(ui, lw, ("PSF Radius:", "psf_radius"), ("PSF Kurtosis:", "psf_kurtosis"));
            f.form_pair(ui, lw, ("PSF Aspect:", "psf_aspect"), ("PSF Rotation:", "psf_rotation"));
        }
    });
    qt::group(ui, crate::l10n::t("Algorithm"), |ui| {
        f.form_combo(ui, lw, "Algorithm:", "method");
        match f.s("method").as_str() {
            "sb" => {
                f.form_pair(ui, lw, ("Regularization (alpha):", "alpha"), ("Split Bregman iterations:", "sb_iters"));
            }
            "wiener" => f.form_spin(ui, lw, "Noise/Signal (alpha):", "wiener_alpha"),
            "vancittert" => {
                f.form_pair(ui, lw, ("Iterations:", "vc_iters"), ("Relaxation (0-1):", "relax"));
            }
            "ls" => {
                f.form_pair(ui, lw, ("Radial Step (px):", "ls_radial"), ("Angular Step (deg):", "ls_angular"));
                f.form_combo(ui, lw, "LS Operator:", "ls_op");
                f.form_combo(ui, lw, "Blend Mode:", "ls_blend");
                let (w, h) = ctx.image_size.unwrap_or((0, 0));
                if let Some([x, y]) = ls_center(f.values) {
                    f.set("ls_cx", json!(x));
                    f.set("ls_cy", json!(y));
                    for k in ["left", "top", "width", "height"] {
                        f.set(k, json!(0));
                    }
                }
                ui.columns(2, |c| {
                    raw_spin(f, &mut c[0], lw, "Center X:", "ls_cx", (0.0, w as f64), 1, 1.0, w as f64 / 2.0);
                    raw_spin(f, &mut c[1], lw, "Center Y:", "ls_cy", (0.0, h as f64), 1, 1.0, h as f64 / 2.0);
                });
                ui.label(
                    egui::RichText::new(crate::l10n::t("Shift + click on the image, or draw a rectangle, to set the centre."))
                        .color(egui::Color32::GRAY),
                );
            }
            "gaussian" => {
                f.form_pair(ui, lw, ("Iterations:", "iters"), ("PSF sigma:", "sigma"));
            }
            _ => {
                f.form_combo(ui, lw, "Regularization:", "reg");
                f.form_pair(ui, lw, ("Iterations:", "iters"), ("Regularization (alpha):", "alpha"));
                ui.columns(2, |c| {
                    f.form_spin(&mut c[0], lw, "Gradient step:", "gdstep");
                    qt::row(&mut c[1], |ui| f.check(ui, "Multiplicative form", "mul"));
                });
            }
        }
    });
    strength_row(f, ui, lw);
}

/// The Strength of the window, shared by its tabs.
fn strength_row(f: &mut Form, ui: &mut Ui, lw: f32) {
    f.form_row(ui, lw, "Strength:", |f, ui| {
        f.spin(ui, "strength", 70.0);
        f.slider(ui, "strength");
    });
}

/// A slider and its number, for a value that lives in the window under its own name.
#[allow(clippy::too_many_arguments)]
fn raw_slider(f: &mut Form, ui: &mut Ui, lw: f32, label: &str, key: &'static str, (min, max): (f64, f64), decimals: usize, default: f64) {
    let mut v = f.values.get(key).and_then(Value::as_f64).unwrap_or(default);
    if value_slider(f, ui, lw, label, &mut v, (min, max), decimals) {
        f.set(key, json!(v));
    }
}

/// The row of a slider and its number over a value of the caller. True when it changed.
fn value_slider(f: &mut Form, ui: &mut Ui, lw: f32, label: &str, v: &mut f64, (min, max): (f64, f64), decimals: usize) -> bool {
    let step = 10f64.powi(-(decimals as i32));
    let mut changed = false;
    f.form_row(ui, lw, label, |_, ui| {
        qt::right(ui, |ui| {
            changed |= qt::spin(ui, v, min, max, decimals, step, 70.0).changed();
            let mut moved = *v;
            if qt::slider(ui, &mut moved, min, max).changed() {
                *v = ((moved / step).round() * step).clamp(min, max);
                changed = true;
            }
        });
    });
    changed
}

/// The centre of the rectangle drawn on the image, when there is one.
fn ls_center(values: &Value) -> Option<[f64; 2]> {
    let n = |k: &str| values.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    (n("width") > 0.0 && n("height") > 0.0).then(|| [n("left") + n("width") / 2.0, n("top") + n("height") / 2.0])
}

/// A numeric row of a tab whose values live in the window under their own names.
#[allow(clippy::too_many_arguments)]
fn raw_spin(
    f: &mut Form,
    ui: &mut Ui,
    lw: f32,
    label: &str,
    key: &'static str,
    range: (f64, f64),
    decimals: usize,
    step: f64,
    default: f64,
) {
    f.form_row(ui, lw, label, |f, ui| {
        let mut v = f.values.get(key).and_then(Value::as_f64).unwrap_or(default);
        if qt::spin(ui, &mut v, range.0, range.1, decimals, step, 90.0).changed() {
            f.set(key, if decimals == 0 { json!(v.round() as i64) } else { json!(v) });
        }
    });
}

/// A combo row of a tab whose values live in the window under their own names.
fn raw_combo(f: &mut Form, ui: &mut Ui, lw: f32, label: &str, key: &'static str, options: &[(&str, &str)], default: &str) {
    f.form_row(ui, lw, label, |f, ui| {
        let list: Vec<(String, String)> = crate::parx::map_collect(options, |(v, t)| (v.to_string(), t.to_string()));
        let mut cur = f.values.get(key).and_then(Value::as_str).unwrap_or(default).to_string();
        let w = ui.available_width() - 8.0;
        if qt::combo(ui, ("deconv.raw", f.id, key), &mut cur, &list, w) {
            f.set(key, json!(cur));
        }
    });
}

/// The "Classical Filters" tab of Denoise: the method, the L* switch and the rows of the method chosen.
fn classical_denoise_tab(f: &mut Form, ui: &mut Ui, lw: f32) {
    raw_combo(
        f,
        ui,
        lw,
        "Method:",
        "dn_method",
        &[
            ("tv", "TV Chambolle"),
            ("nlmeans", "Non-Local Means"),
            ("bilateral", "Bilateral"),
            ("gaussian", "Gaussian"),
            ("median", "Median"),
            ("wavelet", "Wavelet"),
        ],
        "tv",
    );
    let mut lum = f.values.get("dn_lum_only").and_then(Value::as_bool).unwrap_or(true);
    if qt::check(ui, &mut lum, "Operate on L* only (color images - preserves chroma)").changed() {
        f.set("dn_lum_only", json!(lum));
    }
    let method = f.values.get("dn_method").and_then(Value::as_str).unwrap_or("tv").to_string();
    qt::group(ui, crate::l10n::t("Parameters"), |ui| match method.as_str() {
        "nlmeans" => {
            raw_spin(f, ui, lw, "h (strength):", "dn_nlm_h", (0.001, 0.3), 3, 0.001, 0.015);
            raw_spin(f, ui, lw, "Patch size:", "dn_nlm_patch", (3.0, 15.0), 0, 2.0, 5.0);
            raw_spin(f, ui, lw, "Search dist:", "dn_nlm_dist", (3.0, 21.0), 0, 2.0, 7.0);
        }
        "bilateral" => {
            raw_spin(f, ui, lw, "Diameter:", "dn_bil_d", (1.0, 25.0), 0, 2.0, 9.0);
            raw_spin(f, ui, lw, "Sigma colour:", "dn_bil_sigma_color", (1.0, 200.0), 0, 1.0, 50.0);
            raw_spin(f, ui, lw, "Sigma space:", "dn_bil_sigma_space", (1.0, 200.0), 0, 1.0, 50.0);
        }
        "gaussian" => raw_spin(f, ui, lw, "Sigma:", "dn_gau_sigma", (0.1, 10.0), 1, 0.1, 1.0),
        "median" => raw_spin(f, ui, lw, "Kernel size:", "dn_med_size", (1.0, 15.0), 0, 2.0, 3.0),
        "wavelet" => {
            raw_spin(f, ui, lw, "Noise σ (0=auto):", "dn_wav_sigma", (0.0, 0.3), 3, 0.001, 0.0);
            raw_combo(
                f,
                ui,
                lw,
                "Wavelet:",
                "dn_wav_wavelet",
                &[
                    ("db1", "db1"),
                    ("db2", "db2"),
                    ("db4", "db4"),
                    ("db8", "db8"),
                    ("sym4", "sym4"),
                    ("sym8", "sym8"),
                    ("coif1", "coif1"),
                    ("bior1.3", "bior1.3"),
                ],
                "db2",
            );
            raw_combo(f, ui, lw, "Threshold mode:", "dn_wav_mode", &[("soft", "soft"), ("hard", "hard")], "soft");
        }
        _ => {
            raw_spin(f, ui, lw, "TV Weight:", "dn_tv_weight", (0.0, 1.0), 2, 0.01, 0.1);
            raw_spin(f, ui, lw, "Max Iterations:", "dn_tv_iter", (1.0, 100.0), 0, 1.0, 10.0);
        }
    });
}

/// What Apply runs for the tab of the Convolution / Deconvolution window: the convolution has its
/// own command, the other tabs run `deconv`.
pub fn deconv_tab_request(values: &Value) -> Option<(String, Value)> {
    let num = |k: &str, d: f64| values.get(k).and_then(Value::as_f64).unwrap_or(d);
    // Larson-Sekanina is the gradient tool of the suite, not an iteration of `deconv`.
    if values.get("_tab").and_then(Value::as_u64) == Some(1) && values.get("method").and_then(Value::as_str) == Some("ls") {
        return Some((
            "larsen".to_string(),
            json!({
                "center": match (values.get("ls_cx").and_then(Value::as_f64), values.get("ls_cy").and_then(Value::as_f64)) {
                    (Some(x), Some(y)) => json!([x, y]),
                    _ => Value::Null,
                },
                "radial": num("ls_radial", 0.0),
                "angular": num("ls_angular", 1.0),
                "divide": values.get("ls_op").and_then(Value::as_str) == Some("divide"),
                "blend": values.get("ls_blend").and_then(Value::as_str).unwrap_or("softlight"),
                "strength": num("strength", 1.0),
            }),
        ));
    }
    match values.get("_tab").and_then(Value::as_u64) {
        Some(0) => Some((
            "convo".to_string(),
            json!({
                "radius": num("cv_radius", 5.0),
                "kurtosis": num("cv_kurtosis", 2.0),
                "aspect": num("cv_aspect", 1.0),
                "rotation": num("cv_rotation", 0.0),
                "strength": num("strength", 1.0),
            }),
        )),
        _ => None,
    }
}

/// What Apply runs for the tab of the Denoise window: the classical filters have their own command.
pub fn denoise_tab_request(values: &Value) -> Option<(String, Value)> {
    let num = |k: &str, d: f64| values.get(k).and_then(Value::as_f64).unwrap_or(d);
    match values.get("_tab").and_then(Value::as_u64) {
        Some(1) => {
            let text = |k: &str, d: &str| values.get(k).and_then(Value::as_str).unwrap_or(d).to_string();
            Some((
                "classical_denoise".to_string(),
                json!({
                    "method": text("dn_method", "tv"),
                    "lum_only": values.get("dn_lum_only").and_then(Value::as_bool).unwrap_or(true),
                    "tv_weight": num("dn_tv_weight", 0.1),
                    "tv_iter": num("dn_tv_iter", 10.0).round() as i64,
                    "nlm_h": num("dn_nlm_h", 0.015),
                    "nlm_patch": num("dn_nlm_patch", 5.0).round() as i64,
                    "nlm_dist": num("dn_nlm_dist", 7.0).round() as i64,
                    "bil_d": num("dn_bil_d", 9.0).round() as i64,
                    "bil_sigma_color": num("dn_bil_sigma_color", 50.0),
                    "bil_sigma_space": num("dn_bil_sigma_space", 50.0),
                    "gau_sigma": num("dn_gau_sigma", 1.0),
                    "med_size": num("dn_med_size", 3.0).round() as i64,
                    "wav_sigma": num("dn_wav_sigma", 0.0),
                    "wav_wavelet": text("dn_wav_wavelet", "db2"),
                    "wav_mode": text("dn_wav_mode", "soft"),
                    "strength": num("dn_strength", 1.0),
                }),
            ))
        }
        _ => None,
    }
}

/// `PCCDistributionDialog`: no controls, the plots are painted over the window.
fn pcc_distribution(f: &mut Form, _: &mut Ui, _: &DialogCtx) {
    f.mark("dist");
    f.mark("out");
}

/// `CropRotateDialog` (350x150): "Rotation (deg):" with its spin box and the slider below
/// (0.1 degree steps), the "Aspect Ratio:" combo; the rectangle is drawn on the image.
fn crop_rotate(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    f.label_spin(ui, "Rotation (deg):", "angle");
    f.slider(ui, "angle");
    f.label_combo(ui, "Aspect Ratio:", "aspect", None, false);
    // The box is drawn on the image (`ImageViewer` crop mode): its numbers are not rows of
    // the dialog, which holds only the rotation and the ratio.
    for key in ["left", "top", "width", "height", "rotated", "cx", "cy", "crop_w", "crop_h"] {
        f.mark(key);
    }
}

/// `SCNRDialog` (350x160): "Protection Method:" combo, "Amount:" slider and spin box.
fn scnr(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    f.label_combo(ui, "Protection Method:", "method", None, false);
    f.label_slider_spin(ui, "Amount:", "amount");
}

/// `MagentaCorrectionDialog` (380x180): "Amount (Mod B):" and "Luma Threshold:" sliders
/// with their spin boxes.
fn magenta(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    f.label_slider_spin(ui, "Amount (Mod B):", "amount");
    f.label_slider_spin(ui, "Luma Threshold:", "threshold");
    f.check(ui, "Restrict to Stars (Star Mask)", "starmask");
}

/// `BinningDialog` (200x80): "Binning Factor:" combo.
fn binning(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    f.label_combo(ui, "Binning Factor:", "factor", None, false);
}

/// `UpscaleDialog` (300x120): "New Width:", "New Height:" (kept in the aspect ratio of the
/// image) and "Interpolation:".
fn upscale(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let (iw, ih) = ctx.image_size.unwrap_or((1, 1));
    let aspect = iw as f64 / ih.max(1) as f64;
    // The reference sizes the image by the two spin boxes alone: the factor and the longest side of the
    // command would take precedence over them, so the window keeps them off.
    for key in ["factor", "maxdim"] {
        f.mark(key);
        if f.values.get(key).is_some_and(|v| !v.is_null()) {
            f.set(key, Value::Null);
        }
    }
    // The window opens on the size of the image.
    if f.f("width") <= 0.0 || f.f("height") <= 0.0 {
        f.set("width", json!(iw));
        f.set("height", json!(ih));
    }
    let (w0, h0) = (f.f("width"), f.f("height"));
    f.label_spin_expand(ui, "New Width:", "width");
    f.label_spin_expand(ui, "New Height:", "height");
    let (w1, h1) = (f.f("width"), f.f("height"));
    if w1 != w0 {
        f.set("height", json!((w1 / aspect + 0.5) as i64));
    } else if h1 != h0 {
        f.set("width", json!((h1 * aspect + 0.5) as i64));
    }
    f.label_combo(ui, "Interpolation:", "interp", None, false);
}

/// `StarStretchDialog` (450x200): the "Stretch Amount: 5.00" and "Color Boost: 1.00"
/// labels each above its slider, then the SCNR box and Preview at the two ends of a row.
fn star_stretch(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    f.value_label(ui, "Stretch Amount:", "amount", 2);
    f.slider(ui, "amount");
    f.value_label(ui, "Color Boost:", "boost", 2);
    f.slider(ui, "boost");
    f.check(ui, "Remove Green via SCNR (Optional)", "scnr");
    f.preview_check(ui);
}

impl Form<'_> {
    /// `QHBoxLayout { QLabel, spin }` with the spin box taking the rest of the row.
    pub fn label_spin_expand(&mut self, ui: &mut Ui, label: &str, key: &'static str) {
        qt::row(ui, |ui| {
            qt::label(ui, label);
            let w = ui.available_width();
            self.spin(ui, key, w);
        });
    }
}

/// `StretchDialog` ("Statistical Stretch", 500x550): a scroll area with the "Statistical
/// Parameters" form, the "Curves & HDR" group holding the checkable "HDR Highlight Compression",
/// the checkable "Luminance-Only Mode" and "High-Range Rescaling (VeraLux)" groups; the Preview
/// button, the credit and Cancel / Apply below.
fn stat_stretch(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    // The rows scroll in the body of the window, above its fixed bar of buttons.
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        qt::group(ui, crate::l10n::t("Statistical Parameters"), |ui| {
            ui.spacing_mut().item_spacing.y = qt::SPACING;
            let w = Form::form_width(ui, &["Target Median:", "Black Point Sigma:"]);
            f.form_pair(ui, w, ("Target Median:", "target_median"), ("Black Point Sigma:", "blackpoint_sigma"));
            qt::row(ui, |ui| {
                f.check(ui, "Link Channels", "linked");
                f.check(ui, "No Clipping", "no_black_clip");
                f.check(ui, "Normalize", "normalize");
            });
        });
        qt::group(ui, crate::l10n::t("Curves & HDR"), |ui| {
            ui.spacing_mut().item_spacing.y = qt::SPACING;
            let w = Form::form_width(ui, &["Curve Strength:"]);
            ui.columns(2, |cols| {
                qt::row(&mut cols[0], |ui| f.check(ui, "Apply S-Curve Boost", "apply_curves"));
                f.form_spin(&mut cols[1], w, "Curve Strength:", "curves_boost");
            });
            ui.separator();
            f.group_check(ui, "HDR Highlight Compression", "hdr_compress", |f, ui| {
                let w = Form::form_width(ui, &["Amount:", "Knee Point:"]);
                f.form_pair(ui, w, ("Amount:", "hdr_amount"), ("Knee Point:", "hdr_knee"));
            });
        });
        f.group_check(ui, "Luminance-Only Mode", "luma_only", |f, ui| {
            let w = Form::form_width(ui, &["Formula:"]);
            f.form_combo(ui, w, "Formula:", "luma_mode");
        });
        f.group_check(ui, "High-Range Rescaling (VeraLux)", "high_range", |f, ui| {
            let w = Form::form_width(ui, &["Pedestal:", "Soft Ceiling %:", "Hard Ceiling %:", "Softclip Start:"]);
            f.form_pair(ui, w, ("Pedestal:", "hr_pedestal"), ("Softclip Start:", "hr_softclip_threshold"));
            f.form_pair(ui, w, ("Soft Ceiling %:", "hr_soft_ceil_pct"), ("Hard Ceiling %:", "hr_hard_ceil_pct"));
        });
    });
}

/// `SaturationDialog` ("Color Saturation", 500x250): the grid of "Amount:", "BG Factor:",
/// "Hue Presets:", "Hue Center:", "Hue Width:" and "Hue Smooth:" with their value labels, the
/// Preview box and Reset / Cancel / Apply below.
fn saturation(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    ui.spacing_mut().item_spacing.y = 10.0;
    for key in ["amount", "bgfactor", "huecenter", "huewidth", "huesmooth", "huerange", "strength", "chromamode", "curve"] {
        f.mark(key);
    }
    let mode = f.s("mode");
    let model_w = Form::form_width(ui, &["Model:", "Hue range:", "Curve Space:"]) + 4.0;
    f.form_combo(ui, model_w, "Model:", "mode");
    if mode == "Chroma" {
        hue_curve(f, ui, model_w);
        return;
    }
    let w = Form::form_width(ui, &["Amount:", "BG Factor:", "Hue Presets:", "Hue Center:", "Hue Width:", "Hue Smooth:"]) + 4.0;
    let two = |v: f64| format!("{v:.2}");
    let deg = |v: f64| format!("{v:.0} deg");
    f.grid_slider(ui, w, "Amount:", "amount", two);
    f.grid_slider(ui, w, "BG Factor:", "bgfactor", two);
    if mode == "Pipeline" {
        // The range of the hues: one of six bands, or the whole wheel.
        f.form_row(ui, model_w, "Hue range:", |f, ui| {
            let names = ["Reds", "Yellows", "Greens", "Cyans", "Blues", "Magentas", "All Colors"];
            let options: Vec<(String, String)> = names.iter().enumerate().map(|(i, t)| (i.to_string(), (*t).to_string())).collect();
            let mut pick = (f.f("huerange") as i64).to_string();
            let width = ui.available_width();
            if qt::combo(ui, ("sat.range", f.id), &mut pick, &options, width - 8.0) {
                f.set("huerange", json!(pick.parse::<i64>().unwrap_or(6)));
            }
        });
        return;
    }
    // The presets set the hue window: all colours, or one 60 degree band per colour.
    const PRESETS: [&str; 7] = ["All Colors", "Reds", "Yellows", "Greens", "Cyans", "Blues", "Magentas"];
    let (center, width) = (f.f("huecenter"), f.f("huewidth"));
    let current = if width >= 360.0 {
        0
    } else if (width - 60.0).abs() < 0.5 && center % 60.0 == 0.0 {
        (center / 60.0) as usize % 6 + 1
    } else {
        0
    };
    f.form_row(ui, w, "Hue Presets:", |f, ui| {
        let options: Vec<(String, String)> = PRESETS.iter().enumerate().map(|(i, t)| (i.to_string(), (*t).to_string())).collect();
        let mut pick = current.to_string();
        let width = ui.available_width();
        if qt::combo(ui, ("sat.presets", f.id), &mut pick, &options, width - 8.0) {
            let i: usize = pick.parse().unwrap_or(0);
            if i == 0 {
                f.set("huecenter", json!(0.0));
                f.set("huewidth", json!(360.0));
            } else {
                f.set("huecenter", json!((i - 1) as f64 * 60.0));
                f.set("huewidth", json!(60.0));
            }
        }
    });
    f.grid_slider(ui, w, "Hue Center:", "huecenter", deg);
    f.grid_slider(ui, w, "Hue Width:", "huewidth", deg);
    f.grid_slider(ui, w, "Hue Smooth:", "huesmooth", deg);
}

/// The "by hue curve" model of Color Saturation: how much the saturation of each of the six colours
/// is multiplied (1 leaves it as it is, 0 turns it grey); the hues between two colours blend them.
fn hue_curve(f: &mut Form, ui: &mut Ui, w: f32) {
    f.form_row(ui, w, "Curve Space:", |f, ui| {
        let options = vec![("0".to_string(), "Saturation (HSV)".to_string()), ("1".to_string(), "Chroma (Lab)".to_string())];
        let mut pick = (f.f("chromamode") as i64).to_string();
        let width = ui.available_width();
        if qt::combo(ui, ("sat.space", f.id), &mut pick, &options, width - 8.0) {
            f.set("chromamode", json!(pick.parse::<i64>().unwrap_or(0)));
        }
    });
    const COLOURS: [&str; 6] = ["Reds:", "Yellows:", "Greens:", "Cyans:", "Blues:", "Magentas:"];
    let written: Vec<(f64, f64)> = f
        .s("curve")
        .split(',')
        .filter_map(|p| p.split_once(':'))
        .filter_map(|(h, m)| Some((h.trim().parse().ok()?, m.trim().parse().ok()?)))
        .collect();
    let mut gains = [1.0f64; 6];
    for (i, g) in gains.iter_mut().enumerate() {
        let hue = i as f64 / 6.0;
        if let Some((_, m)) = written.iter().find(|(h, _)| (h - hue).abs() < 0.01) {
            *g = *m;
        }
    }
    let lw = Form::form_width(ui, &COLOURS).max(Form::form_width(ui, &["Curve Strength:"]));
    let mut changed = written.is_empty();
    for (label, g) in COLOURS.into_iter().zip(&mut gains) {
        changed |= value_slider(f, ui, lw, label, g, (0.0, 3.0), 2);
    }
    let mut strength = f.f("strength");
    if value_slider(f, ui, lw, "Curve Strength:", &mut strength, (0.0, 4.0), 2) {
        f.set("strength", json!(strength));
    }
    if changed {
        // The wheel closes on the red it starts from.
        let points: Vec<String> = (0..=6).map(|i| format!("{:.4}:{:.2}", i as f64 / 6.0, gains[i % 6])).collect();
        f.set("curve", json!(points.join(",")));
    }
}

/// The presets of Planetary Wavelets, from gentle to extreme: (name, offset, Wiener, PSF, HF size,
/// HF strength, LF size, LF strength, noise reduction). The defaults of the tool are the gentle
/// setting (HF 8 / 10), so it needs no preset; the noise reduction is always X1.
const PLANET_PRESETS: &[(&str, [f64; 8])] = &[
    ("Light fine", [0.0, 0.0, 1.0, 5.0, 15.0, 12.0, 0.0, 3.0]),
    ("Medium", [0.0, 0.0, 1.0, 8.0, 20.0, 12.0, 0.0, 3.0]),
    ("Medium + LF", [0.0, 0.0, 1.0, 8.0, 20.0, 12.0, 3.0, 3.0]),
    ("Wiener + medium", [0.0, 1.0, 1.0, 8.0, 20.0, 12.0, 0.0, 3.0]),
    ("Strong", [0.0, 0.0, 1.0, 8.0, 35.0, 12.0, 3.0, 4.0]),
    ("Very strong", [0.0, 1.0, 1.0, 8.0, 50.0, 12.0, 3.0, 4.0]),
    ("Extreme", [2350.0, 1.0, 1.0, 8.0, 89.0, 12.0, 3.0, 3.0]),
];
const PLANET_PRESET_KEYS: [&str; 8] = ["offset", "wiener", "psf", "hf_size", "hf", "lf_size", "lf", "noise"];

/// Planetary Wavelets: "Presets:" with its combo, then the rows of the tool. The combo shows the
/// preset the values match, "Custom" otherwise; picking one sets its values (and the X1 noise
/// reduction), every other control keeps its own.
fn planet_wavelets(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    let w = Form::form_width(ui, &["Presets:"]);
    let matches =
        |f: &Form, v: &[f64; 8]| PLANET_PRESET_KEYS.iter().zip(v).all(|(k, x)| (f.f(k) - x).abs() < 1e-6) && f.f("noise_mode") as i64 == 1;
    let current = PLANET_PRESETS.iter().position(|(_, v)| matches(f, v)).map_or_else(|| "custom".to_string(), |i| i.to_string());
    f.form_row(ui, w, "Presets:", |f, ui| {
        let mut options = vec![("custom".to_string(), "Custom".to_string())];
        options.extend(PLANET_PRESETS.iter().enumerate().map(|(i, (n, _))| (i.to_string(), (*n).to_string())));
        let mut pick = current.clone();
        let width = ui.available_width();
        if qt::combo(ui, ("planet.presets", f.id), &mut pick, &options, width - 8.0)
            && pick != current
            && let Some((_, v)) = pick.parse::<usize>().ok().and_then(|i| PLANET_PRESETS.get(i))
        {
            for (k, x) in PLANET_PRESET_KEYS.iter().zip(v) {
                f.set(k, json!(x));
            }
            f.set("noise_mode", json!(1));
        }
    });
}

/// Wavelets Processing: the transform ("Compute wavelets": type and number of layers) and one gain
/// per layer ("Adjust"), as many rows as the layers of the decomposition.
fn wavelets(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    qt::group(ui, "Compute wavelets", |ui| {
        let w = Form::form_width(ui, &["Type:", "Nb of layers:"]);
        f.form_row(ui, w, "Type:", |f, ui| {
            f.combo(ui, "type", None, 160.0);
        });
        f.form_row(ui, w, "Nb of layers:", |f, ui| {
            f.spin(ui, "layers", 70.0);
        });
    });
    qt::group(ui, "Adjust", |ui| {
        let labels = ["Layer 1", "Layer 2", "Layer 3", "Layer 4", "Layer 5", "Layer 6"];
        let w = Form::form_width(ui, &labels);
        let layers = (f.f("layers") as usize).clamp(2, 6);
        for (i, (label, key)) in labels.iter().zip(["w1", "w2", "w3", "w4", "w5", "w6"]).enumerate() {
            if i >= layers {
                f.mark(key);
                continue;
            }
            f.form_row(ui, w, label, |f, ui| {
                f.spin(ui, key, 80.0);
                // The slider covers the useful gains, the spin box the whole range.
                let mut v = f.f(key).min(10.0);
                if qt::slider(ui, &mut v, 0.0, 10.0).changed() {
                    f.set(key, json!((v * 100.0).round() / 100.0));
                }
            });
        }
    });
}

/// `TemperatureTintDialog` (420x120): "Temperature:" and "Tint:" each with the minimum,
/// the slider, the maximum and the value; Preview and "Protect Shadows/Highlights" in the button
/// row.
fn temperature_tint(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    ui.spacing_mut().item_spacing.y = 10.0;
    let w = Form::form_width(ui, &["Temperature:", "Tint:"]);
    let fixed = |ui: &mut Ui, text: &str, width: f32| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(width, qt::ROW_H), egui::Sense::hover());
        ui.painter().text(
            r.left_center(),
            egui::Align2::LEFT_CENTER,
            crate::l10n::t(text),
            egui::FontId::proportional(13.0),
            egui::Color32::WHITE,
        );
    };
    for (label, key) in [("Temperature:", "temperature"), ("Tint:", "tint")] {
        qt::row(ui, |ui| {
            fixed(ui, label, w);
            fixed(ui, "-100", 30.0);
            let value = format!("{:.0}", f.f(key));
            qt::right(ui, |ui| {
                fixed(ui, &value, 40.0);
                fixed(ui, "100", 30.0);
                f.slider(ui, key);
            });
        });
    }
    f.check(ui, "Protect Shadows/Highlights", "protect");
}

/// `BackgroundNeutralizationDialog` (350x100): the instruction, the state of the selection
/// drawn on the image, then Cancel and Apply.
fn background_neutralization(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    for key in ["left", "top", "width", "height"] {
        f.mark(key);
    }
    ui.add(egui::Label::new(crate::l10n::t("Select a background reference on the image by drawing a rectangle.")).wrap());
    let (x, y, w, h) = (f.f("left"), f.f("top"), f.f("width"), f.f("height"));
    let status = if w > 0.0 && h > 0.0 {
        format!("Selection: {w:.0}x{h:.0} at {x:.0},{y:.0}")
    } else {
        "Ready - Please select a background region in the viewer.".to_string()
    };
    qt::label(ui, &status);
}

impl Form<'_> {
    /// A spin box bound to the element `index` of the list `key` (`len` elements, `default` for
    /// the missing ones).
    #[allow(clippy::too_many_arguments)]
    pub fn list_spin(
        &mut self,
        ui: &mut Ui,
        key: &'static str,
        index: usize,
        len: usize,
        default: f64,
        range: (f64, f64),
        decimals: usize,
        step: f64,
        width: f32,
    ) {
        self.mark(key);
        let mut list: Vec<f64> =
            self.values.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
        list.resize(len.max(list.len()), default);
        let mut v = list[index];
        let response = qt::spin(ui, &mut v, range.0, range.1, decimals, step, width);
        let response = self.with_tooltip(response, key);
        if response.changed() {
            list[index] = v;
            self.set(key, json!(list));
        }
    }

    /// The `QComboBox` of the open views for the view parameter `key`.
    pub fn view_combo(&mut self, ui: &mut Ui, key: &'static str, views: &[(u64, String)], width: f32) {
        self.mark(key);
        let options: Vec<(String, String)> = crate::parx::map_collect(views, |(id, t)| (id.to_string(), t.clone()));
        let mut current = self.values.get(key).and_then(Value::as_u64).map(|v| v.to_string()).unwrap_or_default();
        if current.is_empty()
            && let Some((first, _)) = options.first()
        {
            current = first.clone();
            self.set(key, json!(first.parse::<u64>().unwrap_or(0)));
        }
        let (selected, response) = qt::combo_fixed(ui, ("tstar.view", self.id, key), &mut current, &options, width);
        self.with_tooltip(response, key);
        if selected {
            self.set(key, json!(current.parse::<u64>().unwrap_or(0)));
        }
    }
}

/// `ExtractLuminanceDialog` (400x350): "Method:", the "Custom RGB Weights" group (R, G, B,
/// enabled for Custom / Sensor) and the "SNR Settings" group (auto noise or the three sigmas,
/// enabled for SNR); Close and Extract below.
fn extract_luminance(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    qt::row(ui, |ui| {
        qt::label(ui, "Method:");
        let w = ui.available_width();
        f.combo(ui, "method", None, w - 8.0);
    });
    let method = f.f("method") as i64;
    ui.add_enabled_ui(method == 7, |ui| {
        qt::group(ui, crate::l10n::t("Custom RGB Weights"), |ui| {
            qt::row(ui, |ui| {
                for (i, label) in ["R:", "G:", "B:"].into_iter().enumerate() {
                    qt::label(ui, label);
                    f.list_spin(ui, "weights", i, 3, 0.3333, (0.0, 10.0), 4, 0.01, 80.0);
                }
            });
        });
    });
    ui.add_enabled_ui(method == 6, |ui| {
        qt::group(ui, crate::l10n::t("SNR Settings"), |ui| {
            let mut auto = f.values.get("noise").is_none_or(Value::is_null);
            if qt::check(ui, &mut auto, "Auto Estimate Noise").changed() {
                f.set("noise", if auto { Value::Null } else { json!([0.01, 0.01, 0.01]) });
            }
            ui.add_enabled_ui(!auto, |ui| {
                qt::row(ui, |ui| {
                    for (i, label) in ["\u{03C3}R:", "\u{03C3}G:", "\u{03C3}B:"].into_iter().enumerate() {
                        qt::label(ui, label);
                        f.list_spin(ui, "noise", i, 3, 0.01, (0.0, 1.0), 6, 0.0001, 90.0);
                    }
                });
            });
        });
    });
}

/// `RecombineLuminanceDialog` (450x200): "Luminance Source:" (the other open views),
/// "Color Space:", then "Blend:" with its slider and percentage.
fn recombine_luminance(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    qt::row(ui, |ui| {
        qt::label(ui, "Luminance Source:");
        let w = ui.available_width();
        let others: Vec<(u64, String)> = ctx.views.iter().filter(|(id, _)| Some(*id) != ctx.target).cloned().collect();
        f.view_combo(ui, "file", &others, w - 8.0);
    });
    qt::row(ui, |ui| {
        qt::label(ui, "Color Space:");
        let w = ui.available_width();
        f.combo(ui, "colorspace", None, w - 8.0);
    });
    qt::row(ui, |ui| {
        qt::label(ui, "Blend:");
        let pct = format!("{:.0}%", f.f("blend") * 100.0);
        qt::right(ui, |ui| {
            qt::label(ui, &pct);
            f.slider(ui, "blend");
        });
    });
}

/// `DebayerDialog` (350x200): the "Bayer Pattern" group (pattern and the grey "Detected:"
/// label) and the "Interpolation Method" group, then Cancel and Apply.
fn debayer(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    f.mark("detected");
    qt::group(ui, crate::l10n::t("Bayer Pattern"), |ui| {
        qt::row(ui, |ui| {
            let detected =
                format!("{} {}", crate::l10n::t("Detected:"), ctx.bayer.clone().unwrap_or_else(|| crate::l10n::t("(none)").to_string()));
            let tw = Form::form_width(ui, &[&detected]);
            let w = ui.available_width() - tw;
            f.combo(ui, "pattern", None, w - 8.0);
            ui.label(egui::RichText::new(detected).color(egui::Color32::GRAY));
        });
    });
    qt::group(ui, crate::l10n::t("Interpolation Method"), |ui| {
        qt::row(ui, |ui| f.combo(ui, "method", None, 140.0));
    });
}

/// `CBEDialog` ("Catalog Background Extraction", min width 380): the form with "HiPS
/// Survey:" and "Smoothing Scale:", "Protect Stars" and "Output Background
/// Map"; Clear Cache, then Cancel, Close and Apply.
fn cbe(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    let w = Form::form_width(ui, &["HiPS Survey:", "Smoothing Scale:"]);
    f.form_row(ui, w, "HiPS Survey:", |f, ui| {
        let width = ui.available_width();
        let labels: &[(&str, &str)] = &[
            ("CDS/P/DSS2/red", "DSS2 Red (Optical)"),
            ("CDS/P/DSS2/color", "DSS2 Color (Optical)"),
            ("simg.de/P/NSNS/DR0_2/vc", "NSNS (Optical, northern sky)"),
            ("", "Reference image on disk"),
        ];
        f.combo(ui, "survey", Some(labels), width - 8.0);
    });
    // The file of the AstroT addition: only with "Reference image on disk" chosen.
    f.mark("reference");
    if f.s("survey").is_empty() {
        f.file_field(ui, "reference");
    }
    f.form_row(ui, w, "Smoothing Scale:", |f, ui| f.spin(ui, "smoothing", 90.0));
    f.check(ui, "Protect Stars", "protect_stars");
    f.check(ui, "Output Background Map", "gradient");
}

impl Form<'_> {
    /// A `QLineEdit` bound to the text `key`, the rest of the row wide.
    pub fn line_edit(&mut self, ui: &mut Ui, key: &'static str, width: f32, hint: &str) {
        self.mark(key);
        let mut text = self.s(key);
        let r = ui.add_sized(
            [width, qt::ROW_H],
            egui::TextEdit::singleline(&mut text).hint_text(crate::l10n::t(hint)).margin(egui::Margin::symmetric(4, 3)),
        );
        let r = self.with_tooltip(r, key);
        if r.changed() {
            self.set(key, json!(text));
        }
    }

    /// A file field: the path and the "Browse..." button that opens the file dialog of the system.
    pub fn file_field(&mut self, ui: &mut Ui, key: &'static str) {
        qt::row(ui, |ui| {
            let w = ui.available_width() - qt::button_room(ui, "Browse...") - 4.0;
            self.line_edit(ui, key, w, "");
            if qt::button(ui, "Browse...", false).clicked() {
                self.pick = Some(key);
            }
        });
    }

    /// A `QRadioButton` of a boolean parameter: checked when `key` has the value `on`.
    pub fn radio(&mut self, ui: &mut Ui, text: &str, key: &'static str, on: bool) {
        self.mark(key);
        let response = ui.radio(self.b(key) == on, crate::l10n::t(text));
        let response = self.with_tooltip(response, key);
        if response.clicked() {
            self.set(key, json!(on));
        }
    }

    /// A slider with its value in the label above it ("Stellar Amount: 0.50").
    pub fn labelled_slider(&mut self, ui: &mut Ui, text: &str, key: &'static str, decimals: usize) {
        self.value_label(ui, text, key, decimals);
        self.slider(ui, key);
    }
}

/// `GraXpertDialog` (350x250): the "Operation" group (Background Extraction or Denoise),
/// the form with "Smoothing/Strength:" (the smoothing of the extraction or the strength of the
/// denoise) and "AI Model:" (denoise only), then "Use GPU Acceleration"; Cancel and OK.
fn graxpert(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    qt::group(ui, crate::l10n::t("Operation"), |ui| {
        f.radio(ui, crate::l10n::t("Background Extraction"), "denoise", false);
        f.radio(ui, crate::l10n::t("Denoise"), "denoise", true);
    });
    let denoise = f.b("denoise");
    let w = Form::form_width(ui, &["Smoothing/Strength:", "AI Model:"]);
    let key = if denoise { "strength" } else { "smoothing" };
    f.mark("smoothing");
    f.mark("strength");
    f.form_row(ui, w, "Smoothing/Strength:", |f, ui| f.spin(ui, key, 90.0));
    ui.add_enabled_ui(denoise, |ui| f.form_combo(ui, w, "AI Model:", "ai_version"));
    f.check(ui, "Use GPU Acceleration", "gpu");
}

/// The Cosmic Clarity dialog: the "Parameters" grid with the controls of the chosen mode only
/// (sharpen, denoise, both, super resolution, satellite, DarkStar, aberration correction),
/// Cancel and OK.
fn cosmic_clarity(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    let mode = f.f("mode") as i64;
    let (sharpen, denoise, superres, satellite) = (mode == 0 || mode == 2, mode == 1 || mode == 2, mode == 3, mode == 4);
    let (darkstar, stretchable) = (mode == 5, matches!(mode, 0 | 1 | 2 | 6));
    qt::group(ui, crate::l10n::t("Parameters"), |ui| {
        let w = Form::form_width(
            ui,
            &["Sharpening Mode:", "Denoise Mode:", "Mode:", "Scale:", "Stellar Correction:", "Star Removal Mode:", "Processing Path:"],
        );
        f.form_combo(ui, w, "Mode:", "mode");
        if sharpen {
            f.form_combo(ui, w, "Sharpening Mode:", "sharpenmode");
            f.form_combo(ui, w, "Stellar Correction:", "stellarcorrect");
            qt::row(ui, |ui| {
                f.check(ui, "Sharpen Channels Separately", "separate_sharpen");
                ui.add_space(12.0);
                f.check(ui, "Auto Detect PSF", "autopsf");
            });
            f.labelled_slider(ui, "Non-Stellar PSF:", "psf", 1);
            f.labelled_slider(ui, "Stellar Amount:", "stellar", 2);
            f.labelled_slider(ui, "Non-Stellar Amount:", "nonstellar", 2);
        }
        if denoise {
            f.labelled_slider(ui, "Luminance Denoise:", "luma", 2);
            f.labelled_slider(ui, "Color Denoise:", "color", 2);
            f.form_combo(ui, w, "Denoise Mode:", "denoisemode");
            f.form_row(ui, w, "", |f, ui| f.check(ui, "Process RGB Separately", "separate_denoise"));
        }
        if superres {
            f.form_combo(ui, w, "Scale:", "scale");
        }
        if satellite {
            f.form_combo(ui, w, "Satellite Mode:", "satmode");
            f.form_row(ui, w, "", |f, ui| f.check(ui, "Clip Satellite Trail to 0.000", "sat_clip"));
            f.labelled_slider(ui, "Clipping Sensitivity (lower = more aggressive):", "sat_sensitivity", 2);
        }
        if darkstar {
            f.form_combo(ui, w, "Star Removal Mode:", "starmode");
            f.form_combo(ui, w, "Processing Path:", "processing");
        }
        if !superres {
            qt::row(ui, |ui| {
                f.check(ui, "Use GPU", "gpu");
                if stretchable {
                    ui.add_space(12.0);
                    f.check(ui, "Temporary Stretch", "tempstretch");
                }
            });
        }
    });
    // The controls of the other modes are part of the dialog, hidden.
    for key in [
        "sharpenmode",
        "separate_sharpen",
        "autopsf",
        "psf",
        "stellar",
        "nonstellar",
        "luma",
        "color",
        "denoisemode",
        "separate_denoise",
        "scale",
        "satmode",
        "sat_clip",
        "sat_sensitivity",
        "stellarcorrect",
        "tempstretch",
        "starmode",
        "processing",
        "gpu",
    ] {
        f.mark(key);
    }
}

/// `StarNetDialog` (300x200, opened 100 px wider): the "Parameters" group with "Linear
/// Data (Pre-stretch)", "Generate Star Mask", "Use GPU" and "Stride:"; Close and Run.
fn starnet(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    qt::group(ui, crate::l10n::t("Parameters"), |ui| {
        f.check(ui, "Linear Data (Pre-stretch)", "linear");
        f.check(ui, "Generate Star Mask", "mask");
        qt::row(ui, |ui| {
            qt::label(ui, "Stride:");
            let w = ui.available_width();
            f.spin(ui, "stride", w);
        });
    });
}

/// `RARDialog` (400x300): the "Model" group (path, Browse..., the download of the latest
/// model) and the "Parameters" grid (Patch Size, Overlap, Provider); the credit, Close and Run.
fn rar(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    qt::group(ui, crate::l10n::t("Model"), |ui| {
        f.file_field(ui, "model");
        let w = ui.available_width();
        if ui.add_sized([w, qt::ROW_H], egui::Button::new(crate::l10n::t("Download Latest Model (GitHub)"))).clicked() {
            f.exec = Some("download_rar");
        }
    });
    qt::group(ui, crate::l10n::t("Parameters"), |ui| {
        let w = Form::form_width(ui, &["Patch Size:", "Overlap:", "Provider:"]);
        f.form_row(ui, w, "Patch Size:", |f, ui| {
            let fw = ui.available_width();
            f.spin(ui, "patch", fw);
        });
        f.form_row(ui, w, "Overlap:", |f, ui| {
            let fw = ui.available_width();
            f.spin(ui, "overlap", fw);
        });
        let labels: &[(&str, &str)] =
            &[("Auto", "Auto"), ("CPU", "CPU"), ("CUDA", "CUDA"), ("DirectML", "DirectML"), ("CoreML", "CoreML"), ("WebGPU", "WebGPU")];
        f.form_row(ui, w, "Provider:", |f, ui| {
            let fw = ui.available_width();
            f.combo(ui, "provider", Some(labels), fw - 8.0);
        });
    });
}

/// The view state of a `CurvesGraph` (`m_logScale`, `m_showGrid`, the dragged and the hovered
/// point), kept in the memory of the interface for its window.
#[derive(Debug, Clone, Copy, Default)]
struct CurvesView {
    log: bool,
    hide_grid: bool,
    drag: Option<usize>,
    hover: Option<usize>,
    pointer: Option<(f32, f32)>,
}

fn curve_points(f: &Form) -> Vec<(f64, f64)> {
    let nums: Vec<f64> = f.s("points").split(',').filter_map(|t| t.trim().parse().ok()).collect();
    let pts: Vec<(f64, f64)> = nums.as_chunks::<2>().0.iter().map(|c| (c[0], c[1])).collect();
    if pts.len() < 2 { vec![(0.0, 0.0), (1.0, 1.0)] } else { pts }
}

fn store_points(f: &mut Form, pts: &[(f64, f64)]) {
    let text: Vec<String> = crate::parx::map_collect(pts, |(x, y)| format!("{x:.4},{y:.4}"));
    f.set("points", json!(text.join(",")));
}

/// The graph of a tone curve, `h` px tall: the histogram of the image through the curve, the curve
/// and its points. A click adds a point, a drag moves it, a right click takes it away. True when the
/// points changed.
#[allow(clippy::too_many_arguments)]
fn curve_graph(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx, view: &mut CurvesView, pts: &mut Vec<(f64, f64)>, akima: bool, h: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::click_and_drag());
    f.notes.push(("graph", rect));
    let p = ui.painter_at(rect);
    let (w, hh) = (rect.width(), rect.height());
    let to_screen = |x: f64, y: f64| egui::pos2(rect.min.x + x as f32 * w, rect.max.y - y as f32 * hh);
    p.rect_filled(rect, egui::CornerRadius::ZERO, egui::Color32::BLACK);
    if !view.hide_grid {
        for i in 1..4 {
            let (x, y) = (rect.min.x + i as f32 * w / 4.0, rect.min.y + i as f32 * hh / 4.0);
            let s = egui::Stroke::new(1.0, egui::Color32::from_gray(100));
            p.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], s);
            p.line_segment([egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)], s);
        }
        for i in (1..8).step_by(2) {
            let (x, y) = (rect.min.x + i as f32 * w / 8.0, rect.min.y + i as f32 * hh / 8.0);
            let s = egui::Stroke::new(1.0, egui::Color32::from_gray(60));
            p.extend(egui::Shape::dashed_line(&[egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], s, 4.0, 3.0));
            p.extend(egui::Shape::dashed_line(&[egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)], s, 4.0, 3.0));
        }
    }
    p.line_segment([rect.left_bottom(), rect.right_top()], egui::Stroke::new(1.0, egui::Color32::from_gray(80)));
    let spline = if akima { astrot_color::color_math::akima_fit(pts) } else { astrot_color::color_math::spline_fit(pts) };
    // The histogram of the frame through the curve (`m_uiHist`), one filled area per channel.
    if let Some(hist) = &ctx.hist {
        let colours = [egui::Color32::from_rgb(255, 80, 80), egui::Color32::from_rgb(80, 255, 80), egui::Color32::from_rgb(80, 80, 255)];
        let scale = |v: f32| crate::histplot::scaled(v, view.log);
        let cols = w.max(1.0) as usize;
        let through = |x: f64| astrot_color::color_math::spline_eval(x, &spline);
        let columns: Vec<Vec<f32>> = crate::parx::map_collect(&hist[..], |bins| {
            crate::histplot::columns(bins, Some(&through), (0.0, 1.0), cols).into_iter().map(scale).collect()
        });
        let max = columns.iter().flat_map(|b| b.iter()).copied().fold(0.0f32, f32::max);
        if max > 0.0 {
            // Column heights of each channel, one per pixel of the graph.
            let heights: Vec<Vec<f32>> = columns.iter().map(|b| b.iter().map(|v| v / max * hh).collect()).collect();
            // `CompositionMode_Screen` of the fills (alpha 60 over black): every band of a column
            // gets the screen sum of the channels that cover it.
            let fill = |c: usize| colours[c % 3].linear_multiply(60.0 / 255.0);
            let screen = |a: egui::Color32, b: egui::Color32| {
                let s = |x: u8, y: u8| 255 - ((255 - x as u16) * (255 - y as u16) / 255) as u8;
                egui::Color32::from_rgb(s(a.r(), b.r()), s(a.g(), b.g()), s(a.b(), b.b()))
            };
            for px in 0..cols {
                let mut hs: Vec<(f32, usize)> = heights.iter().enumerate().map(|(c, h)| (h[px], c)).collect();
                hs.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut below = 0.0f32;
                for (k, (top, _)) in hs.iter().enumerate() {
                    if *top > below {
                        let colour = hs[k..].iter().map(|(_, c)| fill(*c)).fold(egui::Color32::BLACK, screen);
                        let x = rect.min.x + px as f32;
                        let r = egui::Rect::from_min_max(egui::pos2(x, rect.max.y - top), egui::pos2(x + 1.0, rect.max.y - below));
                        p.rect_filled(r, egui::CornerRadius::ZERO, colour);
                        below = *top;
                    }
                }
            }
            for (c, h) in heights.iter().enumerate() {
                let col = colours[c % 3];
                let line: Vec<egui::Pos2> =
                    h.iter().enumerate().map(|(px, v)| egui::pos2(rect.min.x + px as f32, rect.max.y - v)).collect();
                p.add(egui::Shape::line(
                    line,
                    egui::Stroke::new(1.2, egui::Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 200)),
                ));
            }
        }
    }
    let curve: Vec<egui::Pos2> =
        (0..=w as usize).map(|i| i as f64 / w as f64).map(|x| to_screen(x, astrot_color::color_math::spline_eval(x, &spline))).collect();
    p.add(egui::Shape::line(curve, egui::Stroke::new(2.0, egui::Color32::from_rgb(250, 128, 114))));
    // --- the mouse ---
    let to_curve = |pos: egui::Pos2| (((pos.x - rect.min.x) / w) as f64, (1.0 - (pos.y - rect.min.y) / hh) as f64);
    let nearest = |pts: &[(f64, f64)], (mx, my): (f64, f64)| {
        pts.iter()
            .enumerate()
            .map(|(i, (x, y))| (i, ((x - mx).powi(2) + (y - my).powi(2)).sqrt()))
            .filter(|(_, d)| *d < 0.05)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    };
    let mut moved = false;
    if let Some(pos) = resp.hover_pos() {
        let m = to_curve(pos);
        view.pointer = Some((m.0 as f32, m.1 as f32));
        if view.drag.is_none() {
            view.hover = nearest(pts, m);
        }
    }
    if resp.secondary_clicked()
        && let Some(pos) = resp.interact_pointer_pos()
        && let Some(i) = nearest(pts, to_curve(pos)).filter(|i| *i > 0 && *i + 1 < pts.len())
    {
        pts.remove(i);
        moved = true;
    }
    let pressed = ui.input(|i| i.pointer.primary_pressed());
    if pressed
        && resp.hovered()
        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
    {
        let m = to_curve(pos);
        match nearest(pts, m) {
            Some(i) => view.drag = Some(i),
            None => {
                pts.push(m);
                pts.sort_by(|a, b| a.0.total_cmp(&b.0));
                view.drag = pts.iter().position(|q| (q.0 - m.0).abs() < 1e-5);
                moved = true;
            }
        }
    }
    if let Some(i) = view.drag {
        if ui.input(|i| i.pointer.primary_down()) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let (mut mx, my) = to_curve(pos);
                mx = mx.clamp(0.0, 1.0);
                if i > 0 {
                    mx = mx.max(pts[i - 1].0 + 0.0001);
                }
                if i + 1 < pts.len() {
                    mx = mx.min(pts[i + 1].0 - 0.0001);
                }
                if i < pts.len() && pts[i] != (mx, my.clamp(0.0, 1.0)) {
                    pts[i] = (mx, my.clamp(0.0, 1.0));
                    moved = true;
                }
            }
        } else {
            view.drag = None;
        }
    }
    for (i, (x, y)) in pts.iter().enumerate() {
        let c = to_screen(*x, *y);
        let r = egui::Rect::from_center_size(c, egui::vec2(6.0, 6.0));
        if Some(i) == view.drag || Some(i) == view.hover {
            p.rect_filled(r, egui::CornerRadius::ZERO, egui::Color32::GREEN);
        }
        p.rect_stroke(r, egui::CornerRadius::ZERO, egui::Stroke::new(1.0, egui::Color32::GREEN), egui::StrokeKind::Middle);
    }
    moved
}

/// VeraLux Curves: the channel, the graph of its curve and the luminance range it works in. Every
/// channel keeps its own curve and range.
fn veralux_curves(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    const CHANNELS: [(&str, &str, &str); 7] = [
        ("rgbk", "range_rgbk", "RGB/K"),
        ("r", "range_r", "Red"),
        ("g", "range_g", "Green"),
        ("b", "range_b", "Blue"),
        ("l", "range_l", "Luminance (Lab L)"),
        ("s", "range_s", "Saturation (HSV)"),
        ("c", "range_c", "Chroma (Lab)"),
    ];
    for (curve, range, _) in CHANNELS {
        f.mark(curve);
        f.mark(range);
    }
    let channel_id = egui::Id::unique(("veralux.channel", f.id));
    let mut channel: usize = ui.data(|d| d.get_temp(channel_id)).unwrap_or(0);
    qt::row(ui, |ui| {
        qt::label(ui, "Channel:");
        let options: Vec<(String, String)> = CHANNELS.iter().enumerate().map(|(i, c)| (i.to_string(), c.2.to_string())).collect();
        let mut pick = channel.to_string();
        let w = ui.available_width() - 8.0;
        if qt::combo(ui, ("veralux.channel", f.id), &mut pick, &options, w) {
            channel = pick.parse().unwrap_or(0).min(CHANNELS.len() - 1);
        }
    });
    ui.data_mut(|d| d.insert_temp(channel_id, channel));
    let (curve, range, _) = CHANNELS[channel];
    let mut pts: Vec<(f64, f64)> = f
        .s(curve)
        .split(';')
        .filter_map(|p| p.split_once(':'))
        .filter_map(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?)))
        .collect();
    if pts.len() < 2 {
        pts = vec![(0.0, 0.0), (1.0, 1.0)];
    }
    let mem_id = egui::Id::unique(("curves.view", f.id, channel));
    let mut view: CurvesView = ui.data(|d| d.get_temp(mem_id)).unwrap_or_default();
    let below = 6.0 * qt::ROW_H + 9.0 * qt::SPACING + 31.0;
    let h = (ui.available_height() - below - ctx.reserve).max(120.0);
    // The run draws a line through two points and an Akima spline through more.
    let akima = pts.len() > 2;
    if curve_graph(f, ui, ctx, &mut view, &mut pts, akima, h) {
        let text: Vec<String> = pts.iter().map(|(x, y)| format!("{x:.5}:{y:.5}")).collect();
        let identity = pts.len() == 2 && pts[0] == (0.0, 0.0) && pts[1] == (1.0, 1.0);
        f.set(curve, json!(if identity { "0:0;1:1".to_string() } else { text.join(";") }));
    }
    let (px, py) = view.pointer.unwrap_or((0.0, 0.0));
    qt::label(ui, &format!("Point: x={:.3}, y={:.3}", px.clamp(0.0, 1.0), py.clamp(0.0, 1.0)));
    ui.data_mut(|d| d.insert_temp(mem_id, view));
    qt::group(ui, crate::l10n::t("Luminance Range"), |ui| {
        let written: Vec<f64> = f.s(range).split(',').filter_map(|v| v.trim().parse().ok()).collect();
        let mut on = written.len() >= 2;
        let mut v = [0, 1, 2].map(|i| written.get(i).copied().unwrap_or([0.0, 1.0, 0.25][i]));
        let mut changed = qt::check(ui, &mut on, "Limit the curve to a luminance range").changed();
        let labels = ["Low:", "High:", "Feather:"];
        let lw = Form::form_width(ui, &labels);
        ui.add_enabled_ui(on, |ui| {
            for (label, v) in labels.into_iter().zip(&mut v) {
                changed |= value_slider(f, ui, lw, label, v, (0.0, 1.0), 2);
            }
        });
        if changed {
            f.set(range, json!(if on { format!("{:.2},{:.2},{:.2}", v[0], v[1], v[2]) } else { String::new() }));
        }
    });
}

/// `CurvesDialog` (650x500): the Log and Grid toggles and the R, G, B channel toggles, the
/// `CurvesGraph` (black, quarter grid and dashed eighths, the identity diagonal, the histogram of
/// the frame through the curve, the salmon spline and the green control points: a left click
/// adds or drags a point, a right click removes it), the "Point:" line; Reset and Preview, then
/// Cancel and Apply.
fn curves(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let mem_id = egui::Id::unique(("curves.view", f.id));
    let mut view: CurvesView = ui.data(|d| d.get_temp(mem_id)).unwrap_or_default();
    // --- the toggles ---
    qt::row(ui, |ui| {
        let toggle = |ui: &mut Ui, text: &str, on: bool, fill: egui::Color32| {
            let rich = egui::RichText::new(crate::l10n::t(text)).color(if on && fill != qt::BUTTON_FACE {
                egui::Color32::BLACK
            } else {
                egui::Color32::WHITE
            });
            let rich = if on && fill != qt::BUTTON_FACE { rich.strong() } else { rich };
            ui.add(egui::Button::new(rich).fill(if on { fill } else { qt::BUTTON_FACE }).min_size(egui::vec2(30.0, 30.0))).clicked()
        };
        if toggle(ui, "Log", view.log, qt::HIGHLIGHT) {
            view.log = !view.log;
        }
        if toggle(ui, "Grid", !view.hide_grid, qt::HIGHLIGHT) {
            view.hide_grid = !view.hide_grid;
        }
        let ch = f.s("channels");
        let rgb_only = ch.chars().all(|c| matches!(c, 'r' | 'g' | 'b'));
        let mut set = [ch.contains('r'), ch.contains('g'), ch.contains('b')];
        if !rgb_only {
            set = [false; 3];
        }
        let colours = [egui::Color32::from_rgb(255, 0, 0), egui::Color32::from_rgb(0, 255, 0), egui::Color32::from_rgb(0, 0, 255)];
        let mut flipped = false;
        for (i, name) in ["R", "G", "B"].into_iter().enumerate() {
            if toggle(ui, name, set[i], colours[i]) {
                set[i] = !set[i];
                flipped = true;
            }
        }
        if flipped {
            let s: String = ["r", "g", "b"].iter().zip(set).filter(|(_, on)| *on).map(|(c, _)| *c).collect();
            f.set("channels", json!(if s.is_empty() { "rgb".to_string() } else { s }));
        }
    });
    // --- the graph ---
    f.mark("points");
    let h = (ui.available_height() - 2.0 * qt::ROW_H - 3.0 * qt::SPACING - ctx.reserve).max(120.0);
    let mut pts = curve_points(f);
    let akima = f.s("interp") == "akima";
    if curve_graph(f, ui, ctx, &mut view, &mut pts, akima, h) {
        store_points(f, &pts);
    }
    let (px, py) = view.pointer.unwrap_or((0.0, 0.0));
    qt::label(ui, &format!("Point: x={:.3}, y={:.3}", px.clamp(0.0, 1.0), py.clamp(0.0, 1.0)));
    ui.data_mut(|d| d.insert_temp(mem_id, view));
}

/// The view state of the histogram of `HistogramStretchDialog`: the zoom level (1..100) and the
/// horizontal scroll of the zoomed histogram.
#[derive(Debug, Clone, Copy)]
struct HistView {
    zoom: i32,
    scroll: f32,
}

impl Default for HistView {
    fn default() -> Self {
        Self { zoom: 1, scroll: 0.0 }
    }
}

/// `histogramZoomScaleFromLevel`: level 1..100 to 1x..100x on a logarithmic scale.
fn hist_zoom_scale(level: i32) -> f64 {
    let t = (level.clamp(1, 100) - 1) as f64 / 99.0;
    (100f64.ln() * t).exp()
}

/// Draws a `HistogramWidget` into `rect`: the grid, the ghost of the frame the dialog opened on
/// (dotted grey), the histogram through `lut` and the transfer curve. `x0..x1` is the part of
/// the [0, 1] range the zoom shows.
fn draw_histogram_widget(
    ui: &Ui,
    rect: egui::Rect,
    hist: Option<&Vec<Vec<f32>>>,
    lut: &dyn Fn(f64) -> f64,
    mask: [bool; 3],
    (x0, x1): (f64, f64),
) {
    let p = ui.painter_at(rect);
    let (w, h) = (rect.width(), rect.height());
    p.rect_filled(rect, egui::CornerRadius::ZERO, egui::Color32::from_rgb(20, 20, 20));
    for k in 1..4 {
        let (x, y) = (rect.min.x + k as f32 * w / 4.0, rect.min.y + k as f32 * h / 4.0);
        p.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], egui::Stroke::new(1.0, egui::Color32::from_gray(60)));
        p.line_segment([egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)], egui::Stroke::new(1.0, egui::Color32::from_gray(60)));
    }
    for k in (1..8).step_by(2) {
        let x = rect.min.x + k as f32 * w / 8.0;
        p.extend(egui::Shape::dashed_line(
            &[egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)],
            egui::Stroke::new(1.0, egui::Color32::from_gray(40)),
            1.0,
            2.0,
        ));
    }
    let cols = w.max(1.0) as usize;
    let at = |px: usize| x0 + (x1 - x0) * px as f64 / cols as f64;
    if let Some(hist) = hist {
        // The ghost: the frame as the dialog opened on it.
        let ghost: Vec<Vec<f32>> = crate::parx::map_collect(&hist[..], |b| crate::histplot::columns(b, None, (x0, x1), cols));
        let gmax = ghost.iter().flat_map(|b| b.iter()).copied().fold(0.0f32, f32::max);
        for b in &ghost {
            crate::histplot::paint(
                &p,
                rect,
                b,
                gmax,
                egui::Color32::from_gray(100),
                0,
                Some(egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(100, 100, 100, 120))),
            );
        }
        // The frame through the transfer function, on the active channels.
        let mapped: Vec<Vec<f32>> = hist
            .iter()
            .enumerate()
            .map(|(c, bins)| {
                let through: Option<&dyn Fn(f64) -> f64> = if mask.get(c).copied().unwrap_or(true) { Some(lut) } else { None };
                crate::histplot::columns(bins, through, (x0, x1), cols)
            })
            .collect();
        let max = mapped.iter().flat_map(|b| b.iter()).copied().fold(0.0f32, f32::max);
        let mono = mapped.len() == 1;
        let colours = [egui::Color32::from_rgb(255, 80, 80), egui::Color32::from_rgb(80, 255, 80), egui::Color32::from_rgb(80, 80, 255)];
        for (c, b) in mapped.iter().enumerate() {
            let col = if mono { egui::Color32::WHITE } else { colours[c % 3] };
            let line = egui::Stroke::new(1.2, egui::Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 200));
            crate::histplot::paint(&p, rect, b, max, col, 60, Some(line));
        }
    }
    p.line_segment([rect.left_bottom(), rect.right_top()], egui::Stroke::new(1.0, egui::Color32::from_gray(100)));
    let curve: Vec<egui::Pos2> =
        (0..cols).map(|px| egui::pos2(rect.min.x + px as f32, rect.max.y - lut(at(px)).clamp(0.0, 1.0) as f32 * h)).collect();
    p.add(egui::Shape::line(curve, egui::Stroke::new(2.0, egui::Color32::from_rgb(255, 150, 100))));
}

/// A `QToolButton` with `setAutoRepeat(true)`: one step on the press, then, held, one step every
/// `interval_ms` once `delay_ms` has passed. Returns the steps of this frame.
fn repeat_button(ui: &mut Ui, text: &str, tip: &str, delay_ms: f64, interval_ms: f64) -> i32 {
    let r = ui.add(egui::Button::new(text).min_size(egui::vec2(24.0, qt::ROW_H))).on_hover_text(crate::l10n::t(tip));
    let id = r.id.with("auto_repeat");
    let now = ui.input(|i| i.time);
    let mut steps = 0;
    if r.is_pointer_button_down_on() {
        // (time of the press, time of the last step)
        let state: Option<(f64, f64)> = ui.data(|d| d.get_temp(id));
        match state {
            None => {
                steps = 1;
                ui.data_mut(|d| d.insert_temp(id, (now, now)));
            }
            Some((pressed, last)) => {
                if now - pressed >= delay_ms / 1000.0 {
                    let due = ((now - last) / (interval_ms / 1000.0)).floor() as i32;
                    if due > 0 {
                        steps = due;
                        ui.data_mut(|d| d.insert_temp(id, (pressed, last + f64::from(due) * interval_ms / 1000.0)));
                    }
                }
            }
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(interval_ms as u64 / 2));
    } else {
        ui.data_mut(|d| d.remove::<(f64, f64)>(id));
    }
    steps
}

/// `HistogramStretchDialog` ("Histogram Stretch", 520x600): the zoom bar (-, the scale,
/// +, 1:1), the histogram widget and its scroll bar, the R G B toggles and Auto Stretch, the
/// clipping line, the "Parameters" group (Shadows, Midtones, Highlights: slider and spin box),
/// Preview; Reset, Cancel and Apply.
fn histogram(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    // The shadows of a linear image sit in the fourth decimal and beyond.
    f.decimals.extend([("shadows", 7), ("midtones", 7), ("highlights", 7)]);
    let mem_id = egui::Id::unique(("hist.view", f.id));
    let mut view: HistView = ui.data(|d| d.get_temp(mem_id)).unwrap_or_default();
    ui.spacing_mut().item_spacing.y = 10.0;
    qt::row(ui, |ui| {
        qt::label(ui, "Zoom:");
        // `setAutoRepeatDelay(300)`, `setAutoRepeatInterval(50)`
        view.zoom = (view.zoom - repeat_button(ui, "-", "Zoom Out", 300.0, 50.0)).max(1);
        qt::label(ui, &format!("{:.2}x", hist_zoom_scale(view.zoom)));
        view.zoom = (view.zoom + repeat_button(ui, "+", "Zoom In", 300.0, 50.0)).min(100);
        if ui.button("1:1").clicked() {
            view.zoom = 1;
            view.scroll = 0.0;
        }
    });
    let scale = hist_zoom_scale(view.zoom);
    let span = 1.0 / scale;
    view.scroll = view.scroll.clamp(0.0, (1.0 - span) as f32);
    let x0 = view.scroll as f64;
    let mask: Vec<bool> = f
        .values
        .get("channels")
        .and_then(Value::as_array)
        .map(|a| crate::parx::map_collect(&a[..], |v| v.as_bool().unwrap_or(true)))
        .unwrap_or_else(|| vec![true; 3]);
    let mask = [mask.first().copied().unwrap_or(true), mask.get(1).copied().unwrap_or(true), mask.get(2).copied().unwrap_or(true)];
    let (lo, mid, hi) = (f.f("shadows"), f.f("midtones"), f.f("highlights"));
    let lut = move |x: f64| f64::from(astrot_stretch::mtf::mtf(x as f32, mid as f32, lo as f32, hi as f32));
    // Below the histogram: the scroll bar, the toggles, the clipping line, the Parameters group
    // and the buttons, with the 10 px spacing of the dialog.
    let below = 10.0 + 30.0 + qt::ROW_H + (3.0 * qt::ROW_H + 2.0 * qt::SPACING + 31.0) + qt::ROW_H + 6.0 * 10.0;
    let gh = (ui.available_height() - below - ctx.reserve).max(90.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), gh), egui::Sense::hover());
    f.notes.push(("histogram", rect));
    draw_histogram_widget(ui, rect, ctx.hist.as_deref(), &lut, mask, (x0, x0 + span));
    // The 10 px scroll bar of the zoomed histogram.
    let (bar, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 10.0), egui::Sense::click_and_drag());
    ui.painter().rect_filled(bar, egui::CornerRadius::same(5), egui::Color32::from_rgb(0x2b, 0x2b, 0x2b));
    let handle = egui::Rect::from_min_size(
        egui::pos2(bar.min.x + view.scroll * bar.width(), bar.min.y),
        egui::vec2((span as f32 * bar.width()).max(20.0), 10.0),
    );
    ui.painter().rect_filled(handle, egui::CornerRadius::same(5), egui::Color32::from_rgb(0x55, 0x55, 0x55));
    if resp.dragged() {
        view.scroll += resp.drag_delta().x / bar.width();
    }
    qt::row(ui, |ui| {
        let colours = [egui::Color32::from_rgb(255, 0, 0), egui::Color32::from_rgb(0, 255, 0), egui::Color32::from_rgb(0, 0, 255)];
        let mut m = mask;
        let mut flipped = false;
        for (i, name) in ["R", "G", "B"].into_iter().enumerate() {
            let rich = egui::RichText::new(crate::l10n::t(name)).color(if m[i] { egui::Color32::BLACK } else { egui::Color32::WHITE });
            let rich = if m[i] { rich.strong() } else { rich };
            if ui
                .add(egui::Button::new(rich).fill(if m[i] { colours[i] } else { qt::BUTTON_FACE }).min_size(egui::vec2(30.0, 30.0)))
                .clicked()
            {
                m[i] = !m[i];
                flipped = true;
            }
        }
        if flipped {
            f.set("channels", json!(m));
        }
        qt::right(ui, |ui| {
            let r = qt::button(ui, "Auto Stretch", false)
                .on_hover_text(crate::l10n::t("Compute optimal stretch parameters from image statistics"));
            f.notes.push(("autostretch", r.rect));
            if r.clicked() {
                f.action = Some("auto_stretch");
            }
        });
    });
    clip_line(ui, ctx.clip);
    qt::group(ui, crate::l10n::t("Parameters"), |ui| {
        ui.spacing_mut().item_spacing.y = qt::SPACING;
        let w = Form::form_width(ui, &["Shadows:", "Midtones:", "Highlights:"]);
        for (label, key) in [("Shadows:", "shadows"), ("Midtones:", "midtones"), ("Highlights:", "highlights")] {
            f.form_row(ui, w, label, |f, ui| {
                qt::right(ui, |ui| {
                    f.spin(ui, key, 104.0);
                    f.slider(ui, key);
                });
            });
        }
    });
    ui.data_mut(|d| d.insert_temp(mem_id, view));
}

impl Form<'_> {
    /// A checkable `QToolButton` bound to the boolean `key` (`default` when the key is unset).
    pub fn tool_toggle(
        &mut self,
        ui: &mut Ui,
        text: &str,
        key: &'static str,
        default: bool,
        fill: egui::Color32,
        size: f32,
    ) -> egui::Response {
        let on = self.values.get(key).and_then(Value::as_bool).unwrap_or(default);
        let colored = fill != qt::HIGHLIGHT;
        let rich = egui::RichText::new(crate::l10n::t(text)).color(if on && colored { egui::Color32::BLACK } else { egui::Color32::WHITE });
        let rich = if on && colored { rich.strong() } else { rich };
        let r = ui.add(egui::Button::new(rich).fill(if on { fill } else { qt::BUTTON_FACE }).min_size(egui::vec2(size, size)));
        let r = self.with_tooltip(r, key);
        if r.clicked() {
            self.set(key, json!(!on));
        }
        r
    }
}

/// `GHSDialog` ("Generalized Hyperbolic Stretch", 450x650): the zoom bar with
/// "Logarithmic", the histogram widget (the frame through the stretch over the ghost of the
/// frame the dialog opened on, the transfer curve) and its scroll bar, the R G B, Grid and Curve
/// toggles, the clipping line, the "Stretch Mode" group (mode, colour model), the "Parameters"
/// grid (D, B, SP, LP, HP, BP), "Clip Mode:" with Preview; Reset, the credit and the green Apply.
/// A rectangle drawn on the image sets the symmetry point to the mean of the area.
fn ghs(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let mem_id = egui::Id::unique(("ghs.view", f.id));
    let mut view: HistView = ui.data(|d| d.get_temp(mem_id)).unwrap_or_default();
    qt::row(ui, |ui| {
        qt::label(ui, "Zoom:");
        // `setAutoRepeatDelay(400)`, `setAutoRepeatInterval(50)`
        view.zoom = (view.zoom - repeat_button(ui, "-", "Zoom Out", 400.0, 50.0)).max(1);
        qt::label(ui, &format!("{:.2}x", hist_zoom_scale(view.zoom)));
        view.zoom = (view.zoom + repeat_button(ui, "+", "Zoom In", 400.0, 50.0)).min(100);
        if ui.button("1:1").on_hover_text(crate::l10n::t("Reset zoom to 1")).clicked() {
            view.zoom = 1;
            view.scroll = 0.0;
        }
        qt::right(ui, |ui| {
            let mut log = f.values.get("_hist_log").and_then(Value::as_bool).unwrap_or(false);
            let r = qt::check(ui, &mut log, "Logarithmic").on_hover_text(crate::l10n::t("Logarithmic histogram scale"));
            f.notes.push(("histlog", r.rect));
            if r.changed() {
                f.set("_hist_log", json!(log));
            }
        });
    });
    let span = 1.0 / hist_zoom_scale(view.zoom);
    view.scroll = view.scroll.clamp(0.0, (1.0 - span) as f32);
    let x0 = view.scroll as f64;
    let mask = [f.b("channel_red"), f.b("channel_green"), f.b("channel_blue")];
    for key in ["channel_red", "channel_green", "channel_blue"] {
        f.mark(key);
    }
    let below = 10.0
        + 30.0
        + qt::ROW_H
        + (2.0 * qt::ROW_H + qt::SPACING + 31.0)
        + (6.0 * qt::ROW_H + 5.0 * qt::SPACING + 31.0)
        + 2.0 * qt::ROW_H
        + 8.0 * qt::SPACING;
    let gh = (ui.available_height() - below - ctx.reserve).max(100.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), gh), egui::Sense::hover());
    f.notes.push(("histogram", rect));
    let log = f.values.get("_hist_log").and_then(Value::as_bool).unwrap_or(false);
    let show_curve = f.values.get("_hist_curve").and_then(Value::as_bool).unwrap_or(true);
    let show_grid = f.values.get("_hist_grid").and_then(Value::as_bool).unwrap_or(true);
    if let Some(data) = &ctx.ghs {
        let to_f = |h: &Vec<Vec<u32>>| -> Vec<Vec<f32>> { crate::parx::map_collect(&h[..], |b| b.iter().map(|v| *v as f32).collect()) };
        let curve = data.curve.clone();
        let n = curve.len().max(2);
        // the curve between its samples
        let lut = move |x: f64| {
            let at = x.clamp(0.0, 1.0) * (n - 1) as f64;
            let k = (at as usize).min(n - 2);
            let (a, b) = (curve.get(k).copied().unwrap_or(0.0) as f64, curve.get(k + 1).copied().unwrap_or(0.0) as f64);
            a + (b - a) * (at - k as f64)
        };
        draw_histogram_layers(
            ui,
            rect,
            HistLayers {
                ghost: Some(&to_f(&data.ghost)),
                base: Some(&to_f(&data.per_channel)),
                lut: &lut,
                mask,
                range: (x0, x0 + span),
                grid: show_grid,
                curve: show_curve,
                log,
            },
        );
    } else {
        ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, egui::Color32::from_rgb(20, 20, 20));
    }
    let (bar, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 10.0), egui::Sense::click_and_drag());
    ui.painter().rect_filled(bar, egui::CornerRadius::same(5), egui::Color32::from_rgb(0x2b, 0x2b, 0x2b));
    let handle = egui::Rect::from_min_size(
        egui::pos2(bar.min.x + view.scroll * bar.width(), bar.min.y),
        egui::vec2((span as f32 * bar.width()).max(20.0), 10.0),
    );
    ui.painter().rect_filled(handle, egui::CornerRadius::same(5), egui::Color32::from_rgb(0x55, 0x55, 0x55));
    if resp.dragged() {
        view.scroll += resp.drag_delta().x / bar.width();
    }
    qt::row(ui, |ui| {
        let colours = [egui::Color32::from_rgb(255, 0, 0), egui::Color32::from_rgb(0, 255, 0), egui::Color32::from_rgb(0, 0, 255)];
        for (i, (name, key)) in [("R", "channel_red"), ("G", "channel_green"), ("B", "channel_blue")].into_iter().enumerate() {
            f.tool_toggle(ui, name, key, true, colours[i], 30.0);
        }
        let g = f.tool_toggle(ui, "Grid", "_hist_grid", true, qt::HIGHLIGHT, 30.0);
        let g = g.on_hover_text(crate::l10n::t("Show grid overlay"));
        f.notes.push(("histgrid", g.rect));
        let c = f.tool_toggle(ui, "Curve", "_hist_curve", true, qt::HIGHLIGHT, 30.0);
        let c = c.on_hover_text(crate::l10n::t("Show transfer curve"));
        f.notes.push(("histcurve", c.rect));
    });
    // `setClippingStats`: the shares of the stretched samples at or under 0 and at or over 1,
    // four decimals.
    // The count of the whole stretched frame (`computeClippingStats`) once the worker has it; the
    // ends of the transformed histogram meanwhile, as the dialog reads them while it is moved.
    let (lo, hi) = ctx
        .clip
        .map(|(l, h)| (l * 100.0, h * 100.0))
        .unwrap_or_else(|| ctx.ghs.as_ref().map_or((0.0, 0.0), |d| (d.stretched_clip.0 * 100.0, d.stretched_clip.1 * 100.0)));
    let r = qt::row(ui, |ui| {
        ui.label(egui::RichText::new(format!("{}: {lo:.4}%", crate::l10n::t("Low"))).color(egui::Color32::from_rgb(0xff, 0x88, 0x88)));
        ui.add_space(10.0);
        ui.label(egui::RichText::new(format!("{}: {hi:.4}%", crate::l10n::t("High"))).color(egui::Color32::from_rgb(0x88, 0x88, 0xff)));
        ui.min_rect()
    });
    f.notes.push(("histstats", r));
    qt::group(ui, crate::l10n::t("Stretch Mode"), |ui| {
        let w = ui.available_width();
        qt::row(ui, |ui| f.combo(ui, "stretch", None, w - 8.0));
        qt::row(ui, |ui| f.combo(ui, "colour", None, w - 8.0));
    });
    qt::group(ui, crate::l10n::t("Parameters"), |ui| {
        ui.spacing_mut().item_spacing.y = qt::SPACING;
        let w = Form::form_width(
            ui,
            &["Stretch (D):", "Intensity (B):", "Symmetry (SP):", "Shadow (LP):", "Highlight (HP):", "Black Point (BP):"],
        );
        for (label, key) in [
            ("Stretch (D):", "d"),
            ("Intensity (B):", "b"),
            ("Symmetry (SP):", "sp"),
            ("Shadow (LP):", "lp"),
            ("Highlight (HP):", "hp"),
            ("Black Point (BP):", "bp"),
        ] {
            f.form_row(ui, w, label, |f, ui| {
                qt::right(ui, |ui| {
                    f.spin(ui, key, 90.0);
                    f.slider(ui, key);
                });
            });
        }
    });
    qt::row(ui, |ui| {
        qt::label(ui, "Clip Mode:");
        let labels: &[(&str, &str)] =
            &[("Clip", "Clip"), ("Rescale", "Rescale"), ("RgbBlend", "RGB Blend"), ("RescaleGlobal", "Global rescale")];
        f.combo(ui, "clip", Some(labels), 140.0);
    });
    ui.data_mut(|d| d.insert_temp(mem_id, view));
}

/// What a histogram widget draws.
struct HistLayers<'a> {
    ghost: Option<&'a Vec<Vec<f32>>>,
    base: Option<&'a Vec<Vec<f32>>>,
    lut: &'a dyn Fn(f64) -> f64,
    mask: [bool; 3],
    range: (f64, f64),
    grid: bool,
    curve: bool,
    /// Heights on `ln(1 + count)`.
    log: bool,
}

/// `HistogramWidget::paintEvent` with a ghost and a base histogram of their own.
fn draw_histogram_layers(ui: &Ui, rect: egui::Rect, l: HistLayers) {
    let p = ui.painter_at(rect);
    let (w, h) = (rect.width(), rect.height());
    p.rect_filled(rect, egui::CornerRadius::ZERO, egui::Color32::from_rgb(20, 20, 20));
    if l.grid {
        for k in 1..4 {
            let (x, y) = (rect.min.x + k as f32 * w / 4.0, rect.min.y + k as f32 * h / 4.0);
            p.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], egui::Stroke::new(1.0, egui::Color32::from_gray(60)));
            p.line_segment([egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)], egui::Stroke::new(1.0, egui::Color32::from_gray(60)));
        }
        for k in (1..8).step_by(2) {
            let x = rect.min.x + k as f32 * w / 8.0;
            p.extend(egui::Shape::dashed_line(
                &[egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)],
                egui::Stroke::new(1.0, egui::Color32::from_gray(40)),
                1.0,
                2.0,
            ));
        }
    }
    let cols = w.max(1.0) as usize;
    let (x0, x1) = l.range;
    let at = |px: usize| x0 + (x1 - x0) * px as f64 / cols as f64;
    let log = l.log;
    let heights = |b: Vec<f32>| -> Vec<f32> { b.into_iter().map(|v| crate::histplot::scaled(v, log)).collect() };
    if let Some(ghost) = l.ghost {
        let g: Vec<Vec<f32>> = crate::parx::map_collect(&ghost[..], |b| crate::histplot::columns(b, None, (x0, x1), cols));
        let g: Vec<Vec<f32>> = g.into_iter().map(heights).collect();
        let gmax = g.iter().flat_map(|b| b.iter()).copied().fold(0.0f32, f32::max);
        for b in &g {
            crate::histplot::paint(
                &p,
                rect,
                b,
                gmax,
                egui::Color32::from_gray(100),
                0,
                Some(egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(100, 100, 100, 120))),
            );
        }
    }
    if let Some(base) = l.base {
        let lut = l.lut;
        let mapped: Vec<Vec<f32>> = base
            .iter()
            .enumerate()
            .map(|(c, bins)| {
                let through: Option<&dyn Fn(f64) -> f64> = if l.mask.get(c).copied().unwrap_or(true) { Some(lut) } else { None };
                crate::histplot::columns(bins, through, (x0, x1), cols)
            })
            .collect();
        let mapped: Vec<Vec<f32>> = mapped.into_iter().map(heights).collect();
        let max = mapped.iter().flat_map(|b| b.iter()).copied().fold(0.0f32, f32::max);
        let mono = mapped.len() == 1;
        let colours = [egui::Color32::from_rgb(255, 80, 80), egui::Color32::from_rgb(80, 255, 80), egui::Color32::from_rgb(80, 80, 255)];
        for (c, b) in mapped.iter().enumerate() {
            let col = if mono { egui::Color32::WHITE } else { colours[c % 3] };
            let line = egui::Stroke::new(1.2, egui::Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 200));
            crate::histplot::paint(&p, rect, b, max, col, 60, Some(line));
        }
    }
    if l.curve {
        p.line_segment([rect.left_bottom(), rect.right_top()], egui::Stroke::new(1.0, egui::Color32::from_gray(100)));
        let curve: Vec<egui::Pos2> =
            (0..cols).map(|px| egui::pos2(rect.min.x + px as f32, rect.max.y - (l.lut)(at(px)).clamp(0.0, 1.0) as f32 * h)).collect();
        p.add(egui::Shape::line(curve, egui::Stroke::new(2.0, egui::Color32::from_rgb(255, 150, 100))));
    }
}

/// `PCCDialog` ("Photometric Color Calibration", 400 x 150): the status line, "Background
/// Neutralization" (checked), then Cancel and the expanding "Run PCC". The catalogue query and the
/// photometry are the engine's (the engine); its other options follow in the extras group.
fn pcc(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let status = match (ctx.target, ctx.wcs_center) {
        (None, _) => "Error: No valid image.".to_string(),
        (Some(_), None) => "Warning: No WCS coordinates found!".to_string(),
        (Some(_), Some([ra, dec])) => format!("Ready (RA: {}, Dec: {})", astrot_core::cfmt::fmt_g(ra), astrot_core::cfmt::fmt_g(dec)),
    };
    qt::row(ui, |ui| qt::label(ui, &status));
    qt::row(ui, |ui| f.check(ui, "Background Neutralization", "neutralize"));
    // The chart of the star colours of the last calibration, in a window of its own.
    qt::row(ui, |ui| {
        let text = crate::l10n::t("Show Star Colour Distribution");
        let button = egui::Button::new(egui::RichText::new(text).color(egui::Color32::WHITE)).min_size(egui::vec2(0.0, qt::ROW_H));
        let r = ui.add_enabled(ctx.pcc_chart, button);
        f.notes.push(("pcc_distribution", r.rect));
        let r = r.on_disabled_hover_text(crate::l10n::t(
            "No valid PCC result found for this image. Please run Photometric Color Calibration first.",
        ));
        if r.clicked() {
            f.action = Some("pcc_distribution");
        }
    });
    let h = ui.available_height() - qt::ROW_H - 2.0 * qt::SPACING - ctx.reserve;
    run_log(f, ui, ctx, h.max(120.0));
}

/// One list of the SPCC database.
type ListOf = fn(&astrot_engine::SpccLists) -> &Vec<String>;

/// The white reference the engine calibrates on when the dialog names none (`selected_white_ref`).
const SPCC_WHITE_DEFAULT: &str = "Average Spiral Galaxy";

/// `SPCCDialog` ("Spectrophotometric Color Calibration") in one column: "Open Spectral Viewer",
/// the "Equipment / Filters" form and the "Options" group, then the "Results" group with the
/// 3 x 3 matrix.
/// The selections map onto the calibration of the engine (the engine): the sensor is an OSC or a mono
/// sensor of the database, the R / G / B filters are the mono filters, the two LP / cut filters
/// the OSC filter and the DSLR low pass filter. The options of the reference calibration that the
/// engine does not take are not shown.
fn spcc(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    for key in ["white_ref", "mono_sensor", "osc_sensor", "r_filter", "g_filter", "b_filter", "osc_filter", "osc_lpf"] {
        f.mark(key);
    }
    // One column (the window has no preview): the equipment and the options, then the results.
    // The window is as tall as its rows and scrolls them above its buttons when it cannot be.
    spcc_left(f, ui, ctx);
    ui.add_space(8.0);
    spcc_results(ui, ctx);
    spcc_extras(f, ui);
    ui.add_space(8.0);
    run_log(f, ui, ctx, 130.0);
}

/// The left column of `SPCCDialog`: the Step 1 row, "Equipment / Filters" and "Options".
fn spcc_left(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    ui.spacing_mut().item_spacing.y = 10.0;
    qt::row(ui, |ui| {
        let w = ui.available_width();
        let r = ui.add(
            egui::Button::new(egui::RichText::new(crate::l10n::t("Open Spectral Viewer")).color(egui::Color32::WHITE))
                .min_size(egui::vec2(w, qt::ROW_H)),
        );
        f.notes.push(("spectral_viewer", r.rect));
        if r.clicked() {
            f.action = Some("spectral_viewer");
        }
    });
    let lists = ctx.spcc.as_deref();
    let names = |pick: fn(&astrot_engine::SpccLists) -> &Vec<String>| lists.map(|l| pick(l).clone()).unwrap_or_default();
    qt::group(ui, crate::l10n::t("Equipment / Filters"), |ui| {
        let lw = Form::form_width(
            ui,
            &[
                "White Reference (SED):",
                "R Filter:",
                "G Filter:",
                "B Filter:",
                "Sensor (QE curve):",
                "LP / Cut Filter 1:",
                "LP / Cut Filter 2:",
            ],
        );
        let osc = !f.s("osc_sensor").trim().is_empty();
        let mono = !f.s("mono_sensor").trim().is_empty();
        // Narrowband mode replaces the R / G / B filters and the OSC filter with the centres of the
        // right column (`get_spectrum_from_args`); the low pass filter still applies.
        let narrowband = f.b("narrowband");
        // The white reference has no "(None)": an empty value is the default of the engine.
        let whites = names(|l| &l.white_references);
        let mut cur = f.s("white_ref");
        if cur.trim().is_empty() {
            cur = SPCC_WHITE_DEFAULT.to_string();
        }
        let options: Vec<(String, String)> = crate::parx::map_collect(&whites[..], |n| (n.clone(), n.clone()));
        f.form_row(ui, lw, "White Reference (SED):", |f, ui| {
            let w = ui.available_width() - 8.0;
            let r = ui.scope(|ui| qt::combo(ui, (f.id, "white_ref"), &mut cur, &options, w));
            r.response.on_hover_text(crate::l10n::t("Which kind of star should look white. G2V is a Sun-like star, the usual choice."));
            if r.inner {
                f.set("white_ref", json!(cur));
            }
        });
        let filters: [(&str, &'static str, ListOf, &str); 3] = [
            (
                "R Filter:",
                "r_filter",
                |l| &l.mono_filters[0],
                "Transmission curve for the Red channel filter. Use '(None)' for flat response.",
            ),
            ("G Filter:", "g_filter", |l| &l.mono_filters[1], "Transmission curve for the Green channel filter."),
            ("B Filter:", "b_filter", |l| &l.mono_filters[2], "Transmission curve for the Blue channel filter."),
        ];
        for (label, key, pick, tip) in filters {
            spcc_combo(f, ui, lw, label, key, &names(pick), !osc && !narrowband, tip);
        }
        // One sensor list as in the reference: the OSC and the mono sensors of the database.
        let mut sensors: Vec<(String, String)> = names(|l| &l.osc_sensors).into_iter().map(|n| (format!("osc:{n}"), n)).collect();
        sensors.extend(names(|l| &l.mono_sensors).into_iter().map(|n| (format!("mono:{n}"), n)));
        sensors.sort_by_key(|(_, label)| label.to_lowercase());
        sensors.insert(0, (String::new(), "(None)".to_string()));
        let mut cur = if osc {
            format!("osc:{}", f.s("osc_sensor"))
        } else if mono {
            format!("mono:{}", f.s("mono_sensor"))
        } else {
            String::new()
        };
        f.form_row(ui, lw, "Sensor (QE curve):", |f, ui| {
            let w = ui.available_width() - 8.0;
            let r = ui.scope(|ui| qt::combo(ui, (f.id, "sensor"), &mut cur, &sensors, w));
            r.response
                .on_hover_text(crate::l10n::t("How sensitive your camera sensor is to each colour of light. Applies to all channels."));
            if r.inner {
                // The engine takes the mono filters with a mono sensor, the OSC filters with an
                // OSC one: the other set clears.
                let (osc_name, mono_name) = match cur.split_once(':') {
                    Some(("osc", n)) => (n.to_string(), String::new()),
                    Some(("mono", n)) => (String::new(), n.to_string()),
                    _ => (String::new(), String::new()),
                };
                if !osc_name.is_empty() {
                    for key in ["r_filter", "g_filter", "b_filter"] {
                        f.set(key, json!(""));
                    }
                }
                if !mono_name.is_empty() {
                    for key in ["osc_filter", "osc_lpf"] {
                        f.set(key, json!(""));
                    }
                }
                f.set("osc_sensor", json!(osc_name));
                f.set("mono_sensor", json!(mono_name));
            }
        });
        spcc_combo(
            f,
            ui,
            lw,
            "LP / Cut Filter 1:",
            "osc_filter",
            &names(|l| &l.osc_filters),
            !mono && !narrowband,
            "Optional Light Pollution or IR/UV cut filter curve.",
        );
        spcc_combo(
            f,
            ui,
            lw,
            "LP / Cut Filter 2:",
            "osc_lpf",
            &names(|l| &l.osc_lpf),
            !mono,
            "A second optional filter curve (e.g., combining L-Pro with an IR-cut).",
        );
    });
    qt::group(ui, crate::l10n::t("Options"), |ui| {
        let lw = Form::form_width(ui, &["White Reference (SED):", "Background Method:", "Gradient Surface Method:"]);
        f.form_row(ui, lw, "Background Method:", |f, ui| {
            let w = ui.available_width() - 8.0;
            f.combo(ui, "bg_method", None, w);
        });
        f.form_row(ui, lw, "Gradient Surface Method:", |f, ui| {
            let w = ui.available_width() - 8.0;
            f.combo(ui, "gradient", None, w);
        });
        f.check(ui, "Estimate full 3x3 correction matrix", "matrix");
    });
}

/// The options of the engine's calibration that `SPCCDialog` does not have (catalogue,
/// narrowband centres, background tolerance, atmosphere), in the right column under "Results".
fn spcc_extras(f: &mut Form, ui: &mut Ui) {
    let rest: Vec<&'static Param> = f.rest().into_iter().filter(|p| !matches!(p.kind, ParamKind::Info { .. })).collect();
    if rest.is_empty() {
        return;
    }
    ui.spacing_mut().item_spacing.y = 6.0;
    // One row each, as the form rows of the dialog: label and spin box, check box, combo.
    qt::group(ui, "", |ui| {
        for p in rest {
            // What the engine's calibration reads: the centres in narrowband mode, the atmosphere for
            // an OSC sensor only, its height and pressure when it is on.
            let mono = !f.s("mono_sensor").trim().is_empty();
            let enabled = crate::dialogs::param_enabled("spcc", p.key, f.values)
                && match p.key {
                    "rwl" | "gwl" | "bwl" => f.b("narrowband"),
                    "atmos" => !mono,
                    "obs_height" | "pressure_hpa" | "pressure_is_slp" => !mono && f.b("atmos"),
                    _ => true,
                };
            let response = ui
                .add_enabled_ui(enabled, |ui| match p.kind {
                    ParamKind::Bool { .. } => f.check(ui, p.label, p.key),
                    ParamKind::Choice { .. } | ParamKind::IntChoice { .. } => f.label_combo(ui, p.label, p.key, None, true),
                    ParamKind::Float { .. } | ParamKind::Int { .. } => {
                        f.mark(p.key);
                        f.label_spin(ui, p.label, p.key);
                    }
                    _ => {
                        f.mark(p.key);
                        let changed = crate::dialogs::param_row("spcc", ui, p, f.values, &[], &[]);
                        f.changed |= changed;
                    }
                })
                .response;
            if let Some(text) = crate::tooltips::for_param("spcc", p) {
                crate::tooltips::attach(response, &text);
            }
        }
    });
}

/// A `QFormLayout` row of an SPCC curve combo: "(None)" then the names of the database; an
/// empty value is "(None)".
#[allow(clippy::too_many_arguments)]
fn spcc_combo(f: &mut Form, ui: &mut Ui, lw: f32, label: &str, key: &'static str, names: &[String], enabled: bool, tip: &str) {
    let mut options = vec![(String::new(), "(None)".to_string())];
    options.extend(names.iter().map(|n| (n.clone(), n.clone())));
    let mut cur = f.s(key);
    f.form_row(ui, lw, label, |f, ui| {
        let w = ui.available_width() - 8.0;
        let r = ui.add_enabled_ui(enabled, |ui| qt::combo(ui, (f.id, key), &mut cur, &options, w));
        r.response.on_hover_text(crate::l10n::t(tip));
        if r.inner {
            f.set(key, json!(cur));
        }
    });
}

/// The "Results" group of `SPCCDialog::showResults`: matched stars, RMS residual, the scale
/// factors, the model and the 3 x 3 correction matrix (`R'`, `G'`, `B'` rows; 120 px high).
fn spcc_results(ui: &mut Ui, ctx: &DialogCtx) {
    ui.spacing_mut().item_spacing.y = 10.0;
    let data = ctx.result.as_ref().and_then(|r| r.data.as_ref());
    let num = |path: &[&str]| {
        let mut v = data?;
        for k in path {
            v = v.get(*k)?;
        }
        v.as_f64()
    };
    let k = [num(&["r"]), num(&["g"]), num(&["b"])];
    let k = match k {
        [Some(r), Some(g), Some(b)] => Some([r, g, b]),
        _ => None,
    };
    let matrix: Option<[[f64; 3]; 3]> = data
        .and_then(|d| d.get("matrix"))
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .or_else(|| k.map(|[r, g, b]| [[r, 0.0, 0.0], [0.0, g, 0.0], [0.0, 0.0, b]]));
    let model_name = data.and_then(|d| d.get("model")).and_then(|v| v.as_str()).or_else(|| k.map(|_| "diagonal"));
    qt::group(ui, crate::l10n::t("Results"), |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let stars = match (num(&["stars"]), num(&["offered"])) {
            (Some(s), Some(o)) => format!("Matched stars: {} (from {} detected)", s as i64, o as i64),
            _ => "Matched stars: -".to_string(),
        };
        // The RMS of the two colour fits of the calibration (R/G and B/G).
        let rms = match (num(&["rg", "sigma"]), num(&["bg", "sigma"])) {
            (Some(a), Some(b)) => format!("RMS residual: {:.4}", ((a * a + b * b) / 2.0).sqrt()),
            _ => "RMS residual: -".to_string(),
        };
        let scales = match k {
            Some([r, g, b]) => format!("Scale factors (R, G, B): {r:.4}, {g:.4}, {b:.4}"),
            None => "Scale factors (R, G, B): -, -, -".to_string(),
        };
        let model = match model_name {
            Some(m) => format!("Model: {m}"),
            None => "Model: -".to_string(),
        };
        for line in [stars.as_str(), rms.as_str(), scales.as_str(), model.as_str()] {
            qt::row(ui, |ui| qt::label(ui, line));
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 120.0), egui::Sense::hover());
        matrix_table(ui, rect, matrix);
    });
}

/// The `QTableWidget` of the correction matrix: `R G B` columns, `R' G' B'` rows, the cells
/// stretched and centred, empty until a run.
fn matrix_table(ui: &Ui, rect: egui::Rect, matrix: Option<[[f64; 3]; 3]>) {
    let p = ui.painter();
    let font = egui::FontId::proportional(crate::theme::TEXT);
    let (vh, hh) = (28.0, 22.0);
    p.rect_filled(rect, 0.0, qt::BASE);
    let head = qt::BUTTON_FACE;
    p.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), hh)), 0.0, head);
    p.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(vh, rect.height())), 0.0, head);
    let (cw, ch) = ((rect.width() - vh) / 3.0, (rect.height() - hh) / 3.0);
    let line = egui::Stroke::new(1.0, qt::OUTLINE);
    for i in 0..3 {
        let x = rect.left() + vh + cw * i as f32;
        let y = rect.top() + hh + ch * i as f32;
        p.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], line);
        p.line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], line);
        let white = egui::Color32::WHITE;
        p.text(egui::pos2(x + cw / 2.0, rect.top() + hh / 2.0), egui::Align2::CENTER_CENTER, ["R", "G", "B"][i], font.clone(), white);
        p.text(egui::pos2(rect.left() + vh / 2.0, y + ch / 2.0), egui::Align2::CENTER_CENTER, ["R'", "G'", "B'"][i], font.clone(), white);
        if let Some(m) = matrix {
            for (j, &value) in m[i].iter().enumerate() {
                let at = egui::pos2(rect.left() + vh + cw * (j as f32 + 0.5), y + ch / 2.0);
                p.text(at, egui::Align2::CENTER_CENTER, format!("{value:.4}"), font.clone(), white);
            }
        }
    }
    p.rect_stroke(rect, 0.0, line, egui::StrokeKind::Inside);
}

/// The rows of `SPCCDialog` under its buttons: the status line and the progress bar.
fn spcc_footer(_: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let status = if ctx.running {
        "Starting calibration...".to_string()
    } else if let Some(r) = &ctx.result {
        crate::l10n::t_dyn(&r.status).into_owned()
    } else if ctx.spcc.is_none() {
        "Warning: the SPCC database is not installed --- combo boxes will be empty.".to_string()
    } else {
        String::new()
    };
    qt::row(ui, |ui| qt::label(ui, &status));
    let done = !ctx.running && ctx.result.as_ref().is_some_and(|r| r.data.is_some() && r.status == "Calibration complete.");
    let value = if done { 1.0 } else { 0.0 };
    // A Fusion `QProgressBar`: the base field, the highlight up to the value, the percentage centred.
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), qt::ROW_H), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 2.0, qt::BASE);
    if value > 0.0 {
        let fill = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * value, rect.height()));
        p.rect_filled(fill.shrink(1.0), 2.0, qt::HIGHLIGHT);
    }
    p.rect_stroke(rect, 2.0, egui::Stroke::new(1.0, qt::OUTLINE), egui::StrokeKind::Inside);
    let text = format!("{}%", (value * 100.0) as i32);
    p.text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(13.0), egui::Color32::WHITE);
}

/// What the header of the target gives the Plate Solving dialog when it opens
/// (`PlateSolvingDialog::updateScaleFromMetadata`).
#[derive(Clone, Copy, Debug, Default)]
pub struct SolveHints {
    pub focal_mm: Option<f64>,
    pub pixel_um: Option<f64>,
    pub aperture_mm: Option<f64>,
    pub ra: Option<f64>,
    pub dec: Option<f64>,
}

/// Drops the texts a window keeps of the image it leaves, so it reads the new one as it did when it
/// opened.
pub(crate) fn forget_texts(ctx: &egui::Context, id: u64) {
    ctx.data_mut(|d| {
        for name in ["ra", "dec", "object", "focal", "pixel", "roi", "region", "bg", "cx", "cy", "x", "y"] {
            d.remove::<String>(egui::Id::unique(("tstar.text", id, name.to_string())));
        }
        d.remove::<bool>(egui::Id::unique(("tstar.plate.init", id)));
        d.remove::<String>(egui::Id::unique(("tstar.slot.status", id)));
    });
}

/// A `QLineEdit` of the dialog on a text kept in the memory of the window.
fn kept_text(ui: &mut Ui, id: u64, name: &str, init: impl FnOnce() -> String) -> (egui::Id, String) {
    let key = egui::Id::unique(("tstar.text", id, name.to_string()));
    let text = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_else(init);
    (key, text)
}

/// A single line field in the look of `QLineEdit`.
fn line_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32, read_only: bool) -> egui::Response {
    let edit =
        egui::TextEdit::singleline(text).hint_text(crate::l10n::t(hint)).margin(egui::Margin::symmetric(4, 3)).interactive(!read_only);
    ui.add_sized([width.max(30.0), qt::ROW_H], edit)
}

/// A number of the engine edited as the text of a `QLineEdit` (`text().toDouble()`): an empty or
/// unreadable text is 0.
fn number_field(f: &mut Form, ui: &mut Ui, key: &'static str, hint: &str, width: f32, shown: impl FnOnce(f64) -> String) {
    f.mark(key);
    let v = f.f(key);
    let (mem, mut text) = kept_text(ui, f.id, key, || shown(v));
    if line_field(ui, &mut text, hint, width, false).changed() {
        f.set(key, json!(text.trim().parse::<f64>().unwrap_or(0.0)));
    }
    ui.data_mut(|d| d.insert_temp(mem, text));
}

/// `QString::number(v)`: the shortest form, at most six significant digits.
fn qnum(v: f64) -> String {
    astrot_core::cfmt::fmt_g(v)
}

/// `PlateSolvingDialog` ("Plate Solving", 400 x 380): "Target Coordinates" with the object
/// name and "Search Simbad", the RA / Dec fields, "Solver Engine:", "Search Radius (deg):", the
/// "Optical Settings" grid with "Calculate", the log, then Close, Cancel and Solve. The name
/// resolves through CDS Sesame as in the engine; the solver of the engine is ASTAP.
fn platesolve(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    let font = egui::FontId::proportional(13.0);
    let painter = ui.painter().clone();
    let text_w = |t: &str| painter.layout_no_wrap(crate::l10n::t(t).to_string(), font.clone(), egui::Color32::WHITE).size().x;
    // `updateScaleFromMetadata`, once when the window opens.
    let init_key = egui::Id::unique(("tstar.plate.init", id));
    let first = !ui.data(|d| d.get_temp::<bool>(init_key).unwrap_or(false));
    let hints = ctx.hints.unwrap_or_default();
    if first {
        ui.data_mut(|d| d.insert_temp(init_key, true));
        let put = |ui: &mut Ui, name: &str, text: String| {
            ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tstar.text", id, name.to_string())), text))
        };
        if let Some(fl) = hints.focal_mm.filter(|v| *v > 0.0) {
            put(ui, "focal", format!("{fl:.1}"));
        }
        if let Some(px) = hints.pixel_um.filter(|v| *v > 0.0) {
            put(ui, "pixel", format!("{px:.2}"));
        }
        if let (Some(ra), Some(dec)) = (hints.ra, hints.dec)
            && (ra != 0.0 || dec != 0.0)
        {
            f.set("ra", json!(ra));
            f.set("dec", json!(dec));
            put(ui, "ra", format!("{ra:.6}"));
            put(ui, "dec", format!("{dec:.6}"));
        }
        if let (Some(fl), Some(px)) = (hints.focal_mm.filter(|v| *v > 0.0), hints.pixel_um.filter(|v| *v > 0.0)) {
            let scale = px * 206.265 / fl;
            f.set("pixelscale", json!((scale * 1000.0).round() / 1000.0));
            f.log.push(format!("Calculated pixel scale: {scale:.3} arcsec/px"));
        }
    }
    qt::group(ui, crate::l10n::t("Target Coordinates"), |ui| {
        qt::row(ui, |ui| {
            let bw = text_w("Search Simbad") + 2.0 * ui.spacing().button_padding.x;
            let (mem, mut name) = kept_text(ui, id, "object", String::new);
            line_field(ui, &mut name, "Object Name (e.g. M31)", ui.available_width() - bw - qt::SPACING, false);
            let r = ui.add(
                egui::Button::new(egui::RichText::new(crate::l10n::t("Search Simbad")).color(egui::Color32::WHITE))
                    .min_size(egui::vec2(bw, qt::ROW_H)),
            );
            f.notes.push(("simbad", r.rect));
            // `onSearchSimbad`: nothing without a name.
            if r.clicked() && !name.trim().is_empty() {
                f.log.push("Searching Simbad...".into());
                f.action = Some("simbad");
                f.arg = Some(name.trim().to_string());
            }
            ui.data_mut(|d| d.insert_temp(mem, name));
        });
    });
    qt::row(ui, |ui| {
        let labels = text_w("RA:") + text_w("Dec:");
        let w = (ui.available_width() - labels - 3.0 * qt::SPACING) / 2.0;
        qt::label(ui, "RA:");
        number_field(f, ui, "ra", "RA (deg)", w, |v| if v == 0.0 { String::new() } else { qnum(v) });
        qt::label(ui, "Dec:");
        number_field(f, ui, "dec", "Dec (deg)", w, |v| if v == 0.0 { String::new() } else { qnum(v) });
    });
    qt::row(ui, |ui| {
        qt::label(ui, "Solver Engine:");
        let w = ui.available_width() - 8.0;
        // ASTAP solves with its own database; the native solver matches the stars with Gaia.
        f.mark("solver");
        let options = [("native".to_string(), "Native Solver".to_string()), ("astap".to_string(), "ASTAP".to_string())];
        let mut current = f.values.get("solver").and_then(Value::as_str).unwrap_or("native").to_string();
        if qt::combo(ui, ("tstar.plate.engine", id), &mut current, &options, w) {
            f.set("solver", json!(current));
        }
    });
    qt::row(ui, |ui| {
        qt::label(ui, "Search Radius (deg):");
        let w = ui.available_width();
        // `QLineEdit("3.0")`: a whole number keeps its decimal.
        number_field(f, ui, "radius", "", w, |v| if v.fract() == 0.0 { format!("{v:.1}") } else { qnum(v) });
    });
    qt::group(ui, crate::l10n::t("Optical Settings"), |ui| {
        let lw = Form::form_width(ui, &["Focal Length (mm):", "Pixel Size (um):", "Pixel Scale (arcsec/px):"]);
        let bw = text_w("Calculate") + 2.0 * ui.spacing().button_padding.x;
        let field_w = |ui: &Ui| ui.available_width() - bw - 8.0;
        let (focal_key, mut focal) = kept_text(ui, id, "focal", String::new);
        let (pixel_key, mut pixel) = kept_text(ui, id, "pixel", String::new);
        f.form_row(ui, lw, "Focal Length (mm):", |_, ui| {
            let w = field_w(ui);
            line_field(ui, &mut focal, "Focal Length (mm)", w, false);
        });
        f.form_row(ui, lw, "Pixel Size (um):", |_, ui| {
            let w = field_w(ui);
            line_field(ui, &mut pixel, "Pixel Size (um)", w, false);
        });
        f.mark("pixelscale");
        f.form_row(ui, lw, "Pixel Scale (arcsec/px):", |f, ui| {
            let w = field_w(ui);
            let scale = f.f("pixelscale");
            let mut shown = if scale > 0.0 { format!("{scale:.3}") } else { String::new() };
            line_field(ui, &mut shown, "Auto-calculated", w, true);
            let r = ui.add(
                egui::Button::new(egui::RichText::new(crate::l10n::t("Calculate")).color(egui::Color32::WHITE))
                    .min_size(egui::vec2(bw, qt::ROW_H)),
            );
            f.notes.push(("calculate", r.rect));
            // `calculatePixelScale`: 206.265 * pixel size / focal length.
            if r.clicked() {
                let (fl, px) = (focal.trim().parse::<f64>().unwrap_or(0.0), pixel.trim().parse::<f64>().unwrap_or(0.0));
                if fl > 0.0 && px > 0.0 {
                    let scale = px * 206.265 / fl;
                    f.set("pixelscale", json!((scale * 1000.0).round() / 1000.0));
                    f.log.push(format!("Calculated pixel scale: {scale:.3} arcsec/px"));
                } else {
                    f.set("pixelscale", json!(0.0));
                    f.log.push("Error: Enter valid Focal Length and Pixel Size to calculate scale.".into());
                }
            }
        });
        ui.data_mut(|d| {
            d.insert_temp(focal_key, focal);
            d.insert_temp(pixel_key, pixel);
        });
    });
    // The log: read only, over the room the buttons leave.
    let h = (ui.available_height() - qt::ROW_H - 2.0 * qt::SPACING - ctx.reserve).max(240.0);
    run_log(f, ui, ctx, h);
}

/// The dialogs with the log of their run in the window.
pub fn keeps_log(command: &str) -> bool {
    matches!(command, "pcc" | "spcc" | "platesolve")
}

/// The log of the runs of a window, read only, `h` tall and as wide as the window.
fn run_log(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx, h: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
    f.notes.push(("log", rect));
    ui.painter().rect_filled(rect, 2.0, qt::BASE);
    ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0, qt::OUTLINE), egui::StrokeKind::Inside);
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(4.0)));
    egui::ScrollArea::vertical().id_salt(("tstar.run.log", f.id)).stick_to_bottom(true).auto_shrink([false, false]).show(
        &mut inner,
        |ui| {
            for line in ctx.result.iter().flat_map(|r| &r.log) {
                ui.label(egui::RichText::new(crate::l10n::t_dyn(line)).color(egui::Color32::WHITE));
            }
        },
    );
}

/// `ABEDialog` ("Auto Background Extraction", fixed to its content): the form "Degree:",
/// "Samples:", "Downsample:", "Patch Size:", "Enable RBF", "RBF Smooth:", "Normalize Background
/// (Undo Color Calib)" and "Result = Background Model"; Clear Selections, Close and Apply
/// sharing the bottom row. While it is open a drag on its image draws an exclusion polygon.
fn abe(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    // A patch has an odd side.
    f.ranges.push(("patch", 5.0, 151.0, 2.0));
    let lw = Form::form_width(ui, &["Degree:", "Samples:", "Downsample:", "Patch Size:", "RBF Smooth:"]);
    // The fields reach the right edge of the window and the buttons share the bottom row.
    let wide = |f: &mut Form, ui: &mut Ui, label: &str, key: &'static str| {
        f.form_row(ui, lw, label, |f, ui| {
            let w = ui.available_width();
            f.spin(ui, key, w);
        });
    };
    wide(f, ui, "Degree:", "degree");
    wide(f, ui, "Samples:", "samples");
    wide(f, ui, "Downsample:", "down");
    wide(f, ui, "Patch Size:", "patch");
    f.check(ui, "Enable RBF", "rbf");
    wide(f, ui, "RBF Smooth:", "smooth");
    qt::row(ui, |ui| {
        let r = ui.scope(|ui| f.check(ui, "Normalize Background (Undo Color Calib)", "normalize")).response;
        r.on_hover_text(crate::l10n::t(
            "Makes the sky background of red, green and blue the same level.\nTurn it off if you already did a colour calibration (PCC).",
        ));
    });
    f.check(ui, "Result = Background Model", "show_bg");
    f.mark("exclude");
}

/// A Fusion `QProgressBar`: the base field, the highlight up to `value` (0 to 1), the percentage
/// centred.
fn progress_bar(ui: &mut Ui, value: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), qt::ROW_H), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 2.0, qt::BASE);
    if value > 0.0 {
        let fill = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * value.min(1.0), rect.height()));
        p.rect_filled(fill.shrink(1.0), 2.0, qt::HIGHLIGHT);
    }
    p.rect_stroke(rect, 2.0, egui::Stroke::new(1.0, qt::OUTLINE), egui::StrokeKind::Inside);
    let text = format!("{}%", (value * 100.0) as i32);
    p.text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(13.0), egui::Color32::WHITE);
}

/// The values the embedded preview of a dialog shows: those of the last "Update Preview"
/// (`tstar.preview.values`), taken when the window opens.
fn preview_snapshot(f: &Form, ui: &Ui, refresh: bool) {
    let key = egui::Id::unique(("tstar.preview.values", f.id));
    if refresh || ui.data(|d| d.get_temp::<Value>(key)).is_none() {
        let v = f.values.clone();
        ui.data_mut(|d| d.insert_temp(key, v));
    }
}

/// `WavescaleHDRDialog` (1100 x 550): the preview viewer on the left (at least 400 px), and
/// on the right "HDR Controls" (Scales, Compression, Mask Gamma, Dimming Gamma, each a slider with
/// its value under it), "Mask Preview" (the luminance mask at the mask gamma, 350 x 200), the
/// "Opacity:" slider, "Compare (Show Original)", "Update Preview", the progress bar, then
/// Close and Apply. The preview follows "Update Preview"; the opacity blends at once.
fn wavescale_hdr(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let rows = [("Scales:", "scales"), ("Compression:", "compression"), ("Mask Gamma:", "mask_gamma"), ("Dimming Gamma:", "dim_gamma")];
    wavescale_window(f, ui, ctx, ("HDR Controls", &rows), "luminance_mask", |f, ui| {
        qt::group(ui, crate::l10n::t("Opacity:"), |ui| {
            qt::row(ui, |ui| {
                let pct = format!("{}%", (f.f("opacity") * 100.0).round() as i64);
                let w = ui.available_width() - 36.0 - qt::SPACING;
                ui.scope(|ui| {
                    ui.set_width(w);
                    f.slider(ui, "opacity");
                });
                qt::label(ui, &pct);
            });
        });
    });
}

/// WaveScale Dark Structure Enhance: the window of [`wavescale_hdr`] with its own controls, the
/// darkness mask and the file that can replace it.
fn wavescale_dark(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let rows = [("Scales:", "scales"), ("Boost:", "boost"), ("Mask Gamma:", "mask_gamma"), ("Iterations:", "iterations")];
    wavescale_window(f, ui, ctx, ("Controls", &rows), "darkness_mask", |f, ui| {
        qt::group(ui, crate::l10n::t("External mask"), |ui| f.file_field(ui, "mask"));
    });
}

/// The two WaveScale windows: the preview on the left with its zoom, the sliders of `rows`, the
/// picture of the mask, the rows of `more` and the buttons on the right.
fn wavescale_window(
    f: &mut Form,
    ui: &mut Ui,
    ctx: &DialogCtx,
    (title, controls): (&str, &[(&str, &'static str)]),
    mask: &'static str,
    more: impl FnOnce(&mut Form, &mut Ui),
) {
    let id = f.id;
    preview_snapshot(f, ui, false);
    let right_w = 410.0 + qt::column_extra(ui);
    let h = ui.available_height();
    ui.horizontal_top(|ui| {
        let left_w = (ui.available_width() - right_w - qt::SPACING).max(260.0);
        ui.vertical(|ui| {
            ui.set_width(left_w);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(left_w, (h - qt::ROW_H - qt::SPACING).max(120.0)), egui::Sense::hover());
            f.notes.push(("embedded_preview", rect));
            zoom_row(f, ui);
        });
        ui.add_space(10.0 - qt::SPACING);
        ui.vertical(|ui| {
            ui.set_width(right_w - 10.0);
            ui.set_min_height(h);
            // The controls scroll above the preview update and action buttons, which stay pinned at bottom.
            let bar = 4.0 * qt::ROW_H + 5.0 * qt::SPACING;
            egui::ScrollArea::vertical().max_height((ui.available_height() - bar).max(60.0)).auto_shrink([false, true]).quiet(
                ui,
                ("tstar.column", f.id),
                |ui| {
                    qt::group(ui, crate::l10n::t(title), |ui| {
                        for (label, key) in controls {
                            f.label_slider_spin(ui, label, key);
                        }
                    });
                    qt::group(ui, crate::l10n::t("Mask Preview"), |ui| {
                        ui.vertical_centered(|ui| {
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(350.0, 200.0), egui::Sense::hover());
                            f.notes.push((mask, rect));
                        });
                    });
                    more(f, ui);
                },
            );
            let room = ui.available_height() - bar;
            if room > 0.0 {
                ui.add_space(room);
            }
            let compare_key = egui::Id::unique(("tstar.compare", id));
            let mut compare = ui.data(|d| d.get_temp::<bool>(compare_key)).unwrap_or(false);
            if qt::check(ui, &mut compare, "Compare (Show Original)").changed() {
                ui.data_mut(|d| d.insert_temp(compare_key, compare));
            }
            let w = ui.available_width();
            let r = ui.add_sized(
                [w, qt::ROW_H],
                egui::Button::new(egui::RichText::new(crate::l10n::t("Update Preview")).color(egui::Color32::WHITE)),
            );
            f.notes.push(("update_preview", r.rect));
            if r.clicked() {
                preview_snapshot(f, ui, true);
            }
            let pending = ui.data(|d| d.get_temp::<bool>(egui::Id::unique(("tstar.preview.pending", id)))).unwrap_or(true);
            progress_bar(ui, if pending { 0.0 } else { 1.0 });
            f.inner_clicked = Some(f.buttons(ui, &[Stretch, Close, Apply(false)], ctx.target.is_some()));
        });
    });
}

/// The view state of the tone curve of Solar Post-Processing: the point dragged, the point under
/// the pointer, the pointer in curve units, the logarithmic histogram.
#[derive(Debug, Clone, Copy, Default)]
struct SolarCurveView {
    drag: Option<usize>,
    hover: Option<usize>,
    pointer: Option<(f32, f32)>,
    log: bool,
}

/// A number of a row written back as text, without the noise of the binary fraction.
fn solar_num(v: f64) -> String {
    let r = (v * 1e5).round() / 1e5;
    if r == 0.0 { "0".into() } else { format!("{r}") }
}

/// The unsharp masks of the "masks" row: adaptive, sigma, amount min, amount max, threshold,
/// transition width.
fn solar_masks(f: &Form) -> Vec<[f64; 6]> {
    let mut out: Vec<[f64; 6]> = f
        .s("masks")
        .split(';')
        .filter_map(|m| {
            let v: Vec<f64> = m.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            (v.len() == 6).then(|| [v[0], v[1], v[2], v[3], v[4], v[5]])
        })
        .collect();
    if out.is_empty() {
        out.push([0.0, 1.3, 1.0, 1.0, 0.01, 0.1]);
    }
    out
}

fn store_solar_masks(f: &mut Form, masks: &[[f64; 6]]) {
    let text: Vec<String> = masks.iter().map(|m| m.iter().map(|v| solar_num(*v)).collect::<Vec<_>>().join(",")).collect();
    f.set("masks", json!(text.join(";")));
}

/// The points of the "curve" row (the identity when the row holds no curve).
fn solar_points(f: &Form) -> Vec<(f32, f32)> {
    let pts: Vec<(f32, f32)> = f
        .s("curve")
        .split(';')
        .filter_map(|p| {
            let mut it = p.split(',').map(|v| v.trim().parse::<f32>());
            match (it.next(), it.next(), it.next()) {
                (Some(Ok(x)), Some(Ok(y)), None) => Some((x, y)),
                _ => None,
            }
        })
        .collect();
    if pts.len() < 2 { vec![(0.0, 0.0), (1.0, 1.0)] } else { pts }
}

fn store_solar_points(f: &mut Form, pts: &[(f32, f32)]) {
    let text: Vec<String> = pts.iter().map(|(x, y)| format!("{},{}", solar_num(*x as f64), solar_num(*y as f64))).collect();
    f.set("curve", json!(text.join(";")));
}

/// The tone curve of the rows, as the engine applies it.
fn solar_curve(f: &Form, pts: &[(f32, f32)]) -> Option<astrot_ops::imppg::ToneCurve> {
    let mut c = astrot_ops::imppg::ToneCurve::from_points(pts, f.b("smooth")).ok()?;
    if f.b("gamma_mode") && f.f("gamma") > 0.0 {
        c.set_gamma(true, f.f("gamma") as f32);
    }
    Some(c)
}

/// Solar Post-Processing (1300 x 820): the viewer of the stack on the left, with its zoom row;
/// on the right the steps of the processing in their order (brightness normalisation,
/// Lucy-Richardson deconvolution, the list of unsharp masks, the free tone curve drawn over the
/// histogram of the stack before it), the finish (palette, the step shown), the settings files,
/// then "Compare (Show Original)", "Update Preview", the progress bar, Close and Apply. The
/// settings files change the rows only: the image changes on Apply.
fn solar_process_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    preview_snapshot(f, ui, false);
    for (k, d) in [("norm_min", 3), ("norm_max", 3), ("lr_sigma", 2), ("gamma", 2)] {
        f.decimals.push((k, d));
    }
    let right_w = 430.0 + qt::column_extra(ui);
    let h = ui.available_height();
    ui.horizontal_top(|ui| {
        let left_w = (ui.available_width() - right_w - qt::SPACING).max(400.0);
        ui.vertical(|ui| {
            ui.set_width(left_w);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(left_w, h - qt::ROW_H - qt::SPACING), egui::Sense::hover());
            f.notes.push(("embedded_preview", rect));
            zoom_row(f, ui);
        });
        ui.add_space(10.0 - qt::SPACING);
        ui.vertical(|ui| {
            ui.set_width(right_w - 10.0);
            ui.set_min_height(h);
            let bottom = 4.0 * qt::ROW_H + 5.0 * qt::SPACING;
            egui::ScrollArea::vertical().max_height(h - bottom).auto_shrink([false, true]).quiet(ui, ("solar.scroll", id), |ui| {
                ui.set_width(right_w - 24.0);
                solar_steps(f, ui, ctx);
            });
            let room = ui.available_height() - bottom;
            if room > 0.0 {
                ui.add_space(room);
            }
            let compare_key = egui::Id::unique(("tstar.compare", id));
            let mut compare = ui.data(|d| d.get_temp::<bool>(compare_key)).unwrap_or(false);
            let r = qt::check(ui, &mut compare, "Compare (Show Original)");
            f.notes.push(("compare", r.rect));
            if r.changed() {
                ui.data_mut(|d| d.insert_temp(compare_key, compare));
            }
            let w = ui.available_width();
            let r = ui.add_sized(
                [w, qt::ROW_H],
                egui::Button::new(egui::RichText::new(crate::l10n::t("Update Preview")).color(egui::Color32::WHITE)),
            );
            f.notes.push(("update_preview", r.rect));
            if r.clicked() {
                preview_snapshot(f, ui, true);
            }
            let pending = ui.data(|d| d.get_temp::<bool>(egui::Id::unique(("tstar.preview.pending", id)))).unwrap_or(true);
            progress_bar(ui, if pending { 0.0 } else { 1.0 });
            f.inner_clicked = Some(f.buttons(ui, &[Stretch, Close, Apply(false)], ctx.target.is_some()));
        });
    });
}

/// The groups of the steps of Solar Post-Processing.
fn solar_steps(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    let small = |ui: &mut Ui, text: &str| {
        ui.add(
            egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE)).min_size(egui::vec2(70.0, qt::ROW_H)),
        )
    };
    // --- normalisation ---
    f.group_check(ui, "Normalize brightness levels", "normalize", |f, ui| {
        let lw = Form::form_width(ui, &["Min:", "Max:"]);
        f.form_row(ui, lw, "Min:", |f, ui| f.spin(ui, "norm_min", 90.0));
        f.form_row(ui, lw, "Max:", |f, ui| f.spin(ui, "norm_max", 90.0));
    });
    // --- deconvolution ---
    qt::group(ui, crate::l10n::t("Lucy-Richardson Deconvolution"), |ui| {
        let lw = Form::form_width(ui, &["Sigma:", "Iterations:"]);
        f.form_row(ui, lw, "Sigma:", |f, ui| {
            f.spin(ui, "lr_sigma", 80.0);
            ui.scope(|ui| {
                ui.set_width(ui.available_width() - 8.0);
                f.slider(ui, "lr_sigma");
            });
        });
        f.form_row(ui, lw, "Iterations:", |f, ui| {
            f.spin(ui, "lr_iters", 80.0);
            qt::label(ui, if f.f("lr_iters") < 0.5 { "(off)" } else { "" });
        });
        f.check(ui, "Prevent ringing around overexposed areas", "deringing");
    });
    // --- unsharp masks ---
    f.mark("masks");
    let sel_key = egui::Id::unique(("solar.mask", id));
    let mut masks = solar_masks(f);
    let mut sel: usize = ui.data(|d| d.get_temp(sel_key)).unwrap_or(0).min(masks.len() - 1);
    let mut changed = false;
    qt::group(ui, crate::l10n::t("Unsharp Masking"), |ui| {
        qt::row(ui, |ui| {
            qt::label(ui, "Mask:");
            let options: Vec<(String, String)> = (0..masks.len()).map(|i| (i.to_string(), format!("{}", i + 1))).collect();
            let mut current = sel.to_string();
            if qt::combo(ui, ("solar.mask.combo", id), &mut current, &options, 70.0) {
                sel = current.parse().unwrap_or(0);
            }
            let add = small(ui, "Add");
            f.notes.push(("mask_add", add.rect));
            if add.clicked() {
                masks.insert(sel + 1, [0.0, 1.3, 1.0, 1.0, 0.01, 0.1]);
                sel += 1;
                changed = true;
            }
            let remove = ui.add_enabled_ui(masks.len() > 1, |ui| small(ui, "Remove")).inner;
            f.notes.push(("mask_remove", remove.rect));
            if remove.clicked() && masks.len() > 1 {
                masks.remove(sel);
                sel = sel.min(masks.len() - 1);
                changed = true;
            }
        });
        let m = &mut masks[sel];
        let mut adaptive = m[0] != 0.0;
        if qt::check(ui, &mut adaptive, "Adaptive (amount follows the brightness)").changed() {
            m[0] = if adaptive { 1.0 } else { 0.0 };
            changed = true;
        }
        let rows: &[(&str, usize, f64, f64, usize, f64)] = if adaptive {
            &[
                ("Sigma:", 1, 0.1, 100.0, 2, 0.05),
                ("Amount min:", 2, 0.0, 100.0, 2, 0.05),
                ("Amount max:", 3, 0.0, 100.0, 2, 0.05),
                ("Threshold:", 4, 0.0, 1.0, 3, 0.005),
                ("Transition width:", 5, 0.001, 1.0, 3, 0.005),
            ]
        } else {
            &[("Sigma:", 1, 0.1, 100.0, 2, 0.05), ("Amount:", 3, 0.0, 100.0, 2, 0.05)]
        };
        let labels: Vec<&str> = rows.iter().map(|r| r.0).collect();
        let lw = Form::form_width(ui, &labels);
        for &(label, k, min, max, decimals, step) in rows {
            f.form_row(ui, lw, label, |_, ui| {
                if qt::spin(ui, &mut m[k], min, max, decimals, step, 90.0).changed() {
                    changed = true;
                }
            });
        }
        if !adaptive {
            qt::label(ui, "1 leaves the stack as it is, above 1 sharpens");
        }
    });
    ui.data_mut(|d| d.insert_temp(sel_key, sel));
    if changed {
        store_solar_masks(f, &masks);
    }
    // --- tone curve ---
    qt::group(ui, crate::l10n::t("Tone Curve"), |ui| solar_curve_editor(f, ui, ctx));
    // --- finish ---
    qt::group(ui, crate::l10n::t("Finish"), |ui| {
        let lw = Form::form_width(ui, &["Colourise:", "Show:"]);
        f.form_row(ui, lw, "Colourise:", |f, ui| {
            let w = ui.available_width() - 8.0;
            f.combo(ui, "palette", None, w);
        });
        f.form_row(ui, lw, "Show:", |f, ui| {
            let w = ui.available_width() - 8.0;
            f.combo(ui, "stage", None, w);
        });
        qt::label(ui, "Crop the result with Rotate & Crop");
    });
    // --- settings files ---
    qt::group(ui, crate::l10n::t("Settings File"), |ui| {
        qt::row(ui, |ui| {
            let load = small(ui, "Load...");
            f.notes.push(("preset_load", load.rect));
            if load.clicked() {
                f.pick = Some("solar_preset_load");
            }
            let save = small(ui, "Save...");
            f.notes.push(("preset_save", save.rect));
            if save.clicked() {
                f.pick = Some("solar_preset_save");
            }
            let reset = small(ui, "Reset");
            f.notes.push(("preset_reset", reset.rect));
            if reset.clicked() {
                for (k, v) in [
                    ("normalize", json!(false)),
                    ("norm_min", json!(0.0)),
                    ("norm_max", json!(1.0)),
                    ("lr_sigma", json!(1.0)),
                    ("lr_iters", json!(0)),
                    ("deringing", json!(false)),
                    ("masks", json!("0,1.3,1,1,0.01,0.1")),
                    ("curve", json!("0,0;1,1")),
                    ("smooth", json!(true)),
                    ("gamma_mode", json!(false)),
                    ("gamma", json!(1.0)),
                ] {
                    f.set(k, v);
                }
            }
        });
    });
}

/// The free tone curve: the points over the histogram of the stack before the curve. A click
/// adds a point, a drag moves it between its neighbours, a right click removes it (two stay).
fn solar_curve_editor(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    f.mark("curve");
    let mem_id = egui::Id::unique(("solar.curve.view", f.id));
    let mut view: SolarCurveView = ui.data(|d| d.get_temp(mem_id)).unwrap_or_default();
    let mut pts = solar_points(f);
    let gamma = f.b("gamma_mode");
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 220.0), egui::Sense::click_and_drag());
    f.notes.push(("curve_graph", rect));
    let p = ui.painter_at(rect);
    let (w, hh) = (rect.width(), rect.height());
    let to_screen = |x: f32, y: f32| egui::pos2(rect.min.x + x * w, rect.max.y - y * hh);
    p.rect_filled(rect, egui::CornerRadius::ZERO, egui::Color32::BLACK);
    // the histogram of the stack before the curve
    let mut range = None;
    if let Some(hist) = &ctx.hist {
        let n = hist.iter().map(Vec::len).max().unwrap_or(0);
        if n > 1 {
            let sum: Vec<f32> = (0..n).map(|i| hist.iter().map(|b| b.get(i).copied().unwrap_or(0.0)).sum()).collect();
            let first = sum.iter().position(|c| *c > 0.0);
            let last = sum.iter().rposition(|c| *c > 0.0);
            if let (Some(a), Some(b)) = (first, last) {
                range = Some((a as f32 / (n - 1) as f32, b as f32 / (n - 1) as f32));
            }
            let cols = w.max(1.0) as usize;
            let heights: Vec<f32> =
                crate::histplot::columns(&sum, None, (0.0, 1.0), cols).into_iter().map(|v| crate::histplot::scaled(v, view.log)).collect();
            let max = heights.iter().copied().fold(0.0f32, f32::max);
            if max > 0.0 {
                for (px, v) in heights.iter().enumerate() {
                    let x = rect.min.x + px as f32;
                    let top = rect.max.y - v / max * hh;
                    p.rect_filled(
                        egui::Rect::from_min_max(egui::pos2(x, top), egui::pos2(x + 1.0, rect.max.y)),
                        egui::CornerRadius::ZERO,
                        egui::Color32::from_gray(70),
                    );
                }
            }
        }
    }
    for i in 1..4 {
        let (x, y) = (rect.min.x + i as f32 * w / 4.0, rect.min.y + i as f32 * hh / 4.0);
        let s = egui::Stroke::new(1.0, egui::Color32::from_gray(45));
        p.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], s);
        p.line_segment([egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)], s);
    }
    if let Some(c) = solar_curve(f, &pts) {
        let line: Vec<egui::Pos2> = (0..=w as usize).map(|i| i as f32 / w).map(|x| to_screen(x, c.value(x).clamp(0.0, 1.0))).collect();
        p.add(egui::Shape::line(line, egui::Stroke::new(2.0, egui::Color32::from_rgb(250, 128, 114))));
    }
    // --- the mouse ---
    let to_curve = |pos: egui::Pos2| (((pos.x - rect.min.x) / w).clamp(0.0, 1.0), (1.0 - (pos.y - rect.min.y) / hh).clamp(0.0, 1.0));
    let nearest = |pts: &[(f32, f32)], (mx, my): (f32, f32)| {
        pts.iter()
            .enumerate()
            .map(|(i, (x, y))| (i, ((x - mx).powi(2) + (y - my).powi(2)).sqrt()))
            .filter(|(_, d)| *d < 0.04)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    };
    let mut moved = false;
    if let Some(pos) = resp.hover_pos() {
        let m = to_curve(pos);
        view.pointer = Some(m);
        if view.drag.is_none() {
            view.hover = nearest(&pts, m);
        }
    }
    if resp.secondary_clicked()
        && let Some(pos) = resp.interact_pointer_pos()
        && let Some(i) = nearest(&pts, to_curve(pos)).filter(|_| pts.len() > 2)
    {
        pts.remove(i);
        moved = true;
    }
    if ui.input(|i| i.pointer.primary_pressed())
        && resp.hovered()
        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
    {
        let m = to_curve(pos);
        match nearest(&pts, m) {
            Some(i) => view.drag = Some(i),
            // the gamma curve runs between its two end points only
            None if !gamma && pts.iter().all(|q| (q.0 - m.0).abs() > 1e-3) => {
                pts.push(m);
                pts.sort_by(|a, b| a.0.total_cmp(&b.0));
                view.drag = pts.iter().position(|q| (q.0 - m.0).abs() < 1e-6);
                moved = true;
            }
            None => {}
        }
    }
    if let Some(i) = view.drag {
        if ui.input(|i| i.pointer.primary_down()) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos())
                && i < pts.len()
            {
                let (mut mx, my) = to_curve(pos);
                if i > 0 {
                    mx = mx.max(pts[i - 1].0 + 0.001);
                }
                if i + 1 < pts.len() {
                    mx = mx.min(pts[i + 1].0 - 0.001);
                }
                if pts[i] != (mx, my) {
                    pts[i] = (mx, my);
                    moved = true;
                }
            }
        } else {
            view.drag = None;
        }
    }
    if moved {
        store_solar_points(f, &pts);
    }
    for (i, (x, y)) in pts.iter().enumerate() {
        let r = egui::Rect::from_center_size(to_screen(*x, *y), egui::vec2(7.0, 7.0));
        if Some(i) == view.drag || Some(i) == view.hover {
            p.rect_filled(r, egui::CornerRadius::ZERO, egui::Color32::GREEN);
        }
        p.rect_stroke(r, egui::CornerRadius::ZERO, egui::Stroke::new(1.0, egui::Color32::GREEN), egui::StrokeKind::Middle);
    }
    let (px, py) = view.pointer.unwrap_or((0.0, 0.0));
    qt::label(ui, &format!("Point: x={px:.3}, y={py:.3}"));
    // --- the buttons of the curve ---
    qt::row(ui, |ui| {
        let button = |ui: &mut Ui, text: &str| {
            ui.add(
                egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE))
                    .min_size(egui::vec2(60.0, qt::ROW_H)),
            )
        };
        let reset = button(ui, "Reset");
        f.notes.push(("curve_reset", reset.rect));
        if reset.clicked() {
            store_solar_points(f, &[(0.0, 0.0), (1.0, 1.0)]);
        }
        let invert = button(ui, "Invert");
        f.notes.push(("curve_invert", invert.rect));
        if invert.clicked()
            && let Ok(mut c) = astrot_ops::imppg::ToneCurve::from_points(&solar_points(f), f.b("smooth"))
        {
            c.invert();
            store_solar_points(f, c.points());
        }
        let stretch = ui.add_enabled_ui(range.is_some(), |ui| button(ui, "Stretch")).inner;
        f.notes.push(("curve_stretch", stretch.rect));
        if stretch.clicked()
            && let Some((a, b)) = range.filter(|(a, b)| b > a)
            && let Ok(mut c) = astrot_ops::imppg::ToneCurve::from_points(&solar_points(f), f.b("smooth"))
        {
            c.stretch(a, b);
            store_solar_points(f, c.points());
        }
        let mut log = view.log;
        if qt::check(ui, &mut log, "Log").changed() {
            view.log = log;
        }
    });
    qt::row(ui, |ui| {
        f.check(ui, "Smooth", "smooth");
        ui.add_space(12.0);
        f.check(ui, "Gamma:", "gamma_mode");
        ui.add_enabled_ui(f.b("gamma_mode"), |ui| f.spin(ui, "gamma", 80.0));
    });
    if f.b("gamma_mode") && pts.len() > 2 {
        qt::label(ui, "The gamma curve uses the first and the last point");
    }
    ui.data_mut(|d| d.insert_temp(mem_id, view));
}

/// The dialogs whose preview is the viewer inside the dialog, not the image window.
pub fn previews_inside(command: &str) -> bool {
    matches!(
        command,
        "star_halo_removal"
            | "freqsep"
            | "morphology"
            | "wavescale_hdr"
            | "wavescale_dark_enhance"
            | "selective_lum"
            | "planetproj"
            | "solar_process"
            | "clahe"
            | "selective_color"
            | "multiscale_decomp"
            | "raw_editor"
            | "astrospike"
            | "perfectpalette"
            | "nb_normalization"
            | "nb_rgb_stars"
            | "star_recomposition"
            | "blend"
    )
}

/// The buttons of a preview: "-", "+" and "Fit". The wheel, a drag and a double click do the same
/// on the picture, as their tooltip says.
fn zoom_buttons(f: &mut Form, ui: &mut Ui) {
    let [out, inn, fit] = canvas_zoom_buttons(ui, f.id);
    f.notes.extend([("zoom_out", out), ("zoom_in", inn), ("zoom_fit", fit)]);
}

/// The buttons of a canvas drawn with [`crate::viewzoom::canvas_view`], and their places.
pub(crate) fn canvas_zoom_buttons(ui: &mut Ui, id: u64) -> [egui::Rect; 3] {
    let zoom_key = egui::Id::unique(("tstar.view.zoom", id));
    let now: f32 = ui.data(|d| d.get_temp(egui::Id::unique(("tstar.view.zoom_now", id)))).unwrap_or(1.0);
    let small = |ui: &mut Ui, text: &str, w: f32| {
        ui.add(egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE)).min_size(egui::vec2(w, qt::ROW_H)))
            .on_hover_text(crate::l10n::t(ZOOM_HINT))
    };
    let (out, inn, fit) = (small(ui, "-", 30.0), small(ui, "+", 30.0), small(ui, "Fit", 40.0));
    if out.clicked() {
        ui.data_mut(|d| d.insert_temp(zoom_key, now * 0.8));
    }
    if inn.clicked() {
        ui.data_mut(|d| d.insert_temp(zoom_key, now * 1.25));
    }
    if fit.clicked() {
        ui.data_mut(|d| {
            d.remove::<f32>(zoom_key);
            d.remove::<egui::Vec2>(egui::Id::unique(("tstar.view.pan", id)));
        });
    }
    [out.rect, inn.rect, fit.rect]
}

/// What the mouse does on a preview.
const ZOOM_HINT: &str = "Zoom with the wheel, drag to pan, double-click to fit.";

/// The zoom row under the preview of a dialog: the buttons and the zoom as `1.00x`.
fn zoom_row(f: &mut Form, ui: &mut Ui) {
    qt::row(ui, |ui| {
        qt::label(ui, "Zoom:");
        zoom_buttons(f, ui);
        let now: f32 = ui.data(|d| d.get_temp(egui::Id::unique(("tstar.view.zoom_now", f.id)))).unwrap_or(1.0);
        let (r, _) = ui.allocate_exact_size(egui::vec2(60.0, qt::ROW_H), egui::Sense::hover());
        ui.painter().text(
            r.left_center(),
            egui::Align2::LEFT_CENTER,
            format!("{now:.2}x"),
            egui::FontId::proportional(13.0),
            egui::Color32::WHITE,
        );
    });
}

/// "Apply to:" of the dialogs that can write a new view (`m_applyTargetCombo`).
const APPLY_TO: &[(&str, &str)] = &[("0", "Overwrite active view"), ("1", "Create new view")];

/// The viewer of a dialog over the room the zoom row and the buttons leave.
fn dialog_view(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let h = (ui.available_height() - 2.0 * qt::ROW_H - 3.0 * qt::SPACING - ctx.reserve).max(120.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
    f.notes.push(("embedded_preview", rect));
}

/// A filter of Narrowband Extraction: its key, its two lines, their centres and passbands in nm.
type NbFilter = (&'static str, [&'static str; 2], [f64; 2], [f64; 2]);

/// The lines and the passbands of the filters of Narrowband Extraction.
const NB_FILTERS: [NbFilter; 3] = [
    ("ha_oiii", ["Ha", "OIII"], [656.28, 500.70], [7.0, 6.5]),
    ("sii_oiii", ["SII", "OIII"], [671.64, 500.70], [7.0, 6.5]),
    ("sii_hb", ["SII", "H\u{3b2}"], [671.64, 486.13], [7.0, 6.5]),
];

/// Narrowband Extraction (560 x 620): "Filter" (the type, the two lines), "Calibration" (Step 1 the
/// spectra of the field, Step 2 the mixing matrix, and what it found) and "Advanced" (the weights Q,
/// the median, the fallback); then Close and "Step 3: Extract Channels", which opens the two lines
/// as new views.
fn narrowband_extraction(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    f.mark("matrix");
    f.decimals.extend([("center1", 2), ("center2", 2), ("bw1", 1), ("bw2", 1), ("sigma", 1), ("q1", 2), ("q2", 2)]);
    let custom = f.s("preset") == "custom";
    let names: [String; 2] = match NB_FILTERS.iter().find(|n| n.0 == f.s("preset")) {
        Some(n) => [n.1[0].to_string(), n.1[1].to_string()],
        None => [("line1", "Line1"), ("line2", "Line2")].map(|(k, d)| {
            let s = f.s(k);
            if s.trim().is_empty() { d.to_string() } else { s }
        }),
    };
    let before = f.values.get("preset").cloned();
    qt::group(ui, crate::l10n::t("Filter"), |ui| {
        let lw = Form::form_width(ui, &["Filter type:", "Line 1 name:", "Line 2 name:", "OIII center (nm):"]);
        f.form_row(ui, lw, "Filter type:", |f, ui| {
            let w = ui.available_width() - 8.0;
            f.combo(ui, "preset", None, w);
        });
        ui.add_enabled_ui(custom, |ui| {
            for (label, key) in [("Line 1 name:", "line1"), ("Line 2 name:", "line2")] {
                f.form_row(ui, lw, label, |f, ui| {
                    let w = ui.available_width() - 8.0;
                    f.line_edit(ui, key, w, "");
                });
            }
        });
        for (k, (center, bw)) in [("center1", "bw1"), ("center2", "bw2")].into_iter().enumerate() {
            let label = crate::l10n::t("%1 center (nm):").replace("%1", &names[k]);
            f.form_row(ui, lw, &label, |f, ui| {
                qt::row(ui, |ui| {
                    f.spin(ui, center, 90.0);
                    qt::label(ui, "Bandwidth (FWHM):");
                    f.spin(ui, bw, 70.0);
                });
            });
        }
    });
    if f.values.get("preset").cloned() != before {
        // `_on_preset_changed`: the lines of the filter, and the matrix of the other one is void
        if let Some(n) = NB_FILTERS.iter().find(|n| n.0 == f.s("preset")) {
            f.set("center1", json!(n.2[0]));
            f.set("center2", json!(n.2[1]));
            f.set("bw1", json!(n.3[0]));
            f.set("bw2", json!(n.3[1]));
        }
        f.set("matrix", json!(""));
        ui.data_mut(|d| d.remove::<String>(nbextract_result_id(id)));
    }
    qt::group(ui, crate::l10n::t("Calibration"), |ui| {
        qt::row(ui, |ui| {
            qt::label(ui, "Max cal stars:");
            f.spin(ui, "maxstars", 70.0);
            qt::label(ui, "Star detect sigma:");
            f.spin(ui, "sigma", 70.0);
        });
        let w = ui.available_width();
        let button = |ui: &mut Ui, text: &str, on: bool| {
            let b = egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE));
            ui.add_enabled_ui(on, |ui| ui.add_sized([w, qt::ROW_H], b)).inner
        };
        if button(ui, "Step 1: Gaia Spectra of the Field...", true).clicked() {
            f.action = Some("nb_library");
        }
        if button(ui, "Step 2: Calibrate Mixing Matrix", ctx.target.is_some()).clicked() {
            f.action = Some("nb_calibrate");
        }
        let text = ui
            .data(|d| d.get_temp::<String>(nbextract_result_id(id)))
            .unwrap_or_else(|| crate::l10n::t("Mixing matrix: (not yet calibrated)").to_string());
        // the room of the seven lines of a calibration, whatever the text
        egui::ScrollArea::vertical().id_salt(("nbextract.result", id)).max_height(136.0).auto_shrink([false, false]).show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(egui::Color32::from_rgb(0xaa, 0xaa, 0xaa)));
        });
    });
    qt::group(ui, crate::l10n::t("Advanced"), |ui| {
        for (k, key) in ["q1", "q2"].into_iter().enumerate() {
            let label = crate::l10n::t("Line %1 (%2) mixing strength Q:").replace("%1", &(k + 1).to_string()).replace("%2", &names[k]);
            qt::row(ui, |ui| {
                qt::label(ui, &label);
                qt::right(ui, |ui| {
                    f.spin(ui, key, 70.0);
                    f.slider(ui, key);
                });
            });
        }
        f.check(ui, "Match output median to source", "match");
        f.check(ui, "Stellar flux color mixing when the matrix cannot be fitted", "fallback");
    });
}

/// What the calibration of Narrowband Extraction found, kept by the window.
pub fn nbextract_result_id(id: u64) -> egui::Id {
    egui::Id::unique(("tstar.nbextract.result", id))
}

/// Position of the radius slider of Frequency Separation (1 to 100) for a radius, and the other
/// way round (`_map_slider_to_radius`: 0.1 to 1, 1 to 10 and 10 to 100, each over its stretch).
fn freqsep_radius(pos: f64) -> f64 {
    if pos <= 10.0 {
        0.1 + pos / 10.0 * 0.9
    } else if pos <= 50.0 {
        1.0 + (pos - 10.0) / 40.0 * 9.0
    } else {
        10.0 + (pos - 50.0) / 50.0 * 90.0
    }
}

fn freqsep_position(radius: f64) -> f64 {
    if radius <= 1.0 {
        (radius - 0.1) / 0.9 * 10.0
    } else if radius <= 10.0 {
        10.0 + (radius - 1.0) / 9.0 * 40.0
    } else {
        50.0 + (radius - 10.0) / 90.0 * 50.0
    }
}

/// Frequency Separation (1120 x 720): on the left "Separation" (Method, Radius, Tolerance), "HF
/// Enhancements" (the gain, the wavelet, the denoise, how many times they are applied) and
/// "Layers" (LF and HF taken from other views); on the right "Show:" and the preview viewer of
/// the combined image or of one of the layers with its zoom row. "Push LF", "Push HF" and
/// "Combine to New View" open new views; Apply writes the combined image over the view.
fn frequency_separation(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    f.decimals.extend([("radius", 2), ("sharpen", 2), ("boost", 2), ("strength", 2)]);
    let h = (ui.available_height() - qt::ROW_H - 2.0 * qt::SPACING - ctx.reserve).max(200.0);
    let left_w = 330.0 + qt::column_extra(ui);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.set_min_height(h);
            // a short window scrolls the controls and keeps its buttons
            egui::ScrollArea::vertical().max_height(h).auto_shrink([false, true]).quiet(ui, ("freqsep.left", f.id), |ui| {
                ui.set_width(left_w - 8.0);
                qt::group(ui, crate::l10n::t("Separation"), |ui| {
                    let lw = Form::form_width(ui, &["Method:", "Radius:", "Tolerance:"]);
                    f.form_row(ui, lw, "Method:", |f, ui| {
                        let w = ui.available_width() - 8.0;
                        f.combo(ui, "method", None, w);
                    });
                    f.form_row(ui, lw, "Radius:", |f, ui| {
                        f.mark("radius");
                        ui.scope(|ui| {
                            ui.set_width(ui.available_width() - 78.0 - qt::SPACING);
                            let mut pos = freqsep_position(f.f("radius")).clamp(1.0, 100.0);
                            if qt::slider(ui, &mut pos, 1.0, 100.0).changed() {
                                f.set("radius", json!((freqsep_radius(pos.round()) * 1e4).round() / 1e4));
                            }
                        });
                        f.spin(ui, "radius", 78.0);
                    });
                    let bilateral = f.s("method") == "bilateral";
                    ui.add_enabled_ui(bilateral, |ui| {
                        f.form_row(ui, lw, "Tolerance:", |f, ui| {
                            ui.scope(|ui| {
                                ui.set_width(ui.available_width() - 78.0 - qt::SPACING);
                                f.slider(ui, "tolerance");
                            });
                            f.spin(ui, "tolerance", 78.0);
                        });
                    });
                });
                qt::group(ui, crate::l10n::t("HF Enhancements"), |ui| {
                    let lw = Form::form_width(ui, &["Sharpen Scale:", "Wavelet Level:", "Wavelet Boost:", "Denoise Strength:", "Applied:"]);
                    let row = |f: &mut Form, ui: &mut Ui, on: bool, label: &str, key: &'static str| {
                        ui.add_enabled_ui(on, |ui| {
                            f.form_row(ui, lw, label, |f, ui| {
                                ui.scope(|ui| {
                                    ui.set_width(ui.available_width() - 78.0 - qt::SPACING);
                                    f.slider(ui, key);
                                });
                                f.spin(ui, key, 78.0);
                            });
                        });
                    };
                    f.check(ui, "Enable Sharpen Scale", "scale");
                    let on = f.b("scale");
                    row(f, ui, on, "Sharpen Scale:", "sharpen");
                    f.check(ui, "Enable Wavelet Sharpening", "wavelet");
                    let on = f.b("wavelet");
                    row(f, ui, on, "Wavelet Level:", "level");
                    row(f, ui, on, "Wavelet Boost:", "boost");
                    f.check(ui, "Enable HF Denoise", "denoise");
                    let on = f.b("denoise");
                    row(f, ui, on, "Denoise Strength:", "strength");
                    row(f, ui, true, "Applied:", "passes");
                });
                qt::group(ui, crate::l10n::t("Layers"), |ui| {
                    load_slot(f, ui, ctx, "lf", "Load LF (View)", "From the separation", SLOT_LOADED);
                    load_slot(f, ui, ctx, "hf", "Load HF (View)", "From the separation", SLOT_LOADED);
                    let loaded = ["lf", "hf"].iter().any(|k| f.values.get(*k).is_some_and(|v| !v.is_null()));
                    let w = ui.available_width();
                    let b = egui::Button::new(egui::RichText::new(crate::l10n::t("Use the Separation Again")).color(egui::Color32::WHITE));
                    if ui.add_enabled_ui(loaded, |ui| ui.add_sized([w, qt::ROW_H], b)).inner.clicked() {
                        f.set("lf", Value::Null);
                        f.set("hf", Value::Null);
                    }
                });
            });
        });
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            qt::row(ui, |ui| {
                qt::label(ui, "Show:");
                f.combo(ui, "output", None, 180.0);
            });
            dialog_view(f, ui, ctx);
            zoom_row(f, ui);
        });
    });
}

/// `StarHaloRemovalDialog` ("Star Halo Removal", 900 x 640): "Halo removal parameters" with
/// "Reduction:" (slider 0 to 3 and its name), "Linear data" and "Apply to:", the preview viewer with
/// its zoom row, then Preview, Reset, Cancel and Apply.
fn star_halo_removal(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    qt::group(ui, crate::l10n::t("Halo removal parameters"), |ui| {
        let lw = Form::form_width(ui, &["Reduction:", "Apply to:"]);
        f.form_row(ui, lw, "Reduction:", |f, ui| {
            let names = ["Extra Low", "Low", "Medium", "High"];
            let name = names[(f.f("level").round() as usize).min(3)];
            ui.scope(|ui| {
                ui.set_width(ui.available_width() - 90.0 - qt::SPACING);
                f.slider(ui, "level");
            });
            let (r, _) = ui.allocate_exact_size(egui::vec2(90.0, qt::ROW_H), egui::Sense::hover());
            ui.painter().text(
                r.left_center(),
                egui::Align2::LEFT_CENTER,
                crate::l10n::t(name),
                egui::FontId::proportional(13.0),
                egui::Color32::WHITE,
            );
        });
        f.form_row(ui, lw, "", |f, ui| f.check(ui, "Linear data", "linear"));
        f.form_row(ui, lw, "Apply to:", |f, ui| {
            let w = ui.available_width() - 8.0;
            f.combo(ui, "apply_to", Some(APPLY_TO), w);
        });
    });
    dialog_view(f, ui, ctx);
    zoom_row(f, ui);
}

/// `MorphologyDialog` ("Morphological Operations", 900 x 640): "Morphological Parameters"
/// with "Operation:" (Erosion, Dilation, Opening, Closing), "Kernel size:" (slider and spin, odd,
/// 1 to 31), "Iterations:" (1 to 10) and "Apply to:", the preview viewer with its zoom row, then
/// Preview, Reset, Cancel and Apply. The engine's other operations follow in the combo.
fn morphology(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    f.ranges.push(("size", 1.0, 31.0, 2.0));
    f.ranges.push(("iterations", 1.0, 10.0, 1.0));
    qt::group(ui, crate::l10n::t("Morphological Parameters"), |ui| {
        let lw = Form::form_width(ui, &["Operation:", "Kernel size:", "Iterations:", "Apply to:"]);
        f.form_row(ui, lw, "Operation:", |f, ui| {
            let w = ui.available_width() - 8.0;
            let ops: &[(&str, &str)] = &[
                ("0", "Erosion"),
                ("1", "Dilation"),
                ("2", "Opening"),
                ("3", "Closing"),
                ("4", "Gradient"),
                ("5", "Top hat"),
                ("6", "Black hat"),
            ];
            f.combo(ui, "op", Some(ops), w);
        });
        for (label, key) in [("Kernel size:", "size"), ("Iterations:", "iterations")] {
            f.form_row(ui, lw, label, |f, ui| {
                ui.scope(|ui| {
                    ui.set_width(ui.available_width() - 70.0 - qt::SPACING);
                    f.slider(ui, key);
                });
                f.spin(ui, key, 70.0);
            });
        }
        // `m_spinKernel`: an even size moves to the next odd one.
        let k = f.f("size").round() as i64;
        if k % 2 == 0 {
            f.set("size", json!(k + 1));
        }
        f.form_row(ui, lw, "Apply to:", |f, ui| {
            let w = ui.available_width() - 8.0;
            f.combo(ui, "apply_to", Some(APPLY_TO), w);
        });
    });
    dialog_view(f, ui, ctx);
    zoom_row(f, ui);
}

/// `ClaheDialog` ("CLAHE (Contrast Limited Adaptive Histogram Equalization)", 800 x 600):
/// "Parameters" with "Clip Limit:", "Grid Size:" (`8x8`) and "Opacity:" (`100%`), each a slider and
/// its value, the preview viewer, then Preview, Reset, Close and Apply.
fn clahe(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    qt::group(ui, crate::l10n::t("Parameters"), |ui| {
        let lw = Form::form_width(ui, &["Clip Limit:", "Grid Size:", "Opacity:"]);
        let rows: [(&str, &'static str); 3] = [("Clip Limit:", "clip"), ("Grid Size:", "size"), ("Opacity:", "opacity")];
        for (label, key) in rows {
            let shown = match key {
                "clip" => format!("{:.2}", f.f(key)),
                "size" => {
                    let n = f.f(key).round() as i64;
                    format!("{n}x{n}")
                }
                _ => format!("{}%", f.f(key).round() as i64),
            };
            f.form_row(ui, lw, label, |f, ui| {
                ui.scope(|ui| {
                    ui.set_width(ui.available_width() - 40.0 - qt::SPACING);
                    f.slider(ui, key);
                });
                let (r, _) = ui.allocate_exact_size(egui::vec2(40.0, qt::ROW_H), egui::Sense::hover());
                ui.painter().text(
                    r.left_center(),
                    egui::Align2::LEFT_CENTER,
                    shown,
                    egui::FontId::proportional(13.0),
                    egui::Color32::WHITE,
                );
            });
        }
    });
    dialog_view(f, ui, ctx);
    zoom_row(f, ui);
}

/// The presets of `SelectiveColorDialog` (name, hue start, hue end).
const HUE_PRESETS: &[(&str, f64, f64)] = &[
    ("Custom", 0.0, 360.0),
    ("Red", 340.0, 20.0),
    ("Orange", 15.0, 45.0),
    ("Yellow", 45.0, 70.0),
    ("Green", 70.0, 170.0),
    ("Cyan", 170.0, 200.0),
    ("Blue", 200.0, 270.0),
    ("Magenta", 270.0, 340.0),
];

/// `SelectiveColorDialog` ("Selective Color Correction", 950 x 700): on the left "Hue
/// Selection" (Preset, Hue Start / Hue End, Smoothness / Min Chroma, Intensity, Invert, Show Mask),
/// "CMY Adjustments", "RGB Adjustments", "Luminance / Saturation / Contrast" and Reset, Close,
/// Apply; on the right the preview viewer (at least 400 x 400).
fn selective_color(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    f.ranges.push(("smoothness", 0.0, 60.0, 1.0));
    f.decimals.extend([("huestart", 0), ("hueend", 0), ("smoothness", 2)]);
    let h = ui.available_height();
    let left_w = 430.0 + qt::column_extra(ui);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.set_min_height(h);
            ui.spacing_mut().item_spacing.y = 8.0;
            // The controls scroll above the buttons, which stay on the bottom edge of the column.
            let bar = qt::ROW_H + qt::SPACING;
            egui::ScrollArea::vertical().max_height((ui.available_height() - bar).max(60.0)).auto_shrink([false, true]).quiet(
                ui,
                ("tstar.column", f.id),
                |ui| {
                    qt::group(ui, crate::l10n::t("Hue Selection"), |ui| {
                        let lw = Form::form_width(ui, &["Preset:", "Hue Start (deg):", "Smoothness (deg):", "Intensity:"]);
                        let lw2 = Form::form_width(ui, &["Hue End (deg):", "Min Chroma:"]);
                        f.form_row(ui, lw, "Preset:", |f, ui| {
                            let w = ui.available_width() - 8.0;
                            let options: Vec<(String, String)> = HUE_PRESETS.iter().map(|(n, ..)| (n.to_string(), n.to_string())).collect();
                            let mut cur = f.s("preset");
                            if cur.is_empty() {
                                cur = "Custom".into();
                            }
                            if qt::combo(ui, ("tstar.preset", f.id), &mut cur, &options, w)
                                && let Some((_, a, b)) = HUE_PRESETS.iter().find(|(n, ..)| *n == cur)
                            {
                                f.set("preset", json!(cur));
                                f.set("huestart", json!(a));
                                f.set("hueend", json!(b));
                            }
                        });
                        let pair = |f: &mut Form, ui: &mut Ui, a: (&str, &'static str), b: (&str, &'static str)| {
                            f.form_row(ui, lw, a.0, |f, ui| {
                                let w = (ui.available_width() - lw2 - qt::SPACING) / 2.0;
                                f.spin(ui, a.1, w.max(72.0));
                                let (r, _) = ui.allocate_exact_size(egui::vec2(lw2, qt::ROW_H), egui::Sense::hover());
                                ui.painter().text(
                                    r.left_center(),
                                    egui::Align2::LEFT_CENTER,
                                    crate::l10n::t(b.0),
                                    egui::FontId::proportional(13.0),
                                    egui::Color32::WHITE,
                                );
                                let w = ui.available_width() - 8.0;
                                f.spin(ui, b.1, w.max(72.0));
                            });
                        };
                        pair(f, ui, ("Hue Start (deg):", "huestart"), ("Hue End (deg):", "hueend"));
                        pair(f, ui, ("Smoothness (deg):", "smoothness"), ("Min Chroma:", "minchroma"));
                        f.form_row(ui, lw, "Intensity:", |f, ui| {
                            let w = (ui.available_width() - lw2 - qt::SPACING) / 2.0;
                            f.spin(ui, "intensity", w.max(72.0));
                            ui.scope(|ui| {
                                ui.set_width(lw2);
                                f.check(ui, "Invert", "invert");
                            });
                            f.check(ui, "Show Mask", "show_mask");
                        });
                    });
                    let sliders = |f: &mut Form, ui: &mut Ui, title: &str, rows: [(&str, &'static str); 3]| {
                        qt::group(ui, title, |ui| {
                            let lw = Form::form_width(ui, &rows.map(|r| r.0));
                            for (label, key) in rows {
                                f.form_row(ui, lw, label, |f, ui| f.slider(ui, key));
                            }
                        });
                    };
                    sliders(f, ui, "CMY Adjustments", [("Cyan:", "cyan"), ("Magenta:", "magenta"), ("Yellow:", "yellow")]);
                    sliders(f, ui, "RGB Adjustments", [("Red:", "red"), ("Green:", "green"), ("Blue:", "blue")]);
                    sliders(
                        f,
                        ui,
                        "Luminance / Saturation / Contrast",
                        [("Luminance:", "luminance"), ("Saturation:", "saturation"), ("Contrast:", "contrast")],
                    );
                },
            );
            let room = ui.available_height() - qt::ROW_H - qt::SPACING;
            if room > 0.0 {
                ui.add_space(room);
            }
            f.inner_clicked = Some(f.buttons(ui, &[Reset, Stretch, Close, Apply(false)], ctx.target.is_some()));
        });
        ui.vertical(|ui| {
            let size = egui::vec2(ui.available_width().max(200.0), (h - qt::ROW_H - qt::SPACING).max(120.0));
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            f.notes.push(("embedded_preview", rect));
            zoom_row(f, ui);
        });
    });
}

/// The rows of a tool in one column, group by group, that scrolls when the window is short, and the
/// preview of its result over the rest of the window.
fn rows_and_preview(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let h = ui.available_height();
    let left_w = 430.0 + qt::column_extra(ui);
    let command = f.command.clone();
    let params = f.params;
    let marks = crate::dialogs::PARAM_GROUPS.iter().find(|(c, _)| *c == command).map_or(&[][..], |(_, g)| *g);
    let mut groups: Vec<(&str, Vec<&'static Param>)> = Vec::new();
    for p in params {
        if let Some((_, title)) = marks.iter().find(|(k, _)| *k == p.key) {
            groups.push((title, Vec::new()));
        }
        if let Some((_, rows)) = groups.last_mut() {
            rows.push(p);
        }
        f.mark(p.key);
    }
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.set_min_height(h);
            ui.spacing_mut().item_spacing.y = 8.0;
            let bar = qt::ROW_H + qt::SPACING;
            let rows_h = (ui.available_height() - bar).max(60.0);
            egui::ScrollArea::vertical().max_height(rows_h).auto_shrink([false, true]).quiet(ui, ("tstar.column", f.id), |ui| {
                for (title, rows) in &groups {
                    let rows: Vec<&Param> =
                        rows.iter().copied().filter(|p| crate::dialogs::param_visible(&command, p.key, f.values)).collect();
                    if rows.is_empty() {
                        continue;
                    }
                    let labels: Vec<String> = rows
                        .iter()
                        .filter(|p| !matches!(p.kind, ParamKind::Bool { .. }))
                        .map(|p| crate::dialogs::label_stem(p.label))
                        .collect();
                    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                    let lw = Form::form_width(ui, &labels);
                    qt::group(ui, crate::l10n::t(title), |ui| {
                        let mut rows = rows.into_iter().peekable();
                        while let Some(p) = rows.next() {
                            let label = crate::dialogs::label_stem(p.label);
                            match p.kind {
                                // Two boxes in a row share it.
                                ParamKind::Bool { .. } => match rows.next_if(|n| matches!(n.kind, ParamKind::Bool { .. })) {
                                    Some(next) => ui.columns(2, |c| {
                                        qt::row(&mut c[0], |ui| f.check(ui, p.label, p.key));
                                        qt::row(&mut c[1], |ui| f.check(ui, next.label, next.key));
                                    }),
                                    None => qt::row(ui, |ui| f.check(ui, p.label, p.key)),
                                },
                                ParamKind::Choice { .. } | ParamKind::IntChoice { .. } => f.form_combo(ui, lw, &label, p.key),
                                _ => f.form_row(ui, lw, &label, |f, ui| {
                                    qt::right(ui, |ui| {
                                        f.spin(ui, p.key, 76.0);
                                        f.slider(ui, p.key);
                                    });
                                }),
                            }
                        }
                    });
                }
            });
            let room = ui.available_height() - qt::ROW_H - qt::SPACING;
            if room > 0.0 {
                ui.add_space(room);
            }
            f.inner_clicked = Some(f.buttons(ui, &[Reset, Stretch, Cancel, Apply(false)], ctx.target.is_some()));
        });
        ui.vertical(|ui| {
            let size = egui::vec2(ui.available_width().max(200.0), (h - qt::ROW_H - qt::SPACING).max(120.0));
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            f.notes.push(("embedded_preview", rect));
            zoom_row(f, ui);
        });
    });
}

/// A rich `QLabel`: runs of plain and bold text that wrap over the width.
fn rich_line(ui: &mut Ui, runs: &[(&str, bool)]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (text, bold) in runs {
            if *bold {
                qt::bold_label(ui, text, egui::Color32::WHITE);
            } else {
                ui.label(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE));
            }
        }
    });
}

/// `PixelMathDialog` ("Pixel Math (Pro)", 720 x 520, margins 15, spacing 10): the help, the
/// "Image References" of the open views (`I1` ... `I10`), "Channel Expressions", "Rescale result
/// (maps min--max to 0--1)", the status line, then Cancel and Apply.
fn pixel_math(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    ui.spacing_mut().item_spacing.y = 10.0;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        rich_line(ui, &[("Current image channels:", true), (" r, g, b    ", false), ("Constants:", true), (" pi, e", false)]);
        rich_line(
            ui,
            &[("Cross-image refs:", true), (" I1, I2, ... I10   (auto-channel)   or   I1.r / I1.g / I1.b   (explicit channel)", false)],
        );
        rich_line(
            ui,
            &[("Channel targets:", true), (" R = ...; G = ...; B = ...;   (omit any target to leave that channel unchanged)", false)],
        );
        rich_line(ui, &[("Single expression", true), (" (no target): applies to all channels using auto-channel context.", false)]);
        rich_line(ui, &[("Operators:", true), (" + - * / ^ % ~(invert) ! < <= > >= == != && ||", false)]);
        rich_line(ui, &[("Functions:", true), (" mtf(m,x) gamma(x,g) clamp(x,lo,hi) iif(cond,t,f) min max pow", false)]);
        rich_line(ui, &[("      abs sqrt log log10 ln log2 exp sin cos tan asin acos atan atan2", false)]);
        rich_line(ui, &[("      sinh cosh tanh asinh arcsin floor ceil trunc sign avg(a,b,...) minimum maximum pow_safe", false)]);
        rich_line(ui, &[("      rescale(x,a,b[,lo,hi]) sigmoid(x[,k,mid]) smoothstep(e0,e1,x) lerp(a,b,t)", false)]);
        rich_line(ui, &[("Channel statistics:", true), (" med mean std mad min max percentile(x,p) normalize01 zscore", false)]);
        rich_line(ui, &[("Filters:", true), (" boxblur(x[,k]) gauss(x[,sigma]) median(x[,k]) unsharp(x[,sigma,amount])", false)]);
        rich_line(
            ui,
            &[("Colour and mask:", true), (" luma(x) ch(x,i) compose(r,g,b) lumarecom(rgb,L) mask() apply_mask(base,out,m)", false)],
        );
        rich_line(ui, &[("Variables:", true), (" img (the channel being computed), x y (0 to 1), w h", false)]);
        rich_line(ui, &[("Examples:", true), ("   R = r + I2.r * 0.5;  |  R = I1.r;  |  r + I2 * 0.3", false)]);
    });
    qt::group(ui, crate::l10n::t("Image References"), |ui| {
        ui.set_width(ui.available_width());
        if ctx.image_refs.is_empty() {
            ui.label(egui::RichText::new(crate::l10n::t("No additional images loaded.")).italics().color(egui::Color32::WHITE));
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                qt::bold_label(ui, "Available images: ", egui::Color32::WHITE);
                for (i, name) in ctx.image_refs.iter().enumerate() {
                    if i > 0 {
                        ui.label(egui::RichText::new("  |  ").color(egui::Color32::WHITE));
                    }
                    qt::bold_label(ui, &format!("I{}", i + 1), egui::Color32::WHITE);
                    ui.label(egui::RichText::new(format!(" = {name}")).color(egui::Color32::WHITE));
                }
            });
        }
    });
    qt::group(ui, crate::l10n::t("Channel Expressions"), |ui| {
        f.mark("expression");
        let mut text = f.s("expression");
        let h = (ui.available_height() - 2.0 * qt::ROW_H - 4.0 * qt::SPACING - ctx.reserve - 30.0).max(80.0);
        let r = ui.add_sized(
            [ui.available_width(), h],
            egui::TextEdit::multiline(&mut text)
                .font(egui::FontId::monospace(11.0 * 4.0 / 3.0))
                .hint_text(crate::l10n::t("R = r + I2.r * 0.5;   (or just)   r + I2 * 0.3")),
        );
        f.notes.push(("expression", r.rect));
        if r.changed() {
            f.set("expression", json!(text));
        }
    });
    f.check(ui, "Rescale result (maps min--max to 0--1)", "rescale");
    let status = ctx.result.as_ref().map_or(crate::l10n::t("Ready").to_string(), |r| crate::l10n::t_dyn(&r.status).into_owned());
    qt::row(ui, |ui| qt::label(ui, &status));
}

/// One layer row of the multiscale dialog (`ChannelOps::LayerCfg`): on, gain, threshold, amount,
/// noise reduction.
fn ms_cfgs(f: &Form, layers: usize) -> Vec<[f64; 5]> {
    let mut cfgs: Vec<[f64; 5]> = f
        .values
        .get("cfgs")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|c| {
                    let v: Vec<f64> = c.as_array().map(|x| x.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
                    let g = |i: usize, d: f64| v.get(i).copied().unwrap_or(d);
                    [g(0, 1.0), g(1, 1.0), g(2, 0.0), g(3, 0.0), g(4, 0.0)]
                })
                .collect()
        })
        .unwrap_or_default();
    // `m_cfgs.resize(layers)`: new layers start on, at gain 1, with nothing else.
    cfgs.resize(layers, [1.0, 1.0, 0.0, 0.0, 0.0]);
    cfgs
}

/// The headers of the "Layers" table of Multiscale Decomposition.
const MS_HEADS: [&str; 8] = ["On", "Layer", "Scale", "Gain", "Threshold", "Amount", "NR", "Type"];

/// The least width of the column of one of `MS_HEADS`: its header and 6 px on each side.
fn ms_head_width(p: &egui::Painter, head: &str) -> f32 {
    let font = egui::FontId::proportional(crate::theme::TEXT);
    p.layout_no_wrap(crate::l10n::t(head).to_string(), font, egui::Color32::WHITE).size().x + 12.0
}

/// `MultiscaleDecompDialog` ("Multiscale Decomposition", 1150 x 650): a splitter with the
/// preview viewer and its zoom row (-, +, Fit, 1:1) on the left two thirds, and on the right
/// "Global" (Layers, Base sigma, Linked RGB, Mode, Layer preview), the "Layers" table (On, Layer,
/// Scale, Gain, Threshold, Amount, NR, Type, the residual last), "Selected Layer" (Gain,
/// Threshold, Amount, Denoise, each a slider and a spin box), then Close, Send to New Image and
/// Apply to Image.
// The table walks the layers and then the residual row, one past the configurations.
#[allow(clippy::needless_range_loop)]
fn multiscale(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    // The residual is the box of the last row of the table.
    f.mark("residual");
    let layers = (f.f("layers").round() as usize).clamp(1, 10);
    let mut cfgs = ms_cfgs(f, layers);
    let h = ui.available_height();
    let total = ui.available_width();
    // The right column is a third of the window, or what the headers of the table need.
    let table_w: f32 = crate::parx::map_collect(&MS_HEADS[..], |t| ms_head_width(ui.painter(), t)).iter().sum::<f32>() + 20.0;
    let left_w = ((total - qt::SPACING) * 2.0 / 3.0).min(total - qt::SPACING - table_w).max(200.0).floor();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(left_w, h - qt::ROW_H - qt::SPACING), egui::Sense::hover());
            f.notes.push(("embedded_preview", rect));
            let zoom_key = egui::Id::unique(("tstar.view.zoom", id));
            let now: f32 = ui.data(|d| d.get_temp(egui::Id::unique(("tstar.view.zoom_now", id)))).unwrap_or(1.0);
            qt::row(ui, |ui| {
                let buttons_w = 30.0 + 30.0 + 40.0 + 40.0 + 10.0 + 3.0 * qt::SPACING;
                ui.add_space(((left_w - buttons_w) / 2.0).max(0.0));
                let btn = |ui: &mut Ui, text: &str, w: f32| {
                    ui.add(
                        egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE))
                            .min_size(egui::vec2(w, qt::ROW_H)),
                    )
                };
                let (out, inn) = (btn(ui, "-", 30.0), btn(ui, "+", 30.0));
                ui.add_space(10.0);
                let (fit, one) = (btn(ui, "Fit", 40.0), btn(ui, "1:1", 40.0));
                f.notes.extend([("zoom_out", out.rect), ("zoom_in", inn.rect), ("zoom_fit", fit.rect), ("zoom_1", one.rect)]);
                if out.clicked() {
                    ui.data_mut(|d| d.insert_temp(zoom_key, now * 0.8));
                }
                if inn.clicked() {
                    ui.data_mut(|d| d.insert_temp(zoom_key, now * 1.25));
                }
                if fit.clicked() {
                    ui.data_mut(|d| {
                        d.remove::<f32>(zoom_key);
                        d.remove::<egui::Vec2>(egui::Id::unique(("tstar.view.pan", id)));
                    });
                }
                if one.clicked() {
                    ui.data_mut(|d| d.insert_temp(zoom_key, 1.0_f32));
                }
            });
        });
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(h);
            // The controls scroll above the buttons, which stay on the bottom edge of the column.
            let bar = qt::ROW_H + qt::SPACING;
            egui::ScrollArea::vertical().max_height((ui.available_height() - bar).max(60.0)).auto_shrink([false, true]).quiet(
                ui,
                ("tstar.column", f.id),
                |ui| {
                    qt::group(ui, crate::l10n::t("Global"), |ui| {
                        let lw = Form::form_width(ui, &["Layers:", "Base sigma:", "Mode:", "Layer preview:"]);
                        f.form_row(ui, lw, "Layers:", |f, ui| f.spin(ui, "layers", 90.0));
                        f.form_row(ui, lw, "Base sigma:", |f, ui| f.spin(ui, "sigma", 90.0));
                        let linked_key = egui::Id::unique(("tstar.ms.linked", id));
                        let mut linked = ui.data(|d| d.get_temp::<bool>(linked_key)).unwrap_or(true);
                        if qt::check(ui, &mut linked, "Linked RGB").changed() {
                            ui.data_mut(|d| d.insert_temp(linked_key, linked));
                        }
                        f.form_row(ui, lw, "Mode:", |f, ui| {
                            let w = ui.available_width() - 8.0;
                            f.combo(ui, "mode", None, w);
                        });
                        f.form_row(ui, lw, "Layer preview:", |f, ui| {
                            let w = ui.available_width() - 8.0;
                            let mut options =
                                vec![("final".to_string(), "Final".to_string()), ("residual".to_string(), "R (Residual)".to_string())];
                            options.extend((0..layers).map(|i| (i.to_string(), format!("Detail Layer {}", i + 1))));
                            let mut cur = f.s("view");
                            if cur.is_empty() || !options.iter().any(|(v, _)| *v == cur) {
                                cur = "final".into();
                            }
                            if qt::combo(ui, ("tstar.ms.view", id), &mut cur, &options, w) {
                                f.set("view", json!(cur));
                            }
                        });
                    });
                    let sel_key = egui::Id::unique(("tstar.ms.sel", id));
                    let mut sel: usize = ui.data(|d| d.get_temp(sel_key)).unwrap_or(0);
                    if sel > layers {
                        sel = 0;
                    }
                    let editor_h = 5.0 * (qt::ROW_H + qt::SPACING) + 30.0;
                    let table_h = (ui.available_height() - editor_h - qt::ROW_H - 4.0 * qt::SPACING - 40.0).max(80.0);
                    let mut residual = f.b("residual");
                    let mut cfg_changed = false;
                    qt::group(ui, crate::l10n::t("Layers"), |ui| {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), table_h), egui::Sense::hover());
                        f.notes.push(("layers_table", rect));
                        let p = ui.painter().clone();
                        p.rect_filled(rect, 0.0, qt::BASE);
                        p.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, qt::OUTLINE), egui::StrokeKind::Inside);
                        let heads = MS_HEADS;
                        let font = egui::FontId::proportional(crate::theme::TEXT);
                        let row_h = 22.0;
                        // Each column its header width, then an equal share of the rest.
                        let natural: Vec<f32> = crate::parx::map_collect(&heads[..], |t| ms_head_width(&p, t));
                        let extra = ((rect.width() - natural.iter().sum::<f32>()) / heads.len() as f32).max(0.0);
                        let widths: Vec<f32> = crate::parx::map_collect(&natural[..], |w| w + extra);
                        let col_c = |c: usize| rect.left() + widths[..c].iter().sum::<f32>() + widths[c] / 2.0;
                        let head = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), row_h));
                        p.rect_filled(head, 0.0, qt::BUTTON_FACE);
                        for (c, t) in heads.iter().enumerate() {
                            p.text(
                                egui::pos2(col_c(c), head.center().y),
                                egui::Align2::CENTER_CENTER,
                                crate::l10n::t(t),
                                font.clone(),
                                egui::Color32::WHITE,
                            );
                        }
                        let sigma = f.f("sigma");
                        for r in 0..=layers {
                            let top = rect.top() + row_h * (r as f32 + 1.0);
                            if top + row_h > rect.bottom() {
                                break;
                            }
                            let row = egui::Rect::from_min_size(egui::pos2(rect.left(), top), egui::vec2(rect.width(), row_h));
                            let resp = ui.interact(row, egui::Id::unique(("tstar.ms.row", id, r)), egui::Sense::click());
                            if resp.clicked() {
                                sel = r;
                            }
                            if r == sel {
                                p.rect_filled(row, 0.0, qt::HIGHLIGHT);
                            }
                            let cells: Vec<String> = if r < layers {
                                let c = cfgs[r];
                                vec![
                                    String::new(),
                                    (r + 1).to_string(),
                                    format!("{:.2}", sigma * 2f64.powi(r as i32)),
                                    format!("{:.2}", c[1]),
                                    format!("{:.2}", c[2]),
                                    format!("{:.2}", c[3]),
                                    format!("{:.2}", c[4]),
                                    "D".into(),
                                ]
                            } else {
                                ["", "R", "---", "1.00", "0.00", "0.00", "0.00", "R"].map(String::from).to_vec()
                            };
                            for (c, t) in cells.iter().enumerate().skip(1) {
                                p.text(
                                    egui::pos2(col_c(c), row.center().y),
                                    egui::Align2::CENTER_CENTER,
                                    crate::l10n::t(t),
                                    font.clone(),
                                    egui::Color32::WHITE,
                                );
                            }
                            // The `ItemIsUserCheckable` box of the On column.
                            let box_rect = egui::Rect::from_center_size(egui::pos2(col_c(0), row.center().y), egui::vec2(13.0, 13.0));
                            let on = if r < layers { cfgs[r][0] != 0.0 } else { residual };
                            let b = ui.interact(box_rect, egui::Id::unique(("tstar.ms.on", id, r)), egui::Sense::click());
                            p.rect_filled(box_rect, 2.0, qt::BASE);
                            p.rect_stroke(box_rect, 2.0, egui::Stroke::new(1.0, qt::OUTLINE), egui::StrokeKind::Inside);
                            if on {
                                let c = box_rect.center();
                                p.line_segment(
                                    [c + egui::vec2(-4.0, 0.0), c + egui::vec2(-1.0, 3.0)],
                                    egui::Stroke::new(1.6, egui::Color32::WHITE),
                                );
                                p.line_segment(
                                    [c + egui::vec2(-1.0, 3.0), c + egui::vec2(4.0, -3.0)],
                                    egui::Stroke::new(1.6, egui::Color32::WHITE),
                                );
                            }
                            if b.clicked() {
                                if r < layers {
                                    cfgs[r][0] = if on { 0.0 } else { 1.0 };
                                    cfg_changed = true;
                                } else {
                                    residual = !residual;
                                    f.set("residual", json!(residual));
                                }
                            }
                        }
                    });
                    ui.data_mut(|d| d.insert_temp(sel_key, sel));
                    qt::group(ui, crate::l10n::t("Selected Layer"), |ui| {
                        let is_residual = sel == layers;
                        let label =
                            if is_residual { "Layer: R (Residual)".to_string() } else { format!("Layer: {} / {}", sel + 1, layers) };
                        qt::row(ui, |ui| qt::label(ui, &label));
                        let lw = Form::form_width(ui, &["Gain:", "Threshold:", "Amount:", "Denoise:"]);
                        let rows: [(&str, usize, f64, f64, f64); 4] = [
                            ("Gain:", 1, 0.0, 10.0, 0.05),
                            ("Threshold:", 2, 0.0, 10.0, 0.1),
                            ("Amount:", 3, 0.0, 1.0, 0.05),
                            ("Denoise:", 4, 0.0, 1.0, 0.05),
                        ];
                        ui.add_enabled_ui(!is_residual, |ui| {
                            for (text, k, min, max, step) in rows {
                                let mut v = if is_residual { 0.0 } else { cfgs[sel.min(layers - 1)][k] };
                                f.form_row(ui, lw, text, |_, ui| {
                                    let mut moved = false;
                                    ui.scope(|ui| {
                                        ui.set_width(ui.available_width() - 90.0 - qt::SPACING);
                                        moved |= qt::slider(ui, &mut v, min, max).changed();
                                    });
                                    moved |= qt::spin(ui, &mut v, min, max, 2, step, 90.0).changed();
                                    if moved && !is_residual {
                                        cfgs[sel][k] = (v * 100.0).round() / 100.0;
                                        cfg_changed = true;
                                    }
                                });
                            }
                        });
                    });
                    if cfg_changed || f.values.get("cfgs").and_then(Value::as_array).map(Vec::len) != Some(layers) {
                        let list: Vec<Value> = crate::parx::map_collect(&cfgs[..], |c| json!(c));
                        f.set("cfgs", Value::Array(list));
                    }
                },
            );
            let room = ui.available_height() - qt::ROW_H - qt::SPACING;
            if room > 0.0 {
                ui.add_space(room);
            }
            f.inner_clicked = Some(f.buttons(
                ui,
                &[Stretch, Close, Btn::Action("Send to New Image", "new_image"), Btn::Action("Apply to Image", "apply_image")],
                ctx.target.is_some(),
            ));
        });
    });
}

/// `CorrectionBrushDialog` ("Correction Brush", 900 x 650): the brush canvas on the working
/// copy, the zoom row (Zoom Out, Zoom In, Fit), "Controls" (Radius, Feather, Opacity, Method,
/// "Auto-stretch preview", "Target Median:", "Linked channels"), then Undo, Redo, Close and
/// "Apply to Document". The engine's channel choice follows in the Controls.
fn correction_brush(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    f.mark("x");
    f.mark("y");
    // What the rows under the canvas took in the last frame.
    let below_key = egui::Id::unique(("tstar.brush.below", id));
    let controls_h: f32 = ui.data(|d| d.get_temp(below_key)).unwrap_or(10.0 * (qt::ROW_H + qt::SPACING) + 32.0);
    let h = (ui.available_height() - controls_h - qt::SPACING - ctx.reserve).max(110.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
    f.notes.push(("brush_canvas", rect));
    let zoom_key = egui::Id::unique(("tstar.view.zoom", id));
    let now: f32 = ui.data(|d| d.get_temp(egui::Id::unique(("tstar.view.zoom_now", id)))).unwrap_or(1.0);
    qt::row(ui, |ui| {
        let font = egui::FontId::proportional(13.0);
        let w = |t: &str| {
            ui.painter().layout_no_wrap(crate::l10n::t(t).to_string(), font.clone(), egui::Color32::WHITE).size().x
                + 2.0 * ui.spacing().button_padding.x
        };
        let total = w("Zoom Out").max(75.0) + w("Zoom In").max(75.0) + 75.0 + 2.0 * qt::SPACING;
        ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
        let btn = |ui: &mut Ui, t: &str| {
            ui.add(
                egui::Button::new(egui::RichText::new(crate::l10n::t(t)).color(egui::Color32::WHITE)).min_size(egui::vec2(75.0, qt::ROW_H)),
            )
        };
        let (out, inn, fit) = (btn(ui, "Zoom Out"), btn(ui, "Zoom In"), btn(ui, "Fit"));
        f.notes.extend([("zoom_out", out.rect), ("zoom_in", inn.rect), ("zoom_fit", fit.rect)]);
        if out.clicked() {
            ui.data_mut(|d| d.insert_temp(zoom_key, (now / 1.25).clamp(0.05, 8.0)));
        }
        if inn.clicked() {
            ui.data_mut(|d| d.insert_temp(zoom_key, (now * 1.25).clamp(0.05, 8.0)));
        }
        if fit.clicked() {
            ui.data_mut(|d| {
                d.remove::<f32>(zoom_key);
                d.remove::<egui::Vec2>(egui::Id::unique(("tstar.view.pan", id)));
            });
        }
    });
    qt::group(ui, crate::l10n::t("Controls"), |ui| {
        let lw = Form::form_width(ui, &["Radius:", "Feather:", "Opacity:", "Method:", "Target Median:"]);
        for (label, key) in [("Radius:", "radius"), ("Feather:", "feather"), ("Opacity:", "opacity")] {
            f.form_row(ui, lw, label, |f, ui| f.slider(ui, key));
        }
        f.form_row(ui, lw, "Method:", |f, ui| {
            let w = ui.available_width() - 8.0;
            f.combo(ui, "method", None, w);
        });
        let auto_key = "autostretch";
        let mut auto = f.values.get(auto_key).and_then(Value::as_bool).unwrap_or(false);
        if qt::check(ui, &mut auto, "Auto-stretch preview").changed() {
            f.set(auto_key, json!(auto));
        }
        f.form_row(ui, lw, "Target Median:", |f, ui| {
            let mut v = f.values.get("target_median").and_then(Value::as_f64).unwrap_or(0.25);
            if qt::spin(ui, &mut v, 0.01, 0.9, 2, 0.01, 90.0).changed() {
                f.set("target_median", json!(v));
            }
        });
        let mut linked = f.values.get("linked").and_then(Value::as_bool).unwrap_or(true);
        if qt::check(ui, &mut linked, "Linked channels").changed() {
            f.set("linked", json!(linked));
        }
        // The engine keeps the channels as three flags; the combo names the set.
        f.form_row(ui, lw, "Channels:", |f, ui| {
            let w = ui.available_width() - 8.0;
            f.mark("channels");
            let names: [(&str, [bool; 3], &str); 7] = [
                ("rgb", [true, true, true], "RGB"),
                ("r", [true, false, false], "Red"),
                ("g", [false, true, false], "Green"),
                ("b", [false, false, true], "Blue"),
                ("rg", [true, true, false], "Red and Green"),
                ("rb", [true, false, true], "Red and Blue"),
                ("gb", [false, true, true], "Green and Blue"),
            ];
            let flags: Vec<bool> = match f.values.get("channels") {
                Some(Value::Array(a)) => crate::parx::map_collect(&a[..], |v| v.as_bool().unwrap_or(true)),
                Some(Value::String(n)) => names.iter().find(|x| x.0 == n.as_str()).map_or(vec![true; 3], |x| x.1.to_vec()),
                _ => vec![true; 3],
            };
            let mut cur = names.iter().find(|n| n.1.as_slice() == flags.as_slice()).map_or("rgb", |n| n.0).to_string();
            let options: Vec<(String, String)> = crate::parx::map_collect(&names[..], |n| (n.0.to_string(), n.2.to_string()));
            if qt::combo(ui, ("tstar.brush.channels", f.id), &mut cur, &options, w)
                && let Some(n) = names.iter().find(|n| n.0 == cur)
            {
                f.set("channels", json!(n.1));
            }
        });
    });
    let below_top = rect.bottom();
    let below = ui.cursor().min.y - below_top;
    ui.data_mut(|d| d.insert_temp(below_key, below.max(0.0)));
}

/// The colours of the annotation tool (`m_colorCombo`).
pub const ANNOT_COLORS: &[(&str, [u8; 3])] =
    &[("Yellow", [255, 255, 0]), ("Red", [255, 0, 0]), ("Green", [0, 255, 0]), ("Cyan", [0, 255, 255]), ("White", [255, 255, 255])];

/// The catalogue boxes of "Catalogs & Grid" (key, label, engine catalogue).
pub const ANNOT_CATALOGS: &[(&str, &str, &str)] = &[
    ("cat_messier", "Messier", "messier"),
    ("cat_caldwell", "Caldwell", "caldwell"),
    ("cat_ngc", "NGC", "ngc"),
    ("cat_ic", "IC", "ic"),
    ("cat_ldn", "LdN", "ldn"),
    ("cat_sh2", "Sh2", "sh2"),
    ("cat_pgc", "HyperLeda (PGC)", "pgc"),
    ("cat_stars", "Stars", "stars"),
    ("cat_constellations", "Constellations", "constellations"),
];

/// `AnnotationToolDialog` ("Annotation Tool", at least 400 wide): "Drawing Tools" (Select,
/// Circle, Rect, Arrow, Text), "Color:" with Undo, Redo and Clear All, the status line,
/// "Catalogs & Grid" (the catalogues, WCS Grid, Compass and its position) and the tip. The
/// objects follow the image and the options as they change; the drawing happens on the image
/// window of the dialog.
fn annotate(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    // The burn options of the engine command belong to File > Save.
    for key in ["grid", "grid_step", "compass", "scalebar", "reticle", "font", "out"] {
        f.mark(key);
    }
    ui.spacing_mut().item_spacing.y = 8.0;
    qt::group(ui, crate::l10n::t("Drawing Tools"), |ui| {
        qt::row(ui, |ui| {
            let current = f.f("tool").round() as i64;
            let tools: [(&str, &str); 5] = [
                ("Select", "Select / Pan (no drawing)"),
                ("Circle", "Draw Circle"),
                ("Rect", "Draw Rectangle"),
                ("Arrow", "Draw Arrow"),
                ("Text", "Add Text Label"),
            ];
            for (i, (text, tip)) in tools.iter().enumerate() {
                let on = current == i as i64;
                let font = egui::FontId::proportional(13.0);
                let w = (ui.painter().layout_no_wrap(crate::l10n::t(text).to_string(), font, egui::Color32::WHITE).size().x
                    + 2.0 * ui.spacing().button_padding.x)
                    .max(50.0);
                let mut b = egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE))
                    .min_size(egui::vec2(w, qt::ROW_H));
                if on {
                    b = b.fill(qt::HIGHLIGHT);
                }
                let r = ui.add(b).on_hover_text(crate::l10n::t(tip));
                f.notes.push((["tool_select", "tool_circle", "tool_rect", "tool_arrow", "tool_text"][i], r.rect));
                if r.clicked() {
                    f.set("tool", json!(i));
                }
            }
        });
    });
    qt::row(ui, |ui| {
        qt::label(ui, "Color:");
        let options: Vec<(String, String)> = ANNOT_COLORS.iter().map(|(n, _)| (n.to_string(), n.to_string())).collect();
        let mut cur = f.s("color");
        if cur.is_empty() {
            cur = "Yellow".into();
        }
        if qt::combo(ui, ("tstar.annot.color", f.id), &mut cur, &options, 90.0) {
            f.set("color", json!(cur));
        }
        let btn = |ui: &mut Ui, t: &str| {
            ui.add(
                egui::Button::new(egui::RichText::new(crate::l10n::t(t)).color(egui::Color32::WHITE)).min_size(egui::vec2(75.0, qt::ROW_H)),
            )
        };
        let (undo, redo) = (btn(ui, "Undo"), btn(ui, "Redo"));
        // Clear All sits at the right end, as wide as its translated text.
        let clear_text = ui
            .painter()
            .layout_no_wrap(crate::l10n::t("Clear All").to_string(), egui::FontId::proportional(13.0), egui::Color32::WHITE)
            .size()
            .x;
        let clear_w = (clear_text + 2.0 * ui.spacing().button_padding.x).max(75.0);
        ui.add_space((ui.available_width() - clear_w).max(0.0));
        let clear = btn(ui, "Clear All");
        f.notes.extend([("annot_undo", undo.rect), ("annot_redo", redo.rect), ("annot_clear", clear.rect)]);
        if undo.clicked() {
            f.action = Some("annot_undo");
        }
        if redo.clicked() {
            f.action = Some("annot_redo");
        }
        if clear.clicked() {
            f.action = Some("annot_clear");
        }
    });
    let status = ctx.result.as_ref().map_or(crate::l10n::t("Ready").to_string(), |r| crate::l10n::t_dyn(&r.status).into_owned());
    // A long status (an error of the catalogue search) is cut to the window, whole on hover.
    qt::row(ui, |ui| {
        ui.add(egui::Label::new(egui::RichText::new(&status).color(egui::Color32::WHITE)).truncate()).on_hover_text(&status);
    });
    qt::group(ui, crate::l10n::t("Catalogs & Grid"), |ui| {
        let col = (ui.available_width() - 2.0 * qt::SPACING) / 3.0;
        let check = |f: &mut Form, ui: &mut Ui, key: &'static str, text: &str, w: f32| {
            ui.scope(|ui| {
                ui.set_width(w);
                let mut v = f.values.get(key).and_then(Value::as_bool).unwrap_or(key != "cat_caldwell");
                if qt::check(ui, &mut v, text).changed() {
                    f.set(key, json!(v));
                }
            });
        };
        for row in ANNOT_CATALOGS.chunks(3) {
            qt::row(ui, |ui| {
                for (key, text, _) in row {
                    check(f, ui, key, text, col);
                }
            });
        }
        qt::row(ui, |ui| {
            check(f, ui, "wcs_grid", "WCS Grid (RA/Dec)", col);
            check(f, ui, "show_compass", "Compass", col);
            let options: Vec<(String, String)> =
                ["Center", "Top Left", "Top Right", "Bottom Left", "Bottom Right"].iter().map(|n| (n.to_string(), n.to_string())).collect();
            let mut cur = f.s("compass_pos");
            if cur.is_empty() {
                cur = "Center".into();
            }
            let r = ui.scope(|ui| qt::combo(ui, ("tstar.annot.pos", f.id), &mut cur, &options, col - 8.0));
            r.response.on_hover_text(crate::l10n::t("Choose where the compass is placed on the image"));
            if r.inner {
                f.set("compass_pos", json!(cur));
            }
        });
    });
    // The tip, grey and italic over a top rule.
    let top = ui.cursor().min.y;
    ui.painter().hline(ui.max_rect().x_range(), top, egui::Stroke::new(1.0, egui::Color32::from_rgb(0x44, 0x44, 0x44)));
    ui.add_space(5.0);
    ui.label(
        egui::RichText::new(crate::l10n::t(
            "Tip: Annotations are saved as an overlay. They disappear when the tool is closed and reappear when it is reopened. \
             Open this tool to continue editing with full undo/redo support. To burn annotations into the image, use File > Save \
             while the tool is open.",
        ))
        .italics()
        .color(egui::Color32::from_rgb(0xAA, 0xAA, 0xAA)),
    );
}

/// Which of the two views of the Blink Comparator is shown (0 or 1): the alternation of the timer
/// while playing, the manual choice otherwise.
pub fn blink_index(ui: &Ui, id: u64, values: &Value, time: f64) -> usize {
    let playing = ui.data(|d| d.get_temp::<bool>(egui::Id::unique(("tstar.blink.play", id)))).unwrap_or(false);
    if playing {
        let rate = values.get("rate").and_then(Value::as_f64).unwrap_or(500.0).max(50.0);
        ((time * 1000.0 / rate).floor() as i64).rem_euclid(2) as usize
    } else {
        ui.data(|d| d.get_temp::<usize>(egui::Id::unique(("tstar.blink.show", id)))).unwrap_or(0)
    }
}

/// The view a Blink Comparator combo shows: the stored document, or the first open view
/// (`updateViewLists` leaves both combos on the first entry).
pub fn blink_doc(values: &Value, key: &str, views: &[(u64, String)]) -> Option<u64> {
    let stored = values.get(key).and_then(Value::as_u64).filter(|d| views.iter().any(|v| v.0 == *d));
    stored.or_else(|| views.first().map(|v| v.0))
}

/// `BlinkComparatorDialog` ("Blink Comparator", 900 x 600): on the left (260 px) "View 1:" and
/// "View 2:", "Refresh Views", "Blink Rate (ms):", Play / Pause, "Manual blink", AutoStretch and the
/// zoom buttons; on the right the name of the shown view over the canvas. The difference image of
/// the engine (second image, mode, gain) follows in the left panel with its Apply.
fn blink_comparator(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    f.ranges.push(("rate", 50.0, 5000.0, 50.0));
    let h = ui.available_height();
    let play_key = egui::Id::unique(("tstar.blink.play", id));
    let show_key = egui::Id::unique(("tstar.blink.show", id));
    let mut playing = ui.data(|d| d.get_temp::<bool>(play_key)).unwrap_or(false);
    let idx = blink_index(ui, id, f.values, ctx.time);
    let frames = f.values.get("frames").and_then(Value::as_bool).unwrap_or(false);
    if playing && !frames {
        ui.ctx().request_repaint();
    }
    let views = &ctx.views;
    let v1 = blink_doc(f.values, "view1", views);
    let v2 = blink_doc(f.values, "view2", views);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(260.0 + qt::column_extra(ui));
            ui.set_min_height(h);
            // The film has only the zoom under its column.
            let rows = if frames { 1.0 } else { 2.0 };
            let bar = rows * qt::ROW_H + (rows + 1.0) * qt::SPACING;
            egui::ScrollArea::vertical().max_height((ui.available_height() - bar).max(60.0)).auto_shrink([false, true]).quiet(
                ui,
                ("tstar.column", id),
                |ui| {
                    ui.set_width(246.0 + qt::column_extra(ui));
                    if crate::film::mode_ui(f, ui) {
                        crate::film::column(f, ui, ctx.time, ctx.active);
                        for key in ["file", "mode", "gain"] {
                            f.mark(key);
                        }
                        return;
                    }
                    let options: Vec<(String, String)> =
                        crate::parx::map_collect(&views[..], |(d, t)| (d.to_string(), t.trim_end_matches('*').to_string()));
                    for (label, key, cur) in [("View 1:", "view1", v1), ("View 2:", "view2", v2)] {
                        qt::row(ui, |ui| qt::label(ui, label));
                        let mut s = cur.map(|d| d.to_string()).unwrap_or_default();
                        if qt::combo(ui, ("tstar.blink", id, key), &mut s, &options, 238.0)
                            && let Ok(d) = s.parse::<u64>()
                        {
                            f.set(key, json!(d));
                        }
                    }
                    let wide = |ui: &mut Ui, text: &str| {
                        ui.add_sized(
                            [246.0, qt::ROW_H],
                            egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE)),
                        )
                    };
                    // The combos follow the open views at every frame: Refresh Views has nothing left to do.
                    let r = wide(ui, "Refresh Views");
                    f.notes.push(("blink_refresh", r.rect));
                    ui.add_space(12.0);
                    qt::row(ui, |ui| qt::label(ui, "Blink Rate (ms):"));
                    f.mark("rate");
                    let mut rate = f.values.get("rate").and_then(Value::as_f64).unwrap_or(500.0);
                    if qt::spin(ui, &mut rate, 50.0, 5000.0, 0, 50.0, 246.0).changed() {
                        f.set("rate", json!(rate.round()));
                    }
                    let mut play = egui::Button::new(
                        egui::RichText::new(crate::l10n::t(if playing { "Pause" } else { "Play" })).color(egui::Color32::WHITE),
                    );
                    if playing {
                        play = play.fill(qt::HIGHLIGHT);
                    }
                    let r = ui.add_sized([246.0, qt::ROW_H], play);
                    f.notes.push(("blink_play", r.rect));
                    if r.clicked() {
                        playing = !playing;
                        ui.data_mut(|d| {
                            d.insert_temp(play_key, playing);
                            // `onPlayPauseClicked`: a pause shows View 1 again.
                            d.insert_temp(show_key, 0usize);
                        });
                    }
                    let r = wide(ui, "Manual blink");
                    f.notes.push(("blink_switch", r.rect));
                    if r.clicked() {
                        // The switch by hand stops the automatic one.
                        playing = false;
                        ui.data_mut(|d| {
                            d.insert_temp(play_key, false);
                            d.insert_temp(show_key, 1 - idx.min(1));
                        });
                    }
                    ui.add_space(12.0);
                    let mut auto = f.values.get("autostretch").and_then(Value::as_bool).unwrap_or(false);
                    let mut b = egui::Button::new(egui::RichText::new(crate::l10n::t("AutoStretch")).color(egui::Color32::WHITE));
                    if auto {
                        b = b.fill(qt::HIGHLIGHT);
                    }
                    let r = ui.add(b);
                    f.notes.push(("blink_auto", r.rect));
                    if r.clicked() {
                        auto = !auto;
                        f.set("autostretch", json!(auto));
                    }
                    // The difference image of the engine.
                    qt::group(ui, "", |ui| {
                        qt::row(ui, |ui| qt::label(ui, "Second Image:"));
                        f.view_combo(ui, "file", &ctx.views, 224.0);
                        qt::row(ui, |ui| {
                            qt::label(ui, "Mode:");
                            let w = ui.available_width() - 8.0;
                            f.combo(ui, "mode", None, w);
                        });
                        f.label_spin(ui, "Gain:", "gain");
                    });
                },
            );
            let room = ui.available_height() - bar;
            if room > 0.0 {
                ui.add_space(room);
            }
            if frames {
                f.inner_clicked = Some(Default::default());
            } else {
                f.inner_clicked = Some(f.buttons(ui, &[Stretch, Apply(false)], ctx.target.is_some()));
            }
            qt::row(ui, |ui| {
                let zoom_key = egui::Id::unique(("tstar.view.zoom", id));
                let now: f32 = ui.data(|d| d.get_temp(egui::Id::unique(("tstar.view.zoom_now", id)))).unwrap_or(1.0);
                let small = |ui: &mut Ui, t: &str| {
                    ui.add(
                        egui::Button::new(egui::RichText::new(crate::l10n::t(t)).color(egui::Color32::WHITE))
                            .min_size(egui::vec2(28.0, qt::ROW_H)),
                    )
                };
                let (out, fit, inn) = (small(ui, "-"), small(ui, "Fit"), small(ui, "+"));
                f.notes.extend([("zoom_out", out.rect), ("zoom_fit", fit.rect), ("zoom_in", inn.rect)]);
                if out.clicked() {
                    ui.data_mut(|d| d.insert_temp(zoom_key, now / 1.2));
                }
                if inn.clicked() {
                    ui.data_mut(|d| d.insert_temp(zoom_key, now * 1.2));
                }
                if fit.clicked() {
                    ui.data_mut(|d| {
                        d.remove::<f32>(zoom_key);
                        d.remove::<egui::Vec2>(egui::Id::unique(("tstar.view.pan", id)));
                    });
                }
            });
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let w = ui.available_width().max(220.0);
            let shown = if idx == 0 { v1 } else { v2 };
            let name = if frames {
                crate::film::title(ui.ctx(), id)
            } else {
                shown.and_then(|d| views.iter().find(|v| v.0 == d)).map(|v| v.1.trim_end_matches('*').to_string())
            };
            let name = name.unwrap_or_else(|| crate::l10n::t("No Image").to_string());
            // `m_filenameLabel`: bold 14 px, #eee on #222, a 1 px #444 rule under it.
            let (bar, _) = ui.allocate_exact_size(egui::vec2(w, 28.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(bar, 0.0, egui::Color32::from_rgb(0x22, 0x22, 0x22));
            p.hline(bar.x_range(), bar.bottom() - 0.5, egui::Stroke::new(1.0, egui::Color32::from_rgb(0x44, 0x44, 0x44)));
            let galley =
                p.layout_no_wrap(name, egui::FontId::proportional(14.0 * 4.0 / 3.0 * 0.75), egui::Color32::from_rgb(0xee, 0xee, 0xee));
            let at = bar.center() - galley.size() / 2.0;
            p.galley(at, galley.clone(), egui::Color32::from_rgb(0xee, 0xee, 0xee));
            p.galley(at + egui::vec2(0.6, 0.0), galley, egui::Color32::from_rgb(0xee, 0xee, 0xee));
            let (rect, _) = ui.allocate_exact_size(egui::vec2(w, (h - 28.0).max(100.0)), egui::Sense::hover());
            f.notes.push(("blink_canvas", rect));
        });
    });
}

/// `WCSMosaicDialog` ("WCS Mosaic Builder", 600 x 450, margins 15, spacing 10): the help,
/// "Input Images" (the plate-solved views, several selected), "Mosaic Settings" (Reference anchor,
/// Feathering distance), the status line, then Cancel and Apply. The mosaic opens as a new view.
fn wcs_mosaic(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    for key in ["files", "out"] {
        f.mark(key);
    }
    ui.spacing_mut().item_spacing.y = 10.0;
    ui.label(
        egui::RichText::new(crate::l10n::t(
            "Select multiple open images to stitch into a single mosaic. All selected images must have valid WCS astrometric \
             solutions. The reference image anchors the final projection plane and pixel scale.",
        ))
        .color(egui::Color32::WHITE),
    );
    // The active view is selected when the dialog opens (`setAvailableImages`).
    let mut selected: Vec<u64> = match f.values.get("selected").and_then(Value::as_array) {
        Some(a) => a.iter().filter_map(Value::as_u64).collect(),
        None => ctx.target.filter(|t| ctx.wcs_views.iter().any(|v| v.0 == *t)).into_iter().collect(),
    };
    selected.retain(|d| ctx.wcs_views.iter().any(|v| v.0 == *d));
    qt::group(ui, crate::l10n::t("Input Images"), |ui| {
        let h = (ui.available_height() - 4.0 * qt::ROW_H - 6.0 * qt::SPACING - 60.0).max(80.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
        f.notes.push(("mosaic_list", rect));
        ui.painter().rect_filled(rect, 0.0, qt::BASE);
        ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, qt::OUTLINE), egui::StrokeKind::Inside);
        let row_h = 20.0;
        for (i, (doc, title)) in ctx.wcs_views.iter().enumerate() {
            let row = egui::Rect::from_min_size(rect.min + egui::vec2(1.0, 1.0 + row_h * i as f32), egui::vec2(rect.width() - 2.0, row_h));
            if row.bottom() > rect.bottom() {
                break;
            }
            // `QAbstractItemView::MultiSelection`: a click toggles the row.
            let r = ui.interact(row, egui::Id::unique(("tstar.mosaic.row", f.id, *doc)), egui::Sense::click());
            if r.clicked() {
                if let Some(pos) = selected.iter().position(|d| d == doc) {
                    selected.remove(pos);
                } else {
                    selected.push(*doc);
                }
            }
            if selected.contains(doc) {
                ui.painter().rect_filled(row, 0.0, qt::HIGHLIGHT);
            }
            let name = title.trim_end_matches('*').trim();
            ui.painter().text(
                row.left_center() + egui::vec2(4.0, 0.0),
                egui::Align2::LEFT_CENTER,
                crate::l10n::t(name),
                egui::FontId::proportional(13.0),
                egui::Color32::WHITE,
            );
        }
    });
    let stored: Vec<u64> =
        f.values.get("selected").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
    if stored != selected || f.values.get("selected").is_none() {
        f.set("selected", json!(selected));
    }
    qt::group(ui, crate::l10n::t("Mosaic Settings"), |ui| {
        let lw = Form::form_width(ui, &["Reference anchor:", "Feathering distance:"]);
        f.form_row(ui, lw, "Reference anchor:", |f, ui| {
            let w = ui.available_width() - 8.0;
            // `updateSelection`: the combo lists the selected views.
            let options: Vec<(String, String)> = selected
                .iter()
                .filter_map(|d| ctx.wcs_views.iter().find(|v| v.0 == *d))
                .map(|(d, t)| (d.to_string(), t.trim_end_matches('*').trim().to_string()))
                .collect();
            let mut cur = f.values.get("reference_doc").and_then(Value::as_u64).map(|d| d.to_string()).unwrap_or_default();
            if !options.iter().any(|o| o.0 == cur) {
                cur = options.first().map(|o| o.0.clone()).unwrap_or_default();
            }
            qt::combo(ui, ("tstar.mosaic.ref", f.id), &mut cur, &options, w);
            let doc = cur.parse::<u64>().ok();
            if f.values.get("reference_doc").and_then(Value::as_u64) != doc {
                f.set("reference_doc", doc.map_or(Value::Null, |d| json!(d)));
            }
        });
        f.form_row(ui, lw, "Feathering distance:", |f, ui| {
            let mut v = f.values.get("feather").and_then(Value::as_f64).unwrap_or(100.0);
            if qt::spin_suffix(ui, &mut v, (0.0, 5000.0, 0, 1.0), 110.0, " px").changed() {
                f.set("feather", json!(v.round() as i64));
            }
        });
    });
    let status = match ctx.result.as_ref().map(|r| r.status.as_str()) {
        Some(run) if !run.is_empty() => run.to_string(),
        _ => format!("{} images selected (requires at least 2)", selected.len()),
    };
    qt::row(ui, |ui| qt::label(ui, &status));
}

/// One `createControl` row of `RawEditorDialog`: the name right-aligned in 90 px, the slider over
/// the room, the 72 px spin box with three decimals.
fn raw_row(f: &mut Form, ui: &mut Ui, label: &str, key: &'static str) {
    // The label column holds the longest label of the panel in the language of the interface (90
    // px in English, as the reference): the sliders of every section stay aligned.
    const LABELS: [&str; 14] = [
        "Exposure",
        "Brightness",
        "Temperature",
        "Red Hue",
        "Green Hue",
        "Blue Hue",
        "Red Sat",
        "Green Sat",
        "Blue Sat",
        "Shadows Tint",
        "Sharpness",
        "Saturation",
        "Luminance",
        "Roughness",
    ];
    let label_w = Form::form_width(ui, &LABELS).max(90.0);
    qt::row(ui, |ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(label_w, qt::ROW_H), egui::Sense::hover());
        ui.painter().text(
            r.right_center(),
            egui::Align2::RIGHT_CENTER,
            crate::l10n::t(label),
            egui::FontId::proportional(13.0),
            egui::Color32::WHITE,
        );
        qt::right(ui, |ui| {
            f.spin(ui, key, 72.0);
            f.slider(ui, key);
        });
    });
}

/// `buildSection`: a group box of rows.
fn raw_section(f: &mut Form, ui: &mut Ui, title: &str, rows: &[(&str, &'static str)]) {
    qt::group(ui, title, |ui| {
        for (label, key) in rows {
            raw_row(f, ui, label, key);
        }
    });
}

/// The sub-heading of the HSL and Color Grading groups: bold `#cccccc`.
fn raw_heading(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    qt::bold_label(ui, text, egui::Color32::from_rgb(0xcc, 0xcc, 0xcc));
}

/// The eight bands of the HSL group (name, hue, saturation, luminance).
const RAW_HSL: [(&str, [&str; 3]); 8] = [
    ("Red", ["hsl_red_hue", "hsl_red_sat", "hsl_red_lum"]),
    ("Orange", ["hsl_orange_hue", "hsl_orange_sat", "hsl_orange_lum"]),
    ("Yellow", ["hsl_yellow_hue", "hsl_yellow_sat", "hsl_yellow_lum"]),
    ("Green", ["hsl_green_hue", "hsl_green_sat", "hsl_green_lum"]),
    ("Aqua", ["hsl_aqua_hue", "hsl_aqua_sat", "hsl_aqua_lum"]),
    ("Blue", ["hsl_blue_hue", "hsl_blue_sat", "hsl_blue_lum"]),
    ("Purple", ["hsl_purple_hue", "hsl_purple_sat", "hsl_purple_lum"]),
    ("Magenta", ["hsl_magenta_hue", "hsl_magenta_sat", "hsl_magenta_lum"]),
];

/// The three tonal zones of the Color Grading group.
const RAW_ZONES: [(&str, [&str; 3]); 3] = [
    ("Shadows", ["shadows_hue", "shadows_sat", "shadows_lum"]),
    ("Midtones", ["midtones_hue", "midtones_sat", "midtones_lum"]),
    ("Highlights", ["highlights_hue", "highlights_sat", "highlights_lum"]),
];

/// `RawEditorDialog` ("RawEditor (Light and Color)", 1200 x 750): on the left the toolbar
/// ("+", "-", "Fit", then Compare (Show Original) held down, Undo, Redo, Reset to Defaults) over the
/// canvas on #1e1e1e; on the right the scrolling panel of eleven sections (370 px); under both
/// Cancel and the green Apply. The canvas follows the sliders when they are released.
fn raw_editor(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    for p in f.params {
        f.decimals.push((p.key, 3));
    }
    preview_snapshot(f, ui, false);
    if !ui.input(|i| i.pointer.any_down()) {
        preview_snapshot(f, ui, true);
    }
    let hist_key = egui::Id::unique(("tstar.raw.history", id));
    let (mut hist, mut at): (Vec<Value>, usize) = ui.data(|d| d.get_temp(hist_key)).unwrap_or_else(|| (vec![f.values.clone()], 0));
    let h = ui.available_height() - qt::ROW_H - 2.0 * qt::SPACING - ctx.reserve;
    let right_w = 370.0 + qt::column_extra(ui);
    let (mut undo, mut redo, mut reset) = (false, false, false);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - right_w - 2.0 * qt::SPACING).max(400.0));
            let zoom_key = egui::Id::unique(("tstar.view.zoom", id));
            let now: f32 = ui.data(|d| d.get_temp(egui::Id::unique(("tstar.view.zoom_now", id)))).unwrap_or(1.0);
            let tool = |ui: &mut Ui, text: &str, enabled: bool| {
                ui.add_enabled(
                    enabled,
                    egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE))
                        .min_size(egui::vec2(0.0, 28.0)),
                )
            };
            ui.horizontal(|ui| {
                let inn = tool(ui, "+", true);
                let out = tool(ui, "-", true);
                let fit = tool(ui, "Fit", true);
                f.notes.extend([("zoom_in", inn.rect), ("zoom_out", out.rect), ("zoom_fit", fit.rect)]);
                if inn.clicked() {
                    ui.data_mut(|d| d.insert_temp(zoom_key, (now * 1.25).clamp(0.05, 20.0)));
                }
                if out.clicked() {
                    ui.data_mut(|d| d.insert_temp(zoom_key, (now * 0.8).clamp(0.05, 20.0)));
                }
                if fit.clicked() {
                    ui.data_mut(|d| {
                        d.remove::<f32>(zoom_key);
                        d.remove::<egui::Vec2>(egui::Id::unique(("tstar.view.pan", id)));
                    });
                }
                qt::right(ui, |ui| {
                    let r = tool(ui, "Reset to Defaults", true);
                    f.notes.push(("raw_reset", r.rect));
                    reset = r.clicked();
                    let r = tool(ui, "Redo", at + 1 < hist.len());
                    f.notes.push(("raw_redo", r.rect));
                    redo = r.clicked();
                    let r = tool(ui, "Undo", at > 0);
                    f.notes.push(("raw_undo", r.rect));
                    undo = r.clicked();
                    // `pressed` shows the original, `released` the edit.
                    let r = tool(ui, "Compare (Show Original)", true);
                    f.notes.push(("raw_compare", r.rect));
                    let held = r.is_pointer_button_down_on();
                    ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tstar.compare", id)), held));
                });
            });
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), (h - 28.0 - 2.0 * qt::SPACING).max(120.0)), egui::Sense::hover());
            f.notes.push(("embedded_preview", rect));
        });
        ui.vertical(|ui| {
            ui.set_width(right_w);
            let scroll_out = egui::ScrollArea::vertical().max_height(h).auto_shrink([false, false]).show(ui, |ui| {
                raw_section(
                    f,
                    ui,
                    "Basic",
                    &[
                        ("Exposure", "exposure"),
                        ("Brightness", "brightness"),
                        ("Contrast", "contrast"),
                        ("Highlights", "highlights"),
                        ("Shadows", "shadows"),
                        ("Whites", "whites"),
                        ("Blacks", "blacks"),
                    ],
                );
                raw_section(
                    f,
                    ui,
                    "Color",
                    &[("Temperature", "temperature"), ("Tint", "tint"), ("Saturation", "saturation"), ("Vibrance", "vibrance")],
                );
                raw_section(
                    f,
                    ui,
                    "Color Calibration",
                    &[
                        ("Red Hue", "red_hue"),
                        ("Green Hue", "green_hue"),
                        ("Blue Hue", "blue_hue"),
                        ("Red Sat", "red_sat"),
                        ("Green Sat", "green_sat"),
                        ("Blue Sat", "blue_sat"),
                        ("Shadows Tint", "shadows_tint"),
                    ],
                );
                raw_section(
                    f,
                    ui,
                    "Detail",
                    &[("Sharpness", "sharpness"), ("Clarity", "clarity"), ("Structure", "structure"), ("Dehaze", "dehaze")],
                );
                qt::group(ui, crate::l10n::t("HSL"), |ui| {
                    for (name, keys) in RAW_HSL {
                        raw_heading(ui, name);
                        for (label, key) in ["Hue", "Saturation", "Luminance"].into_iter().zip(keys) {
                            raw_row(f, ui, label, key);
                        }
                    }
                });
                qt::group(ui, crate::l10n::t("Color Grading"), |ui| {
                    for (name, keys) in RAW_ZONES {
                        raw_heading(ui, name);
                        for (label, key) in ["Hue", "Saturation", "Luminance"].into_iter().zip(keys) {
                            raw_row(f, ui, label, key);
                        }
                    }
                    raw_row(f, ui, "Blending", "grading_blending");
                    raw_row(f, ui, "Balance", "grading_balance");
                });
                raw_section(f, ui, "Chromatic Aberration", &[("Red-Cyan", "ca_red_cyan"), ("Blue-Yellow", "ca_blue_yellow")]);
                raw_section(
                    f,
                    ui,
                    "Vignette",
                    &[
                        ("Amount", "vignette_amount"),
                        ("Midpoint", "vignette_midpoint"),
                        ("Roundness", "vignette_roundness"),
                        ("Feather", "vignette_feather"),
                    ],
                );
                raw_section(f, ui, "Grain", &[("Amount", "grain_amount"), ("Size", "grain_size"), ("Roughness", "grain_roughness")]);
                // The controls of the engine that the reference does not show.
                raw_section(f, ui, "Noise Reduction", &[("Luminance", "luma_nr"), ("Color", "color_nr")]);
                qt::group(ui, crate::l10n::t("Curves"), |ui| {
                    let lw = Form::form_width(ui, &["Luma:", "Red:", "Green:", "Blue:"]);
                    for (label, key) in [("Luma:", "luma_curve"), ("Red:", "red_curve"), ("Green:", "green_curve"), ("Blue:", "blue_curve")]
                    {
                        f.form_row(ui, lw, label, |f, ui| {
                            let w = ui.available_width() - 8.0;
                            f.line_edit(ui, key, w, "");
                        });
                    }
                });
            });
            qt::note_hidden(ui, f.id, scroll_out.content_size.y - scroll_out.inner_rect.height());
        });
    });
    // `onUndo` / `onRedo` / `onReset` / `onPreviewReady`: the history keeps the parameters at rest.
    if reset {
        if let Some(map) = f.values.as_object_mut() {
            for p in f.params {
                map.remove(p.key);
            }
        }
        f.changed = true;
    }
    if undo && at > 0 {
        at -= 1;
        *f.values = hist[at].clone();
        f.changed = true;
    } else if redo && at + 1 < hist.len() {
        at += 1;
        *f.values = hist[at].clone();
        f.changed = true;
    } else if !ui.input(|i| i.pointer.any_down()) && *f.values != hist[at] {
        hist.truncate(at + 1);
        hist.push(f.values.clone());
        at += 1;
    }
    ui.data_mut(|d| d.insert_temp(hist_key, (hist, at)));
}

/// `createSlider` ranges of `AstroSpikeDialog`: group, then (label, key, min, max, step, unit).
type SpikeRow = (&'static str, &'static str, f64, f64, f64, &'static str);
const SPIKE_GROUPS: [(&str, &[SpikeRow]); 7] = [
    (
        "Detection",
        &[
            ("Threshold", "threshold", 1.0, 100.0, 1.0, ""),
            ("Amount %", "star_amount", 0.0, 100.0, 1.0, "%"),
            ("Min Size", "min_star_size", 0.0, 100.0, 1.0, ""),
            ("Max Size", "max_star_size", 10.0, 200.0, 1.0, ""),
        ],
    ),
    (
        "Spikes",
        &[
            ("Points", "quantity", 2.0, 8.0, 1.0, ""),
            ("Length", "length", 10.0, 800.0, 10.0, ""),
            ("Angle", "angle", 0.0, 180.0, 1.0, "deg"),
            ("Thickness", "spike_width", 0.1, 5.0, 0.1, ""),
            ("Global Scale", "global_scale", 0.1, 5.0, 0.1, "x"),
            ("Intensity", "intensity", 0.0, 1.0, 0.05, ""),
        ],
    ),
    ("Appearance", &[("Saturation", "color_saturation", 0.0, 3.0, 0.1, ""), ("Hue Shift", "hue_shift", 0.0, 360.0, 5.0, "deg")]),
    (
        "Secondary Spikes",
        &[
            ("Intensity", "secondary_intensity", 0.0, 1.0, 0.05, ""),
            ("Length", "secondary_length", 10.0, 500.0, 10.0, ""),
            ("Offset", "secondary_offset", 0.0, 90.0, 1.0, "deg"),
        ],
    ),
    (
        "Halo",
        &[
            ("Intensity", "halo_intensity", 0.0, 2.0, 0.1, ""),
            ("Scale", "halo_scale", 1.0, 20.0, 1.0, "x"),
            ("Width", "halo_width", 0.1, 5.0, 0.1, ""),
            ("Blur", "halo_blur", 0.0, 2.0, 0.1, ""),
            ("Saturation", "halo_saturation", 0.0, 2.0, 0.1, ""),
        ],
    ),
    (
        "Rainbow",
        &[
            ("Intensity", "rainbow_intensity", 0.0, 2.0, 0.1, ""),
            ("Frequency", "rainbow_frequency", 0.1, 5.0, 0.1, ""),
            ("Length", "rainbow_length", 0.1, 1.0, 0.1, ""),
        ],
    ),
    ("Flare", &[("Intensity", "soft_flare_intensity", 0.0, 1.0, 0.05, ""), ("Size", "soft_flare_size", 1.0, 50.0, 1.0, "")]),
];

/// The two click tools of the toolbar (`AstroSpike::ToolMode`); `None` pans.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SpikeTool {
    Pan,
    Add,
    Erase,
}

/// The `[x, y]` list of a canvas edit (`add_stars` / `erase_stars`), in image pixels.
fn spike_points(values: &Value, key: &str) -> Vec<[i32; 2]> {
    values.get(key).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

fn spike_canvas_point(
    rect: egui::Rect,
    pan: egui::Vec2,
    zoom: f32,
    iw: usize,
    ih: usize,
    top_down: bool,
    p: egui::Pos2,
) -> Option<[i32; 2]> {
    if !rect.contains(p) {
        return None;
    }
    let centre = rect.center() + pan;
    let at = (p - centre) / zoom + egui::vec2(iw as f32 / 2.0, ih as f32 / 2.0);
    let y = if top_down { at.y } else { ih as f32 - at.y };
    let point = [at.x.round() as i32, y.round() as i32];
    (point[0] >= 0 && point[1] >= 0 && point[0] < iw as i32 && point[1] < ih as i32).then_some(point)
}

/// `createSlider`: the name and the value (one decimal and the unit) on a row, the slider under it,
/// 5 px above and below; the value is `min + n * step`.
fn spike_slider(f: &mut Form, ui: &mut Ui, (label, key, min, max, step, unit): SpikeRow) {
    ui.add_space(5.0 - qt::SPACING.min(5.0));
    qt::row(ui, |ui| {
        qt::label(ui, label);
        qt::right(ui, |ui| qt::label(ui, &format!("{:.1}{unit}", f.f(key))));
    });
    let before = f.f(key);
    f.slider(ui, key);
    let now = f.f(key);
    if now != before {
        let snapped = (min + ((now - min) / step).round() * step).clamp(min, max);
        f.set(key, json!(snapped));
    }
}

/// A value the toolbar sliders keep in the window values (`star_size`, `erase_radius`).
fn spike_brush(f: &mut Form, ui: &mut Ui, key: &'static str, default: f64, (min, max): (f64, f64)) {
    let mut v = f.values.get(key).and_then(Value::as_f64).unwrap_or(default);
    if qt::toolbar_slider(ui, &mut v, min, max, 80.0).changed() {
        f.set(key, json!(v.round()));
    }
    let (r, _) = ui.allocate_exact_size(egui::vec2(25.0, qt::ROW_H), egui::Sense::hover());
    ui.painter().text(
        r.left_center(),
        egui::Align2::LEFT_CENTER,
        format!("{}", v.round() as i64),
        egui::FontId::proportional(13.0),
        egui::Color32::WHITE,
    );
}

/// `AstroSpikeDialog` ("AstroSpike", 1300 x 700): the top bar on #252526 (Undo, Redo, Add Star,
/// Eraser, the two brush sliders, the status, then "+", "-", "Fit", Reset and Apply), the canvas
/// over a 300 px scrolling panel of the seven groups, each slider a name and its value over the
/// slider. The canvas pans until a tool is picked; a click then places a star or erases the ones
/// inside the eraser.
fn astrospike(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    for (_, rows) in SPIKE_GROUPS {
        for (_, key, min, max, step, _) in rows.iter() {
            f.ranges.push((key, *min, *max, *step));
        }
    }
    preview_snapshot(f, ui, false);
    preview_snapshot(f, ui, true);
    let tool_key = egui::Id::unique(("tstar.spike.tool", id));
    let hist_key = egui::Id::unique(("tstar.spike.history", id));
    let mut tool = ui.data(|d| d.get_temp::<u8>(tool_key)).map_or(SpikeTool::Pan, |t| match t {
        1 => SpikeTool::Add,
        2 => SpikeTool::Erase,
        _ => SpikeTool::Pan,
    });
    type Edit = (Vec<[i32; 2]>, Vec<[i32; 2]>);
    let (mut undo_stack, mut redo_stack): (Vec<Edit>, Vec<Edit>) = ui.data(|d| d.get_temp(hist_key)).unwrap_or_default();
    let pending = ui.data(|d| d.get_temp::<bool>(egui::Id::unique(("tstar.preview.pending", id)))).unwrap_or(false);
    let (mut apply, mut undo, mut redo, mut reset) = (None, false, false, false);
    // `topBar`: #252526 with a 1 px #333 rule under it.
    let bar_w = ui.available_width();
    let bar = egui::Frame::NONE.fill(egui::Color32::from_rgb(0x25, 0x25, 0x26)).inner_margin(9).show(ui, |ui| {
        ui.set_width(bar_w - 18.0);
        ui.horizontal(|ui| {
            let button = |ui: &mut Ui, text: &str, enabled: bool| {
                ui.add_enabled(
                    enabled,
                    egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE))
                        .min_size(egui::vec2(75.0, qt::ROW_H)),
                )
            };
            let r = button(ui, "Undo", !undo_stack.is_empty());
            f.notes.push(("spike_undo", r.rect));
            undo = r.clicked();
            let r = button(ui, "Redo", !redo_stack.is_empty());
            f.notes.push(("spike_redo", r.rect));
            redo = r.clicked();
            ui.add_space(20.0);
            for (text, mode, name) in [("Add Star", SpikeTool::Add, "spike_add"), ("Eraser", SpikeTool::Erase, "spike_erase")] {
                let b = egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE))
                    .min_size(egui::vec2(75.0, qt::ROW_H));
                let r = ui.add(if tool == mode { b.fill(qt::HIGHLIGHT) } else { b });
                f.notes.push((name, r.rect));
                if r.clicked() {
                    tool = mode;
                }
            }
            ui.add_space(10.0);
            ui.label(egui::RichText::new(crate::l10n::t("Size:")).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
            spike_brush(f, ui, "star_size", f64::from(astrot_ops::spikes::DEFAULT_PLACED_STAR), (1.0, 100.0));
            ui.label(egui::RichText::new(crate::l10n::t("Erase:")).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
            spike_brush(f, ui, "erase_radius", 20.0, (5.0, 200.0));
            ui.add_space(10.0);
            // `filterStarsByThreshold`: "%1 stars (of %2 total)" once the detection is done.
            let status = match ctx.spike_count {
                Some((shown, total)) if !pending => {
                    crate::l10n::t_dyn("%1 stars (of %2 total)").replace("%1", &shown.to_string()).replace("%2", &total.to_string())
                }
                _ => crate::l10n::t("Detecting all stars...").to_string(),
            };
            ui.label(egui::RichText::new(status).color(egui::Color32::from_rgb(0xaa, 0xaa, 0xaa)));
            let zoom_key = egui::Id::unique(("tstar.view.zoom", id));
            let now: f32 = ui.data(|d| d.get_temp(egui::Id::unique(("tstar.view.zoom_now", id)))).unwrap_or(1.0);
            qt::right(ui, |ui| {
                // Right to left: Apply last on the bar, after Reset.
                let r = button(ui, "Apply", ctx.target.is_some());
                apply = Some(Clicked { apply: r.clicked(), rects: vec![("apply", r.rect)], ..Default::default() });
                ui.add_space(10.0);
                let r = button(ui, "Reset", true);
                f.notes.push(("spike_reset", r.rect));
                reset = r.clicked();
                ui.add_space(10.0);
                // As tall as the other buttons of the bar, so they share one line.
                let small = |ui: &mut Ui, text: &str, w: f32| {
                    ui.add(
                        egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE))
                            .min_size(egui::vec2(w, qt::ROW_H)),
                    )
                };
                // "+" and "-" drawn as strokes in the middle of the button: the glyphs of the face
                // sit off its centre.
                let sign = |ui: &mut Ui, plus: bool| {
                    let r = ui.add(egui::Button::new("").min_size(egui::vec2(28.0, qt::ROW_H)));
                    let c = r.rect.center();
                    let stroke = egui::Stroke::new(1.5, egui::Color32::WHITE);
                    ui.painter().line_segment([c - egui::vec2(5.0, 0.0), c + egui::vec2(5.0, 0.0)], stroke);
                    if plus {
                        ui.painter().line_segment([c - egui::vec2(0.0, 5.0), c + egui::vec2(0.0, 5.0)], stroke);
                    }
                    r
                };
                let fit = small(ui, "Fit", 40.0);
                let out = sign(ui, false);
                let inn = sign(ui, true);
                f.notes.extend([("zoom_in", inn.rect), ("zoom_out", out.rect), ("zoom_fit", fit.rect)]);
                if inn.clicked() {
                    ui.data_mut(|d| d.insert_temp(zoom_key, now * 1.2));
                }
                if out.clicked() {
                    ui.data_mut(|d| d.insert_temp(zoom_key, now / 1.2));
                }
                if fit.clicked() {
                    ui.data_mut(|d| {
                        d.remove::<f32>(zoom_key);
                        d.remove::<egui::Vec2>(egui::Id::unique(("tstar.view.pan", id)));
                    });
                }
            });
        });
    });
    let rule = bar.response.rect;
    ui.painter().hline(rule.x_range(), rule.bottom() - 0.5, egui::Stroke::new(1.0, egui::Color32::from_rgb(0x33, 0x33, 0x33)));
    ui.data_mut(|d| {
        d.insert_temp(tool_key, tool as u8);
        // A tool picked: the canvas stops panning on a drag.
        d.insert_temp(egui::Id::unique(("tstar.view.locked", id)), tool != SpikeTool::Pan);
    });
    let panel_w = 300.0;
    let h = (ui.available_height() - ctx.reserve).max(120.0);
    ui.horizontal_top(|ui| {
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2((ui.available_width() - panel_w - qt::SPACING).max(100.0), h), egui::Sense::click_and_drag());
        f.notes.push(("embedded_preview", rect));
        // `handleTool` on the image point under the pointer.
        if let Some((iw, ih)) = ctx.image_size {
            let zoom: f32 = ui
                .data(|d| d.get_temp(egui::Id::unique(("tstar.view.zoom_now", id))))
                .unwrap_or_else(|| (rect.width() / iw as f32).min(rect.height() / ih as f32));
            let pan: egui::Vec2 = ui.data(|d| d.get_temp(egui::Id::unique(("tstar.view.pan", id)))).unwrap_or_default();
            let radius = |key: &str, default: f64| f.values.get(key).and_then(Value::as_f64).unwrap_or(default) as f32;
            let brush = if tool == SpikeTool::Erase {
                radius("erase_radius", 20.0)
            } else {
                radius("star_size", f64::from(astrot_ops::spikes::DEFAULT_PLACED_STAR))
            };
            if tool != SpikeTool::Pan
                && let Some(p) = resp.hover_pos()
            {
                // The brush circle: white and dashed, `brush * zoom` px in radius.
                let r = brush * zoom;
                let ring: Vec<egui::Pos2> = (0..=48)
                    .map(|i| {
                        let a = i as f32 / 48.0 * std::f32::consts::TAU;
                        p + egui::vec2(a.cos(), a.sin()) * r
                    })
                    .collect();
                let painter = ui
                    .ctx()
                    .layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(("tstar.spike.cursor", id))))
                    .with_clip_rect(rect);
                painter.extend(egui::Shape::dashed_line(&ring, egui::Stroke::new(1.0, egui::Color32::WHITE), 4.0, 4.0));
            }
            if tool != SpikeTool::Pan {
                let pressed = ui.ctx().input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
                let pointer = ui.ctx().input(|i| i.pointer.interact_pos());
                if pressed
                    && let Some(p) = pointer
                    && let Some(point) = spike_canvas_point(rect, pan, zoom, iw, ih, ctx.image_top_down, p)
                {
                    undo_stack.push((spike_points(f.values, "add_stars"), spike_points(f.values, "erase_stars")));
                    redo_stack.clear();
                    let key = if tool == SpikeTool::Add { "add_stars" } else { "erase_stars" };
                    let mut list = spike_points(f.values, key);
                    list.push(point);
                    f.set(key, json!(list));
                    if tool != SpikeTool::Add {
                        // The stroke also takes away the stars placed by hand under it now; the
                        // ones placed there afterwards stay.
                        let mut placed = spike_points(f.values, "add_stars");
                        let radius = f.values.get("erase_radius").and_then(Value::as_f64).unwrap_or(20.0).max(0.0);
                        let near =
                            |p: &[i32; 2]| (f64::from(p[0] - point[0]).powi(2) + f64::from(p[1] - point[1]).powi(2)).sqrt() <= radius;
                        placed.retain(|p| !near(p));
                        f.set("add_stars", json!(placed));
                    }
                }
            }
        }
        ui.add_space(qt::SPACING.min(2.0));
        ui.vertical(|ui| {
            ui.set_width(panel_w);
            let scroll_out = egui::ScrollArea::vertical().max_height(h).auto_shrink([false, false]).show(ui, |ui| {
                for (title, rows) in SPIKE_GROUPS {
                    qt::group(ui, title, |ui| {
                        // `Enable Halo` / `Enable Rainbow` lead their groups.
                        match title {
                            "Halo" => f.check(ui, "Enable Halo", "enable_halo"),
                            "Rainbow" => f.check(ui, "Enable Rainbow", "enable_rainbow"),
                            _ => {}
                        }
                        for row in rows.iter() {
                            spike_slider(f, ui, *row);
                        }
                        if title == "Rainbow" {
                            // The control of the engine that the reference does not show.
                            f.check(ui, "Rainbow on Spikes", "rainbow_spikes");
                        }
                    });
                }
            });
            qt::note_hidden(ui, f.id, scroll_out.content_size.y - scroll_out.inner_rect.height());
        });
    });
    if undo && let Some((add, erase)) = undo_stack.pop() {
        redo_stack.push((spike_points(f.values, "add_stars"), spike_points(f.values, "erase_stars")));
        f.set("add_stars", json!(add));
        f.set("erase_stars", json!(erase));
    } else if redo && let Some((add, erase)) = redo_stack.pop() {
        undo_stack.push((spike_points(f.values, "add_stars"), spike_points(f.values, "erase_stars")));
        f.set("add_stars", json!(add));
        f.set("erase_stars", json!(erase));
    }
    // `resetConfig`: the sliders go back to the defaults, the stars placed or erased stay.
    if reset && let Some(map) = f.values.as_object_mut() {
        for p in f.params {
            map.remove(p.key);
        }
        f.changed = true;
    }
    ui.data_mut(|d| d.insert_temp(hist_key, (undo_stack, redo_stack)));
    f.inner_clicked = apply;
}

/// A "Load X..." button over its status label, as the channel dialogs of the reference build them: the
/// button opens the list of the open views and "From File...", the label under it names the one
/// chosen (`none` before). `loaded` is the colour of the label once an image is there.
fn load_slot(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx, key: &'static str, button: &str, none: &str, loaded: egui::Color32) {
    f.mark(key);
    let w = ui.available_width();
    let b = ui.add_sized([w, qt::ROW_H], egui::Button::new(egui::RichText::new(crate::l10n::t(button)).color(egui::Color32::WHITE)));
    f.notes.push((key, b.rect));
    egui::Popup::menu(&b).show(|ui| {
        for (doc, title) in &ctx.views {
            if ui.button(title.trim_end_matches('*')).clicked() {
                f.set(key, json!(doc));
            }
        }
        if !ctx.views.is_empty() {
            ui.separator();
        }
        if ui.button(crate::l10n::t("From File...")).clicked() {
            f.pick = Some(key);
        }
    });
    let current = match f.values.get(key) {
        Some(Value::Number(n)) => {
            n.as_u64().and_then(|d| ctx.views.iter().find(|v| v.0 == d)).map(|v| v.1.trim_end_matches('*').to_string())
        }
        Some(Value::String(s)) if !s.is_empty() => Some(s.rsplit(['/', '\\']).next().unwrap_or(s).to_string()),
        _ => None,
    };
    let (text, color) = match current {
        Some(t) => (t, loaded),
        None => (crate::l10n::t(none).to_string(), egui::Color32::from_rgb(0x80, 0x80, 0x80)),
    };
    qt::row(ui, |ui| {
        ui.label(egui::RichText::new(text).color(color));
    });
}

/// The `QSlider` of a row of the channel dialogs: its name, the slider and the value under the
/// format the dialog gives (`1.00`).
fn named_slider(f: &mut Form, ui: &mut Ui, label: &str, key: &'static str, decimals: usize) {
    qt::row(ui, |ui| {
        qt::label(ui, label);
        let shown = format!("{:.*}", decimals, f.f(key));
        qt::right(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(34.0, qt::ROW_H), egui::Sense::hover());
            ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, shown, egui::FontId::proportional(13.0), egui::Color32::WHITE);
            f.slider(ui, key);
        });
    });
}

/// `PerfectPaletteDialog` ("Perfect Palette Picker", 1000 x 650): on the left (a quarter of
/// the width, 10 px margins) "Narrowband Channels" with the three Load buttons and their labels,
/// "Intensities", "Stretch Settings" (Auto Stretch Channels and Strength) and the 40 px "Apply to New
/// View"; on the right the preview on black and the grid of palette buttons (90 x 40, three a row).
/// The OSC frames and the palettes beyond the reference's nine are the extras of the engine command.
fn perfect_palette_picker(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    f.mark("palette");
    f.ranges.push(("target", 0.10, 0.50, 0.01));
    let h = ui.available_height();
    let total = ui.available_width();
    let left_w = ((total - qt::SPACING) / 4.0).floor().max(230.0) + qt::column_extra(ui);
    let palettes: Vec<(String, String)> = match f.spec("palette").map(|p| p.kind) {
        Some(ParamKind::Choice { options, .. }) => crate::parx::map_collect(options, |(v, t)| (v.to_string(), t.to_string())),
        _ => Vec::new(),
    };
    // The reference's nine come first, in its order.
    let first = ["SHO", "HOO", "HSO", "HOS", "OSS", "OHH", "Realistic1", "Realistic2", "Foraxx"];
    let mut ordered: Vec<(String, String)> = first.iter().filter_map(|n| palettes.iter().find(|p| p.0 == *n).cloned()).collect();
    ordered.extend(palettes.iter().filter(|p| !first.contains(&p.0.as_str())).cloned());
    let cols = if ordered.len() > 12 { 6 } else { 3 };
    let rows = ordered.len().div_ceil(cols).max(1);
    let right_w = total - left_w - qt::SPACING;
    let tile_h = (((right_w - 5.0 * (cols as f32 - 1.0)) / cols as f32).floor() * 0.62).floor() + 22.0;
    let grid_h = rows as f32 * tile_h + (rows as f32 - 1.0) * 5.0 + 9.0;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.set_min_height(h);
            egui::Frame::NONE.inner_margin(10).show(ui, |ui| {
                ui.set_width(left_w - 20.0);
                let bar = 40.0 + qt::SPACING;
                let scroll_h = (ui.available_height() - bar).max(40.0);
                egui::ScrollArea::vertical().max_height(scroll_h).auto_shrink([false, true]).quiet(ui, ("tstar.column", id), |ui| {
                    ui.set_width((left_w - 28.0).max(160.0));
                    qt::bold_label(ui, "Narrowband Channels", egui::Color32::WHITE);
                    for (key, name) in [("ha", "Ha"), ("oiii", "OIII"), ("sii", "SII")] {
                        load_slot(f, ui, ctx, key, &format!("Load {name}..."), "Not loaded", egui::Color32::from_rgb(0x00, 0x80, 0x00));
                    }
                    for (key, name) in [("osc1", "OSC 1 (colour R=Ha)"), ("osc2", "OSC 2 (colour R=SII)")] {
                        load_slot(f, ui, ctx, key, &format!("Load {name}..."), "Not loaded", egui::Color32::from_rgb(0x00, 0x80, 0x00));
                    }
                    ui.add_space(12.0);
                    qt::bold_label(ui, "Intensities", egui::Color32::WHITE);
                    named_slider(f, ui, "Ha:", "hafactor", 2);
                    named_slider(f, ui, "OIII:", "oiiifactor", 2);
                    named_slider(f, ui, "SII:", "siifactor", 2);
                    ui.add_space(12.0);
                    qt::bold_label(ui, "Stretch Settings", egui::Color32::WHITE);
                    f.check(ui, "Auto Stretch Channels", "stretch");
                    let on = f.b("stretch");
                    ui.add_enabled_ui(on, |ui| named_slider(f, ui, "Strength:", "target", 2));
                });
                let room = ui.available_height() - 40.0 - qt::SPACING;
                if room > 0.0 {
                    ui.add_space(room);
                }
                // `#2c3e50` with white bold text, 40 px high.
                // two of the three lines, or one colour frame standing for them
                let given = |k: &str| f.values.get(k).is_some_and(|v| !v.is_null());
                let lines = ["ha", "oiii", "sii"].iter().filter(|k| given(k)).count();
                let ready = lines >= 2 || given("osc1") || given("osc2");
                let b = egui::Button::new(egui::RichText::new(crate::l10n::t("Apply to New View")).color(egui::Color32::WHITE).strong())
                    .fill(egui::Color32::from_rgb(0x2c, 0x3e, 0x50));
                let w = ui.available_width();
                let r = ui.add_enabled_ui(ready, |ui| ui.add_sized([w, 40.0], b)).inner;
                f.inner_clicked = Some(Clicked { apply: r.clicked(), rects: vec![("apply", r.rect)], ..Default::default() });
            });
        });
        ui.vertical(|ui| {
            let col_w = (total - left_w - qt::SPACING).max(240.0);
            ui.set_width(col_w);
            egui::ScrollArea::vertical().max_height(h.max(60.0)).auto_shrink([false, true]).quiet(ui, ("tstar.palette.right", id), |ui| {
                let w = ui.available_width();
                viewer_tools(f, ui, true);
                let view_h = (h - grid_h - qt::ROW_H - 2.0 * qt::SPACING).max(140.0);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(w, view_h), egui::Sense::hover());
                f.notes.push(("channel_preview", rect));
                // over the picture the wheel zooms: the column keeps its place
                if ui.rect_contains_pointer(rect) {
                    ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
                }
                ui.add_space(9.0);
                // The palette tiles: a thumbnail over the name, filling the width in equal columns.
                let current = f.s("palette");
                let cols = if ordered.len() > 12 && w >= 540.0 {
                    6
                } else if w < 260.0 {
                    2
                } else {
                    3
                };
                let gap = 5.0;
                let tile_w = ((w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                let tile_h = (tile_w * 0.62).floor() + 22.0;
                let mut chosen = None;
                let mut tiles: Vec<(String, egui::Rect)> = Vec::new();
                ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                for chunk in ordered.chunks(cols) {
                    ui.horizontal(|ui| {
                        for (value, label) in chunk {
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(tile_w, tile_h), egui::Sense::click());
                            let selected = *value == current;
                            let fill = if selected {
                                qt::HIGHLIGHT
                            } else if resp.hovered() {
                                egui::Color32::from_rgb(0x4a, 0x4a, 0x4a)
                            } else {
                                egui::Color32::from_rgb(0x3a, 0x3a, 0x3a)
                            };
                            ui.painter().rect_filled(rect, 3.0, fill);
                            ui.painter().text(
                                egui::pos2(rect.center().x, rect.max.y - 11.0),
                                egui::Align2::CENTER_CENTER,
                                crate::l10n::t(label),
                                egui::FontId::proportional(13.0),
                                egui::Color32::WHITE,
                            );
                            tiles.push((value.clone(), rect));
                            if resp.clicked() {
                                chosen = Some(value.clone());
                            }
                        }
                    });
                }
                ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tstar.palette.tiles", id)), tiles));
                f.notes.push(("palette_thumbs", rect));
                if let Some(p) = chosen {
                    f.set("palette", json!(p));
                }
            });
        });
    });
}

/// What a slot of the narrowband dialogs does with the view it is given.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotMode {
    /// The view is the parameter (`setStatusLabel(which, "From View (WxH)")`).
    Plain,
    /// The colour frame is split into channels by the dialog (OSC1 / OSC2).
    Extract,
    /// As `Plain`, the label names the view (`Continuum Subtraction`).
    Titled,
}

const SLOT_GRAY: egui::Color32 = egui::Color32::from_rgb(0x88, 0x88, 0x88);
const SLOT_LOADED: egui::Color32 = egui::Color32::from_rgb(0x22, 0xaa, 0x77);

/// The text of the status label of a slot, kept by the window (`tstar.slot.label`).
pub fn slot_label_id(id: u64, which: &str) -> egui::Id {
    egui::Id::unique(("tstar.slot.label", id, which.to_string()))
}

/// A "Load X..." button, the way the narrowband dialogs of the reference build it, and its status label
/// (`color:#888; margin-left:8px`, `#2a7` and semi-bold once loaded).
#[allow(clippy::too_many_arguments)]
fn nb_slot(
    f: &mut Form,
    ui: &mut Ui,
    ctx: &DialogCtx,
    which: &'static str,
    key: Option<&'static str>,
    button: &str,
    none: &str,
    mode: SlotMode,
) {
    let id = f.id;
    if let Some(k) = key {
        f.mark(k);
    }
    let w = ui.available_width();
    let b = ui.add_sized([w, qt::ROW_H], egui::Button::new(egui::RichText::new(crate::l10n::t(button)).color(egui::Color32::WHITE)));
    f.notes.push((which, b.rect));
    egui::Popup::menu(&b).show(|ui| {
        for (doc, title) in &ctx.views {
            if ui.button(title.trim_end_matches('*')).clicked() {
                match (mode, key) {
                    (SlotMode::Plain | SlotMode::Titled, Some(k)) => {
                        f.set(k, json!(doc));
                        let dims = if mode == SlotMode::Titled {
                            title.trim_end_matches('*').to_string()
                        } else {
                            ctx.view_dims.iter().find(|d| d.0 == *doc).map_or(String::new(), |d| format!("From View ({}x{})", d.1, d.2))
                        };
                        ui.data_mut(|d| d.insert_temp(slot_label_id(id, which), dims));
                    }
                    _ => {
                        f.action = Some("extract_osc");
                        f.arg = Some(format!("{which}|{doc}"));
                    }
                }
            }
        }
        if mode != SlotMode::Extract
            && let Some(k) = key
        {
            if !ctx.views.is_empty() {
                ui.separator();
            }
            if ui.button(crate::l10n::t("From File...")).clicked() {
                f.pick = Some(k);
                ui.data_mut(|d| d.remove::<String>(slot_label_id(id, which)));
            }
        }
    });
    let stored: Option<String> = ui.data(|d| d.get_temp(slot_label_id(id, which))).filter(|s: &String| !s.is_empty());
    let from_value = key.and_then(|k| match f.values.get(k) {
        Some(Value::String(s)) if !s.is_empty() => Some(s.rsplit(['/', '\\']).next().unwrap_or(s).to_string()),
        Some(Value::Number(n)) if mode == SlotMode::Titled => {
            n.as_u64().and_then(|d| ctx.views.iter().find(|v| v.0 == d)).map(|v| v.1.trim_end_matches('*').to_string())
        }
        Some(Value::Number(n)) => {
            n.as_u64().and_then(|d| ctx.view_dims.iter().find(|v| v.0 == d)).map(|v| format!("From View ({}x{})", v.1, v.2))
        }
        _ => None,
    });
    let text = stored.or(from_value);
    let loaded = text.is_some();
    let text = text.map_or_else(|| crate::l10n::t(none).to_string(), |t| crate::l10n::t_dyn(&t).into_owned());
    ui.scope(|ui| {
        if mode == SlotMode::Titled {
            ui.spacing_mut().interact_size.y = 14.0;
            ui.spacing_mut().item_spacing.y = 0.0;
        }
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            if loaded {
                qt::bold_label(ui, &text, SLOT_LOADED);
            } else {
                ui.label(egui::RichText::new(text).color(SLOT_GRAY));
            }
        });
    });
    if mode == SlotMode::Titled {
        ui.add_space(2.0);
    }
}

/// The zoom toolbar over the viewer of a channel dialog.
fn viewer_tools(f: &mut Form, ui: &mut Ui, centered: bool) {
    ui.horizontal(|ui| {
        if centered {
            let used = 30.0 + 30.0 + 40.0 + 2.0 * qt::SPACING;
            ui.add_space(((ui.available_width() - used) / 2.0).max(0.0));
        }
        zoom_buttons(f, ui);
    });
}

/// The text of the status label under a viewer.
fn nb_status(ui: &Ui, id: u64, missing: Option<String>, default: &str) -> String {
    missing.unwrap_or_else(|| {
        ui.data(|d| d.get_temp::<String>(egui::Id::unique(("tstar.slot.status", id)))).unwrap_or_else(|| default.to_string())
    })
}

/// A `createSliderSpinRow` of a `QFormLayout`: the label right-aligned in the label column, the
/// slider over the room and the spin box (three decimals) after it.
fn nb_form_row(f: &mut Form, ui: &mut Ui, lw: f32, label: &str, add: impl FnOnce(&mut Form, &mut Ui)) {
    qt::row(ui, |ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(lw, qt::ROW_H), egui::Sense::hover());
        ui.painter().text(
            r.right_center(),
            egui::Align2::RIGHT_CENTER,
            crate::l10n::t(label),
            egui::FontId::proportional(13.0),
            egui::Color32::WHITE,
        );
        ui.add_space(6.0);
        add(f, ui);
    });
}

fn nb_slider_row(f: &mut Form, ui: &mut Ui, lw: f32, label: &str, key: &'static str) {
    nb_form_row(f, ui, lw, label, |f, ui| {
        qt::right(ui, |ui| {
            f.spin(ui, key, 78.0);
            ui.add_space(8.0 - qt::SPACING.min(8.0));
            f.slider(ui, key);
        });
    });
}

/// `NarrowbandNormalizationDialog` ("Narrowband Normalization", 1100 x 600): on the left a
/// scrolling pair of columns (import and channel loading; Normalization and Actions), on the
/// right the zoom toolbar over the viewer and its status. The scenario decides which rows are
/// there (HOO: Blend Mode, Ha Blend, OIII Boost; the others: SII Boost, OIII Boost and SCNR).
fn nb_normalization_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    let hoo = f.f("scenario").round() as i64 == 3;
    // The rows of the other scenarios are not there.
    for key in ["blendmode", "hablend", "oiiiboost", "siiboost", "oiiiboost2", "scnr"] {
        f.mark(key);
    }
    let non_linear = f.f("mode").round() as i64 == 1;
    let ready = if hoo {
        f.values.get("ha").is_some() && f.values.get("oiii").is_some()
    } else {
        ["ha", "oiii", "sii"].iter().all(|k| f.values.get(*k).is_some_and(|v| !v.is_null()))
    };
    let missing = if ready {
        None
    } else if hoo {
        Some("Load Ha + OIII to preview HOO.".to_string())
    } else {
        let list: Vec<&str> = [("ha", "Ha"), ("oiii", "OIII"), ("sii", "SII")]
            .iter()
            .filter(|(k, _)| f.values.get(*k).is_none_or(Value::is_null))
            .map(|(_, n)| *n)
            .collect();
        let scenario = ["SHO", "HSO", "HOS", "HOO"][(f.f("scenario").round() as usize).min(3)];
        Some(crate::l10n::t("Load %1 to preview %2.").replace("%1", &list.join(", ")).replace("%2", scenario))
    };
    let h = ui.available_height() - 16.0;
    egui::Frame::NONE.inner_margin(8).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let left_w = 520.0 + qt::column_extra(ui);
            let bar = 2.0 * 28.0 + 3.0 * qt::SPACING;
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.set_min_height(h);
                let scroll_out = egui::ScrollArea::vertical().max_height((h - bar).max(60.0)).auto_shrink([false, true]).quiet(
                    ui,
                    ("tstar.column", id),
                    |ui| {
                        let (col_a, col_b) = (180.0_f32, left_w - 10.0 - 14.0 - 180.0);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.vertical(|ui| {
                                ui.set_width(col_a);
                                qt::group(ui, crate::l10n::t("Import mapped RGB view"), |ui| {
                                    for s in ["SHO", "HSO", "HOS", "HOO"] {
                                        let b = ui.add_sized(
                                            [ui.available_width(), 28.0],
                                            egui::Button::new(
                                                egui::RichText::new(crate::l10n::t(&format!("Load {s} View...")))
                                                    .color(egui::Color32::WHITE),
                                            ),
                                        );
                                        f.notes.push((s, b.rect));
                                        if b.clicked() {
                                            f.action = Some("import_mapped");
                                            f.arg = Some(s.to_string());
                                        }
                                    }
                                });
                                qt::bold_label(ui, "Load channels", egui::Color32::WHITE);
                                qt::group(ui, crate::l10n::t("Narrowband channels"), |ui| {
                                    nb_slot(f, ui, ctx, "Ha", Some("ha"), "Load Ha...", "No Ha loaded.", SlotMode::Plain);
                                    nb_slot(f, ui, ctx, "OIII", Some("oiii"), "Load OIII...", "No OIII loaded.", SlotMode::Plain);
                                    if !hoo {
                                        nb_slot(f, ui, ctx, "SII", Some("sii"), "Load SII...", "No SII loaded.", SlotMode::Plain);
                                    }
                                });
                                qt::group(ui, crate::l10n::t("OSC extractions"), |ui| {
                                    nb_slot(f, ui, ctx, "OSC1", None, "Load OSC1 (Ha/OIII)...", "No OSC1 loaded.", SlotMode::Extract);
                                    nb_slot(f, ui, ctx, "OSC2", None, "Load OSC2 (SII/OIII)...", "No OSC2 loaded.", SlotMode::Extract);
                                });
                            });
                            ui.vertical(|ui| {
                                ui.set_width(col_b);
                                qt::group(ui, crate::l10n::t("Normalization"), |ui| {
                                    let mut labels = vec![
                                        "Scenario:",
                                        "Mode:",
                                        "Lightness:",
                                        "Blackpoint (Min -> Med):",
                                        "HL Recover:",
                                        "HL Reduction:",
                                        "Brightness:",
                                    ];
                                    if hoo {
                                        labels.extend(["Blend Mode:", "Ha Blend:", "OIII Boost:"]);
                                    } else {
                                        labels.extend(["SII Boost:", "OIII Boost:"]);
                                    }
                                    let lw = Form::form_width(ui, &labels);
                                    nb_form_row(f, ui, lw, "Scenario:", |f, ui| {
                                        let w = ui.available_width() - 8.0;
                                        f.combo(ui, "scenario", None, w);
                                    });
                                    nb_form_row(f, ui, lw, "Mode:", |f, ui| {
                                        let w = ui.available_width() - 8.0;
                                        f.combo(ui, "mode", None, w);
                                    });
                                    nb_form_row(f, ui, lw, "Lightness:", |f, ui| {
                                        let w = ui.available_width() - 8.0;
                                        let hoo_labels: [(&str, &str); 4] =
                                            [("0", "Off (0)"), ("1", "Original (1)"), ("2", "Ha (2)"), ("3", "OIII (3)")];
                                        ui.add_enabled_ui(non_linear, |ui| {
                                            f.combo(ui, "lightness", if hoo { Some(&hoo_labels) } else { None }, w)
                                        });
                                    });
                                    nb_slider_row(f, ui, lw, "Blackpoint (Min -> Med):", "blackpoint");
                                    nb_slider_row(f, ui, lw, "HL Recover:", "hlrecover");
                                    nb_slider_row(f, ui, lw, "HL Reduction:", "hlreduct");
                                    nb_slider_row(f, ui, lw, "Brightness:", "brightness");
                                    if hoo {
                                        nb_form_row(f, ui, lw, "Blend Mode:", |f, ui| {
                                            let w = ui.available_width() - 8.0;
                                            f.combo(ui, "blendmode", None, w);
                                        });
                                        nb_slider_row(f, ui, lw, "Ha Blend:", "hablend");
                                        nb_slider_row(f, ui, lw, "OIII Boost:", "oiiiboost");
                                    } else {
                                        nb_slider_row(f, ui, lw, "SII Boost:", "siiboost");
                                        nb_slider_row(f, ui, lw, "OIII Boost:", "oiiiboost2");
                                        nb_form_row(f, ui, lw, "", |f, ui| f.check(ui, "SCNR (reduce green cast)", "scnr"));
                                    }
                                });
                            });
                        });
                    },
                );
                qt::note_hidden(ui, f.id, scroll_out.content_size.y - scroll_out.inner_rect.height());
                let room = ui.available_height() - bar;
                if room > 0.0 {
                    ui.add_space(room);
                }
                let btn = |ui: &mut Ui, text: &str, w: f32, enabled: bool| {
                    ui.add_enabled(
                        enabled,
                        egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE))
                            .min_size(egui::vec2(w, 28.0)),
                    )
                };
                let half = ((left_w - qt::SPACING) / 2.0).floor();
                qt::row(ui, |ui| {
                    let r = btn(ui, "Clear", half, true);
                    f.notes.push(("clear", r.rect));
                    if r.clicked() {
                        f.action = Some("clear_channels");
                    }
                    let r = btn(ui, "Preview", half, true);
                    f.notes.push(("previewbtn", r.rect));
                    if r.clicked() {
                        ui.data_mut(|d| {
                            d.remove::<f32>(egui::Id::unique(("tstar.view.zoom", id)));
                            d.remove::<egui::Vec2>(egui::Id::unique(("tstar.view.pan", id)));
                        });
                    }
                });
                qt::row(ui, |ui| {
                    let r = btn(ui, "Apply to Current View", half, ready && ctx.target.is_some());
                    f.inner_clicked = Some(Clicked { apply: r.clicked(), rects: vec![("apply", r.rect)], ..Default::default() });
                    let r = btn(ui, "Push as New View", half, ready);
                    f.notes.push(("push", r.rect));
                    if r.clicked() {
                        f.action = Some("push_new_view");
                        f.arg = Some("NB Normalized".to_string());
                    }
                });
            });
            ui.vertical(|ui| {
                let w = ui.available_width();
                viewer_tools(f, ui, true);
                let status_h = 18.0;
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(w, (h - qt::ROW_H - status_h - 2.0 * qt::SPACING).max(100.0)), egui::Sense::hover());
                f.notes.push(("channel_preview", rect));
                let text = nb_status(ui, id, missing.clone(), "Done.");
                ui.label(egui::RichText::new(crate::l10n::t_dyn(&text)).color(SLOT_GRAY));
            });
        });
    });
}

/// `NBtoRGBStarsDialog` ("NB -> RGB Stars", 900 x 520): on the left, 320 px wide, the
/// title and its two lines, four Load buttons with their labels, the ratio, star stretch and
/// saturation sliders under their texts, Preview Combine and Push Final to New View, Clear
/// Inputs; on the right the zoom toolbar ("+", "-", "Fit"), the viewer and the status.
fn nb_rgb_stars_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    let has = |f: &Form, k: &str| f.values.get(k).is_some_and(|v| !v.is_null());
    let ready = has(f, "osc") || (has(f, "ha") && has(f, "oiii"));
    let h = ui.available_height() - 18.0;
    egui::Frame::NONE.inner_margin(9).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                // As wide as the two buttons under the column.
                let buttons = qt::button_room(ui, "Preview Combine") + qt::button_room(ui, "Push Final to New View");
                let column = (302.0 + qt::column_extra(ui)).max(buttons);
                ui.set_width(column);
                ui.set_min_height(h);
                let bar = 2.0 * qt::ROW_H + 2.0 * qt::SPACING;
                egui::ScrollArea::vertical().max_height((ui.available_height() - bar).max(60.0)).auto_shrink([false, true]).quiet(
                    ui,
                    ("tstar.column", id),
                    |ui| {
                        ui.set_width(column);
                        qt::bold_label(ui, "NB -> RGB Stars", egui::Color32::WHITE);
                        qt::label(ui, "Load Ha / OIII / (optional SII) and/or OSC stars.");
                        qt::label(ui, "Tune ratio and preview; push to a new view.");
                        for (which, key, button, none) in [
                            ("Ha", "ha", "Load Ha...", "No Ha loaded."),
                            ("OIII", "oiii", "Load OIII...", "No OIII loaded."),
                            ("SII", "sii", "Load SII (optional)...", "No SII loaded."),
                            ("OSC", "osc", "Load OSC stars (optional)...", "No OSC stars loaded."),
                        ] {
                            nb_slot(f, ui, ctx, which, Some(key), button, none, SlotMode::Plain);
                        }
                        qt::label(ui, &format!("Ha:OIII ratio = {:.2}", f.f("ratio")));
                        f.slider(ui, "ratio");
                        f.check(ui, "Enable star stretch", "stretch");
                        qt::label(ui, &format!("Stretch factor = {:.2}", f.f("factor")));
                        f.slider(ui, "factor");
                        qt::label(ui, &format!("Saturation = {:.2}x", f.f("saturation")));
                        f.slider(ui, "saturation");
                    },
                );
                let room = ui.available_height() - bar;
                if room > 0.0 {
                    ui.add_space(room);
                }
                ui.horizontal(|ui| {
                    let first = qt::button_room(ui, "Preview Combine") - qt::SPACING;
                    let r = ui.add_sized(
                        [first, qt::ROW_H],
                        egui::Button::new(egui::RichText::new(crate::l10n::t("Preview Combine")).color(egui::Color32::WHITE)),
                    );
                    f.notes.push(("previewbtn", r.rect));
                    if r.clicked() {
                        ui.data_mut(|d| {
                            d.remove::<f32>(egui::Id::unique(("tstar.view.zoom", id)));
                            d.remove::<egui::Vec2>(egui::Id::unique(("tstar.view.pan", id)));
                            d.insert_temp(egui::Id::unique(("tstar.slot.status", id)), "Preview updated.".to_string());
                        });
                    }
                    let r = ui.add_enabled(
                        ready,
                        egui::Button::new(egui::RichText::new(crate::l10n::t("Push Final to New View")).color(egui::Color32::WHITE))
                            .min_size(egui::vec2(ui.available_width(), qt::ROW_H)),
                    );
                    f.notes.push(("push", r.rect));
                    if r.clicked() {
                        f.action = Some("push_new_view");
                        f.arg = Some("NB->RGB Stars".to_string());
                    }
                });
                let r = ui.add_sized(
                    [ui.available_width(), qt::ROW_H],
                    egui::Button::new(egui::RichText::new(crate::l10n::t("Clear Inputs")).color(egui::Color32::WHITE)),
                );
                f.notes.push(("clear", r.rect));
                if r.clicked() {
                    f.action = Some("clear_channels");
                }
            });
            ui.vertical(|ui| {
                let w = ui.available_width();
                viewer_tools(f, ui, false);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(w, (h - qt::ROW_H - 18.0 - 2.0 * qt::SPACING).max(100.0)), egui::Sense::hover());
                f.notes.push(("channel_preview", rect));
                let text = nb_status(ui, id, None, "");
                ui.label(egui::RichText::new(crate::l10n::t_dyn(&text)).color(egui::Color32::WHITE));
            });
        });
    });
    f.inner_clicked = None;
}

/// `StarRecompositionDialog` ("Star Recomposition", 900 x 500): on the left the Starless and
/// Stars-Only view combos, "Stars Stretch Parameters" (Stretch Mode, Color Method, Color Blending
/// and the sliders of D, B and SP with their three-decimal spin boxes), then Cancel and Apply; on
/// the right "Preview:" with Fit over the viewer.
fn star_recomposition_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let h = ui.available_height();
    let total = ui.available_width();
    let left_w = ((total - qt::SPACING) / 4.0).floor().max(320.0) + qt::column_extra(ui);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.set_min_height(h);
            // The controls scroll above the buttons, which stay on the bottom edge of the column.
            let bar = qt::ROW_H + qt::SPACING;
            egui::ScrollArea::vertical().max_height((ui.available_height() - bar).max(60.0)).auto_shrink([false, true]).quiet(
                ui,
                ("tstar.column", f.id),
                |ui| {
                    let lw = Form::form_width(ui, &["Starless View:", "Stars-Only View:"]);
                    let field = ui.available_width() - lw - qt::SPACING - 8.0;
                    for (label, key) in [("Starless View:", "starless"), ("Stars-Only View:", "file")] {
                        qt::row(ui, |ui| {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(lw, qt::ROW_H), egui::Sense::hover());
                            ui.painter().text(
                                r.left_center(),
                                egui::Align2::LEFT_CENTER,
                                crate::l10n::t(label),
                                egui::FontId::proportional(13.0),
                                egui::Color32::WHITE,
                            );
                            f.view_combo(ui, key, &ctx.views, field);
                        });
                    }
                    qt::group(ui, crate::l10n::t("Stars Stretch Parameters"), |ui| {
                        let labels = [
                            "Stretch Mode:",
                            "Color Method:",
                            "Color Blending:",
                            "Stretch Factor (D):",
                            "Local Intensity (B):",
                            "Symmetry Point (SP):",
                        ];
                        let gl = Form::form_width(ui, &labels);
                        let modes: [(&str, &str); 4] = [
                            ("0", "Generalized Hyperbolic Stretch"),
                            ("1", "Inverse GHS"),
                            ("3", "ArcSinh Stretch"),
                            ("4", "Inverse ArcSinh"),
                        ];
                        qt::row(ui, |ui| {
                            qt::label(ui, "Stretch Mode:");
                            ui.add_space(gl - Form::form_width(ui, &["Stretch Mode:"]));
                            let w = ui.available_width() - 8.0;
                            f.combo(ui, "mode", Some(&modes), w);
                        });
                        for (label, key) in [("Color Method:", "color"), ("Color Blending:", "clip")] {
                            qt::row(ui, |ui| {
                                qt::label(ui, label);
                                ui.add_space(gl - Form::form_width(ui, &[label]));
                                let w = ui.available_width() - 8.0;
                                f.combo(ui, key, None, w);
                            });
                        }
                        for (label, key) in
                            [("Stretch Factor (D):", "stretch"), ("Local Intensity (B):", "b"), ("Symmetry Point (SP):", "sp")]
                        {
                            qt::row(ui, |ui| {
                                qt::label(ui, label);
                                ui.add_space(gl - Form::form_width(ui, &[label]));
                                qt::right(ui, |ui| {
                                    f.spin(ui, key, 76.0);
                                    f.slider(ui, key);
                                });
                            });
                        }
                    });
                    // the two controls of the Add Stars tool of the reference suite
                    qt::group(ui, crate::l10n::t("Blend"), |ui| {
                        let labels = ["Blend Mode:", "Blend Ratio:"];
                        let gl = Form::form_width(ui, &labels);
                        qt::row(ui, |ui| {
                            qt::label(ui, "Blend Mode:");
                            ui.add_space(gl - Form::form_width(ui, &["Blend Mode:"]));
                            let w = ui.available_width() - 8.0;
                            f.combo(ui, "blend", None, w);
                        });
                        qt::row(ui, |ui| {
                            qt::label(ui, "Blend Ratio:");
                            ui.add_space(gl - Form::form_width(ui, &["Blend Ratio:"]));
                            qt::right(ui, |ui| {
                                f.spin(ui, "ratio", 76.0);
                                f.slider(ui, "ratio");
                            });
                        });
                    });
                },
            );
            let room = ui.available_height() - qt::ROW_H - qt::SPACING;
            if room > 0.0 {
                ui.add_space(room);
            }
            f.inner_clicked = Some(f.buttons(ui, &[Stretch, Cancel, Apply(false)], ctx.target.is_some()));
        });
        ui.vertical(|ui| {
            let w = ui.available_width();
            ui.horizontal(|ui| {
                qt::label(ui, "Preview:");
                zoom_buttons(f, ui);
            });
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(w.max(160.0), (h - qt::ROW_H - qt::SPACING).max(120.0)), egui::Sense::hover());
            f.notes.push(("channel_preview", rect));
        });
    });
}

/// The nine blend modes of `ImageBlendingDialog` (the engine list carries one entry more).
const BLEND_MODES_TSTAR: [(&str, &str); 9] = [
    ("normal", "Normal"),
    ("multiply", "Multiply"),
    ("screen", "Screen"),
    ("overlay", "Overlay"),
    ("add", "Add"),
    ("subtract", "Subtract"),
    ("difference", "Difference"),
    ("softlight", "Soft Light"),
    ("hardlight", "Hard Light"),
];

/// A slider of a grid row with the text of its value after it (`QLabel("100%")`).
fn blend_slider(f: &mut Form, ui: &mut Ui, lw: f32, label: &str, key: &'static str, shown: String) {
    qt::row(ui, |ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(lw, qt::ROW_H), egui::Sense::hover());
        ui.painter().text(
            r.left_center(),
            egui::Align2::LEFT_CENTER,
            crate::l10n::t(label),
            egui::FontId::proportional(13.0),
            egui::Color32::WHITE,
        );
        qt::right(ui, |ui| {
            let (v, _) = ui.allocate_exact_size(egui::vec2(36.0, qt::ROW_H), egui::Sense::hover());
            ui.painter().text(v.left_center(), egui::Align2::LEFT_CENTER, shown, egui::FontId::proportional(13.0), egui::Color32::WHITE);
            f.slider(ui, key);
        });
    });
}

/// `ImageBlendingDialog` ("Image Blending", 1000 x 600): on the left the Selection group
/// (Base Image, Top Image, and "Channel (Mono Top):" when the top image is mono), Blending (Mode,
/// Opacity), Range Mask (Low Range, High Range, Feathering), Preview Options (Show Preview, High
/// Res (2048px)), then Cancel and Apply; on the right the preview viewer.
fn image_blending_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    // The channel is asked for a mono top image only.
    f.mark("channel");
    let h = ui.available_height();
    let total = ui.available_width();
    let left_w = 300.0 + qt::column_extra(ui);
    let flag = |f: &Form, k: &str| f.values.get(k).and_then(Value::as_bool).unwrap_or(true);
    // `MainWindow::openImageBlendingDialog` calls `setViewer(currentViewer())`: the base starts on
    // the active view, the top on the first view of the list.
    if f.values.get("base").and_then(Value::as_u64).is_none()
        && let Some(t) = ctx.target.filter(|t| ctx.views.iter().any(|v| v.0 == *t))
    {
        f.set("base", json!(t));
    }
    let top_mono = f
        .values
        .get("file")
        .and_then(Value::as_u64)
        .or_else(|| ctx.views.first().map(|v| v.0))
        .and_then(|d| ctx.view_dims.iter().find(|v| v.0 == d))
        .is_some_and(|v| v.3 == 1);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.set_min_height(h);
            ui.spacing_mut().item_spacing.y = 10.0;
            // The controls scroll above the buttons, which stay on the bottom edge of the column.
            let bar = qt::ROW_H + qt::SPACING;
            egui::ScrollArea::vertical().max_height((ui.available_height() - bar).max(60.0)).auto_shrink([false, true]).quiet(
                ui,
                ("tstar.column", f.id),
                |ui| {
                    qt::group(ui, crate::l10n::t("Selection"), |ui| {
                        let lw = Form::form_width(ui, &["Base Image:", "Top Image:", "Channel (Mono Top):"]);
                        let field = ui.available_width() - lw - qt::SPACING - 8.0;
                        for (label, key) in [("Base Image:", "base"), ("Top Image:", "file")] {
                            qt::row(ui, |ui| {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(lw, qt::ROW_H), egui::Sense::hover());
                                ui.painter().text(
                                    r.left_center(),
                                    egui::Align2::LEFT_CENTER,
                                    crate::l10n::t(label),
                                    egui::FontId::proportional(13.0),
                                    egui::Color32::WHITE,
                                );
                                f.view_combo(ui, key, &ctx.views, field);
                            });
                        }
                        if top_mono {
                            qt::row(ui, |ui| {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(lw, qt::ROW_H), egui::Sense::hover());
                                ui.painter().text(
                                    r.left_center(),
                                    egui::Align2::LEFT_CENTER,
                                    crate::l10n::t("Channel (Mono Top):"),
                                    egui::FontId::proportional(13.0),
                                    egui::Color32::WHITE,
                                );
                                f.combo(ui, "channel", None, field);
                            });
                        }
                    });
                    qt::group(ui, crate::l10n::t("Blending"), |ui| {
                        let lw = Form::form_width(ui, &["Mode:", "Opacity:"]);
                        qt::row(ui, |ui| {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(lw, qt::ROW_H), egui::Sense::hover());
                            ui.painter().text(
                                r.left_center(),
                                egui::Align2::LEFT_CENTER,
                                crate::l10n::t("Mode:"),
                                egui::FontId::proportional(13.0),
                                egui::Color32::WHITE,
                            );
                            let w = ui.available_width() - 8.0;
                            f.combo(ui, "mode", Some(&BLEND_MODES_TSTAR), w);
                        });
                        blend_slider(f, ui, lw, "Opacity:", "opacity", format!("{}%", (f.f("opacity") * 100.0).round() as i64));
                    });
                    qt::group(ui, crate::l10n::t("Range Mask"), |ui| {
                        let lw = Form::form_width(ui, &["Low Range:", "High Range:", "Feathering:"]);
                        blend_slider(f, ui, lw, "Low Range:", "low", format!("{:.2}", f.f("low")));
                        blend_slider(f, ui, lw, "High Range:", "high", format!("{:.2}", f.f("high")));
                        blend_slider(f, ui, lw, "Feathering:", "feather", format!("{:.2}", f.f("feather")));
                    });
                    qt::group(ui, crate::l10n::t("Preview Options"), |ui| {
                        for (text, key) in [("Show Preview", "show_preview"), ("High Res (2048px)", "high_res")] {
                            let mut on = flag(f, key);
                            if qt::check(ui, &mut on, text).changed() {
                                f.set(key, json!(on));
                            }
                        }
                    });
                },
            );
            let room = ui.available_height() - qt::ROW_H - qt::SPACING;
            if room > 0.0 {
                ui.add_space(room);
            }
            f.inner_clicked = Some(f.buttons(ui, &[Cancel, Apply(false)], ctx.target.is_some()));
        });
        ui.vertical(|ui| {
            viewer_tools(f, ui, true);
            let size = egui::vec2((total - left_w - qt::SPACING).max(200.0), (h - qt::ROW_H - qt::SPACING).max(120.0));
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            f.notes.push(("channel_preview", rect));
        });
    });
}

/// The captions of the nine panels of `AberrationInspectorDialog`, row by row.
const ABERRATION_NAMES: [&str; 9] = ["Top-Left", "Top", "Top-Right", "Left", "Center", "Right", "Bottom-Left", "Bottom", "Bottom-Right"];

/// `AberrationInspectorDialog` ("Aberration Inspector", 460 x 472): a 3 x 3 grid of fixed
/// 140 x 154 cells on #111, each with its position name (#888, 9 px) over a 140 x 140 black panel
/// holding an auto-stretched crop of the image (20 % of the shorter side, at least 10 px) from the
/// corners, the edge middles and the centre. The engine command that tiles the regions into a
/// mosaic stays below the grid, with its two numbers.
fn aberration_inspector_dialog(f: &mut Form, ui: &mut Ui, _ctx: &DialogCtx) {
    let id = f.id;
    // `AberrationInspectorDialog`: the nine panels and nothing else; the grid and the size of the
    // regions belong to the script process (`aberration_inspector` of the console).
    f.mark("grid");
    f.mark("crop");
    let extras = 0.0;
    let avail = ui.available_size();
    egui::Frame::NONE.inner_margin(8).show(ui, |ui| {
        let w = (avail.x - 16.0).max(200.0);
        let h = (avail.y - 16.0 - extras).max(3.0 * 74.0);
        let (area, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
        let mut tiles: Vec<(String, egui::Rect)> = Vec::new();
        let (cw, rh) = (w / 3.0, h / 3.0);
        let cell_w = (cw - 6.0).clamp(56.0, 140.0);
        let cell_h = (rh - 6.0).clamp(70.0, 154.0);
        let side = cell_w.min(cell_h - 18.0).max(40.0);
        let box_h = side + 18.0;
        for (i, name) in ABERRATION_NAMES.iter().enumerate() {
            let (col, row) = ((i % 3) as f32, (i / 3) as f32);
            let centre = egui::pos2(area.min.x + cw * (col + 0.5), area.min.y + rh * (row + 0.5));
            let cell = egui::Rect::from_center_size(centre, egui::vec2(side, box_h));
            ui.painter().rect_filled(cell, 0.0, egui::Color32::from_rgb(0x11, 0x11, 0x11));
            ui.painter().text(
                egui::pos2(cell.center().x, cell.min.y + 9.0),
                egui::Align2::CENTER_CENTER,
                crate::l10n::t(name),
                egui::FontId::proportional(crate::theme::TEXT),
                egui::Color32::from_rgb(0x88, 0x88, 0x88),
            );
            let panel = egui::Rect::from_min_size(cell.min + egui::vec2(0.0, 18.0), egui::vec2(side, side));
            ui.painter().rect_filled(panel, 0.0, egui::Color32::BLACK);
            tiles.push((format!("{i}"), panel));
        }
        ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tstar.aberr.tiles", id)), tiles));
        f.notes.push(("aberration_panels", area));
    });
}

/// The reference `DistortionGridDialog` ("Astrometric Distortion & Histogram"): the grid warped by the
/// SIP polynomials and the histogram of the star residuals side by side, then the "Grid warp:"
/// slider with its `xN` value and "Unwarp This Image...", then Close.
fn astrometric_distortion_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    f.mark("grid");
    egui::Frame::NONE.inner_margin(9).show(ui, |ui| {
        let w = ui.available_width();
        let h = (ui.available_height() - 2.0 * (qt::ROW_H + qt::SPACING)).max(200.0);
        let (area, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
        f.notes.push(("distortion_view", area));
        qt::row(ui, |ui| {
            qt::label(ui, "Grid warp:");
            // The button is as wide as its label in the language of the interface, at least 160.
            let unwarp = crate::l10n::t("Unwarp This Image\u{2026}");
            let (value_w, unwarp_w) = (44.0, (qt::button_width(ui, unwarp) - ui.spacing().item_spacing.x).max(160.0));
            let slider_w = (ui.available_width() - value_w - unwarp_w - 16.0 - 3.0 * qt::SPACING).max(160.0);
            ui.allocate_ui(egui::vec2(slider_w, qt::ROW_H), |ui| f.slider(ui, "amplify"));
            let amp = f.f("amplify").round() as i64;
            ui.add_sized(
                egui::vec2(value_w, qt::ROW_H),
                egui::Label::new(egui::RichText::new(format!("\u{d7}{amp}")).color(egui::Color32::WHITE)),
            );
            ui.add_space(16.0);
            let r = ui.add_enabled(
                ctx.target.is_some(),
                egui::Button::new(egui::RichText::new(unwarp).color(egui::Color32::WHITE)).min_size(egui::vec2(unwarp_w, qt::ROW_H)),
            );
            if r.clicked() {
                f.action = Some("distortion_unwarp");
            }
        });
        let close = ui.add_sized(
            egui::vec2(ui.available_width(), qt::ROW_H),
            egui::Button::new(egui::RichText::new(crate::l10n::t("Close")).color(egui::Color32::WHITE)),
        );
        if close.clicked() {
            f.action = Some("distortion_close");
        }
    });
}

/// A value of the Continuum dialog that the engine table of the command does not carry.
fn cont_f(f: &Form, key: &str, default: f64) -> f64 {
    f.values.get(key).and_then(Value::as_f64).unwrap_or(default)
}

/// `ContinuumSubtractionDialog` ("Continuum Subtraction"): three columns of equal width,
/// "Narrowband Filters" (Ha, SII, OIII, HaO3 and S2O3, each starry and starless), "Continuum
/// Sources" (Red, Green and OSC, each starry and starless) and "Parameters" (Q-Factor, the output
/// and denoise switches, the Settings form and the pipeline text); under them the status and the
/// buttons Clear All, Refresh, Close and Execute.
fn continuum_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    // The single-file command of the console lives behind the console, not in this window.
    f.mark("file");
    f.mark("factors");
    egui::Frame::NONE.inner_margin(9).show(ui, |ui| {
        let total = ui.available_width();
        let col_w = ((total - qt::SPACING) / 2.0).floor();
        ui.scope(|ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    qt::group(ui, crate::l10n::t("Narrowband Filters"), |ui| {
                        let slots: [(&'static str, &str, SlotMode); 10] = [
                            ("ha", "Ha", SlotMode::Titled),
                            ("ha_sl", "Ha (Starless)", SlotMode::Titled),
                            ("sii", "SII", SlotMode::Titled),
                            ("sii_sl", "SII (Starless)", SlotMode::Titled),
                            ("oiii", "OIII", SlotMode::Titled),
                            ("oiii_sl", "OIII (Starless)", SlotMode::Titled),
                            ("hao3", "HaO3", SlotMode::Titled),
                            ("hao3_sl", "HaO3 (Starless)", SlotMode::Titled),
                            ("s2o3", "S2O3", SlotMode::Titled),
                            ("s2o3_sl", "S2O3 (Starless)", SlotMode::Titled),
                        ];
                        for (key, name, mode) in slots {
                            nb_slot(f, ui, ctx, key, Some(key), &format!("Load {name}"), "-", mode);
                        }
                    });
                });
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    qt::group(ui, crate::l10n::t("Continuum Sources"), |ui| {
                        let slots: [(&'static str, &str); 6] = [
                            ("red", "Red"),
                            ("red_sl", "Red (Starless)"),
                            ("green", "Green"),
                            ("green_sl", "Green (Starless)"),
                            ("osc", "OSC"),
                            ("osc_sl", "OSC (Starless)"),
                        ];
                        for (key, name) in slots {
                            nb_slot(f, ui, ctx, key, Some(key), &format!("Load {name}"), "-", SlotMode::Titled);
                        }
                    });
                    qt::group(ui, crate::l10n::t("Parameters"), |ui| {
                        // Q-Factor: the slider 10..200 and the spin box 0.10..2.00 in 0.05 steps.
                        qt::row(ui, |ui| {
                            qt::label(ui, "Q-Factor:");
                            qt::right(ui, |ui| {
                                let mut q = cont_f(f, "q", 0.8);
                                let spin = qt::spin(ui, &mut q, 0.10, 2.00, 2, 0.05, 64.0).changed();
                                let slide = qt::slider(ui, &mut q, 0.10, 2.00).changed();
                                if spin || slide {
                                    f.set("q", json!((q * 100.0).round() / 100.0));
                                }
                            });
                        });
                        let mut linear = f.values.get("linear").and_then(Value::as_bool).unwrap_or(true);
                        if qt::check(ui, &mut linear, "Output Linear Image Only").changed() {
                            f.set("linear", json!(linear));
                        }
                        let mut denoise = f.values.get("denoise").and_then(Value::as_bool).unwrap_or(false);
                        let r = qt::check(ui, &mut denoise, "Denoise with Cosmic Clarity");
                        if r.changed() {
                            f.set("denoise", json!(denoise));
                        }
                        r.on_hover_text(crate::l10n::t("Cleans the noise with Cosmic Clarity before the image is brightened."));
                        qt::group(ui, crate::l10n::t("Settings"), |ui| {
                            let lw = Form::form_width(ui, &["WB Star Threshold:", "Curves Boost:"]);
                            qt::row(ui, |ui| {
                                qt::label(ui, "WB Star Threshold:");
                                ui.add_space(lw - Form::form_width(ui, &["WB Star Threshold:"]));
                                let mut t = cont_f(f, "threshold", 5.0);
                                if qt::spin(ui, &mut t, 0.5, 50.0, 1, 0.1, 64.0).changed() {
                                    f.set("threshold", json!(t));
                                }
                            });
                            qt::row(ui, |ui| {
                                qt::label(ui, "Curves Boost:");
                                ui.add_space(lw - Form::form_width(ui, &["Curves Boost:"]));
                                let mut c = cont_f(f, "curves", 0.5);
                                if qt::spin(ui, &mut c, 0.0, 1.0, 2, 0.05, 64.0).changed() {
                                    f.set("curves", json!(c));
                                }
                            });
                        });
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    crate::l10n::t("Steps: BG Neutralization > Red-to-Green Normalization > Star WB > Linear Subtraction (NB - Q*(Cont - median)) > Stretch"),
                                )
                                .italics()
                                .color(egui::Color32::GRAY),
                            )
                            .wrap(),
                        );
                    });
                });
            });
        });
        let status = ui.data(|d| d.get_temp::<String>(egui::Id::unique(("tstar.slot.status", id)))).unwrap_or_default();
        ui.label(egui::RichText::new(crate::l10n::t_dyn(&status)).color(egui::Color32::WHITE));
    });
}

/// `AlignChannelsDialog` ("Align Channels", minimum width 430): the "Reference Image" group
/// with its view combo, "Images to Align" with three rows of a check box and a combo (only the
/// first row is on, the combos of the others pre-select the next views), "Registration
/// Parameters" (Allow Rotation, Allow Scale, Detection Threshold from 2 to 20 in 0.5 steps), the
/// status line and the buttons Refresh List, Close and Align.
///
/// AstroT adds the "Align" choice above them: the separate images of the reference's dialog,
/// or the three channels of one colour image, which is the reference's `AlignChannels` process and the
/// engine's `rgbalign` (one command): the channels are matched on their stars and aligned on the
/// reference channel, which stays in place.
fn align_channels_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    ui.scope(|ui| {
        let mode = f.values.get("align_mode").and_then(Value::as_str).unwrap_or("views").to_string();
        qt::group(ui, crate::l10n::t("Align"), |ui| {
            for (key, label) in [("views", "Separate images on a reference image"), ("channels", "The channels of one colour image")] {
                if ui.radio(mode == key, egui::RichText::new(crate::l10n::t(label)).color(egui::Color32::WHITE)).clicked() {
                    f.set("align_mode", json!(key));
                }
            }
        });
        if mode == "channels" {
            // The rows of the other mode belong to this dialog: none of them goes under it.
            for key in ["rotation", "scale", "sigma", "file", "c1", "c2", "c3", "t1", "t2", "t3"] {
                f.mark(key);
            }
            if f.values.get("rgb_view").and_then(Value::as_u64).is_none()
                && let Some(first) = ctx.views.first()
            {
                f.set("rgb_view", json!(first.0));
            }
            qt::group(ui, crate::l10n::t("Colour Image"), |ui| {
                qt::row(ui, |ui| {
                    qt::label(ui, "Image:");
                    let w = ui.available_width() - 8.0;
                    f.view_combo(ui, "rgb_view", &ctx.views, w);
                });
                qt::row(ui, |ui| {
                    qt::label(ui, "Reference channel:");
                    let mut cur = f.values.get("ref_channel").and_then(Value::as_str).unwrap_or("1").to_string();
                    let list: Vec<(String, String)> =
                        [("0", "Red"), ("1", "Green"), ("2", "Blue")].map(|(a, b)| (a.to_string(), b.to_string())).to_vec();
                    let w = ui.available_width() - 8.0;
                    if qt::combo(ui, ("align.ref", id), &mut cur, &list, w) {
                        f.set("ref_channel", json!(cur));
                    }
                });
            });
            qt::label(ui, "The channels are matched on their stars (global star registration).");
            let status = ui.data(|d| d.get_temp::<String>(egui::Id::unique(("tstar.slot.status", id)))).unwrap_or_default();
            ui.label(egui::RichText::new(crate::l10n::t_dyn(&status)).color(egui::Color32::WHITE));
            return;
        }
        if f.values.get("file").and_then(Value::as_u64).is_none()
            && let Some(first) = ctx.views.first()
        {
            f.set("file", json!(first.0));
        }
        qt::group(ui, crate::l10n::t("Reference Image"), |ui| {
            qt::row(ui, |ui| {
                qt::label(ui, "Reference:");
                let w = ui.available_width() - 8.0;
                f.view_combo(ui, "file", &ctx.views, w);
            });
        });
        qt::group(ui, crate::l10n::t("Images to Align"), |ui| {
            let labels = ["Image 1:", "Image 2:", "Image 3:"];
            let lw = Form::form_width(ui, &labels) + 24.0;
            for (i, label) in labels.into_iter().enumerate() {
                let (check, view): (&'static str, &'static str) = [("c1", "t1"), ("c2", "t2"), ("c3", "t3")][i];
                if f.values.get(view).and_then(Value::as_u64).is_none()
                    && let Some(v) = ctx.views.get(i + 1)
                {
                    f.set(view, json!(v.0));
                }
                let mut on = f.values.get(check).and_then(Value::as_bool).unwrap_or(i == 0);
                qt::row(ui, |ui| {
                    ui.allocate_ui(egui::vec2(lw, qt::ROW_H), |ui| {
                        if qt::check(ui, &mut on, label).changed() {
                            f.set(check, json!(on));
                        }
                    });
                    let w = ui.available_width() - 8.0;
                    ui.add_enabled_ui(on, |ui| f.view_combo(ui, view, &ctx.views, w));
                });
            }
        });
        // The three rows are drawn here: they are not options to repeat under the dialog.
        for key in ["rotation", "scale", "sigma"] {
            f.mark(key);
        }
        qt::group(ui, crate::l10n::t("Registration Parameters"), |ui| {
            qt::row(ui, |ui| {
                for (key, label, default) in [("rotation", "Allow Rotation", true), ("scale", "Allow Scale", false)] {
                    let mut v = f.values.get(key).and_then(Value::as_bool).unwrap_or(default);
                    if qt::check(ui, &mut v, label).changed() {
                        f.set(key, json!(v));
                    }
                    ui.add_space(12.0);
                }
            });
            qt::row(ui, |ui| {
                qt::label(ui, "Detection Threshold:");
                let mut s = f.values.get("sigma").and_then(Value::as_f64).unwrap_or(4.0);
                if qt::spin(ui, &mut s, 2.0, 20.0, 1, 0.5, 64.0).changed() {
                    f.set("sigma", json!(s));
                }
            });
        });
        let status = ui.data(|d| d.get_temp::<String>(egui::Id::unique(("tstar.slot.status", id)))).unwrap_or_default();
        if !status.is_empty() {
            ui.label(egui::RichText::new(crate::l10n::t_dyn(&status)).color(egui::Color32::WHITE));
        }
    });
}

/// `ConversionDialog` ("Convert RAW Files to FITS", minimum 600 x 500): the information
/// line, "Input Files" (the list with Add Files..., Remove and Clear All), "Output Settings"
/// (Output Directory with Browse..., Output Format, Bit Depth, the debayering switch), the
/// progress bar, the status line and Close with Convert.
fn convert_raw_dialog(f: &mut Form, ui: &mut Ui, _: &DialogCtx) {
    let id = f.id;
    for k in ["files", "outdir", "format", "bits", "debayer"] {
        f.mark(k);
    }
    let sel_key = egui::Id::unique(("tstar.convert.sel", id));
    let mut files: Vec<String> = f
        .values
        .get("raw_files")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let done: Vec<bool> = f
        .values
        .get("raw_done")
        .and_then(Value::as_array)
        .map(|a| crate::parx::map_collect(&a[..], |v| v.as_bool().unwrap_or(false)))
        .unwrap_or_default();
    let mut selected: Vec<usize> = ui.data(|d| d.get_temp(sel_key)).unwrap_or_default();
    egui::Frame::NONE.inner_margin(9).show(ui, |ui| {
        ui.add(
            egui::Label::new(
                egui::RichText::new(crate::l10n::t(
                    "Convert RAW camera files (CR2, NEF, ARW, DNG, etc.) to FITS format for astrophotography processing.",
                ))
                .color(egui::Color32::from_rgb(0xaa, 0xaa, 0xaa)),
            )
            .wrap(),
        );
        qt::group(ui, crate::l10n::t("Input Files"), |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 190.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgb(0x1e, 0x1e, 0x1e));
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(2.0)));
            egui::ScrollArea::vertical().id_salt(("tstar.convert.list", id)).auto_shrink([false, false]).show(&mut inner, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, path) in files.iter().enumerate() {
                    let name =
                        std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
                    let color = match done.get(i) {
                        Some(true) => egui::Color32::from_rgb(0x00, 0xc0, 0x00),
                        Some(false) => egui::Color32::from_rgb(0xff, 0x40, 0x40),
                        None => egui::Color32::WHITE,
                    };
                    let on = selected.contains(&i);
                    let r = ui.add_sized(
                        [ui.available_width(), qt::ROW_H],
                        egui::Button::selectable(on, egui::RichText::new(name).color(color)).frame(on),
                    );
                    if r.clicked() {
                        let m = ui.input(|inp| inp.modifiers);
                        if m.shift
                            && let Some(&last) = selected.last()
                        {
                            let (a, b) = (last.min(i), last.max(i));
                            selected = (a..=b).collect();
                        } else if m.command {
                            if on {
                                selected.retain(|s| *s != i);
                            } else {
                                selected.push(i);
                            }
                        } else {
                            selected = vec![i];
                        }
                    }
                }
            });
            qt::row(ui, |ui| {
                if qt::button(ui, "Add Files...", false).clicked() {
                    f.pick = Some("raw_files");
                }
                if qt::button(ui, "Remove", false).clicked() {
                    let keep: Vec<String> =
                        files.iter().enumerate().filter(|(i, _)| !selected.contains(i)).map(|(_, p)| p.clone()).collect();
                    files = keep;
                    selected.clear();
                    f.set("raw_files", json!(files));
                    f.set("raw_done", json!([]));
                }
                if qt::button(ui, "Clear All", false).clicked() {
                    files.clear();
                    selected.clear();
                    f.set("raw_files", json!([]));
                    f.set("raw_done", json!([]));
                }
            });
        });
        qt::group(ui, crate::l10n::t("Output Settings"), |ui| {
            qt::row(ui, |ui| {
                qt::label(ui, "Output Directory:");
                let w = ui.available_width() - qt::button_room(ui, "Browse...") - 4.0;
                f.line_edit(ui, "outdir", w, "Same as input files");
                if qt::button(ui, "Browse...", false).clicked() {
                    f.pick = Some("outdir_dir");
                }
            });
            qt::row(ui, |ui| {
                qt::label(ui, "Output Format:");
                let formats =
                    [("0".to_string(), "FITS".to_string()), ("1".to_string(), "XISF".to_string()), ("2".to_string(), "TIFF".to_string())];
                let mut cur = f.values.get("format_idx").and_then(Value::as_u64).unwrap_or(0).to_string();
                if qt::combo(ui, ("tstar.convert.format", id), &mut cur, &formats, 90.0) {
                    f.set("format_idx", json!(cur.parse::<u64>().unwrap_or(0)));
                }
                qt::label(ui, "Bit Depth:");
                let depths = [("16".to_string(), "16-bit".to_string()), ("32".to_string(), "32-bit float".to_string())];
                let mut bits = f.values.get("bits").and_then(Value::as_str).unwrap_or("32").to_string();
                if qt::combo(ui, ("tstar.convert.bits", id), &mut bits, &depths, 130.0) {
                    f.set("bits", json!(bits));
                }
            });
            let mut debayer = f.values.get("debayer").and_then(Value::as_bool).unwrap_or(true);
            if qt::check(ui, &mut debayer, "Apply debayering (for color cameras)").changed() {
                f.set("debayer", json!(debayer));
            }
        });
        let value = ui.data(|d| d.get_temp::<f32>(egui::Id::unique(("tstar.convert.progress", id)))).unwrap_or(0.0);
        ui.add(egui::ProgressBar::new(value).show_percentage());
        let status = ui.data(|d| d.get_temp::<String>(egui::Id::unique(("tstar.slot.status", id))));
        let text = status.unwrap_or_else(|| format!("{} file(s) ready for conversion", files.len()));
        ui.label(egui::RichText::new(crate::l10n::t_dyn(&text)).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
    });
    ui.data_mut(|d| d.insert_temp(sel_key, selected));
}

/// What decides which rows a window shows, for the windows whose rows come and go with a choice:
/// when it changes the window is fitted to its rows again. 0 for the windows of fixed rows.
pub fn layout_signature(command: &str, values: &Value) -> u64 {
    match command {
        // The reference file row of CBE is there only for "Reference image on disk".
        "cbe" => u64::from(values.get("survey").and_then(Value::as_str).unwrap_or_default().is_empty()),
        // Align Channels: the separate images, or the channels of one colour image.
        "align_views" => u64::from(values.get("align_mode").and_then(Value::as_str) == Some("channels")),
        _ => 0,
    }
}

/// Dialogs whose window is the canvas of the tool (previews, editors, lists): the height they
/// open with is the one of the reference and is not fitted to the rows.
pub fn keeps_size(command: &str) -> bool {
    matches!(
        command,
        "blink_comparator"
            | "dither_analysis"
            | "header_edit"
            | "pcc_distribution"
            | "wcs_mosaic_builder"
            | "raw_editor"
            | "astrospike"
            | "perfectpalette"
            | "nb_normalization"
            | "nb_rgb_stars"
            | "star_recomposition"
            | "blend"
            | "aberration_inspector"
            | "continuum_subtract"
            | "correction_brush"
            | "multiscale_decomp"
            | "astrometric_distortion"
            | "focal_plane"
            | "snr_tool"
            | "magnitude_measure"
            | "psf_viewer"
            | "wavescale_hdr"
            | "wavescale_dark_enhance"
            | "selective_lum"
            | "planetproj"
            | "veralux_curves"
            | "clahe"
            | "star_halo_removal"
            | "freqsep"
            | "morphology"
            | "selective_color"
            | "pm"
            | "curves"
            | "mtf"
            | "ghs"
            | "convert_raw_fits"
    )
}

/// Minimum subwindow dimensions (width, height) that keep each tool's panels, tables and controls
/// legible when resized interactively.
pub fn min_size_for(command: &str) -> [f32; 2] {
    match command {
        "perfectpalette" => [720.0, 440.0],
        "nb_normalization" => [780.0, 440.0],
        "nb_rgb_stars" => [580.0, 440.0],
        "star_recomposition" => [640.0, 440.0],
        "blend" => [640.0, 440.0],
        "wavescale_hdr" | "wavescale_dark_enhance" => [740.0, 440.0],
        "veralux_curves" => [520.0, 520.0],
        "solar_process" => [760.0, 480.0],
        "selective_color" | "selective_lum" | "planetproj" => [740.0, 460.0],
        "multiscale_decomp" => [860.0, 480.0],
        "freqsep" => [680.0, 440.0],
        "correction_brush" => [480.0, 440.0],
        "blink_comparator" => [520.0, 400.0],
        "aberration_inspector" => [360.0, 400.0],
        "continuum_subtract" => [580.0, 440.0],
        "pm" => [540.0, 440.0],
        "astrometric_distortion" => [700.0, 420.0],
        "focal_plane" | "dither_analysis" | "snr_tool" | "magnitude_measure" => [720.0, 480.0],
        "psf_viewer" => [620.0, 440.0],
        "raw_editor" => [780.0, 500.0],
        "astrospike" => [860.0, 520.0],
        "star_halo_removal" | "morphology" | "clahe" => [620.0, 440.0],
        "pcc_distribution" => [560.0, 360.0],
        "header_edit" => [640.0, 420.0],
        "deconv" => [520.0, 440.0],
        "curves" => [520.0, 420.0],
        "mtf" => [500.0, 480.0],
        "ghs" => [400.0, 480.0],
        "spcc" => [520.0, 460.0],
        "convert_raw_fits" => [480.0, 420.0],
        "wcs_mosaic_builder" => [480.0, 380.0],
        "align_views" => [380.0, 380.0],
        _ => [crate::mdi::MIN_WINDOW_WIDTH, crate::mdi::MIN_WINDOW_HEIGHT],
    }
}

#[cfg(test)]
mod astrospike_point_tests {
    use super::spike_canvas_point;

    #[test]
    fn bottom_origin_fits_mirrors_the_vertical_coordinate() {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(100.0, 100.0));
        let top = spike_canvas_point(rect, egui::Vec2::ZERO, 1.0, 100, 100, false, egui::pos2(50.0, 25.0)).unwrap();
        let bottom = spike_canvas_point(rect, egui::Vec2::ZERO, 1.0, 100, 100, false, egui::pos2(50.0, 75.0)).unwrap();
        assert_eq!(top, [50, 75]);
        assert_eq!(bottom, [50, 25]);
    }

    #[test]
    fn top_origin_rasters_keep_the_vertical_coordinate() {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(100.0, 100.0));
        let point = spike_canvas_point(rect, egui::Vec2::ZERO, 1.0, 100, 100, true, egui::pos2(50.0, 25.0)).unwrap();
        assert_eq!(point, [50, 25]);
    }
}
