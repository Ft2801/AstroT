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

use astrot_engine::{InfoSource, Param, ParamKind};
use egui::{Color32, Layout, RichText, Vec2};
use serde_json::{Value, json};

use crate::app::{AstroTApp, Pending};
use crate::mdi::previewable;
use crate::session::LogLevel;
use crate::state::{BrowserMode, WindowKind};
use crate::theme::PALETTE;

/// Write every parameter default into the canonical defaults.
pub fn overlay_defaults(params: &[Param], mut base: Value) -> Value {
    if let Value::Object(map) = &mut base {
        for p in params {
            let v = match p.kind {
                ParamKind::Float { default, .. } => json!(default),
                ParamKind::Int { default, .. } => json!(default),
                ParamKind::Bool { default } => json!(default),
                ParamKind::Choice { default, .. } => json!(default),
                ParamKind::IntChoice { default, .. } => json!(default),
                ParamKind::Text { default, .. } => json!(default),
                ParamKind::View { .. } => Value::Null,
                // A file on disk starts empty: the window keeps exactly what was picked.
                ParamKind::Path { .. } => json!(""),
                // Read-only labels are not command parameters.
                ParamKind::Info { .. } => continue,
            };
            map.insert(p.key.to_string(), v);
        }
    }
    base
}

/// Text parameters that stand for a list (the frames of a mosaic, the control points of a curve)
/// are edited as one text field; the command expects the list its canonical defaults describe,
/// so the text is split into it before the call. A text that does not parse as the template
/// leaves the value alone and the command reports it.
pub fn normalize_lists(params: &[Param], base: Option<&Value>, mut values: Value) -> Value {
    let Some(Value::Object(base_map)) = base else { return values };
    for p in params {
        if !matches!(p.kind, ParamKind::Text { .. }) {
            continue;
        }
        let Some(Value::Array(items)) = base_map.get(p.key) else { continue };
        let Some(text) = values.get(p.key).and_then(Value::as_str).map(str::to_string) else { continue };
        let numbers = !items.is_empty() && items.iter().all(Value::is_number);
        // The channel letters of a combo box over the three flags of the command (the
        // correction brush's RGB selection).
        let flags = !items.is_empty() && items.iter().all(Value::is_boolean);
        // A curve is a list of points: the canonical default says so, and the dialog writes the
        // same pairs in one text field (the raw editor's four curves).
        let pairs =
            !items.is_empty() && items.iter().all(|e| e.get("x").is_some_and(Value::is_number) && e.get("y").is_some_and(Value::is_number));
        let tokens: Vec<&str> = text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|t| !t.is_empty()).collect();
        let list: Vec<Value> = if flags {
            let letters = text.to_ascii_lowercase();
            if !letters.chars().all(|c| matches!(c, 'r' | 'g' | 'b')) {
                continue;
            }
            ["r", "g", "b"].iter().map(|c| json!(letters.contains(c))).collect()
        } else if numbers {
            let parsed: Option<Vec<f64>> = tokens.iter().map(|t| t.parse::<f64>().ok()).collect();
            let Some(parsed) = parsed else { continue };
            parsed.into_iter().map(|v| json!(v)).collect()
        } else if pairs {
            let parsed: Option<Vec<f64>> = tokens.iter().map(|t| t.parse::<f64>().ok()).collect();
            let Some(parsed) = parsed else { continue };
            if parsed.len() % 2 != 0 {
                continue;
            }
            parsed.chunks_exact(2).map(|c| json!({ "x": c[0], "y": c[1] })).collect()
        } else {
            tokens.into_iter().map(|t| json!(t)).collect()
        };
        if let Value::Object(map) = &mut values {
            map.insert(p.key.to_string(), Value::Array(list));
        }
    }
    values
}

fn param_enabled(command: &str, key: &str, values: &Value) -> bool {
    // the engine `GhsDialogPro._update_slider_visibility`: the dialog shows the rows of the active
    // function only. The universal stretch has alpha and beta, the Cranfield stretch has D, b
    // and its own protection points (LP, HP, BP), the four pivot-aware functions share the
    // strength, and the power of inverted pixels takes the strength alone; gamma, the symmetry
    // point and the channel are common to all six.
    // the engine `rcastro.py`: the panels of the inactive product tabs are disabled, with the
    // pins of Correct Only, the lunar/planetary mode and the NXT mode box.
    // Background extraction: the sample-based rows and the automatic ones live on two panels of
    // the same window, and the smoothness belongs to the spline alone.
    if command == "subsky" || command == "seqsubsky" {
        let method = values.get("method").and_then(Value::as_str).unwrap_or("poly");
        if key == "smooth" {
            return method == "rbf";
        }
        if ["degree", "samples", "tolerance", "existing"].contains(&key) {
            return method != "auto";
        }
        if ["scale", "smoothness", "protect", "protect_threshold", "protect_amount", "simplified", "auto_degree", "downsample", "mode"]
            .contains(&key)
        {
            return method == "auto";
        }
        return true;
    }
    // Deconvolution kernel: each form of the command owns its options.
    if command == "makepsf" {
        let form = values.get("form").and_then(Value::as_str).unwrap_or("stars");
        if ["profile", "fwhm", "angle", "ratio", "beta", "dia", "fl", "wl", "pixelsize", "obstruct"].contains(&key) {
            return form == "manual";
        }
        if ["blind_l0", "blind_si", "blind_multiscale", "blind_lambda", "blind_comp"].contains(&key) {
            return form == "blind";
        }
        if key == "file" {
            return form == "load" || form == "save";
        }
        if key == "sym" {
            return form == "stars";
        }
        if ["ks", "savepsf"].contains(&key) {
            return !matches!(form, "clear" | "load" | "save");
        }
        return true;
    }
    if command == "rcastro" {
        let product = values.get("product").and_then(Value::as_str).unwrap_or("bxt");
        let bxt_keys = ["correct_only", "sharpen_stars", "adjust_star_halos", "auto_nsr", "nonstellar_psf", "sharpen_nonstellar", "lp"];
        let sxt_keys = ["stars", "unscreen", "overlap"];
        let nxt_keys = [
            "mode",
            "denoise",
            "denoise_intensity",
            "denoise_color",
            "high_freq",
            "low_freq",
            "intensity_high_freq",
            "intensity_low_freq",
            "color_high_freq",
            "color_low_freq",
            "frequency_scale",
            "iterations",
        ];
        if key == "ml_version" {
            return product != "sxt";
        }
        if bxt_keys.contains(&key) {
            if product != "bxt" {
                return false;
            }
            let correct_only = values.get("correct_only").and_then(Value::as_bool).unwrap_or(false);
            let lp = values.get("lp").and_then(Value::as_bool).unwrap_or(false);
            return match key {
                "sharpen_stars" | "adjust_star_halos" | "sharpen_nonstellar" => !correct_only && !lp,
                "auto_nsr" => !correct_only && !lp,
                // LP pins the star controls to zero and always needs the manual PSF.
                "nonstellar_psf" => lp || !values.get("auto_nsr").and_then(Value::as_bool).unwrap_or(true),
                _ => true,
            };
        }
        if sxt_keys.contains(&key) {
            if product != "sxt" {
                return false;
            }
            if key == "unscreen" {
                return values.get("stars").and_then(Value::as_bool).unwrap_or(true);
            }
            return true;
        }
        if nxt_keys.contains(&key) {
            if product != "nxt" {
                return false;
            }
            let mode = values.get("mode").and_then(Value::as_str).unwrap_or("simple");
            return match key {
                "denoise" => mode == "simple",
                "denoise_intensity" | "denoise_color" => mode == "ic",
                "high_freq"
                | "low_freq"
                | "intensity_high_freq"
                | "intensity_low_freq"
                | "color_high_freq"
                | "color_low_freq"
                | "frequency_scale" => mode == "freq",
                _ => true,
            };
        }
        return true;
    }
    if command == "freqsep" && key == "tolerance" {
        return values.get("method").and_then(Value::as_str).is_some_and(|method| method.eq_ignore_ascii_case("bilateral"));
    }
    if command == "ghs" && key.starts_with("channel_") && values.get(key).and_then(Value::as_bool).unwrap_or(false) {
        let active = ["channel_red", "channel_green", "channel_blue"]
            .iter()
            .filter(|channel| values.get(**channel).and_then(Value::as_bool).unwrap_or(true))
            .count();
        return active > 1;
    }
    true
}

/// TStar window title of a command's tool window.
pub fn tool_title(command: &str) -> String {
    match command {
        "rcastro" => "RC-Astro Tools",
        // RawEditorDialog.cpp: DialogBase(parent, "RawEditor (Light and Color)", 1200, 750).
        "raw_editor" => "RawEditor (Light and Color)",
        "apply_mask" => "Apply Mask",
        // MaskGenerationDialog's title is "Mask Generation" (its menu entry is "Create Mask...").
        "create_mask" => "Mask Generation",
        "newproject" => "New Project",
        "open_project" => "Open Project",
        "stat_stretch" => "Auto Stretch",
        "asinh" => "Arcsinh Stretch",
        "mtf" => "Histogram Transformation",
        "ghs" => "GHS (Generalized Hyperbolic)",
        "scnr" => "SCNR (Remove Green)",
        "binxy" => "Binning",
        "resample" => "Upscale",
        "crop" => "Crop / Rotate",
        "magenta_correction" => "Magenta Correction",
        "saturation" => "Color Saturation",
        "temperature_tint" => "Temperature / Tint",
        "extract_luminance" => "Extract Luminance",
        "star_stretch" => "Star Stretch",
        "clahe" => "CLAHE",
        "cbe" => "Catalog Background Extraction (CBE)",
        "hips_fetch" => "HiPS Survey Reference",
        "header_edit" => "FITS Header Editor",
        "header_import" => "FITS Header Import",
        "multiscale_decomp" => "Multiscale Decomposition",
        "wavescale_hdr" => "Wavescale HDR",
        "pm" => "Pixel Math (Pro)",
        "perfect_palette" => "Perfect Palette Picker",
        "catalog_search" => "Catalogue Search",
        "catalog_query" => "Online Catalogue Query",
        "whats_in_my_image" => "What's In My Image",
        "supernova_scan" => "Supernova Hunter",
        "whats_in_my_sky" => "What's In My Sky",
        "healpix" => "Sky Map Projection",
        "pcc_distribution" => "PCC Distribution",
        "finder_chart" => "Finder Chart",
        "plot" => "Intensity Plot",
        // RegistrationDialog.cpp: DialogBase(this, "Registration (Star Alignment)").
        "register" => "Registration (Star Alignment)",
        "stackextended" => "Extended Stack",
        "stackall_multi" => "Stack All Sequences",
        "recombine_luminance" => "Recombine Luminance",
        "rgbcomp" => "RGB Composition",
        "blend" => "Image Blending",
        "nb_normalization" => "Narrowband Normalization",
        "nb_rgb_stars" => "NB \u{2192} RGB Stars",
        "debayer" => "Debayer",
        other => other,
    }
    .to_string()
}

/// Tools whose result opens in a new view (TStar "Apply to New View").
pub fn new_view_command(command: &str) -> bool {
    matches!(command, "perfect_palette" | "nb_normalization" | "nb_rgb_stars")
}

/// Initial tool window size (TStar `sub->resize(...)` values where TStar sets one).
pub fn tool_size(command: &str, n_params: usize) -> [f32; 2] {
    match command {
        "ghs" => [450.0, 650.0],
        "asinh" => [420.0, 330.0],
        "stat_stretch" => [500.0, 700.0],
        // DialogBase sizes (MagentaCorrection 380x180, Saturation 500x250, TemperatureTint
        // 420x120) plus the title bar and the Apply row; Extract Luminance sub->resize(400, 350).
        "magenta_correction" => [380.0, 230.0],
        "saturation" => [500.0, 330.0],
        "temperature_tint" => [420.0, 220.0],
        "extract_luminance" => [400.0, 350.0],
        // RGB composition: the three file rows, the output and the editor of the layered form.
        "rgbcomp" => [560.0, 520.0],
        "star_stretch" => [450.0, 250.0],
        // CBEDialog.cpp: minimum width 380, four form rows and the Apply row.
        "cbe" => [420.0, 300.0],
        "hips_fetch" => [460.0, 180.0],
        // HeaderEditorDialog.cpp: 700x600 for the card table and the Set row.
        "header_edit" => [620.0, 300.0],
        "header_import" => [520.0, 180.0],
        // ClaheDialog.cpp: 800x600 with a parameter row, full preview canvas and action row.
        "clahe" => [800.0, 600.0],
        "multiscale_decomp" => [420.0, 330.0],
        // WavescaleHDRDialog: DialogBase(parent, "Wavescale HDR", 1100, 550).
        "wavescale_hdr" => [1100.0, 550.0],
        // AstroSpikeDialog: the detection, spike, appearance and overlay sliders and the Apply row.
        "astrospike" => [520.0, 700.0],
        // PixelMathDialog: DialogBase(parent, "Pixel Math (Pro)", 720, 520).
        "pm" => [720.0, 520.0],
        "perfect_palette" => [1000.0, 650.0],
        // the engine RCAstroDialog: executable row, product tabs, common options and run row.
        "rcastro" => [480.0, 700.0],
        "recombine_luminance" => [450.0, 200.0],
        "blend" => [1000.0, 600.0],
        "nb_normalization" => [1100.0, 600.0],
        "nb_rgb_stars" => [900.0, 520.0],
        // DebayerDialog: DialogBase(parent, "Debayer", 350, 200) plus the title bar and Apply row.
        "debayer" => [350.0, 250.0],
        // MaskGenerationDialog: DialogBase(parent, "Mask Generation", 1024, 700), canvas 400.
        "create_mask" => [1024.0, 700.0],
        // ApplyMaskDialog: DialogBase(parent, "Apply Mask", 450, 400) then resize(600, 400).
        "apply_mask" => [600.0, 400.0],
        // RawEditorDialog.cpp: DialogBase(parent, "RawEditor (Light and Color)", 1200, 750).
        "raw_editor" => [1200.0, 750.0],
        _ => [420.0, (150.0 + 46.0 * n_params as f32).min(700.0)],
    }
}

