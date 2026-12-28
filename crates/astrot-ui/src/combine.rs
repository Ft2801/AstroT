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

//! Combine Channels: three mono frames become one colour image, with an optional luminance, or up
//! to eight tinted, weighted and shifted layers. Every frame is an open image or a file.

use astrot_core::Image;
use astrot_engine::RgbLayer;
use egui::{Color32, RichText, Vec2};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending};
use crate::session::LogLevel;
use crate::state::WindowKind;

/// Where a frame of the composition comes from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum Source {
    #[default]
    None,
    /// An open image.
    View(u64),
    /// A file picked with Browse.
    File(String),
}

/// One layer of the layered composition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub source: Source,
    /// Colour of the layer; absent, the colour of its position.
    pub tint: Option<[f64; 3]>,
    pub weight: f64,
    pub dx: i64,
    pub dy: i64,
}

impl Default for Layer {
    fn default() -> Self {
        Self { source: Source::None, tint: None, weight: 1.0, dx: 0, dy: 0 }
    }
}

/// The state of the window.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CombineForm {
    /// Red, green and blue.
    pub rgb: [Source; 3],
    pub lum: Source,
    /// "Linear Fit (Match medians)".
    pub fit: bool,
    /// When there is any, the layers are composed instead of the rows above.
    pub layers: Vec<Layer>,
}

impl CombineForm {
    /// The frame a pick row names: `red`, `green`, `blue`, `lum` or `layer.<index>`.
    pub(crate) fn source_mut(&mut self, key: &str) -> Option<&mut Source> {
        match key {
            "red" => Some(&mut self.rgb[0]),
            "green" => Some(&mut self.rgb[1]),
            "blue" => Some(&mut self.rgb[2]),
            "lum" => Some(&mut self.lum),
            _ => {
                let index: usize = key.strip_prefix("layer.")?.parse().ok()?;
                self.layers.get_mut(index).map(|l| &mut l.source)
            }
        }
    }
}

const TINTS: [(&str, [f64; 3]); 8] = [
    ("Red", [1.0, 0.0, 0.0]),
    ("Green", [0.0, 1.0, 0.0]),
    ("Blue", [0.0, 0.0, 1.0]),
    ("White", [1.0, 1.0, 1.0]),
    ("Cyan", [0.0, 1.0, 1.0]),
    ("Magenta", [1.0, 0.0, 1.0]),
    ("Yellow", [1.0, 1.0, 0.0]),
    ("Orange", [1.0, 0.5, 0.0]),
];

/// The channel a name says (0 red, 1 green, 2 blue): its words are compared, the one after
/// `FILTER` first, then a whole word (`_R`, `red`), then a numbered one (`R1`).
pub(crate) fn channel_of_name(name: &str) -> Option<usize> {
    let words: Vec<String> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    let whole = |w: &str| match w {
        "r" | "red" => Some(0),
        "g" | "green" => Some(1),
        "b" | "blue" => Some(2),
        _ => None,
    };
    let numbered = |w: &str| {
        let letter = w.trim_end_matches(|c: char| c.is_ascii_digit());
        (letter.len() == 1 && w.len() <= 3).then(|| whole(letter)).flatten()
    };
    let after_filter = words.windows(2).find(|p| p[0] == "filter").and_then(|p| whole(&p[1]));
    after_filter.or_else(|| words.iter().rev().find_map(|w| whole(w))).or_else(|| words.iter().rev().find_map(|w| numbered(w)))
}

