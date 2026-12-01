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
// Prominent Notice of Modification and Original Copyright
// -----------------------------------------------------------------------------
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use egui::Color32;
use egui::{Pos2, RichText, Stroke, TextureOptions, Vec2};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Longest side of the proxy the canvas paints (the same cap as the mask canvas).
const PROXY_MAX: f32 = 512.0;
/// Height of the canvas area, in screen pixels.
const CANVAS_HEIGHT: f32 = 260.0;
/// Radius of the sample marker, in screen pixels.
const MARKER: f32 = 5.0;
/// Display stretch of the canvas background: the automatic stretch of the frame.
const BG_STRETCH: u8 = 1;

const MARKER_FILL: Color32 = Color32::from_rgba_premultiplied(0xff, 0x40, 0x20, 90);
const MARKER_STROKE: Stroke = Stroke { width: 1.5, color: Color32::from_rgb(0xff, 0xa0, 0x30) };
const MARKER_SELECTED: Stroke = Stroke { width: 2.0, color: Color32::from_rgb(0x40, 0xff, 0xff) };

/// State of the sample canvas of one background extraction window.
#[derive(Default)]
pub struct SampleCanvas {
    /// Sample positions, in pixels of the proxy the canvas paints.
    pub points: Vec<[f32; 2]>,
    /// Index of the sample under the last click (the one a drag moves and Delete removes).
    pub selected: Option<usize>,
    /// Zoom over the fitted size (0.25 .. 8).
    pub zoom: f32,
    /// Sample being dragged, with the pointer offset inside the marker.
    drag: Option<(usize, [f32; 2])>,
    /// True once the samples of the window values were read into the canvas.
    init: bool,
    /// Last list written into the window values, to avoid rewriting them every frame.
    emitted: Option<Vec<[i32; 2]>>,
    /// Background texture with the document it was baked from (id, undo depth).
    bg: Option<(egui::TextureHandle, u64, usize)>,
}

impl SampleCanvas {
    fn new() -> Self {
        Self { zoom: 1.0, ..Self::default() }
    }
}

impl std::fmt::Debug for SampleCanvas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SampleCanvas").field("samples", &self.points.len()).field("selected", &self.selected).finish_non_exhaustive()
    }
}

/// The canvases of the open background extraction windows (the state dies with the window).
#[derive(Default, Debug)]
pub struct SampleCanvases {
    pub inner: HashMap<u64, SampleCanvas>,
}

impl SampleCanvases {
    pub fn drop_window(&mut self, id: u64) {
        self.inner.remove(&id);
    }
}

impl crate::app::AstroTApp {
    /// Proxy size of the canvas: the frame scaled down to `PROXY_MAX` on its longest side.
    pub(crate) fn sample_canvas_proxy(w: usize, h: usize) -> (f32, f32) {
        let scale = (PROXY_MAX / w.max(h) as f32).min(1.0);
        ((w as f32 * scale).max(1.0), (h as f32 * scale).max(1.0))
    }