fn num(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Text of a read-only row ([`ParamKind::Info`]) for the target image, or the placeholder TStar
/// shows when there is no image ("Detected: (no image)") or no pattern ("Detected: (unknown)").
fn info_text(source: InfoSource, image: Option<&astrot_core::Image>) -> String {
    match (source, image) {
        (InfoSource::BayerPattern, None) => "(no image)".to_string(),
        (InfoSource::BayerPattern, Some(img)) => astrot_engine::detect_pattern_from_header(img).unwrap_or_else(|| "(unknown)".to_string()),
    }
}

/// One parameter row. Returns true when the value changed. `docs` lists the open images
/// (id, title) for view selectors; `infos` carries the text of the read-only rows.
fn param_row(command: &str, ui: &mut egui::Ui, p: &Param, values: &mut Value, docs: &[(u64, String)], infos: &[(String, String)]) -> bool {
    let mut changed = false;
    match p.kind {
        // TStar's read-only labels ("Detected:" beside the Bayer pattern combo), grey.
        ParamKind::Info { .. } => {
            let text = infos.iter().find(|(k, _)| k == p.key).map_or("(no image)", |(_, t)| t.as_str());
            let r = ui.horizontal(|ui| {
                ui.label(format!("{}:", p.label));
                ui.label(RichText::new(text).size(11.0).color(PALETTE.status_text));
            });
            if !p.tooltip.is_empty() {
                r.response.on_hover_text(p.tooltip);
            }
        }
        ParamKind::View { optional } => {
            let cur = values.get(p.key).and_then(Value::as_u64);
            let label = cur.and_then(|id| docs.iter().find(|(d, _)| *d == id)).map_or_else(|| "(none)".to_string(), |(_, t)| t.clone());
            ui.horizontal(|ui| {
                ui.label(format!("{}:", p.label));
                let r = egui::ComboBox::from_id_salt(("view", p.key)).width(240.0).selected_text(label).show_ui(ui, |ui| {
                    if optional && ui.selectable_label(cur.is_none(), "(none)").clicked() {
                        values[p.key] = Value::Null;
                        changed = true;
                    }
                    for (id, title) in docs {
                        if ui.selectable_label(cur == Some(*id), title).clicked() {
                            values[p.key] = json!(id);
                            changed = true;
                        }
                    }
                });
                if !p.tooltip.is_empty() {
                    r.response.on_hover_text(p.tooltip);
                }
            });
        }
        // A file on disk: the path as typed or picked. The tool window draws this row itself so
        // the Browse button can reach the window state; this arm keeps the text editable.
        ParamKind::Path { .. } => {
            let mut text = values.get(p.key).and_then(Value::as_str).unwrap_or_default().to_string();
            ui.horizontal(|ui| {
                ui.label(format!("{}:", p.label));
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width((ui.available_width() - 8.0).max(80.0)));
                if r.changed() {
                    values[p.key] = json!(text);
                    changed = true;
                }
                if !p.tooltip.is_empty() {
                    r.on_hover_text(p.tooltip);
                }
            });
        }
        ParamKind::Float { min, max, step, decimals, .. } => {
            let mut v = num(values, p.key).clamp(min, max);
            ui.horizontal(|ui| {
                ui.label(format!("{}:", p.label));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    let drag = egui::DragValue::new(&mut v).range(min..=max).speed(step).fixed_decimals(decimals as usize);
                    let drag = if command == "clahe" && p.key == "opacity" { drag.suffix("%") } else { drag };
                    let r = ui.add(drag);
                    changed |= r.changed();
                });
            });
            ui.spacing_mut().slider_width = ui.available_width();
            let r = ui.add(egui::Slider::new(&mut v, min..=max).show_value(false).step_by(step));
            let r = if p.tooltip.is_empty() { r } else { r.on_hover_text(p.tooltip) };
            changed |= r.changed();
            if changed {
                values[p.key] = json!(v);
            }
        }
        ParamKind::Int { min, max, .. } => {
            let mut v = values.get(p.key).and_then(Value::as_i64).unwrap_or(min).clamp(min, max);
            let clahe_grid = command == "clahe" && p.key == "size";
            ui.horizontal(|ui| {
                ui.label(format!("{}:", if clahe_grid { "Grid Size" } else { p.label }));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    changed |= ui.add(egui::DragValue::new(&mut v).range(min..=max)).changed();
                    if clahe_grid {
                        ui.label(format!("{v}x{v}"));
                    }
                });
            });
            if clahe_grid {
                ui.spacing_mut().slider_width = ui.available_width();
                changed |= ui.add(egui::Slider::new(&mut v, min..=max).show_value(false)).changed();
            }
            if changed {
                values[p.key] = json!(v);
            }
        }
        ParamKind::Bool { .. } => {
            let mut v = values.get(p.key).and_then(Value::as_bool).unwrap_or(false);
            // GHSDialog::onChannelToggled restores the last checked RGB button instead of
            // allowing an empty channel selection. Keep the same invariant in the schema UI.
            let r = ui.add_enabled(param_enabled(command, p.key, values), egui::Checkbox::new(&mut v, p.label));
            let r = if p.tooltip.is_empty() { r } else { r.on_hover_text(p.tooltip) };
            if r.changed() {
                values[p.key] = json!(v);
                changed = true;
            }
        }
        ParamKind::Choice { options, .. } => {
            let cur = values.get(p.key).and_then(Value::as_str).unwrap_or("").to_string();
            let label = options.iter().find(|(v, _)| *v == cur).map(|(_, l)| *l).unwrap_or(cur.as_str()).to_string();
            ui.horizontal(|ui| {
                ui.label(format!("{}:", p.label));
                egui::ComboBox::from_id_salt(("choice", p.key)).width(200.0).selected_text(label).show_ui(ui, |ui| {
                    for (v, l) in options {
                        if ui.selectable_label(cur == *v, *l).clicked() {
                            values[p.key] = json!(v);
                            changed = true;
                        }
                    }
                });
            });
        }
        ParamKind::Text { multiline, .. } => {
            let mut v = values.get(p.key).and_then(Value::as_str).unwrap_or("").to_string();
            ui.label(format!("{}:", p.label));
            let edit = if multiline {
                egui::TextEdit::multiline(&mut v).desired_rows(4).code_editor().desired_width(f32::INFINITY)
            } else {
                egui::TextEdit::singleline(&mut v).desired_width(f32::INFINITY)
            };
            let r = ui.add(edit);
            let r = if p.tooltip.is_empty() { r } else { r.on_hover_text(p.tooltip) };
            if r.changed() {
                values[p.key] = json!(v);
                changed = true;
            }
        }
        ParamKind::IntChoice { options, .. } => {
            let cur = values.get(p.key).and_then(Value::as_i64).unwrap_or(0);
            let label = options.iter().find(|(v, _)| *v == cur).map(|(_, l)| *l).unwrap_or("?").to_string();
            ui.horizontal(|ui| {
                ui.label(format!("{}:", p.label));
                egui::ComboBox::from_id_salt(("ichoice", p.key)).width(200.0).selected_text(label).show_ui(ui, |ui| {
                    for (v, l) in options {
                        if ui.selectable_label(cur == *v, *l).clicked() {
                            values[p.key] = json!(v);
                            changed = true;
                        }
                    }
                });
            });
        }
    }
    changed
}

