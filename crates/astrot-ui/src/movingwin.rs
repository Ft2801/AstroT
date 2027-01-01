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

//! The Asteroid Measurement window: the images of a night run like a film, the asteroids and comets
//! found on them, and the report for the Minor Planet Center. The work is done by `moving_objects`
//! and `moving_report`.

use crate::qt::QuietScroll;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use astrot_engine::moving::{Mover, Moving, STAMP, Tied};
use egui::{Color32, Pos2, Rect, RichText, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending};
use crate::l10n::t;
use crate::qt;
use crate::seqtools::{field, progress_column, q};
use crate::state::WindowKind;

/// The most pixels a side the images are shown at.
const SIDE: usize = 2400;
/// Images a second of the film.
const PACE: f64 = 4.0;

/// A place on an image, by the name of its file and in its pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub file: String,
    pub x: f64,
    pub y: f64,
}

/// An object in the report.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub report: bool,
    /// The designation of an unknown object.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MovingForm {
    pub folder: String,
    /// Arcseconds a minute.
    pub speed: f64,
    pub hours: f64,
    pub obscode: String,
    pub observer: String,
    pub design: String,
    pub aperture: String,
    pub ccd: bool,
    /// The objects given by hand.
    pub given: Vec<[Spot; 2]>,
    /// The first of the two places of the one being given.
    pub half: Option<Spot>,
    pub adding: bool,
    #[serde(with = "shared")]
    pub found: Option<Arc<Moving>>,
    pub rows: Vec<Row>,
    pub chosen: Option<usize>,
    /// The image shown.
    pub at: usize,
    pub playing: bool,
    pub log: Vec<String>,
}

/// What was found is large and the form is copied at every frame: the copies share it.
mod shared {
    use super::{Arc, Moving};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<Arc<Moving>>, s: S) -> Result<S::Ok, S::Error> {
        v.as_deref().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Arc<Moving>>, D::Error> {
        Ok(Option::<Moving>::deserialize(d)?.map(Arc::new))
    }
}

