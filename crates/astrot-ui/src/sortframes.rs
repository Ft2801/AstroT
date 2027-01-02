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

//! The Sort Frames window: a folder with the images of a session, or of many, is read and its
//! lights, darks, flats, dark flats and bias are told apart; what was read wrong is corrected in
//! the list, and the folders of the scripts are made, each with its script a click away. The work
//! is done by the `sortframes` command.

use crate::qt::QuietScroll;
use std::path::Path;

use astrot_engine::frames::{FrameKind, Set, Sorted};
use egui::{Color32, RichText};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending};
use crate::l10n::t;
use crate::qt;
use crate::seqtools::{field, measure, measured, progress_column, q};
use crate::state::WindowKind;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SortForm {
    pub folder: String,
    /// The folder of the result; empty: `astrot_frames` in the folder of the frames.
    pub out: String,
    pub sorted: Option<Sorted>,
    /// The kinds as the headers told them, one for each row.
    pub read: Vec<Option<FrameKind>>,
    pub log: Vec<String>,
}

const SKIP: &str = "skip";

impl SortForm {
    fn out_dir(&self) -> String {
        let given = self.out.trim();
        if given.is_empty() {
            Path::new(self.folder.trim()).join(astrot_engine::frames::OUT_DIR).display().to_string()
        } else {
            given.to_string()
        }
    }

    /// The command for these settings, with the kinds that were changed.
    fn line(&self, list: bool) -> String {
        let mut line = format!("sortframes {}", q(self.folder.trim()));
        if !self.out.trim().is_empty() {
            line += &format!(" {}", q(&format!("-out={}", self.out.trim())));
        }
        if list {
            return line + " -list";
        }
        let groups = self.sorted.iter().flat_map(|s| &s.groups);
        let changed: Vec<String> = groups
            .zip(&self.read)
            .enumerate()
            .filter(|(_, (g, read))| g.kind != **read)
            .map(|(i, (g, _))| format!("{}:{}", i + 1, g.kind.map_or(SKIP, FrameKind::word)))
            .collect();
        if !changed.is_empty() {
            line += &format!(" -kind={}", changed.join(","));
        }
        line
    }

    /// Another kind for the row `at`: the folders to make change with it.
    fn set_kind(&mut self, at: usize, kind: Option<FrameKind>) {
        let Some(s) = self.sorted.as_mut() else { return };
        if s.set_kinds(&[(at + 1, kind)]).is_ok() {
            s.plan();
            s.done = false;
        }
    }

    /// Several sets of one object and one filter: nights that can be stacked together.
    fn nights(&self) -> Vec<String> {
        let Some(s) = self.sorted.as_ref().filter(|s| s.done) else { return Vec::new() };
        let key = |set: &Set| set.groups[0].map(|i| (s.groups[i].object.clone(), s.groups[i].shot.filter.clone(), s.groups[i].shot.size));
        let of = s.sets.first().and_then(key);
        if s.sets.len() < 2 || of.is_none() || s.sets.iter().any(|set| key(set) != of) {
            return Vec::new();
        }
        s.sets.iter().map(|set| set.home.display().to_string()).collect()
    }
}

/// What a set takes: `24 lights, 30 darks, no flats`, and whether something is missing.
fn set_text(s: &Sorted, set: &Set) -> (String, bool) {
    let mut parts = vec![t("%1 lights").replace("%1", &set.lights.len().to_string())];
    for kind in &FrameKind::ALL[1..] {
        if let Some(g) = set.groups[*kind as usize].and_then(|i| s.groups.get(i)) {
            let count = if g.master { t("master").to_string() } else { g.files.len().to_string() };
            parts.push(format!("{} ({count})", t(kind.label())));
        }
    }
    let missing = |k: FrameKind| set.groups[k as usize].is_none();
    for (kind, text) in [(FrameKind::Dark, "no darks"), (FrameKind::Flat, "no flats")] {
        parts.extend(missing(kind).then(|| t(text).to_string()));
    }
    (parts.join(", "), missing(FrameKind::Dark) || missing(FrameKind::Flat))
}