impl AstroTApp {
    pub(crate) fn tool_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::Tool { command, target, mut values, mut preview }) = self.state.window(id).map(|w| w.kind.clone()) else {
            return;
        };
        let Some(spec) = self.session.engine.find(&command) else { return };
        let (params, needs_image) = (spec.params, spec.needs_image);
        let target_title = target.and_then(|d| self.session.doc(d)).map(|d| d.title.clone()).unwrap_or_else(|| "(no image)".into());
        ui.label(RichText::new(format!("Target: {target_title}")).size(11.0).color(t.status_text));
        ui.add_space(4.0);
        let mut changed = false;
        let docs: Vec<(u64, String)> = self.session.docs.iter().map(|d| (d.id, d.title.clone())).collect();
        // Texts of the read-only rows, computed before the loop so the borrow of the target
        // image does not outlive it.
        let infos: Vec<(String, String)> = params
            .iter()
            .filter_map(|p| {
                let ParamKind::Info { source } = p.kind else { return None };
                let image = target.and_then(|d| self.session.doc(d)).map(|d| &d.image);
                Some((p.key.to_string(), info_text(source, image)))
            })
            .collect();
        // MaskGenerationDialog hosts TStar's MaskCanvas: the shape editor opens above the
        // parameter rows of the Create Mask window.
        if command == "create_mask" {
            self.mask_canvas_ui(ui, id, target, &values);
            ui.add_space(4.0);
            changed |= self.mask_dialog_controls_ui(ui, id, &mut values);
        }
        // The dark enhancement window shows the mask the run would apply before it runs.
        if command == "wavescale_dark_enhance" {
            self.dark_mask_ui(ui, id, target, &values);
            ui.add_space(4.0);
        }
        // The repair windows take the points of the defect on the frame itself.
        let mode = values.get("mode").and_then(serde_json::Value::as_str).unwrap_or("");
        if !crate::defectcanvas::slots_of(&command, mode).is_empty() {
            changed |= self.defect_canvas_ui(ui, id, target, &command, &mut values);
            ui.add_space(4.0);
        }
        // The diffraction spike window: the stars the dialog draws on, placed or erased on the
        // frame (the lists reach the command as `add_stars` / `erase_stars`).
        if command == "astrospike" {
            changed |= self.spike_canvas_ui(ui, id, target, &mut values);
            ui.add_space(4.0);
        }
        // Image Peeker window: the mosaic of the crops above the parameter rows.
        if command == "imagepeeker" {
            self.peeker_panel_ui(ui, id, target, &values);
            ui.add_space(4.0);
        }
        // Background extraction window: the samples of the model, picked on the frame.
        if command == "subsky" {
            changed |=
                self.sample_canvas_ui(ui, id, target, &mut values, "samples_at", "No sample: the model is measured on the automatic grid.");
            ui.add_space(4.0);
        }
        // Deconvolution kernel: the stars the kernel is built from, picked on the frame.
        if command == "makepsf" && values.get("form").and_then(Value::as_str) == Some("stars") {
            changed |= self.sample_canvas_ui(ui, id, target, &mut values, "stars", "No star picked: the kernel uses every suitable star.");
            ui.add_space(4.0);
        }
        // TStar ApplyMaskDialog: named masks and the luminance of the other open views.
        if command == "apply_mask" {
            changed |= self.apply_mask_dialog_ui(ui, id, target, &mut values);
        }
        // TStar GHSDialog hosts the histogram widget above its rows: the frame's histogram, the
        // ghost of the frame the dialog opened on, the transfer curve and the clipping numbers.
        if command == "ghs" {
            changed |= self.ghs_panel_ui(ui, id, target, &mut values);
            ui.add_space(4.0);
        }
        // TStar PCCDistributionDialog draws the pairs of the last calibration in two panels.
        if command == "pcc_distribution" {
            self.pcc_distribution_ui(ui, id, &values);
            ui.add_space(4.0);
        }
        // TStar createMaskAction: once the dialog accepts, the "Save Mask" input asks for a name
        // (prefilled with the mask-type label); empty names and Cancel skip the registry save.
        if command == "create_mask" && values.get("_save_prompt").and_then(Value::as_bool) == Some(true) {
            let (save_ok, save_cancel) = ui
                .group(|ui| {
                    ui.label(RichText::new(self.tr("Save Mask")).strong());
                    ui.horizontal(|ui| {
                        ui.label(self.tr("Enter a name to save this mask:"));
                        let mut name = values.get("_save_name").and_then(Value::as_str).unwrap_or_default().to_string();
                        let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(180.0));
                        self.note_rect(&format!("window.{id}.savename"), r.rect);
                        if r.changed() {
                            values["_save_name"] = json!(name);
                        }
                        let ok = ui.button(self.tr("OK"));
                        self.note_rect(&format!("window.{id}.saveok"), ok.rect);
                        let cancel = ui.button(self.tr("Cancel"));
                        self.note_rect(&format!("window.{id}.savecancel"), cancel.rect);
                        (ok.clicked(), cancel.clicked())
                    })
                    .inner
                })
                .inner;
            if save_ok || save_cancel {
                let name = if save_ok {
                    values.get("_save_name").and_then(Value::as_str).unwrap_or_default().trim().to_string()
                } else {
                    String::new()
                };
                values["_save_prompt"] = json!(false);
                if let Some(doc) = target {
                    self.pending.push(Pending::SaveMaskName { window: id, doc, name });
                } else {
                    self.pending.push(Pending::CloseWindow(id));
                }
            }
        }
        let params_height = if command == "clahe" { 240.0 } else { (ui.available_height() - 64.0).max(48.0) };
        egui::ScrollArea::vertical().id_salt(("tool.params", id)).auto_shrink([false, true]).max_height(params_height).show(ui, |ui| {
            for p in params {
                // MaskGenerationDialog draws its own parameter rows (the canvas section above);
                // the baked spec rows of create_mask are the CLI surface, not the dialog.
                if command == "create_mask" || command == "apply_mask" {
                    continue;
                }
                let enabled = param_enabled(&command, p.key, &values);
                changed |= ui
                    .add_enabled_ui(enabled, |ui| match p.kind {
                        ParamKind::Path { .. } => self.path_row_ui(ui, id, &command, p, &mut values),
                        _ => param_row(&command, ui, p, &mut values, &docs, &infos),
                    })
                    .inner;
                ui.add_space(2.0);
            }
        });
        // The window takes over from the command line as soon as one of its controls changes: the
        // structured fields then build the words of the command.
        if matches!(command.as_str(), "subsky" | "seqsubsky")
            && changed
            && let Some(map) = values.as_object_mut()
        {
            map.remove("words");
        }
        ui.add_space(6.0);
        let mut clahe_preview_now = false;
        if previewable(&command) {
            let was_preview = preview;
            let r = ui.checkbox(&mut preview, "Preview");
            self.note_rect(&format!("window.{id}.preview"), r.rect);
            changed |= r.changed();
            clahe_preview_now = command == "clahe" && !was_preview && preview && r.changed();
        }
        if command == "clahe" {
            ui.add_space(4.0);
            self.clahe_preview_ui(ui, id, target, &values, preview, clahe_preview_now);
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            // TStar MaskGenerationDialog's action row: "Preview Mask" opens the LivePreview at the
            // small resolution; "Clear Shapes" empties the canvas (MaskCanvas::clearShapes).
            if command == "create_mask" {
                let gen_btn = ui.button(self.tr("Preview Mask"));
                self.note_rect(&format!("window.{id}.genpreview"), gen_btn.rect);
                if gen_btn.clicked() {
                    self.pending.push(Pending::GenMaskPreview(id));
                }
                let clear_btn = ui.button(self.tr("Clear Shapes"));
                self.note_rect(&format!("window.{id}.clearshapes"), clear_btn.rect);
                if clear_btn.clicked() {
                    if let Some(entry) = self.mask_canvases.inner.get_mut(&id) {
                        entry.shapes.clear();
                        entry.selected = None;
                    }
                }
            } else {
                let reset = ui.button("Reset");
                self.note_rect(&format!("window.{id}.reset"), reset.rect);
                if reset.clicked() {
                    self.pending.push(Pending::ResetTool(id));
                }
            }
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let apply = ui.add_enabled(
                    target.is_some() || !needs_image,
                    egui::Button::new(RichText::new("Apply").color(Color32::WHITE)).fill(t.highlight),
                );
                self.note_rect(&format!("window.{id}.apply"), apply.rect);
                if apply.clicked() {
                    self.pending.push(Pending::ApplyTool(id));
                }
                let cancel = ui.button("Cancel");
                self.note_rect(&format!("window.{id}.cancel"), cancel.rect);
                if cancel.clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            });
        });
        if changed {
            if let Some(w) = self.state.window_mut(id) {
                w.kind = WindowKind::Tool { command, target, values, preview };
            }
        }
    }

    /// The layered form of the RGB composition: one to eight mono frames, each one tinted,
    /// weighted and shifted by whole pixels, summed into the three channels. The rows write the
    /// `layers` list the command composes; an empty list composes the three file rows instead.
    fn rgb_layers_ui(&mut self, ui: &mut egui::Ui, id: u64, values: &mut Value) -> bool {
        let t = PALETTE;
        let mut changed = false;
        let mut layers: Vec<Value> = values.get("layers").and_then(Value::as_array).cloned().unwrap_or_default();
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
        ui.add_space(4.0);
        egui::CollapsingHeader::new(RichText::new(self.tr("Layers (one to eight frames)")).strong().color(t.title_text))
            .id_salt(("rgbcomp.layers", id))
            .default_open(false)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        self.tr(
                            "Empty: the three rows above are composed. A layer takes the colour of its position unless it has its own.",
                        ),
                    )
                    .size(10.0)
                    .color(t.status_text),
                );
                let mut remove: Option<usize> = None;
                let mut swap: Option<(usize, usize)> = None;
                for i in 0..layers.len() {
                    let tint = layers[i].get("tint").and_then(Value::as_array).map(|a| {
                        let g = |k: usize| a.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                        [g(0), g(1), g(2)]
                    });
                    let default_tint = match i {
                        0 => TINTS[0].1,
                        1 => TINTS[1].1,
                        2 => TINTS[2].1,
                        _ => TINTS[3].1,
                    };
                    let cur = tint.unwrap_or(default_tint);
                    let cur_label = TINTS
                        .iter()
                        .find(|(_, c)| (c[0] - cur[0]).abs() < 1e-6 && (c[1] - cur[1]).abs() < 1e-6 && (c[2] - cur[2]).abs() < 1e-6)
                        .map(|(l, _)| *l)
                        .unwrap_or("Custom");
                    ui.horizontal(|ui| {
                        let swatch = Color32::from_rgb((cur[0] * 255.0) as u8, (cur[1] * 255.0) as u8, (cur[2] * 255.0) as u8);
                        let (resp, painter) = ui.allocate_painter(Vec2::new(14.0, 14.0), egui::Sense::hover());
                        painter.rect_filled(egui::Rect::from_min_size(resp.rect.min, Vec2::new(14.0, 14.0)), 2.0, swatch);
                        egui::ComboBox::from_id_salt(("rgbcomp.tint", id, i)).width(74.0).selected_text(cur_label).show_ui(ui, |ui| {
                            for (label, c) in TINTS {
                                if ui.selectable_label(cur_label == label, label).clicked() {
                                    if let Some(o) = layers[i].as_object_mut() {
                                        o.insert("tint".into(), json!(c));
                                    }
                                    changed = true;
                                }
                            }
                            if ui.selectable_label(cur_label == "Custom", "Colour of the position").clicked() {
                                if let Some(o) = layers[i].as_object_mut() {
                                    o.remove("tint");
                                }
                                changed = true;
                            }
                        });
                        let mut file = layers[i].get("file").and_then(Value::as_str).unwrap_or_default().to_string();
                        let r = ui.add(egui::TextEdit::singleline(&mut file).desired_width((ui.available_width() - 220.0).max(60.0)));
                        if r.changed() {
                            if let Some(o) = layers[i].as_object_mut() {
                                o.insert("file".into(), json!(file));
                            }
                            changed = true;
                        }
                        if ui.small_button("...").clicked() {
                            self.pending.push(Pending::PickToolFile { window: id, key: format!("layers.{i}.file") });
                        }
                        let mut weight = layers[i].get("weight").and_then(Value::as_f64).unwrap_or(1.0);
                        if ui.add(egui::DragValue::new(&mut weight).speed(0.01).range(-8.0..=8.0).prefix("w=")).changed() {
                            if let Some(o) = layers[i].as_object_mut() {
                                o.insert("weight".into(), json!(weight));
                            }
                            changed = true;
                        }
                        let mut dxy = [
                            layers[i].get("dx").and_then(Value::as_i64).unwrap_or(0),
                            layers[i].get("dy").and_then(Value::as_i64).unwrap_or(0),
                        ];
                        let mut moved = false;
                        moved |= ui.add(egui::DragValue::new(&mut dxy[0]).speed(0.2).range(-4096..=4096).prefix("dx ")).changed();
                        moved |= ui.add(egui::DragValue::new(&mut dxy[1]).speed(0.2).range(-4096..=4096).prefix("dy ")).changed();
                        if moved {
                            if let Some(o) = layers[i].as_object_mut() {
                                o.insert("dx".into(), json!(dxy[0]));
                                o.insert("dy".into(), json!(dxy[1]));
                            }
                            changed = true;
                        }
                        if ui.add_enabled(i > 0, egui::Button::new("^")).clicked() {
                            swap = Some((i, i - 1));
                        }
                        if ui.add_enabled(i + 1 < layers.len(), egui::Button::new("v")).clicked() {
                            swap = Some((i, i + 1));
                        }
                        if ui.small_button("X").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some((a, b)) = swap {
                    layers.swap(a, b);
                    changed = true;
                }
                if let Some(i) = remove {
                    layers.remove(i);
                    changed = true;
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(layers.len() < 8, egui::Button::new(self.tr("Add Layer"))).clicked() {
                        layers.push(json!({ "file": "", "weight": 1.0, "dx": 0, "dy": 0 }));
                        changed = true;
                    }
                    if ui.add_enabled(!layers.is_empty(), egui::Button::new(self.tr("Clear Layers"))).clicked() {
                        layers.clear();
                        changed = true;
                    }
                });
            });
        if changed {
            values["layers"] = Value::Array(layers);
        }
        changed
    }

    /// A file row of a tool window: the path as typed, and Browse which opens the file browser in
    /// pick mode (the chosen file lands in this row of this window).
    fn path_row_ui(&mut self, ui: &mut egui::Ui, id: u64, command: &str, p: &Param, values: &mut Value) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(format!("{}:", p.label));
            let mut text = values.get(p.key).and_then(Value::as_str).unwrap_or_default().to_string();
            let width = (ui.available_width() - 78.0).max(80.0);
            let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(width));
            self.note_rect(&format!("window.{id}.{}", p.key), r.rect);
            if r.changed() {
                values[p.key] = json!(text);
                changed = true;
            }
            let browse = ui.button(self.tr("Browse..."));
            self.note_rect(&format!("window.{id}.{}.browse", p.key), browse.rect);
            if browse.clicked() {
                self.pending.push(Pending::PickToolFile { window: id, key: p.key.to_string() });
            }
            if !p.tooltip.is_empty() {
                browse.on_hover_text(p.tooltip);
            }
        });
        // The composition window edits its layers under the three file rows.
        if command == "rgbcomp" && p.key == "blue" {
            changed |= self.rgb_layers_ui(ui, id, values);
        }
        changed
    }

    /// MaskGenerationDialog's own parameter rows of the Create Mask window (TStar draws them
    /// between the canvas and the action buttons): Mask Type combo, Edge Blur slider, the
    /// Range Selection and Color Mask groups shown only for their type, and the Preview
    /// Visualization group (stretch + size). Values bind to the window tool state.
    fn mask_dialog_controls_ui(&mut self, ui: &mut egui::Ui, id: u64, values: &mut Value) -> bool {
        let t = PALETTE;
        let g = |v: &Value, k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
        let b = |v: &Value, k: &str, d: bool| v.get(k).and_then(Value::as_bool).unwrap_or(d);
        let mut changed = false;

        // Mask Type combo (the 14 entries of m_typeCombo, in the reference order).
        const TYPES: [(&str, &str); 13] = [
            ("Binary", "binary"),
            ("Range Selection", "range"),
            ("Lightness", "lightness"),
            ("Chrominance", "chrominance"),
            ("Star Mask", "star"),
            ("Color: Red", "red"),
            ("Color: Orange", "orange"),
            ("Color: Yellow", "yellow"),
            ("Color: Green", "green"),
            ("Color: Cyan", "cyan"),
            ("Color: Blue", "blue"),
            ("Color: Violet", "violet"),
            ("Color: Magenta", "magenta"),
        ];
        let cur_type = values.get("mask_type").and_then(Value::as_str).unwrap_or("binary").to_string();
        let cur_label = TYPES.iter().find(|(_, id)| *id == cur_type).map(|(l, _)| *l).unwrap_or("Binary");
        ui.horizontal(|ui| {
            ui.label(self.tr("Mask Type:"));
            egui::ComboBox::from_id_salt(format!("window.{id}.mask_type")).selected_text(self.tr(cur_label)).show_ui(ui, |ui| {
                for (label, tid) in TYPES {
                    if ui.selectable_label(cur_type == tid, self.tr(label)).clicked() {
                        if let Some(m) = values.as_object_mut() {
                            m.insert("mask_type".into(), Value::String(tid.into()));
                        }
                        changed = true;
                    }
                }
            });
        });
        ui.add_space(2.0);

        // Edge Blur slider (0..300 px, like m_blurSlider).
        ui.horizontal(|ui| {
            ui.label(self.tr("Edge Blur (px):"));
            let mut blur = g(values, "blur", 0.0);
            if ui.add(egui::Slider::new(&mut blur, 0.0..=300.0).integer().trailing_fill(true)).changed() {
                if let Some(m) = values.as_object_mut() {
                    m.insert("blur".into(), Value::from(blur));
                }
                changed = true;
            }
        });
        ui.add_space(4.0);

        // Range Selection group (visible only with type = range).
        if cur_type == "range" {
            egui::Frame::new()
                .stroke(egui::Stroke::new(1.0, t.status_text))
                .corner_radius(egui::CornerRadius::same(4))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(RichText::new(self.tr("Range Selection")).strong().color(t.title_text));
                    let mut link = b(values, "link", false);
                    let mut lo_sl = (g(values, "lo", 0.0) * 100.0).round().clamp(0.0, 100.0);
                    let mut up_sl = (g(values, "hi", 1.0) * 100.0).round().clamp(0.0, 100.0);
                    let mut fz_sl = (g(values, "fuzz", 0.0) * 100.0).round().clamp(0.0, 100.0);
                    let mut smooth = g(values, "smooth", 3.0).round().clamp(0.0, 200.0);
                    let mut screen = b(values, "screen", false);
                    let mut use_light = b(values, "uselight", true);
                    let mut invrange = b(values, "invrange", false);
                    let mut rebuild = false;
                    ui.horizontal(|ui| {
                        ui.label(format!("{}:", self.tr("Lower Limit")));
                        if ui.add(egui::Slider::new(&mut lo_sl, 0.0..=100.0).trailing_fill(true).show_value(false)).changed() {
                            rebuild = true;
                        }
                        ui.label(format!("{:.2}", lo_sl / 100.0));
                        if ui.checkbox(&mut link, self.tr("Link Limits")).changed() {
                            rebuild = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(format!("{}:", self.tr("Upper Limit")));
                        if ui.add(egui::Slider::new(&mut up_sl, 0.0..=100.0).trailing_fill(true).show_value(false)).changed() {
                            rebuild = true;
                        }
                        ui.label(format!("{:.2}", up_sl / 100.0));
                        if ui.checkbox(&mut screen, self.tr("Screening")).changed() {
                            rebuild = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(format!("{}:", self.tr("Fuzziness")));
                        if ui.add(egui::Slider::new(&mut fz_sl, 0.0..=100.0).trailing_fill(true).show_value(false)).changed() {
                            rebuild = true;
                        }
                        ui.label(format!("{:.2}", fz_sl / 100.0));
                        if ui.checkbox(&mut use_light, self.tr("Use Lightness")).changed() {
                            rebuild = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(format!("{}:", self.tr("Internal Blur:")));
                        if ui.add(egui::Slider::new(&mut smooth, 0.0..=200.0).trailing_fill(true).show_value(false)).changed() {
                            rebuild = true;
                        }
                        ui.label(format!("{} px", smooth as i64));
                        if ui.checkbox(&mut invrange, self.tr("Invert Range")).changed() {
                            rebuild = true;
                        }
                    });
                    if link {
                        up_sl = lo_sl;
                    }
                    if rebuild {
                        if let Some(m) = values.as_object_mut() {
                            m.insert("lo".into(), Value::from(lo_sl / 100.0));
                            m.insert("hi".into(), Value::from(up_sl / 100.0));
                            m.insert("fuzz".into(), Value::from(fz_sl / 100.0));
                            m.insert("smooth".into(), Value::from(smooth));
                            m.insert("screen".into(), Value::from(screen));
                            m.insert("uselight".into(), Value::from(use_light));
                            m.insert("invrange".into(), Value::from(invrange));
                            m.insert("link".into(), Value::from(link));
                        }
                        changed = true;
                    }
                });
            ui.add_space(4.0);
        }

        // Color Mask group (visible only for the eight Color: * types).
        if cur_type.starts_with("Color: ")
            || ["red", "orange", "yellow", "green", "cyan", "blue", "violet", "magenta"].contains(&cur_type.as_str())
        {
            egui::Frame::new()
                .stroke(egui::Stroke::new(1.0, t.status_text))
                .corner_radius(egui::CornerRadius::same(4))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(RichText::new(self.tr("Color Mask")).strong().color(t.title_text));
                    ui.horizontal(|ui| {
                        ui.label(self.tr("Fuzziness (deg):"));
                        let mut fuzz = g(values, "colorfuzz", 0.0).round().clamp(0.0, 60.0);
                        if ui.add(egui::Slider::new(&mut fuzz, 0.0..=60.0).trailing_fill(true).show_value(false)).changed() {
                            if let Some(m) = values.as_object_mut() {
                                m.insert("colorfuzz".into(), Value::from(fuzz));
                            }
                            changed = true;
                        }
                        ui.label(format!("{} deg", fuzz as i64));
                    });
                });
            ui.add_space(4.0);
        }

        // Preview Visualization group (stretch + size).
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, t.status_text))
            .corner_radius(egui::CornerRadius::same(4))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new(self.tr("Preview Visualization")).strong().color(t.title_text));
                ui.horizontal(|ui| {
                    ui.label(format!("{}:", self.tr("Stretch:")));
                    const STRETCHES: [&str; 6] = ["Linear", "Auto Stretch", "Histogram", "ArcSinh", "Sqrt", "Log"];
                    let mut sidx = values.get("stretch").and_then(Value::as_u64).unwrap_or(0) as usize;
                    egui::ComboBox::from_id_salt(format!("window.{id}.mask_stretch"))
                        .selected_text(self.tr(STRETCHES[sidx.min(5)]))
                        .show_ui(ui, |ui| {
                            for (i, label) in STRETCHES.iter().enumerate() {
                                if ui.selectable_label(sidx == i, self.tr(label)).clicked() {
                                    sidx = i;
                                    if let Some(m) = values.as_object_mut() {
                                        m.insert("stretch".into(), Value::from(i as u64));
                                    }
                                    changed = true;
                                }
                            }
                        });
                    ui.separator();
                    ui.label(format!("{}:", self.tr("Size:")));
                    const SIZES: [&str; 2] = ["512px", "1024px"];
                    let mut zidx = values.get("psz").and_then(Value::as_u64).unwrap_or(1) as usize;
                    egui::ComboBox::from_id_salt(format!("window.{id}.mask_sz")).selected_text(SIZES[zidx.min(1)]).show_ui(ui, |ui| {
                        for (i, label) in SIZES.iter().enumerate() {
                            if ui.selectable_label(zidx == i, *label).clicked() {
                                zidx = i;
                                if let Some(m) = values.as_object_mut() {
                                    m.insert("psz".into(), Value::from(i as u64));
                                }
                                changed = true;
                            }
                        }
                    });
                });
            });
        ui.add_space(4.0);
        changed
    }

    /// TStar's CLAHE dialog has its own image canvas rather than previewing over the MDI view.
    /// The plot of the photometric calibration dialog.
    ///
    /// TStar's `PCCDistributionDialog` draws the pairs of expected and measured colour ratios it
    /// kept from the last calibration in two panels. AstroT writes the same pairs with
    /// `pcc -dist=file.csv`, so the window reads that file back and draws it: the picture and
    /// the command then show the same numbers, and the window follows the file when it changes.
    fn pcc_distribution_ui(&mut self, ui: &mut egui::Ui, id: u64, values: &Value) {
        let t = PALETTE;
        let name = values.get("dist").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        if name.is_empty() {
            ui.label(RichText::new("No calibration file yet: run pcc -dist=file.csv first").color(t.status_text).size(11.0));
            return;
        }
        let path = self.session.engine.resolve(&name);
        let cache = self.dist_plots.entry(id).or_default();
        match cache.load(&path) {
            Some(distribution) => {
                let distribution = distribution.clone();
                crate::distplot::plot(ui, &distribution);
                let summary = ui.label(RichText::new(crate::distplot::summary(&distribution)).color(t.status_text).size(11.0));
                self.note_rect(&format!("window.{id}.distsummary"), summary.rect);
            }
            None => {
                ui.label(RichText::new(format!("Could not read {}", path.display())).color(t.status_text).size(11.0));
            }
        }
    }

    /// The histogram widget of the GHS dialog.
    ///
    /// TStar draws the dialog's histogram with its `HistogramWidget`: the per-channel counts of
    /// the frame, the faint ghost of the frame before the stretch, the transfer curve sampled
    /// over the input range, the logarithmic scale and the grid. The clipping statistics under
    /// it are the same numbers the `ghs` command reports (samples under LP and over HP). A click
    /// or a drag on the histogram sets the stretch point SP, which is the value the rows below
    /// hold.
    fn ghs_panel_ui(&mut self, ui: &mut egui::Ui, id: u64, target: Option<u64>, values: &mut Value) -> bool {
        let t = PALETTE;
        let mut changed = false;
        let flag = |v: &Value, key: &str, default: bool| v.get(key).and_then(Value::as_bool).unwrap_or(default);
        let mut state = crate::ghsdialog::PanelState {
            log_scale: flag(values, "_hist_log", false),
            show_grid: flag(values, "_hist_grid", true),
            show_curve: flag(values, "_hist_curve", true),
        };
        let before = state;
        ui.horizontal(|ui| {
            let log = ui.checkbox(&mut state.log_scale, "Log");
            self.note_rect(&format!("window.{id}.histlog"), log.rect);
            let grid = ui.checkbox(&mut state.show_grid, "Grid");
            self.note_rect(&format!("window.{id}.histgrid"), grid.rect);
            let curve = ui.checkbox(&mut state.show_curve, "Curve");
            self.note_rect(&format!("window.{id}.histcurve"), curve.rect);
        });
        if state != before {
            values["_hist_log"] = json!(state.log_scale);
            values["_hist_grid"] = json!(state.show_grid);
            values["_hist_curve"] = json!(state.show_curve);
            changed = true;
        }
        let Some(doc) = target else {
            ui.label(RichText::new("No image").color(t.status_text));
            return changed;
        };
        let Some(revision) = self.session.doc(doc).map(|d| d.revision) else {
            return changed;
        };
        let cache = self.ghs_panels.entry(id).or_default();
        let data = match self.session.doc(doc) {
            Some(d) => cache.refresh(doc, revision, &d.image, values).clone(),
            None => return changed,
        };
        let params = crate::ghsdialog::params_from_values(values);
        if let Some(sp) = crate::ghsdialog::panel(ui, &data, &mut state, &params) {
            values["sp"] = json!(f64::from(sp));
            changed = true;
        }
        let stats = ui.label(RichText::new(crate::ghsdialog::statistics_text(&data)).color(t.status_text).size(11.0));
        self.note_rect(&format!("window.{id}.histstats"), stats.rect);
        let sp = values.get("sp").and_then(Value::as_f64).unwrap_or(f64::from(params.sp));
        ui.label(
            RichText::new(format!("LP {:.4}   SP {sp:.4}   HP {:.4}", f64::from(params.lp), f64::from(params.hp)))
                .color(t.status_text)
                .size(11.0),
        );
        changed
    }

    /// The curve panel of the engine's multi-function stretch dialog: the table of the active
    /// function over the histograms of the frame, the ghost of the frame the dialog opened on and
    /// the reference lines of the function (the symmetry point, the two protection points and the
    /// black point for the Cranfield stretch, nothing for the power of inverted pixels). A click
    /// or a drag on the panel picks the symmetry point, which is the value of the `sp` row.
    fn clahe_preview_ui(&mut self, ui: &mut egui::Ui, id: u64, target: Option<u64>, values: &Value, enabled: bool, immediate: bool) {
        let size = Vec2::new(ui.available_width(), ui.available_height().clamp(80.0, 360.0));
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter().rect_filled(rect, egui::CornerRadius::same(2), Color32::BLACK);
        let Some(doc) = target else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "No image",
                egui::FontId::proportional(13.0),
                PALETTE.status_text,
            );
            return;
        };
        let Some((source, revision)) = self.session.doc(doc).map(|d| (d.image.clone(), d.revision)) else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "No image",
                egui::FontId::proportional(13.0),
                PALETTE.status_text,
            );
            return;
        };
        let (image, preview_key, pending) = if enabled {
            let (preview, pending) = self.tool_preview_for(id, doc, "clahe", values, !immediate);
            if pending {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
            }
            match preview {
                Some((key, image)) => (image, key, pending),
                None => (source.clone(), format!("source:{revision}"), pending),
            }
        } else {
            (source, format!("source:{revision}"), false)
        };
        let options = astrot_stretch::display::DisplayOptions {
            max_width: crate::app::MAX_VIEW_SIDE,
            max_height: crate::app::MAX_VIEW_SIDE,
            ..self.state.display
        };
        let cache_key = format!("clahe-dialog:{doc}:{revision}:{preview_key}:{options:?}");
        let needs_render = self.textures.get(&id).is_none_or(|tex| tex.key != cache_key);
        if needs_render {
            let rendered = astrot_stretch::display::render(&image, &options);
            if rendered.width > 0 && rendered.height > 0 {
                let dimensions = [rendered.width, rendered.height];
                let color = egui::ColorImage::from_rgba_unmultiplied(dimensions, &rendered.rgba);
                let tex = ui.ctx().load_texture(format!("clahe-preview-{id}"), color, egui::TextureOptions::LINEAR);
                self.textures.insert(id, crate::app::ViewTex { key: cache_key, tex, image_size: dimensions });
            }
        }
        if let Some(tex) = self.textures.get(&id) {
            let [iw, ih] = tex.image_size;
            if iw > 0 && ih > 0 {
                let scale = (rect.width() / iw as f32).min(rect.height() / ih as f32);
                let image_rect = egui::Rect::from_center_size(rect.center(), Vec2::new(iw as f32 * scale, ih as f32 * scale));
                ui.painter().image(
                    tex.tex.id(),
                    image_rect,
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        } else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Preview unavailable",
                egui::FontId::proportional(13.0),
                PALETTE.status_text,
            );
        }
        if pending {
            ui.painter().text(
                rect.left_top() + Vec2::new(8.0, 8.0),
                egui::Align2::LEFT_TOP,
                "Updating preview...",
                egui::FontId::proportional(11.0),
                Color32::WHITE,
            );
        }
    }

    pub(crate) fn reset_tool(&mut self, id: u64) {
        if let Some(WindowKind::Tool { command, .. }) = self.state.window(id).map(|w| w.kind.clone()) {
            self.reset_tool_state(id, &command);
        }
        let Some(WindowKind::Tool { command, target, preview, .. }) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let Some(spec) = self.session.engine.find(&command) else { return };
        let Some(base) = self.session.engine.dialog_defaults(&command) else { return };
        let values = overlay_defaults(spec.params, base);
        let preview = if command == "clahe" { true } else { preview };
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Tool { command: command.clone(), target, values: values.clone(), preview };
        }
        if command == "clahe" {
            if let Some(doc) = target {
                // TStar's Reset path calls updatePreview immediately after restoring defaults.
                let _ = self.tool_preview_for(id, doc, &command, &values, false);
            }
        }
    }

    /// TStar `generatePreview`: generate the mask at the dialog size (`getGeneratedMask(smallW,
    /// smallH)`) and open the Live Mask Preview window; an empty mask logs the warning of the
    /// reference and opens nothing.
    pub(crate) fn gen_mask_preview(&mut self, id: u64) -> Result<(), String> {
        let Some(crate::state::WindowKind::Tool { command, target, values, .. }) = self.state.window(id).map(|w| w.kind.clone()) else {
            return Err("window is not a tool window".into());
        };
        if command != "create_mask" {
            return Err("Generate Preview lives in the Create Mask window".into());
        }
        let Some(doc) = target else {
            self.session.log(LogLevel::Warning, "Please select an image first.");
            return Err("No Image: please select an image first".into());
        };
        let pack = crate::maskcanvas::mask_dialog_pack(&values);
        let Some((w, h)) = self.session.doc(doc).map(|d| (d.image.width(), d.image.height())) else {
            return Err("No Image: please select an image first".into());
        };
        if w == 0 || h == 0 {
            return Err("the image is empty".into());
        }
        let (sw, sh) = crate::maskcanvas::mask_small_dims(w, h, pack.size_idx);
        let (pw, ph) = crate::app::AstroTApp::mask_canvas_proxy(w, h);
        let Some(canvas) = self.mask_canvases.inner.get(&id) else {
            self.session.log(LogLevel::Warning, "No mask data generated. Please draw shapes or select a mask type.");
            return Err("No mask data generated. Please draw shapes or select a mask type.".into());
        };
        let shapes = canvas.shapes_json(pw, ph, sw, sh);
        let Some(image) = self.session.doc(doc).map(|d| d.image.clone()) else {
            return Err("No Image: please select an image first".into());
        };
        let mask = astrot_engine::generate_tstar_mask(&image, &shapes, &pack.params, sw, sh, pack.blur).unwrap_or_default();
        if mask.is_empty() || mask.iter().all(|v| *v <= 0.0) {
            // The reference warns instead of opening an empty preview.
            self.session.log(LogLevel::Warning, "No mask data generated. Please draw shapes or select a mask type.");
            return Err("No mask data generated. Please draw shapes or select a mask type.".into());
        }
        // LivePreviewDialog(width, height): the dialog sizes from the full image, capped to
        // 800x600 like setWindowScaled in the reference.
        let scale = 1.0_f32.min((800.0 / w as f32).min(600.0 / h as f32));
        let size = [(w as f32 * scale).max(240.0) + 24.0, (h as f32 * scale).max(220.0) + 84.0];
        self.state.add_window("Live Mask Preview", crate::state::WindowKind::MaskPreview { source: id, target: doc }, size);
        Ok(())
    }

    /// Create Mask's canvas is part of the tool state: the reference clears drawn shapes
    /// with the dialog's reset path (rebuilding the background), so Reset does the same.
    fn reset_tool_state(&mut self, id: u64, command: &str) {
        if command == "create_mask" {
            self.mask_canvases.inner.remove(&id);
        }
    }

    /// TStar applyMaskAction: the mask the Apply Mask dialog picked becomes the document mask.
    /// "[Saved]" rows come from the registry through the `mask_select` command (with the
    /// INTER_LINEAR resize+logs of the reference); "[View]" rows attach the BT.709 luminance of
    /// that other open image directly (engine commands only ever see one document).
    fn apply_mask_dialog_exec(&mut self, id: u64, doc: u64, values: &Value) -> Result<(), String> {
        let title = tool_title("apply_mask");
        let sel = values.get("sel").and_then(Value::as_str).unwrap_or_default();
        let rows = self.apply_mask_entries(Some(doc));
        let Some((_, key, is_view)) = rows.into_iter().find(|(d, _, _)| d == sel) else {
            let msg = "Select a mask: no mask selected.".to_string();
            self.session.log(LogLevel::Warning, msg.clone());
            return Err(msg);
        };
        let doc_title = self.session.doc(doc).map(|d| d.title.clone()).unwrap_or_default();
        if !is_view {
            match self.session.apply(doc, "mask_select", &json!({ "name": key })) {
                Ok(out) => {
                    for m in out.messages {
                        self.session.log(LogLevel::Info, m);
                    }
                    self.session.log(LogLevel::Success, format!("{title} Applied to {doc_title}"));
                    self.state.console_until = self.time + 2.0;
                    self.close_window(id);
                    Ok(())
                }
                Err(e) => {
                    self.session.log(LogLevel::Error, format!("{title}: {e}"));
                    Err(e.to_string())
                }
            }
        } else {
            let Some((mask, mw, mh)) = self.apply_mask_data(&key, true, Some(doc)) else {
                let msg = self.tr("Invalid mask data").to_string();
                self.session.log(LogLevel::Error, format!("{title}: {msg}"));
                return Err(msg);
            };
            let (w, h) = self.session.doc(doc).map(|d| (d.image.width(), d.image.height())).unwrap_or((0, 0));
            let (mask, resized) =
                if (mw, mh) != (w, h) { (astrot_engine::mask_resize_bilinear(&mask, mw, mh, w, h), true) } else { (mask, false) };
            self.session.attach_mask(doc, mask, "apply_mask").map_err(|e| e.to_string())?;
            if resized {
                self.session.log(LogLevel::Info, self.tr("Applied mask resized to match image.").to_string());
            }
            self.session.log(LogLevel::Info, self.tr("Mask Applied: %1").replace("%1", &key));
            self.session.log(LogLevel::Success, format!("{title} Applied to {doc_title}"));
            self.state.console_until = self.time + 2.0;
            self.close_window(id);
            Ok(())
        }
    }

    /// TStar createMaskAction: a successful Apply is followed by the "Save Mask" input; the mask
    /// dialog itself only closes after that input is answered (OK stores, Cancel skips).
    fn open_mask_save_prompt(&mut self, id: u64, command: String, target: Option<u64>, values: Value, preview: bool) {
        let mut values = values;
        values["_save_prompt"] = json!(true);
        if values.get("_save_name").and_then(Value::as_str).is_none_or(str::is_empty) {
            let type_label = values.get("type").and_then(Value::as_str).unwrap_or_default().to_string();
            values["_save_name"] = json!(type_label);
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Tool { command, target, values, preview };
        }
    }

    pub(crate) fn apply_tool(&mut self, id: u64) -> Result<(), String> {
        let Some(WindowKind::Tool { command, target, values, preview }) = self.state.window(id).map(|w| w.kind.clone()) else {
            return Err(format!("window {id} is not a tool window"));
        };
        let title = tool_title(&command);
        // Create Mask with drawn shapes continues as mask_shapes (TStar MaskCanvas::createMask
        // + the dialog's Apply): the canvas layer replaces the current mask.
        if command == "create_mask"
            && let Some(canvas) = self.mask_canvases.inner.get(&id)
            && canvas.has_shapes()
        {
            let Some(doc) = target else {
                self.session.log(LogLevel::Warning, "Please select an image first.");
                return Err("No Image: please select an image first".into());
            };
            let (w, h) = self.session.doc(doc).map(|d| (d.image.width(), d.image.height())).unwrap_or((0, 0));
            let (pw, ph) = crate::app::AstroTApp::mask_canvas_proxy(w, h);
            let shapes = canvas.shapes_json(pw, ph, w, h);
            let pack = crate::maskcanvas::mask_dialog_pack(&values);
            let mut params = pack.params;
            if let Some(m) = params.as_object_mut() {
                m.insert("shapes".into(), shapes.clone());
                m.insert("blur".into(), Value::from(pack.blur));
            }
            match self.session.apply(doc, "mask_shapes", &params) {
                Ok(out) => {
                    for m in out.messages {
                        self.session.log(LogLevel::Info, m);
                    }
                    let doc_title = self.session.doc(doc).map(|d| d.title.clone()).unwrap_or_default();
                    self.session.log(LogLevel::Success, format!("{title} applied to {doc_title}"));
                    self.state.console_until = self.time + 2.0;
                    self.open_mask_save_prompt(id, command, Some(doc), values, preview);
                    return Ok(());
                }
                Err(e) => {
                    let msg = e.to_string();
                    self.session.log(LogLevel::Error, format!("{title}: {msg}"));
                    return Err(msg);
                }
            }
        }
        let mut next_ghs_values = (command == "ghs").then(|| values.clone());
        let values = self.resolve_views(&command, values)?;
        let values = self.normalize_lists(&command, values);
        // The RGB composition writes a file instead of changing the target: the rows and the
        // layers go straight to the engine, and the composed frame opens as its own document.
        if command == "rgbcomp" {
            return match self.session.engine.exec_json("rgbcomp", &values) {
                Ok(out) => {
                    for m in out.messages {
                        self.session.log(LogLevel::Info, m);
                    }
                    let file = out.data.as_ref().and_then(|d| d.get("file")).and_then(Value::as_str).map(str::to_string);
                    self.session.log(LogLevel::Success, format!("{title} completed"));
                    self.state.console_until = self.time + 2.0;
                    self.close_window(id);
                    if let Some(path) = file {
                        let _ = self.open_path(&path);
                    }
                    Ok(())
                }
                Err(e) => {
                    let msg = e.to_string();
                    self.session.log(LogLevel::Error, format!("{title}: {msg}"));
                    Err(msg)
                }
            };
        }
        if new_view_command(&command) {
            return match self.session.apply_new_view(target, &command, &values, &title) {
                Ok((doc_id, out)) => {
                    for m in out.messages {
                        self.session.log(LogLevel::Info, m);
                    }
                    self.session.log(LogLevel::Success, format!("{title} completed"));
                    self.state.console_until = self.time + 2.0;
                    self.show_doc(doc_id);
                    self.close_window(id);
                    Ok(())
                }
                Err(e) => {
                    self.session.log(LogLevel::Error, format!("{title}: {e}"));
                    Err(e.to_string())
                }
            };
        }
        // Commands that do not operate on an image (project management, downloads, ...) run
        // directly on the engine instead of going through session.apply.
        let needs_image = self.session.engine.find(&command).map(|s| s.needs_image).unwrap_or(true);
        if !needs_image && target.is_none() {
            return match self.session.engine.exec_json(&command, &values) {
                Ok(out) => {
                    for m in out.messages {
                        self.session.log(LogLevel::Info, m);
                    }
                    self.session.log(LogLevel::Success, format!("{title} completed"));
                    self.state.console_until = self.time + 2.0;
                    if command == "open_project" {
                        // TStar MainWindow::openExistingProject opens the Stacking dialog once the
                        // project has loaded.
                        let _ = self.ui_action(crate::menus::UiAction::Stacking);
                    }
                    self.close_window(id);
                    Ok(())
                }
                Err(e) => {
                    let msg = e.to_string();
                    self.session.log(LogLevel::Error, format!("{title}: {msg}"));
                    Err(msg)
                }
            };
        }
        let doc = target.ok_or("No Image: please select an image first")?;
        // TStar ApplyMaskDialog OK: attach the picked mask (it does not multiply the pixels).
        if command == "apply_mask" {
            return self.apply_mask_dialog_exec(id, doc, &values);
        }
        match self.session.apply(doc, &command, &values) {
            Ok(out) => {
                if command.eq_ignore_ascii_case("show") {
                    self.annotation_doc = Some(doc);
                }
                for m in out.messages {
                    self.session.log(LogLevel::Info, m);
                }
                let doc_title = self.session.doc(doc).map(|d| d.title.clone()).unwrap_or_default();
                self.session.log(LogLevel::Success, format!("{title} Applied to {doc_title}"));
                self.state.console_until = self.time + 2.0;
                self.after_geometry_change(doc);
                if let Some(mut values) = next_ghs_values.take() {
                    // TStar keeps GHSDialog open for iterative stretches and clears only D/B/BP;
                    // symmetry, clipping, colour model, channels, and the preview state persist.
                    values["d"] = json!(0.0);
                    values["b"] = json!(0.0);
                    values["bp"] = json!(0.0);
                    if let Some(window) = self.state.window_mut(id) {
                        window.kind = WindowKind::Tool { command, target: Some(doc), values, preview };
                    }
                } else if command == "create_mask" {
                    self.open_mask_save_prompt(id, command, Some(doc), values, preview);
                } else {
                    self.close_window(id);
                }
                Ok(())
            }
            Err(e) => {
                self.session.log(LogLevel::Error, format!("{title}: {e}"));
                Err(e.to_string())
            }
        }
    }

    /// Replace every view parameter (an open document id) by a temporary FITS copy of that
    /// document, the file path the engine command expects.
    /// The dialog values with the text fields that stand for lists split into them.
    fn normalize_lists(&self, command: &str, values: Value) -> Value {
        let Some(spec) = self.session.engine.find(command) else { return values };
        let base = self.session.engine.dialog_defaults(command);
        normalize_lists(spec.params, base.as_ref(), values)
    }

    fn resolve_views(&mut self, command: &str, mut values: Value) -> Result<Value, String> {
        let Some(spec) = self.session.engine.find(command) else { return Ok(values) };
        for p in spec.params {
            let ParamKind::View { optional } = p.kind else { continue };
            match values.get(p.key).and_then(Value::as_u64) {
                Some(id) => {
                    let doc = self.session.doc(id).ok_or_else(|| format!("{}: the selected image is closed", p.label))?;
                    let dir = std::env::temp_dir().join("astrot-views");
                    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    let path = dir.join(format!("view{}-r{}.fit", doc.id, doc.revision));
                    let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
                    astrot_io::save(&path, &doc.image, &opts).map_err(|e| e.to_string())?;
                    values[p.key] = json!(path.to_string_lossy());
                }
                None if optional => values[p.key] = Value::Null,
                None => return Err(format!("{}: Please select an image first.", p.label)),
            }
        }
        Ok(values)
    }

    /// TStar `Save Options` (MainWindow.cpp:2309-2363): Format read-only row, Bit
    /// Depth combo restricted per format and the Burn Annotations checkbox, which is
    /// disabled with the same tooltip text when the annotator is not open.
    pub(crate) fn save_options_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::SaveOptions { doc, path, ext, mut depth_idx, mut burn }) = self.state.window(id).map(|w| w.kind.clone())
        else {
            return;
        };
        let options = Self::save_depth_options(&ext);
        if depth_idx >= options.len() {
            depth_idx = 0;
        }
        let format_label: String = if ext == "jpg" || ext == "jpeg" {
            "JPG".to_string()
        } else if ext.starts_with("tif") {
            "TIFF".to_string()
        } else {
            ext.to_ascii_uppercase()
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}:", self.tr("Format:"))).color(t.console_text));
            ui.label(RichText::new(format_label.clone()).color(t.console_text));
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}:", self.tr("Bit Depth:"))).color(t.console_text));
            let selected = options[depth_idx].0;
            egui::ComboBox::from_id_salt(format!("saveopts.depth.{id}"))
                .selected_text(RichText::new(self.tr(selected)).color(t.console_text))
                .show_ui(ui, |ui| {
                    for (i, (label, _)) in options.iter().enumerate() {
                        let l = self.tr(label);
                        let l2 = l.to_string();
                        ui.selectable_value(&mut depth_idx, i, RichText::new(l2).color(t.console_text));
                    }
                });
        });
        ui.add_space(4.0);
        // TStar enables the checkbox while the Image Annotator holds annotations to burn;
        // AstroT enables it as soon as the session has catalogue annotations, and burns them at
        // the resolution of the file being written (never at the resolution of the view).
        let has_annotations = !self.session.engine.annotations.is_empty();
        if !has_annotations {
            burn = false;
        }
        let cb = egui::Checkbox::new(&mut burn, RichText::new(self.tr("Burn Annotations")).color(t.console_text));
        ui.add_enabled(has_annotations, cb).on_hover_text(if has_annotations {
            self.tr("Burn the catalogue annotations into the saved image")
        } else {
            self.tr("Open Image Annotator first")
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let save = ui.add(egui::Button::new(RichText::new(self.tr("Save")).color(Color32::WHITE)).fill(t.highlight));
                if save.clicked() {
                    let sample = options[depth_idx].1;
                    self.pending.push(Pending::SavePath(doc, path.clone(), Some(sample), burn));
                    self.pending.push(Pending::CloseWindow(id));
                }
                if ui.button(self.tr("Cancel")).clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            });
        });
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::SaveOptions { doc, path, ext, depth_idx, burn };
        }
    }

    /// What the chosen path of a file dialog does in each mode (the native dialog of the system or
    /// the in-app browser `browser`).
    pub(crate) fn browse_chosen(&mut self, mode: BrowserMode, path: String, browser: Option<u64>) {
        match mode {
            BrowserMode::Open => self.pending.push(Pending::OpenPath(path)),
            BrowserMode::Save => {
                if let Some(doc) = self.state.active_doc().or_else(|| self.session.docs.last().map(|d| d.id)) {
                    let ext =
                        std::path::Path::new(&path).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                    // Extensions TStar's Save As dialog offers (MainWindow.cpp:2300).
                    let can_save = ["fit", "fits", "fts", "xisf", "tif", "tiff", "png", "jpg", "jpeg"].contains(&ext.as_str());
                    if can_save {
                        // TStar Save Options dialog.
                        self.state.add_window(
                            "Save Options",
                            WindowKind::SaveOptions { doc, path: path.clone(), ext, depth_idx: 0, burn: false },
                            [300.0, 150.0],
                        );
                    } else {
                        self.pending.push(Pending::SavePath(doc, path, None, false));
                    }
                }
            }
            BrowserMode::Home => self.pending.push(Pending::SetHome(path)),
            BrowserMode::Pick => {
                // The row that asked for the file: read once, then forgotten.
                if let Some((window, key)) = self.state.pick_target.take() {
                    self.pending.push(Pending::ToolFilePicked { browser: browser.unwrap_or(0), window, key, path });
                } else if let Some(id) = browser {
                    self.pending.push(Pending::CloseWindow(id));
                }
            }
            BrowserMode::Script => self.pending.push(Pending::RunScriptFile(path)),
            BrowserMode::JsEdit => {
                let pb = std::path::PathBuf::from(&path);
                match std::fs::read_to_string(&pb) {
                    Ok(text) => {
                        self.state.js_editor = text;
                        if let Some(name) = pb.file_name() {
                            self.state.js_status_file = Some(name.to_string_lossy().into_owned());
                        }
                        self.js_push(crate::jsconsole::LineKind::Status, format!("Loaded script: {}", pb.display()));
                    }
                    Err(e) => self.js_push(crate::jsconsole::LineKind::Err, format!("Failed to open script: {}\n{}", pb.display(), e)),
                }
            }
            BrowserMode::JsSave => {
                let mut p2 = std::path::PathBuf::from(&path);
                if p2.extension().is_none() {
                    p2.set_extension("js");
                }
                match std::fs::write(&p2, self.state.js_editor.as_bytes()) {
                    Ok(()) => {
                        if let Some(name) = p2.file_name() {
                            self.state.js_status_file = Some(name.to_string_lossy().into_owned());
                        }
                        self.js_push(crate::jsconsole::LineKind::Status, format!("Saved script: {}", p2.display()));
                    }
                    Err(e) => self.js_push(crate::jsconsole::LineKind::Err, format!("Failed to save script: {}\n{}", p2.display(), e)),
                }
            }
        }
    }

    pub(crate) fn browser_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::Browser { mode, mut dir, mut name }) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let mut choose: Option<String> = None;
        let mut navigate: Option<String> = None;
        ui.horizontal(|ui| {
            ui.label("Folder:");
            ui.add(egui::TextEdit::singleline(&mut dir).desired_width(ui.available_width() - 44.0));
            if ui.button("Up").clicked() {
                if let Some(parent) = std::path::Path::new(&dir).parent() {
                    navigate = Some(parent.display().to_string());
                }
            }
        });
        // TStar MainWindow::openFile filters (MainWindow.cpp:2203-2221):
        // FITS, XISF, TIFF, PNG/JPG and the full LibRaw camera-RAW list.
        // Save As offers the five TStar formats (FITS/XISF/TIFF/PNG/JPG).
        let mut entries: Vec<(bool, String)> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| {
                        let n = e.file_name().to_string_lossy().to_string();
                        if n.starts_with('.') {
                            return None;
                        }
                        let is_dir = e.path().is_dir();
                        let ext = e.path().extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                        (is_dir || save_file_accept(mode, &ext)).then_some((is_dir, n))
                    })
                    .collect()
            })
            .unwrap_or_default();
        entries.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.to_lowercase().cmp(&b.1.to_lowercase())));
        egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("browser.entries", id))
                .auto_shrink([false, false])
                .max_height(ui.available_height() - 70.0)
                .show(ui, |ui| {
                    for (is_dir, n) in &entries {
                        let label = if *is_dir { format!("[{n}]") } else { n.clone() };
                        let r = ui
                            .selectable_label(name == *n, RichText::new(label).color(if *is_dir { t.log_action } else { t.console_text }));
                        if r.clicked() && !is_dir {
                            name = n.clone();
                        }
                        if r.double_clicked() {
                            let full = std::path::Path::new(&dir).join(n).display().to_string();
                            if *is_dir { navigate = Some(full) } else { choose = Some(full) }
                        } else if r.clicked() && *is_dir {
                            navigate = Some(std::path::Path::new(&dir).join(n).display().to_string());
                        }
                    }
                });
        });
        if mode != BrowserMode::Home {
            ui.horizontal(|ui| {
                ui.label("File name:");
                ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY));
            });
        }
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let ok = match mode {
                    BrowserMode::Open => "Open",
                    BrowserMode::Save => "Save",
                    BrowserMode::Home => "Select Folder",
                    BrowserMode::Script => "Run",
                    BrowserMode::JsEdit => "Open",
                    BrowserMode::JsSave => "Save",
                    BrowserMode::Pick => "Select",
                };
                let r = ui.add(egui::Button::new(RichText::new(ok).color(Color32::WHITE)).fill(t.highlight));
                self.note_rect(&format!("window.{id}.ok"), r.rect);
                if r.clicked() {
                    choose = Some(if mode == BrowserMode::Home {
                        dir.clone()
                    } else {
                        std::path::Path::new(&dir).join(&name).display().to_string()
                    });
                }
                if ui.button("Cancel").clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            });
        });
        if let Some(n) = navigate {
            dir = n;
        }
        if let Some(path) = choose {
            self.browse_chosen(mode, path, Some(id));
            self.pending.push(Pending::CloseWindow(id));
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Browser { mode, dir, name };
        }
    }

    pub(crate) fn combine_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(WindowKind::Combine { mut r, mut g, mut b }) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let monos: Vec<(u64, String)> =
            self.session.docs.iter().filter(|d| d.image.channels() == 1).map(|d| (d.id, d.title.clone())).collect();
        for (label, slot) in [("Red:", &mut r), ("Green:", &mut g), ("Blue:", &mut b)] {
            ui.horizontal(|ui| {
                ui.add_sized(Vec2::new(50.0, 20.0), egui::Label::new(label));
                let cur = slot.and_then(|d| monos.iter().find(|(i, _)| *i == d)).map(|(_, t)| t.clone()).unwrap_or_else(|| "(none)".into());
                egui::ComboBox::from_id_salt((id, label)).width(240.0).selected_text(cur).show_ui(ui, |ui| {
                    for (i, t) in &monos {
                        if ui.selectable_label(*slot == Some(*i), t).clicked() {
                            *slot = Some(*i);
                        }
                    }
                });
            });
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let ok = ui.add_enabled(r.is_some() && g.is_some() && b.is_some(), egui::Button::new("Combine"));
                self.note_rect(&format!("window.{id}.ok"), ok.rect);
                if ok.clicked() {
                    self.pending.push(Pending::CombineRun(id));
                }
                if ui.button("Cancel").clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            });
        });
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Combine { r, g, b };
        }
    }

    /// The Settings dialog (TStar `SettingsDialog`): same two-column layout and the same
    /// groups (General, Display, Paths and Integrations on the left; Updates, Cosmic Clarity
    /// Models and the AstroT engine/stacking additions on the right). Changes are edited in a
    /// draft and applied only with OK, as in the Qt accept/reject model.
    pub(crate) fn settings_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let mut d = match self.state.window_mut(id) {
            Some(w) => match &mut w.kind {
                WindowKind::Settings { draft } => std::mem::take(draft.as_mut()),
                _ => return,
            },
            None => return,
        };

        // The footer must survive short windows: reserve it first, then stretch the scroller.
        let mut ok_clicked = false;
        let mut cancel_clicked = false;
        let mut check_now = false;
        egui::Panel::bottom(("settings.footer", id)).show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ok_clicked = ui.button(self.tr("OK")).clicked();
                    cancel_clicked = ui.button(self.tr("Cancel")).clicked();
                });
            });
        });
        egui::ScrollArea::vertical().id_salt(("settings.body", id)).auto_shrink([false, false]).show(ui, |ui| {
            ui.columns(2, |cols| {
                // -------------------------------------------------------- left column
                let ui = &mut cols[0];
                ui.label(RichText::new(self.tr("General")).strong().color(t.title_text));
                egui::Grid::new(("settings.general", id)).num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
                    ui.label(self.tr("Language:"));
                    let lang_items: Vec<(&str, &str)> = crate::l10n::Lang::ALL.iter().map(|(tag, _)| (*tag, *tag)).collect();
                    let cur = d.language.tag();
                    egui::ComboBox::from_id_salt(("settings.lang", id))
                        .selected_text(if cur == "System" { self.tr("System Default") } else { cur })
                        .show_ui(ui, |ui| {
                            for (tag, _) in &lang_items {
                                let text = if *tag == "System" { self.tr("System Default") } else { tag };
                                ui.selectable_label(d.language.tag() == *tag, text).clicked().then(|| d.language = crate::l10n::Lang::from_tag(tag));
                            }
                        });
                    ui.end_row();
                    ui.label(self.tr("Workspace Color Profile:"));
                    egui::ComboBox::from_id_salt(("settings.wsp", id)).selected_text(d.workspace_profile.clone()).show_ui(ui, |ui| {
                        for v in ["sRGB", "AdobeRGB", "ProPhotoRGB", "LinearRGB"] {
                            ui.selectable_label(d.workspace_profile == v, v).clicked().then(|| d.workspace_profile = v.to_string());
                        }
                    });
                    ui.end_row();
                    ui.label(self.tr("Auto-Convert Color Profiles:"));
                    egui::ComboBox::from_id_salt(("settings.acp", id)).selected_text(self.tr(d.auto_conversion.as_str())).show_ui(ui, |ui| {
                        for v in ["Ask", "Never", "Always"] {
                            ui.selectable_label(d.auto_conversion == v, self.tr(v)).clicked().then(|| d.auto_conversion = v.to_string());
                        }
                    });
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.label(RichText::new(self.tr("Display")).strong().color(t.title_text));
                egui::Grid::new(("settings.display", id)).num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
                    ui.label(self.tr("Default Display Stretch:"));
                    let mode_label = match d.default_stretch {
                        astrot_stretch::display::DisplayMode::Linear => self.tr("Linear"),
                        astrot_stretch::display::DisplayMode::AutoStretch => self.tr("Auto Stretch"),
                        astrot_stretch::display::DisplayMode::Histogram => self.tr("Histogram"),
                        astrot_stretch::display::DisplayMode::ArcSinh => self.tr("ArcSinh"),
                        astrot_stretch::display::DisplayMode::Sqrt => self.tr("Square Root"),
                        astrot_stretch::display::DisplayMode::Log => self.tr("Logarithmic"),
                    };
                    egui::ComboBox::from_id_salt(("settings.stretch", id)).selected_text(mode_label).show_ui(ui, |ui| {
                        for (mode, label) in astrot_stretch::display::DisplayMode::ALL {
                            ui.selectable_label(d.default_stretch == mode, self.tr(label)).clicked().then(|| d.default_stretch = mode);
                        }
                    });
                    ui.end_row();
                    ui.checkbox(&mut d.stf_24bit, self.tr("24-bit Autostretch (Smoother gradients)"));
                    ui.end_row();
                    let mag = ui
                        .checkbox(&mut d.hide_magnifier, self.tr("Hide Magnifier Viewer"))
                        .on_hover_text("The magnifier follows the pointer over the image; this hides it.");
                    let _ = mag;
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.label(RichText::new(self.tr("Paths and Integrations")).strong().color(t.title_text));
                egui::Grid::new(("settings.paths", id)).num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
                    for (label, field, want_dir) in [
                        (self.tr("GraXpert Executable:").to_string(), "graxpert_path", false),
                        (self.tr("StarNet Executable:").to_string(), "starnet_path", false),
                        (self.tr("ASTAP Database Folder:").to_string(), "astap_database", true),
                        (self.tr("Project Files Root:").to_string(), "project_root", true),
                        (self.tr("Model directory (Cosmic Clarity/RCastro):").to_string(), "model_dir", true),
                    ] {
                        ui.label(label);
                        let value = match field {
                            "graxpert_path" => &mut d.graxpert_path,
                            "starnet_path" => &mut d.starnet_path,
                            "astap_database" => &mut d.astap_database,
                            "project_root" => &mut d.project_root,
                            _ => &mut d.model_dir,
                        };
                        ui.horizontal(|ui| {
                            ui.add_sized([170.0, 18.0], egui::TextEdit::singleline(value));
                            ui.label(path_mark(value, want_dir))
                                .on_hover_text("Type a full path, or paste it: green means the path exists on disk.");
                        });
                        ui.end_row();
                    }
                    ui.label(self.tr("ASTAP Extra Args:"));
                    ui.add_sized([190.0, 18.0], egui::TextEdit::singleline(&mut d.astap_extra_args));
                    ui.end_row();
                });

                // -------------------------------------------------------- right column
                let ui = &mut cols[1];
                ui.label(RichText::new(self.tr("Updates")).strong().color(t.title_text));
                ui.checkbox(&mut d.check_updates, self.tr("Check for updates on startup"));
                ui.checkbox(&mut d.show_welcome, self.tr("Show welcome screen"));
                // The reference only checks at start-up; the button opens the update window on
                // demand, which is the same command the console runs (`check_updates`).
                ui.horizontal(|ui| {
                    if ui.button(self.tr("Check for updates now")).clicked() {
                        check_now = true;
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new(self.tr("Cosmic Clarity Models")).strong().color(t.title_text));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(self.tr("Model directory (Cosmic Clarity/RCastro):")).small().color(t.status_text));
                    ui.add_sized([140.0, 18.0], egui::TextEdit::singleline(&mut d.model_dir));
                    ui.label(path_mark(&d.model_dir, true));
                });
                // TStar SettingsDialog `m_lblModelsStatus`: the sentinel of the AI4 archive
                // tells whether the models are installed in the effective directory.
                {
                    let effective = if d.model_dir.trim().is_empty() {
                        astrot_net::models::cosmic_clarity_models_dir()
                    } else {
                        std::path::PathBuf::from(d.model_dir.trim())
                    };
                    let installed = effective.join("deep_sharp_stellar_AI4.pth").is_file();
                    let status = if installed {
                        t.status_text
                    } else {
                        t.log_error
                    };
                    let status_text = if installed {
                        format!("Installed ({} sentinels found).", effective.display())
                    } else {
                        "Cosmic Clarity models are not installed yet.".to_string()
                    };
                    ui.label(RichText::new(status_text).small().color(status));
                }
                if ui.button(self.tr("Download Latest Cosmic Clarity Models")).clicked() {
                    self.pending.push(Pending::ExecLine("download_models".into()));
                }
                ui.add_space(4.0);
                // TStar SettingsDialog: ASTAP Star Database group with its own downloader.
                ui.label(RichText::new(self.tr("ASTAP Star Database")).strong().color(t.title_text));
                {
                    let installed = !d.astap_database.trim().is_empty() && std::path::Path::new(d.astap_database.trim()).is_dir();
                    let status_text = if installed { "ASTAP database folder set." } else { "No manual ASTAP database folder set; the bundled binary uses its own copy." };
                    ui.label(RichText::new(status_text).small().color(if installed { t.status_text } else { t.log_error }));
                }
                if ui.button(self.tr("Download ASTAP D50 Star Database")).clicked() {
                    self.pending.push(Pending::ExecLine("download_astap".into()));
                }
                ui.add_space(4.0);
                // `rcastro.py`: executable, engine, per-product license panels and the
                // management buttons of the TL dialog, here instead of in the tabbed window.
                ui.label(RichText::new("External Tools").strong().color(t.title_text));
                egui::Grid::new(("settings.rcastro", id)).num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
                    ui.label("RC-Astro Executable:");
                    ui.horizontal(|ui| {
                        ui.add_sized([170.0, 18.0], egui::TextEdit::singleline(&mut d.rcastro_exe));
                        ui.label(path_mark(&d.rcastro_exe, false));
                    });
                    ui.end_row();
                    ui.label("Compute Device:");
                    egui::ComboBox::from_id_salt(("settings.rcengine", id)).selected_text(d.rcastro_engine.clone()).show_ui(ui, |ui| {
                        for v in ["auto", "gpu", "cpu", "gpu0", "gpu1"] {
                            ui.selectable_label(d.rcastro_engine == v, v).clicked().then(|| d.rcastro_engine = v.to_string());
                        }
                    });
                    ui.end_row();
                    for (product, label) in [("bxt", "BlurXTerminator"), ("sxt", "StarXTerminator"), ("nxt", "NoiseXTerminator")] {
                        ui.label(format!("{label} email/key:"));
                        ui.horizontal(|ui| {
                            let (email, key) = match product {
                                "bxt" => (&mut d.rcastro_bxt_email, &mut d.rcastro_bxt_key),
                                "sxt" => (&mut d.rcastro_sxt_email, &mut d.rcastro_sxt_key),
                                _ => (&mut d.rcastro_nxt_email, &mut d.rcastro_nxt_key),
                            };
                            ui.add_sized([120.0, 18.0], egui::TextEdit::singleline(email).hint_text("license@example.com"));
                            ui.add_sized([120.0, 18.0], egui::TextEdit::singleline(key).password(true).hint_text("XXXX-XXXX-XXXX-XXXX"));
                        });
                        ui.end_row();
                    }
                });
                ui.horizontal(|ui| {
                    for (product, label) in [("bxt", "BlurXTerminator"), ("sxt", "StarXTerminator"), ("nxt", "NoiseXTerminator")] {
                        if ui.button(format!("Activate {label}")).clicked() {
                            let (email, key) = match product {
                                "bxt" => (d.rcastro_bxt_email.trim().to_string(), d.rcastro_bxt_key.trim().to_string()),
                                "sxt" => (d.rcastro_sxt_email.trim().to_string(), d.rcastro_sxt_key.trim().to_string()),
                                _ => (d.rcastro_nxt_email.trim().to_string(), d.rcastro_nxt_key.trim().to_string()),
                            };
                            if email.is_empty() || key.is_empty() {
                                self.session.log(LogLevel::Warning, format!("Enter the {label} email and license key first, then Apply the settings (OK) so the engine can see them."));
                            } else if d.rcastro_exe.trim().is_empty() {
                                self.session.log(LogLevel::Warning, "Set the RC-Astro executable path first.".to_string());
                            } else {
                                // Make the fresh draft values visible to the engine right now
                                // (the same writes OK performs), then run the activation.
                                self.session.engine.prefs.insert("rcastro.exe_path".into(), d.rcastro_exe.trim().to_string());
                                self.pending.push(Pending::ExecLine(format!("rcastro -email={email} -key={key} -product={product}")));
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    for (product, label) in [("bxt", "BlurXTerminator"), ("sxt", "StarXTerminator"), ("nxt", "NoiseXTerminator")] {
                        if ui.button(format!("Check {label} Status")).clicked() {
                            self.session.engine.prefs.insert("rcastro.exe_path".into(), d.rcastro_exe.trim().to_string());
                            self.pending.push(Pending::ExecLine(format!("rcastro -status -product={product}")));
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Download All Models").clicked() {
                        self.session.engine.prefs.insert("rcastro.exe_path".into(), d.rcastro_exe.trim().to_string());
                        self.pending.push(Pending::ExecLine("rcastro -download_models".into()));
                    }
                    if ui.button("Upgrade RC-Astro CLI").clicked() {
                        self.session.engine.prefs.insert("rcastro.exe_path".into(), d.rcastro_exe.trim().to_string());
                        self.pending.push(Pending::ExecLine("rcastro -upgrade".into()));
                    }
                    if ui.button("List Devices").clicked() {
                        self.session.engine.prefs.insert("rcastro.exe_path".into(), d.rcastro_exe.trim().to_string());
                        self.pending.push(Pending::ExecLine("rcastro -list_devices".into()));
                    }
                    if ui.button("Probe Version").clicked() {
                        self.session.engine.prefs.insert("rcastro.exe_path".into(), d.rcastro_exe.trim().to_string());
                        self.pending.push(Pending::ExecLine("rcastro -probe".into()));
                    }
                });
                // TStar RARDialog \"Download Latest Model (GitHub)\": the aberration model. The
                // RAR tool dialog of the reference carries this button; here it lives with the
                // other model managers.
                if ui.button("Download Latest Aberration Model (GitHub)").clicked() {
                    self.pending.push(Pending::ExecLine("download_rar".into()));
                }
                ui.add_space(4.0);
                ui.label(RichText::new(self.tr("Engine")).strong().color(t.title_text));
                egui::Grid::new(("settings.engine", id)).num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
                    ui.label(self.tr("Worker threads (0 = all cores):"));
                    ui.add(egui::DragValue::new(&mut d.threads).range(0..=256));
                    ui.end_row();
                    ui.label(self.tr("FITS extension:"));
                    ui.add_sized([60.0, 18.0], egui::TextEdit::singleline(&mut d.fits_ext));
                    ui.end_row();
                    ui.label(self.tr("Save sample format:"));
                    egui::ComboBox::from_id_salt(("settings.savebits", id))
                        .selected_text(match d.save_format {
                            crate::settings::SaveBits::Bits16 => self.tr("16-bit"),
                            crate::settings::SaveBits::Bits32F => self.tr("32-bit float"),
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_label(d.save_format == crate::settings::SaveBits::Bits16, self.tr("16-bit"))
                                .clicked()
                                .then(|| d.save_format = crate::settings::SaveBits::Bits16);
                            ui.selectable_label(d.save_format == crate::settings::SaveBits::Bits32F, self.tr("32-bit float"))
                                .clicked()
                                .then(|| d.save_format = crate::settings::SaveBits::Bits32F);
                        });
                    ui.end_row();
                    ui.label(self.tr("Swap directory (empty = off):"));
                    ui.horizontal(|ui| {
                        ui.add_sized([140.0, 18.0], egui::TextEdit::singleline(&mut d.swap_dir));
                        ui.label(path_mark(&d.swap_dir, true));
                    });
                    ui.end_row();
                    ui.label(self.tr("Extra scripts directory:"));
                    ui.horizontal(|ui| {
                        ui.add_sized([140.0, 18.0], egui::TextEdit::singleline(&mut d.scripts_dir));
                        ui.label(path_mark(&d.scripts_dir, true));
                    });
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.label(RichText::new(self.tr("Stacking defaults")).strong().color(t.title_text));
                egui::Grid::new(("settings.stacking", id)).num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
                    ui.label(self.tr("Rejection:"));
                    egui::ComboBox::from_id_salt(("settings.rej", id)).selected_text(d.stack_rejection.clone()).show_ui(ui, |ui| {
                        for v in ["sigma", "winsorized", "mad", "percentile", "none"] {
                            ui.selectable_label(d.stack_rejection == v, v).clicked().then(|| d.stack_rejection = v.to_string());
                        }
                    });
                    ui.end_row();
                    ui.label(self.tr("Normalisation:"));
                    egui::ComboBox::from_id_salt(("settings.norm", id)).selected_text(d.stack_norm.clone()).show_ui(ui, |ui| {
                        for v in ["additive", "additive+scaling", "multiplicative", "multiplicative+scaling", "none"] {
                            ui.selectable_label(d.stack_norm == v, v).clicked().then(|| d.stack_norm = v.to_string());
                        }
                    });
                    ui.end_row();
                    ui.label(self.tr("Drizzle scale:"));
                    ui.add(egui::DragValue::new(&mut d.drizzle_scale).range(0.5..=4.0).speed(0.1));
                    ui.end_row();
                    ui.label(self.tr("Stack % best frames:"));
                    ui.add(egui::DragValue::new(&mut d.planet_stack_percent).range(1..=100));
                    ui.end_row();
                });
            });
        });

        if check_now {
            // The check runs now, with the draft the user is looking at; the window opens beside
            // the Settings dialog, which stays as it is until OK or Cancel.
            self.start_update_check(true);
            if !self.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Update)) {
                self.state.add_window("Update Available", WindowKind::Update, [520.0, 430.0]);
            }
        }
        if ok_clicked {
            self.pending.push(crate::app::Pending::ApplySettings { id, draft: Box::new(d.clone()) });
        }
        if cancel_clicked {
            self.pending.push(Pending::CloseWindow(id));
        }

        if let Some(w) = self.state.window_mut(id) {
            if let WindowKind::Settings { draft } = &mut w.kind {
                **draft = d;
            }
        }
    }

    /// Open the Settings window (menu/action and the toolbar button both land here): one
    /// dialog per session, pre-filled with the live settings.
    /// dialog per session, pre-filled with the live settings.
    pub(crate) fn open_settings_window(&mut self) -> u64 {
        if let Some(existing) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Settings { .. })).map(|w| w.id) {
            self.state.activate(existing);
            return existing;
        }
        let id =
            self.state.add_window(self.tr("Settings"), WindowKind::Settings { draft: Box::new(self.settings.clone()) }, [980.0, 620.0]);
        self.state.activate(id);
        id
    }

    /// Apply a confirmed settings draft to TStar, the engine and the session store
    /// (TStar `SettingsDialog::saveSettings` writes QSettings on OK; every change works without
    /// a restart here).
    pub(crate) fn apply_settings(&mut self, id: u64, draft: crate::settings::AppSettings) {
        let old_default_stretch = self.settings.default_stretch;
        self.settings = draft;
        self.settings.apply_to_engine(&mut self.session.engine);
        self.splash_enabled = self.settings.show_welcome;
        if self.settings.default_stretch != old_default_stretch {
            // The new default wins again over a hand-picked display mode for future opens.
            self.state.display_mode_touched = false;
            self.session.log(
                LogLevel::Info,
                format!(
                    "Default display stretch changed to {:?}: it applies to documents opened from now on.",
                    self.settings.default_stretch
                ),
            );
        }
        if self.settings_persist {
            match self.settings.save() {
                Ok(path) => {
                    self.session.log(LogLevel::Success, format!("{} ({})", self.tr("Settings saved."), path.display()));
                    self.session.log(LogLevel::Info, self.tr("Restart not required: settings apply immediately.").to_string());
                }
                Err(e) => self.session.log(LogLevel::Error, format!("could not save the settings: {e}")),
            }
        } else {
            self.session.log(LogLevel::Info, format!("{} ({}).", self.tr("Settings saved."), "session only"));
        }
        self.close_window(id);
    }
}

