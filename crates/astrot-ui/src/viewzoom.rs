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

//! The zoom of the image windows for the canvases inside the tools: fitted to the area until the
//! user zooms, a wheel notch zooms by 1.25 about the cursor (a trackpad by 0.8 % a pixel), the
//! view is dragged around.

use egui::{Pos2, Rect, Vec2};

/// Zoom and pan of one canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewZoom {
    /// Screen pixels per image pixel when not fitted.
    pub zoom: f32,
    /// Offset of the centre of the image from the centre of the area, in image pixels.
    pub pan: Vec2,
    /// The image follows the size of the area.
    pub fit: bool,
}

impl Default for ViewZoom {
    fn default() -> Self {
        Self { zoom: 1.0, pan: Vec2::ZERO, fit: true }
    }
}

/// The zoom factor of the wheel events of this frame, as the image windows read them.
pub fn wheel_factor(ui: &egui::Ui) -> f32 {
    ui.input(|i| {
        i.raw.events.iter().fold(1.0f32, |f, e| match e {
            egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } if delta.y != 0.0 => {
                f * if delta.y > 0.0 { 1.0 + delta.y * 0.008 } else { 1.0 / (1.0 - delta.y * 0.008) }
            }
            egui::Event::MouseWheel { delta, .. } if delta.y != 0.0 => f * if delta.y > 0.0 { 1.25 } else { 1.0 / 1.25 },
            _ => f,
        })
    })
}

impl ViewZoom {
    /// The scale (screen pixels per image pixel) for an image of `size` in `area`.
    pub fn scale(&self, area: Rect, size: Vec2) -> f32 {
        if self.fit { (area.width() / size.x).min(area.height() / size.y).max(1e-4) } else { self.zoom }
    }

    /// The rectangle the image takes on the screen.
    pub fn image_rect(&self, area: Rect, size: Vec2) -> Rect {
        let s = self.scale(area, size);
        let centre = if self.fit { area.center() } else { area.center() - self.pan * s };
        Rect::from_center_size(centre, size * s)
    }

    /// Zoom by `factor` about the screen point `at`.
    pub fn zoom_about(&mut self, area: Rect, size: Vec2, at: Pos2, factor: f32) {
        let s = self.scale(area, size);
        let rect = self.image_rect(area, size);
        let img_pt = (at - rect.center()) / s;
        let nz = (s * factor).clamp(0.01, 120.0);
        let new_centre = at - img_pt * nz;
        self.fit = false;
        self.zoom = nz;
        self.pan = (area.center() - new_centre) / nz;
    }

    /// The zoom bar under the picture; `unit` is the pixels of the picture per image pixel.
    pub fn bar(&mut self, ui: &mut egui::Ui, area: Rect, size: Vec2, unit: f32) {
        let scale = self.scale(area, size);
        match zoom_bar(ui, scale * unit).1 {
            Some(ZoomAsk::Step(f)) => self.zoom_about(area, size, area.center(), f),
            Some(ZoomAsk::Fit) => *self = Self::default(),
            Some(ZoomAsk::Actual) => self.zoom_about(area, size, area.center(), 1.0 / (scale * unit).max(1e-4)),
            None => {}
        }
    }

    /// The wheel over the area zooms, a drag of `pan_drag` moves the view.
    pub fn interact(&mut self, ui: &egui::Ui, resp: &egui::Response, area: Rect, size: Vec2, pan_drag: bool) {
        if pan_drag {
            let d = resp.drag_delta();
            if d != Vec2::ZERO {
                let s = self.scale(area, size);
                if self.fit {
                    self.zoom = s;
                    self.fit = false;
                }
                self.pan -= d / s;
            }
        }
        if let Some(pos) = resp.hover_pos() {
            let f = wheel_factor(ui);
            if (f - 1.0).abs() > 1e-9 {
                self.zoom_about(area, size, pos, f);
            }
        }
    }
}

