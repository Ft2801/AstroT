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

use egui::Color32;
use egui::{Pos2, RichText, Stroke, TextureOptions, Vec2};
use serde_json::Value;
use std::collections::HashMap;

/// The longest side of the picture on the canvas: enough of it for a star to be recognised.
const PROXY_MAX: f32 = 2048.0;
const MARKER: f32 = 5.0;
const BG_STRETCH: u8 = 1;

const MARKER_FILL: Color32 = Color32::from_rgba_premultiplied(0x20, 0x80, 0xff, 90);
const MARKER_STROKE: Stroke = Stroke { width: 1.5, color: Color32::from_rgb(0x60, 0xc0, 0xff) };
const MARKER_ACTIVE: Stroke = Stroke { width: 2.0, color: Color32::from_rgb(0xff, 0xe0, 0x40) };

/// One point of a window: the parameter it writes, and whether it writes `x,y` as text.
#[derive(Debug)]
pub struct Slot {
    pub key: &'static str,
    pub label: &'static str,
    /// The command takes the point as a `x,y` string (`-p0=`, `-target=`) instead of two numbers.
    pub pair: bool,
    pub optional: bool,
}

/// The points of each repair window.
pub fn slots_of(command: &str) -> &'static [Slot] {
    const STAR: &[Slot] = &[Slot { key: "xy", label: "Star", pair: false, optional: false }];
    const LINE: &[Slot] = &[
        Slot { key: "p0", label: "Start", pair: true, optional: false },
        Slot { key: "p1", label: "End", pair: true, optional: false },
        Slot { key: "mid", label: "Middle", pair: true, optional: true },
    ];
    match command {
        "dynpsf" => STAR,
        "linear_defect" => LINE,
        _ => &[],
    }
}

/// State of the point canvas of one repair window.
#[derive(Default)]
pub struct DefectCanvas {
    /// One entry per slot, in proxy pixels.
    pub points: Vec<Option<[f32; 2]>>,
    /// Slot the next click writes.
    pub active: usize,
    pub undo: Vec<Vec<Option<[f32; 2]>>>,
    init: bool,
    drag: Option<usize>,
    /// The points in the parameters as this canvas last left them.
    seen: Option<Vec<Option<[i64; 2]>>>,
    bg: Option<(egui::TextureHandle, u64, u64)>,
}

impl std::fmt::Debug for DefectCanvas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DefectCanvas").field("points", &self.points.len()).field("active", &self.active).finish_non_exhaustive()
    }
}

/// The canvases of the open repair windows (the state dies with the window).
#[derive(Default, Debug)]
pub struct DefectCanvases {
    pub inner: HashMap<u64, DefectCanvas>,
}

impl DefectCanvases {
    pub fn drop_window(&mut self, id: u64) {
        self.inner.remove(&id);
    }
}

/// `x,y` of a point as the command reads it.
fn pair_text(p: [f32; 2]) -> String {
    format!("{},{}", p[0].round() as i64, p[1].round() as i64)
}

/// The point a `x,y` parameter holds, if any.
fn parse_pair(v: Option<&Value>) -> Option<[f32; 2]> {
    let s = v?.as_str()?;
    let (a, b) = s.split_once(',')?;
    Some([a.trim().parse().ok()?, b.trim().parse().ok()?])
}

/// The points the parameters hold, in image pixels.
fn points_of(slots: &[Slot], values: &Value) -> Vec<Option<[i64; 2]>> {
    slots
        .iter()
        .map(|s| {
            if s.pair {
                parse_pair(values.get(s.key)).map(|p| [p[0].round() as i64, p[1].round() as i64])
            } else {
                let of = |k: &str| values.get(k).and_then(Value::as_f64).unwrap_or(0.0).round() as i64;
                Some([of("x"), of("y")]).filter(|p| p[0] > 0 || p[1] > 0)
            }
        })
        .collect()
}

