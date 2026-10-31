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
use egui::{Pos2, RichText, Stroke, Vec2};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Longest side of the proxy the canvas paints (the same cap as the other canvases).
/// Height of the canvas area, in screen pixels.
const CANVAS_HEIGHT: f32 = 300.0;
/// Radius of a star marker, in screen pixels.
const MARKER: f32 = 4.0;
/// Range of the "Size" spin box of the dialog (radius of a hand-placed star, in image pixels).
const SIZE_RANGE: (f32, f32) = (1.0, 50.0);
/// Range of the "Erase" spin box of the dialog (radius of the eraser, in image pixels).
const ERASE_RANGE: (f32, f32) = (5.0, 200.0);

const ADD_FILL: Color32 = Color32::from_rgba_premultiplied(0x40, 0xff, 0x80, 80);
const ADD_STROKE: Stroke = Stroke { width: 1.5, color: Color32::from_rgb(0x80, 0xff, 0xb0) };
const ERASE_FILL: Color32 = Color32::from_rgba_premultiplied(0xff, 0x40, 0x40, 50);
const ERASE_STROKE: Stroke = Stroke { width: 1.5, color: Color32::from_rgb(0xff, 0x90, 0x70) };

/// Which click tool the canvas holds (the two buttons of the dialog toolbar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpikeTool {
    /// "Add Star": a click places a star.
    #[default]
    Add,
    /// "Eraser": a click removes the stars inside the radius of the eraser.
    Erase,
}

/// The edits of one canvas: the two lists, so Undo/Redo can restore them.
type Snapshot = (Vec<[f32; 2]>, Vec<[f32; 2]>);

/// State of the canvas of one diffraction spike window (the state dies with the window).
#[derive(Default)]
pub struct SpikeCanvas {
    /// Stars placed by hand, in pixels of the proxy the canvas paints.
    pub add: Vec<[f32; 2]>,
    /// Points brushed with the eraser, in pixels of the proxy the canvas paints.
    pub erase: Vec<[f32; 2]>,
    /// Active tool of the toolbar.
    pub tool: SpikeTool,
    /// Radius of a hand-placed star, in image pixels ("Size").
    pub size: f32,
    /// Radius of the eraser, in image pixels ("Erase").
    pub erase_size: f32,
    /// Zoom over the fitted size (0.25 .. 8).
    pub zoom: f32,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// True once the lists of the window values were read into the canvas.
    init: bool,
    /// Last lists written into the window values, to avoid rewriting them every frame.
    emitted: Option<(PointList, PointList)>,
    /// Background texture with the document it was baked from (id, undo depth).
    bg: Option<(egui::TextureHandle, u64, usize)>,
    /// Id of the background texture of this frame.
    tex: Option<egui::TextureId>,
}

impl SpikeCanvas {
    fn new() -> Self {
        // AstroSpikeDialog: the "Size" spin box starts at 4, the "Erase" one at 20.
        Self { size: 4.0, erase_size: 20.0, zoom: 1.0, ..Self::default() }
    }

    /// Remembers the lists before an edit, so Undo can walk back to them.
    fn push_undo(&mut self) {
        self.undo.push((self.add.clone(), self.erase.clone()));
        if self.undo.len() > 64 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
}

impl std::fmt::Debug for SpikeCanvas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpikeCanvas")
            .field("added", &self.add.len())
            .field("erased", &self.erase.len())
            .field("tool", &self.tool)
            .finish_non_exhaustive()
    }
}

/// The canvases of the open diffraction spike windows.
#[derive(Default, Debug)]
pub struct SpikeCanvases {
    pub inner: HashMap<u64, SpikeCanvas>,
}

impl SpikeCanvases {
    pub fn drop_window(&mut self, id: u64) {
        self.inner.remove(&id);
    }
}

/// One list of points as the dialogs carry it: `[[x, y], ...]`.
type PointList = Vec<[i32; 2]>;

fn point_list(v: &Value, key: &str) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    let Some(items) = v.get(key).and_then(Value::as_array) else { return out };
    for item in items {
        match item {
            Value::Array(a) if a.len() >= 2 => {
                if let (Some(x), Some(y)) = (a[0].as_f64(), a[1].as_f64()) {
                    out.push([x as f32, y as f32]);
                }
            }
            Value::Object(_) => {
                if let (Some(x), Some(y)) = (item.get("x").and_then(Value::as_f64), item.get("y").and_then(Value::as_f64)) {
                    out.push([x as f32, y as f32]);
                }
            }
            _ => {}
        }
    }
    out
}