/// The zoom and the pan of the preview canvas of the window `id`, kept in the memory of the
/// interface so the buttons of the dialog reach them (`tstar.view.zoom`, `tstar.view.pan`).
/// The wheel zooms about the pointer, a drag moves the picture, a double click fits it again and a
/// zoom set by the buttons is about the centre. `fit` is the scale that shows the whole picture,
/// `bounds` the limits of the zoom (never above the fit). With `tool` a click or a drag of the left
/// button belongs to the tool of the canvas, and `pan` is the distance dragged to move the view.
#[allow(clippy::too_many_arguments)]
pub fn canvas_view(
    ui: &egui::Ui,
    id: u64,
    resp: &egui::Response,
    size: Vec2,
    fit: f32,
    bounds: (f32, f32),
    pan: Vec2,
    tool: bool,
) -> (f32, Vec2) {
    let key = |k: &'static str| egui::Id::unique((k, id));
    let (zoom_key, pan_key, now_key) = (key("tstar.view.zoom"), key("tstar.view.pan"), key("tstar.view.zoom_now"));
    let area = resp.rect;
    let double = !tool && resp.hovered() && ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary));
    if double {
        ui.data_mut(|d| {
            d.remove::<f32>(zoom_key);
            d.remove::<Vec2>(pan_key);
        });
    }
    let (low, high) = (bounds.0.min(fit), bounds.1.max(fit));
    let (set, shift, last) =
        ui.data(|d| (d.get_temp::<f32>(zoom_key), d.get_temp::<Vec2>(pan_key).unwrap_or_default(), d.get_temp::<f32>(now_key)));
    let mut set = set.map(|z| z.clamp(low, high));
    let mut zoom = set.unwrap_or(fit);
    let mut shift = shift;
    if let Some(last) = last.filter(|l| *l > 0.0 && set.is_some()) {
        shift *= zoom / last;
    }
    if resp.hovered()
        && let Some(at) = ui.input(|i| i.pointer.hover_pos())
    {
        let factor = wheel_factor(ui);
        if (factor - 1.0).abs() > 1e-6 {
            let new = (zoom * factor).clamp(low, high);
            let centre = area.center() + shift;
            shift = at + (centre - at) * (new / zoom) - area.center();
            zoom = new;
            set = Some(new);
        }
    }
    if !double {
        shift += pan;
    }
    // a strip of the picture always stays on the canvas
    let reach = ((size * zoom + area.size()) / 2.0 - Vec2::splat(40.0)).max(Vec2::ZERO);
    shift = shift.clamp(-reach, reach);
    ui.data_mut(|d| {
        if let Some(z) = set {
            d.insert_temp(zoom_key, z);
        }
        d.insert_temp(pan_key, shift);
        d.insert_temp(now_key, zoom);
    });
    (zoom, shift)
}

/// What the zoom bar of a preview asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoomAsk {
    /// A step in or out about the centre.
    Step(f32),
    /// The whole picture.
    Fit,
    /// One screen pixel per image pixel.
    Actual,
}

/// The zoom bar of every preview, centred under its picture: "Zoom:", "-", "+", "Fit", "1:1" and
/// `scale` as `0.75x`. Gives the places of the four buttons and the one pressed.
pub fn zoom_bar(ui: &mut egui::Ui, scale: f32) -> ([Rect; 4], Option<ZoomAsk>) {
    use crate::qt;
    const BUTTONS: [(&str, f32); 4] = [("-", 30.0), ("+", 30.0), ("Fit", 40.0), ("1:1", 40.0)];
    let font = egui::FontId::proportional(crate::theme::TEXT);
    let width = |t: &str| ui.painter().layout_no_wrap(t.to_string(), font.clone(), egui::Color32::WHITE).size().x;
    let pad = 2.0 * ui.spacing().button_padding.x;
    let widths = BUTTONS.map(|(t, least)| (width(crate::l10n::t(t)) + pad).max(least));
    let (label_w, value_w) = (width(crate::l10n::t("Zoom:")), width("00.00x"));
    let total = label_w + widths.iter().sum::<f32>() + value_w + 5.0 * qt::SPACING;
    let mut places = [Rect::NOTHING; 4];
    let mut ask = None;
    qt::row(ui, |ui| {
        ui.spacing_mut().item_spacing.x = qt::SPACING;
        ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
        qt::label(ui, "Zoom:");
        let asks = [ZoomAsk::Step(0.8), ZoomAsk::Step(1.25), ZoomAsk::Fit, ZoomAsk::Actual];
        for (i, ((text, _), w)) in BUTTONS.into_iter().zip(widths).enumerate() {
            let r = ui
                .add(
                    egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(egui::Color32::WHITE))
                        .min_size(egui::vec2(w, qt::ROW_H)),
                )
                .on_hover_text(crate::l10n::t("Zoom with the wheel, drag to pan, double-click to fit."));
            places[i] = r.rect;
            if r.clicked() {
                ask = Some(asks[i]);
            }
        }
        let (r, _) = ui.allocate_exact_size(egui::vec2(value_w, qt::ROW_H), egui::Sense::hover());
        ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, format!("{scale:.2}x"), font.clone(), egui::Color32::WHITE);
    });
    (places, ask)
}

