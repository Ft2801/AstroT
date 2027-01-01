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

//! The Batch Processing window: the steps of an open image, or of a Function Bundle, run on every
//! image of a folder. The window writes the steps in a file and runs `batch_process` on the
//! worker thread, with its console and its progress bar.

use crate::qt::QuietScroll;
use std::path::{Path, PathBuf};

use egui::{Color32, RichText};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending};
use crate::bundles::{Step, load_bundles, step_of_history};
use crate::qt;
use crate::seqtools::{field, measure, measured, progress_column};
use crate::session::LogLevel;
use crate::state::WindowKind;

/// What the Batch Processing window holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BatchForm {
    /// `doc:<id>` or `bundle:<name>`.
    pub source: String,
    /// The steps the user has left out, by their place in the list.
    pub off: Vec<usize>,
    pub folder: String,
    pub out: String,
    pub format: String,
    /// `` (as in Settings), `16` or `32`.
    pub bits: String,
    pub suffix: String,
    pub overwrite: bool,
    /// The folder the images were counted in, and their number.
    pub counted: (String, usize),
    pub log: Vec<String>,
    pub progress: f32,
    pub summary: String,
}

/// A step as the list shows it, with the reason when it cannot run on a folder.
struct Row {
    step: Option<Step>,
    name: String,
    details: Option<String>,
    refusal: Option<&'static str>,
}

const FORMATS: [(&str, &str); 6] =
    [("", "Same as the original"), ("fit", "FITS"), ("xisf", "XISF"), ("tif", "TIFF"), ("png", "PNG (16 bit)"), ("jpg", "JPEG")];
const BITS: [(&str, &str); 3] = [("", "As in Settings"), ("16", "16 bit"), ("32", "32 bit")];

fn options(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(v, l)| ((*v).to_string(), (*l).to_string())).collect()
}

/// The file the steps of a run are written in.
fn steps_file(id: u64) -> PathBuf {
    std::env::temp_dir().join(format!("astrot_batch_{}_{id}.json", std::process::id()))
}

impl BatchForm {
    /// The command line of the run, its steps in `steps`.
    fn line(&self, steps: &Path) -> String {
        let mut words = vec!["batch_process".to_string(), self.folder.trim().to_string(), format!("-steps={}", steps.display())];
        for (key, value) in [("out", &self.out), ("format", &self.format), ("bits", &self.bits), ("suffix", &self.suffix)] {
            if !value.trim().is_empty() {
                words.push(format!("-{key}={}", value.trim()));
            }
        }
        if self.overwrite {
            words.push("-overwrite".into());
        }
        astrot_engine::words::join(&words)
    }
}

impl AstroTApp {
    /// The window on the steps of `doc`, or of the active image.
    pub(crate) fn open_batch(&mut self, doc: Option<u64>) -> u64 {
        let doc = doc.or_else(|| self.state.active_doc()).filter(|d| self.session.doc(*d).is_some_and(|d| !d.history.is_empty()));
        let source = match doc {
            Some(d) => format!("doc:{d}"),
            None => load_bundles().first().map(|b| format!("bundle:{}", b.name)).unwrap_or_default(),
        };
        if let Some(w) = self.state.windows.iter_mut().find(|w| matches!(w.kind, WindowKind::Batch(_))) {
            let id = w.id;
            if let WindowKind::Batch(f) = &mut w.kind
                && doc.is_some()
                && f.source != source
            {
                (f.source, f.off) = (source, Vec::new());
            }
            self.state.activate(id);
            return id;
        }
        let form = BatchForm { source, ..BatchForm::default() };
        self.state.add_window("Batch Processing", WindowKind::Batch(Box::new(form)), [1060.0, 600.0])
    }

    /// The images with steps and the Function Bundles, for the list of the sources.
    fn batch_sources(&self) -> Vec<(String, String)> {
        let docs = self
            .session
            .docs
            .iter()
            .filter(|d| !d.history.is_empty())
            .map(|d| (format!("doc:{}", d.id), format!("{} {}", crate::l10n::t("History of"), d.title.trim_end_matches('*'))));
        let bundles = load_bundles()
            .into_iter()
            .filter(|b| !b.steps.is_empty())
            .map(|b| (format!("bundle:{}", b.name), format!("{} {}", crate::l10n::t("Bundle:"), b.name)));
        docs.chain(bundles).collect()
    }

