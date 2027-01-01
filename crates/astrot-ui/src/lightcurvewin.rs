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

//! The Light Curve window: the images of a folder, the star to measure and its comparison stars
//! chosen with a click on one of them, and the curve. The work is done by `light_curve -folder=`.

use crate::qt::QuietScroll;
use std::path::Path;

use astrot_engine::timeseries::{Role, Series, SeriesPoint, axis_step};
use egui::{Color32, Pos2, Rect, RichText, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending};
use crate::l10n::t;
use crate::qt;
use crate::seqtools::{field, progress_column, q};
use crate::state::WindowKind;

/// A star chosen on the image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    pub role: Role,
    pub x: f64,
    pub y: f64,
    /// The magnitude of a comparison star; empty: unknown.
    pub mag: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LightForm {
    pub folder: String,
    /// The image the stars are chosen on, from 1.
    pub reference: usize,
    pub picks: Vec<Pick>,
    /// Aperture, inside and outside of the sky ring; 0: from the size of the stars.
    pub radii: [f64; 3],
    pub name: String,
    pub filter: String,
    pub observer: String,
    /// What the next click chooses.
    pub tool: Role,
    /// The curve instead of the image.
    pub plot: bool,
    pub series: Option<Series>,
    pub log: Vec<String>,
}

impl Default for LightForm {
    fn default() -> Self {
        Self {
            folder: String::new(),
            reference: 1,
            picks: Vec::new(),
            radii: [0.0; 3],
            name: String::new(),
            filter: String::new(),
            observer: String::new(),
            tool: Role::Target,
            plot: false,
            series: None,
            log: Vec::new(),
        }
    }
}

const ROLES: [(Role, &str, Color32); 3] = [
    (Role::Target, "Star to measure", Color32::from_rgb(0x30, 0xe0, 0x60)),
    (Role::Comparison, "Comparison", Color32::from_rgb(0x4a, 0x9e, 0xff)),
    (Role::Check, "Check star", Color32::from_rgb(0xff, 0xd7, 0x00)),
];

fn colour(role: Role) -> Color32 {
    ROLES.iter().find(|r| r.0 == role).map_or(Color32::WHITE, |r| r.2)
}

impl LightForm {
    fn has(&self, role: Role) -> bool {
        self.picks.iter().any(|p| p.role == role)
    }

    /// The command for these settings; with `list` the one that only reads the folder.
    fn line(&self, list: bool) -> String {
        let mut line = format!("light_curve {}", q(&format!("-folder={}", self.folder.trim())));
        if self.reference > 1 {
            line += &format!(" -ref={}", self.reference);
        }
        for (key, r) in ["aperture", "inner", "outer"].iter().zip(self.radii) {
            if r > 0.0 {
                line += &format!(" -{key}={r}");
            }
        }
        if list {
            return line + " -list";
        }
        for p in &self.picks {
            let key = match p.role {
                Role::Target => "at",
                Role::Comparison => "refat",
                Role::Check => "check",
            };
            line += &format!(" -{key}={:.2},{:.2}", p.x, p.y);
            let mag = p.mag.trim().replace(',', ".");
            if p.role == Role::Comparison && !mag.is_empty() {
                line += &format!(",{mag}");
            }
        }
        if !self.has(Role::Comparison) {
            line += " -refat=auto";
        }
        if !self.observer.trim().is_empty() {
            line += &format!(" {}", q(&format!("-aavso={}", self.observer.trim())));
            if !self.name.trim().is_empty() {
                line += &format!(" {}", q(&format!("-name={}", self.name.trim())));
            }
            if !self.filter.trim().is_empty() {
                line += &format!(" {}", q(&format!("-filter={}", self.filter.trim())));
            }
        }
        line
    }

    /// The name of a star in the list and on the image: `T`, `C1`, `K`.
    fn label(&self, at: usize) -> String {
        match self.picks[at].role {
            Role::Target => "T".into(),
            Role::Check => "K".into(),
            Role::Comparison => format!("C{}", self.picks[..=at].iter().filter(|p| p.role == Role::Comparison).count()),
        }
    }