/// The pixels of the picture drawn in the canvas `id` per pixel of the image, below 1 for a
/// reduced copy.
pub fn set_canvas_unit(ui: &egui::Ui, id: u64, unit: f32) {
    ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tstar.view.unit", id)), unit));
}

/// The zoom bar of a canvas drawn with [`canvas_view`].
pub fn canvas_bar(ui: &mut egui::Ui, id: u64) -> [Rect; 4] {
    let key = |k: &'static str| egui::Id::unique((k, id));
    let zoom_key = key("tstar.view.zoom");
    let (now, unit) = ui.data(|d| (d.get_temp(key("tstar.view.zoom_now")), d.get_temp(key("tstar.view.unit"))));
    let (now, unit): (f32, f32) = (now.unwrap_or(1.0), unit.unwrap_or(1.0));
    let (places, ask) = zoom_bar(ui, now * unit);
    ui.data_mut(|d| match ask {
        Some(ZoomAsk::Step(f)) => {
            d.insert_temp(zoom_key, now * f);
        }
        Some(ZoomAsk::Fit) => {
            d.remove::<f32>(zoom_key);
            d.remove::<Vec2>(key("tstar.view.pan"));
        }
        Some(ZoomAsk::Actual) => {
            d.insert_temp(zoom_key, 1.0 / unit.max(1e-4));
        }
        None => {}
    });
    places
}

