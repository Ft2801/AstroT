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

//! The Compare Images window: two open images on one canvas, with the same zoom, pan and
//! stretch. Swipe shows A left of a line that can be dragged and B right of it; Side by side
//! shows them in two halves that move together; Difference shows |A - B|. An image B of another
//! size is drawn over the area of A, and resampled on its grid for the difference.

use egui::{Color32, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, MAX_VIEW_SIDE, ViewTex};
use crate::qt;
use crate::state::WindowKind;
use crate::viewzoom::ZoomAsk;
use astrot_stretch::display::{DisplayMode, DisplayOptions};

/// What the Compare Images window holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompareForm {
    /// The image on the left of the line (and the reference of the stretch).
    pub a: Option<u64>,
    /// The image on the right of the line.
    pub b: Option<u64>,
    /// The state of each image in its history, as `Document::image_at` counts them; `None` is
    /// the image of now.
    #[serde(default)]
    pub a_step: Option<usize>,
    #[serde(default)]
    pub b_step: Option<usize>,
    /// 0 Swipe, 1 Side by side, 2 Difference.
    pub mode: usize,
    /// 0 Linear, 1 AutoStretch of A for both, 2 one for each image.
    pub stretch: usize,
    /// Where the line of the swipe is, as a fraction of the width of the canvas.
    pub split: f32,
    /// Screen points per image pixel; 0 fits the image to the canvas.
    pub zoom: f32,
    /// How far the centre of the image is from the centre of its canvas.
    pub pan: [f32; 2],
}

impl Default for CompareForm {
    fn default() -> Self {
        Self { a: None, b: None, a_step: None, b_step: None, mode: 0, stretch: 1, split: 0.5, zoom: 0.0, pan: [0.0, 0.0] }
    }
}

const MODES: [&str; 3] = ["Swipe", "Side by side", "Difference"];
const STRETCHES: [&str; 3] = ["Linear", "AutoStretch", "AutoStretch of each image"];

/// |a - b| per channel on the grid of `a`; `b` is read bilinearly when its size differs and a
/// mono image is repeated in the channels of a colour one.
pub(crate) fn difference(a: &astrot_core::Image, b: &astrot_core::Image) -> Option<astrot_core::Image> {
    let (w, h) = (a.width(), a.height());
    let (bw, bh) = (b.width(), b.height());
    if w == 0 || h == 0 || bw == 0 || bh == 0 {
        return None;
    }
    let nc = a.channels().max(b.channels());
    let pa: Vec<&[f32]> = a.planes().collect();
    let pb: Vec<&[f32]> = b.planes().collect();
    let same = (w, h) == (bw, bh);
    let (sx, sy) = (bw as f32 / w as f32, bh as f32 / h as f32);
    let read_b = |c: usize, x: usize, y: usize| -> f32 {
        let p = pb[c.min(pb.len() - 1)];
        if same {
            return p[y * bw + x];
        }
        let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, (bw - 1) as f32);
        let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, (bh - 1) as f32);
        let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(bw - 1), (y0 + 1).min(bh - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let top = p[y0 * bw + x0] * (1.0 - tx) + p[y0 * bw + x1] * tx;
        let bottom = p[y1 * bw + x0] * (1.0 - tx) + p[y1 * bw + x1] * tx;
        top * (1.0 - ty) + bottom * ty
    };
    let mut data = vec![0.0f32; w * h * nc];
    crate::parx::chunks_mut_enum(&mut data[..], w, |row, out| {
        let (c, y) = (row / h, row % h);
        let pa_c = pa[c.min(pa.len() - 1)];
        for (x, o) in out.iter_mut().enumerate() {
            *o = (pa_c[y * w + x] - read_b(c, x, y)).abs();
        }
    });
    let mut img = astrot_core::Image::from_planar(w, h, nc, data).ok()?;
    img.meta.display_top_down = a.meta.display_top_down;
    Some(img)
}

/// The rectangle of an image of `size` pixels in `canvas` at `zoom` (0 fits) and `pan`.
fn placed(canvas: Rect, size: Vec2, zoom: f32, pan: [f32; 2]) -> (Rect, f32) {
    let fit = (canvas.width() / size.x).min(canvas.height() / size.y);
    let z = if zoom > 0.0 { zoom } else { fit };
    (Rect::from_center_size(canvas.center() + Vec2::new(pan[0], pan[1]), size * z), z)
}

