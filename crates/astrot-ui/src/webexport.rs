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

//! The Export for the Web window: the open image as a picture for a site, a forum or a phone. The
//! size, the quality, the signature and the stretch are chosen in one place, the preview is the
//! file as it will be written, and the choices can be kept as presets.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use astrot_engine::WebOptions;
use egui::{Color32, Rect, RichText, Vec2};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending, ViewTex};
use crate::qt;
use crate::session::LogLevel;
use crate::state::WindowKind;

/// What the Export for the Web window holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WebForm {
    pub doc: Option<u64>,
    pub options: WebOptions,
    /// The preset the options come from, empty once they are changed.
    pub preset: String,
    /// The name typed for a new preset.
    pub name: String,
    pub presets: Vec<WebPreset>,
    pub loaded: bool,
    /// The file to write when no dialog of the system asks it (the control channel and the tests).
    pub out: String,
}

/// A set of options with its name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WebPreset {
    pub name: String,
    pub options: WebOptions,
}

/// The presets of the application, by the longest side.
const BUILT_IN: [(&str, u32, f64); 4] =
    [("Social networks (1080 px)", 1080, 92.0), ("Web (2048 px)", 2048, 90.0), ("4K screen (3840 px)", 3840, 92.0), ("Full size", 0, 95.0)];
const FORMATS: [(&str, &str); 3] = [("jpg", "JPEG"), ("png", "PNG"), ("webp", "WebP")];
const ANCHORS: [(&str, &str); 9] = [
    ("top_left", "Top left"),
    ("top_center", "Top center"),
    ("top_right", "Top right"),
    ("middle_left", "Middle left"),
    ("center", "Center"),
    ("middle_right", "Middle right"),
    ("bottom_left", "Bottom left"),
    ("bottom_center", "Bottom center"),
    ("bottom_right", "Bottom right"),
];

fn presets_file() -> PathBuf {
    astrot_core::dirs::data_home().unwrap_or_else(std::env::temp_dir).join("AstroT").join("web_presets.json")
}

fn load_presets(path: &Path) -> Vec<WebPreset> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_presets(path: &Path, presets: &[WebPreset]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(presets).map_err(|e| e.to_string())?;
    astrot_core::atomic::write_atomic(path, text.as_bytes()).map_err(|e| e.to_string())
}

/// The options of the preset `name` over those of now: a preset of the application changes the
/// size and the quality only.
fn preset_options(name: &str, own: &[WebPreset], now: &WebOptions) -> Option<WebOptions> {
    if let Some(p) = own.iter().find(|p| p.name == name) {
        return Some(p.options.clone());
    }
    BUILT_IN.iter().find(|p| p.0 == name).map(|(_, side, quality)| WebOptions { side: *side, quality: *quality, ..now.clone() })
}

/// The file made for a set of options, with the picture it shows.
pub(crate) struct Made {
    key: String,
    bytes: Vec<u8>,
    size: [usize; 2],
    rgba: Vec<u8>,
}

impl std::fmt::Debug for Made {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Made").field("key", &self.key).field("bytes", &self.bytes.len()).finish()
    }
}

/// The state of the window outside its form.
#[derive(Debug, Default)]
pub(crate) struct WebRun {
    made: Option<Made>,
    job: Option<(String, Receiver<Result<Made, String>>)>,
    /// The options that gave an error, not tried again until something changes, and the error.
    failed: Option<(String, String)>,
    /// The last file written.
    saved: Option<String>,
}

fn make(img: &astrot_core::Image, o: &WebOptions, signature: Option<&Path>, key: String) -> Result<Made, String> {
    let text = |e: astrot_core::Error| e.to_string();
    let picture = astrot_engine::web_picture(img, o, signature).map_err(text)?;
    let bytes = astrot_engine::web_bytes(&picture, o).map_err(text)?;
    let shown = astrot_engine::web_shown(picture, &bytes, o).map_err(text)?;
    let drawn = astrot_stretch::display::render_identity(&shown, 0, 0);
    Ok(Made { key, bytes, size: [drawn.width, drawn.height], rgba: drawn.rgba })
}

