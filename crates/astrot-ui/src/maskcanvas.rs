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

use egui::CornerRadius;
use serde_json::Value;
use std::collections::HashMap;

use egui::{Color32, Pos2, RichText, Stroke, TextureOptions, Vec2};
use serde_json::json;

/// Toolbar modes of the reference (`m_freeBtn`, `m_ellipseBtn`, `m_selectBtn`, `m_moveBtn`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Polygon,
    Ellipse,
    Select,
    Move,
}

/// One committed shape of the canvas (coordinates are pixels of the proxy shown on screen).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Shape {
    Polygon { points: Vec<[f32; 2]> },
    Ellipse { cx: f32, cy: f32, rx: f32, ry: f32, rot: f32 },
}

impl Shape {
    fn contains(&self, p: [f32; 2]) -> bool {
        match self {
            Self::Polygon { points } => {
                if points.len() < 3 {
                    return false;
                }
                // Even-odd crossing test, the same rule the rasterizer fills with.
                let mut inside = false;
                let mut j = points.len() - 1;
                for i in 0..points.len() {
                    let (xi, yi) = (points[i][0], points[i][1]);
                    let (xj, yj) = (points[j][0], points[j][1]);
                    if (yi > p[1]) != (yj > p[1]) && p[0] < xj + (xi - xj) * (p[1] - yj) / (yi - yj) {
                        inside = !inside;
                    }
                    j = i;
                }
                inside
            }
            Self::Ellipse { cx, cy, rx, ry, rot } => {
                if *rx <= 0.0 || *ry <= 0.0 {
                    return false;
                }
                let th = rot.to_radians();
                let (ct, st) = (th.cos(), th.sin());
                let (dx, dy) = (p[0] - cx, p[1] - cy);
                let u = (dx * ct + dy * st) / rx;
                let v = (-dx * st + dy * ct) / ry;
                u * u + v * v <= 1.0
            }
        }
    }

    fn translate(&mut self, dx: f32, dy: f32) {
        match self {
            Self::Polygon { points } => {
                crate::parx::each_mut(&mut (points)[..], |p| {
                    p[0] += dx;
                    p[1] += dy;
                });
            }
            Self::Ellipse { cx, cy, .. } => {
                *cx += dx;
                *cy += dy;
            }
        }
    }
}

/// Cardinal resize grips plus the rotate grip of one ellipse (`updateHandles` of the
/// reference): top/bottom/left/right on the boundary (local axes, rotation applied) and the
/// rotate handle 20 canvas px above the top grip.
fn ellipse_handle_points(cx: f32, cy: f32, rx: f32, ry: f32, rot: f32) -> Vec<([f32; 2], &'static str)> {
    let th = rot.to_radians();
    let (ct, st) = (th.cos(), th.sin());
    let rot_pt = move |dx: f32, dy: f32| [cx + dx * ct - dy * st, cy + dx * st + dy * ct];
    vec![
        (rot_pt(0.0, -ry), "top"),
        (rot_pt(0.0, ry), "bottom"),
        (rot_pt(-rx, 0.0), "left"),
        (rot_pt(rx, 0.0), "right"),
        (rot_pt(0.0, -ry - 20.0), "rotate"),
    ]
}

/// Canvas state of one Create Mask window (mode, shapes, drawing in progress, zoom).
#[derive(Default)]
pub struct CanvasEntry {
    pub mode: Mode,
    pub shapes: Vec<Shape>,
    /// Zoom and pan of the canvas, as in the image windows.
    pub view: crate::viewzoom::ViewZoom,
    pub selected: Option<usize>,
    /// Freehand points collected while the pointer is down in polygon mode.
    freehand: Vec<[f32; 2]>,
    /// Ellipse being dragged out (anchor, current corner).
    ellipse_drag: Option<([f32; 2], [f32; 2])>,
    /// Last pointer position while dragging in Move mode.
    move_last: Option<[f32; 2]>,
    /// Interactive handle being dragged on the selected ellipse: ("top" | "bottom" | "left" |
    /// "right" | "rotate", anchor point in canvas pixels, ellipse rotation at drag start).
    handle_drag: Option<(&'static str, [f32; 2], f32)>,
    /// Background texture cache: texture + doc id + undo depth + display stretch of the image it
    /// was drawn from (the Stretch combo also repaints the canvas in the reference).
    bg: Option<(egui::TextureHandle, u64, usize, u8)>,
}

impl std::fmt::Debug for CanvasEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CanvasEntry")
            .field("mode", &self.mode)
            .field("shapes", &self.shapes.len())
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl CanvasEntry {
    /// New canvas (the reference opens the dialog with the polygon "free" mode active).
    pub fn new() -> Self {
        Self { mode: Mode::Polygon, ..Self::default() }
    }
}

impl CanvasEntry {
    /// Shapes mapped to the full image resolution, like `createMask(w, h)` scales scene
    /// coordinates by `w / origW` and `h / origH`.
    pub fn shapes_json(&self, proxy_w: f32, proxy_h: f32, full_w: usize, full_h: usize) -> serde_json::Value {
        let sx = full_w as f32 / proxy_w.max(1.0);
        let sy = full_h as f32 / proxy_h.max(1.0);
        serde_json::Value::Array(
            self.shapes
                .iter()
                .map(|sh| match sh {
                    Shape::Polygon { points } => serde_json::json!({
                        "kind": "polygon",
                        "points": crate::parx::map_collect(&points[..], |p| [p[0] * sx, p[1] * sy]),
                    }),
                    Shape::Ellipse { cx, cy, rx, ry, rot } => serde_json::json!({
                        "kind": "ellipse",
                        "cx": cx * sx,
                        "cy": cy * sy,
                        "rx": rx * sx,
                        "ry": ry * sy,
                        "rot": rot,
                    }),
                })
                .collect(),
        )
    }