impl AstroTApp {
    pub(crate) fn open_compare(&mut self) {
        if let Some(existing) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Compare(_))).map(|w| w.id) {
            self.state.activate(existing);
            return;
        }
        // A is the active image and B the last other one opened.
        let a = self.state.active_doc();
        let b = self.session.docs.iter().rev().map(|d| d.id).find(|d| Some(*d) != a);
        let mut form = CompareForm { a: a.or(b), b: if a.is_some() { b } else { None }, ..CompareForm::default() };
        // One image alone is compared with itself before its last step.
        if form.b.is_none()
            && let Some(d) = form.a.and_then(|d| self.session.doc(d)).filter(|d| !d.undo.is_empty())
        {
            (form.b, form.a_step, form.stretch) = (Some(d.id), Some(d.current_step() - 1), 2);
        }
        self.state.add_window("Compare Images", WindowKind::Compare(Box::new(form)), [1040.0, 660.0]);
    }

    /// The window on the state `step` of `doc`, on the left, and the same image as it is now.
    pub(crate) fn open_compare_step(&mut self, doc: u64, step: usize, with: Option<usize>) {
        self.open_compare();
        if let Some(w) = self.state.windows.iter_mut().find(|w| matches!(w.kind, WindowKind::Compare(_)))
            && let WindowKind::Compare(f) = &mut w.kind
        {
            if (f.a, f.b) != (Some(doc), Some(doc)) {
                (f.zoom, f.pan) = (0.0, [0.0, 0.0]);
            }
            (f.a, f.b, f.a_step, f.b_step) = (Some(doc), Some(doc), Some(step), with);
            // before and after a stretch need a stretch each
            if f.stretch == 1 {
                f.stretch = 2;
            }
        }
    }

    /// The texture of `doc` drawn with `tables` (or its own linear view), cached in `slot`.
    fn compare_texture(&mut self, ctx: &egui::Context, slot: u64, key: String, img: &astrot_core::Image, tables: Option<&[Vec<u8>]>) {
        if self.aux_textures.get(&slot).is_some_and(|t| t.key == key) {
            return;
        }
        let options = DisplayOptions {
            mode: if tables.is_some() { DisplayMode::AutoStretch } else { DisplayMode::Linear },
            max_width: MAX_VIEW_SIDE,
            max_height: MAX_VIEW_SIDE,
            ..Default::default()
        };
        let rendered = astrot_stretch::display::render_with_tables(img, &options, tables);
        if rendered.width == 0 || rendered.height == 0 {
            return;
        }
        let dims = [rendered.width, rendered.height];
        let color = crate::mdi::color_image(dims, &rendered.rgba);
        let tex = ctx.load_texture(format!("compare-{slot}"), color, egui::TextureOptions::LINEAR);
        self.aux_textures.insert(slot, ViewTex { key, tex, image_size: [img.width(), img.height()], layers: None });
    }

    pub(crate) fn compare_window_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(WindowKind::Compare(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        qt::style(ui);
        let docs: Vec<(u64, String)> =
            crate::parx::map_collect(&self.session.docs[..], |d| (d.id, d.title.trim_end_matches('*').to_string()));
        // An image that was closed leaves its side empty.
        for side in [&mut f.a, &mut f.b] {
            if side.is_some_and(|d| !docs.iter().any(|(i, _)| *i == d)) {
                *side = None;
            }
        }
        // A step that left the history shows the image of now.
        for (side, step) in [(f.a, &mut f.a_step), (f.b, &mut f.b_step)] {
            if side.and_then(|d| self.session.doc(d)).is_none_or(|d| d.state_at(*step).is_none()) {
                *step = None;
            }
        }
        let options: Vec<(String, String)> = docs.iter().map(|(d, t)| (d.to_string(), t.clone())).collect();
        let h = ui.available_height();
        let mut canvas = Rect::NOTHING;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(250.0 + qt::column_extra(ui));
                ui.set_min_height(h);
                for (label, key, side, step) in [("Image A:", "a", &mut f.a, &mut f.a_step), ("Image B:", "b", &mut f.b, &mut f.b_step)] {
                    qt::row(ui, |ui| qt::label(ui, label));
                    let mut s = side.map(|d| d.to_string()).unwrap_or_default();
                    if qt::combo(ui, ("compare", id, key), &mut s, &options, 240.0) {
                        (*side, *step) = (s.parse().ok(), None);
                    }
                    let Some(d) = side.and_then(|d| self.session.doc(d)).filter(|d| !d.undo.is_empty() || !d.redo.is_empty()) else {
                        continue;
                    };
                    let now = d.current_step();
                    let states = crate::app::state_names(d).into_iter().filter(|(i, _)| *i != now).map(|(i, n)| (i.to_string(), n));
                    let states: Vec<(String, String)> = std::iter::once((String::new(), "Now".to_string())).chain(states).collect();
                    let mut s = step.filter(|s| *s != now).map(|s| s.to_string()).unwrap_or_default();
                    qt::row(ui, |ui| qt::label(ui, "Step:"));
                    if qt::combo(ui, ("compare", id, key, "step"), &mut s, &states, 240.0) {
                        *step = s.parse().ok();
                    }
                }
                if qt::button(ui, "Swap A/B", false).clicked() {
                    std::mem::swap(&mut f.a, &mut f.b);
                    std::mem::swap(&mut f.a_step, &mut f.b_step);
                }
                ui.add_space(qt::SPACING);
                let pick = |ui: &mut egui::Ui, label: &str, key: &str, names: &[&str], value: &mut usize| {
                    qt::row(ui, |ui| qt::label(ui, label));
                    let opts: Vec<(String, String)> = names.iter().enumerate().map(|(i, n)| (i.to_string(), n.to_string())).collect();
                    let mut s = value.to_string();
                    if qt::combo(ui, ("compare", id, key), &mut s, &opts, 240.0) {
                        *value = s.parse().unwrap_or(0);
                    }
                };
                pick(ui, "Mode:", "mode", &MODES, &mut f.mode);
                pick(ui, "Stretch:", "stretch", &STRETCHES, &mut f.stretch);
                ui.add_space(qt::SPACING);
                let sizes: Vec<(usize, usize)> = [(f.a, f.a_step), (f.b, f.b_step)]
                    .iter()
                    .filter_map(|(d, step)| d.and_then(|d| self.session.doc(d)).and_then(|d| d.state_at(*step)))
                    .map(|i| i.size())
                    .collect();
                if docs.len() < 2 && self.session.docs.iter().all(|d| d.undo.is_empty() && d.redo.is_empty()) {
                    let text = egui::RichText::new(crate::l10n::t("Open at least two images to compare them.")).color(Color32::WHITE);
                    ui.add(egui::Label::new(text).selectable(false));
                } else if let [sa, sb] = sizes[..]
                    && sa != sb
                {
                    ui.label(
                        egui::RichText::new(crate::l10n::t("Image B has another size: it is shown scaled to the size of Image A."))
                            .color(qt::HIGHLIGHT),
                    );
                }
                ui.label(egui::RichText::new(crate::l10n::t(match f.mode {
                    0 => "Drag the line to move it, drag elsewhere to pan, use the wheel to zoom.",
                    _ => "Drag to pan, use the wheel to zoom.",
                })));
            });
            ui.vertical(|ui| {
                let size = (ui.available_size() - egui::vec2(0.0, qt::ROW_H + qt::SPACING)).max(egui::vec2(220.0, 160.0));
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                canvas = rect;
                let shown = f.a.and_then(|d| self.session.doc(d)).and_then(|d| d.state_at(f.a_step));
                let of = shown.map(|i| Vec2::new(i.size().0 as f32, i.size().1 as f32));
                let half = Rect::from_min_size(rect.min, egui::vec2(rect.width() / 2.0 - 2.0, rect.height()));
                let scale = of.map_or(1.0, |s| placed(if f.mode == 1 { half } else { rect }, s, f.zoom, f.pan).1);
                let mut to = |zoom: f32| {
                    f.pan = f.pan.map(|p| p * zoom / scale);
                    f.zoom = zoom;
                };
                match crate::viewzoom::zoom_bar(ui, scale).1 {
                    Some(ZoomAsk::Step(by)) => to((scale * by).clamp(0.02, 64.0)),
                    Some(ZoomAsk::Actual) => to(1.0),
                    Some(ZoomAsk::Fit) => (f.zoom, f.pan) = (0.0, [0.0, 0.0]),
                    None => {}
                }
            });
        });
        self.compare_canvas(ui, id, canvas, &mut f);
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Compare(f);
        }
    }

    fn compare_canvas(&mut self, ui: &mut egui::Ui, id: u64, rect: Rect, f: &mut CompareForm) {
        self.note_rect(&format!("window.{id}.canvas"), rect);
        ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(26, 26, 26));
        let (Some(a), Some(b)) = (f.a, f.b) else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                crate::l10n::t("Choose Image A and Image B."),
                egui::FontId::proportional(crate::theme::TEXT),
                Color32::WHITE,
            );
            return;
        };
        let (Some(da), Some(db)) = (self.session.doc(a), self.session.doc(b)) else { return };
        let (Some(ia), Some(ib)) = (da.state_at(f.a_step), db.state_at(f.b_step)) else { return };
        let version = |d: &crate::session::Document, step: Option<usize>| match step {
            Some(s) => format!("{}s{s}", d.revision),
            None => d.revision.to_string(),
        };
        let (rev_a, rev_b) = (version(da, f.a_step), version(db, f.b_step));
        // The same image twice is told apart by its steps.
        let named = |d: &crate::session::Document, step: Option<usize>| {
            let title = d.title.trim_end_matches('*');
            let step = step.and_then(|s| crate::app::state_names(d).into_iter().find(|(i, _)| *i == s)).map(|(_, n)| n);
            match step {
                Some(n) => format!("{title}, {n}"),
                None if a == b => format!("{title}, {}", crate::l10n::t("Now")),
                None => title.to_string(),
            }
        };
        let (name_a, name_b) = (named(da, f.a_step), named(db, f.b_step));
        let size = Vec2::new(ia.size().0 as f32, ia.size().1 as f32);
        let (uv_a, uv_b) = (crate::theme::image_uv(ia.top_down()), crate::theme::image_uv(ib.top_down()));
        let ctx = ui.ctx().clone();
        let base = id ^ (5u64 << 59);
        let st = f.stretch;
        let (slot_a, slot_b, slot_d) = (base, base ^ 1, base ^ 2);
        let key_d = format!("diff:{a}:{rev_a}:{b}:{rev_b}:{st}");
        let (key_a, key_b) = (format!("a:{a}:{rev_a}:{st}"), format!("b:{b}:{rev_b}:{st}:{a}:{rev_a}"));
        let wanted = if f.mode == 2 { vec![(slot_d, &key_d)] } else { vec![(slot_a, &key_a), (slot_b, &key_b)] };
        // The images are read again only when one of them, or the stretch, has changed.
        if wanted.iter().any(|(slot, key)| self.aux_textures.get(slot).is_none_or(|t| t.key != **key)) {
            let read = |s: crate::session::Shown| s.with(|i| crate::viewcolor::on_screen(i).into_owned());
            let (Some(img_a), Some(img_b)) = (read(ia), read(ib)) else {
                // back to the images of now, which are always there
                (f.a_step, f.b_step) = (None, None);
                self.session.log(crate::session::LogLevel::Error, crate::l10n::t("This step cannot be read back from the disk."));
                return;
            };
            // One stretch for both: the tables of A, read by B and by the difference too.
            let tables = (st > 0).then(|| {
                let opt = DisplayOptions { mode: DisplayMode::AutoStretch, ..Default::default() };
                astrot_stretch::display::tables(&img_a, &opt)
            });
            if f.mode != 2 {
                self.compare_texture(&ctx, slot_a, key_a, &img_a, tables.as_deref());
                let own = (st == 2).then(|| {
                    let opt = DisplayOptions { mode: DisplayMode::AutoStretch, ..Default::default() };
                    astrot_stretch::display::tables(&img_b, &opt)
                });
                self.compare_texture(&ctx, slot_b, key_b, &img_b, own.or(tables).as_deref());
            } else if let Some(diff) = difference(&img_a, &img_b) {
                self.compare_texture(&ctx, slot_d, key_d, &diff, tables.as_deref());
            }
        }
        // The canvas of each image: the whole area, or one half of it side by side.
        let halves = f.mode == 1;
        let left = if halves { Rect::from_min_max(rect.min, Pos2::new(rect.center().x - 2.0, rect.max.y)) } else { rect };
        let right = if halves { Rect::from_min_max(Pos2::new(rect.center().x + 2.0, rect.min.y), rect.max) } else { rect };
        let resp = ui.interact(rect, egui::Id::unique(("compare.canvas", id)), egui::Sense::drag());
        let split_x = rect.left() + rect.width() * f.split;
        let grab_key = egui::Id::unique(("compare.grab", id));
        if resp.drag_started() {
            let on_line = f.mode == 0 && ui.input(|i| i.pointer.press_origin()).is_some_and(|p| (p.x - split_x).abs() <= 8.0);
            ui.data_mut(|d| d.insert_temp(grab_key, on_line));
        }
        let on_line: bool = ui.data(|d| d.get_temp(grab_key)).unwrap_or(false);
        if resp.dragged() {
            if on_line {
                if let Some(p) = resp.interact_pointer_pos() {
                    f.split = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                }
            } else {
                let d = resp.drag_delta();
                f.pan = [f.pan[0] + d.x, f.pan[1] + d.y];
            }
        }
        if let Some(p) = resp.hover_pos() {
            let wheel: f32 = ui.input(|i| {
                i.raw.events.iter().filter_map(|e| if let egui::Event::MouseWheel { delta, .. } = e { Some(delta.y) } else { None }).sum()
            });
            if wheel != 0.0 {
                let area = if halves && p.x > rect.center().x { right } else { left };
                let (_, z) = placed(area, size, f.zoom, f.pan);
                let nz = (z * if wheel > 0.0 { 1.1 } else { 1.0 / 1.1 }).clamp(0.02, 64.0);
                // The pixel under the cursor stays under it.
                let c = area.center() + Vec2::new(f.pan[0], f.pan[1]);
                let off = (p - c) * (nz / z);
                let np = p - off - area.center();
                f.pan = [np.x, np.y];
                f.zoom = nz;
            }
            if f.mode == 0 && (p.x - split_x).abs() <= 8.0 {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
        }
        let painter = ui.painter().with_clip_rect(rect);
        let tex = |slot: u64| self.aux_textures.get(&slot).map(|t| t.tex.id());
        let (ra, _) = placed(left, size, f.zoom, f.pan);
        let (rb, _) = placed(right, size, f.zoom, f.pan);
        let label = |p: &egui::Painter, at: Pos2, align: egui::Align2, text: &str, width: f32| {
            let font = egui::FontId::proportional(crate::theme::TEXT);
            let galley = p.layout_no_wrap(qt::elide_in(p, text, font.clone(), width - 24.0), font, Color32::WHITE);
            let r = align.anchor_size(at, galley.size()).expand(4.0);
            p.rect_filled(r, 3.0, Color32::from_black_alpha(170));
            p.galley(r.min + Vec2::splat(4.0), galley, Color32::WHITE);
        };
        match f.mode {
            0 => {
                let line = rect.left() + rect.width() * f.split;
                if let Some(t) = tex(slot_a) {
                    let clip = Rect::from_min_max(rect.min, Pos2::new(line, rect.max.y));
                    painter.with_clip_rect(clip).image(t, ra, uv_a, Color32::WHITE);
                }
                if let Some(t) = tex(slot_b) {
                    let clip = Rect::from_min_max(Pos2::new(line, rect.min.y), rect.max);
                    painter.with_clip_rect(clip).image(t, ra, uv_b, Color32::WHITE);
                }
                painter.vline(line, rect.y_range(), egui::Stroke::new(2.0, qt::HIGHLIGHT));
                painter.circle_filled(Pos2::new(line, rect.center().y), 7.0, qt::HIGHLIGHT);
                label(&painter, rect.left_top() + Vec2::splat(8.0), egui::Align2::LEFT_TOP, &format!("A: {name_a}"), rect.width() / 2.0);
                label(
                    &painter,
                    rect.right_top() + Vec2::new(-8.0, 8.0),
                    egui::Align2::RIGHT_TOP,
                    &format!("B: {name_b}"),
                    rect.width() / 2.0,
                );
            }
            1 => {
                if let Some(t) = tex(slot_a) {
                    painter.with_clip_rect(left).image(t, ra, uv_a, Color32::WHITE);
                }
                if let Some(t) = tex(slot_b) {
                    painter.with_clip_rect(right).image(t, rb, uv_b, Color32::WHITE);
                }
                painter.vline(rect.center().x, rect.y_range(), egui::Stroke::new(1.0, Color32::from_gray(80)));
                label(&painter, left.left_top() + Vec2::splat(8.0), egui::Align2::LEFT_TOP, &format!("A: {name_a}"), rect.width() / 2.0);
                label(&painter, right.left_top() + Vec2::splat(8.0), egui::Align2::LEFT_TOP, &format!("B: {name_b}"), rect.width() / 2.0);
            }
            _ => {
                if let Some(t) = tex(slot_d) {
                    painter.image(t, ra, uv_a, Color32::WHITE);
                }
                label(
                    &painter,
                    rect.left_top() + Vec2::splat(8.0),
                    egui::Align2::LEFT_TOP,
                    &format!("|A - B|: {name_a} - {name_b}"),
                    rect.width(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// The steps of a history keep their number and their picture through undo, redo and the
    /// steps that leave the undo list, and a step done again keeps its settings.
    #[test]
    fn the_states_of_an_image_are_compared_with_the_image_of_now() {
        let mut app = AstroTApp::new().without_splash();
        let img = astrot_core::Image::from_planar(4, 2, 1, vec![0.25; 8]).unwrap();
        let doc = app.session.add_image("m31.fit", img, None);
        app.show_doc(doc);
        app.session.apply(doc, "neg", &serde_json::json!({})).unwrap();
        let (_, asinh) = app.session.engine.parse_words("asinh", &["37".to_string()]).unwrap();
        app.session.apply(doc, "asinh", &asinh).unwrap();
        let value = |app: &AstroTApp, step| app.session.doc(doc).unwrap().state_at(step).and_then(|s| s.with(|i| i.data()[0]));
        let last = value(&app, None).unwrap();
        assert_eq!((value(&app, Some(0)), value(&app, Some(1)), value(&app, Some(2))), (Some(0.25), Some(0.75), Some(last)));
        assert_eq!(value(&app, Some(3)), None);
        let entry = app.session.doc(doc).unwrap().history[1].clone();
        app.session.undo(doc).unwrap();
        app.session.undo(doc).unwrap();
        assert_eq!((value(&app, Some(0)), value(&app, Some(1)), value(&app, Some(2))), (Some(0.25), Some(0.75), Some(last)));
        assert_eq!(crate::app::state_names(app.session.doc(doc).unwrap()).len(), 3);
        app.session.redo(doc).unwrap();
        app.session.redo(doc).unwrap();
        assert_eq!(app.session.doc(doc).unwrap().history[1], entry);
        // one image alone opens against its last step
        app.open_compare();
        let form = |app: &AstroTApp| {
            let kind = app.state.windows.iter().map(|w| &w.kind).find(|k| matches!(k, WindowKind::Compare(_)));
            if let Some(WindowKind::Compare(f)) = kind { (**f).clone() } else { CompareForm::default() }
        };
        let f = form(&app);
        assert_eq!((f.a, f.a_step, f.b, f.b_step), (Some(doc), Some(1), Some(doc), None));
        app.open_compare_step(doc, 0, None);
        assert_eq!(form(&app).a_step, Some(0));
        // the first state leaves the list: the others keep their number
        let d = app.session.doc_mut(doc).unwrap();
        d.undo.remove(0);
        d.dropped = 1;
        assert_eq!((value(&app, Some(0)), value(&app, Some(1)), value(&app, Some(2))), (None, Some(0.75), Some(last)));
    }

    #[test]
    fn difference_of_equal_images_is_zero_and_of_scaled_b_follows_a() {
        let a = astrot_core::Image::from_planar(4, 2, 1, vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]).unwrap();
        let d = difference(&a, &a).unwrap();
        assert!(d.data().iter().all(|v| *v == 0.0));
        // a flat B of half the size: |a - 0.5| everywhere, on the grid of A
        let b = astrot_core::Image::from_planar(2, 1, 1, vec![0.5, 0.5]).unwrap();
        let d = difference(&a, &b).unwrap();
        assert_eq!((d.width(), d.height()), (4, 2));
        let want = [0.4f32, 0.3, 0.2, 0.1, 0.0, 0.1, 0.2, 0.3];
        assert!(d.data().iter().zip(want).all(|(v, w)| (v - w).abs() < 1e-6));
        // a mono B against a colour A: repeated in the three channels
        let rgb = astrot_core::Image::from_planar(1, 1, 3, vec![0.2, 0.4, 0.6]).unwrap();
        let mono = astrot_core::Image::from_planar(1, 1, 1, vec![0.4]).unwrap();
        let d = difference(&rgb, &mono).unwrap();
        assert_eq!(d.channels(), 3);
        assert!(d.data().iter().zip([0.2f32, 0.0, 0.2]).all(|(v, w)| (v - w).abs() < 1e-6));
    }
}