impl AstroTApp {
    pub(crate) fn open_web_export(&mut self) -> u64 {
        let doc = self.state.active_doc();
        if let Some(w) = self.state.windows.iter_mut().find(|w| matches!(w.kind, WindowKind::WebExport(_))) {
            let id = w.id;
            if let WindowKind::WebExport(f) = &mut w.kind
                && doc.is_some()
            {
                f.doc = doc;
            }
            self.state.activate(id);
            return id;
        }
        let doc = doc.or_else(|| self.session.docs.last().map(|d| d.id));
        let form = WebForm { doc, preset: BUILT_IN[1].0.into(), ..WebForm::default() };
        self.state.add_window("Export for the Web", WindowKind::WebExport(Box::new(form)), [1200.0, 680.0])
    }

    fn web_key(&self, f: &WebForm) -> Option<String> {
        let d = f.doc.and_then(|d| self.session.doc(d))?;
        Some(format!("{}:{}:{}", d.id, d.revision, serde_json::to_string(&f.options).unwrap_or_default()))
    }

    /// Makes the picture again when the image or the options have changed.
    fn web_refresh(&mut self, ctx: &egui::Context, f: &WebForm) {
        let Some(key) = self.web_key(f) else { return };
        if self.web.job.is_some()
            || self.web.made.as_ref().is_some_and(|m| m.key == key)
            || self.web.failed.as_ref().is_some_and(|x| x.0 == key)
        {
            return;
        }
        let Some(img) = f.doc.and_then(|d| self.session.doc(d)).map(|d| d.image.clone()) else { return };
        let o = f.options.clone();
        let signature = (!o.signature.trim().is_empty()).then(|| self.session.engine.resolve(o.signature.trim()));
        if !self.background_jobs {
            let done = make(&img, &o, signature.as_deref(), key.clone());
            self.web_done(key, done);
            return;
        }
        let (tx, rx) = channel();
        let (repaint, k) = (ctx.clone(), key.clone());
        let spawned = std::thread::Builder::new().name("astrot-web".into()).spawn(move || {
            let done = astrot_core::catch_panic("export_web", || Ok(make(&img, &o, signature.as_deref(), k)));
            let _ = tx.send(done.unwrap_or_else(|e| Err(e.to_string())));
            repaint.request_repaint();
        });
        match spawned {
            Ok(_) => self.web.job = Some((key, rx)),
            Err(e) => self.web.failed = Some((key, e.to_string())),
        }
    }

    fn web_done(&mut self, key: String, done: Result<Made, String>) {
        match done {
            Ok(m) => (self.web.made, self.web.failed) = (Some(m), None),
            Err(e) => {
                self.session.log(LogLevel::Error, format!("Export for the Web: {e}"));
                self.web.failed = Some((key, e));
            }
        }
    }