    /// A click at `(x, y)` of the image, `reach` pixels around: a chosen star is let go, another one
    /// becomes the one the tool asks for.
    fn click(&mut self, x: f64, y: f64, reach: f64) {
        let near = |a: f64, b: f64| (a - x).hypot(b - y);
        if let Some(i) = (0..self.picks.len()).find(|&i| near(self.picks[i].x, self.picks[i].y) <= reach) {
            let gone = self.picks.remove(i);
            self.tool = gone.role;
            return;
        }
        let field = self.series.as_ref().map(|s| s.field.as_slice()).unwrap_or_default();
        let star = field.iter().filter(|s| near(s.x, s.y) <= reach).min_by(|a, b| near(a.x, a.y).total_cmp(&near(b.x, b.y)));
        let (x, y) = star.map_or((x, y), |s| (s.x, s.y));
        if self.tool != Role::Comparison {
            self.picks.retain(|p| p.role != self.tool);
        }
        self.picks.push(Pick { role: self.tool, x, y, mag: String::new() });
        self.picks.sort_by_key(|p| [Role::Target, Role::Comparison, Role::Check].iter().position(|r| *r == p.role));
        if self.tool == Role::Target {
            self.tool = Role::Comparison;
        }
    }

    /// The scatter of a chosen star in the last measure, and whether the curve rests on it.
    fn told(&self, p: &Pick) -> Option<(Option<f64>, bool)> {
        let s = self.series.as_ref()?;
        s.stars.iter().find(|v| v.role == p.role && (v.x - p.x).hypot(v.y - p.y) < 4.0 + s.fwhm).map(|v| (v.scatter, v.used))
    }
}

/// What a button of the window asks for.
enum Ask {
    Browse,
    Read,
    Measure,
    Period,
}