    pub fn has_shapes(&self) -> bool {
        !self.shapes.is_empty()
    }

    /// `selectEntireImage`: clear the shapes and add the polygon of the whole canvas rect.
    pub fn select_entire_image(&mut self, pw: f32, ph: f32) {
        self.shapes.clear();
        self.selected = None;
        self.shapes.push(Shape::Polygon { points: vec![[0.0, 0.0], [pw, 0.0], [pw, ph], [0.0, ph]] });
    }
}

/// The canvases of all open Create Mask windows plus the LivePreview textures (both kinds of
/// window drop their state when closed).
#[derive(Default)]
pub struct MaskCanvases {
    pub inner: HashMap<u64, CanvasEntry>,
    pub preview_tex: HashMap<u64, egui::TextureHandle>,
    /// Hash of the (params, shapes, size, stretch, doc revision) the preview texture was baked from.
    pub preview_keys: HashMap<u64, u64>,
    /// Zoom and pan of each open Live Mask Preview window.
    pub preview_view: HashMap<u64, crate::viewzoom::ViewZoom>,
    /// Apply Mask dialog previews: (selection string the texture was baked for).
    pub applymask_tex: HashMap<u64, (String, egui::TextureHandle)>,
}

impl std::fmt::Debug for MaskCanvases {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MaskCanvases").field("windows", &self.inner.keys().collect::<Vec<_>>()).finish_non_exhaustive()
    }
}

impl MaskCanvases {
    pub fn drop_window(&mut self, id: u64) {
        self.inner.remove(&id);
        self.preview_tex.remove(&id);
        self.preview_keys.remove(&id);
        self.preview_view.remove(&id);
        self.applymask_tex.remove(&id);
    }
}

const CANVAS_HEIGHT: f32 = 400.0; // AstroT: m_canvas->setFixedHeight(400)
const STROKE_DASH_RED: Stroke = Stroke { width: 1.0, color: Color32::from_rgb(0xff, 0x33, 0x33) };
const STROKE_DASH_GREEN: Stroke = Stroke { width: 1.0, color: Color32::from_rgb(0x33, 0xaa, 0x33) };
const STROKE_SOLID: Stroke = Stroke { width: 2.0, color: Color32::from_rgb(0x00, 0xd0, 0x00) };
const FILL_GREEN: Color32 = Color32::from_rgba_premultiplied(0, 128, 0, 50);
const STROKE_SELECTED: Stroke = Stroke { width: 2.0, color: Color32::from_rgb(0xff, 0xa0, 0x20) };

/// Longest side of the canvas background (the reference shows the display-size image).
const PROXY_MAX: f32 = 512.0;

impl crate::app::AstroTApp {
    // ============================================ Apply Mask (the reference ApplyMaskDialog)

    /// `[View]` mask of an open image: the BT.709 luminance `MainWindow::applyMaskAction`
    /// builds for every other open MDI window (0.2126 R + 0.7152 G + 0.0722 B, clamped).
    pub(crate) fn view_luminance(&self, doc: u64) -> Option<(Vec<f32>, usize, usize)> {
        let d = self.session.doc(doc)?;
        let (w, h) = (d.image.width(), d.image.height());
        let n = w * h;
        let mut mask = vec![0.0_f32; n];
        if d.image.channels() == 3 {
            let mut it = d.image.planes();
            let r = it.next()?;
            let g = it.next()?;
            let b = it.next()?;
            crate::parx::each_mut_enum(&mut mask[..n], |i, mask_at| {
                (*mask_at) = (0.2126 * r[i] + 0.7152 * g[i] + 0.0722 * b[i]).clamp(0.0, 1.0);
            });
        } else {
            let mut it = d.image.planes();
            let r = it.next()?;
            mask[..n].copy_from_slice(&r[..n]);
        }
        Some((mask, w, h))
    }

    /// The rows of the Apply Mask list: "[Saved] name" for every registry entry (MaskManager
    /// order is alphabetical) and one "[View] title" per other open image. The key lets the
    /// apply path tell the two kinds apart and rebind to the registry entry or document.
    pub(crate) fn apply_mask_entries(&self, exclude: Option<u64>) -> Vec<(String, String, bool)> {
        let saved_tag = crate::l10n::tr(self.settings.language, "[Saved] %1");
        let view_tag = crate::l10n::tr(self.settings.language, "[View] %1");
        let mut rows: Vec<(String, String, bool)> =
            self.session.engine.masks.keys().map(|n| (saved_tag.replace("%1", n), n.clone(), false)).collect();
        for d in &self.session.docs {
            if Some(d.id) == exclude {
                continue;
            }
            rows.push((view_tag.replace("%1", &d.title), d.title.clone(), true));
        }
        rows
    }