    fn batch_rows(&self, source: &str) -> Vec<Row> {
        let engine = &self.session.engine;
        let row = |step: Step| {
            let (name, details) = crate::app::history_label(&format!("{} {}", step.command, step.params));
            Row { refusal: astrot_engine::batch_refusal(engine, &step.command, &step.params), step: Some(step), name, details }
        };
        if let Some(name) = source.strip_prefix("bundle:") {
            let bundle = load_bundles().into_iter().find(|b| b.name == name);
            return bundle.map(|b| b.steps.into_iter().filter(|s| s.enabled).map(row).collect()).unwrap_or_default();
        }
        let doc = source.strip_prefix("doc:").and_then(|d| d.parse().ok()).and_then(|d| self.session.doc(d));
        let steps = doc.map(|d| d.history.clone()).unwrap_or_default();
        steps
            .iter()
            .map(|entry| match step_of_history(entry).filter(|s| engine.find(&s.command).is_some() && entry.contains('{')) {
                Some(step) => row(step),
                None => Row {
                    step: None,
                    name: crate::app::history_label(entry).0,
                    details: None,
                    refusal: Some("its settings are not in the history"),
                },
            })
            .collect()
    }

    /// Whether a mask limited some of the steps of the image `source`.
    fn batch_masked(&self, source: &str) -> bool {
        source
            .strip_prefix("doc:")
            .and_then(|d| d.parse().ok())
            .and_then(|d| self.session.doc(d))
            .is_some_and(|d| d.mask.is_some() || d.undo.iter().any(|s| s.state.look().masked))
    }

    /// Browse of a folder of the window, for `key`: `folder` or `out`.
    fn batch_folder_dialog(&mut self, id: u64, key: &'static str, start: &str) {
        if !self.native_dialogs || self.file_sheet.is_some() {
            return;
        }
        let start = if Path::new(start).is_dir() { start.to_string() } else { self.session.engine.cwd.display().to_string() };
        let shown = crate::filedlg::run(crate::state::BrowserMode::PickDir, crate::l10n::t("Select Folder"), &start, "");
        self.file_dialog(
            shown,
            Box::new(move |app, chosen| {
                if let (Some(path), Some(WindowKind::Batch(f))) = (chosen.into_iter().next(), app.state.window_mut(id).map(|w| &mut w.kind))
                {
                    if key == "folder" { f.folder = path } else { f.out = path }
                }
            }),
        );
    }