impl Default for MovingForm {
    fn default() -> Self {
        Self {
            folder: String::new(),
            speed: 10.0,
            hours: 0.0,
            obscode: String::new(),
            observer: String::new(),
            design: "Reflector".into(),
            aperture: String::new(),
            ccd: false,
            given: Vec::new(),
            half: None,
            adding: false,
            found: None,
            rows: Vec::new(),
            chosen: None,
            at: 0,
            playing: false,
            log: Vec::new(),
        }
    }
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl MovingForm {
    fn beside(&self, name: &str) -> String {
        Path::new(self.folder.trim()).join(name).display().to_string()
    }

    fn line(&self) -> String {
        let mut line = format!("moving_objects {}", q(&format!("-folder={}", self.folder.trim())));
        line += &format!(" -speed={} {}", self.speed, q(&format!("-out={}", self.beside("asteroids.csv"))));
        if !self.obscode.trim().is_empty() && !self.obscode.trim().eq_ignore_ascii_case("XXX") {
            line += &format!(" -obscode={}", self.obscode.trim());
        }
        if self.hours != 0.0 {
            line += &format!(" -hours={}", self.hours);
        }
        for [a, b] in &self.given {
            line += &format!(" {}", q(&format!("-at={},{:.2},{:.2},{},{:.2},{:.2}", a.file, a.x, a.y, b.file, b.x, b.y)));
        }
        line
    }

    fn report_line(&self) -> String {
        let code = if self.obscode.trim().is_empty() { "XXX" } else { self.obscode.trim() };
        let mut line = format!(
            "moving_report {} {} {} {} -detector={} -obscode={code}",
            q(&self.beside("mpc_report")),
            q(&format!("-observer={}", self.observer.trim())),
            q(&format!("-design={}", self.design.trim())),
            q(&format!("-aperture={}", self.aperture.trim().replace(',', "."))),
            if self.ccd { "CCD" } else { "CMOS" }
        );
        let only: Vec<String> = (1..=self.rows.len()).filter(|k| self.rows[k - 1].report).map(|k| k.to_string()).collect();
        line += &format!(" -only={}", only.join(","));
        let movers = self.found.as_ref().map(|f| f.movers.as_slice()).unwrap_or_default();
        for (k, (r, m)) in self.rows.iter().zip(movers).enumerate() {
            if r.report && m.name.is_empty() {
                line += &format!(" {}", q(&format!("-name={}:{}", k + 1, r.name.trim())));
            }
        }
        line
    }

    /// The rows of the objects just found; an unknown one keeps the name it had.
    fn take(&mut self, found: Moving) {
        let before = self.found.take();
        let names = |m: &Mover| -> Option<String> {
            let old = before.as_ref()?;
            let near = |o: &Mover| {
                let (Some(a), Some(b)) = (o.seen.first(), m.seen.first()) else { return false };
                o.name.is_empty() && (a.dec - b.dec).abs() < 0.002 && (a.jd - b.jd).abs() < 1e-6 && (a.ra - b.ra).abs() < 0.002
            };
            old.movers.iter().position(near).and_then(|i| self.rows.get(i)).map(|r| r.name.clone())
        };
        let mut next = 0;
        self.rows = found
            .movers
            .iter()
            .map(|m| {
                let name = if m.name.is_empty() {
                    next += 1;
                    names(m).unwrap_or_else(|| format!("AST{next:03}"))
                } else {
                    String::new()
                };
                Row { report: true, name }
            })
            .collect();
        self.at = self.at.min(found.images.len().saturating_sub(1));
        self.chosen = (!found.movers.is_empty()).then_some(0);
        (self.half, self.adding) = (None, false);
        self.found = Some(Arc::new(found));
    }

    /// A click at a place of the reference image, `reach` pixels around: an object is chosen, or
    /// one of the two places of a new one is given; true when both are.
    fn click(&mut self, at: (f64, f64), reach: f64) -> bool {
        let Some(s) = self.found.clone() else { return false };
        let Some(image) = s.images.get(self.at) else { return false };
        if !self.adding {
            let far = |m: &Mover| place_at(&s, m, self.at).map_or(f64::INFINITY, |p| (p.0 - at.0).hypot(p.1 - at.1));
            self.chosen = (0..s.movers.len())
                .min_by(|a, b| far(&s.movers[*a]).total_cmp(&far(&s.movers[*b])))
                .filter(|i| far(&s.movers[*i]) <= reach);
            return false;
        }
        let (x, y) = image.from_reference(at);
        let spot = Spot { file: name_of(&image.file), x, y };
        match self.half.take() {
            Some(first) if first.file != spot.file => {
                self.given.push([first, spot]);
                self.adding = false;
                true
            }
            _ => {
                self.half = Some(spot);
                // the other place is best given far from the first one
                self.at = if self.at * 2 < s.images.len() { s.images.len() - 1 } else { 0 };
                self.playing = false;
                false
            }
        }
    }
}

/// Where an object is on the image `at`, in the pixels of the reference: seen there, or between the
/// places it was seen at.
fn place_at(s: &Moving, m: &Mover, at: usize) -> Option<(f64, f64)> {
    let on = |k: &astrot_engine::moving::Sighting| s.images.get(k.image).map(|i| i.to_reference((k.x, k.y)));
    if let Some(k) = m.seen.iter().find(|k| k.image == at && k.good) {
        return on(k);
    }
    let good: Vec<_> = m.seen.iter().filter(|k| k.good).collect();
    let (a, b) = (good.first()?, good.last()?);
    let (p, q) = (on(a)?, on(b)?);
    if b.jd <= a.jd {
        return Some(p);
    }
    let f = (s.images.get(at)?.jd - a.jd) / (b.jd - a.jd);
    Some((p.0 + f * (q.0 - p.0), p.1 + f * (q.1 - p.1)))
}

fn colour(m: &Mover) -> Color32 {
    if m.name.is_empty() { Color32::from_rgb(0xff, 0x6a, 0x6a) } else { crate::catalog_overlay::colour(&m.kind) }
}

/// The pictures of the images, read while the window is open.
struct Reel {
    /// What they are the pictures of.
    of: Vec<std::path::PathBuf>,
    slots: Arc<Vec<crate::film::Slot>>,
    stop: Arc<AtomicBool>,
    shown: Option<(usize, egui::TextureHandle)>,
    stamp: Option<((usize, usize), egui::TextureHandle)>,
    /// When the shown image came on.
    since: f64,
}

impl Drop for Reel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn key(id: u64) -> egui::Id {
    egui::Id::unique(("moving.reel", id))
}

/// The pictures of a window that closes go with it.
pub(crate) fn forget(ctx: &egui::Context, id: u64) {
    ctx.data_mut(|d| d.remove::<Arc<Mutex<Reel>>>(key(id)));
}

fn reel_of(ctx: &egui::Context, id: u64, s: &Moving) -> Arc<Mutex<Reel>> {
    let of: Vec<_> = s.images.iter().map(|i| i.file.clone()).collect();
    let now: Option<Arc<Mutex<Reel>>> = ctx.data(|d| d.get_temp(key(id)));
    if let Some(r) = now
        && r.lock().is_ok_and(|r| r.of == of)
    {
        return r;
    }
    let (slots, stop) = crate::film::reel(of.clone(), SIDE, ctx).unwrap_or_default();
    let r = Arc::new(Mutex::new(Reel { of, slots, stop, shown: None, stamp: None, since: 0.0 }));
    ctx.data_mut(|d| d.insert_temp(key(id), r.clone()));
    r
}

enum Ask {
    Browse,
    Find,
    Report,
}

impl AstroTApp {
    pub(crate) fn open_moving(&mut self) -> u64 {
        if let Some(id) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Moving(_))).map(|w| w.id) {
            self.state.activate(id);
            return id;
        }
        self.state.add_window("Asteroid Measurement", WindowKind::Moving(Box::default()), [1200.0, 760.0])
    }

    fn moving_form(&mut self, id: u64) -> Option<&mut MovingForm> {
        match self.state.window_mut(id).map(|w| &mut w.kind) {
            Some(WindowKind::Moving(f)) => Some(f),
            _ => None,
        }
    }

    /// The images of `folder` in the window `id`: what was found on others goes.
    pub(crate) fn moving_folder(&mut self, id: u64, folder: &str) {
        if let Some(f) = self.moving_form(id)
            && f.folder != folder
        {
            f.folder = folder.to_string();
            (f.given, f.half, f.adding, f.found, f.rows, f.chosen, f.at) = (Vec::new(), None, false, None, Vec::new(), None, 0);
            f.log.clear();
        }
    }

    fn moving_run(&mut self, id: u64) {
        if self.engine_busy() {
            self.session.log(crate::session::LogLevel::Warning, "Another command is running: wait for it to finish.");
            return;
        }
        let Some(f) = self.moving_form(id) else { return };
        let line = f.line();
        f.log = vec![format!("> {line}")];
        f.playing = false;
        self.session.engine.moving = None;
        self.run_lines_then(id, vec![line], move |app, out| {
            // the engine keeps them for the report
            let found = app.session.engine.moving.clone();
            let Some(f) = app.moving_form(id) else { return };
            f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
            if let Some(s) = found {
                f.take(s);
                f.playing = true;
            }
        });
    }

    fn moving_report(&mut self, id: u64) {
        if self.engine_busy() {
            self.session.log(crate::session::LogLevel::Warning, "Another command is running: wait for it to finish.");
            return;
        }
        let Some(f) = self.moving_form(id) else { return };
        let line = f.report_line();
        f.log.push(format!("> {line}"));
        let found = f.found.as_ref().map(|s| Moving::clone(s));
        self.session.engine.moving = found;
        self.run_lines_then(id, vec![line], move |app, out| {
            if let Some(f) = app.moving_form(id) {
                f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
            }
        });
    }

    fn moving_dialog(&mut self, id: u64, start: &str) {
        if !self.native_dialogs || self.file_sheet.is_some() {
            return;
        }
        let start = if Path::new(start).is_dir() { start.to_string() } else { self.session.engine.cwd.display().to_string() };
        let shown = crate::filedlg::run(crate::state::BrowserMode::PickDir, t("Select Folder"), &start, "");
        self.file_dialog(
            shown,
            Box::new(move |app, chosen| {
                if let Some(path) = chosen.into_iter().next() {
                    app.moving_folder(id, &path);
                }
            }),
        );
    }

    pub(crate) fn moving_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(mut f) = self.moving_form(id).map(|f| f.clone()) else { return };
        qt::style(ui);
        let running = self.runs_for(id);
        let all = ui.available_rect_before_wrap();
        let gap = ui.spacing().item_spacing.x + 4.0;
        let split = (all.right() - 480.0).max(all.left() + 300.0);
        let left = Rect::from_min_max(all.min, Pos2::new(split - gap, all.bottom()));
        let side = Rect::from_min_max(Pos2::new(split, all.top()), all.max);
        let mut both = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| both = self.moving_view(ui, id, &mut f, running));
        let mut ask = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(side), |ui| ask = self.moving_side(ui, id, &mut f, running));
        ui.advance_cursor_after_rect(all);
        let start = f.folder.clone();
        if let Some(now) = self.moving_form(id) {
            *now = f;
        }
        match ask {
            Some(Ask::Browse) => self.moving_dialog(id, &start),
            Some(Ask::Find) => self.moving_run(id),
            Some(Ask::Report) => self.moving_report(id),
            None if both => self.moving_run(id),
            None => {}
        }
    }

    /// The images one after the other with the objects on them; true when an object was given by hand.
    fn moving_view(&mut self, ui: &mut egui::Ui, id: u64, f: &mut MovingForm, running: bool) -> bool {
        let time = ui.input(|i| i.time);
        let count = f.found.as_ref().map_or(0, |s| s.images.len());
        let reel = f.found.as_ref().map(|s| reel_of(ui.ctx(), id, s));
        let mut reel = reel.as_ref().and_then(|r| r.lock().ok());
        qt::row(ui, |ui| {
            ui.add_enabled_ui(count > 1, |ui| {
                let prev = ui.button("<").on_hover_text(t("Previous image"));
                let play = ui.add_sized([90.0, qt::ROW_H], egui::Button::new(t(if f.playing { "Pause" } else { "Play" })));
                let next = ui.button(">").on_hover_text(t("Next image"));
                self.note_rect(&format!("window.{id}.play"), play.rect);
                self.note_rect(&format!("window.{id}.next"), next.rect);
                if prev.clicked() || next.clicked() {
                    f.playing = false;
                    f.at = (f.at + if next.clicked() { 1 } else { count - 1 }) % count;
                }
                if play.clicked() {
                    f.playing = !f.playing;
                }
                if let Some(i) = f.found.as_ref().and_then(|s| s.images.get(f.at)) {
                    qt::name_label(ui, &format!("{}/{count}  {}", f.at + 1, name_of(&i.file)));
                }
            });
        });
        if f.playing
            && count > 1
            && let Some(r) = reel.as_deref_mut()
        {
            // an image still being read is waited for
            let next = (f.at + 1) % count;
            if time - r.since >= 1.0 / PACE && r.slots.get(next).is_some_and(|s| s.get().is_some()) {
                f.at = next;
                r.since = time;
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(1.0 / PACE));
        }
        let bar = qt::ROW_H + ui.spacing().item_spacing.y;
        let room = Vec2::new(ui.available_width(), ui.available_height() - bar);
        let (area, resp) = ui.allocate_exact_size(room.max(Vec2::splat(120.0)), egui::Sense::click_and_drag());
        self.note_rect(&format!("window.{id}.canvas"), area);
        let (Some(s), Some(reel)) = (f.found.clone(), reel.as_deref_mut()) else {
            ui.painter().rect_filled(area, 4.0, qt::BASE);
            let text = "Choose the folder with the images of a night, or drag it here: at least four, calibrated and of the same field, registered or not. What moves among the stars is found by itself, recognized when it is known, and measured on every image. The stars come from the Gaia catalogue and the names from the archive of the known objects: the internet connection is needed.";
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink(12.0)));
            inside.add(egui::Label::new(t(text)).wrap());
            return false;
        };
        ui.painter().rect_filled(area, 0.0, Color32::BLACK);
        let size = Vec2::new(s.size.0 as f32, s.size.1 as f32);
        let fit = (area.width() / size.x).min(area.height() / size.y);
        let (zoom, shift) = crate::viewzoom::canvas_view(ui, id, &resp, size, fit, (fit, 8.0), resp.drag_delta(), true);
        let image = Rect::from_center_size(area.center() + shift, size * zoom);
        let painter = ui.painter_at(area);
        let at = |p: (f64, f64)| image.min + Vec2::new(p.0 as f32, p.1 as f32) * zoom;
        // the image on the stars of the reference one
        if let Some(Ok(p)) = reel.slots.get(f.at).and_then(|s| s.get()) {
            let slot = &mut reel.shown;
            if slot.as_ref().is_none_or(|(i, _)| *i != f.at) {
                match slot {
                    Some((i, tex)) => {
                        tex.set(p.color_image(), egui::TextureOptions::LINEAR);
                        *i = f.at;
                    }
                    none => {
                        *none = Some((f.at, ui.ctx().load_texture(format!("moving.{id}"), p.color_image(), egui::TextureOptions::LINEAR)))
                    }
                }
            }
            if let (Some((_, tex)), Some(i)) = (&reel.shown, s.images.get(f.at)) {
                painter.add(turned_picture(tex.id(), i, s.size, p.top_down, &at));
            }
        } else {
            let font = egui::FontId::proportional(crate::theme::TEXT);
            painter.text(area.center(), egui::Align2::CENTER_CENTER, t("Loading..."), font, Color32::GRAY);
        }
        let font = egui::FontId::proportional(crate::theme::TEXT);
        for (k, m) in s.movers.iter().enumerate() {
            let chosen = f.chosen == Some(k);
            let c = colour(m);
            if chosen && let (Some(a), Some(b)) = (place_at(&s, m, 0), place_at(&s, m, count.saturating_sub(1))) {
                painter.line_segment([at(a), at(b)], Stroke::new(1.0, c.gamma_multiply(0.45)));
            }
            let Some(p) = place_at(&s, m, f.at) else { continue };
            let r = if chosen { 13.0 } else { 10.0 };
            painter.circle_stroke(at(p), r, Stroke::new(if chosen { 2.0 } else { 1.2 }, c));
            let name = if m.name.is_empty() { f.rows.get(k).map(|r| r.name.clone()).unwrap_or_default() } else { m.name.clone() };
            painter.text(at(p) + Vec2::new(r + 4.0, 0.0), egui::Align2::LEFT_CENTER, format!("{}  {name}", k + 1), font.clone(), c);
        }
        if let (Some(h), Some(i)) = (&f.half, s.images.iter().find(|i| f.half.as_ref().is_some_and(|h| name_of(&i.file) == h.file))) {
            painter.circle_stroke(at(i.to_reference((h.x, h.y))), 10.0, Stroke::new(1.5, qt::HIGHLIGHT));
        }
        self.moving_stamp(ui, &painter, area, f, &s, &mut reel.stamp);
        if f.adding {
            let text = t(if f.half.is_none() {
                "Click the object on this image, or on another one."
            } else {
                "Now click the same object on this other image."
            });
            let place = Pos2::new(area.left() + 10.0, area.top() + 8.0);
            let r = painter.text(place, egui::Align2::LEFT_TOP, text, font.clone(), Color32::WHITE);
            painter.rect_filled(r.expand(5.0), 3.0, Color32::from_black_alpha(190));
            painter.text(place, egui::Align2::LEFT_TOP, text, font, Color32::WHITE);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let mut both = false;
        if !running
            && resp.clicked()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let p = (pos - image.min) / zoom;
            both = f.click((f64::from(p.x), f64::from(p.y)), f64::from(16.0 / zoom));
        }
        crate::viewzoom::canvas_bar(ui, id);
        both
    }

    /// The chosen object enlarged, in the corner of the canvas.
    fn moving_stamp(
        &mut self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        area: Rect,
        f: &MovingForm,
        s: &Moving,
        slot: &mut Option<((usize, usize), egui::TextureHandle)>,
    ) {
        let Some((k, m)) = f.chosen.and_then(|k| Some((k, s.movers.get(k)?))) else { return };
        let Some(n) = m.seen.iter().position(|v| v.image == f.at) else { return };
        let Some(bytes) = m.stamps.get(n).filter(|b| b.len() == STAMP * STAMP) else { return };
        if slot.as_ref().is_none_or(|(of, _)| *of != (k, n)) {
            let image = egui::ColorImage::new([STAMP, STAMP], bytes.iter().map(|v| Color32::from_gray(*v)).collect());
            *slot = Some(((k, n), ui.ctx().load_texture("moving.stamp", image, egui::TextureOptions::NEAREST)));
        }
        let Some((_, tex)) = slot else { return };
        let side = (3 * STAMP) as f32;
        let r = Rect::from_min_size(Pos2::new(area.right() - side - 10.0, area.top() + 10.0), Vec2::splat(side));
        painter.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        let c = if m.seen[n].good { colour(m) } else { Color32::GRAY };
        painter.rect_stroke(r, 0.0, Stroke::new(1.5, c), egui::StrokeKind::Outside);
        if !m.seen[n].good {
            let font = egui::FontId::proportional(crate::theme::TEXT);
            painter.text(r.left_bottom() + Vec2::new(4.0, -3.0), egui::Align2::LEFT_BOTTOM, t("not used"), font, qt::HIGHLIGHT);
        }
    }

    fn moving_side(&mut self, ui: &mut egui::Ui, id: u64, f: &mut MovingForm, running: bool) -> Option<Ask> {
        let mut ask = None;
        ui.add_enabled_ui(!running, |ui| {
            let labels =
                ["Images in:", "Fastest motion:", "Time correction:", "Observatory code:", "Observer:", "Telescope:", "Aperture (m):", "Camera:"];
            let w = labels.iter().map(|l| qt::text_width(ui, t(l))).fold(0.0, f32::max).ceil() + 8.0;
            qt::group(ui, "Images", |ui| {
                field(ui, w, "Images in:", |ui| {
                    let room = ui.available_width() - qt::button_width(ui, t("Browse..."));
                    let tip = "Folder with the images of one night, calibrated; they need not be registered";
                    ui.add(egui::TextEdit::singleline(&mut f.folder).desired_width(room)).on_hover_text(t(tip));
                    let r = ui.button(t("Browse..."));
                    self.note_rect(&format!("window.{id}.browse"), r.rect);
                    if r.clicked() {
                        ask = Some(Ask::Browse);
                    }
                });
                field(ui, w, "Fastest motion:", |ui| {
                    let r = qt::spin_suffix(ui, &mut f.speed, (0.5, 200.0, 1, 1.0), 110.0, "\"/min");
                    r.on_hover_text(t("Objects faster than this are not looked for: the asteroids of the main belt move about half an arcsecond a minute, the ones that pass near the Earth many times more"));
                });
                field(ui, w, "Time correction:", |ui| {
                    let r = qt::spin_suffix(ui, &mut f.hours, (-24.0, 24.0, 2, 1.0), 110.0, " h");
                    r.on_hover_text(t("Hours added to the time in the images, when the camera wrote the local time instead of the universal one"));
                });
            });
            qt::group(ui, "Objects", |ui| self.moving_list(ui, id, f));
            qt::group(ui, "Report for the Minor Planet Center", |ui| {
                field(ui, w, "Observatory code:", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut f.obscode).hint_text(t("Empty: none yet (XXX)")).desired_width(ui.available_width()));
                });
                field(ui, w, "Observer:", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut f.observer).hint_text(t("Initial and surname")).desired_width(ui.available_width()));
                });
                field(ui, w, "Telescope:", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut f.design).hint_text("Reflector, Refractor...").desired_width(150.0));
                    qt::label(ui, "Aperture (m):");
                    ui.add(egui::TextEdit::singleline(&mut f.aperture).hint_text("0.20").desired_width(ui.available_width()));
                });
                field(ui, w, "Camera:", |ui| {
                    for (ccd, name) in [(false, "CMOS"), (true, "CCD")] {
                        if ui.selectable_label(f.ccd == ccd, name).clicked() {
                            f.ccd = ccd;
                        }
                    }
                });
            });
        });
        let bar = self.run_bar(id, if f.found.is_some() { 1.0 } else { 0.0 });
        progress_column(
            ui,
            ("moving", id),
            &f.log,
            |ui| {
                ui.add(bar);
            },
            |ui| {
                let read = f.found.is_some();
                let ready = f.rows.iter().any(|r| r.report) && !f.observer.trim().is_empty() && !f.aperture.trim().is_empty();
                let mut act = |text: &str, main: bool, on: bool, key: &str, what: Ask, tip: &str| {
                    let mut button = egui::Button::new(RichText::new(t(text)).color(Color32::WHITE)).min_size(egui::vec2(120.0, 0.0));
                    if main {
                        button = button.fill(qt::HIGHLIGHT);
                    }
                    let r = ui.add_enabled(on && !running, button);
                    self.note_rect(&format!("window.{id}.{key}"), r.rect);
                    if r.clicked() {
                        ask = Some(what);
                    }
                    if !tip.is_empty() {
                        r.on_disabled_hover_text(t(tip));
                    }
                };
                act(
                    "Write the Report",
                    read,
                    read && ready,
                    "report",
                    Ask::Report,
                    "Tick an object, then write the observer and the aperture of the telescope",
                );
                act("Find", !read, !f.folder.trim().is_empty(), "find", Ask::Find, "");
                if running {
                    self.stop_button(ui, &format!("window.{id}.stop"));
                } else if ui.button(t("Close")).clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            },
        );
        ask
    }

    /// The objects found: whether each goes in the report, its name, magnitude and motion.
    fn moving_list(&mut self, ui: &mut egui::Ui, id: u64, f: &mut MovingForm) {
        const ROWS: f32 = 6.0;
        let row = qt::ROW_H + ui.spacing().item_spacing.y;
        let found = f.found.clone();
        egui::ScrollArea::vertical()
            .id_salt(("moving.list", id))
            .max_height(ROWS * row)
            .min_scrolled_height(ROWS * row)
            .auto_shrink([false, false])
            .aside(ui, |ui| {
                let Some(s) = &found else {
                    qt::note(ui, "The objects found are listed here, each with its magnitude and its motion.");
                    return;
                };
                if s.movers.is_empty() {
                    qt::note(ui, "Nothing that moves was found. If you see an object in the film, add it by hand.");
                }
                for (k, m) in s.movers.iter().enumerate() {
                    let Some(r) = f.rows.get_mut(k) else { continue };
                    ui.horizontal(|ui| {
                        qt::check(ui, &mut r.report, "").on_hover_text(t("Whether it goes in the report"));
                        let text = RichText::new(format!("{}", k + 1)).color(colour(m));
                        let b = ui.add_sized([26.0, qt::ROW_H], egui::Button::selectable(f.chosen == Some(k), text));
                        self.note_rect(&format!("window.{id}.object.{k}"), b.rect);
                        if b.on_hover_text(t("Shows this object enlarged")).clicked() {
                            f.chosen = Some(k);
                        }
                        if m.name.is_empty() {
                            let edit = egui::TextEdit::singleline(&mut r.name).char_limit(7);
                            ui.add_sized([170.0, qt::ROW_H], edit).on_hover_text(t(
                                "It is not among the known objects: a name of your own of up to 7 letters and digits, for the report",
                            ));
                        } else {
                            let name = qt::elide(ui, &m.name, 170.0);
                            let left = egui::Layout::left_to_right(egui::Align::Center);
                            let r = ui.allocate_ui_with_layout(Vec2::new(170.0, qt::ROW_H), left, |ui| {
                                ui.set_min_width(170.0);
                                ui.label(name)
                            });
                            r.inner.on_hover_text(&m.name);
                        }
                        let good = m.seen.iter().filter(|v| v.good).count();
                        let mut tip = format!(
                            "G {:.2} \u{b1} {:.2}\n{}",
                            m.mag,
                            m.mag_err,
                            t("Measured on %1 images").replace("%1", &good.to_string())
                        );
                        if let Some((x, y)) = m.away {
                            tip += &format!("\nO-C {x:+.2}\" {y:+.2}\"");
                        }
                        ui.add_sized([56.0, qt::ROW_H], egui::Label::new(format!("G {:.1}", m.mag))).on_hover_text(&tip);
                        ui.label(format!("{:.1}\"/h {}", m.motion, crate::solarwin::compass(m.direction))).on_hover_text(&tip);
                    });
                }
            });
        if found.as_ref().is_some_and(|s| s.unasked) {
            let text = "The archive of the known objects did not answer: an object called unknown here may be a known one. Press Find again later.";
            ui.add(egui::Label::new(RichText::new(t(text)).color(Color32::from_rgb(0xff, 0xc0, 0x4a))).wrap());
        }
        ui.horizontal(|ui| {
            let r = ui.add_enabled(found.is_some(), egui::Button::selectable(f.adding, t("Add by Hand")));
            self.note_rect(&format!("window.{id}.add"), r.rect);
            let r = r.on_hover_text(t("For an object the search has missed: click it on two images, as far apart in time as you can"));
            if r.clicked() {
                f.adding = !f.adding;
                f.half = None;
                f.playing = false;
            }
            if !f.given.is_empty() {
                let text = t("Forget the Ones by Hand (%1)").replace("%1", &f.given.len().to_string());
                if ui.button(text).clicked() {
                    f.given.clear();
                }
            }
        });
    }
}