    /// The mask data of a list row (saved registry entry or open view) for preview and apply.
    pub(crate) fn apply_mask_data(&self, key: &str, is_view: bool, exclude: Option<u64>) -> Option<(Vec<f32>, usize, usize)> {
        if is_view {
            let doc = self.session.docs.iter().find(|d| Some(d.id) != exclude && d.title == key)?.id;
            self.view_luminance(doc)
        } else {
            self.session.engine.masks.get(key).cloned()
        }
    }

    /// ApplyMaskDialog's body: "Available Masks:" list on the left, the "Preview" group with the
    /// grayscale mask (8-bit, like the reference's QImage::Format_Grayscale8) on the right.
    pub(crate) fn apply_mask_dialog_ui(&mut self, ui: &mut egui::Ui, id: u64, target: Option<u64>, values: &mut Value) -> bool {
        let mut changed = false;
        let sel = values.get("sel").and_then(Value::as_str).unwrap_or_default().to_string();
        let rows = self.apply_mask_entries(target);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                // Fixed-width left column: an unconstrained ScrollArea would soak up the whole
                // window width and push the Preview panel past the right edge.
                ui.set_width(240.0);
                ui.label(self.tr("Available Masks:"));
                egui::ScrollArea::vertical()
                    .id_salt(("applymask.list", id))
                    .max_height(300.0)
                    .min_scrolled_height(120.0)
                    .auto_shrink([true, false])
                    .show(ui, |ui| {
                        ui.set_min_width(230.0);
                        for (display, _key, _is_view) in &rows {
                            let r = ui.selectable_label(sel == *display, crate::l10n::t(display));
                            self.note_rect(&format!("window.{id}.applymask.row.{display}"), r.rect);
                            if r.clicked() {
                                values["sel"] = Value::String(display.clone());
                                self.mask_canvases.applymask_tex.remove(&id);
                                changed = true;
                            }
                        }
                        if rows.is_empty() {
                            ui.add_enabled(false, egui::Label::new(self.tr("No saved masks")));
                        }
                    });
            });
            ui.vertical(|ui| {
                ui.group(|ui| {
                    ui.label(self.tr("Preview"));
                    let side = 256.0;
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
                    let painter = ui.painter_at(rect);
                    // QLabel style of the reference: "background-color: #1a1a1a; border: 1px solid #444;"
                    painter.rect_filled(rect, CornerRadius::same(0), Color32::from_rgb(0x1a, 0x1a, 0x1a));
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(0),
                        Stroke::new(1.0, Color32::from_rgb(0x44, 0x44, 0x44)),
                        egui::StrokeKind::Inside,
                    );
                    if sel.is_empty() {
                        // Two lines in the languages where the hint is longer than the square.
                        let hint = self.tr("Select a mask to preview").to_string();
                        let mut job = egui::text::LayoutJob::simple(hint, egui::FontId::default(), Color32::from_gray(0xaa), side - 16.0);
                        job.halign = egui::Align::Center;
                        let galley = painter.layout_job(job);
                        let top = rect.center() - egui::vec2(0.0, galley.size().y / 2.0);
                        painter.galley(top, galley, Color32::from_gray(0xaa));
                    } else if let Some((data, mw, mh)) =
                        rows.iter().find(|(d, _, _)| *d == sel).and_then(|(_, key, is_view)| self.apply_mask_data(key, *is_view, target))
                    {
                        let cached_is_sel = self.mask_canvases.applymask_tex.get(&id).map(|(k, _)| k == &sel).unwrap_or(false);
                        if !cached_is_sel {
                            let mut rgb = vec![0_u8; mw * mh * 3];
                            for (i, v) in data.iter().enumerate() {
                                let g = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                                rgb[i * 3] = g;
                                rgb[i * 3 + 1] = g;
                                rgb[i * 3 + 2] = g;
                            }
                            let img = egui::ColorImage::from_rgb([mw, mh], &rgb);
                            let tex = ui.ctx().load_texture(format!("applymask.{id}"), img, TextureOptions::LINEAR);
                            self.mask_canvases.applymask_tex.insert(id, (sel.clone(), tex));
                        }
                        if let Some((_, tex_handle)) = self.mask_canvases.applymask_tex.get(&id) {
                            let tex_id = tex_handle.id();
                            let scale = (side / mw as f32).min(side / mh as f32);
                            let sz = egui::vec2(mw as f32 * scale, mh as f32 * scale);
                            let imgrect = egui::Rect::from_center_size(rect.center(), sz);
                            painter.image(
                                tex_id,
                                imgrect,
                                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                    } else {
                        painter.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            self.tr("Invalid mask data"),
                            egui::FontId::default(),
                            Color32::from_gray(0xaa),
                        );
                    }
                });
            });
        });
        changed
    }

    /// Size of the proxy the Create Mask canvas shows for a full-size image.
    pub(crate) fn mask_canvas_proxy(w: usize, h: usize) -> (f32, f32) {
        let scale = (PROXY_MAX / w.max(h) as f32).min(1.0);
        ((w as f32 * scale).max(1.0), (h as f32 * scale).max(1.0))
    }

    /// The MaskCanvas section of the Create Mask tool window: mode buttons, zoom, canvas.
    pub(crate) fn mask_canvas_ui(&mut self, ui: &mut egui::Ui, id: u64, target: Option<u64>, values: &serde_json::Value) {
        let Some(doc_id) = target else {
            ui.label(RichText::new(crate::l10n::t("No image selected.")).small());
            return;
        };
        let Some((w, h, undo_len)) = self.session.doc(doc_id).map(|d| (d.image.width(), d.image.height(), d.undo.len())) else { return };
        if w == 0 || h == 0 {
            return;
        }
        let (pw, ph) = Self::mask_canvas_proxy(w, h);
        let flip = self.session.doc(doc_id).is_some_and(|d| !d.image.meta.display_top_down);
        let tex = self.mask_canvas_bg(ui, id, doc_id, undo_len, pw, ph, values);
        let entry = self.mask_canvases.inner.entry(id).or_default();

        // Toolbar: the four mode buttons + the zoom buttons of the reference.
        let mut zoom_button: Option<f32> = None;
        ui.horizontal(|ui| {
            // The reference labels: Freehand / Ellipse / Select Entire Image / Move/Select.
            for (label, m) in [
                ("Freehand", Mode::Polygon),
                ("Ellipse", Mode::Ellipse),
                ("Select Entire Image", Mode::Select),
                ("Move/Select", Mode::Move),
            ] {
                if ui.add(egui::Button::new(crate::l10n::t(label)).selected(entry.mode == m)).clicked() {
                    entry.mode = m;
                    if m == Mode::Select {
                        // setMode("select") auto-selects the full image in the reference.
                        entry.select_entire_image(pw, ph);
                    }
                }
            }
            ui.separator();
            if ui.button(crate::l10n::t("Zoom Out")).clicked() {
                zoom_button = Some(1.0 / 1.25);
            }
            if ui.button(crate::l10n::t("Zoom In")).clicked() {
                zoom_button = Some(1.25);
            }
            if ui.button(crate::l10n::t("Fit")).clicked() {
                zoom_button = Some(0.0);
            }
            ui.separator();
            ui.label(RichText::new(crate::l10n::t_dyn(&format!("{} shape(s)", entry.shapes.len()))).small());
        });

        // Canvas area: the reference fixes the height to 400 px and expands horizontally.
        let avail_w = ui.available_width();
        // The canvas keeps its 400 points while the window has the room for the rows under it,
        // and gives the difference back on a smaller workspace.
        let kind = values.get("mask_type").and_then(serde_json::Value::as_str).unwrap_or("binary");
        let under = match kind {
            "range" => 300.0,
            "binary" | "lightness" | "chrominance" | "star" => 160.0,
            _ => 205.0,
        };
        let height = (ui.available_height() - under).clamp(120.0, CANVAS_HEIGHT);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, height), egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::BLACK);

        // The view of the image windows: fitted until the user zooms, the wheel zooms by 1.25 a
        // notch about the cursor, Ctrl or the middle or right button drags the view.
        let size = Vec2::new(pw, ph);
        match zoom_button {
            Some(f) if f > 0.0 => entry.view.step(rect, size, f),
            Some(_) => entry.view = crate::viewzoom::ViewZoom::default(),
            None => {}
        }
        let panning = ui.input(|i| i.modifiers.ctrl)
            || resp.dragged_by(egui::PointerButton::Middle)
            || resp.dragged_by(egui::PointerButton::Secondary);
        entry.view.interact(ui, &resp, rect, size, panning);
        let zoom = entry.view.scale(rect, size);
        let origin = entry.view.image_rect(rect, size).min;
        let to_screen = |p: [f32; 2]| Pos2::new(origin.x + p[0] * zoom, origin.y + (if flip { ph - p[1] } else { p[1] }) * zoom);
        let to_image = |p: Pos2| -> Option<[f32; 2]> {
            let x = (p.x - origin.x) / zoom;
            let y = (p.y - origin.y) / zoom;
            (x >= 0.0 && y >= 0.0 && x < pw && y < ph).then_some([x, if flip { ph - y } else { y }])
        };
        let img_rect = egui::Rect::from_min_size(origin, Vec2::new(pw * zoom, ph * zoom));
        if let Some(tex) = tex {
            painter.image(tex, img_rect, crate::theme::image_uv(!flip), Color32::WHITE);
        }

        let draw_shape = |painter: &egui::Painter, sh: &Shape, selected: bool| {
            let stroke = if selected { STROKE_SELECTED } else { STROKE_SOLID };
            match sh {
                Shape::Polygon { points } => {
                    let pts: Vec<Pos2> = crate::parx::map_collect(&points[..], |p| to_screen(*p));
                    if pts.len() > 2 {
                        crate::viewzoom::fill_polygon(painter, &pts, FILL_GREEN);
                    }
                    let mut closed = pts;
                    if let (Some(&first), Some(&last)) = (closed.first(), closed.last())
                        && first != last
                    {
                        closed.push(first);
                    }
                    painter.add(egui::Shape::line(closed, stroke));
                }
                Shape::Ellipse { cx, cy, rx, ry, rot } => {
                    let th = rot.to_radians();
                    let pts: Vec<Pos2> = (0..=72)
                        .map(|i| {
                            let a = (i as f32) / 72.0 * std::f32::consts::TAU;
                            let (ex, ey) = (rx * a.cos(), ry * a.sin());
                            to_screen([cx + ex * th.cos() - ey * th.sin(), cy + ex * th.sin() + ey * th.cos()])
                        })
                        .collect();
                    painter.add(egui::Shape::convex_polygon(pts.clone(), FILL_GREEN, Stroke::NONE));
                    painter.add(egui::Shape::line(pts, stroke));
                }
            }
        };
        for (i, sh) in entry.shapes.iter().enumerate() {
            draw_shape(&painter, sh, entry.selected == Some(i));
        }
        // Interactive handles of the selected ellipse ($HandleItem: red 8x8 squares at the
        // cardinal points plus a rotate grip 20 px over the top one).
        let selected_handle_points: Vec<([f32; 2], &'static str)> =
            entry.selected.and_then(|i| entry.shapes.get(i)).map_or(Vec::new(), |sh| {
                if let Shape::Ellipse { cx, cy, rx, ry, rot } = *sh { ellipse_handle_points(cx, cy, rx, ry, rot) } else { Vec::new() }
            });
        for (hp, _) in &selected_handle_points {
            let sc = to_screen(*hp);
            painter.rect_filled(egui::Rect::from_center_size(sc, Vec2::splat(8.0)), 0.0, Color32::RED);
            painter.rect_stroke(
                egui::Rect::from_center_size(sc, Vec2::splat(8.0)),
                0.0,
                Stroke::new(1.0, Color32::BLACK),
                egui::StrokeKind::Inside,
            );
        }
        // Dashed in-mode colour previews while drawing (the reference draws DashLine paths).
        if !entry.freehand.is_empty() {
            let pts: Vec<Pos2> = crate::parx::map_collect(&entry.freehand[..], |p| to_screen(*p));
            painter.extend(egui::Shape::dashed_line(&pts, STROKE_DASH_RED, 4.0, 2.0));
        }
        if let Some((a, b)) = entry.ellipse_drag {
            // `QGraphicsEllipseItem` in the rectangle of the drag, cosmetic pen, `Qt::DashLine`.
            let r = egui::Rect::from_two_pos(to_screen(a), to_screen(b));
            let (c, rx, ry) = (r.center(), r.width() / 2.0, r.height() / 2.0);
            let ring: Vec<Pos2> = (0..=96)
                .map(|k| {
                    let t = k as f32 / 96.0 * std::f32::consts::TAU;
                    c + Vec2::new(rx * t.cos(), ry * t.sin())
                })
                .collect();
            painter.extend(egui::Shape::dashed_line(&ring, STROKE_DASH_GREEN, 4.0, 2.0));
        }

        // Interactions, one to one with the reference mouse handlers.
        if !panning {
            if resp.drag_started()
                && let Some(pos) = resp.interact_pointer_pos().and_then(to_image)
            {
                match entry.mode {
                    Mode::Polygon => {
                        entry.freehand.clear();
                        entry.freehand.push(pos);
                        // Like mode select in the reference: starting a new path drops the current selection.
                        entry.selected = None;
                    }
                    Mode::Ellipse => {
                        entry.ellipse_drag = Some((pos, pos));
                        entry.selected = None;
                    }
                    Mode::Select => {
                        // A click over a shape selects it (last drawn wins, like QGraphicsScene).
                        entry.selected = entry.shapes.iter().rposition(|sh| sh.contains(pos));
                    }
                    Mode::Move => {
                        // A drag starting on an ellipse handle resizes/rotates instead of moving
                        // (HandleItem::mousePressEvent of the reference).
                        let grab = entry.selected.and_then(|i| entry.shapes.get(i)).and_then(|sh| {
                            if let Shape::Ellipse { cx, cy, rx, ry, rot } = *sh {
                                ellipse_handle_points(cx, cy, rx, ry, rot)
                                    .into_iter()
                                    .find(|(hp, _)| (hp[0] - pos[0]).hypot(hp[1] - pos[1]) < 7.0 / zoom)
                                    .map(|(_, role)| role)
                            } else {
                                None
                            }
                        });
                        if let Some(role) = grab {
                            entry.handle_drag = Some((
                                role,
                                pos,
                                entry
                                    .shapes
                                    .get(entry.selected.unwrap_or(0))
                                    .map(|sh| match sh {
                                        Shape::Ellipse { rot, .. } => *rot,
                                        Shape::Polygon { .. } => 0.0,
                                    })
                                    .unwrap_or(0.0),
                            ));
                            entry.move_last = None;
                        } else {
                            entry.move_last = entry.shapes.iter().rposition(|sh| sh.contains(pos)).map(|i| {
                                entry.selected = Some(i);
                                pos
                            });
                        }
                    }
                }
            }
            if resp.dragged()
                && let Some(pos) = resp.interact_pointer_pos().and_then(to_image)
            {
                match entry.mode {
                    Mode::Polygon => {
                        if entry.freehand.last().map(|p| (p[0] - pos[0]).hypot(p[1] - pos[1]) > 1.5).unwrap_or(true) {
                            entry.freehand.push(pos);
                        }
                    }
                    Mode::Ellipse => {
                        if let Some((a, _)) = entry.ellipse_drag {
                            entry.ellipse_drag = Some((a, pos));
                        }
                    }
                    Mode::Move => {
                        if entry.handle_drag.is_some()
                            && let Some((role, anchor_pt, srot)) = entry.handle_drag
                            && let Some(i) = entry.selected
                            && let Some((ecx, ecy)) = entry.shapes.get(i).map(|sh| match sh {
                                Shape::Ellipse { cx, cy, .. } => (*cx, *cy),
                                Shape::Polygon { .. } => (0.0, 0.0),
                            })
                        {
                            if role == "rotate" {
                                // Rotation angle from drag start to current pointer around the centre
                                // (HandleItem: m_startRotation + angle - m_startAngle).
                                let a0 = (anchor_pt[1] - ecy).atan2(anchor_pt[0] - ecx).to_degrees();
                                let a1 = (pos[1] - ecy).atan2(pos[0] - ecx).to_degrees();
                                if let Some(Shape::Ellipse { rot: r0, .. }) = entry.shapes.get_mut(i) {
                                    *r0 = srot + (a1 - a0);
                                }
                            } else {
                                // interactiveResize of the reference: one rect edge in local (unrotated)
                                // space moves with the drag, the opposite edge stays put. The half
                                // delta moves the local centre, the scene centre rotates with it.
                                let [anchor_x, anchor_y] = anchor_pt;
                                let th = srot.to_radians();
                                let (ct, st) = (th.cos(), th.sin());
                                let (dx, dy) = (pos[0] - anchor_x, pos[1] - anchor_y);
                                let (lx, ly) = (dx * ct + dy * st, -dx * st + dy * ct);
                                let (drx, dry, dcx, dcy) = match role {
                                    "top" => (0.0, -ly / 2.0, 0.0, ly / 2.0),
                                    "bottom" => (0.0, ly / 2.0, 0.0, ly / 2.0),
                                    "left" => (-lx / 2.0, 0.0, lx / 2.0, 0.0),
                                    _ => (lx / 2.0, 0.0, lx / 2.0, 0.0),
                                };
                                if let Some(Shape::Ellipse { cx, cy, rx, ry, .. }) = entry.shapes.get_mut(i) {
                                    *rx = (*rx + drx).max(0.5);
                                    *ry = (*ry + dry).max(0.5);
                                    *cx += dcx * ct - dcy * st;
                                    *cy += dcx * st + dcy * ct;
                                }
                            }
                            if let Some((role, _a, srot)) = entry.handle_drag {
                                entry.handle_drag = Some((role, pos, srot));
                            }
                        } else if entry.handle_drag.is_none()
                            && let (Some(last), Some(i)) = (entry.move_last, entry.selected)
                        {
                            let (dx, dy) = (pos[0] - last[0], pos[1] - last[1]);
                            if dx != 0.0 || dy != 0.0 {
                                entry.shapes[i].translate(dx, dy);
                                entry.move_last = Some(pos);
                            }
                        }
                    }
                    Mode::Select => {}
                }
            }
            if resp.drag_stopped() {
                match entry.mode {
                    Mode::Polygon => {
                        // A valid polygon needs at least three points; fewer is an accidental click.
                        if entry.freehand.len() > 2 {
                            entry.shapes.push(Shape::Polygon { points: std::mem::take(&mut entry.freehand) });
                            entry.selected = Some(entry.shapes.len() - 1);
                        } else {
                            entry.freehand.clear();
                        }
                    }
                    Mode::Ellipse => {
                        if let Some((a, b)) = entry.ellipse_drag.take() {
                            let (x0, y0) = (a[0].min(b[0]), a[1].min(b[1]));
                            let (x1, y1) = (a[0].max(b[0]), a[1].max(b[1]));
                            // The reference discards ellipses with a side of 4 px or less (accidental clicks).
                            if x1 - x0 > 4.0 && y1 - y0 > 4.0 {
                                entry.shapes.push(Shape::Ellipse {
                                    cx: (x0 + x1) / 2.0,
                                    cy: (y0 + y1) / 2.0,
                                    rx: (x1 - x0) / 2.0,
                                    ry: (y1 - y0) / 2.0,
                                    rot: 0.0,
                                });
                                entry.selected = Some(entry.shapes.len() - 1);
                            }
                        }
                    }
                    Mode::Move => {
                        entry.move_last = None;
                        entry.handle_drag = None;
                    }
                    Mode::Select => {}
                }
            }
        }
    }

    /// The display background of the canvas: RGB downsample of the document through the selected
    /// display stretch, rebuilt when the document, its undo depth or the stretch changes (the
    /// Stretch combo repaints the canvas background too, like `setBackgroundImage`).
    #[allow(clippy::too_many_arguments)]
    fn mask_canvas_bg(
        &mut self,
        ui: &egui::Ui,
        window_id: u64,
        doc_id: u64,
        undo_len: usize,
        pw: f32,
        ph: f32,
        values: &serde_json::Value,
    ) -> Option<egui::TextureId> {
        let stretch = values.get("stretch").and_then(serde_json::Value::as_u64).unwrap_or(0) as u8;
        let (iw, ih) = (pw as usize, ph as usize);
        let entry = self.mask_canvases.inner.entry(window_id).or_default();
        if let Some((tex, cached_doc, cached_undo, cached_stretch)) = &entry.bg
            && *cached_doc == doc_id
            && *cached_undo == undo_len
            && *cached_stretch == stretch
        {
            return Some(tex.id());
        }
        let doc = self.session.doc(doc_id)?.clone();
        let (w, h) = (doc.image.width(), doc.image.height());
        let shown = crate::viewcolor::on_screen(&doc.image);
        let planes: Vec<&[f32]> = shown.planes().collect();
        let luts = astrot_engine::tstar_display_luts(stretch, &planes);
        let sx = (w as f32 / pw).max(1.0);
        let sy = (h as f32 / ph).max(1.0);
        // The reference paints the whole frame scaled down smoothly: every cell of the canvas is
        // the mean of the samples it covers, after the display stretch, so a star stays visible.
        let mut rgb = vec![0u8; iw * ih * 3];
        crate::parx::chunks_mut_enum(&mut rgb[..], iw * 3, |y, row| {
            let (y0, y1) = (((y as f32 * sy) as usize).min(h - 1), (((y + 1) as f32 * sy) as usize).clamp(1, h));
            for x in 0..iw {
                let (x0, x1) = (((x as f32 * sx) as usize).min(w - 1), (((x + 1) as f32 * sx) as usize).clamp(1, w));
                let mut acc = [0.0f32; 3];
                let mut n = 0.0f32;
                for yy in y0..y1.max(y0 + 1) {
                    for xx in x0..x1.max(x0 + 1) {
                        let i = yy * w + xx;
                        for (c, a) in acc.iter_mut().enumerate() {
                            let v = planes[c.min(planes.len() - 1)][i];
                            *a += astrot_engine::tstar_lut_lookup(&luts[c], v).clamp(0.0, 1.0);
                        }
                        n += 1.0;
                    }
                }
                for c in 0..3 {
                    row[x * 3 + c] = (acc[c] / n * 255.0) as u8;
                }
            }
        });
        let img = egui::ColorImage::from_rgb([iw, ih], &rgb);
        // The handle must outlive the frame: a dropped TextureHandle frees the texture.
        let tex = ui.ctx().load_texture(format!("maskcanvas.{window_id}.{stretch}"), img, TextureOptions::NEAREST);
        let tex_id = tex.id();
        let entry = self.mask_canvases.inner.entry(window_id).or_default();
        entry.bg = Some((tex, doc_id, undo_len, stretch));
        Some(tex_id)
    }

    /// `LivePreviewDialog` ("Live Mask Preview"): the generated mask drawn in grayscale
    /// through the display stretch selected in the dialog. The mask is recomputed live whenever
    /// any control of the parent Create Mask window changes (hash of params/shapes/size/stretch/
    /// document), like the `updateLivePreview` slot of the reference; an all-black result keeps
    /// the last valid picture (`updateMask` early return). Buttons "+", "-" and "Fit" zoom the
    /// mask (wheel 1.15 steps, 0.05..16, drag pans) like the QGraphicsView of the reference.
    pub(crate) fn mask_preview_ui(&mut self, ui: &mut egui::Ui, id: u64, source: u64, target: u64) {
        // Live connection to the parent dialog: the params come from its current values.
        let Some(crate::state::WindowKind::Tool { values, .. }) = self.state.window(source).map(|w| w.kind.clone()) else {
            ui.label(RichText::new(crate::l10n::t("The Create Mask window was closed.")).small());
            return;
        };
        let pack = crate::maskcanvas::mask_dialog_pack(&values);
        let Some(doc) = self.session.doc(target) else { return };
        let (w, h) = (doc.image.width(), doc.image.height());
        if w == 0 || h == 0 {
            return;
        }
        let (sw, sh) = crate::maskcanvas::mask_small_dims(w, h, pack.size_idx);
        let (pw, ph) = Self::mask_canvas_proxy(w, h);
        let Some(canvas) = self.mask_canvases.inner.get(&source) else { return };
        let shapes = canvas.shapes_json(pw, ph, sw, sh);
        let Some(doc) = self.session.doc(target) else { return };

        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        format!("{:?}|{shapes}|{}|{sw}x{sh}|{w}x{h}", pack, doc.revision).hash(&mut hasher);
        let key = hasher.finish();

        if self.mask_canvases.preview_keys.get(&id) != Some(&key) {
            let mask = astrot_engine::generate_tstar_mask(&doc.image, &shapes, &pack.params, sw, sh, pack.blur).unwrap_or_default();
            let empty = mask.is_empty() || mask.iter().all(|v| *v <= 0.0);
            self.mask_canvases.preview_keys.insert(id, key);
            if !empty || !self.mask_canvases.preview_tex.contains_key(&id) {
                // LUT of the dialog Stretch combo on the mask plane (monochrome -> one LUT).
                let planes: [&[f32]; 1] = [&mask];
                let luts = astrot_engine::tstar_display_luts(pack.stretch, &planes);
                let mut rgb = Vec::with_capacity(sw * sh * 3);
                for v in &mask {
                    let gray = (astrot_engine::tstar_lut_lookup(&luts[0], *v).clamp(0.0, 1.0) * 255.0) as u8;
                    rgb.extend_from_slice(&[gray, gray, gray]);
                }
                let img = egui::ColorImage::from_rgb([sw, sh], &rgb);
                let tex = ui.ctx().load_texture(format!("maskpreview.{id}"), img, TextureOptions::LINEAR);
                self.mask_canvases.preview_tex.insert(id, tex);
            }
        }
        let Some(tex) = self.mask_canvases.preview_tex.get(&id).map(|h| h.id()) else {
            ui.label(RichText::new(crate::l10n::t("No mask data generated. Please draw shapes or select a mask type.")).small());
            return;
        };

        // Zoom buttons row of the reference (+, -, Fit), the zoom of the image windows.
        let mut view = self.mask_canvases.preview_view.get(&id).copied().unwrap_or_default();
        let mut button: Option<f32> = None;
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new("+").min_size(Vec2::new(28.0, 0.0))).clicked() {
                button = Some(1.25);
            }
            if ui.add(egui::Button::new("-").min_size(Vec2::new(28.0, 0.0))).clicked() {
                button = Some(1.0 / 1.25);
            }
            if ui.button(crate::l10n::t("Fit")).clicked() {
                button = Some(0.0);
            }
        });
        let avail = ui.available_size();
        let (rect, resp) = ui.allocate_exact_size(avail, egui::Sense::drag());
        let size = Vec2::new(sw as f32, sh as f32);
        match button {
            Some(f) if f > 0.0 => view.step(rect, size, f),
            Some(_) => view = crate::viewzoom::ViewZoom::default(),
            None => {}
        }
        // Drag pan (ScrollHandDrag of the QGraphicsView) and the wheel.
        view.interact(ui, &resp, rect, size, true);
        let img_rect = view.image_rect(rect, size);
        ui.painter_at(rect).rect_filled(rect, egui::CornerRadius::same(3), CANVAS_DARK);
        ui.painter_at(rect).image(
            tex,
            img_rect,
            crate::theme::image_uv(self.session.doc(target).is_none_or(|d| d.image.meta.display_top_down)),
            Color32::WHITE,
        );
        self.mask_canvases.preview_view.insert(id, view);
    }
}