/// What a button of the window asks for.
enum Ask {
    Browse(&'static str),
    Read,
    Make,
    Script(usize),
    Calibrate(usize),
    Nights,
}

impl AstroTApp {
    pub(crate) fn open_sort_frames(&mut self) -> u64 {
        if let Some(id) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::SortFrames(_))).map(|w| w.id) {
            self.state.activate(id);
            return id;
        }
        self.state.add_window("Sort Frames", WindowKind::SortFrames(Box::default()), [1120.0, 680.0])
    }

    fn sort_form(&mut self, id: u64) -> Option<&mut SortForm> {
        match self.state.window_mut(id).map(|w| &mut w.kind) {
            Some(WindowKind::SortFrames(f)) => Some(f),
            _ => None,
        }
    }

    /// Reads the frames of `folder` in the window `id`.
    pub(crate) fn sort_folder(&mut self, id: u64, folder: &str) {
        if let Some(f) = self.sort_form(id) {
            f.folder = folder.to_string();
            self.sort_run(id, true);
        }
    }

    fn sort_run(&mut self, id: u64, list: bool) {
        if self.engine_busy() {
            self.session.log(crate::session::LogLevel::Warning, "Another command is running: wait for it to finish.");
            return;
        }
        let Some(f) = self.sort_form(id) else { return };
        let line = f.line(list);
        f.log = vec![format!("> {line}")];
        if list {
            (f.sorted, f.read) = (None, Vec::new());
        }
        self.session.engine.frames = None;
        self.run_lines_then(id, vec![line], move |app, out| {
            let found = app.session.engine.frames.take();
            let Some(f) = app.sort_form(id) else { return };
            // the rows and the folders are on the left already
            let shown = found.as_ref().map(Sorted::lines).unwrap_or_default();
            let told = |l: &String| shown.contains(l) && !l.starts_with("Warning");
            f.log.retain(|l| !told(l));
            f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE && !told(l)));
            if let Some(s) = found {
                if list {
                    f.read = s.groups.iter().map(|g| g.kind).collect();
                }
                f.sorted = Some(s);
            }
        });
    }

    fn sort_dialog(&mut self, id: u64, key: &'static str, start: &str) {
        if !self.native_dialogs || self.file_sheet.is_some() {
            return;
        }
        let start = if Path::new(start).is_dir() { start.to_string() } else { self.session.engine.cwd.display().to_string() };
        let shown = crate::filedlg::run(crate::state::BrowserMode::PickDir, t("Select Folder"), &start, "");
        self.file_dialog(
            shown,
            Box::new(move |app, chosen| {
                let Some(path) = chosen.into_iter().next() else { return };
                if key == "folder" {
                    app.sort_folder(id, &path);
                } else if let Some(f) = app.sort_form(id) {
                    f.out = path;
                }
            }),
        );
    }

    pub(crate) fn sort_frames_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(mut f) = self.sort_form(id).map(|f| f.clone()) else { return };
        qt::style(ui);
        let running = self.runs_for(id);
        let mut ask = None;
        let mut change = None;
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            let rest_key = egui::Id::unique(("sort.rest", id));
            let list_h = (ui.available_height() - measured(ui, rest_key, 320.0) - 2.0).max(110.0);
            let body = egui::ScrollArea::vertical().id_salt(("sort.body", id)).auto_shrink([false, false]).beside(ui, |ui| {
                ui.add_enabled_ui(!running, |ui| {
                    qt::group(ui, "Folders", |ui| {
                        let w = ["Images in:", "Save in:"].iter().map(|l| qt::text_width(ui, t(l))).fold(0.0, f32::max).ceil() + 8.0;
                        let hint = if f.folder.trim().is_empty() { String::new() } else { f.out_dir() };
                        let rows = [
                            (
                                "Images in:",
                                "folder",
                                &mut f.folder,
                                String::new(),
                                "The folder with the images, in any order and in any folder inside it: FITS, XISF, TIFF and RAW files",
                            ),
                            (
                                "Save in:",
                                "out",
                                &mut f.out,
                                hint,
                                "Where the folders of the scripts are made; the originals stay where they are",
                            ),
                        ];
                        for (label, key, value, hint, tip) in rows {
                            field(ui, w, label, |ui| {
                                let room = ui.available_width() - qt::button_width(ui, t("Browse..."));
                                let r = ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(room)).on_hover_text(t(tip));
                                if key == "folder" && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    ask = Some(Ask::Read);
                                }
                                let r = ui.button(t("Browse..."));
                                self.note_rect(&format!("window.{id}.browse_{key}"), r.rect);
                                if r.clicked() {
                                    ask = Some(Ask::Browse(key));
                                }
                            });
                        }
                    });
                    qt::group(ui, "Images found", |ui| {
                        egui::Frame::NONE.fill(qt::BASE).corner_radius(4).inner_margin(6).show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt(("sort.list", id))
                                .max_height(list_h)
                                .min_scrolled_height(list_h)
                                .auto_shrink([false, false])
                                .aside(ui, |ui| change = self.sort_rows(ui, id, &f));
                        });
                    });
                    if let Some(s) = f.sorted.as_ref().filter(|s| !s.sets.is_empty()) {
                        qt::group(ui, "Folders to stack", |ui| {
                            egui::ScrollArea::vertical().id_salt(("sort.sets", id)).max_height(210.0).auto_shrink([false, true]).aside(
                                ui,
                                |ui| {
                                    for (i, set) in s.sets.iter().enumerate() {
                                        if let Some(a) = self.sort_set(ui, id, i, s, set) {
                                            ask = Some(a);
                                        }
                                    }
                                },
                            );
                        });
                    }
                });
            });
            measure(ui, rest_key, body.content_size.y - list_h);
            let ui = &mut cols[1];
            let done = f.sorted.as_ref().is_some_and(|s| s.done);
            let bar = self.run_bar(id, if f.sorted.is_some() { 1.0 } else { 0.0 });
            progress_column(
                ui,
                ("sort", id),
                &f.log,
                |ui| {
                    ui.add(bar);
                },
                |ui| {
                    let has_sets = f.sorted.as_ref().is_some_and(|s| !s.sets.is_empty());
                    let mut act = |text: &str, main: bool, on: bool, key: &str, what: Ask| {
                        let mut button = egui::Button::new(RichText::new(t(text)).color(Color32::WHITE)).min_size(egui::vec2(130.0, 0.0));
                        if main {
                            button = button.fill(qt::HIGHLIGHT);
                        }
                        let r = ui.add_enabled(on && !running, button);
                        self.note_rect(&format!("window.{id}.{key}"), r.rect);
                        if r.clicked() {
                            ask = Some(what);
                        }
                    };
                    act("Make the Folders", has_sets && !done, has_sets, "make", Ask::Make);
                    act("Read the Folder", !has_sets, !f.folder.trim().is_empty(), "read", Ask::Read);
                    if !running && !f.nights().is_empty() {
                        let r = ui.button(t("Stack the Nights...")).on_hover_text(t("Opens Multi-Night Stacking with these folders"));
                        self.note_rect(&format!("window.{id}.nights"), r.rect);
                        if r.clicked() {
                            ask = Some(Ask::Nights);
                        }
                    }
                    if running {
                        self.stop_button(ui, &format!("window.{id}.stop"));
                    } else if ui.button(t("Close")).clicked() {
                        self.pending.push(Pending::CloseWindow(id));
                    }
                },
            );
        });
        if let Some((at, kind)) = change {
            f.set_kind(at, kind);
        }
        let start = f.folder.clone();
        let (nights, sets) = (f.nights(), f.sorted.as_ref().map(|s| s.sets.clone()).unwrap_or_default());
        if let Some(now) = self.sort_form(id) {
            *now = f;
        }
        match ask {
            Some(Ask::Browse(key)) => self.sort_dialog(id, key, &start),
            Some(Ask::Read) => self.sort_run(id, true),
            Some(Ask::Make) => self.sort_run(id, false),
            Some(Ask::Script(i)) => {
                let home = sets[i].home.clone();
                if let Some(script) = &sets[i].script
                    && self.open_script_named(script)
                {
                    // the script enters `lights` from the working folder
                    self.back_to(&home.display().to_string());
                }
            }
            Some(Ask::Calibrate(i)) => {
                let mut form = crate::seqtools::PrepForm::new(sets[i].home.join("lights").display().to_string());
                form.masters_dir = self.settings.masters_dir.clone();
                self.state.add_window("Image Calibration", WindowKind::Preprocessing(Box::new(form)), [1180.0, 716.0]);
            }
            Some(Ask::Nights) => {
                let window = self.open_nights();
                nights.iter().for_each(|home| self.add_nights(window, home));
            }
            None => {}
        }
    }

    /// The rows of the frames found; a kind chosen in one of them.
    fn sort_rows(&mut self, ui: &mut egui::Ui, id: u64, f: &SortForm) -> Option<(usize, Option<FrameKind>)> {
        let Some(s) = &f.sorted else {
            let text = "Choose the folder with your images, or drag it here. The lights, darks, flats, dark flats and bias are told apart by their headers, or by the names of the files and of the folders, and put in the folders the scripts use.";
            ui.add(egui::Label::new(t(text)).wrap());
            return None;
        };
        let mut options: Vec<(String, String)> = FrameKind::ALL.iter().map(|k| (k.word().to_string(), t(k.label()).to_string())).collect();
        options.push((SKIP.into(), t("Leave out").to_string()));
        let mut change = None;
        for (i, g) in s.groups.iter().enumerate() {
            ui.horizontal(|ui| {
                let mut kind = g.kind.map_or(SKIP, FrameKind::word).to_string();
                let (changed, r) = qt::combo_fixed(ui, ("sort.kind", id, i), &mut kind, &options, 130.0);
                self.note_rect(&format!("window.{id}.kind.{i}"), r.rect);
                if changed {
                    change = Some((i, FrameKind::ALL.into_iter().find(|k| k.word() == kind)));
                }
                let mut text = Vec::new();
                text.extend((!g.object.is_empty()).then(|| g.object.clone()));
                text.push(g.describe());
                let width = ui.available_width();
                let count = if g.master { t("master").to_string() } else { format!("{} \u{d7}", g.files.len()) };
                let line = format!("{count} {}", text.join(", "));
                let from = g.files.first().map(|p| p.0.display().to_string()).unwrap_or_default();
                qt::name_row(ui, false, &line, None, width).on_hover_text(format!("{line}\n{from}"));
            });
            // told by nothing: the user has to say what they are
            if f.read.get(i) == Some(&None) && g.kind.is_none() {
                ui.label(RichText::new(t("Not recognized: choose what these images are")).color(qt::HIGHLIGHT));
            } else if let nights = g.nights()
                && !nights.is_empty()
            {
                let text = if nights.len() > 4 {
                    format!("{} \u{2026} {} ({})", nights[0], nights[nights.len() - 1], nights.len())
                } else {
                    nights.join(", ")
                };
                ui.label(RichText::new(text).color(Color32::from_gray(170)));
            }
            ui.add_space(4.0);
        }
        change
    }

    /// A folder to make, with its script.
    fn sort_set(&mut self, ui: &mut egui::Ui, id: u64, i: usize, s: &Sorted, set: &Set) -> Option<Ask> {
        let mut ask = None;
        ui.horizontal(|ui| {
            let (label, tip) = match &set.script {
                Some(script) => (t("Open Script"), script.clone()),
                None => (
                    t("Calibrate..."),
                    t("Opens the Calibration window with these lights: the masters are found by themselves").to_string(),
                ),
            };
            let r = ui.add_enabled(s.done, egui::Button::new(label)).on_hover_text(tip);
            self.note_rect(&format!("window.{id}.set.{i}"), r.rect);
            if r.clicked() {
                ask = Some(if set.script.is_some() { Ask::Script(i) } else { Ask::Calibrate(i) });
            }
            let width = ui.available_width();
            qt::name_row(ui, false, &set.name, None, width).on_hover_text(set.home.display().to_string());
        });
        let (text, missing) = set_text(s, set);
        ui.add(egui::Label::new(RichText::new(text).color(if missing { qt::HIGHLIGHT } else { Color32::from_gray(170) })).wrap());
        for note in &set.notes {
            let note = format!("    {note}");
            ui.add(egui::Label::new(RichText::new(crate::l10n::t_dyn(&note).trim()).color(qt::HIGHLIGHT)).wrap());
        }
        ui.add_space(4.0);
        ask
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::{CardValue, Image};

    /// The window reads a folder, takes a correction, makes the folders and opens the script on
    /// the right working folder.
    #[test]
    fn a_folder_becomes_the_folders_of_a_script() {
        let dir = std::env::temp_dir().join(format!("astrot_sort_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("mixed")).unwrap();
        for (kind, exposure) in [("Light Frame", 60.0), ("Dark Frame", 60.0), ("", 0.5), ("Bias Frame", 0.001)] {
            for i in 0..3 {
                let mut img = Image::from_planar(4, 4, 1, vec![0.1; 16]).unwrap();
                if !kind.is_empty() {
                    img.meta.set("IMAGETYP", CardValue::Str(kind.into()), "");
                }
                img.meta.set("EXPTIME", CardValue::Real(exposure), "");
                img.meta.set("BAYERPAT", CardValue::Str("RGGB".into()), "");
                let path = dir.join(format!("mixed/{}_{i}.fit", (exposure * 1000.0) as i64 + kind.len() as i64));
                astrot_io::save(path, &img, &astrot_io::SaveOptions::default()).unwrap();
            }
        }
        let mut app = AstroTApp::new();
        let id = app.open_sort_frames();
        app.sort_folder(id, &dir.join("mixed").display().to_string());
        let f = app.sort_form(id).unwrap();
        let s = f.sorted.clone().unwrap();
        assert_eq!((s.groups.len(), s.sets.len()), (4, 1), "{:?}", f.log);
        let unknown = s.groups.iter().position(|g| g.kind.is_none()).unwrap();
        f.set_kind(unknown, Some(FrameKind::Flat));
        assert!(f.line(false).ends_with(&format!("-kind={}:flat", unknown + 1)), "{}", f.line(false));
        app.sort_run(id, false);
        let f = app.sort_form(id).unwrap().clone();
        let s = f.sorted.as_ref().unwrap();
        assert!(s.done && f.nights().is_empty(), "{:?}", f.log);
        assert_eq!(s.sets[0].script.as_deref(), Some("OSC_Preprocessing.atsf"));
        for folder in ["lights", "darks", "flats", "biases"] {
            assert_eq!(std::fs::read_dir(s.sets[0].home.join(folder)).unwrap().count(), 3, "{folder}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
