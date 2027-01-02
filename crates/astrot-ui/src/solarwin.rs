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

//! The Asteroids and Comets window: the objects of the solar system that are in the active image,
//! drawn over it and listed. The work is done by `solar_objects`.

use astrot_engine::solar_objects::{KINDS, SolarObject, csv};
use egui::{RichText, Vec2};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending};
use crate::l10n::t;
use crate::qt;
use crate::seqtools::{field, progress_column};
use crate::state::WindowKind;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolarForm {
    /// The image the list is of.
    pub doc: Option<u64>,
    /// The faintest magnitude.
    pub limit: f64,
    pub obscode: String,
    /// Added to the time of the image.
    pub hours: f64,
    pub found: Option<Vec<SolarObject>>,
    pub log: Vec<String>,
}

impl Default for SolarForm {
    fn default() -> Self {
        Self { doc: None, limit: 20.0, obscode: String::new(), hours: 0.0, found: None, log: Vec::new() }
    }
}

impl SolarForm {
    fn line(&self) -> String {
        let mut line = format!("solar_objects -limit={}", self.limit);
        if !self.obscode.trim().is_empty() {
            line += &format!(" -obscode={}", self.obscode.trim());
        }
        if self.hours != 0.0 {
            line += &format!(" -hours={}", self.hours);
        }
        line
    }
}

/// The direction of a motion as a point of the compass.
pub(crate) fn compass(degrees: f64) -> &'static str {
    ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][((degrees / 45.0).round() as usize) % 8]
}

enum Ask {
    Find,
    Clear,
    Save,
}

