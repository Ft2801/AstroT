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

use crate::app::AstroTApp;

/// Longest side of the preview, in pixels: the mask is smooth, so the proxy keeps its shape.
const PREVIEW_MAX: usize = 480;

/// Display height of the panel.
const PANEL_HEIGHT: f32 = 220.0;

/// One preview: the texture of the mask, the parameters it was built from and the note shown
/// under it (the mask of a file, the reason it could not be read).
#[derive(Default)]
pub struct DarkMaskPreview {
    pub tex: Option<(egui::TextureHandle, String)>,
    pub error: Option<String>,
}

/// The texture of a preview is a handle of the painter, which carries no printable state: the
/// debug form names it and gives the note and the error of the preview.
impl std::fmt::Debug for DarkMaskPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DarkMaskPreview")
            .field("texture", &self.tex.as_ref().map(|(_, note)| note.as_str()))
            .field("error", &self.error)
            .finish()
    }
}

/// The previews of the open windows, keyed by window id.
#[derive(Default, Debug)]
pub struct DarkMaskPreviews {
    pub inner: HashMap<u64, DarkMaskPreview>,
}

impl AstroTApp {
    /// Drop the preview of a closed window (the texture of a closed window would leak otherwise).
    pub(crate) fn drop_dark_mask(&mut self, id: u64) {
        self.dark_masks.inner.remove(&id);
    }

    /// Proxy size of the preview: the frame scaled so its longest side is [`PREVIEW_MAX`].
    pub fn dark_mask_proxy(w: usize, h: usize) -> [usize; 2] {
        if w == 0 || h == 0 {
            return [1, 1];
        }
        let scale = (PREVIEW_MAX as f64 / w.max(h) as f64).min(1.0);
        [((w as f64 * scale).round() as usize).max(1), ((h as f64 * scale).round() as usize).max(1)]
    }