    pub(crate) fn batch_window_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(WindowKind::Batch(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        qt::style(ui);
        let sources = self.batch_sources();
        if !sources.iter().any(|(k, _)| *k == f.source) {
            f.source = sources.first().map(|(k, _)| k.clone()).unwrap_or_default();
            f.off.clear();
        }
        let rows = self.batch_rows(&f.source);
        let masked = self.batch_masked(&f.source);
        if f.counted.0 != f.folder {
            let n = if f.folder.trim().is_empty() { 0 } else { astrot_engine::images_of(Path::new(f.folder.trim())).len() };
            f.counted = (f.folder.clone(), n);
        }
        let running = self.runs_for(id);
        let ready = |f: &BatchForm| rows.iter().enumerate().any(|(i, r)| r.refusal.is_none() && !f.off.contains(&i));
        let (mut browse, mut start) = (None, false);
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            let rest_key = egui::Id::unique(("batch.rest", id));
            let list_h = (ui.available_height() - measured(ui, rest_key, 420.0) - 2.0).max(90.0);
            let body = egui::ScrollArea::vertical().id_salt(("batch.body", id)).auto_shrink([false, false]).beside(ui, |ui| {
                ui.add_enabled_ui(!running, |ui| {
                    qt::group(ui, "Steps", |ui| {
                        let before = f.source.clone();
                        let width = ui.available_width();
                        qt::combo_fixed(ui, ("batch.source", id), &mut f.source, &sources, width)
                            .1
                            .on_hover_text(crate::l10n::t("Which steps to repeat: the history of an open image, or a bundle"));
                        if f.source != before {
                            f.off.clear();
                        }
                        egui::Frame::NONE.fill(qt::BASE).corner_radius(4).inner_margin(6).show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt(("batch.steps", id))
                                .max_height(list_h)
                                .min_scrolled_height(list_h)
                                .auto_shrink([false, false])
                                .aside(ui, |ui| {
                                    if rows.is_empty() {
                                        let text = "Process an image first, or make a Function Bundle: its steps show here.";
                                        ui.add(egui::Label::new(crate::l10n::t(text)).wrap());
                                    }
                                    for (i, r) in rows.iter().enumerate() {
                                        let mut on = r.refusal.is_none() && !f.off.contains(&i);
                                        let shown = ui.add_enabled_ui(r.refusal.is_none(), |ui| qt::check(ui, &mut on, &r.name)).inner;
                                        if shown.changed() {
                                            if on { f.off.retain(|k| *k != i) } else { f.off.push(i) }
                                        }
                                        if let Some(why) = r.refusal {
                                            let text = format!("{} {}", crate::l10n::t("Cannot be repeated:"), crate::l10n::t(why));
                                            ui.add(egui::Label::new(RichText::new(text).color(Color32::from_gray(150))).wrap());
                                        } else if let Some(d) = &r.details {
                                            shown.on_hover_text(d);
                                        }
                                    }
                                });
                        });
                        if masked {
                            let text = "A mask limited the image: on the folder the steps work on the whole frame.";
                            ui.add(egui::Label::new(RichText::new(crate::l10n::t(text)).color(qt::HIGHLIGHT)).wrap());
                        }
                    });
                    qt::group(ui, "Images", |ui| {
                        let labels = ["Folder:", "Save in:", "Format:", "Bit depth:", "Add to the name:"];
                        let w = labels.iter().map(|l| qt::text_width(ui, crate::l10n::t(l))).fold(0.0, f32::max).ceil() + 8.0;
                        let default_out = Path::new(f.folder.trim()).join("processed").display().to_string();
                        for (label, key, value) in [("Folder:", "folder", &mut f.folder), ("Save in:", "out", &mut f.out)] {
                            field(ui, w, label, |ui| {
                                let room = ui.available_width() - qt::button_width(ui, crate::l10n::t("Browse..."));
                                let hint = if key == "out" && f.counted.1 > 0 { default_out.as_str() } else { "" };
                                ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(room));
                                let r = ui.button(crate::l10n::t("Browse..."));
                                self.note_rect(&format!("window.{id}.browse_{key}"), r.rect);
                                if r.clicked() {
                                    browse = Some((key, value.clone()));
                                }
                            });
                        }
                        field(ui, w, "Format:", |ui| {
                            let room = ui.available_width();
                            qt::combo_fixed(ui, ("batch.format", id), &mut f.format, &options(&FORMATS), room);
                        });
                        let deep = !matches!(f.format.as_str(), "png" | "jpg");
                        field(ui, w, "Bit depth:", |ui| {
                            let room = ui.available_width();
                            ui.add_enabled_ui(deep, |ui| qt::combo_fixed(ui, ("batch.bits", id), &mut f.bits, &options(&BITS), room));
                        });
                        field(ui, w, "Add to the name:", |ui| {
                            let room = ui.available_width();
                            ui.add(egui::TextEdit::singleline(&mut f.suffix).hint_text("_processed").desired_width(room));
                        });
                        qt::check(ui, &mut f.overwrite, "Replace the results that exist already");
                        ui.label(if f.folder.trim().is_empty() {
                            crate::l10n::t("The originals are never changed.").to_string()
                        } else {
                            crate::l10n::t("Images in the folder: %1").replace("%1", &f.counted.1.to_string())
                        });
                    });
                });
            });
            measure(ui, rest_key, body.content_size.y - list_h);
            let ui = &mut cols[1];
            let bar = self.run_bar(id, f.progress);
            progress_column(
                ui,
                ("batch", id),
                &f.log,
                |ui| {
                    ui.add(bar);
                    if !f.summary.is_empty() {
                        ui.label(crate::l10n::t_dyn(&f.summary));
                    }
                },
                |ui| {
                    let r = ui.add_enabled(
                        !running && ready(&f) && f.counted.1 > 0,
                        egui::Button::new(RichText::new(crate::l10n::t("Process the Folder")).color(Color32::WHITE))
                            .fill(qt::HIGHLIGHT)
                            .min_size(egui::vec2(130.0, 0.0)),
                    );
                    self.note_rect(&format!("window.{id}.start"), r.rect);
                    start = r.clicked();
                    if running {
                        self.stop_button(ui, &format!("window.{id}.stop"));
                    } else if ui.button(crate::l10n::t("Close")).clicked() {
                        self.pending.push(Pending::CloseWindow(id));
                    }
                },
            );
        });
        let steps: Vec<Step> =
            rows.into_iter().enumerate().filter(|(i, r)| r.refusal.is_none() && !f.off.contains(i)).filter_map(|(_, r)| r.step).collect();
        if start {
            f.log.clear();
            f.summary.clear();
            f.progress = 0.0;
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Batch(f);
        }
        if let Some((key, now)) = browse {
            self.batch_folder_dialog(id, key, &now);
        }
        if start {
            self.batch_start(id, &steps);
        }
    }

    fn batch_start(&mut self, id: u64, steps: &[Step]) {
        let Some(WindowKind::Batch(f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let file = steps_file(id);
        let written =
            serde_json::to_string(steps).map_err(|e| e.to_string()).and_then(|t| std::fs::write(&file, t).map_err(|e| e.to_string()));
        if let Err(e) = written {
            self.session.log(LogLevel::Error, format!("Batch Processing: {e}"));
            return;
        }
        self.run_lines_then(id, vec![f.line(&file)], move |app, out| {
            let _ = std::fs::remove_file(&file);
            let Some(WindowKind::Batch(f)) = app.state.window_mut(id).map(|w| &mut w.kind) else { return };
            let stopped = out.iter().any(|l| l == crate::linejobs::STOPPED_LINE);
            let failed = out.iter().any(|l| l.starts_with("error"));
            f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
            f.progress = if failed { 0.0 } else { 1.0 };
            f.summary = if stopped {
                "Stopped by the user.".into()
            } else if failed {
                "Batch Processing failed.".into()
            } else {
                f.log.iter().rev().find(|l| l.starts_with("Images processed")).cloned().unwrap_or_default()
            };
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn form(app: &AstroTApp) -> (u64, BatchForm) {
        let w = app.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Batch(_))).unwrap();
        let WindowKind::Batch(f) = &w.kind else { panic!("no form") };
        (w.id, (**f).clone())
    }

    /// The steps done on an image, one of them undone and done again, run on a folder with their
    /// own settings.
    #[test]
    fn the_history_of_an_image_runs_on_a_folder() {
        let dir = std::env::temp_dir().join(format!("astrot batch ui {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let img = astrot_core::Image::from_planar(8, 4, 1, (0..32).map(|i| 0.1 + i as f32 / 100.0).collect()).unwrap();
        astrot_io::save_as_shown(dir.join("one.fit"), &img, &astrot_io::SaveOptions::default()).unwrap();
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.open(&dir.join("one.fit")).unwrap();
        app.show_doc(doc);
        app.session.apply(doc, "neg", &serde_json::json!({})).unwrap();
        let (_, asinh) = app.session.engine.parse_words("asinh", &["37".to_string()]).unwrap();
        app.session.apply(doc, "asinh", &asinh).unwrap();
        app.session.undo(doc).unwrap();
        app.session.redo(doc).unwrap();
        app.session.doc_mut(doc).unwrap().history.push("Crop from Selection (ROI)".into());
        app.open_batch(Some(doc));
        let (id, f) = form(&app);
        let rows = app.batch_rows(&f.source);
        assert_eq!(rows.len(), 3);
        assert!(rows[0].refusal.is_none() && rows[1].refusal.is_none() && rows[2].refusal.is_some());
        let steps: Vec<Step> = rows.into_iter().filter_map(|r| r.step).collect();
        assert_eq!(steps[1].params["beta"], 37.0, "a step done again keeps its settings");
        if let Some(WindowKind::Batch(f)) = app.state.window_mut(id).map(|w| &mut w.kind) {
            f.folder = dir.display().to_string();
        }
        app.batch_start(id, &steps);
        let (_, f) = form(&app);
        assert!(f.summary.starts_with("Images processed: 1"), "{} {:?}", f.summary, f.log);
        let got = astrot_io::load_plan(dir.join("processed").join("one.fit")).unwrap();
        let want = &app.session.doc(doc).unwrap().image;
        assert!(got.data().iter().zip(want.data()).all(|(a, b)| (a - b).abs() < 1e-6), "the same result as on the image");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