impl AstroTApp {
    pub(crate) fn open_solar(&mut self) -> u64 {
        if let Some(id) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Solar(_))).map(|w| w.id) {
            self.state.activate(id);
            return id;
        }
        self.state.add_window("Asteroids and Comets", WindowKind::Solar(Box::default()), [620.0, 600.0])
    }

    fn solar_form(&mut self, id: u64) -> Option<&mut SolarForm> {
        match self.state.window_mut(id).map(|w| &mut w.kind) {
            Some(WindowKind::Solar(f)) => Some(f),
            _ => None,
        }
    }

    fn solar_run(&mut self, id: u64) {
        let Some(doc) = self.state.active_doc() else { return };
        if self.engine_busy() {
            self.session.log(crate::session::LogLevel::Warning, "Another command is running: wait for it to finish.");
            return;
        }
        // the objects drawn over another image do not belong here
        if self.annotation_doc != Some(doc) {
            self.session.engine.catalog_objects.clear();
            self.session.engine.annotations.clear();
        }
        self.session.engine.solar = None;
        let Some(f) = self.solar_form(id) else { return };
        let line = f.line();
        f.log = vec![format!("> {line}")];
        f.found = None;
        self.run_line_on(id, doc, line, move |app, out| {
            let found = app.session.engine.solar.take();
            if found.is_some() {
                app.annotation_doc = Some(doc);
            }
            let Some(f) = app.solar_form(id) else { return };
            f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
            f.doc = Some(doc);
            f.found = found;
        });
    }

    fn solar_save(&mut self, id: u64) {
        let Some(f) = self.solar_form(id) else { return };
        let (Some(list), doc) = (f.found.clone(), f.doc) else { return };
        if !self.native_dialogs || self.file_sheet.is_some() {
            return;
        }
        let name = doc.and_then(|d| self.session.doc(d)).map(|d| d.title.clone()).unwrap_or_default();
        let stem = std::path::Path::new(&name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "image".into());
        let start = self.session.engine.cwd.display().to_string();
        let shown = crate::filedlg::run(crate::state::BrowserMode::PickSave, t("Save File"), &start, &format!("{stem}_asteroids.csv"));
        self.file_dialog(
            shown,
            Box::new(move |app, chosen| {
                let Some(path) = chosen.into_iter().next() else { return };
                let told = match astrot_core::textfile::write(std::path::Path::new(&path), &csv(&list)) {
                    Ok(()) => format!("{path} has been saved."),
                    Err(e) => format!("{path}: {e}"),
                };
                if let Some(f) = app.solar_form(id) {
                    f.log.push(told);
                }
            }),
        );
    }

    pub(crate) fn solar_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(mut f) = self.solar_form(id).map(|f| f.clone()) else { return };
        qt::style(ui);
        let running = self.runs_for(id);
        let active = self.state.active_doc();
        let title = active.and_then(|d| self.session.doc(d)).map(|d| d.title.clone());
        let mut ask = None;
        ui.add_enabled_ui(!running, |ui| {
            let labels = ["Image:", "Magnitude limit:", "Observatory code:", "Time correction:"];
            let w = labels.iter().map(|l| qt::text_width(ui, t(l))).fold(0.0, f32::max).ceil() + 8.0;
            qt::group(ui, "Image", |ui| {
                field(ui, w, "Image:", |ui| {
                    qt::name_label(ui, title.as_deref().unwrap_or(t("No Image")));
                });
                field(ui, w, "Magnitude limit:", |ui| {
                    qt::value_slider(ui, &mut f.limit, (8.0, 24.0, 1, 0.5), "");
                });
                field(ui, w, "Observatory code:", |ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut f.obscode).hint_text(t("Empty: center of the Earth")).desired_width(200.0));
                    r.on_hover_text(t("Code of your observatory at the Minor Planet Center: the nearest asteroids are seen in another place from the surface of the Earth"));
                });
                field(ui, w, "Time correction:", |ui| {
                    let r = qt::spin_suffix(ui, &mut f.hours, (-24.0, 24.0, 2, 1.0), 110.0, " h");
                    r.on_hover_text(t("Hours added to the time in the image, when the camera wrote the local time instead of the universal one"));
                });
            });
        });
        let stale = f.doc.is_some() && f.doc != active;
        let height = (ui.available_height() - 240.0).max(110.0);
        qt::group(ui, "Objects in the Image", |ui| {
            egui::ScrollArea::both().id_salt(("solar.list", id)).max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show(ui, |ui| {
                match &f.found {
                    None => qt::note(ui, "Finds the asteroids, the comets and the planets that were in the image when it was taken, and draws them over it with their magnitude. The image must be plate solved and have its date."),
                    Some(v) if v.is_empty() => qt::note(ui, "No asteroid or comet as bright as this in the image."),
                    Some(v) => {
                        egui::Grid::new(("solar.grid", id)).num_columns(5).spacing(Vec2::new(18.0, 4.0)).striped(true).show(ui, |ui| {
                            for h in ["Name", "Type", "Magnitude", "Motion", "Distance"] {
                                ui.label(RichText::new(t(h)).strong());
                            }
                            ui.end_row();
                            for o in v {
                                ui.label(RichText::new(&o.name).color(crate::catalog_overlay::colour(&o.kind)));
                                ui.label(t(&o.kind));
                                ui.label(o.mag.map_or_else(|| "-".to_string(), |m| format!("{m:.1}")));
                                ui.label(format!("{:.1}\"/h {}", o.motion, compass(o.direction)));
                                ui.label(if o.distance > 0.0 { format!("{:.2} {}", o.distance, t("au")) } else { "-".to_string() });
                                ui.end_row();
                            }
                        });
                    }
                }
            });
            if stale {
                ui.label(RichText::new(t("The list is of another image: press Find again.")).color(qt::HIGHLIGHT));
            }
        });
        let bar = self.run_bar(id, if f.found.is_some() { 1.0 } else { 0.0 });
        progress_column(
            ui,
            ("solar", id),
            &f.log,
            |ui| {
                ui.add(bar);
            },
            |ui| {
                let mut act = |text: &str, main: bool, on: bool, key: &str, what: Ask| {
                    let mut button = egui::Button::new(RichText::new(t(text)).color(egui::Color32::WHITE)).min_size(egui::vec2(110.0, 0.0));
                    if main {
                        button = button.fill(qt::HIGHLIGHT);
                    }
                    let r = ui.add_enabled(on && !running, button);
                    self.note_rect(&format!("window.{id}.{key}"), r.rect);
                    if r.clicked() {
                        ask = Some(what);
                    }
                };
                let some = f.found.as_ref().is_some_and(|v| !v.is_empty());
                act("Find", true, active.is_some(), "find", Ask::Find);
                act("Save List...", false, some, "save", Ask::Save);
                act("Hide Them", false, some, "clear", Ask::Clear);
                if running {
                    self.stop_button(ui, &format!("window.{id}.stop"));
                } else if ui.button(t("Close")).clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            },
        );
        if let Some(now) = self.solar_form(id) {
            *now = f;
        }
        match ask {
            Some(Ask::Find) => self.solar_run(id),
            Some(Ask::Save) => self.solar_save(id),
            Some(Ask::Clear) => {
                self.session.engine.catalog_objects.retain(|o| !KINDS.contains(&o.kind.as_str()));
                if let Some(f) = self.solar_form(id) {
                    f.found = None;
                }
            }
            None => {}
        }
    }
}