    /// The picture made in the background, taken at every frame.
    pub(crate) fn pump_web(&mut self, ctx: &egui::Context) {
        let Some((_, rx)) = &self.web.job else { return };
        let done = match rx.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => return ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            Err(TryRecvError::Disconnected) => Err("The tool stopped without a result.".into()),
        };
        if let Some((key, _)) = self.web.job.take() {
            self.web_done(key, done);
        }
    }

    /// Writes the picture of the preview; `path` takes the extension of the format.
    fn web_write(&mut self, path: &str, format: &str) {
        let Some(m) = &self.web.made else { return };
        let path = astrot_core::paths::with_default_extension(path, format).to_string_lossy().into_owned();
        match astrot_core::atomic::write_atomic(Path::new(&path), &m.bytes) {
            Ok(()) => {
                self.session.log(LogLevel::Success, format!("Web picture saved: {path}"));
                self.web.saved = Some(path);
            }
            Err(e) => self.session.log(LogLevel::Error, format!("Export for the Web: {e}")),
        }
    }

    fn web_export(&mut self, f: &WebForm) {
        let format = FORMATS.iter().find(|x| x.0 == f.options.format).copied().unwrap_or(FORMATS[0]);
        if !self.native_dialogs || !f.out.is_empty() {
            if !f.out.is_empty() {
                self.web_write(&f.out.clone(), format.0);
            }
            return;
        }
        if self.file_sheet.is_some() {
            return;
        }
        let title = f.doc.and_then(|d| self.session.doc(d)).map(|d| crate::filedlg::name_for(&d.title)).unwrap_or_default();
        let stem = if title.is_empty() { "image".into() } else { title };
        let shown =
            crate::filedlg::save_as_format(crate::l10n::t("Export for the Web"), &format!("{stem}_web.{}", format.0), format.1, format.0);
        self.file_dialog(
            shown,
            Box::new(move |app, chosen| {
                if let Some(path) = chosen.into_iter().next() {
                    app.web_write(&path, format.0);
                }
            }),
        );
    }

    fn web_pick_signature(&mut self, id: u64) {
        if !self.native_dialogs || self.file_sheet.is_some() {
            return;
        }
        let shown = crate::filedlg::run(crate::state::BrowserMode::Pick, crate::l10n::t("Select File"), "", "");
        self.file_dialog(
            shown,
            Box::new(move |app, chosen| {
                if let (Some(path), Some(WindowKind::WebExport(f))) =
                    (chosen.into_iter().next(), app.state.window_mut(id).map(|w| &mut w.kind))
                {
                    f.options.signature = path;
                }
            }),
        );
    }

    pub(crate) fn web_window_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(WindowKind::WebExport(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        qt::style(ui);
        if !f.loaded {
            (f.presets, f.loaded) = (load_presets(&presets_file()), true);
        }
        if f.doc.is_none_or(|d| self.session.doc(d).is_none()) {
            f.doc = self.session.docs.last().map(|d| d.id);
        }
        let ctx = ui.ctx().clone();
        let options = |list: &[(&str, &str)]| -> Vec<(String, String)> { list.iter().map(|(v, l)| ((*v).into(), (*l).into())).collect() };
        let docs: Vec<(String, String)> =
            self.session.docs.iter().map(|d| (d.id.to_string(), d.title.trim_end_matches('*').to_string())).collect();
        let before = (f.options.clone(), f.presets.clone());
        let (mut export, mut pick) = (false, false);
        let mut rects: Vec<(&str, Rect)> = Vec::new();
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                let labels = ["Image:", "Preset:", "Format:", "Longest side:", "Quality:", "Position:", "Width:", "Margin:", "Opacity:", "Highlights:", "From level:"];
                let w = labels.iter().map(|l| qt::text_width(ui, crate::l10n::t(l))).fold(0.0, f32::max).ceil() + 8.0;
                // the label, a slider of 200 px and its number box, in the frame of a group
                ui.set_width(w + 370.0);
                ui.set_min_height(h);
                let pick_one = |ui: &mut egui::Ui, label: &str, key: &str, value: &mut String, list: &[(String, String)]| {
                    let mut changed = false;
                    crate::seqtools::field(ui, w, label, |ui| {
                        let room = ui.available_width();
                        let old = value.clone();
                        qt::combo_fixed(ui, ("web", id, key), value, list, room);
                        changed = *value != old;
                    });
                    changed
                };
                let number = |ui: &mut egui::Ui, label: &str, v: &mut f64, range: (f64, f64, usize, f64), unit: &str| {
                    crate::seqtools::field(ui, w, label, |ui| {
                        qt::value_slider(ui, v, range, unit);
                    });
                };
                let mut doc = f.doc.map(|d| d.to_string()).unwrap_or_default();
                if pick_one(ui, "Image:", "doc", &mut doc, &docs) {
                    f.doc = doc.parse().ok();
                }
                let own = f.presets.iter().map(|p| (p.name.clone(), p.name.clone()));
                let mut names: Vec<(String, String)> = BUILT_IN.iter().map(|p| (p.0.to_string(), p.0.to_string())).chain(own).collect();
                if f.preset.is_empty() {
                    names.insert(0, (String::new(), "Custom".into()));
                }
                let mut preset = f.preset.clone();
                if pick_one(ui, "Preset:", "preset", &mut preset, &names)
                    && let Some(o) = preset_options(&preset, &f.presets, &f.options)
                {
                    (f.options, f.preset) = (o, preset);
                }
                ui.add_space(qt::SPACING);
                let chosen = f.options.clone();
                let o = &mut f.options;
                qt::group(ui, "Picture", |ui| {
                    pick_one(ui, "Format:", "format", &mut o.format, &options(&FORMATS));
                    let mut side = f64::from(o.side);
                    number(ui, "Longest side:", &mut side, (0.0, 8192.0, 0, 1.0), " px");
                    o.side = side.round().clamp(0.0, 65535.0) as u32;
                    ui.add_enabled_ui(o.format != "png", |ui| number(ui, "Quality:", &mut o.quality, (10.0, 100.0, 0, 1.0), " %"));
                    qt::check(ui, &mut o.stretch, "AutoStretch, for an image still linear");
                    ui.label(crate::l10n::t("0 px keeps the size of the image."));
                });
                qt::group(ui, "HDR photo", |ui| {
                    ui.add_enabled_ui(o.format == "jpg", |ui| {
                        let mut on = o.hdr > 0.0;
                        let r = qt::check(ui, &mut on, "Brighter stars on HDR phones and screens");
                        rects.push(("hdr", r.rect));
                        if r.changed() {
                            o.hdr = if on { 2.0 } else { 0.0 };
                        }
                        r.on_hover_text(crate::l10n::t(
                            "JPEG only: the file holds the normal picture and how much brighter its highlights are on an HDR screen. Other screens, and this preview, show the normal picture",
                        ));
                        ui.add_enabled_ui(on, |ui| {
                            let mut stops = if on { o.hdr.max(0.5) } else { 2.0 };
                            number(ui, "Highlights:", &mut stops, (0.5, 4.0, 1, 0.1), " EV");
                            if on {
                                o.hdr = stops;
                            }
                            number(ui, "From level:", &mut o.hdr_from, (0.0, 95.0, 0, 1.0), " %");
                        });
                    });
                });
                qt::group(ui, "Signature", |ui| {
                    ui.horizontal(|ui| {
                        let room = ui.available_width() - qt::button_width(ui, crate::l10n::t("Browse..."));
                        ui.add(
                            egui::TextEdit::singleline(&mut o.signature)
                                .hint_text(crate::l10n::t("PNG file, empty for none"))
                                .desired_width(room),
                        );
                        pick = ui.button(crate::l10n::t("Browse...")).clicked();
                    });
                    ui.add_enabled_ui(!o.signature.trim().is_empty(), |ui| {
                        pick_one(ui, "Position:", "anchor", &mut o.anchor, &options(&ANCHORS));
                        number(ui, "Width:", &mut o.size, (1.0, 100.0, 0, 1.0), " %");
                        number(ui, "Margin:", &mut o.margin, (0.0, 500.0, 0, 1.0), " px");
                        number(ui, "Opacity:", &mut o.opacity, (0.0, 100.0, 0, 1.0), " %");
                    });
                });
                if f.options != chosen {
                    f.preset.clear();
                }
                qt::group(ui, "Your presets", |ui| {
                    ui.horizontal(|ui| {
                        let buttons = qt::button_width(ui, crate::l10n::t("Save")) + qt::button_width(ui, crate::l10n::t("Delete"));
                        ui.add(
                            egui::TextEdit::singleline(&mut f.name)
                                .hint_text(crate::l10n::t("Name of the preset"))
                                .desired_width(ui.available_width() - buttons - 4.0),
                        );
                        let name = f.name.trim().to_string();
                        let free = !name.is_empty() && !BUILT_IN.iter().any(|p| p.0 == name);
                        let save = ui.add_enabled(free, egui::Button::new(crate::l10n::t("Save")));
                        rects.push(("save_preset", save.rect));
                        if save.clicked() {
                            f.presets.retain(|p| p.name != name);
                            f.presets.push(WebPreset { name: name.clone(), options: f.options.clone() });
                            f.preset = name;
                            f.name.clear();
                        }
                        let own = f.presets.iter().any(|p| p.name == f.preset);
                        if ui.add_enabled(own, egui::Button::new(crate::l10n::t("Delete"))).clicked() {
                            f.presets.retain(|p| p.name != f.preset);
                            f.preset.clear();
                        }
                    });
                });
                // the buttons on the bottom edge, whatever the rows above take
                let key = self.web_key(&f);
                let ready = self.web.job.is_none() && key.is_some() && self.web.made.as_ref().map(|m| &m.key) == key.as_ref();
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let r = ui.add_enabled(
                            ready,
                            egui::Button::new(RichText::new(crate::l10n::t("Export...")).color(Color32::WHITE))
                                .fill(qt::HIGHLIGHT)
                                .min_size(egui::vec2(110.0, qt::ROW_H)),
                        );
                        rects.push(("export", r.rect));
                        export = r.clicked();
                        if qt::button(ui, "Close", false).clicked() {
                            self.pending.push(Pending::CloseWindow(id));
                        }
                    });
                });
            });
            ui.vertical(|ui| {
                let room = ui.available_size();
                let status = qt::ROW_H + 2.0 * qt::SPACING;
                let size = (room - egui::vec2(0.0, qt::ROW_H + qt::SPACING + status)).max(egui::vec2(220.0, 160.0));
                let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
                rects.push(("canvas", rect));
                self.web_canvas(ui, id, rect, &resp);
                let bar = crate::viewzoom::canvas_bar(ui, id);
                rects.extend(["zoom_out", "zoom_in", "zoom_fit", "zoom_1"].into_iter().zip(bar));
                let (text, color) = match (&self.web.failed, &self.web.made, &self.web.saved) {
                    (Some((_, e)), ..) => (crate::l10n::t_dyn(e).to_string(), qt::HIGHLIGHT),
                    (_, Some(m), saved) => {
                        let mut t = crate::l10n::t("%1 x %2 pixels, %3 KB")
                            .replace("%1", &m.size[0].to_string())
                            .replace("%2", &m.size[1].to_string())
                            .replace("%3", &m.bytes.len().div_ceil(1024).to_string());
                        if let Some(path) = saved {
                            t = format!("{t}.  {}", crate::l10n::t("Saved %1").replace("%1", path));
                        }
                        (t, Color32::WHITE)
                    }
                    _ => (String::new(), Color32::WHITE),
                };
                ui.vertical_centered(|ui| {
                    ui.visuals_mut().override_text_color = Some(color);
                    qt::name_label(ui, &text);
                });
            });
        });
        for (name, r) in rects {
            self.note_rect(&format!("window.{id}.{name}"), r);
        }
        if f.options != before.0 {
            self.web.saved = None;
        }
        if f.presets != before.1
            && let Err(e) = save_presets(&presets_file(), &f.presets)
        {
            self.session.log(LogLevel::Error, format!("Export for the Web: {e}"));
        }
        // A slider that moves makes the picture once it is released.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.web_refresh(&ctx, &f);
        }
        if export {
            self.web_export(&f);
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::WebExport(f);
        }
        if pick {
            self.web_pick_signature(id);
        }
    }

    fn web_canvas(&mut self, ui: &mut egui::Ui, id: u64, rect: Rect, resp: &egui::Response) {
        ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(26, 26, 26));
        let painter = ui.painter().with_clip_rect(rect);
        let note = |text: &str| {
            let font = egui::FontId::proportional(crate::theme::TEXT);
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, crate::l10n::t(text), font, Color32::WHITE);
        };
        let Some(m) = &self.web.made else {
            note(if self.session.docs.is_empty() { "Open an image first." } else { "Preparing the picture..." });
            return;
        };
        let slot = id ^ (7u64 << 59);
        if self.aux_textures.get(&slot).is_none_or(|t| t.key != m.key) {
            // a video card refuses pictures larger than its limit: they are shown reduced
            let step = m.size[0].max(m.size[1]).div_ceil(ui.input(|i| i.max_texture_side).max(1)).max(1);
            let color = if step == 1 {
                crate::mdi::color_image(m.size, &m.rgba)
            } else {
                let size = m.size.map(|s| s.div_ceil(step));
                let at = |i: usize| (i / size[0] * step * m.size[0] + i % size[0] * step) * 4;
                let small: Vec<u8> = (0..size[0] * size[1]).flat_map(|i| m.rgba[at(i)..at(i) + 4].iter().copied()).collect();
                crate::mdi::color_image(size, &small)
            };
            let tex = ui.ctx().load_texture(format!("web-{id}"), color, egui::TextureOptions::LINEAR);
            self.aux_textures.insert(slot, ViewTex { key: m.key.clone(), tex, image_size: m.size, layers: None });
        }
        let Some(t) = self.aux_textures.get(&slot) else { return };
        let size = Vec2::new(m.size[0] as f32, m.size[1] as f32);
        let fit = (rect.width() / size.x).min(rect.height() / size.y).min(1.0);
        let (zoom, shift) = crate::viewzoom::canvas_view(ui, id, resp, size, fit, (0.05, 32.0), resp.drag_delta(), false);
        let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        painter.image(t.tex.id(), Rect::from_center_size(rect.center() + shift, size * zoom), uv, Color32::WHITE);
        if self.web.job.is_some() {
            crate::mdi::working_sign(&painter, rect, rect.center(), self.time, "Preparing the picture...", false);
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn the_window_writes_the_picture_of_its_preview() {
        let mut app = AstroTApp::new().without_splash();
        let img = astrot_core::Image::from_planar(300, 150, 3, vec![0.4; 300 * 150 * 3]).unwrap();
        let doc = app.session.add_image("m31.fit", img, None);
        app.show_doc(doc);
        app.open_web_export();
        let w = app.state.windows.iter().find(|w| matches!(w.kind, WindowKind::WebExport(_))).unwrap();
        let WindowKind::WebExport(f) = &w.kind else { panic!("no form") };
        let mut f = (**f).clone();
        assert_eq!(f.doc, Some(doc));
        f.options.side = 100;
        let ctx = egui::Context::default();
        app.web_refresh(&ctx, &f);
        assert_eq!(app.web.made.as_ref().unwrap().size, [100, 50]);
        let dir = std::env::temp_dir().join(format!("astrot_webui_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        f.out = dir.join("m31").display().to_string();
        app.web_export(&f);
        let back = astrot_io::load_as_stored(dir.join("m31.jpg")).unwrap();
        assert_eq!((back.width(), back.height()), (100, 50));
        // a signature that is not there is told, and does not leave the old picture ready to write
        f.options.signature = dir.join("none.png").display().to_string();
        app.web_refresh(&ctx, &f);
        assert!(app.web.failed.is_some());
        assert_ne!(app.web.made.as_ref().map(|m| m.key.clone()), app.web_key(&f));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_preset_brings_its_options_back() {
        let file = std::env::temp_dir().join(format!("astrot_webpresets_{}", std::process::id())).join("p.json");
        let mine = WebOptions { side: 1600, format: "webp".into(), signature: "me.png".into(), ..WebOptions::default() };
        save_presets(&file, &[WebPreset { name: "Forum".into(), options: mine.clone() }]).unwrap();
        let own = load_presets(&file);
        let now = WebOptions { stretch: true, ..WebOptions::default() };
        assert_eq!(preset_options("Forum", &own, &now), Some(mine));
        // those of the application leave the signature and the stretch as they are
        let small = preset_options(BUILT_IN[0].0, &own, &now).unwrap();
        assert!(small.side == 1080 && small.stretch);
        assert_eq!(preset_options("none", &own, &now), None);
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }
}
