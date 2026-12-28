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

use egui::{Color32, ColorImage, RichText, TextureOptions};

use crate::app::AstroTApp;
use crate::session::LogLevel;
use crate::state::WindowKind;
use crate::theme::PALETTE;

/// One rendered page, ready to be uploaded as a texture.
#[derive(Debug)]
pub(crate) struct RenderedPage {
    pub count: usize,
    pub image: ColorImage,
}

/// Rasterise one page of a PDF file. The page count comes back with the image so the window can
/// show it without parsing the file a second time.
pub(crate) fn render_page(path: &str, page: usize, scale: f32) -> Result<RenderedPage, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let pdf = hayro::hayro_syntax::Pdf::new(bytes).map_err(|e| format!("{path}: {e:?}"))?;
    let pages = pdf.pages();
    let count = pages.len();
    if count == 0 {
        return Err("The document has no pages".into());
    }
    let index = page.min(count - 1);
    let cache = hayro::RenderCache::new();
    let interpreter = hayro::hayro_interpret::InterpreterSettings::default();
    let settings = hayro::RenderSettings::default();
    let pixmap_settings = hayro::PixmapSettings { x_scale: scale, y_scale: scale, bg_color: hayro::vello_cpu::color::palette::css::WHITE };
    let pixmap = hayro::render(&pages[index], &cache, &interpreter, &settings, &pixmap_settings);
    let (w, h) = (pixmap.width() as usize, pixmap.height() as usize);
    if w == 0 || h == 0 {
        return Err("The page is empty".into());
    }
    let data = pixmap.data_as_u8_slice();
    // The rasteriser works in premultiplied RGBA; the page is drawn over white, so the alpha is
    // opaque and the components only need the division when it is not.
    let mut rgba = Vec::with_capacity(w * h * 4);
    for px in data.as_chunks::<4>().0 {
        let a = px[3];
        if a == 255 {
            rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
        } else if a == 0 {
            rgba.extend_from_slice(&[255, 255, 255, 255]);
        } else {
            let un = |c: u8| ((u32::from(c) * 255) / u32::from(a)).min(255) as u8;
            rgba.extend_from_slice(&[un(px[0]), un(px[1]), un(px[2]), 255]);
        }
    }
    Ok(RenderedPage { count, image: ColorImage::from_rgba_unmultiplied([w, h], &rgba) })
}

impl AstroTApp {
    /// The PDF window: the path, the page, the zoom and the page itself.
    pub(crate) fn pdf_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::Pdf { path, page, scale }) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let (mut path, mut page, mut scale) = (path, page, scale);
        let mut reopen = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(crate::l10n::t("File:")).color(t.console_text));
            let response = ui.add(
                egui::TextEdit::singleline(&mut path)
                    .hint_text(crate::examples::shown("manual.pdf"))
                    .desired_width(ui.available_width() - crate::qt::button_width(ui, crate::l10n::t("Open"))),
            );
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                reopen = true;
            }
            if ui.button(crate::l10n::t("Open")).clicked() {
                reopen = true;
            }
        });
        let key = (page, (scale * 100.0).round() as u32);
        if reopen || self.pdf_textures.get(&id).map(|(_, k, _)| *k != key).unwrap_or(true) {
            if path.trim().is_empty() {
                self.pdf_textures.remove(&id);
            } else {
                match render_page(path.trim(), page, scale) {
                    Ok(rendered) => {
                        self.pdf_count = rendered.count;
                        let texture = ui.ctx().load_texture(format!("pdf.{id}"), rendered.image, TextureOptions::LINEAR);
                        self.pdf_textures.insert(id, (page, key, texture));
                    }
                    Err(err) => {
                        self.pdf_textures.remove(&id);
                        self.session.log(LogLevel::Error, err);
                    }
                }
            }
        }
        let count = self.pdf_count.max(1);
        ui.horizontal(|ui| {
            if ui.button(crate::l10n::t("< Prev")).clicked() && page > 0 {
                page -= 1;
            }
            ui.label(RichText::new(crate::l10n::t_dyn(&format!("Page {} of {count}", page + 1)).into_owned()).color(t.console_text));
            if ui.button(crate::l10n::t("Next >")).clicked() && page + 1 < count {
                page += 1;
            }
            if ui.button("-").clicked() {
                scale = (scale / 1.25).clamp(0.25, 8.0);
            }
            ui.label(RichText::new(format!("{:.0}%", scale * 100.0)).color(t.console_text));
            if ui.button("+").clicked() {
                scale = (scale * 1.25).clamp(0.25, 8.0);
            }
            if ui.button(crate::l10n::t("Fit")).clicked() {
                scale = 1.0;
            }
        });
        ui.separator();
        egui::ScrollArea::both().id_salt(("pdf.page", id)).auto_shrink([false, false]).show(ui, |ui| match self.pdf_textures.get(&id) {
            Some((_, _, texture)) => {
                let size = texture.size_vec2();
                ui.add(egui::Image::new(texture).fit_to_exact_size(size));
            }
            None => {
                ui.label(RichText::new(crate::l10n::t("Open a PDF file to read it here.")).color(Color32::from_gray(160)));
            }
        });
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Pdf { path, page, scale };
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A one-page PDF with a blue rectangle over the whole page, written by hand so that the test
    /// does not need a document in the repository.
    fn minimal_pdf(width: usize, height: usize) -> Vec<u8> {
        let content = format!("0 0 1 rg 0 0 {width} {height} re f\n");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Contents 4 0 R /Resources << >> >>"),
            format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
        ];
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{body}\nendobj\n", i + 1));
        }
        let xref = out.len();
        out.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
        out.push_str("0000000000 65535 f \n");
        for offset in &offsets {
            out.push_str(&format!("{offset:010} 00000 n \n"));
        }
        out.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1));
        out.into_bytes()
    }

    #[test]
    fn a_page_is_rasterised_at_the_requested_zoom() {
        let dir = std::env::temp_dir().join(format!("astrot_pdf_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("one_page.pdf");
        std::fs::write(&path, minimal_pdf(200, 100)).unwrap();
        let page = render_page(&path.to_string_lossy(), 0, 1.0).expect("the page renders");
        assert_eq!(page.count, 1);
        assert_eq!((page.image.width(), page.image.height()), (200, 100));
        // The rectangle covers the page: the middle pixel is blue.
        let pixel = page.image.pixels[50 * 200 + 100];
        assert!(pixel.b() > 200 && pixel.r() < 80, "{pixel:?}");
        let doubled = render_page(&path.to_string_lossy(), 0, 2.0).expect("the page renders again");
        assert_eq!((doubled.image.width(), doubled.image.height()), (400, 200));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_a_document_is_refused_with_its_name() {
        let dir = std::env::temp_dir().join(format!("astrot_pdf_bad_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notes.pdf");
        std::fs::write(&path, b"this is not a document").unwrap();
        let err = render_page(&path.to_string_lossy(), 0, 1.0).expect_err("no page");
        assert!(err.contains("notes.pdf"), "{err}");
        let err = render_page("/definitely/not/here.pdf", 0, 1.0).expect_err("no file");
        assert!(err.contains("here.pdf"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