impl AstroTApp {
    pub(crate) fn open_light_curve(&mut self) -> u64 {
        if let Some(id) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::LightCurve(_))).map(|w| w.id) {
            self.state.activate(id);
            return id;
        }
        self.state.add_window("Light Curve", WindowKind::LightCurve(Box::default()), [1180.0, 720.0])
    }

    fn light_form(&mut self, id: u64) -> Option<&mut LightForm> {
        match self.state.window_mut(id).map(|w| &mut w.kind) {
            Some(WindowKind::LightCurve(f)) => Some(f),
            _ => None,
        }
    }

    /// Reads the images of `folder` in the window `id`.
    pub(crate) fn light_folder(&mut self, id: u64, folder: &str) {
        if let Some(f) = self.light_form(id) {
            if f.folder != folder {
                *f = LightForm { folder: folder.to_string(), observer: std::mem::take(&mut f.observer), ..LightForm::default() };
            }
            self.light_run(id, true);
        }
    }

    fn light_run(&mut self, id: u64, list: bool) {
        if self.engine_busy() {
            self.session.log(crate::session::LogLevel::Warning, "Another command is running: wait for it to finish.");
            return;
        }
        let Some(f) = self.light_form(id) else { return };
        let line = f.line(list);
        f.log = vec![format!("> {line}")];
        self.session.engine.series = None;
        self.run_lines_then(id, vec![line], move |app, out| {
            let found = app.session.engine.series.take();
            let Some(f) = app.light_form(id) else { return };
            f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
            let Some(s) = found else { return };
            if !list {
                // the stars as they were found, the ones chosen by the command too
                let mags: Vec<String> = f.picks.iter().filter(|p| p.role == Role::Comparison).map(|p| p.mag.clone()).collect();
                let auto = mags.is_empty();
                let mut comps = 0;
                let picks = s.stars.iter().filter(|v| !auto || v.used).map(|v| {
                    let mag = if v.role == Role::Comparison {
                        comps += 1;
                        mags.get(comps - 1).cloned().unwrap_or_default()
                    } else {
                        String::new()
                    };
                    Pick { role: v.role, x: v.x, y: v.y, mag }
                });
                f.picks = picks.collect();
                f.picks.sort_by_key(|p| [Role::Target, Role::Comparison, Role::Check].iter().position(|r| *r == p.role));
                f.plot = true;
            }
            f.series = Some(s);
        });
    }

    fn light_dialog(&mut self, id: u64, start: &str) {
        if !self.native_dialogs || self.file_sheet.is_some() {
            return;
        }
        let start = if Path::new(start).is_dir() { start.to_string() } else { self.session.engine.cwd.display().to_string() };
        let shown = crate::filedlg::run(crate::state::BrowserMode::PickDir, t("Select Folder"), &start, "");
        self.file_dialog(
            shown,
            Box::new(move |app, chosen| {
                if let Some(path) = chosen.into_iter().next() {
                    app.light_folder(id, &path);
                }
            }),
        );
    }

    pub(crate) fn light_curve_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(mut f) = self.light_form(id).map(|f| f.clone()) else { return };
        qt::style(ui);
        let running = self.runs_for(id);
        let mut ask = None;
        let right = 460.0f32;
        let all = ui.available_rect_before_wrap();
        let gap = ui.spacing().item_spacing.x + 4.0;
        let split = (all.right() - right).max(all.left() + 300.0);
        let left = Rect::from_min_max(all.min, Pos2::new(split - gap, all.bottom()));
        let side = Rect::from_min_max(Pos2::new(split, all.top()), all.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| self.light_view(ui, id, &mut f, running));
        ui.scope_builder(egui::UiBuilder::new().max_rect(side), |ui| ask = self.light_side(ui, id, &mut f, running));
        ui.advance_cursor_after_rect(all);
        let start = f.folder.clone();
        if let Some(now) = self.light_form(id) {
            *now = f;
        }
        match ask {
            Some(Ask::Browse) => self.light_dialog(id, &start),
            Some(Ask::Read) => self.light_run(id, true),
            Some(Ask::Measure) => self.light_run(id, false),
            Some(Ask::Period) => {
                let csv = self
                    .light_form(id)
                    .and_then(|f| f.series.as_ref()?.written.iter().find(|p| p.extension().is_some_and(|x| x == "csv")).cloned());
                self.open_period(csv);
            }
            None => {}
        }
    }

    /// The image with its stars, or the curve.
    fn light_view(&mut self, ui: &mut egui::Ui, id: u64, f: &mut LightForm, running: bool) {
        qt::row(ui, |ui| {
            let measured = f.series.as_ref().is_some_and(|s| !s.points.is_empty());
            f.plot &= measured;
            for (plot, text) in [(false, "Image"), (true, "Curve")] {
                let r = ui.add_enabled(measured || !plot, egui::Button::selectable(f.plot == plot, t(text)));
                self.note_rect(&format!("window.{id}.view.{plot}"), r.rect);
                if r.clicked() {
                    f.plot = plot;
                }
            }
            if !f.plot {
                ui.separator();
                qt::label(ui, "Click to choose:");
                for (role, text, colour) in ROLES {
                    let text = RichText::new(t(text)).color(if f.tool == role { Color32::WHITE } else { colour });
                    let r = ui.add_enabled(f.series.is_some() && !running, egui::Button::selectable(f.tool == role, text));
                    self.note_rect(&format!("window.{id}.role.{role:?}"), r.rect);
                    if r.clicked() {
                        f.tool = role;
                    }
                }
            }
        });
        let bar = qt::ROW_H + ui.spacing().item_spacing.y;
        let room = Vec2::new(ui.available_width(), ui.available_height() - if f.plot { 0.0 } else { bar });
        let (area, resp) = ui.allocate_exact_size(room.max(Vec2::splat(120.0)), egui::Sense::click_and_drag());
        self.note_rect(&format!("window.{id}.canvas"), area);
        let Some(s) = f.series.clone() else {
            ui.painter().rect_filled(area, 4.0, qt::BASE);
            let text = "Choose the folder with the images of the night, or drag it here: calibrated, all of the same field, registered or not. Then click the star to measure and some comparison stars; without them, they are chosen by themselves.";
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink(12.0)));
            inside.add(egui::Label::new(t(text)).wrap());
            return;
        };
        if f.plot {
            draw_curve(ui, area, &resp, &s);
            return;
        }
        ui.painter().rect_filled(area, 0.0, Color32::BLACK);
        let path = s.files.get(s.reference).map(|p| p.display().to_string()).unwrap_or_default();
        let slot = id ^ (1u64 << 57);
        if self.aux_textures.get(&slot).is_none_or(|t| t.key != path) {
            let image = astrot_io::load(&path).ok();
            let options =
                astrot_stretch::display::DisplayOptions { linked: false, max_width: 2048, max_height: 2048, ..Default::default() };
            self.store_aux_texture_with(ui, slot, path, image.as_ref(), &options);
        }
        let size = Vec2::new(s.size.0 as f32, s.size.1 as f32);
        let fit = (area.width() / size.x).min(area.height() / size.y);
        let pan = resp.drag_delta();
        let (zoom, shift) = crate::viewzoom::canvas_view(ui, id, &resp, size, fit, (fit, 8.0), pan, true);
        let image = Rect::from_center_size(area.center() + shift, size * zoom);
        let painter = ui.painter_at(area);
        if let Some(tex) = self.aux_textures.get(&slot) {
            painter.image(tex.tex.id(), image, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        let at = |x: f64, y: f64| image.min + Vec2::new(x as f32, y as f32) * zoom;
        let [ap, inner, outer] = s.radii.map(|r| r as f32 * zoom);
        for (i, p) in f.picks.iter().enumerate() {
            let (c, colour) = (at(p.x, p.y), colour(p.role));
            painter.circle_stroke(c, ap.max(5.0), Stroke::new(1.5, colour));
            if inner > 9.0 {
                painter.circle_stroke(c, inner, Stroke::new(1.0, colour.gamma_multiply(0.6)));
                painter.circle_stroke(c, outer, Stroke::new(1.0, colour.gamma_multiply(0.6)));
            }
            let beside = c + Vec2::new(if inner > 9.0 { outer } else { ap.max(5.0) } + 4.0, 0.0);
            painter.text(beside, egui::Align2::LEFT_CENTER, f.label(i), egui::FontId::proportional(crate::theme::TEXT), colour);
        }
        if !running && let Some(pos) = resp.hover_pos() {
            let p = (pos - image.min) / zoom;
            let reach = f64::from(12.0 / zoom).max(1.5 * s.fwhm);
            let (x, y) = (f64::from(p.x), f64::from(p.y));
            let near = |v: &&astrot_engine::timeseries::FieldStar| (v.x - x).hypot(v.y - y);
            // the star a click would take
            if let Some(v) = s.field.iter().filter(|v| near(v) <= reach).min_by(|a, b| near(a).total_cmp(&near(b))) {
                let c = if v.saturated { qt::HIGHLIGHT } else { colour(f.tool) };
                painter.circle_stroke(at(v.x, v.y), ap.max(5.0) + 3.0, Stroke::new(1.0, c));
                if v.saturated {
                    resp.clone().on_hover_text_at_pointer(t("This star is saturated: it cannot be measured"));
                }
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            if resp.clicked() && x >= 0.0 && y >= 0.0 && x < s.size.0 as f64 && y < s.size.1 as f64 {
                f.click(x, y, reach);
            }
        }
        crate::viewzoom::canvas_bar(ui, id);
    }

    /// The settings, the stars, the progress and the buttons.
    fn light_side(&mut self, ui: &mut egui::Ui, id: u64, f: &mut LightForm, running: bool) -> Option<Ask> {
        let mut ask = None;
        ui.add_enabled_ui(!running, |ui| {
            let labels = ["Images in:", "Chosen on:", "Aperture:", "Sky ring:", "Name:", "Filter:", "Observer code:"];
            let w = labels.iter().map(|l| qt::text_width(ui, t(l))).fold(0.0, f32::max).ceil() + 8.0;
            qt::group(ui, "Images", |ui| {
                field(ui, w, "Images in:", |ui| {
                    let room = ui.available_width() - qt::button_width(ui, t("Browse..."));
                    let tip = "Folder with the images of the same field, calibrated; they need not be registered";
                    let r = ui.add(egui::TextEdit::singleline(&mut f.folder).desired_width(room)).on_hover_text(t(tip));
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        ask = Some(Ask::Read);
                    }
                    let r = ui.button(t("Browse..."));
                    self.note_rect(&format!("window.{id}.browse"), r.rect);
                    if r.clicked() {
                        ask = Some(Ask::Browse);
                    }
                });
                field(ui, w, "Chosen on:", |ui| {
                    let count = f.series.as_ref().map_or(1, |s| s.files.len());
                    let mut n = f.reference as f64;
                    let r = qt::spin(ui, &mut n, 1.0, count.max(1) as f64, 0, 1.0, 80.0);
                    r.on_hover_text(t("The image shown, where the stars are chosen: the others are matched to it"));
                    f.reference = n as usize;
                    let shown = f.series.as_ref().map_or(1, |s| s.reference + 1);
                    if f.series.is_some() && shown != f.reference {
                        if ui.button(t("Show")).clicked() {
                            // the places are the ones of the other image
                            f.picks.clear();
                            f.tool = Role::Target;
                            ask = Some(Ask::Read);
                        }
                    } else if let Some(p) = f.series.as_ref().and_then(|s| s.files.get(s.reference)) {
                        qt::name_label(ui, &p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                    }
                });
            });
            qt::group(ui, "Stars", |ui| self.light_stars(ui, id, f));
            qt::group(ui, "Measure", |ui| {
                let own = f.series.as_ref().map(|s| s.radii);
                let mut spin = |ui: &mut egui::Ui, k: usize, tip: &str| {
                    let r = qt::spin_suffix(ui, &mut f.radii[k], (0.0, 200.0, 1, 0.5), 96.0, " px");
                    r.on_hover_text(t(tip));
                };
                field(ui, w, "Aperture:", |ui| {
                    spin(ui, 0, "Radius of the circle the light of a star is summed in; 0 takes it from the size of the stars");
                    if let Some([a, i, o]) = own {
                        qt::name_label(ui, &format!("{} {a:.1} / {i:.1} / {o:.1}", t("In use:")));
                    }
                });
                field(ui, w, "Sky ring:", |ui| {
                    spin(ui, 1, "Inside of the ring the sky around a star is measured in; 0 takes it from the size of the stars");
                    spin(ui, 2, "Outside of the ring the sky around a star is measured in; 0 takes it from the size of the stars");
                });
            });
            qt::group(ui, "AAVSO Report", |ui| {
                for (label, value, hint) in [
                    ("Observer code:", &mut f.observer, "Empty: no report"),
                    ("Name:", &mut f.name, "Name of the star in the VSX catalogue"),
                    ("Filter:", &mut f.filter, "From the images; or V, CV, TG..."),
                ] {
                    field(ui, w, label, |ui| {
                        ui.add(egui::TextEdit::singleline(value).hint_text(t(hint)).desired_width(ui.available_width()));
                    });
                }
            });
        });
        let bar = self.run_bar(id, if f.series.as_ref().is_some_and(|s| !s.points.is_empty()) { 1.0 } else { 0.0 });
        progress_column(
            ui,
            ("light", id),
            &f.log,
            |ui| {
                ui.add(bar);
            },
            |ui| {
                let read = f.series.is_some();
                let mut act = |text: &str, main: bool, on: bool, key: &str, what: Ask| {
                    let mut button = egui::Button::new(RichText::new(t(text)).color(Color32::WHITE)).min_size(egui::vec2(120.0, 0.0));
                    if main {
                        button = button.fill(qt::HIGHLIGHT);
                    }
                    let r = ui.add_enabled(on && !running, button);
                    self.note_rect(&format!("window.{id}.{key}"), r.rect);
                    if r.clicked() {
                        ask = Some(what);
                    }
                };
                act("Measure", read, read && f.has(Role::Target), "measure", Ask::Measure);
                let measured = f.series.as_ref().is_some_and(|s| !s.points.is_empty());
                if measured {
                    act("Find the Period", false, true, "period", Ask::Period);
                }
                act("Read the Folder", !read, !f.folder.trim().is_empty(), "read", Ask::Read);
                if running {
                    self.stop_button(ui, &format!("window.{id}.stop"));
                } else if ui.button(t("Close")).clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            },
        );
        ask
    }

    /// The stars chosen, each with its magnitude or its scatter.
    fn light_stars(&mut self, ui: &mut egui::Ui, id: u64, f: &mut LightForm) {
        const ROWS: f32 = 5.0;
        let row = qt::ROW_H + ui.spacing().item_spacing.y;
        let mut gone = None;
        egui::ScrollArea::vertical()
            .id_salt(("light.stars", id))
            .max_height(ROWS * row)
            .min_scrolled_height(ROWS * row)
            .auto_shrink([false, false])
            .aside(ui, |ui| {
                if f.picks.is_empty() {
                    qt::note(ui, "Click the stars on the image; a second click lets a star go.");
                }
                for i in 0..f.picks.len() {
                    let (label, told) = (f.label(i), f.told(&f.picks[i]));
                    let p = &mut f.picks[i];
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(28.0, qt::ROW_H), egui::Sense::hover());
                        let font = egui::FontId::proportional(crate::theme::TEXT);
                        ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, label, font, colour(p.role));
                        let place = format!("{:.1}, {:.1}", p.x, p.y);
                        ui.add_sized([110.0, qt::ROW_H], egui::Label::new(place));
                        if p.role == Role::Comparison {
                            let edit = egui::TextEdit::singleline(&mut p.mag).hint_text(t("Magnitude"));
                            let r = ui.add_sized([112.0, qt::ROW_H], edit);
                            r.on_hover_text(t(
                                "Known magnitude of this star, to give the curve in magnitudes; empty: only the difference is measured",
                            ));
                        } else {
                            ui.add_space(90.0 + ui.spacing().item_spacing.x);
                        }
                        let r = ui.button("\u{d7}").on_hover_text(t("Let this star go"));
                        self.note_rect(&format!("window.{id}.star.{i}"), r.rect);
                        if r.clicked() {
                            gone = Some(i);
                        }
                        match told {
                            Some((Some(v), true)) if p.role != Role::Target => {
                                ui.label(format!("\u{b1}{v:.4}")).on_hover_text(t("Scatter of this star over the images, in magnitudes"));
                            }
                            Some((_, false)) if p.role == Role::Comparison && f.series.as_ref().is_some_and(|s| !s.points.is_empty()) => {
                                ui.label(RichText::new(t("not used")).color(qt::HIGHLIGHT));
                            }
                            _ => {}
                        }
                    });
                }
            });
        if let Some(i) = gone {
            f.tool = f.picks.remove(i).role;
        }
    }
}