/// Extension accepted by the built-in file browser for the given mode.
/// Mirrors TStar `MainWindow::openFile` (FITS/XISF/TIFF/PNG/JPG/RAW) and
/// `MainWindow::saveFile` filters (FITS/XISF/TIFF/PNG/JPG).
pub fn save_file_accept(mode: BrowserMode, ext: &str) -> bool {
    match mode {
        BrowserMode::Open => {
            ["fit", "fits", "fts", "xisf", "tif", "tiff", "png", "jpg", "jpeg"].contains(&ext) || astrot_io::raw::is_raw_ext(ext)
        }
        BrowserMode::Save => ["fit", "fits", "fts", "xisf", "tif", "tiff", "png", "jpg", "jpeg"].contains(&ext),
        BrowserMode::Script => ["ssf", "tss"].contains(&ext),
        BrowserMode::JsEdit | BrowserMode::JsSave => ext == "js",
        // A pick row takes any file the browser shows: the command decides what it can read.
        BrowserMode::Pick => true,
        BrowserMode::Home => false,
    }
}

/// Path validity marker of the Paths and Integrations rows: green when the path exists with the
/// expected kind (file or directory), gray "none" when empty, red when the type is wrong.
pub(crate) fn path_mark(value: &str, want_dir: bool) -> RichText {
    let t = PALETTE;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return RichText::new("none").small().color(t.status_text);
    }
    let p = std::path::Path::new(trimmed);
    let ok = if want_dir { p.is_dir() } else { p.is_file() };
    if ok { RichText::new("ok").small().color(t.log_success) } else { RichText::new("missing").small().color(t.log_error) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A text field over a list parameter is split before the command runs: the frames of a
    /// mosaic become a list of files, the control points of a curve a list of numbers.
    #[test]
    fn list_text_fields_are_split_into_the_canonical_list() {
        let engine = astrot_engine::Engine::new();
        let mosaic = engine.find("mosaicmaster").expect("the mosaic command").params;
        let base = engine.dialog_defaults("mosaicmaster");
        let values = json!({ "files": "a.fit, b.fit\nc.fit", "out": "m.fit" });
        let normalized = normalize_lists(mosaic, base.as_ref(), values);
        assert_eq!(normalized["files"], json!(["a.fit", "b.fit", "c.fit"]));

        let curves = engine.find("curves").expect("the curves command").params;
        let base = engine.dialog_defaults("curves");
        let values = json!({ "points": "0,0 0.5,0.6; 1,1", "channels": "rgb" });
        let normalized = normalize_lists(curves, base.as_ref(), values);
        assert_eq!(normalized["points"], json!([0.0, 0.0, 0.5, 0.6, 1.0, 1.0]));
        // A text that is not a number list is left for the command to report.
        let values = json!({ "points": "0,0,nope", "channels": "rgb" });
        let normalized = normalize_lists(curves, base.as_ref(), values);
        assert_eq!(normalized["points"], "0,0,nope");
        // The curves of the raw editor are pairs of numbers in one text field.
        let raw = engine.find("raw_editor").expect("the raw editor").params;
        let base = engine.dialog_defaults("raw_editor");
        let values = json!({ "luma_curve": "0,0,128,140,255,255" });
        let normalized = normalize_lists(raw, base.as_ref(), values);
        assert_eq!(normalized["luma_curve"], json!([{ "x": 0.0, "y": 0.0 }, { "x": 128.0, "y": 140.0 }, { "x": 255.0, "y": 255.0 }]));
        // Text over a string keeps the string.
        let values = json!({ "points": "0,0,1,1", "channels": "r" });
        let normalized = normalize_lists(curves, base.as_ref(), values);
        assert_eq!(normalized["channels"], "r");
    }

    #[test]
    fn overlay_writes_every_param_default() {
        let e = astrot_engine::Engine::new();
        for c in ["asinh", "ghs", "stat_stretch", "mtf", "scnr", "binxy", "resample", "crop", "pm", "perfect_palette"] {
            let spec = e.find(c).map(|s| s.params).unwrap_or(&[]);
            let base = e.dialog_defaults(c).unwrap_or(Value::Null);
            let v = overlay_defaults(spec, base);
            for p in spec {
                assert!(v.get(p.key).is_some(), "{c}.{} missing", p.key);
            }
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn bilateral_tolerance_is_editable_only_in_bilateral_mode() {
        let e = astrot_engine::Engine::new();
        let spec = e.find("freqsep").unwrap();
        let tolerance = spec.params.iter().find(|p| p.key == "tolerance").unwrap();
        let radius = spec.params.iter().find(|p| p.key == "radius").unwrap();
        let mut values = overlay_defaults(spec.params, e.dialog_defaults("freqsep").unwrap_or(Value::Null));
        assert_eq!(values["method"], "gaussian");
        assert!(!param_enabled("freqsep", tolerance.key, &values));
        assert!(param_enabled("freqsep", radius.key, &values));
        values["method"] = json!("bilateral");
        assert!(param_enabled("freqsep", tolerance.key, &values));
    }

    /// The rows of the background extraction window belong to one model at a time, and the
    /// window starts from the canonical parameters of the command line.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn the_background_rows_follow_the_chosen_model() {
        let e = astrot_engine::Engine::new();
        let spec = e.find("subsky").unwrap();
        let mut values = overlay_defaults(spec.params, e.dialog_defaults("subsky").unwrap_or(Value::Null));
        assert_eq!(values["method"], "poly");
        assert_eq!(values["degree"], 3);
        assert!(param_enabled("subsky", "degree", &values));
        assert!(!param_enabled("subsky", "smooth", &values), "the spline smoothness is not a polynomial option");
        assert!(!param_enabled("subsky", "scale", &values), "the automatic model is off");
        values["method"] = json!("rbf");
        assert!(param_enabled("subsky", "smooth", &values));
        assert!(param_enabled("subsky", "samples", &values));
        assert!(param_enabled("subsky", "existing", &values));
        values["method"] = json!("auto");
        assert!(!param_enabled("subsky", "degree", &values));
        assert!(param_enabled("subsky", "scale", &values));
        assert!(param_enabled("subsky", "mode", &values));
        // The canonical window values can be applied as they are once the window takes over from
        // the command line (it drops the words at the first change): the structured fields then
        // build the words of the command.
        if let Some(map) = values.as_object_mut() {
            map.remove("words");
        }
        let mut engine = astrot_engine::Engine::new();
        let mut frame = astrot_core::Image::filled(160, 120, 1, 0.2).expect("the frame");
        for y in 0..120 {
            for x in 0..160 {
                frame.set(x, y, 0, 0.2 + 0.0008 * (x + y) as f32);
            }
        }
        engine.image = Some(frame);
        let out = engine.exec_json("subsky", &values).expect("the auto form of the window runs");
        assert_eq!(out.data.as_ref().and_then(|d| d.get("method")).and_then(Value::as_str), Some("auto"));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn ghs_dialog_exposes_tstar_modes_color_methods_clip_default_and_channel_invariant() {
        let engine = astrot_engine::Engine::new();
        let spec = engine.find("ghs").unwrap();
        let values = overlay_defaults(spec.params, engine.dialog_defaults("ghs").unwrap_or(Value::Null));
        assert_eq!(values["clip"], "Clip");
        for key in ["channel_red", "channel_green", "channel_blue"] {
            assert_eq!(values[key], true);
        }
        let mode = spec.params.iter().find(|param| param.key == "stretch").unwrap();
        let mode_options = match mode.kind {
            ParamKind::Choice { options, .. } => options,
            _ => &[],
        };
        assert_eq!(mode_options.iter().map(|(value, _)| *value).collect::<Vec<_>>(), ["PayneNormal", "PayneInverse", "Asinh", "InvAsinh"]);
        let colour = spec.params.iter().find(|param| param.key == "colour").unwrap();
        let colour_options = match colour.kind {
            ParamKind::Choice { options, .. } => options,
            _ => &[],
        };
        assert!(colour_options.iter().any(|(value, _)| *value == "Saturation"));
        let bp = spec.params.iter().find(|param| param.key == "bp").unwrap();
        let bp_max = match bp.kind {
            ParamKind::Float { max, .. } => Some(max),
            _ => None,
        };
        assert_eq!(bp_max, Some(0.3));
        assert!(param_enabled("ghs", "channel_red", &values));
        let mut one_channel = values;
        one_channel["channel_green"] = json!(false);
        one_channel["channel_blue"] = json!(false);
        assert!(!param_enabled("ghs", "channel_red", &one_channel));
        assert!(param_enabled("ghs", "channel_green", &one_channel), "a disabled channel remains re-enableable");
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn detected_label_shows_the_pattern_of_the_header() {
        // TStar DebayerDialog: "Detected: (no image)" without a target, "Detected: (unknown)"
        // when no header keyword holds a pattern, "Detected: GRBG" otherwise.
        assert_eq!(info_text(InfoSource::BayerPattern, None), "(no image)");
        let mut img = astrot_core::Image::new(4, 4, 1).unwrap();
        assert_eq!(info_text(InfoSource::BayerPattern, Some(&img)), "(unknown)");
        img.meta.set("BAYERPAT", astrot_core::CardValue::Str("GRBG".into()), "");
        assert_eq!(info_text(InfoSource::BayerPattern, Some(&img)), "GRBG");
        let xtrans = "GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG";
        img.meta.set("BAYERPAT", astrot_core::CardValue::Str(xtrans.into()), "");
        assert_eq!(info_text(InfoSource::BayerPattern, Some(&img)), xtrans);
        // The label is not a command parameter: the dialog values keep the real keys only.
        let e = astrot_engine::Engine::new();
        let spec = e.find("debayer").unwrap();
        let v = overlay_defaults(spec.params, e.dialog_defaults("debayer").unwrap_or(Value::Null));
        assert_eq!(v, e.dialog_defaults("debayer").unwrap_or(Value::Null));
        assert_eq!(v["method"], "edge", "the dialog opens Debayer on its Edge-aware method");
        let method = spec.params.iter().find(|p| p.key == "method").unwrap();
        let options = match method.kind {
            ParamKind::Choice { options, default } => {
                assert_eq!(default, "edge");
                options
            }
            _ => &[],
        };
        assert_eq!(options, &[("edge", "Edge-aware"), ("bilinear", "Bilinear")]);
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn views_resolve_to_files_and_open_a_new_document() {
        let mut s = crate::session::Session::new();
        let mk = |v: f32| {
            let mut i = astrot_core::Image::new(8, 6, 1).unwrap();
            i.map_inplace(|_| v);
            i
        };
        let (ha, oiii) = (s.add_image("Ha", mk(0.3), None), s.add_image("OIII", mk(0.2), None));
        let base = s.engine.dialog_defaults("perfect_palette").unwrap();
        let spec = s.engine.find("perfect_palette").unwrap();
        let mut values = overlay_defaults(spec.params, base);
        assert!(values["ha"].is_null() && values["sii"].is_null());
        values["ha"] = json!(ha);
        values["oiii"] = json!(oiii);
        values["stretch"] = json!(false);
        // What resolve_views does for each selected view.
        for (key, id) in [("ha", ha), ("oiii", oiii)] {
            let d = s.doc(id).unwrap();
            let path = std::env::temp_dir().join(format!("astrot-test-view{}-{}.fit", id, std::process::id()));
            let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
            astrot_io::save(&path, &d.image, &opts).unwrap();
            values[key] = json!(path.to_string_lossy());
        }
        let (doc, _) = s.apply_new_view(None, "perfect_palette", &values, "Perfect Palette").unwrap();
        let out = &s.doc(doc).unwrap().image;
        assert_eq!(out.channels(), 3);
        // SHO without SII: R = SII = Ha copy, G = Ha, B = OIII.
        assert_eq!(out.plane(0).unwrap()[0], 0.3);
        assert_eq!(out.plane(1).unwrap()[0], 0.3);
        assert_eq!(out.plane(2).unwrap()[0], 0.2);
        assert!(new_view_command("perfect_palette"));
    }
}
