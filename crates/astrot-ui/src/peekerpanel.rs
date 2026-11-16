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

use egui::TextureOptions;
use serde_json::Value;
use std::collections::HashMap;

/// Display stretch of the mosaic: the automatic stretch of the frame.
const BG_STRETCH: u8 = 1;

/// One crop of the mosaic, in image pixels: left, top, side.
pub fn crop_rects(w: usize, h: usize, grid: usize, panel: usize) -> Vec<(usize, usize, usize)> {
    let grid = grid.clamp(2, 10);
    let panel = panel.clamp(1, w.min(h).max(1));
    let mut out = Vec::with_capacity(grid * grid);
    for j in 0..grid {
        for i in 0..grid {
            // Evenly spaced origins from 0 to the last position that keeps the panel inside.
            let x = if grid == 1 { 0 } else { i * (w.saturating_sub(panel)) / (grid - 1) };
            let y = if grid == 1 { 0 } else { j * (h.saturating_sub(panel)) / (grid - 1) };
            out.push((x, y, panel));
        }
    }
    out
}

/// State of the mosaic of one Image Peeker window.
#[derive(Default)]
pub struct PeekerPanel {
    /// Texture with the mosaic and the key it was baked from (document, settings).
    tex: Option<(egui::TextureHandle, String)>,
    /// Reported when the frame cannot be cut (empty document).
    error: Option<String>,
}

impl std::fmt::Debug for PeekerPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeekerPanel").field("baked", &self.tex.is_some()).finish_non_exhaustive()
    }
}

/// The mosaics of the open Image Peeker windows (the state dies with the window).
#[derive(Default, Debug)]
pub struct PeekerPanels {
    pub inner: HashMap<u64, PeekerPanel>,
}

impl PeekerPanels {
    pub fn drop_window(&mut self, id: u64) {
        self.inner.remove(&id);
    }
}

