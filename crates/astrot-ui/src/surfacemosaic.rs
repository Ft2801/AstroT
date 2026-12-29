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

//! The Lunar & Solar Mosaic window: the panels of the Moon or of the Sun, open images or files,
//! joined from the details of the surface. The preview is the whole mosaic made from reduced
//! panels; Create Mosaic runs `surface_mosaic` on the full ones.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use astrot_core::Image;
use astrot_ops::surface::{Layout, SurfaceOptions, align, compose, reduced_panel};
use egui::{Color32, Rect, RichText, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending, ViewTex};
use crate::l10n::t;
use crate::qt;
use crate::session::LogLevel;
use crate::state::WindowKind;

/// The long side of the panels the preview is made from.
const SIDE: f64 = 1000.0;

/// One panel of the list: an open image or a file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PanelRow {
    pub doc: Option<u64>,
    pub path: String,
    pub on: bool,
}

/// What the Lunar & Solar Mosaic window holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurfaceForm {
    pub rows: Vec<PanelRow>,
    /// The selected row.
    pub row: Option<usize>,
    /// The row of the reference; none: the one with the most neighbours.
    pub reference: Option<usize>,
    pub options: SurfaceOptions,
    /// Draws the border of each panel over the preview.
    pub borders: bool,
    /// The mosaics made so far, which are no panels.
    pub made: Vec<u64>,
}

impl Default for SurfaceForm {
    fn default() -> Self {
        Self { rows: Vec::new(), row: None, reference: None, options: SurfaceOptions::default(), borders: true, made: Vec::new() }
    }
}

impl SurfaceForm {
    /// The rows ticked, by their place in the list.
    fn used(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|i| self.rows[*i].on).collect()
    }

    /// The options for the ticked rows alone.
    fn asked(&self) -> SurfaceOptions {
        let used = self.used();
        SurfaceOptions { reference: self.reference.and_then(|r| used.iter().position(|u| *u == r)), ..self.options.clone() }
    }

    fn remove(&mut self, row: usize) {
        self.rows.remove(row);
        self.reference = match self.reference {
            Some(r) if r == row => None,
            Some(r) if r > row => Some(r - 1),
            other => other,
        };
        self.row = None;
    }
}

/// A panel reduced for the preview.
#[derive(Clone)]
struct Small {
    key: String,
    image: Arc<Image>,
    /// The size of the panel over that of the copy.
    unit: f64,
}

/// A preview, with what it was made from.
struct Made {
    key: String,
    size: [usize; 2],
    rgba: Vec<u8>,
    corners: Vec<Option<[(f64, f64); 4]>>,
    reference: usize,
    points: usize,
    error: f64,
    /// The pixels of the mosaic for one of the preview.
    unit: f64,
    panels: Vec<Small>,
    layout: (String, Layout),
}

/// The state of the window outside its form.
#[derive(Default)]
pub(crate) struct SurfaceRun {
    made: Option<Made>,
    job: Option<(String, Receiver<Result<Made, String>>)>,
    /// What gave an error, not tried again until something changes, and the error.
    failed: Option<(String, String)>,
}

impl std::fmt::Debug for SurfaceRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SurfaceRun").field("made", &self.made.as_ref().map(|m| &m.key)).field("failed", &self.failed).finish()
    }
}

/// Where the pixels of a panel come from.
enum Origin {
    Open(Image),
    File(std::path::PathBuf),
}