/// The picture of an image laid on the reference one.
fn turned_picture(tex: egui::TextureId, i: &Tied, (w, h): (usize, usize), top_down: bool, at: &dyn Fn((f64, f64)) -> Pos2) -> egui::Mesh {
    let mut mesh = egui::Mesh::with_texture(tex);
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let pos = at(i.to_reference((x * w as f64, y * h as f64)));
        let v = if top_down { y } else { 1.0 - y };
        mesh.vertices.push(egui::epaint::Vertex { pos, uv: Pos2::new(x as f32, v as f32), color: Color32::WHITE });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    mesh
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_engine::moving::Sighting;

    fn found() -> Moving {
        let images = (0..4)
            .map(|k| Tied {
                file: format!("n_{k}.fit").into(),
                jd: f64::from(k),
                way: [1.0, 0.0, f64::from(k), 0.0, 1.0, 0.0],
                ..Tied::default()
            })
            .collect();
        let seen = |x: f64| {
            (0..4)
                .map(|k| Sighting { image: k, jd: k as f64, x: x + 11.0 * k as f64, y: 50.0, good: k != 2, ..Sighting::default() })
                .collect()
        };
        let movers =
            vec![Mover { name: "(4) Vesta".into(), seen: seen(20.0), ..Mover::default() }, Mover { seen: seen(100.0), ..Mover::default() }];
        Moving { images, movers, size: (300, 200), scale: 1.0, ..Moving::default() }
    }

    #[test]
    fn an_object_is_chosen_with_a_click_and_another_given_with_two() {
        let mut f = MovingForm { folder: "C:/night".into(), ..MovingForm::default() };
        f.take(found());
        assert_eq!((f.rows[0].name.as_str(), f.rows[1].name.as_str(), f.chosen), ("", "AST001", Some(0)));
        // the image that does not count: the place is between the others
        f.at = 2;
        assert_eq!(place_at(&found(), &found().movers[1], 2), Some((120.0, 50.0)));
        assert!(!f.click((121.0, 51.0), 5.0) && f.chosen == Some(1));
        f.click((250.0, 150.0), 5.0);
        assert_eq!(f.chosen, None);
        f.adding = true;
        assert!(!f.click((10.0, 20.0), 5.0) && f.at == 0, "the other end of the night is shown");
        assert!(f.click((30.0, 20.0), 5.0) && !f.adding);
        assert!(f.line().contains("\"-at=n_2.fit,12.00,20.00,n_0.fit,30.00,20.00\""), "{}", f.line());
    }

    #[test]
    fn the_report_names_what_is_ticked() {
        let mut f = MovingForm { folder: "C:/night".into(), observer: "A. B".into(), aperture: "0,25".into(), ..MovingForm::default() };
        f.take(found());
        f.rows[1].name = "FT7".into();
        let line = f.report_line();
        assert!(line.contains("-only=1,2 \"-name=2:FT7\"") && line.contains("-aperture=0.25") && line.contains("-obscode=XXX"), "{line}");
        f.rows[1].report = false;
        assert!(f.report_line().ends_with("-only=1"));
        // found again, the unknown object keeps its name
        f.take(found());
        assert_eq!(f.rows[1].name, "FT7");
    }
}