impl crate::app::AstroTApp {
    /// The mosaic section of the Image Peeker window.
    pub(crate) fn peeker_panel_ui(&mut self, ui: &mut egui::Ui, id: u64, target: Option<u64>, values: &Value) {
        let Some(doc_id) = target else {
            ui.label(egui::RichText::new(crate::l10n::t("No image selected.")).small());
            return;
        };
        let Some((w, h, revision)) = self.session.doc(doc_id).map(|d| (d.image.width(), d.image.height(), d.revision)) else {
            return;
        };
        if w == 0 || h == 0 {
            return;
        }
        let grid = values.get("grid").and_then(Value::as_u64).unwrap_or(3) as usize;
        let panel = values.get("panel").and_then(Value::as_u64).unwrap_or(256) as usize;
        let sep = values.get("sep").and_then(Value::as_u64).unwrap_or(4) as usize;
        let key = format!("{doc_id}:{revision}:{grid}:{panel}:{sep}:{w}x{h}");
        let stale = self.peeker_panels.inner.get(&id).and_then(|e| e.tex.as_ref()).map(|(_, k)| k != &key).unwrap_or(true);
        if stale {
            let baked = self.bake_mosaic(ui, doc_id, grid, panel, sep);
            let entry = self.peeker_panels.inner.entry(id).or_default();
            match baked {
                Some((tex, msg)) => {
                    entry.tex = Some((tex, key));
                    entry.error = msg;
                }
                None => entry.error = Some("The frame cannot be cut into crops.".to_string()),
            }
        }
        let top_down = self.session.doc(doc_id).is_none_or(|d| d.image.meta.display_top_down);
        let entry = self.peeker_panels.inner.entry(id).or_default();
        let side = panel.min(w.min(h)).max(1);
        ui.label(
            egui::RichText::new(crate::l10n::t_dyn(&format!("{grid} x {grid} crops of {side} px, {sep} px apart, frame {w} x {h}")))
                .small()
                .color(egui::Color32::from_rgb(0xb0, 0xb0, 0xb0)),
        );
        if let Some((tex, _)) = &entry.tex {
            let side_px = (grid * panel + (grid + 1) * sep).max(1) as f32;
            let scale = (ui.available_width() / side_px).min(1.0);
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(side_px * scale, side_px * scale), egui::Sense::hover());
            ui.painter().image(tex.id(), rect, crate::theme::image_uv(top_down), egui::Color32::WHITE);
        } else if let Some(err) = &entry.error {
            ui.label(egui::RichText::new(err.clone()).small().color(egui::Color32::from_rgb(0xff, 0xb0, 0x40)));
        }
    }

    /// Builds the mosaic texture of the document: every crop through the automatic stretch, pasted
    /// on a dark canvas with the gap of the window.
    fn bake_mosaic(
        &self,
        ui: &egui::Ui,
        doc_id: u64,
        grid: usize,
        panel: usize,
        sep: usize,
    ) -> Option<(egui::TextureHandle, Option<String>)> {
        let doc = self.session.doc(doc_id)?;
        let (w, h) = (doc.image.width(), doc.image.height());
        if w == 0 || h == 0 {
            return None;
        }
        let side = panel.min(w.min(h)).max(1);
        let (mw, mh) = (grid * side + (grid + 1) * sep, grid * side + (grid + 1) * sep);
        let planes: Vec<&[f32]> = doc.image.planes().collect();
        let luts = astrot_engine::tstar_display_luts(BG_STRETCH, &planes);
        let mut rgb = vec![0u8; mw * mh * 3];
        let mut note = None;
        // Clamp the display stretch and convert every pixel of the crops only once.
        let lut = |c: usize, v: f32| (astrot_engine::tstar_lut_lookup(&luts[c], v).clamp(0.0, 1.0) * 255.0) as u8;
        for (k, (cx, cy, s)) in crop_rects(w, h, grid, side).into_iter().enumerate() {
            let (gi, gj) = (k % grid, k / grid);
            let (ox, oy) = (sep + gi * (side + sep), sep + gj * (side + sep));
            for y in 0..s {
                let sy = (cy + y).min(h - 1);
                for x in 0..s {
                    let sx = (cx + x).min(w - 1);
                    let i = sy * w + sx;
                    let (r, g, b) = if planes.len() >= 3 {
                        (planes[0][i], planes[1][i], planes[2][i])
                    } else {
                        (planes[0][i], planes[0][i], planes[0][i])
                    };
                    let o = ((oy + y) * mw + ox + x) * 3;
                    rgb[o] = lut(0, r);
                    rgb[o + 1] = lut(1, g);
                    rgb[o + 2] = lut(2, b);
                }
            }
        }
        if panel > w.min(h) {
            note = Some(format!("The frame is smaller than the panel: every crop is shown whole at {side} px."));
        }
        let img = egui::ColorImage::from_rgb([mw, mh], &rgb);
        // The context of the frame is the one the caller draws into; the texture lives in the window.
        Some((ui.ctx().load_texture(format!("peeker.{doc_id}"), img, TextureOptions::LINEAR), note))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crops_reach_every_corner_of_the_frame() {
        let c = crop_rects(1000, 800, 3, 200);
        assert_eq!(c.len(), 9);
        assert_eq!(c[0], (0, 0, 200), "top left");
        assert_eq!(c[2], (800, 0, 200), "top right");
        assert_eq!(c[6], (0, 600, 200), "bottom left");
        assert_eq!(c[8], (800, 600, 200), "bottom right");
        assert_eq!(c[4], (400, 300, 200), "centre");
    }

    #[test]
    fn a_small_frame_is_shown_whole_and_a_big_panel_is_clamped() {
        let c = crop_rects(60, 40, 2, 256);
        assert_eq!(c[0], (0, 0, 40));
        assert_eq!(c[3], (20, 0, 40));
        // A grid of one is clamped to the smallest grid the command accepts (2 x 2).
        assert_eq!(crop_rects(100, 100, 1, 50), vec![(0, 0, 50), (50, 0, 50), (0, 50, 50), (50, 50, 50)]);
    }
}