/// The parameter package the Create Mask dialog feeds to the engine (`mask_shapes` /
/// `generate_`mask``): mask type, range/color groups and the edge blur. The display
/// stretch and preview size stay UI-side (they are visualization options of the dialog,
/// like the two combos of the Preview Visualization group).
#[derive(Debug, Clone)]
pub(crate) struct MaskDialogPack {
    pub(crate) params: serde_json::Value,
    pub(crate) blur: f64,
    pub(crate) stretch: u8,
    pub(crate) size_idx: usize,
}

/// What the Create Mask window starts from.
pub(crate) fn mask_dialog_values() -> serde_json::Value {
    json!({
        "mask_type": "binary", "blur": 0.0, "lo": 0.0, "hi": 1.0, "fuzz": 0.0, "smooth": 3.0, "screen": false, "uselight": true,
        "invrange": false, "link": false, "colorfuzz": 0.0, "stretch": 0, "psz": 1,
    })
}

pub(crate) fn mask_dialog_pack(values: &serde_json::Value) -> MaskDialogPack {
    let g = |k: &str, d: f64| values.get(k).and_then(serde_json::Value::as_f64).unwrap_or(d);
    let b = |k: &str| values.get(k).and_then(serde_json::Value::as_bool).unwrap_or(false);
    MaskDialogPack {
        params: json!({
            "type": values.get("mask_type").and_then(serde_json::Value::as_str).unwrap_or("binary"),
            "lo": g("lo", 0.0),
            "hi": g("hi", 1.0),
            "fuzz": g("fuzz", 0.0),
            "smooth": g("smooth", 3.0),
            "screen": b("screen"),
            "invrange": b("invrange"),
            "colorfuzz": g("colorfuzz", 0.0),
        }),
        blur: g("blur", 0.0),
        stretch: values.get("stretch").and_then(serde_json::Value::as_u64).unwrap_or(0) as u8,
        size_idx: values.get("psz").and_then(serde_json::Value::as_u64).unwrap_or(1) as usize,
    }
}

/// LivePreview generation size of the dialog (`m_smallW/m_smallH`): the Size combo offers 512px
/// and 1024px (1024px selected at start), the image is downscaled so its longest side fits.
pub(crate) fn mask_small_dims(w: usize, h: usize, size_idx: usize) -> (usize, usize) {
    let dim = if size_idx == 0 { 512 } else { 1024 } as f32;
    let scale = (dim / w.max(h) as f32).min(1.0);
    (((w as f32 * scale) as usize).max(1), ((h as f32 * scale) as usize).max(1))
}

const CANVAS_DARK: Color32 = Color32::from_rgb(20, 20, 24);
