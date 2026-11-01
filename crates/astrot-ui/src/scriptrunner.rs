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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! TStar `ScriptDialog` ("Script Runner"): the script text, its variables and the output of a run.

use egui::{Color32, Layout, RichText};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending};
use crate::session::LogLevel;
use crate::state::{BrowserMode, WindowKind};
use crate::theme::PALETTE;

/// What the Script Runner window holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScriptRunnerForm {
    pub text: String,
    /// `(name, value)` rows of the Variables table; `${NAME}` and `$NAME` in the script take them.
    pub vars: Vec<(String, String)>,
    pub selected_var: Option<usize>,
    pub log: Vec<(String, String)>,
    pub file: Option<String>,
}

/// The scripts of the "Predefined" combo.
const PREDEFINED: &[(&str, &str)] = &[
    ("Auto stretch and save", "autostretch\nsave ${NAME}_stretched"),
    ("Background, colour and stretch", "background\npcc\nautostretch"),
    ("Median filter and save", "fmedian 3 1\nsave ${NAME}_filtered"),
];

impl ScriptRunnerForm {
    /// `ScriptDialog::onRun`: the text with its variables replaced, one command per line.
    pub fn expanded(&self) -> String {
        let mut text = self.text.clone();
        // The longest names first, so `$IMAGE_2` is not read as `$IMAGE`.
        let mut vars: Vec<&(String, String)> = self.vars.iter().filter(|(n, _)| !n.trim().is_empty()).collect();
        vars.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
        for (name, value) in vars {
            let name = name.trim();
            text = text.replace(&format!("${{{name}}}"), value).replace(&format!("${name}"), value);
        }
        text
    }
}

impl AstroTApp {
    pub(crate) fn open_script_runner(&mut self) {
        if let Some(existing) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::ScriptRunner(_))).map(|w| w.id) {
            self.state.activate(existing);
            return;
        }
        let mut form = ScriptRunnerForm::default();
        if let Some(d) = self.state.active_doc().and_then(|d| self.session.doc(d)) {
            let stem = std::path::Path::new(&d.title).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            form.vars.push(("NAME".into(), stem));
        }
        self.state.add_window("Script Runner", WindowKind::ScriptRunner(Box::new(form)), [906.0, 736.0]);
    }

    /// The window: the toolbar (Predefined, Load..., Save...), "Script", "Variables" with Add and
    /// Remove, "Output" and Stop with Run Script.
    pub(crate) fn script_runner_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::ScriptRunner(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let (mut load, mut save, mut run) = (false, false, false);
        ui.horizontal(|ui| {
            ui.label("Predefined:");
            egui::ComboBox::from_id_salt(("script_predef", id)).selected_text("(Select predefined script)").width(260.0).show_ui(
                ui,
                |ui| {
                    for (name, body) in PREDEFINED {
                        if ui.selectable_label(false, *name).clicked() {
                            f.text = (*body).to_string();
                            f.file = None;
                        }
                    }
                },
            );
            ui.add_space(8.0);
            if ui.button("Load...").clicked() {
                load = true;
            }
            if ui.button("Save...").clicked() {
                save = true;
            }
        });
        let room = ui.available_height();
        let editor_h = (room * 0.42).max(120.0);
        ui.label(RichText::new("Script").color(t.title_text));
        egui::ScrollArea::vertical().id_salt(("script_text", id)).max_height(editor_h).auto_shrink([false, false]).show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut f.text).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).desired_rows(10));
        });
        ui.label(RichText::new("Variables").color(t.title_text));
        egui::Frame::NONE.fill(t.base).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(("script_vars", id)).max_height(90.0).auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new(("script_vars_grid", id)).num_columns(2).striped(true).show(ui, |ui| {
                    ui.label(RichText::new("Name").strong());
                    ui.label(RichText::new("Value").strong());
                    ui.end_row();
                    let ScriptRunnerForm { vars, selected_var, .. } = &mut *f;
                    for (i, (name, value)) in vars.iter_mut().enumerate() {
                        if ui.add(egui::TextEdit::singleline(name).desired_width(140.0)).gained_focus() {
                            *selected_var = Some(i);
                        }
                        if ui.add(egui::TextEdit::singleline(value).desired_width(380.0)).gained_focus() {
                            *selected_var = Some(i);
                        }
                        ui.end_row();
                    }
                });
            });
        });
        ui.horizontal(|ui| {
            if ui.button("Add").clicked() {
                f.vars.push((String::new(), String::new()));
            }
            if ui.button("Remove").clicked()
                && let Some(i) = f.selected_var.take().filter(|i| *i < f.vars.len())
            {
                f.vars.remove(i);
            }
        });
        ui.label(RichText::new("Output").color(t.title_text));
        let log_h = (ui.available_height() - 40.0).max(60.0);
        egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("script_log", id))
                .max_height(log_h)
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for (kind, line) in &f.log {
                        let color = match kind.as_str() {
                            "error" => Color32::from_rgb(0xff, 0x40, 0x40),
                            "ok" => Color32::from_rgb(0x00, 0xff, 0x00),
                            "warn" => Color32::from_rgb(0xff, 0xa5, 0x00),
                            _ => t.console_text,
                        };
                        ui.label(RichText::new(line).monospace().size(11.0).color(color));
                    }
                });
        });
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            let r = ui.add(
                egui::Button::new(RichText::new("Run Script").color(Color32::WHITE)).fill(t.highlight).min_size(egui::vec2(120.0, 0.0)),
            );
            self.note_rect(&format!("window.{id}.run"), r.rect);
            if r.clicked() {
                run = true;
            }
            ui.add_enabled(false, egui::Button::new("Stop"));
        });
        if load {
            self.pending.push(Pending::PickToolFile { window: id, key: "script_runner_load".into() });
        }
        if save {
            self.state.script_runner_save = Some(id);
            let dir = self.session.engine.cwd.display().to_string();
            self.browse(BrowserMode::JsSave, "Save Script", dir, "script.tss".into());
        }
        if run {
            if f.text.trim().is_empty() {
                f.log.push(("warn".into(), "Please enter or load a script to run.".into()));
            } else {
                f.log.push(("info".into(), "Running script...".into()));
                let text = f.expanded();
                match astrot_engine::parse_script(&text) {
                    Err(e) => f.log.push(("error".into(), format!("Script failed: {e}"))),
                    Ok(lines) => {
                        let mut failed = false;
                        for l in lines {
                            let line = l
                                .words
                                .iter()
                                .map(|w| if w.contains(' ') { format!("\"{w}\"") } else { w.clone() })
                                .collect::<Vec<_>>()
                                .join(" ");
                            f.log.push(("info".into(), format!("-> {}", l.words.first().cloned().unwrap_or_default())));
                            if let Err(e) = self.exec_console_line(&line) {
                                f.log.push(("error".into(), format!("Script failed: {e} (line {})", l.number)));
                                self.session.log(LogLevel::Error, format!("Script stopped at line {}: {e}", l.number));
                                failed = true;
                                break;
                            }
                        }
                        if !failed {
                            f.log.push(("ok".into(), "Script finished successfully.".into()));
                            self.session.log(LogLevel::Success, "Script finished.");
                        }
                    }
                }
            }
        }
        if let Some(w) = self.state.window_mut(id) {
            w.title = match &f.file {
                Some(name) => format!("Script Runner - {name}"),
                None => "Script Runner".to_string(),
            };
            w.kind = WindowKind::ScriptRunner(f);
        }
    }
}