    /// The sample section of the background extraction window: toolbar, canvas and the line that
    /// says how the model is measured. Returns true when the samples changed.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sample_canvas_ui(
        &mut self,
        ui: &mut egui::Ui,
        id: u64,
        target: Option<u64>,
        values: &mut Value,
        key: &str,
        empty_hint: &str,
    ) -> bool {
        let Some(doc_id) = target else {
            ui.label(RichText::new(crate::l10n::t("No image selected.")).small());
            return false;
        };
        let Some((w, h, undo_len)) = self.session.doc(doc_id).map(|d| (d.image.width(), d.image.height(), d.undo.len())) else {
            return false;
        };
        if w == 0 || h == 0 {
            return false;
        }
        let flip = self.session.doc(doc_id).is_some_and(|d| !d.image.meta.display_top_down);
        let (pw, ph) = Self::sample_canvas_proxy(w, h);
        let tex = self.sample_canvas_bg(ui, id, doc_id, undo_len, pw, ph);
        #[allow(clippy::unwrap_or_default)] // the canvas starts at the dialog defaults, not at zeros
        let entry = self.sample_canvases.inner.entry(id).or_insert_with(SampleCanvas::new);
        // The samples the window already carries (a script, a reopened dialog) become markers.
        if !entry.init {
            entry.init = true;
            entry.points = values
                .get(key)
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(|p| {
                            let x = p.get(0).and_then(Value::as_f64)?;
                            let y = p.get(1).and_then(Value::as_f64)?;
                            Some([(x as f32 * pw / w as f32), (y as f32 * ph / h as f32)])
                        })
                        .collect()
                })
                .unwrap_or_default();
        }
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} point(s)", entry.points.len())).small());
            ui.separator();
            if ui.add_enabled(!entry.points.is_empty(), egui::Button::new(crate::l10n::t("Undo"))).clicked() {
                entry.points.pop();
                entry.selected = None;
                entry.drag = None;
                changed = true;
            }
            if ui.add_enabled(!entry.points.is_empty(), egui::Button::new(crate::l10n::t("Remove All"))).clicked() {
                entry.points.clear();
                entry.selected = None;
                entry.drag = None;
                changed = true;
            }
            if ui.button(crate::l10n::t("Zoom Out")).clicked() {
                entry.zoom = (entry.zoom / 1.25).max(0.25);
            }
            if ui.button(crate::l10n::t("Zoom In")).clicked() {
                entry.zoom = (entry.zoom * 1.25).min(8.0);
            }
            if ui.button(crate::l10n::t("Fit")).clicked() {
                entry.zoom = 1.0;
            }
        });

        let avail_w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, CANVAS_HEIGHT), egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::BLACK);
        let fit_zoom = (rect.width() / pw).min(rect.height() / ph);
        let zoom = (entry.zoom * fit_zoom).max(0.01);
        let origin = rect.center() - Vec2::new(pw * zoom, ph * zoom) / 2.0;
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
        for (i, p) in entry.points.iter().enumerate() {
            let c = to_screen(*p);
            painter.circle_filled(c, MARKER, MARKER_FILL);
            painter.circle_stroke(c, MARKER, if entry.selected == Some(i) { MARKER_SELECTED } else { MARKER_STROKE });
        }
        if resp.clicked()
            && let Some(pos) = resp.interact_pointer_pos().and_then(to_image)
        {
            // A click on a marker selects it, a click anywhere else adds a sample there.
            let hit = entry.points.iter().position(|p| (to_screen(*p) - Pos2::new(pos[0], pos[1])).length() <= MARKER + 2.0);
            match hit {
                Some(i) => entry.selected = Some(i),
                None => {
                    entry.points.push(pos);
                    entry.selected = Some(entry.points.len() - 1);
                    changed = true;
                }
            }
        }
        if resp.secondary_clicked()
            && let Some(pos) = resp.interact_pointer_pos().and_then(to_image)
            && let Some(i) = entry.points.iter().position(|p| (to_screen(*p) - Pos2::new(pos[0], pos[1])).length() <= MARKER + 2.0)
        {
            entry.points.remove(i);
            entry.selected = None;
            changed = true;
        }
        if resp.drag_started()
            && let Some(pos) = resp.interact_pointer_pos().and_then(to_image)
            && let Some(i) = entry.points.iter().position(|p| (to_screen(*p) - Pos2::new(pos[0], pos[1])).length() <= MARKER + 2.0)
        {
            entry.selected = Some(i);
            entry.drag = Some((i, [entry.points[i][0] - pos[0], entry.points[i][1] - pos[1]]));
        }
        if resp.dragged()
            && let Some(pos) = resp.interact_pointer_pos().and_then(to_image)
            && let Some((i, off)) = entry.drag
            && let Some(p) = entry.points.get_mut(i)
        {
            *p = [(pos[0] + off[0]).clamp(0.0, pw), (pos[1] + off[1]).clamp(0.0, ph)];
            changed = true;
        }
        if resp.drag_stopped() {
            entry.drag = None;
        }
        // Delete removes the selected sample while the canvas has the keyboard focus.
        if resp.hovered()
            && ui.input(|i| i.key_pressed(egui::Key::Delete))
            && let Some(i) = entry.selected
            && i < entry.points.len()
        {
            entry.points.remove(i);
            entry.selected = None;
            changed = true;
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                entry.zoom = (entry.zoom * if scroll > 0.0 { 1.1 } else { 1.0 / 1.1 }).clamp(0.25, 8.0);
            }
        }

        // Publish the samples in image pixels: the command measures them where the user asked.
        let list: Vec<[i32; 2]> = entry
            .points
            .iter()
            .map(|p| {
                [(p[0] * w as f32 / pw).round().clamp(0.0, w as f32) as i32, (p[1] * h as f32 / ph).round().clamp(0.0, h as f32) as i32]
            })
            .collect();
        if changed || entry.emitted.as_ref() != Some(&list) {
            entry.emitted = Some(list.clone());
            values[key] = json!(list);
            changed = true;
        }
        let hint = if entry.points.is_empty() { empty_hint } else { "Click adds a sample, drag moves it, right click removes it." };
        ui.label(RichText::new(crate::l10n::t(hint)).small());
        changed
    }

    /// Background of the canvas: the document downsampled to the proxy and stretched with the
    /// automatic stretch, rebuilt when the frame or its undo depth changes.
    fn sample_canvas_bg(
        &mut self,
        ui: &egui::Ui,
        window_id: u64,
        doc_id: u64,
        undo_len: usize,
        pw: f32,
        ph: f32,
    ) -> Option<egui::TextureId> {
        let mut cache = self.sample_canvases.inner.entry(window_id).or_default().bg.take();
        let tex = self.doc_proxy_texture(ui, &format!("bgcanvas.{window_id}"), doc_id, undo_len, pw, ph, &mut cache);
        if let Some(entry) = self.sample_canvases.inner.get_mut(&window_id) {
            entry.bg = cache;
        }
        tex
    }

    /// Texture of the document downsampled to `pw`x`ph` with the automatic display stretch, the
    /// background the canvases of the tool windows paint. `cache` holds the handle of the caller
    /// (the handle must outlive the frame: a dropped `TextureHandle` frees the texture), and it is
    /// rebuilt when the document or its undo depth changes.
    #[allow(clippy::too_many_arguments)] // the caller key, the document, the undo depth and the raster
    pub(crate) fn doc_proxy_texture(
        &self,
        ui: &egui::Ui,
        key: &str,
        doc_id: u64,
        undo_len: usize,
        pw: f32,
        ph: f32,
        cache: &mut Option<(egui::TextureHandle, u64, usize)>,
    ) -> Option<egui::TextureId> {
        let (iw, ih) = (pw.max(1.0) as usize, ph.max(1.0) as usize);
        if let Some((tex, cached_doc, cached_undo)) = cache {
            if *cached_doc == doc_id && *cached_undo == undo_len {
                return Some(tex.id());
            }
        }
        let doc = self.session.doc(doc_id)?.clone();
        let (w, h) = (doc.image.width(), doc.image.height());
        let planes: Vec<&[f32]> = doc.image.planes().collect();
        let luts = astrot_engine::tstar_display_luts(BG_STRETCH, &planes);
        let sx = (w as f32 / pw).max(1.0);
        let sy = (h as f32 / ph).max(1.0);
        let mut rgb = vec![0u8; iw * ih * 3];
        crate::parx::chunks_exact_mut_enum(&mut rgb, iw * 3, |y, row| {
            let py = ((y as f32 * sy) as usize).min(h - 1);
            for x in 0..iw {
                let px = ((x as f32 * sx) as usize).min(w - 1);
                let i = py * w + px;
                let (r, g, b) =
                    if planes.len() >= 3 { (planes[0][i], planes[1][i], planes[2][i]) } else { (planes[0][i], planes[0][i], planes[0][i]) };
                row[x * 3] = (astrot_engine::tstar_lut_lookup(&luts[0], r).clamp(0.0, 1.0) * 255.0) as u8;
                row[x * 3 + 1] = (astrot_engine::tstar_lut_lookup(&luts[1], g).clamp(0.0, 1.0) * 255.0) as u8;
                row[x * 3 + 2] = (astrot_engine::tstar_lut_lookup(&luts[2], b).clamp(0.0, 1.0) * 255.0) as u8;
            }
        });
        let img = egui::ColorImage::from_rgb([iw, ih], &rgb);
        let tex = ui.ctx().load_texture(key.to_string(), img, TextureOptions::NEAREST);
        let tex_id = tex.id();
        *cache = Some((tex, doc_id, undo_len));
        Some(tex_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_proxy_keeps_the_aspect_ratio_and_the_cap() {
        assert_eq!(crate::app::AstroTApp::sample_canvas_proxy(1024, 512), (512.0, 256.0));
        assert_eq!(crate::app::AstroTApp::sample_canvas_proxy(256, 128), (256.0, 128.0));
        let (pw, ph) = crate::app::AstroTApp::sample_canvas_proxy(4000, 4000);
        assert_eq!((pw, ph), (512.0, 512.0));
    }

    #[test]
    fn the_canvas_of_a_window_is_dropped_with_it() {
        let mut c = SampleCanvases::default();
        c.inner.insert(7, SampleCanvas::new());
        c.drop_window(7);
        assert!(c.inner.is_empty());
    }
}