/// The curve in `area`: the magnitude grows downwards, the time is in fractions of the first day.
fn draw_curve(ui: &egui::Ui, area: Rect, resp: &egui::Response, s: &Series) {
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 4.0, qt::BASE);
    let (Some(first), Some(last)) = (s.points.first(), s.points.last()) else { return };
    let plot = Rect::from_min_max(area.min + Vec2::new(70.0, 38.0), area.max - Vec2::new(16.0, 46.0));
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for (m, e) in s.points.iter().flat_map(|p| [Some((p.mag, p.err)), p.check.map(|c| (c, 0.0))]).flatten() {
        (lo, hi) = (lo.min(m - e), hi.max(m + e));
    }
    let pad = ((hi - lo) * 0.05).max(0.001);
    (lo, hi) = (lo - pad, hi + pad);
    let span = (last.jd - first.jd).max(1e-6);
    let x_of = |d: f64| plot.left() + (0.02 + 0.96 * (d - first.jd) / span) as f32 * plot.width();
    let y_of = |m: f64| plot.top() + ((m - lo) / (hi - lo)) as f32 * plot.height();
    let (grid, ink) = (Stroke::new(1.0, Color32::from_gray(60)), Color32::from_gray(200));
    let font = egui::FontId::proportional(crate::theme::TEXT);
    let (step, decimals) = axis_step(hi - lo, f64::from(plot.height() / 60.0).max(2.0));
    let mut m = (lo / step).ceil() * step;
    while m <= hi {
        let y = y_of(m);
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], grid);
        let text = format!("{:.decimals$}", if m.abs() < step * 1e-6 { 0.0 } else { m });
        painter.text(Pos2::new(plot.left() - 6.0, y), egui::Align2::RIGHT_CENTER, text, font.clone(), ink);
        m += step;
    }
    let day = first.jd.floor();
    let (step, decimals) = axis_step(span, f64::from(plot.width() / 100.0).max(2.0));
    let mut d = ((first.jd - day) / step).ceil() * step;
    while d <= last.jd - day {
        let x = x_of(day + d);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], grid);
        painter.text(Pos2::new(x, plot.bottom() + 5.0), egui::Align2::CENTER_TOP, format!("{d:.decimals$}"), font.clone(), ink);
        d += step;
    }
    painter.rect_stroke(plot, 0.0, Stroke::new(1.0, Color32::from_gray(110)), egui::StrokeKind::Inside);
    let below = Pos2::new(plot.center().x, area.bottom() - 6.0);
    painter.text(below, egui::Align2::CENTER_BOTTOM, format!("JD - {day:.0}"), font.clone(), ink);
    let title = t(if s.calibrated { "Magnitude" } else { "Difference in magnitude from the comparison stars" });
    painter.text(area.min + Vec2::new(10.0, 9.0), egui::Align2::LEFT_TOP, title, font.clone(), ink);
    let (star, check) = (colour(Role::Target), colour(Role::Check));
    let mut x = area.right() - 14.0;
    let legend = [("Check star", check, s.points.iter().any(|p| p.check.is_some())), ("Star to measure", star, true)];
    for (text, c, _) in legend.into_iter().filter(|l| l.2) {
        let r = painter.text(Pos2::new(x, area.top() + 9.0), egui::Align2::RIGHT_TOP, t(text), font.clone(), ink);
        painter.circle_filled(Pos2::new(r.left() - 9.0, r.center().y), 4.0, c);
        x = r.left() - 28.0;
    }
    for p in &s.points {
        let x = x_of(p.jd);
        if let Some(c) = p.check {
            painter.circle_filled(Pos2::new(x, y_of(c)), 2.5, check.gamma_multiply(0.8));
        }
        painter.line_segment(
            [Pos2::new(x, y_of(p.mag - p.err)), Pos2::new(x, y_of(p.mag + p.err))],
            Stroke::new(1.0, star.gamma_multiply(0.6)),
        );
        painter.circle_filled(Pos2::new(x, y_of(p.mag)), 3.5, star);
    }
    if let Some(at) = resp.hover_pos() {
        let far = |p: &SeriesPoint| (x_of(p.jd) - at.x).hypot(y_of(p.mag) - at.y);
        if let Some(p) = s.points.iter().min_by(|a, b| far(a).total_cmp(&far(b))).filter(|p| far(p) < 14.0) {
            painter.circle_stroke(Pos2::new(x_of(p.jd), y_of(p.mag)), 6.0, Stroke::new(1.5, Color32::WHITE));
            let mut text = format!("{}\nJD {:.5}\n{:.4} \u{b1} {:.4}\nFWHM {:.2}", p.file, p.jd, p.mag, p.err, p.fwhm);
            if let Some(a) = p.airmass {
                text += &format!("\n{} {a:.3}", t("Airmass:"));
            }
            resp.clone().on_hover_text_at_pointer(text);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::{CardValue, Image};

    /// Four small images of the same field, each moved a little; the star in the middle fades.
    fn night(dir: &Path) {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        let (w, h) = (200usize, 160usize);
        let stars: Vec<(f64, f64, f64)> = (0..20)
            .map(|k| (30.0 + f64::from(k % 5) * 34.0 + f64::from(k * 7 % 5), 26.0 + f64::from(k / 5) * 34.0 + f64::from(k * 3 % 7), 0.3))
            .collect();
        for k in 0..4usize {
            let mut data: Vec<f32> = (0..w * h).map(|i| 0.05 + ((i * 7919 + k * 31) % 101) as f32 * 1e-5).collect();
            for (n, (x, y, a)) in stars.iter().enumerate() {
                let (x, y) = (x + 0.7 * k as f64, y + 0.4 * k as f64);
                let a = if n == 7 { a * (1.0 - 0.05 * k as f64) } else { *a * (0.6 + 0.03 * n as f64) };
                for row in (y as usize - 8)..(y as usize + 9) {
                    for col in (x as usize - 8)..(x as usize + 9) {
                        let d = (col as f64 + 0.5 - x).powi(2) + (row as f64 + 0.5 - y).powi(2);
                        data[row * w + col] += (a * (-d / 4.0).exp()) as f32;
                    }
                }
            }
            let mut img = Image::from_planar(w, h, 1, data).unwrap();
            img.meta.set("DATE-OBS", CardValue::Str(format!("2026-12-30T21:{:02}:00", 5 * k)), "");
            img.meta.set("EXPTIME", CardValue::Real(60.0), "");
            astrot_io::save_as_shown(dir.join(format!("star_{k}.fit")), &img, &astrot_io::SaveOptions::default()).unwrap();
        }
    }

    #[test]
    fn a_click_on_a_star_gives_its_curve() {
        let dir = std::env::temp_dir().join(format!("astrot_light_{}", std::process::id()));
        night(&dir);
        let mut app = AstroTApp::new();
        let id = app.open_light_curve();
        app.light_folder(id, &dir.display().to_string());
        let f = app.light_form(id).unwrap();
        let s = f.series.clone().unwrap();
        assert_eq!(s.files.len(), 4, "{:?}", f.log);
        // the star that fades, clicked a little beside; the last row of the file is the top one
        let star = (30.0 + 2.0 * 34.0 + 4.0, 160.0 - (26.0 + 34.0));
        f.click(star.0 + 2.0, star.1 - 1.0, 5.0);
        assert!((f.picks[0].x - star.0).abs() < 0.3 && (f.picks[0].y - star.1).abs() < 0.3, "{:?}", f.picks);
        assert_eq!(f.tool, Role::Comparison);
        assert!(f.line(false).ends_with("-refat=auto"));
        // a second click lets it go
        f.click(star.0, star.1, 5.0);
        assert!(f.picks.is_empty() && f.tool == Role::Target);
        f.click(star.0, star.1, 5.0);
        app.light_run(id, false);
        let f = app.light_form(id).unwrap();
        let s = f.series.clone().unwrap();
        assert_eq!(s.points.len(), 4, "{:?}", f.log);
        assert!(f.plot && f.picks.iter().filter(|p| p.role == Role::Comparison).count() >= 3, "the stars chosen are shown");
        assert!((s.points[3].mag - s.points[0].mag - 0.176).abs() < 0.01, "{:?}", s.points);
        // a magnitude calibrates the curve, and the report asks for its words
        f.picks[1].mag = "10,5".into();
        (f.observer, f.name) = ("ABC".into(), "SS Cyg".into());
        let line = f.line(false);
        assert!(line.contains(",10.5 ") && line.contains("\"-name=SS Cyg\"") && !line.contains("auto"), "{line}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