impl crate::app::AstroTApp {
    /// The point section of a repair window: slot buttons, canvas and the hint line.
    pub(crate) fn defect_canvas_ui(&mut self, ui: &mut egui::Ui, id: u64, target: Option<u64>, command: &str, values: &mut Value) -> bool {
        let slots = slots_of(command);
        if slots.is_empty() {
            return false;
        }
        let Some(doc_id) = target else {
            ui.label(RichText::new(crate::l10n::t("No image selected.")).small());
            return false;
        };
        let Some((w, h, revision)) = self.session.doc(doc_id).map(|d| (d.image.width(), d.image.height(), d.revision)) else {
            return false;
        };
        if w == 0 || h == 0 {
            return false;
        }
        let flip = self.session.doc(doc_id).is_some_and(|d| !d.image.meta.display_top_down);
        let shrink = (PROXY_MAX / w.max(h) as f32).min(1.0);
        let (pw, ph) = ((w as f32 * shrink).floor().max(1.0), (h as f32 * shrink).floor().max(1.0));
        let tex = self.defect_canvas_bg(ui, id, doc_id, revision, pw, ph);
        let entry = self.defect_canvases.inner.entry(id).or_default();
        // The points follow the numbers under the canvas when they change there.
        let written = points_of(slots, values);
        if entry.seen.as_ref() != Some(&written) {
            entry.points = written.iter().map(|p| p.map(|p| [p[0] as f32 * pw / w as f32, p[1] as f32 * ph / h as f32])).collect();
            if !entry.init {
                entry.init = true;
                entry.active = entry.points.iter().position(Option::is_none).unwrap_or(0);
            }
            entry.seen = Some(written);
        }
        let mut changed = false;
        ui.horizontal(|ui| {
            for (i, s) in slots.iter().enumerate() {
                let set = entry.points.get(i).copied().flatten().is_some();
                let label = if s.optional {
                    format!("{} {}", crate::l10n::t(s.label), crate::l10n::t("(optional)"))
                } else {
                    crate::l10n::t(s.label).to_string()
                };
                let text = if set { RichText::new(format!("{label} *")) } else { RichText::new(label) };
                if ui.add(egui::Button::new(text).selected(entry.active == i)).clicked() {
                    entry.active = i;
                }
            }
            ui.separator();
            if ui.add_enabled(!entry.undo.is_empty(), egui::Button::new(crate::l10n::t("Undo"))).clicked()
                && let Some(prev) = entry.undo.pop()
            {
                entry.points = prev;
                changed = true;
            }
            if ui.add_enabled(entry.points.iter().any(Option::is_some), egui::Button::new(crate::l10n::t("Clear All"))).clicked() {
                entry.undo.push(entry.points.clone());
                entry.points = vec![None; slots.len()];
                entry.active = 0;
                changed = true;
            }
        });

        let height = if command == "dynpsf" { 400.0 } else { 340.0 };
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::BLACK);
        let size = Vec2::new(pw, ph);
        let fit = (rect.width() / pw).min(rect.height() / ph);
        let pan = if entry.drag.is_none() && resp.dragged() { resp.drag_delta() } else { Vec2::ZERO };
        let (zoom, shift) = crate::viewzoom::canvas_view(ui, id, &resp, size, fit, (0.05, 32.0), pan, false);
        let origin = rect.center() + shift - size * zoom / 2.0;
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
        // The line of a linear defect joins the two ends through the middle when it is set.
        let line: Vec<Pos2> = ["p0", "mid", "p1"]
            .iter()
            .filter_map(|k| slots.iter().position(|s| s.key == *k))
            .filter_map(|i| entry.points.get(i).copied().flatten())
            .map(to_screen)
            .collect();
        if line.len() >= 2 {
            for w in line.windows(2) {
                painter.line_segment([w[0], w[1]], MARKER_STROKE);
            }
        }
        let active = entry.active.min(slots.len().saturating_sub(1));
        for (i, p) in entry.points.iter().enumerate() {
            if let Some(p) = p {
                let c = to_screen(*p);
                painter.circle_filled(c, MARKER, MARKER_FILL);
                painter.circle_stroke(c, MARKER, if i == active { MARKER_ACTIVE } else { MARKER_STROKE });
            }
        }
        // The point under the pointer, on the screen.
        let under = |points: &[Option<[f32; 2]>], at: Pos2| {
            points.iter().position(|p| p.is_some_and(|p| (to_screen(p) - at).length() <= MARKER + 3.0))
        };
        if resp.clicked()
            && let Some(pos) = resp.interact_pointer_pos().and_then(to_image)
        {
            entry.undo.push(entry.points.clone());
            entry.points[active] = Some(pos);
            // The next empty slot takes over, so a click sequence fills the window in order.
            entry.active = entry.points.iter().position(Option::is_none).unwrap_or(active);
            changed = true;
        }
        if resp.secondary_clicked()
            && let Some(at) = resp.interact_pointer_pos()
            && let Some(i) = under(&entry.points, at)
        {
            entry.undo.push(entry.points.clone());
            entry.points[i] = None;
            changed = true;
        }
        // A press on a point takes it, so the drag that follows moves the point and not the view.
        if resp.contains_pointer()
            && ui.input(|i| i.pointer.primary_pressed())
            && let Some(at) = ui.input(|i| i.pointer.press_origin())
            && let Some(i) = under(&entry.points, at)
        {
            entry.drag = Some(i);
        }
        if resp.dragged()
            && let Some(pos) = resp.interact_pointer_pos().and_then(to_image)
            && let Some(i) = entry.drag
        {
            entry.points[i] = Some(pos);
            entry.active = i;
            changed = true;
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            entry.drag = None;
        }

