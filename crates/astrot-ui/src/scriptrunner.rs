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

//! `ScriptDialog` ("Script Runner"): the script text, its variables and the output of a run.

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

/// What the Scripts window holds: the files found, the one picked and its text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScriptBrowserForm {
    /// `(file name, full path)` of the scripts of the folder.
    pub files: Vec<(String, String)>,
    pub selected: Option<usize>,
    pub preview: String,
    pub scanned: bool,
}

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

    /// `MainWindow::openScriptDialog`: the browser of the scripts comes first.
    pub(crate) fn open_script_browser(&mut self) {
        if let Some(existing) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::ScriptBrowser(_))).map(|w| w.id) {
            self.state.activate(existing);
            return;
        }
        self.state.add_window("Scripts", WindowKind::ScriptBrowser(Box::default()), [706.0, 536.0]);
    }

    /// The scripts of every folder AstroT reads them from: `.atsf`, `.ssf` and `.txt` files. A
    /// name found in an earlier folder hides the same name further down the list.
    fn scan_scripts(&self) -> Vec<(String, String)> {
        let chosen = crate::app::choose_script_dir(self.session.engine.cwd.as_path(), self.settings.scripts_dir.as_str());
        let mut out: Vec<(String, String)> = Vec::new();
        for dir in script_dirs(chosen) {
            let mut found: Vec<(String, String)> = std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| ["atsf", "ssf", "txt"].contains(&e.to_ascii_lowercase().as_str()))
                })
                .filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), p.display().to_string())))
                .filter(|(name, _)| !out.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)))
                .collect();
            out.append(&mut found);
        }
        out.sort_by_key(|(name, _)| name.to_lowercase());
        out
    }

    /// `ScriptBrowserDialog`: "Available Scripts" with Refresh, "Script Preview", and Close,
    /// Edit Script and Run Script. Both of the last two open the Script Runner on the script.
    pub(crate) fn script_browser_window_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        use crate::qt;
        let Some(WindowKind::ScriptBrowser(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        crate::qt::style(ui);
        if !f.scanned {
            f.files = self.scan_scripts();
            f.scanned = true;
        }
        let (mut refresh, mut close, mut open_script) = (false, false, false);
        let room = (ui.available_height() - qt::ROW_H - 3.0 * qt::SPACING).max(120.0);
        let width = ui.available_width();
        let left_w = (width * 0.34).max(200.0).min(width - 120.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(left_w, room), Layout::top_down(egui::Align::Min), |ui| {
                qt::group(ui, crate::l10n::t("Available Scripts"), |ui| {
                    let list_h = (room - qt::ROW_H - 3.0 * qt::SPACING - 24.0).max(60.0);
                    egui::Frame::NONE.fill(PALETTE.base).show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt(("scripts.list", id)).max_height(list_h).auto_shrink([false, false]).show(
                            ui,
                            |ui| {
                                if f.files.is_empty() {
                                    ui.label(crate::l10n::t("(No scripts found)"));
                                }
                                for (i, (name, path)) in f.files.clone().iter().enumerate() {
                                    let r = ui.selectable_label(f.selected == Some(i), crate::l10n::t(name));
                                    if r.clicked() {
                                        f.selected = Some(i);
                                        f.preview = std::fs::read_to_string(path).unwrap_or_default();
                                    }
                                    if r.double_clicked() {
                                        open_script = true;
                                    }
                                }
                            },
                        );
                    });
                    if qt::button(ui, "Refresh", false).clicked() {
                        refresh = true;
                    }
                });
            });
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), room), Layout::top_down(egui::Align::Min), |ui| {
                qt::group(ui, crate::l10n::t("Script Preview"), |ui| {
                    egui::Frame::NONE.fill(Color32::from_rgb(0x1e, 0x1e, 0x1e)).show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt(("scripts.preview", id))
                            .max_height(room - 40.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.label(RichText::new(&f.preview).monospace().size(12.0).color(Color32::from_rgb(0xd4, 0xd4, 0xd4)));
                            });
                    });
                });
            });
        });
        let chosen = f.selected.and_then(|i| f.files.get(i)).map(|(_, p)| p.clone());
        qt::row(ui, |ui| {
            if qt::button(ui, "Close", false).clicked() {
                close = true;
            }
            qt::right(ui, |ui| {
                ui.add_enabled_ui(chosen.is_some(), |ui| {
                    if qt::button(ui, "Run Script", true).clicked() {
                        open_script = true;
                    }
                    if qt::button(ui, "Edit Script", false).clicked() {
                        open_script = true;
                    }
                });
            });
        });
        if refresh {
            f.files = self.scan_scripts();
            f.selected = None;
            f.preview.clear();
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::ScriptBrowser(f);
        }
        if open_script && let Some(path) = chosen {
            self.pending.push(Pending::OpenScriptInRunner { browser: id, path });
        } else if close {
            self.pending.push(Pending::CloseWindow(id));
        }
    }

    /// The Script Runner on a script: `ScriptDialog::loadScript` after the browser accepted.
    pub(crate) fn open_script_in_runner(&mut self, browser: u64, path: &str) {
        self.close_window(browser);
        self.open_script_runner();
        let text = std::fs::read_to_string(path);
        let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned());
        match text {
            Ok(text) => {
                if let Some(w) = self.state.windows.iter_mut().find(|w| matches!(w.kind, WindowKind::ScriptRunner(_)))
                    && let WindowKind::ScriptRunner(f) = &mut w.kind
                {
                    f.text = text;
                    f.file = name;
                }
            }
            Err(e) => self.session.log(LogLevel::Error, format!("Cannot open script file: {path}: {e}")),
        }
    }

    /// The window: the toolbar (Predefined, Load..., Save...), "Script", "Variables" with Add and
    /// Remove, "Output" and Stop with Run Script.
    pub(crate) fn script_runner_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::ScriptRunner(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let (mut load, mut save, mut run) = (false, false, false);
        ui.horizontal(|ui| {
            ui.label(crate::l10n::t("Predefined:"));
            egui::ComboBox::from_id_salt(("script_predef", id))
                .selected_text(crate::l10n::t("(Select predefined script)"))
                .width(260.0)
                .show_ui(ui, |ui| {
                    for (name, body) in PREDEFINED {
                        if ui.selectable_label(false, crate::l10n::t(name)).clicked() {
                            f.text = (*body).to_string();
                            f.file = None;
                        }
                    }
                });
            ui.add_space(8.0);
            if ui.button(crate::l10n::t("Load...")).clicked() {
                load = true;
            }
            if ui.button(crate::l10n::t("Save...")).clicked() {
                save = true;
            }
        });
        let bar_key = egui::Id::unique(("script.bar", id));
        let bar_h: f32 = ui.data(|d| d.get_temp(bar_key)).unwrap_or(115.0);
        let body_max = (ui.available_height() - bar_h).max(60.0);
        egui::ScrollArea::vertical().id_salt(("script.body", id)).max_height(body_max).auto_shrink([false, true]).show(ui, |ui| {
            let editor_h = (body_max * 0.55).clamp(80.0, 260.0);
            ui.label(RichText::new(crate::l10n::t("Script")).color(t.title_text));
            egui::ScrollArea::vertical().id_salt(("script_text", id)).max_height(editor_h).auto_shrink([false, false]).show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut f.text).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).desired_rows(10),
                );
            });
            ui.label(RichText::new(crate::l10n::t("Variables")).color(t.title_text));
            let val_w = (ui.available_width() - 165.0).clamp(100.0, 380.0);
            egui::Frame::NONE.fill(t.base).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt(("script_vars", id)).max_height(80.0).auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new(("script_vars_grid", id)).num_columns(2).striped(true).show(ui, |ui| {
                        ui.label(RichText::new(crate::l10n::t("Name")).strong());
                        ui.label(RichText::new(crate::l10n::t("Value")).strong());
                        ui.end_row();
                        let ScriptRunnerForm { vars, selected_var, .. } = &mut *f;
                        for (i, (name, value)) in vars.iter_mut().enumerate() {
                            if ui.add(egui::TextEdit::singleline(name).desired_width(130.0)).gained_focus() {
                                *selected_var = Some(i);
                            }
                            if ui.add(egui::TextEdit::singleline(value).desired_width(val_w)).gained_focus() {
                                *selected_var = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                });
            });
            ui.horizontal(|ui| {
                if ui.button(crate::l10n::t("Add")).clicked() {
                    f.vars.push((String::new(), String::new()));
                }
                if ui.button(crate::l10n::t("Remove")).clicked()
                    && let Some(i) = f.selected_var.take().filter(|i| *i < f.vars.len())
                {
                    f.vars.remove(i);
                }
            });
        });
        let room = ui.available_height() - bar_h;
        if room > 0.0 {
            ui.add_space(room);
        }
        let bar_top = ui.cursor().min.y;
        ui.label(RichText::new(crate::l10n::t("Output")).color(t.title_text));
        egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("script_log", id))
                .max_height(64.0)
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
                        ui.label(RichText::new(crate::l10n::t(line)).monospace().size(11.0).color(color));
                    }
                });
        });
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            let busy = self.engine_busy();
            let r = ui.add_enabled(
                !busy,
                egui::Button::new(RichText::new(crate::l10n::t("Run Script")).color(Color32::WHITE))
                    .fill(t.highlight)
                    .min_size(egui::vec2(120.0, 0.0)),
            );
            self.note_rect(&format!("window.{id}.run"), r.rect);
            if r.clicked() {
                run = true;
            }
            ui.add_enabled(false, egui::Button::new(crate::l10n::t("Stop")));
            if let Some((text, fraction)) = self.live_progress.clone().filter(|_| self.line_job.is_some()) {
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(ui.available_width() - 8.0)
                        .text(format!("{text} {:.2}%", fraction * 100.0)),
                );
            }
        });
        let bar = (ui.cursor().min.y - bar_top).max(95.0);
        if ui.data(|d| d.get_temp::<f32>(bar_key)).is_none_or(|old| (old - bar).abs() > 0.5) {
            ui.data_mut(|d| d.insert_temp(bar_key, bar));
            ui.ctx().request_repaint();
        }
        if load {
            self.pending.push(Pending::PickToolFile { window: id, key: "script_runner_load".into() });
        }
        if save {
            self.state.script_runner_save = Some(id);
            let dir = self.session.engine.cwd.display().to_string();
            self.browse(BrowserMode::JsSave, "Save Script", dir, "script.atsf".into());
        }
        if run {
            if f.text.trim().is_empty() {
                f.log.push(("warn".into(), "Please enter or load a script to run.".into()));
            } else {
                f.log.push(("info".into(), "Running script...".into()));
                let text = f.expanded();
                match astrot_engine::parse_script(&text) {
                    Err(e) => f.log.push(("error".into(), format!("Script failed: {e}"))),
                    Ok(_) if self.background_jobs => {
                        // The log of the script reaches the window line by line from the worker.
                        let lines = crate::linejobs::script_lines(&text).unwrap_or_default();
                        if let Some(w) = self.state.window_mut(id) {
                            w.kind = WindowKind::ScriptRunner(f.clone());
                        }
                        self.start_script(Some(id), lines);
                        if let Some(WindowKind::ScriptRunner(now)) = self.state.window(id).map(|w| w.kind.clone()) {
                            f = now;
                        }
                    }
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
                                failed = true;
                                break;
                            }
                        }
                        if !failed {
                            f.log.push(("ok".into(), "Script finished successfully.".into()));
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

/// `ScriptBrowserDialog::scriptDirs`: the scripts of the user (kept across updates), the folder
/// of the settings or of the working directory, then the scripts shipped with the application:
/// `{app}\scripts` of the Windows installer, `Contents/Resources/scripts` of the macOS bundle,
/// `share/astrot/scripts` of the Linux packages and the `scripts` of a development checkout.
fn script_dirs(chosen: std::path::PathBuf) -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Some(user) = astrot_core::dirs::data_home().map(|d| d.join("AstroT").join("scripts")) {
        // The folder of the user scripts exists from the first start, as in the reference.
        let _ = std::fs::create_dir_all(&user);
        dirs.push(user);
    }
    dirs.push(chosen);
    if let Some(bin) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)) {
        for rel in ["scripts", "../scripts", "../Resources/scripts", "../share/astrot/scripts", "../../scripts", "../../../scripts"] {
            dirs.push(bin.join(rel));
        }
    }
    let mut unique: Vec<std::path::PathBuf> = Vec::new();
    for dir in dirs.into_iter().filter(|d| d.is_dir()) {
        let canonical = dir.canonicalize().unwrap_or(dir);
        if !unique.contains(&canonical) {
            unique.push(canonical);
        }
    }
    unique
}