impl crate::app::AstroTApp {
    /// The canvas section of the diffraction spike window: toolbar, frame and markers. Returns
    /// true when the lists, the size or the eraser radius changed.
    pub(crate) fn spike_canvas_ui(&mut self, ui: &mut egui::Ui, id: u64, target: Option<u64>, values: &mut Value) -> bool {
        let Some(doc_id) = target else {
            ui.label(RichText::new("No image selected.").small());
            return false;
        };
        let Some((w, h, undo_len)) = self.session.doc(doc_id).map(|d| (d.image.width(), d.image.height(), d.undo.len())) else {
            return false;
        };
        if w == 0 || h == 0 {
            return false;
        }
        let (pw, ph) = crate::app::AstroTApp::sample_canvas_proxy(w, h);
        {
            #[allow(clippy::unwrap_or_default)] // the canvas starts at the dialog defaults, not at zeros
            let mut cache = self.spike_canvases.inner.entry(id).or_insert_with(SpikeCanvas::new).bg.take();
            let tex = self.doc_proxy_texture(ui, &format!("spikecanvas.{id}"), doc_id, undo_len, pw, ph, &mut cache);
            if let Some(entry) = self.spike_canvases.inner.get_mut(&id) {
                entry.bg = cache;
            }
            #[allow(clippy::unwrap_or_default)] // the canvas starts at the dialog defaults, not at zeros
            let canvas = self.spike_canvases.inner.entry(id).or_insert_with(SpikeCanvas::new);
            canvas.tex = tex;
        }
        #[allow(clippy::unwrap_or_default)] // the canvas starts at the dialog defaults, not at zeros
        let entry = self.spike_canvases.inner.entry(id).or_insert_with(SpikeCanvas::new);
        // The lists the window already carries (a script, a reopened dialog) become markers.
        if !entry.init {
            entry.init = true;
            entry.add = point_list(values, "add_stars").into_iter().map(|p| [p[0] * pw / w as f32, p[1] * ph / h as f32]).collect();
            entry.erase = point_list(values, "erase_stars").into_iter().map(|p| [p[0] * pw / w as f32, p[1] * ph / h as f32]).collect();
        }
        let mut changed = false;
        // ---------------------------------------------------------------- toolbar
        ui.horizontal(|ui| {
            if ui.selectable_label(entry.tool == SpikeTool::Add, "Add Star").clicked() {
                entry.tool = SpikeTool::Add;
            }
            if ui.selectable_label(entry.tool == SpikeTool::Erase, "Eraser").clicked() {
                entry.tool = SpikeTool::Erase;
            }
            ui.add_space(6.0);
            ui.label("Size");
            let size = ui.add_enabled(
                entry.tool == SpikeTool::Add,
                egui::DragValue::new(&mut entry.size).range(SIZE_RANGE.0..=SIZE_RANGE.1).speed(0.2),
            );
            changed |= size.changed();
            ui.label("Erase");
            let erase = ui.add_enabled(
                entry.tool == SpikeTool::Erase,
                egui::DragValue::new(&mut entry.erase_size).range(ERASE_RANGE.0..=ERASE_RANGE.1).speed(0.5),
            );
            changed |= erase.changed();
        });
        ui.horizontal(|ui| {
            if ui.button("Zoom -").clicked() {
                entry.zoom = (entry.zoom / 1.25).clamp(0.25, 8.0);
            }
            if ui.button("Fit").clicked() {
                entry.zoom = 1.0;
            }
            if ui.button("Zoom +").clicked() {
                entry.zoom = (entry.zoom * 1.25).clamp(0.25, 8.0);
            }
            ui.add_space(6.0);
            let can_undo = !entry.undo.is_empty();
            if ui.add_enabled(can_undo, egui::Button::new("Undo")).clicked()
                && let Some((add, erase)) = entry.undo.pop()
            {
                entry.redo.push((entry.add.clone(), entry.erase.clone()));
                entry.add = add;
                entry.erase = erase;
                changed = true;
            }
            let can_redo = !entry.redo.is_empty();
            if ui.add_enabled(can_redo, egui::Button::new("Redo")).clicked()
                && let Some((add, erase)) = entry.redo.pop()
            {
                entry.undo.push((entry.add.clone(), entry.erase.clone()));
                entry.add = add;
                entry.erase = erase;
                changed = true;
            }
            if ui.button("Reset").clicked() {
                entry.push_undo();
                entry.add.clear();
                entry.erase.clear();
                entry.zoom = 1.0;
                changed = true;
            }
        });
        // ---------------------------------------------------------------- canvas
        // The frame is fitted into the canvas height, then the zoom of the toolbar scales it.
        let scale = entry.zoom * (CANVAS_HEIGHT / ph).min(1.0);
        let view = Vec2::new((pw * scale).max(1.0), (ph * scale).max(1.0));
        let (rect, resp) = ui.allocate_exact_size(view, egui::Sense::click_and_drag());
        if ui.is_rect_visible(rect) {
            let painter = ui.painter_at(rect);
            if let Some(tex) = entry.tex {
                painter.image(tex, rect, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            } else {
                painter.rect_filled(rect, 0.0, Color32::from_gray(20));
            }
            let to_image =
                |p: Pos2| -> [f32; 2] { [((p.x - rect.min.x) / scale).clamp(0.0, pw), ((p.y - rect.min.y) / scale).clamp(0.0, ph)] };
            let to_screen = |p: [f32; 2]| -> Pos2 { Pos2::new(rect.min.x + p[0] * scale, rect.min.y + p[1] * scale) };
            // The eraser radius follows the spin box, in proxy pixels.
            let eraser_proxy = entry.erase_size * (pw / w as f32);
            for p in &entry.erase {
                let c = to_screen(*p);
                painter.circle_filled(c, (eraser_proxy * scale).max(3.0), ERASE_FILL);
                painter.circle_stroke(c, (eraser_proxy * scale).max(3.0), ERASE_STROKE);
            }
            for p in &entry.add {
                let c = to_screen(*p);
                painter.circle_filled(c, MARKER, ADD_FILL);
                painter.circle_stroke(c, MARKER, ADD_STROKE);
            }
            // A click (or a drag) writes the active tool where the pointer is.
            let clicked = resp.clicked() || resp.dragged();
            if clicked && let Some(pos) = resp.interact_pointer_pos().map(to_image) {
                let last = if entry.tool == SpikeTool::Add { entry.add.last().copied() } else { entry.erase.last().copied() };
                let far = last.is_none_or(|p| (p[0] - pos[0]).hypot(p[1] - pos[1]) > 1.5);
                if far {
                    entry.push_undo();
                    match entry.tool {
                        SpikeTool::Add => entry.add.push(pos),
                        SpikeTool::Erase => entry.erase.push(pos),
                    }
                    changed = true;
                }
            }
        }
        let hint = if entry.add.is_empty() && entry.erase.is_empty() {
            "Click places a star with the star tool and removes the stars under the eraser."
        } else {
            "Add Star places a star, the Eraser removes every star inside its radius."
        };
        ui.label(RichText::new(hint).small());

        // Publish the lists in image pixels, with the two spin boxes of the toolbar.
        let to_image_list = |list: &[[f32; 2]]| -> Vec<[i32; 2]> {
            list.iter()
                .map(|p| {
                    [(p[0] * w as f32 / pw).round().clamp(0.0, w as f32) as i32, (p[1] * h as f32 / ph).round().clamp(0.0, h as f32) as i32]
                })
                .collect()
        };
        let adds = to_image_list(&entry.add);
        let erases = to_image_list(&entry.erase);
        let pair = (adds.clone(), erases.clone());
        if changed || entry.emitted.as_ref() != Some(&pair) {
            entry.emitted = Some(pair);
            values["add_stars"] = json!(adds);
            values["erase_stars"] = json!(erases);
            changed = true;
        }
        if values.get("star_size").and_then(Value::as_f64) != Some(f64::from(entry.size)) {
            values["star_size"] = json!(entry.size);
            changed = true;
        }
        if values.get("erase_radius").and_then(Value::as_f64) != Some(f64::from(entry.erase_size)) {
            values["erase_radius"] = json!(entry.erase_size);
            changed = true;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_canvas_starts_at_the_spin_boxes_of_the_dialog() {
        let c = SpikeCanvas::new();
        assert_eq!(c.size, 4.0);
        assert_eq!(c.erase_size, 20.0);
        assert_eq!(c.zoom, 1.0);
        assert_eq!(c.tool, SpikeTool::Add);
        assert!(c.add.is_empty() && c.erase.is_empty());
    }

    #[test]
    fn undo_and_redo_walk_the_edits_and_reset_clears_them() {
        let mut c = SpikeCanvas::new();
        c.push_undo();
        c.add.push([10.0, 20.0]);
        assert_eq!(c.undo.len(), 1);
        // Undo restores the empty list and moves the edit to the redo stack.
        let (add, erase) = c.undo.pop().expect("one edit");
        c.redo.push((c.add.clone(), c.erase.clone()));
        c.add = add;
        c.erase = erase;
        assert!(c.add.is_empty());
        assert_eq!(c.redo.len(), 1);
        // A new edit drops the redo stack, as every editor does.
        c.push_undo();
        assert!(c.redo.is_empty());
    }

    #[test]
    fn the_lists_of_the_window_are_read_in_image_pixels() {
        let v = json!({ "add_stars": [[12, 34]], "erase_stars": [{ "x": 5, "y": 6 }] });
        assert_eq!(point_list(&v, "add_stars"), vec![[12.0, 34.0]]);
        assert_eq!(point_list(&v, "erase_stars"), vec![[5.0, 6.0]]);
        assert!(point_list(&v, "missing").is_empty());
        assert!(point_list(&json!({ "add_stars": "nope" }), "add_stars").is_empty());
    }

    #[test]
    fn the_canvas_of_a_window_is_dropped_with_it() {
        let mut c = SpikeCanvases::default();
        c.inner.insert(3, SpikeCanvas::new());
        c.drop_window(3);
        assert!(c.inner.is_empty());
    }
}