    /// The darkness mask panel of the dark enhancement window.
    pub(crate) fn dark_mask_ui(&mut self, ui: &mut egui::Ui, id: u64, target: Option<u64>, values: &Value) {
        let t = crate::theme::PALETTE;
        let Some(doc_id) = target else { return };
        let Some(doc) = self.session.doc(doc_id) else { return };
        let (w, h) = (doc.image.width(), doc.image.height());
        let [pw, ph] = Self::dark_mask_proxy(w, h);
        let scales = values.get("scales").and_then(Value::as_i64).unwrap_or(6);
        let gamma = values.get("mask_gamma").and_then(Value::as_f64).unwrap_or(1.0);
        let iterations = values.get("iterations").and_then(Value::as_i64).unwrap_or(2);
        let boost = values.get("boost").and_then(Value::as_f64).unwrap_or(5.0);
        let mask_path = values.get("mask").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        let key = format!("{}:{}:{scales}:{gamma}:{iterations}:{mask_path}:{w}x{h}", doc.id, doc.revision);
        if self.dark_masks.inner.get(&id).and_then(|e| e.tex.as_ref()).map(|(_, k)| k == &key) != Some(true) {
            let built = Self::bake_dark_mask(doc, ui, values, &mask_path, [pw, ph], [w, h], scales, gamma, iterations, boost);
            let entry = self.dark_masks.inner.entry(id).or_default();
            match built {
                Ok((tex, note)) => {
                    entry.tex = Some((tex, key));
                    entry.error = note;
                }
                Err(msg) => {
                    entry.tex = None;
                    entry.error = Some(msg);
                }
            }
        }
        let top_down = self.session.doc(doc_id).is_none_or(|d| d.image.meta.display_top_down);
        let entry = self.dark_masks.inner.entry(id).or_default();
        ui.label(
            egui::RichText::new(
                crate::l10n::t_dyn(&format!("Darkness mask of the frame, {pw} x {ph} preview (scales {scales}, gamma {gamma:.2})"))
                    .into_owned(),
            )
            .small()
            .color(t.status_text),
        );
        if let Some((tex, _)) = &entry.tex {
            let scale = (ui.available_width() / pw as f32).min(PANEL_HEIGHT / ph as f32).max(0.05);
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(pw as f32 * scale, ph as f32 * scale), egui::Sense::hover());
            ui.painter().image(tex.id(), rect, crate::theme::image_uv(top_down), egui::Color32::WHITE);
        }
        if let Some(note) = &entry.error {
            ui.label(egui::RichText::new(crate::l10n::t_dyn(note).into_owned()).small().color(t.status_text));
        }
    }

    /// Builds the preview texture: the luminance of the frame at the proxy size, its mask through
    /// the parameters of the window, drawn grey.
    #[allow(clippy::too_many_arguments)]
    fn bake_dark_mask(
        doc: &crate::session::Document,
        ui: &egui::Ui,
        values: &Value,
        mask_path: &str,
        proxy: [usize; 2],
        full: [usize; 2],
        scales: i64,
        gamma: f64,
        iterations: i64,
        boost: f64,
    ) -> Result<(egui::TextureHandle, Option<String>), String> {
        use astrot_color::wavescale::{Convolution, DseParams, LabPath, Reconstruction};
        let [pw, ph] = proxy;
        let [w, h] = full;
        if w == 0 || h == 0 {
            return Err("The frame is empty.".into());
        }
        let mut params = DseParams {
            scales: scales.clamp(2, 10) as usize,
            boost,
            mask_gamma: gamma as f32,
            iterations: iterations.clamp(1, 10) as usize,
            lab: LabPath::Direct,
            conv: Convolution::Scipy,
            rec: Reconstruction::ResidualFirst,
            external_mask: None,
        };
        // The proxy luminance: the colour planes through the same conversion the command uses.
        let planes: Vec<Vec<f32>> = doc.image.planes().map(|p| p.to_vec()).collect();
        let (sx, sy) = (w as f32 / pw as f32, h as f32 / ph as f32);
        let sample = |c: usize, x: usize, y: usize| {
            let fx = ((x as f32 * sx) as usize).min(w - 1);
            let fy = ((y as f32 * sy) as usize).min(h - 1);
            planes.get(c).and_then(|p| p.get(fy * w + fx)).copied().unwrap_or(0.0)
        };
        let mut scaled = vec![0f32; pw * ph];
        if planes.len() >= 3 {
            let mut lum = vec![0f32; pw * ph];
            let red: Vec<f32> = crate::parx::collect_range(pw * ph, |i| sample(0, i % pw, i / pw));
            let green: Vec<f32> = crate::parx::collect_range(pw * ph, |i| sample(1, i % pw, i / pw));
            let blue: Vec<f32> = crate::parx::collect_range(pw * ph, |i| sample(2, i % pw, i / pw));
            let refs: [&[f32]; 3] = [&red, &green, &blue];
            lum.copy_from_slice(&astrot_color::wavescale::dse_luminance(&refs, pw, ph, &params));
            scaled.copy_from_slice(&lum);
        } else {
            crate::parx::each_mut_enum(&mut (scaled)[..], |i, v| {
                *v = sample(0, i % pw, i / pw);
            });
        }
        let mut note = None;
        if !mask_path.is_empty() {
            let path = self::resolve_from(doc, mask_path);
            match astrot_io::load(std::path::Path::new(&path)) {
                Ok(mask) if mask.width() == w && mask.height() == h => {
                    let src: Vec<f32> = (0..pw * ph)
                        .map(|i| {
                            let (x, y) = (i % pw, i / pw);
                            let fx = ((x as f32 * sx) as usize).min(w - 1);
                            let fy = ((y as f32 * sy) as usize).min(h - 1);
                            mask.plane(0).and_then(|p| p.get(fy * w + fx)).copied().unwrap_or(0.0).clamp(0.0, 1.0)
                        })
                        .collect();
                    params.external_mask = Some(src);
                    note = Some(format!("The mask of {mask_path} is multiplied into the darkness mask."));
                }
                Ok(mask) => {
                    return Err(format!("The mask is {}x{} but the frame is {w}x{h}: the mask is not shown.", mask.width(), mask.height()));
                }
                Err(e) => return Err(format!("The mask {mask_path} cannot be read: {e}")),
            }
        }
        let mask = astrot_color::wavescale::dse_mask(&scaled, pw, ph, &params);
        let peak = mask.iter().fold(0f32, |a, &v| a.max(v));
        let norm = if peak > 1e-6 { 1.0 / peak } else { 1.0 };
        let mut rgba = vec![0u8; pw * ph * 4];
        for (i, &m) in mask.iter().enumerate() {
            let v = (m * norm * 255.0).clamp(0.0, 255.0) as u8;
            rgba[i * 4] = v;
            rgba[i * 4 + 1] = v;
            rgba[i * 4 + 2] = v;
            rgba[i * 4 + 3] = 255;
        }
        let _ = values;
        let img = egui::ColorImage::from_rgba_unmultiplied([pw, ph], &rgba);
        Ok((ui.ctx().load_texture(format!("darkmask.{}", doc.id), img, TextureOptions::LINEAR), note))
    }
}

/// Resolves a path typed in the window against the folder of the frame, then against the session
/// folder, so a mask beside the image or in the working directory is found either way.
fn resolve_from(doc: &crate::session::Document, path: &str) -> String {
    let p = std::path::Path::new(path);
    if p.is_absolute() {
        return path.to_string();
    }
    if let Some(parent) = doc.path.as_ref().and_then(|d| d.parent())
        && parent.join(p).is_file()
    {
        return parent.join(p).display().to_string();
    }
    path.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_proxy_keeps_the_shape_of_the_frame() {
        assert_eq!(AstroTApp::dark_mask_proxy(960, 480), [480, 240]);
        assert_eq!(AstroTApp::dark_mask_proxy(120, 60), [120, 60], "a small frame is not upscaled");
        assert_eq!(AstroTApp::dark_mask_proxy(0, 0), [1, 1]);
        let [w, h] = AstroTApp::dark_mask_proxy(3000, 2000);
        assert_eq!((w, h), (480, 320));
    }
}