fn file_name(path: &str) -> String {
    std::path::Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

/// The median of a mono frame.
fn median(img: &Image) -> f32 {
    let mut v: Vec<f32> = img.plane(0).map(<[f32]>::to_vec).unwrap_or_default();
    if v.is_empty() {
        return 0.0;
    }
    let mid = v.len() / 2;
    *v.select_nth_unstable_by(mid, f32::total_cmp).1
}

/// "Linear Fit (Match medians)": every channel is scaled to the largest median.
fn match_medians(imgs: &mut [Image]) {
    let meds: Vec<f32> = imgs.iter().map(median).collect();
    let target = meds.iter().copied().fold(0.0_f32, f32::max);
    if target <= 0.0 {
        return;
    }
    for (img, m) in imgs.iter_mut().zip(meds) {
        if m > 1e-7 {
            let k = target / m;
            for p in img.planes_mut() {
                crate::parx::each_mut(p, |v| *v *= k);
            }
        }
    }
}

impl AstroTApp {
    /// Opens the window, with the channels the names (or the FILTER cards) of the open images say.
    pub(crate) fn open_combine(&mut self) -> u64 {
        let mut rgb: [Source; 3] = Default::default();
        for d in self.session.docs.iter().rev().filter(|d| d.image.channels() == 1) {
            let channel = channel_of_name(&d.title).or_else(|| d.image.meta.get_str("FILTER").and_then(channel_of_name));
            if let Some(slot) = channel.map(|c| &mut rgb[c])
                && *slot == Source::None
            {
                *slot = Source::View(d.id);
            }
        }
        let form = CombineForm { rgb, ..Default::default() };
        self.state.add_window("Channel Combination", WindowKind::Combine(Box::new(form)), [600.0, 300.0])
    }

    /// The combo of the open mono images with the picked file, and Browse.
    fn combine_source_ui(&mut self, ui: &mut egui::Ui, id: u64, key: &str, source: &mut Source, keep: f32) {
        let mut options: Vec<(String, String)> = vec![("none".into(), "None".into())];
        options.extend(
            self.session
                .docs
                .iter()
                .filter(|d| d.image.channels() == 1)
                .map(|d| (d.id.to_string(), d.title.trim_end_matches('*').to_string())),
        );
        let mut cur = match &*source {
            Source::None => "none".to_string(),
            Source::View(d) => d.to_string(),
            Source::File(path) => {
                options.push((path.clone(), file_name(path)));
                path.clone()
            }
        };
        let browse = self.tr("Browse...");
        // the combo leaves the room of Browse and of the fields after it
        let w = (ui.available_width() - crate::qt::button_width(ui, browse).max(75.0 + ui.spacing().item_spacing.x) - keep - 8.0).max(60.0);
        let (changed, r) = crate::qt::combo_fixed(ui, (id, "combine", key), &mut cur, &options, w);
        self.note_rect(&format!("window.{id}.{key}"), r.rect);
        if changed {
            *source = match cur.parse::<u64>() {
                Ok(d) => Source::View(d),
                Err(_) if cur == "none" => Source::None,
                Err(_) => Source::File(cur),
            };
        }
        if let Some(tip) = crate::tooltips::lookup("rgbcomp", key) {
            crate::tooltips::attach(r, tip);
        }
        let b = crate::qt::button(ui, "Browse...", false);
        self.note_rect(&format!("window.{id}.{key}.browse"), b.rect);
        if b.clicked() {
            self.pending.push(Pending::PickToolFile { window: id, key: format!("combine.{key}") });
        }
    }

    pub(crate) fn combine_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(WindowKind::Combine(mut form)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let labels = [("red", "Red:"), ("green", "Green:"), ("blue", "Blue:"), ("lum", "Luminance (optional):")];
        // the labels share one column, so the combos start on the same line
        let font = egui::TextStyle::Body.resolve(ui.style());
        let column = labels
            .iter()
            .map(|(_, l)| ui.painter().layout_no_wrap(self.tr(l).to_string(), font.clone(), Color32::WHITE).size().x)
            .fold(0.0_f32, f32::max);
        let by_rows = form.layers.is_empty();
        for (key, label) in labels {
            crate::qt::row(ui, |ui| {
                if !by_rows {
                    ui.disable();
                }
                let left = ui.cursor().min.x;
                crate::qt::label(ui, label);
                ui.add_space((left + column + ui.spacing().item_spacing.x - ui.cursor().min.x).max(0.0));
                if let Some(slot) = form.source_mut(key) {
                    let mut source = std::mem::take(slot);
                    self.combine_source_ui(ui, id, key, &mut source, 0.0);
                    if let Some(slot) = form.source_mut(key) {
                        *slot = source;
                    }
                }
            });
        }
        crate::qt::check(ui, &mut form.fit, "Linear Fit (Match medians)");
        self.combine_layers_ui(ui, id, &mut form);
        crate::qt::row(ui, |ui| {
            crate::qt::right(ui, |ui| {
                let ok = crate::qt::button(ui, "Apply", true);
                self.note_rect(&format!("window.{id}.ok"), ok.rect);
                if ok.clicked() {
                    self.pending.push(Pending::CombineRun(id));
                }
                let cancel = crate::qt::button(ui, "Close", false);
                self.note_rect(&format!("window.{id}.cancel"), cancel.rect);
                if cancel.clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            });
        });
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Combine(form);
        }
    }

    /// The layers: one to eight mono frames, each one tinted, weighted and shifted by whole
    /// pixels, summed into the three channels.
    fn combine_layers_ui(&mut self, ui: &mut egui::Ui, id: u64, form: &mut CombineForm) {
        let t = crate::theme::PALETTE;
        let head = egui::CollapsingHeader::new(RichText::new(self.tr("Layers (one to eight frames)")).strong().color(t.title_text))
            .id_salt(("combine.layers", id))
            .default_open(false)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        self.tr("Empty: the rows above are composed. A layer takes the colour of its position unless it has its own."),
                    )
                    .size(crate::theme::TEXT)
                    .color(t.status_text),
                );
                let mut remove: Option<usize> = None;
                let mut swap: Option<(usize, usize)> = None;
                let count = form.layers.len();
                for i in 0..count {
                    let mut layer = std::mem::take(&mut form.layers[i]);
                    // the frame on the first line, its colour, weight, shift and place on the second
                    crate::qt::row(ui, |ui| {
                        crate::qt::label(ui, &format!("{}", i + 1));
                        self.combine_source_ui(ui, id, &format!("layer.{i}"), &mut layer.source, 0.0);
                    });
                    crate::qt::row(ui, |ui| {
                        let cur = layer.tint.unwrap_or(if i < 3 { TINTS[i].1 } else { TINTS[3].1 });
                        let swatch = Color32::from_rgb((cur[0] * 255.0) as u8, (cur[1] * 255.0) as u8, (cur[2] * 255.0) as u8);
                        let (resp, painter) = ui.allocate_painter(Vec2::new(14.0, 14.0), egui::Sense::hover());
                        painter.rect_filled(resp.rect, 2.0, swatch);
                        let mut options: Vec<(String, String)> = vec![("auto".into(), "Colour of the position".into())];
                        options.extend(TINTS.iter().map(|(l, _)| ((*l).to_string(), (*l).to_string())));
                        let mut name = layer
                            .tint
                            .and_then(|c| TINTS.iter().find(|(_, t)| *t == c))
                            .map_or_else(|| "auto".to_string(), |(l, _)| (*l).to_string());
                        if crate::qt::combo(ui, (id, "combine.tint", i), &mut name, &options, 130.0) {
                            layer.tint = TINTS.iter().find(|(l, _)| *l == name).map(|(_, c)| *c);
                        }
                        ui.add(egui::DragValue::new(&mut layer.weight).speed(0.01).range(-8.0..=8.0).prefix("w="));
                        ui.add(egui::DragValue::new(&mut layer.dx).speed(0.2).range(-4096..=4096).prefix("dx "));
                        ui.add(egui::DragValue::new(&mut layer.dy).speed(0.2).range(-4096..=4096).prefix("dy "));
                        if ui.add_enabled(i > 0, egui::Button::new("^")).clicked() {
                            swap = Some((i, i - 1));
                        }
                        if ui.add_enabled(i + 1 < count, egui::Button::new("v")).clicked() {
                            swap = Some((i, i + 1));
                        }
                        if ui.button("X").clicked() {
                            remove = Some(i);
                        }
                    });
                    form.layers[i] = layer;
                }
                if let Some((a, b)) = swap {
                    form.layers.swap(a, b);
                }
                if let Some(i) = remove {
                    form.layers.remove(i);
                }
                ui.horizontal(|ui| {
                    let add = ui.add_enabled(form.layers.len() < 8, egui::Button::new(self.tr("Add Layer")));
                    self.note_rect(&format!("window.{id}.layers.add"), add.rect);
                    if add.clicked() {
                        form.layers.push(Layer::default());
                    }
                    if ui.add_enabled(!form.layers.is_empty(), egui::Button::new(self.tr("Clear Layers"))).clicked() {
                        form.layers.clear();
                    }
                });
            });
        self.note_rect(&format!("window.{id}.layers"), head.header_response.rect);
    }

    /// The frame of a row, with the name the messages give it.
    fn combine_frame(&self, source: &Source) -> Result<(String, Image), String> {
        let (name, img) = match source {
            Source::None => return Err("no image".into()),
            Source::View(d) => {
                let doc = self.session.doc(*d).ok_or_else(|| format!("document {d} is closed"))?;
                (doc.title.trim_end_matches('*').to_string(), doc.image.clone())
            }
            Source::File(path) => (file_name(path), astrot_io::load(path).map_err(|e| e.to_string())?),
        };
        if img.channels() != 1 {
            return Err(self.tr("%1 is not a monochrome image.").replace("%1", &name));
        }
        Ok((name, img))
    }

    fn combined_image(&self, form: &CombineForm) -> Result<Image, String> {
        const SAME_SIZE: &str = "Selected images must have the same dimensions.";
        let frames = |sources: &[&Source]| sources.iter().map(|s| self.combine_frame(s)).collect::<Result<Vec<_>, _>>();
        let same = |imgs: &[Image]| imgs.windows(2).all(|p| p[0].width() == p[1].width() && p[0].height() == p[1].height());
        let by_rows = form.layers.is_empty();
        let sources: Vec<&Source> = if by_rows { form.rgb.iter().collect() } else { form.layers.iter().map(|l| &l.source).collect() };
        if sources.iter().any(|s| **s == Source::None) {
            let text = if by_rows { "Please select a source for all R, G, B channels." } else { "Please select an image for every layer." };
            return Err(text.into());
        }
        let (names, mut imgs): (Vec<String>, Vec<Image>) = frames(&sources)?.into_iter().unzip();
        if !same(&imgs) {
            return Err(SAME_SIZE.into());
        }
        if form.fit {
            match_medians(&mut imgs);
        }
        if !by_rows {
            let layers: Vec<RgbLayer> = form
                .layers
                .iter()
                .zip(names)
                .map(|(l, file)| RgbLayer { file, tint: l.tint, weight: l.weight, dx: l.dx, dy: l.dy })
                .collect();
            return astrot_engine::compose_rgb_layers(&layers, &imgs).map_err(|e| e.to_string());
        }
        if form.lum == Source::None {
            let refs: Vec<&Image> = imgs.iter().collect();
            let mut merged = astrot_ops::merge_channels(&refs).map_err(|e| e.to_string())?;
            astrot_engine::merge_headers(&mut merged, &refs, true);
            return Ok(merged);
        }
        let (_, lum) = self.combine_frame(&form.lum)?;
        if lum.width() != imgs[0].width() || lum.height() != imgs[0].height() {
            return Err(SAME_SIZE.into());
        }
        astrot_engine::compose_lrgb(&lum, &imgs, "hsl", true).map_err(|e| e.to_string())
    }

    /// Apply: the colour image opens as the new view "RGB_combined".
    pub(crate) fn combine_run(&mut self, id: u64) -> Result<(), String> {
        let Some(WindowKind::Combine(form)) = self.state.window(id).map(|w| w.kind.clone()) else { return Ok(()) };
        let rgb = match self.combined_image(&form) {
            Ok(img) => img,
            Err(e) => {
                self.session.log(LogLevel::Warning, crate::dialogs::plain_error(&e));
                self.show_console_temporarily(2.0);
                return Err(e);
            }
        };
        let doc = self.session.add_image("RGB_combined", rgb, None);
        self.show_doc(doc);
        self.session.log(LogLevel::Success, "Channels combined.");
        self.close_window(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mono(v: f32) -> Image {
        Image::filled(6, 5, 1, v).expect("a mono frame")
    }

    fn form(app: &mut AstroTApp, id: u64) -> &mut CombineForm {
        match app.state.window_mut(id).map(|w| &mut w.kind) {
            Some(WindowKind::Combine(f)) => f,
            _ => panic!("the window of the composition"),
        }
    }

    fn combined(app: &AstroTApp) -> Image {
        app.session.docs.iter().find(|d| d.title.starts_with("RGB_combined")).map(|d| d.image.clone()).expect("the combined image")
    }

    #[test]
    fn the_channel_is_read_from_the_words_of_a_name() {
        for (name, channel) in [
            ("M42_R", Some(0)),
            ("M42 G.fit", Some(1)),
            ("masterLight_BIN-1_6248x4176_EXPOSURE-120.00s_FILTER-B_mono_autocrop.fit", Some(2)),
            ("M42_FILTER-R_G100.fit", Some(0)),
            ("stack_green.fit", Some(1)),
            ("M42_R1.fit", Some(0)),
            ("M42_Result.fit", None),
            ("M42_Ha.fit", None),
            ("M42_FILTER-L_mono.fit", None),
        ] {
            assert_eq!(channel_of_name(name), channel, "{name}");
        }
    }

    #[test]
    fn the_channels_are_chosen_by_name_and_then_by_the_filter_card() {
        let mut app = AstroTApp::new().without_splash();
        let r = app.session.add_image("lights_FILTER-R_mono.fit", mono(0.1), None);
        let g = app.session.add_image("lights_FILTER-G_mono.fit", mono(0.2), None);
        let mut blue = mono(0.3);
        blue.meta.set("FILTER", astrot_core::CardValue::Str("Blue".into()), "");
        let b = app.session.add_image("third.fit", blue, None);
        let id = app.open_combine();
        assert_eq!(form(&mut app, id).rgb, [Source::View(r), Source::View(g), Source::View(b)]);
    }

    /// The old name of the tool leads to the same window, and the rows take open images and files
    /// together.
    #[test]
    fn open_images_and_files_are_combined_together() {
        let dir = std::env::temp_dir().join(format!("astrot_ui_combine_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("with spaces b.fit");
        astrot_io::save(&path, &mono(0.3), &astrot_io::SaveOptions::default()).expect("the frame");
        let mut app = AstroTApp::new().without_splash();
        let r = app.session.add_image("one", mono(0.1), None);
        let g = app.session.add_image("two", mono(0.2), None);
        let id = app.open_tool("rgbcomp").expect("the window");
        form(&mut app, id).rgb = [Source::View(r), Source::View(g), Source::None];
        assert!(app.combine_run(id).is_err(), "blue is missing");
        app.pending.push(Pending::ToolFilePicked {
            browser: 999,
            window: id,
            key: "combine.blue".into(),
            path: path.display().to_string(),
        });
        app.run_pending();
        app.combine_run(id).expect("the combination");
        let img = combined(&app);
        let at = |c: usize| img.plane(c).expect("a plane")[7];
        assert!((at(0) - 0.1).abs() < 1e-6 && (at(1) - 0.2).abs() < 1e-6 && (at(2) - 0.3).abs() < 1e-6);
        assert!(app.state.window(id).is_none(), "the window closes");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A long file name is cut in its row: it must not widen the window and push Apply and Cancel
    /// out of view.
    #[test]
    fn long_names_leave_the_buttons_in_view() {
        let mut app = AstroTApp::new().without_splash();
        for c in ["R", "G", "B"] {
            let name = format!("masterLight_{}_FILTER-{c}_mono_autocrop.fit", "EXPOSURE-120.00s_BIN-1_6248x4176_".repeat(4));
            app.session.add_image(&name, mono(0.1), None);
        }
        let id = app.open_combine();
        form(&mut app, id).layers = vec![Layer { source: Source::View(1), ..Default::default() }];
        let mut host = crate::snapshot::Headless::new(1200.0, 800.0, 1.0);
        for _ in 0..20 {
            host.frame(&mut app);
        }
        // rectangles are x, y, width and height; the window is placed in the area of the images
        let rect = app.state.window(id).map(|w| w.rect).expect("the window");
        assert!(rect[2] < 700.0, "the name widened the window to {}", rect[2]);
        let first = app.widget_rects[&format!("window.{id}.red")];
        for key in ["ok", "cancel", "red.browse", "green.browse", "blue.browse", "lum.browse"] {
            let r = app.widget_rects[&format!("window.{id}.{key}")];
            // the label column starts the row: 40 is less than the shortest of its labels
            assert!(r[0] + r[2] - (first[0] - 40.0) < rect[2], "{key} {r:?} out of a window {} wide", rect[2]);
        }
        let edge = |key: &str| app.widget_rects.get(&format!("window.{id}.{key}.browse")).map(|r| r[0] + r[2]);
        assert!((edge("red").unwrap_or(0.0) - edge("blue").unwrap_or(99.0)).abs() < 1.0, "the rows end on one line");
    }

    #[test]
    fn the_layers_replace_the_rows_and_the_fit_matches_the_medians() {
        let mut app = AstroTApp::new().without_splash();
        let a = app.session.add_image("a", mono(0.2), None);
        let b = app.session.add_image("b", mono(0.4), None);
        let id = app.open_combine();
        *form(&mut app, id) = CombineForm {
            fit: true,
            layers: vec![
                Layer { source: Source::View(a), ..Default::default() },
                Layer { source: Source::View(b), tint: Some([0.0, 0.0, 1.0]), weight: 0.5, dx: 1, dy: 0 },
            ],
            ..Default::default()
        };
        app.combine_run(id).expect("the layers");
        let img = combined(&app);
        let at = |x: usize, c: usize| img.plane(c).expect("a plane")[x];
        assert!((at(3, 0) - 0.4).abs() < 1e-5, "red, scaled to the larger median");
        assert!((at(3, 2) - 0.2).abs() < 1e-5, "blue, weighted");
        assert_eq!(at(0, 2), 0.0, "the shift leaves the first column empty");
    }

    #[test]
    fn a_luminance_gives_its_lightness_to_the_colours() {
        let mut app = AstroTApp::new().without_splash();
        let ids = [0.1f32, 0.2, 0.3, 0.6].map(|v| app.session.add_image(format!("v{v}"), mono(v), None));
        let id = app.open_combine();
        let f = form(&mut app, id);
        f.rgb = [Source::View(ids[0]), Source::View(ids[1]), Source::View(ids[2])];
        f.lum = Source::View(ids[3]);
        app.combine_run(id).expect("the LRGB combination");
        let img = combined(&app);
        let px: Vec<f32> = (0..3).map(|c| img.plane(c).expect("a plane")[0]).collect();
        let light = (px[0].min(px[1]).min(px[2]) + px[0].max(px[1]).max(px[2])) / 2.0;
        assert!((light - 0.6).abs() < 1e-5, "{px:?}");
    }
}