        // The points in image pixels, on the parameters of the command.
        if changed {
            for (i, s) in slots.iter().enumerate() {
                let px = entry.points.get(i).copied().flatten().map(|p| {
                    [(p[0] * w as f32 / pw).round().clamp(0.0, w as f32 - 1.0), (p[1] * h as f32 / ph).round().clamp(0.0, h as f32 - 1.0)]
                });
                if s.pair {
                    values[s.key] = Value::String(px.map(pair_text).unwrap_or_default());
                } else {
                    let px = px.unwrap_or_default();
                    values["x"] = serde_json::json!(px[0] as i64);
                    values["y"] = serde_json::json!(px[1] as i64);
                }
            }
            entry.seen = Some(points_of(slots, values));
        }
        crate::viewzoom::set_canvas_unit(ui, id, pw / w as f32);
        crate::viewzoom::canvas_bar(ui, id);
        let missing: Vec<&str> = slots
            .iter()
            .enumerate()
            .filter(|(i, s)| !s.optional && entry.points.get(*i).copied().flatten().is_none())
            .map(|(_, s)| crate::l10n::t(s.label))
            .collect();
        let hint = if missing.is_empty() {
            "Click writes the active point, drag moves it, right click clears it; the wheel zooms and a drag of the image moves the view."
        } else {
            "Points still missing: they have to be written before the tool can run."
        };
        ui.label(RichText::new(crate::l10n::t(hint)).small());
        if !missing.is_empty() {
            ui.label(RichText::new(missing.join(", ")).small().color(Color32::from_rgb(0xff, 0xb0, 0x40)));
        }
        changed
    }

    pub(crate) fn defect_canvas_bg(
        &mut self,
        ui: &egui::Ui,
        window_id: u64,
        doc_id: u64,
        revision: u64,
        pw: f32,
        ph: f32,
    ) -> Option<egui::TextureId> {
        let (iw, ih) = (pw as usize, ph as usize);
        let entry = self.defect_canvases.inner.entry(window_id).or_default();
        if let Some((tex, cached_doc, cached_revision)) = &entry.bg
            && *cached_doc == doc_id
            && *cached_revision == revision
        {
            return Some(tex.id());
        }
        let doc = self.session.doc(doc_id)?.clone();
        let (w, h) = (doc.image.width(), doc.image.height());
        let shown = crate::viewcolor::on_screen(&doc.image);
        let planes: Vec<&[f32]> = shown.planes().collect();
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
        let tex = ui.ctx().load_texture(format!("defectcanvas.{window_id}"), img, TextureOptions::NEAREST);
        let tex_id = tex.id();
        let entry = self.defect_canvases.inner.entry(window_id).or_default();
        entry.bg = Some((tex, doc_id, revision));
        Some(tex_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_repair_window_has_its_points() {
        assert_eq!(slots_of("dynpsf").len(), 1, "the PSF window measures the star picked on it");
        let line: Vec<&str> = slots_of("linear_defect").iter().map(|s| s.key).collect();
        assert_eq!(line, ["p0", "p1", "mid"]);
        assert!(slots_of("linear_defect")[2].optional);
        assert!(slots_of("banding_reduction").is_empty(), "the banding reducer places no point");
    }

    #[test]
    fn a_point_round_trips_through_the_parameter_text() {
        assert_eq!(pair_text([12.4, 340.6]), "12,341");
        assert_eq!(parse_pair(Some(&serde_json::json!("12,341"))), Some([12.0, 341.0]));
        assert_eq!(parse_pair(Some(&serde_json::json!(""))), None);
        assert_eq!(parse_pair(None), None);
    }
}