/// The preview of `panels`; the reduced copies and the places of an earlier one are used again.
fn make(
    key: String,
    panels: Vec<(String, Origin)>,
    o: &SurfaceOptions,
    old: &[Small],
    placed: Option<(String, Layout)>,
) -> Result<Made, String> {
    let text = |e: astrot_core::Error| e.to_string();
    let mut small = Vec::with_capacity(panels.len());
    for (key, origin) in panels {
        if let Some(s) = old.iter().find(|s| s.key == key) {
            small.push(s.clone());
            continue;
        }
        let img = match origin {
            Origin::Open(mut img) => {
                astrot_engine::upright(&mut img);
                img
            }
            Origin::File(path) => astrot_engine::surface_panel(&path).map_err(text)?,
        };
        let k = (SIDE / img.width().max(img.height()) as f64).min(1.0);
        small.push(Small { key, image: Arc::new(reduced_panel(&img, k).map_err(text)?), unit: 1.0 / k });
    }
    // the panels keep their sizes against one another
    let unit = small.iter().map(|s| s.unit).fold(1.0, f64::max);
    let images = small.iter().map(|s| reduced_panel(&s.image, s.unit / unit).map_err(text)).collect::<Result<Vec<_>, _>>()?;
    let reduced = |v: usize| (v as f64 / unit).round() as usize;
    let o = SurfaceOptions { trim: reduced(o.trim), blend: reduced(o.blend), ..o.clone() };
    let names: Vec<&str> = small.iter().map(|s| s.key.as_str()).collect();
    let place = format!("{names:?} {:?} {} {} {}", o.reference, o.trim, o.light, o.local);
    let layout = match placed {
        Some(p) if p.0 == place => p.1,
        _ => align(&images, &o, &|_| ()).map_err(text)?,
    };
    let mut m = compose(&images, &layout, &o, &|_| ()).map_err(text)?;
    // seen as the image windows show it, the last row on top
    astrot_io::flip_rows(&mut m.image);
    let drawn = astrot_stretch::display::render_identity(&m.image, 0, 0);
    let last = drawn.height as f64;
    let corners = m.corners.into_iter().map(|c| c.map(|c| c.map(|p| (p.0 + 0.5, last - 0.5 - p.1)))).collect();
    Ok(Made {
        key,
        size: [drawn.width, drawn.height],
        rgba: drawn.rgba,
        corners,
        reference: layout.reference,
        points: layout.points,
        error: layout.error * unit,
        unit,
        panels: small,
        layout: (place, layout),
    })
}

