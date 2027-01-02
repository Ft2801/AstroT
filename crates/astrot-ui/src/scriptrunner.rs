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

use crate::qt::QuietScroll;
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
    /// `(name, value)` pairs that `${NAME}` and `$NAME` in the script take: the name of the active
    /// image, set when the window opens (the predefined scripts save under it).
    pub vars: Vec<(String, String)>,
    pub log: Vec<(String, String)>,
    pub file: Option<String>,
}

/// The folders a script finds its frames in; a name can go on, as in `lights_short`.
const FRAME_FOLDERS: [&str; 4] = ["biases", "darks", "flats", "lights"];

/// The folders of frames that the text enters with `cd`.
pub(crate) fn frame_folders(text: &str) -> Vec<String> {
    let mut entered: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_whitespace().next().filter(|w| w.eq_ignore_ascii_case("cd")).and(l.split_whitespace().nth(1)))
        .collect();
    entered.sort_unstable();
    entered.dedup();
    let of = |kind: &str, name: &str| name.strip_prefix(kind).is_some_and(|rest| rest.is_empty() || rest.starts_with('_'));
    entered.into_iter().filter(|name| FRAME_FOLDERS.iter().any(|kind| of(kind, name))).map(str::to_string).collect()
}

/// The scripts of the "Predefined" combo.
const PREDEFINED: &[(&str, &str)] = &[
    ("Auto stretch and save", "autostretch\nsave ${NAME}_stretched"),
    ("Background, color and stretch", "background\npcc\nautostretch"),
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
    /// The folders of frames the script needs that are not in `root`, the working folder.
    pub fn missing_folders(&self, root: &std::path::Path) -> Vec<String> {
        frame_folders(&self.text).into_iter().filter(|name| !root.join(name).is_dir()).collect()
    }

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
    pub(crate) fn scan_scripts(&self) -> Vec<(String, String)> {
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
    /// Run Script, which opens the Script Runner on the script: it runs the text of the editor,
    /// changes included.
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
        let left_w = (width * 0.42).max(200.0).min(width - 120.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(left_w, room), Layout::top_down(egui::Align::Min), |ui| {
                qt::group(ui, crate::l10n::t("Available Scripts"), |ui| {
                    let list_h = (room - qt::ROW_H - 3.0 * qt::SPACING - 24.0).max(60.0);
                    egui::Frame::NONE.fill(PALETTE.base).show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt(("scripts.list", id)).max_height(list_h).auto_shrink([false, false]).aside(
                            ui,
                            |ui| {
                                if f.files.is_empty() {
                                    ui.label(crate::l10n::t("(No scripts found)"));
                                }
                                for (i, (name, path)) in f.files.clone().iter().enumerate() {
                                    let r = qt::name_row(ui, f.selected == Some(i), crate::l10n::t(name), None, ui.available_width());
                                    if r.clicked() {
                                        f.selected = Some(i);
                                        f.preview = astrot_core::textfile::read(path).unwrap_or_default();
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
                            .aside(ui, |ui| {
                                ui.label(
                                    RichText::new(&f.preview)
                                        .monospace()
                                        .size(crate::theme::TEXT)
                                        .color(Color32::from_rgb(0xd4, 0xd4, 0xd4)),
                                );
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
        self.open_script_file(path);
    }

    /// The Script Runner on the script `path` (a script opened from the file manager too).
    pub(crate) fn open_script_file(&mut self, path: &str) {
        self.open_script_runner();
        let text = astrot_core::textfile::read(path);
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
                        if crate::qt::menu_item(ui, false, crate::l10n::t(name)).clicked() {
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
            let r = ui
                .button(crate::l10n::t("Sort Frames..."))
                .on_hover_text(crate::l10n::t("Makes the folders biases, darks, flats and lights from a folder of images in any order"));
            self.note_rect(&format!("window.{id}.sort"), r.rect);
            if r.clicked() {
                self.pending.push(Pending::Ui(crate::menus::UiAction::SortFrames));
            }
        });
        // The editor and the output share what the window has left once the other rows are in
        // (measured in the frame before), so the buttons end on the bottom edge whatever the size
        // of the window.
        let fill = egui::Id::unique(("script.fill", id));
        let room = crate::qt::fill_height(ui, fill, 230.0, 160.0);
        let editor_h = (room * 0.55).round();
        let log_h = room - editor_h;
        ui.label(RichText::new(crate::l10n::t("Script")).color(t.title_text));
        egui::ScrollArea::vertical()
            .id_salt(("script_text", id))
            .max_height(editor_h)
            .min_scrolled_height(editor_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_sized(
                    [ui.available_width(), editor_h],
                    egui::TextEdit::multiline(&mut f.text)
                        .hint_text(crate::examples::shown("load M42\nautostretch\nsave M42_stretched"))
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY),
                );
            });
        ui.label(RichText::new(crate::l10n::t("Output")).color(t.title_text));
        egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("script_log", id))
                .max_height(log_h - 8.0)
                .min_scrolled_height(log_h - 8.0)
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    let runs: Vec<(String, Color32)> = f
                        .log
                        .iter()
                        .map(|(kind, line)| {
                            let color = match kind.as_str() {
                                "error" => Color32::from_rgb(0xff, 0x40, 0x40),
                                "ok" => Color32::from_rgb(0x00, 0xff, 0x00),
                                "warn" => Color32::from_rgb(0xff, 0xa5, 0x00),
                                _ => t.console_text,
                            };
                            (format!("{}\n", crate::l10n::t_dyn(line)), color)
                        })
                        .collect();
                    // Selectable as a whole: a drag, Ctrl+A and Ctrl+C copy the output.
                    crate::qt::log_text(ui, egui::Id::unique(("script_log.text", id)), &runs, egui::FontId::monospace(crate::theme::TEXT));
                });
        });
        // The bar of the buttons: one row of fixed height (a layout without a height would take
        // all the room left and push the buttons to its middle).
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 28.0), Layout::right_to_left(egui::Align::Center), |ui| {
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
            if self.runs_for(id) {
                self.stop_button(ui, &format!("window.{id}.stop"));
            } else {
                ui.add_enabled(false, egui::Button::new(crate::l10n::t("Stop")));
            }
            if let Some((text, fraction)) = self.live_progress.clone().filter(|_| self.line_job.is_some()) {
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(ui.available_width() - 8.0)
                        .text(format!("{text} {:.2}%", fraction * 100.0)),
                );
            }
        });
        crate::qt::fill_end(ui, fill);
        if load {
            self.pending.push(Pending::PickToolFile { window: id, key: "script_runner_load".into() });
        }
        if save {
            self.state.script_runner_save = Some(id);
            let dir = self.session.engine.cwd.display().to_string();
            self.browse(BrowserMode::JsSave, "Save Script", dir, "script.atsf".into());
        }
        if self.advice_go == Some(id) {
            self.advice_go = None;
            run = true;
        } else if run && !f.text.trim().is_empty() && f.missing_folders(&self.session.engine.cwd).is_empty() {
            run = self.advice_allows(id, &WindowKind::ScriptRunner(f.clone()));
        }
        if run {
            if f.text.trim().is_empty() {
                f.log.push(("warn".into(), "Please enter or load a script to run.".into()));
            } else if let missing = f.missing_folders(&self.session.engine.cwd)
                && !missing.is_empty()
            {
                let home = self.session.engine.cwd.display();
                f.log.push(("error".into(), format!("Missing folders in '{home}': {}", missing.join(", "))));
                f.log.push((
                    "warn".into(),
                    "Choose the folder that holds biases, darks, flats and lights with the house icon at the top left. Sort Frames makes these folders from images in any order.".into(),
                ));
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
                            let line = astrot_engine::words::join(&l.words);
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
        let canonical = astrot_core::paths::native(&dir.canonicalize().unwrap_or(dir));
        if !unique.contains(&canonical) {
            unique.push(canonical);
        }
    }
    unique
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_script_names_the_folders_it_misses() {
        let dir = std::env::temp_dir().join(format!("astrot script folder {}", std::process::id()));
        for name in ["lights", "biases"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        let text = "# cd flats\ncd biases\nconvert bias -out=../process\ncd ../process\ncd ..\ncd darks\ncd ..\ncd lights\n";
        let form = ScriptRunnerForm { text: text.into(), ..Default::default() };
        assert_eq!(form.missing_folders(&dir), ["darks"]);
        std::fs::create_dir_all(dir.join("darks")).unwrap();
        assert!(form.missing_folders(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_scripts_of_the_application_enter_the_folders_of_the_frames() {
        assert_eq!(frame_folders(include_str!("../../../scripts/OSC_Preprocessing.atsf")), FRAME_FOLDERS);
        assert_eq!(frame_folders(include_str!("../../../scripts/OSC_Preprocessing_WithoutDBF.atsf")), ["lights"]);
        let hdr = ["biases", "darks_long", "darks_short", "flats", "lights_long", "lights_short"];
        assert_eq!(frame_folders(include_str!("../../../scripts/OSC_HDR_Preprocessing.atsf")), hdr);
        assert_eq!(frame_folders(include_str!("../../../scripts/Mono_HDR_Preprocessing.atsf")), hdr);
    }
}