/// The triangles of a simple polygon (ear clipping), any winding, concave or not.
pub fn triangulate(pts: &[Pos2]) -> Vec<[usize; 3]> {
    let n = pts.len();
    let mut out = Vec::new();
    if n < 3 {
        return out;
    }
    let area: f32 = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    let ccw = area > 0.0;
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let inside = |p: Pos2, a: Pos2, b: Pos2, c: Pos2| {
        let (d1, d2, d3) = (cross(a, b, p), cross(b, c, p), cross(c, a, p));
        !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
    };
    let mut idx: Vec<usize> = (0..n).collect();
    let mut guard = 0;
    while idx.len() > 3 && guard < 4 * n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for k in 0..m {
            let (ia, ib, ic) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            let turn = cross(a, b, c);
            if (ccw && turn <= 0.0) || (!ccw && turn >= 0.0) {
                continue;
            }
            if idx.iter().any(|&j| j != ia && j != ib && j != ic && inside(pts[j], a, b, c)) {
                continue;
            }
            out.push([ia, ib, ic]);
            idx.remove(k);
            clipped = true;
            break;
        }
        if !clipped {
            // a degenerate rest (collinear or self touching): nothing more to fill
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// The fill of a polygon of any shape, as `QPainterPath` fills a freehand outline.
pub fn fill_polygon(painter: &egui::Painter, pts: &[Pos2], color: egui::Color32) {
    let mut mesh = egui::Mesh::default();
    for p in pts {
        mesh.colored_vertex(*p, color);
    }
    for [a, b, c] in triangulate(pts) {
        mesh.add_triangle(a as u32, b as u32, c as u32);
    }
    if !mesh.indices.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_concave_outline_is_cut_into_its_own_triangles() {
        // an L: area 3, six corners, four triangles
        let l = [(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (1.0, 1.0), (1.0, 2.0), (0.0, 2.0)].map(|(x, y)| Pos2::new(x, y));
        let t = triangulate(&l);
        assert_eq!(t.len(), 4);
        let area: f32 = t
            .iter()
            .map(|[a, b, c]| ((l[*b].x - l[*a].x) * (l[*c].y - l[*a].y) - (l[*b].y - l[*a].y) * (l[*c].x - l[*a].x)).abs() / 2.0)
            .sum();
        assert!((area - 3.0).abs() < 1e-5, "{area}");
        // collinear points fill nothing
        let line = [(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)].map(|(x, y)| Pos2::new(x, y));
        assert!(triangulate(&line).iter().all(|[a, b, c]| {
            let (p, q, r) = (line[*a], line[*b], line[*c]);
            ((q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)).abs() < 1e-6
        }));
    }

    /// One frame of a canvas of 400 x 300 with the pointer at `at`.
    fn canvas_frame(ctx: &egui::Context, at: Pos2, events: Vec<egui::Event>, drag: Vec2) -> (f32, Vec2) {
        let mut out = (0.0, Vec2::ZERO);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
        let mut all = vec![egui::Event::PointerMoved(at)];
        all.extend(events);
        let input = egui::RawInput { screen_rect: Some(screen), events: all, ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            let resp = ui.interact(screen, egui::Id::unique("canvas"), egui::Sense::drag());
            out = canvas_view(ui, 7, &resp, Vec2::new(800.0, 600.0), 0.5, (0.05, 20.0), drag, false);
        });
        output.textures_delta.clear();
        out
    }

    #[test]
    fn the_zoom_bar_is_centred_and_counts_the_pixels_of_the_image() {
        let ctx = egui::Context::default();
        let frame = |events: Vec<egui::Event>| {
            let mut out = ([Rect::NOTHING; 4], 0.0);
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 340.0));
            let mut output = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| {
                let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 300.0), egui::Sense::hover());
                let resp = ui.interact(area, egui::Id::unique("canvas"), egui::Sense::drag());
                // a copy of 800 x 600 of an image of 3200 x 2400
                set_canvas_unit(ui, 9, 0.25);
                let zoom = canvas_view(ui, 9, &resp, Vec2::new(800.0, 600.0), 0.5, (0.05, 40.0), Vec2::ZERO, false).0;
                let places = canvas_bar(ui, 9);
                assert!(places[0].top() >= area.bottom());
                let middle = (places[0].left() + places[3].right()) / 2.0;
                assert!((middle - area.center().x).abs() < 20.0, "{middle}");
                out = (places, zoom);
            });
            output.textures_delta.clear();
            out
        };
        frame(vec![]);
        let (places, zoom) = frame(vec![]);
        assert_eq!(zoom, 0.5);
        let press = |at: Pos2| {
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(at)]);
            frame(vec![button(true)]);
            frame(vec![button(false)]);
            frame(vec![]).1
        };
        assert_eq!(press(places[1].center()), 0.5 * 1.25);
        assert_eq!(press(places[3].center()), 4.0);
        assert_eq!(press(places[2].center()), 0.5);
    }

    #[test]
    fn the_wheel_of_a_canvas_zooms_about_the_pointer_and_a_double_click_fits() {
        let ctx = egui::Context::default();
        let at = Pos2::new(300.0, 100.0);
        assert_eq!(canvas_frame(&ctx, at, vec![], Vec2::ZERO), (0.5, Vec2::ZERO));
        canvas_frame(&ctx, at, vec![], Vec2::ZERO);
        let wheel = |y: f32| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: Vec2::new(0.0, y),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        };
        let centre = Pos2::new(200.0, 150.0);
        let under = |zoom: f32, pan: Vec2| (at - centre - pan) / zoom;
        let (z, p) = canvas_frame(&ctx, at, vec![wheel(1.0), wheel(1.0)], Vec2::ZERO);
        assert!((z - 0.5 * 1.25 * 1.25).abs() < 1e-5, "{z}");
        assert!((under(z, p) - under(0.5, Vec2::ZERO)).length() < 1e-2, "{p:?}");
        // the values of the dialog change: the view stays
        assert_eq!(canvas_frame(&ctx, at, vec![], Vec2::ZERO), (z, p));
        assert_eq!(canvas_frame(&ctx, at, vec![], Vec2::new(5.0, -4.0)).1, p + Vec2::new(5.0, -4.0));
        // a picture dragged away keeps a strip on the canvas
        let far = canvas_frame(&ctx, at, vec![], Vec2::new(9000.0, 0.0));
        assert!(far.1.x < (800.0 * z + 400.0) / 2.0 - 39.0, "{far:?}");
        let click = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut last = far;
        for _ in 0..2 {
            canvas_frame(&ctx, at, vec![click(true)], Vec2::ZERO);
            last = canvas_frame(&ctx, at, vec![click(false)], Vec2::ZERO);
        }
        assert_eq!(last, (0.5, Vec2::ZERO));
    }

    #[test]
    fn the_view_fits_then_zooms_about_the_cursor() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0));
        let size = Vec2::new(1000.0, 1000.0);
        let mut v = ViewZoom::default();
        assert_eq!(v.scale(area, size), 0.2, "fitted to the height");
        let at = Pos2::new(250.0, 100.0);
        let before = v.image_rect(area, size);
        let img_pt = (at - before.min) / v.scale(area, size);
        v.zoom_about(area, size, at, 1.25);
        let after = v.image_rect(area, size);
        let back = (at - after.min) / v.scale(area, size);
        assert!((img_pt - back).length() < 1e-3, "the point under the cursor stays put");
        assert!((v.scale(area, size) - 0.25).abs() < 1e-6);
    }
}