impl AstroTApp {
    pub(crate) fn open_surface(&mut self) -> u64 {
        if let Some(id) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::SurfaceMosaic(_))).map(|w| w.id) {
            self.state.activate(id);
            return id;
        }
        self.state.add_window("Lunar & Solar Mosaic", WindowKind::SurfaceMosaic(Box::default()), [1180.0, 700.0])
    }

    fn surface_form(&mut self, id: u64) -> Option<&mut SurfaceForm> {
        match self.state.window_mut(id).map(|w| &mut w.kind) {
            Some(WindowKind::SurfaceMosaic(f)) => Some(f),
            _ => None,
        }
    }

    /// The open images follow the workspace: a closed one leaves, a new one joins.
    fn surface_docs(&self, f: &mut SurfaceForm) {
        while let Some(i) = f.rows.iter().position(|r| r.doc.is_some_and(|d| self.session.doc(d).is_none())) {
            f.remove(i);
        }
        for d in &self.session.docs {
            if !f.rows.iter().any(|r| r.doc == Some(d.id)) {
                f.rows.push(PanelRow { doc: Some(d.id), path: String::new(), on: !f.made.contains(&d.id) });
            }
        }
    }

    fn surface_name(&self, row: &PanelRow) -> String {
        match row.doc {
            Some(d) => self.session.doc(d).map(|d| d.title.trim_end_matches('*').to_string()).unwrap_or_default(),
            None => Path::new(&row.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        }
    }

    fn row_key(&self, row: &PanelRow) -> String {
        match row.doc.and_then(|d| self.session.doc(d)) {
            Some(d) => format!("{}:{}", d.id, d.revision),
            None => row.path.clone(),
        }
    }

    fn surface_key(&self, f: &SurfaceForm) -> Option<String> {
        let used = f.used();
        let rows: Vec<String> = used.iter().map(|i| self.row_key(&f.rows[*i])).collect();
        (rows.len() >= 2).then(|| format!("{rows:?} {:?}", f.asked()))
    }

    /// Makes the preview again when the panels or the options have changed.
    fn surface_refresh(&mut self, ctx: &egui::Context, f: &SurfaceForm) {
        let Some(key) = self.surface_key(f) else {
            if self.surface.job.is_none() {
                self.surface = SurfaceRun::default();
            }
            return;
        };
        let run = &self.surface;
        if run.job.is_some() || run.made.as_ref().is_some_and(|m| m.key == key) || run.failed.as_ref().is_some_and(|x| x.0 == key) {
            return;
        }
        let old: Vec<Small> = run.made.iter().flat_map(|m| m.panels.iter().cloned()).collect();
        let placed = run.made.as_ref().map(|m| m.layout.clone());
        let panels: Vec<(String, Origin)> = f
            .used()
            .into_iter()
            .filter_map(|i| {
                let row = &f.rows[i];
                let key = self.row_key(row);
                let origin = match row.doc {
                    // a copy made already needs no second one of the pixels
                    Some(_) if old.iter().any(|s| s.key == key) => Origin::File(Default::default()),
                    Some(d) => Origin::Open(self.session.doc(d)?.image.clone()),
                    None => Origin::File(self.session.engine.resolve(&row.path)),
                };
                Some((key, origin))
            })
            .collect();
        let o = f.asked();
        if !self.background_jobs {
            let done = make(key.clone(), panels, &o, &old, placed);
            self.surface_done(key, done);
            return;
        }
        let (tx, rx) = channel();
        let (repaint, k) = (ctx.clone(), key.clone());
        let spawned = std::thread::Builder::new().name("astrot-mosaic".into()).spawn(move || {
            let done = astrot_core::catch_panic("surface_mosaic", || Ok(make(k, panels, &o, &old, placed)));
            let _ = tx.send(done.unwrap_or_else(|e| Err(e.to_string())));
            repaint.request_repaint();
        });
        match spawned {
            Ok(_) => self.surface.job = Some((key, rx)),
            Err(e) => self.surface.failed = Some((key, e.to_string())),
        }
    }

    fn surface_done(&mut self, key: String, done: Result<Made, String>) {
        match done {
            Ok(m) => (self.surface.made, self.surface.failed) = (Some(m), None),
            Err(e) => self.surface.failed = Some((key, e)),
        }
    }

    /// The preview made in the background, taken at every frame.
    pub(crate) fn pump_surface(&mut self, ctx: &egui::Context) {
        let Some((_, rx)) = &self.surface.job else { return };
        let done = match rx.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => return ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            Err(TryRecvError::Disconnected) => Err("The tool stopped without a result.".into()),
        };
        if let Some((key, _)) = self.surface.job.take() {
            self.surface_done(key, done);
        }
    }

    fn surface_add_files(&mut self, id: u64) {
        if !self.native_dialogs || self.file_sheet.is_some() {
            return;
        }
        let shown = crate::filedlg::run(crate::state::BrowserMode::Open, t("Add Files..."), "", "");
        self.file_dialog(
            shown,
            Box::new(move |app, mut chosen| {
                chosen.sort_by(|a, b| astrot_seq::convert::natural_cmp(a, b));
                if let Some(f) = app.surface_form(id) {
                    for path in chosen {
                        if !f.rows.iter().any(|r| r.path == path) {
                            f.rows.push(PanelRow { doc: None, path, on: true });
                        }
                    }
                }
            }),
        );
    }

    pub(crate) fn surface_window_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(mut f) = self.surface_form(id).map(|f| f.clone()) else { return };
        qt::style(ui);
        self.surface_docs(&mut f);
        let running = self.runs_for(id);
        let names: Vec<String> = f.rows.iter().map(|r| self.surface_name(r)).collect();
        let used = f.used();
        let key = self.surface_key(&f);
        let current = self.surface.job.is_none() && key.is_some() && self.surface.made.as_ref().map(|m| &m.key) == key.as_ref();
        // the rows the preview has left out
        let out: Vec<usize> = match &self.surface.made {
            Some(m) if current => used.iter().zip(&m.corners).filter(|p| p.1.is_none()).map(|p| *p.0).collect(),
            _ => Vec::new(),
        };
        let (mut add, mut start) = (false, false);
        let mut rects: Vec<(String, Rect)> = Vec::new();
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                let labels = ["Reference:", "Border left out:", "Blend:"];
                let w = labels.iter().map(|l| qt::text_width(ui, t(l))).fold(0.0, f32::max).ceil() + 8.0;
                ui.set_width(w + 370.0);
                ui.set_min_height(h);
                let rest_key = egui::Id::unique(("surface.rest", id));
                let list_h = (h - crate::seqtools::measured(ui, rest_key, 330.0) - 2.0).max(90.0);
                let top = ui.cursor().min.y;
                ui.add_enabled_ui(!running, |ui| {
                    qt::group(ui, "Panels", |ui| {
                        egui::Frame::NONE.fill(qt::BASE).corner_radius(4).inner_margin(6).show(ui, |ui| {
                            let area = egui::ScrollArea::vertical().id_salt(("surface.list", id)).max_height(list_h).min_scrolled_height(list_h);
                            area.auto_shrink([false, false]).show(ui, |ui| {
                                if f.rows.is_empty() {
                                    let text = "Open the panels, or add their files: images of the Moon or of the Sun already processed, at the same scale, that overlap by a tenth at least.";
                                    ui.add(egui::Label::new(t(text)).wrap());
                                }
                                for (i, name) in names.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        let r = qt::check(ui, &mut f.rows[i].on, "");
                                        rects.push((format!("panel.{i}"), r.rect));
 r.on_hover_text(t("Uses this panel in the mosaic."));
                                        let (text, color) = if out.contains(&i) {
                                            (format!("{name}: {}", t("left out")), Some(qt::HIGHLIGHT))
                                        } else {
                                            (name.clone(), None)
                                        };
                                        let room = ui.available_width();
                                        let r = qt::name_row(ui, f.row == Some(i), &text, color, room);
                                        if r.clicked() {
                                            f.row = Some(i);
                                        }
                                        if out.contains(&i) {
                                            r.on_hover_text(t("This panel shares no details with the others: check that it overlaps them and has the same scale"));
                                        }
                                    });
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            let r = ui.button(t("Add Files..."));
                            rects.push(("add".into(), r.rect));
                            add = r.clicked();
                            // an open image leaves the mosaic with its tick
                            let file = f.row.filter(|r| f.rows.get(*r).is_some_and(|r| r.doc.is_none()));
                            let r = ui.add_enabled(file.is_some(), egui::Button::new(t("Remove")));
                            rects.push(("remove".into(), r.rect));
                            if let (true, Some(i)) = (r.clicked(), file) {
                                f.remove(i);
                            }
                        });
                    });
                    qt::group(ui, "Alignment", |ui| {
                        crate::seqtools::field(ui, w, "Reference:", |ui| {
                            let mut list = vec![(String::new(), "Automatic".to_string())];
                            list.extend(f.used().iter().filter_map(|i| Some((i.to_string(), names.get(*i)?.clone()))));
                            let mut now = f.reference.map(|r| r.to_string()).unwrap_or_default();
                            let room = ui.available_width();
                            qt::combo_fixed(ui, ("surface.reference", id), &mut now, &list, room);
                            f.reference = now.parse().ok();
                        });
                        let mut trim = f.options.trim as f64;
                        crate::seqtools::field(ui, w, "Border left out:", |ui| {
                            qt::value_slider(ui, &mut trim, (0.0, 200.0, 0, 1.0), " px");
                        });
                        f.options.trim = trim.round().max(0.0) as usize;
                        rects.push(("local".into(), qt::check(ui, &mut f.options.local, "Follow the seeing").rect));
                    });
                    qt::group(ui, "Mosaic", |ui| {
                        let mut blend = f.options.blend as f64;
                        crate::seqtools::field(ui, w, "Blend:", |ui| {
                            qt::value_slider(ui, &mut blend, (0.0, 512.0, 0, 1.0), " px");
                        });
                        f.options.blend = blend.round().max(0.0) as usize;
                        rects.push(("light".into(), qt::check(ui, &mut f.options.light, "Match the brightness of the panels").rect));
                        rects.push(("crop".into(), qt::check(ui, &mut f.options.crop, "Crop the empty corners").rect));
                    });
                });
                rects.push(("borders".into(), qt::check(ui, &mut f.borders, "Show the borders of the panels").rect));
                if running {
                    ui.add(self.run_bar(id, 0.0));
                }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let fill = egui::Button::new(RichText::new(t("Create Mosaic")).color(Color32::WHITE)).fill(qt::HIGHLIGHT);
                        let r = ui.add_enabled(!running && current, fill.min_size(egui::vec2(130.0, qt::ROW_H)));
                        rects.push(("start".into(), r.rect));
                        start = r.clicked();
                        if running {
                            self.stop_button(ui, &format!("window.{id}.stop"));
                        } else if qt::button(ui, "Close", false).clicked() {
                            self.pending.push(Pending::CloseWindow(id));
                        }
                    });
                });
                crate::seqtools::measure(ui, rest_key, ui.cursor().min.y - top - list_h);
            });
            ui.vertical(|ui| {
                let status = qt::ROW_H + 2.0 * qt::SPACING;
                let size = (ui.available_size() - egui::vec2(0.0, qt::ROW_H + qt::SPACING + status)).max(egui::vec2(220.0, 160.0));
                let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
                rects.push(("canvas".into(), rect));
                self.surface_canvas(ui, id, rect, &resp, f.borders, &used);
                let bar = crate::viewzoom::canvas_bar(ui, id);
                rects.extend(["zoom_out", "zoom_in", "zoom_fit", "zoom_1"].into_iter().map(String::from).zip(bar));
                let (text, color) = match (&self.surface.failed, &self.surface.made) {
                    (Some((k, e)), _) if Some(k) == key.as_ref() => (crate::l10n::t_dyn(e).to_string(), qt::HIGHLIGHT),
                    (_, Some(m)) if current => {
                        let whole = |v: usize| ((v as f64 * m.unit).round() as usize).to_string();
                        let text = t("About %1 x %2 pixels, %3 of %4 panels, %5 points %6 px apart on average")
                            .replace("%1", &whole(m.size[0]))
                            .replace("%2", &whole(m.size[1]))
                            .replace("%3", &(used.len() - out.len()).to_string())
                            .replace("%4", &used.len().to_string())
                            .replace("%5", &m.points.to_string())
                            .replace("%6", &format!("{:.1}", m.error));
                        (text, Color32::WHITE)
                    }
                    _ => (String::new(), Color32::WHITE),
                };
                ui.vertical_centered(|ui| {
                    ui.visuals_mut().override_text_color = Some(color);
                    qt::name_label(ui, &text);
                });
            });
        });
        for (name, r) in rects {
            self.note_rect(&format!("window.{id}.{name}"), r);
        }
        // a slider that moves makes the preview once it is released
        if !running && !ui.ctx().input(|i| i.pointer.any_down()) {
            self.surface_refresh(&ui.ctx().clone(), &f);
        }
        if let Some(form) = self.surface_form(id) {
            *form = f.clone();
        }
        if add {
            self.surface_add_files(id);
        }
        if start {
            self.surface_start(id, &f);
        }
    }

    fn surface_canvas(&mut self, ui: &mut egui::Ui, id: u64, rect: Rect, resp: &egui::Response, borders: bool, used: &[usize]) {
        ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(26, 26, 26));
        let painter = ui.painter().with_clip_rect(rect);
        let busy = self.surface.job.is_some();
        let Some(m) = &self.surface.made else {
            if busy {
                crate::mdi::working_sign(&painter, rect, rect.center(), self.time, "Joining the panels...", false);
                ui.ctx().request_repaint();
            } else if self.surface.failed.is_none() {
                let font = egui::FontId::proportional(crate::theme::TEXT);
                painter.text(rect.center(), egui::Align2::CENTER_CENTER, t("Add at least two panels."), font, Color32::WHITE);
            }
            return;
        };
        let slot = id ^ (9u64 << 58);
        if self.aux_textures.get(&slot).is_none_or(|t| t.key != m.key) {
            let color = crate::mdi::color_image(m.size, &m.rgba);
            let tex = ui.ctx().load_texture(format!("mosaic-{id}"), color, egui::TextureOptions::LINEAR);
            self.aux_textures.insert(slot, ViewTex { key: m.key.clone(), tex, image_size: m.size, layers: None });
        }
        let Some(tex) = self.aux_textures.get(&slot) else { return };
        let size = Vec2::new(m.size[0] as f32, m.size[1] as f32);
        let fit = (rect.width() / size.x).min(rect.height() / size.y).min(1.0);
        crate::viewzoom::set_canvas_unit(ui, id, (1.0 / m.unit) as f32);
        let (zoom, shift) = crate::viewzoom::canvas_view(ui, id, resp, size, fit, (0.05, 32.0), resp.drag_delta(), false);
        let place = Rect::from_center_size(rect.center() + shift, size * zoom);
        let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        painter.image(tex.tex.id(), place, uv, Color32::WHITE);
        if borders {
            for (i, c) in m.corners.iter().enumerate() {
                let Some(c) = c else { continue };
                let points: Vec<egui::Pos2> = c.iter().map(|p| place.min + egui::vec2(p.0 as f32, p.1 as f32) * zoom).collect();
                let color = if i == m.reference { qt::HIGHLIGHT } else { Color32::from_rgb(0x4A, 0x9E, 0xFF) };
                let middle = points.iter().fold(Vec2::ZERO, |s, p| s + p.to_vec2() * 0.25).to_pos2();
                painter.add(egui::Shape::closed_line(points, Stroke::new(1.5, color)));
                // the number of the panel is its place in the list
                let number = used.get(i).map_or(i, |u| *u) + 1;
                let font = egui::FontId::proportional(18.0);
                let galley = painter.layout_no_wrap(number.to_string(), font, color);
                let back = Rect::from_center_size(middle, galley.size() + egui::vec2(12.0, 4.0));
                painter.rect_filled(back, 4.0, Color32::from_black_alpha(170));
                painter.galley(back.center() - galley.size() * 0.5, galley, color);
            }
        }
        if busy {
            crate::mdi::working_sign(&painter, rect, rect.center(), self.time, "Joining the panels...", false);
            ui.ctx().request_repaint();
        }
    }

    /// Runs the command on the whole panels; the mosaic opens as a new image.
    fn surface_start(&mut self, id: u64, f: &SurfaceForm) {
        let dir = astrot_core::scratch::views();
        let fail = |app: &mut Self, e: String| app.session.log(LogLevel::Error, format!("Lunar & Solar Mosaic: {e}"));
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return fail(self, e.to_string());
        }
        let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
        let (mut words, mut copies) = (vec!["surface_mosaic".to_string()], Vec::new());
        for i in f.used() {
            let row = &f.rows[i];
            let Some(doc) = row.doc.and_then(|d| self.session.doc(d)) else {
                words.push(self.session.engine.resolve(&row.path).display().to_string());
                continue;
            };
            // the name of the image, which the messages of the command show
            let stem = Path::new(&self.surface_name(row)).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let safe: String = stem.chars().map(|c| if c.is_alphanumeric() || "-_ .".contains(c) { c } else { '_' }).collect();
            let path = dir.join(format!("{safe} {}-{}.fit", std::process::id(), doc.id));
            if let Err(e) = astrot_io::save_as_shown(&path, &doc.image, &opts) {
                return fail(self, e.to_string());
            }
            words.push(path.display().to_string());
            copies.push(path);
        }
        let out = dir.join(format!("mosaic {}-{id}.fit", std::process::id()));
        let o = f.asked();
        words.push(format!("-out={}", out.display()));
        words.extend([
            format!("-reference={}", o.reference.map_or(0, |r| r + 1)),
            format!("-trim={}", o.trim),
            format!("-blend={}", o.blend),
        ]);
        words.push("-bits=32".into());
        for (on, word) in [(!o.light, "-nolight"), (!o.local, "-nolocal"), (o.crop, "-crop")] {
            if on {
                words.push(word.into());
            }
        }
        self.show_console_temporarily(2.0);
        self.run_lines_then(id, vec![astrot_engine::words::join(&words)], move |app, lines| {
            for copy in &copies {
                let _ = std::fs::remove_file(copy);
            }
            let failed = lines.iter().any(|l| l.starts_with("error") || l == crate::linejobs::STOPPED_LINE);
            if !failed {
                match astrot_io::load_snapshot(&out) {
                    Ok(image) => {
                        let doc = app.session.add_image("Mosaic", image, None);
                        if let Some(f) = app.surface_form(id) {
                            f.made.push(doc);
                        }
                        app.show_doc(doc);
                    }
                    Err(e) => app.session.log(LogLevel::Error, format!("Lunar & Solar Mosaic: {e}")),
                }
            }
            let _ = std::fs::remove_file(&out);
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    /// Bumps of eight pixels, no two alike.
    fn rough(w: usize, h: usize) -> Vec<f32> {
        let bump = |x: usize, y: usize| {
            let v = (x as u32 * 7919 + y as u32 * 104_729 + 13).wrapping_mul(2_654_435_761);
            ((v ^ (v >> 15)).wrapping_mul(2_246_822_519) >> 8) as f32 / (1u32 << 24) as f32
        };
        let mix = |i: usize| {
            let (x, y) = (i % w, i / w);
            let (fx, fy) = ((x % 8) as f32 / 8.0, (y % 8) as f32 / 8.0);
            let row = |j: usize| bump(x / 8, j) * (1.0 - fx) + bump(x / 8 + 1, j) * fx;
            0.1 + 0.8 * (row(y / 8) * (1.0 - fy) + row(y / 8 + 1) * fy)
        };
        (0..w * h).map(mix).collect()
    }

    #[test]
    fn the_window_previews_the_panels_and_opens_their_mosaic() {
        let _alone = crate::linejobs::one_operation();
        let mut app = AstroTApp::new().without_splash();
        let scene = rough(420, 260);
        for x0 in [0, 160] {
            let px = (0..260 * 260).map(|i| scene[i / 260 * 420 + x0 + i % 260]).collect();
            app.session.add_image(format!("p{x0}.fit"), Image::from_planar(260, 260, 1, px).unwrap(), None);
        }
        let id = app.open_surface();
        let mut f = app.surface_form(id).unwrap().clone();
        app.surface_docs(&mut f);
        assert_eq!(f.used(), vec![0, 1], "the open images are in the list");
        f.options.trim = 0;
        app.surface_refresh(&egui::Context::default(), &f);
        assert!(app.surface.failed.is_none(), "{:?}", app.surface.failed);
        let m = app.surface.made.as_ref().unwrap();
        assert!(m.size[0].abs_diff(420) <= 1 && m.size[1].abs_diff(260) <= 1, "{:?}", m.size);
        assert_eq!(m.corners.iter().flatten().count(), 2);
        // the first row of the panels is the last of the preview
        let shown = |x: usize, y: usize| f32::from(m.rgba[4 * ((m.size[1] - 1 - y) * m.size[0] + x)]) / 255.0;
        let off = |i: usize| (shown(10 * i + 5, 30) - scene[30 * 420 + 10 * i + 5]).abs();
        assert!((0..40).all(|i| off(i) < 0.02), "{}", (0..40).map(off).fold(0f32, f32::max));
        app.surface_start(id, &f);
        let made = app.session.docs.last().unwrap();
        assert_eq!((app.session.docs.len(), made.title.as_str()), (3, "Mosaic"));
        assert!(made.image.width().abs_diff(420) <= 1);
        // the mosaic is in the list, not among its own panels
        let mut f = app.surface_form(id).unwrap().clone();
        app.surface_docs(&mut f);
        assert_eq!((f.rows.len(), f.used().len()), (3, 2));
    }

    #[test]
    fn a_row_that_leaves_moves_the_reference() {
        let row = |p: &str, on| PanelRow { doc: None, path: p.into(), on };
        let mut f = SurfaceForm { rows: vec![row("a", true), row("b", false), row("c", true)], reference: Some(2), ..Default::default() };
        assert_eq!(f.asked().reference, Some(1), "counted among the ticked rows");
        f.remove(0);
        assert_eq!(f.reference, Some(1));
        f.remove(1);
        assert_eq!(f.reference, None);
    }
}
