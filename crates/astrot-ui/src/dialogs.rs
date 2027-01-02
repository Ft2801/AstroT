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

use astrot_engine::{InfoSource, Param, ParamKind, Program, ProgramPath};
use egui::{Color32, Layout, RichText, Vec2};
use serde_json::{Value, json};

use crate::app::{AstroTApp, Pending};
use crate::mdi::previewable;
use crate::qt::QuietScroll;
use crate::seqtools::{columns_for, field, labels_width};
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

/// The text fields that stand for a list are split into it by the engine (see
/// [`astrot_engine::normalize_lists`]); the windows call it before showing a preview too.
pub use astrot_engine::normalize_lists;

/// The FX window on another effect: its rows take the start values of that effect.
pub(crate) fn take_effect_defaults(engine: &astrot_engine::Engine, values: &mut Value) {
    let effect = values.get("effect").and_then(Value::as_str).unwrap_or("orton_glow").to_string();
    let Some(spec) = engine.commands().iter().find(|s| s.name == "fx") else { return };
    if let (Ok(Value::Object(start)), Some(map)) = ((spec.parse)(&[format!("-effect={effect}")]), values.as_object_mut()) {
        map.extend(start.into_iter().filter(|(key, _)| fx_rows(&effect).contains(&key.as_str())));
    }
}

/// The rows a window shows: the rows of the other mode of a window with two modes are left out
/// (the window then fits its height to the rows it shows).
pub(crate) fn param_visible(command: &str, key: &str, values: &Value) -> bool {
    // FX: the rows of the effect picked, and the blending of the effects that blend a layer.
    if command == "fx" {
        let effect = values.get("effect").and_then(Value::as_str).unwrap_or("orton_glow");
        return fx_rows(effect).contains(&key) || matches!(key, "effect");
    }
    // Linear Fit: the rows of the fit picked.
    if command == "linear_fit" {
        let method = values.get("method").and_then(Value::as_str).unwrap_or("channels");
        return match key {
            "channel" => method == "channels",
            "reference" => method != "channels",
            "low" | "high" => method == "line",
            "rescale" => method != "line",
            _ => true,
        };
    }
    let text = |k: &str| values.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let on = |k: &str| values.get(k).and_then(Value::as_bool).unwrap_or(false);
    match (command, key) {
        // Threshold: the levels of the side it touches.
        ("thresh", "hi") => return text("mode") != "ClipLow",
        ("thresh", "lo") => return text("mode") != "ClipHigh",
        // White balance: the gains by hand, the detection of the stars, the matrix.
        ("whitebalance", "r" | "g" | "b") => return text("mode") == "manual",
        ("whitebalance", "threshold") => return text("mode") == "star" && !on("auto_sigma"),
        ("whitebalance", "auto_sigma" | "color_matrix") => return text("mode") == "star",
        ("whitebalance", "strength") => return text("mode") == "star" && on("color_matrix"),
        // The plot of a file of columns, or a profile of the image.
        ("plot", "series") => return text("dat").is_empty(),
        ("plot", "x") => return !text("dat").is_empty(),
        // Planet Projection: the rows of the kind of planet picked.
        ("planetproj", key) => {
            let of = |k: &str| values.get(k).and_then(Value::as_i64).unwrap_or(0);
            let (kind, stars) = (of("kind"), on("starfield"));
            let galaxy = kind == 3 || of("mode") == 5;
            return match key {
                "rings" => kind == 1,
                "ring_pa" | "ring_tilt" => galaxy || (kind == 1 && on("rings")),
                "ring_outer" | "ring_inner" => kind == 1 && on("rings"),
                "ps_gamma" | "ps_blur" | "ps_invert" => kind == 2,
                "density" | "seed" | "bg_depth" => stars,
                _ => true,
            };
        }
        _ => {}
    }
    // RCAstro: the product is picked with the three tabs at the top, and each tab shows the rows
    // of its product only.
    if command == "rcastro" {
        let product = values.get("product").and_then(Value::as_str).unwrap_or("bxt");
        return match key {
            "product" => false,
            "ml_version" => product != "sxt",
            "correct_only" | "sharpen_stars" | "adjust_star_halos" | "auto_nsr" | "nonstellar_psf" | "sharpen_nonstellar" | "lp" => {
                product == "bxt"
            }
            "stars" | "unscreen" | "overlap" => product == "sxt",
            "mode"
            | "denoise"
            | "denoise_intensity"
            | "denoise_color"
            | "high_freq"
            | "low_freq"
            | "intensity_high_freq"
            | "intensity_low_freq"
            | "color_high_freq"
            | "color_low_freq"
            | "frequency_scale"
            | "iterations" => product == "nxt",
            _ => true,
        };
    }
    true
}

pub(crate) fn param_enabled(command: &str, key: &str, values: &Value) -> bool {
    // The engine `GhsDialogPro._update_slider_visibility`: the dialog shows the rows of the active
    // function only. The universal stretch has alpha and beta, the Cranfield stretch has D, b
    // and its own protection points (LP, HP, BP), the four pivot-aware functions share the
    // strength, and the power of inverted pixels takes the strength alone; gamma, the symmetry
    // point and the channel are common to all six.
    // The engine `rcastro.py`: the panels of the inactive product tabs are disabled, with the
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
    // The target is given either by where the telescope points or by its coordinates.
    if command == "field_rotation" {
        let coordinates = values.get("mode").and_then(Value::as_str) == Some("radec");
        return match key {
            "az" | "alt" => !coordinates,
            "ra" | "dec" | "lon" | "date" => coordinates,
            _ => true,
        };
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

/// The reference window title of a command's tool window.
pub fn tool_title(command: &str) -> String {
    if let Some(l) = crate::tstar_dialogs::layout_for(command) {
        return l.title.to_string();
    }
    match command {
        "rcastro" => "RCAstro Tools",
        "rgbalign" => "Align Channels",
        // RawEditorDialog.cpp: DialogBase(parent, "RawEditor (Light and Color)", 1200, 750).
        "raw_editor" => "RawEditor (Light and Color)",
        "apply_mask" => "Apply Mask",
        // MaskGenerationDialog's title is "Mask Generation" (its menu entry is "Create Mask...").
        "create_mask" => "Mask Generation",
        "newproject" => "New Project",
        "open_project" => "Open Project",
        "asinh" => "ArcSinh Stretch",
        "mtf" => "Histogram Transformation",
        "ghs" => "GHS (Generalized Hyperbolic)",
        "scnr" => "SCNR (Remove Green)",
        "binxy" => "Binning",
        "resample" => "Upscale",
        "crop" => "Crop / Rotate",
        "crop_rotate" => "Rotate & Crop Tool",
        "magenta_correction" => "Magenta Correction",
        "saturation" => "Color Saturation",
        "temperature_tint" => "Temperature & Tint",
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
        "supernova_scan" => "Supernova Hunter",
        "pcc_distribution" => "PCC Distribution",
        "plot" => "Intensity Plot",
        // RegistrationDialog.cpp: DialogBase(this, "Registration (Star Alignment)").
        "register" => "Registration (Star Alignment)",
        "recombine_luminance" => "Recombine Luminance",
        "blend" => "Image Blending",
        "nb_normalization" => "Narrowband Normalization",
        "nb_rgb_stars" => "NB \u{2192} RGB Stars",
        "debayer" => "Debayer",
        // A tool without a title of its own is named as its menu entry is.
        other => crate::menus::MENU
            .iter()
            .find(|m| matches!(&m.action, crate::menus::Action::Tool(c) if *c == other))
            .map_or(other, |m| m.path.rsplit('/').next().unwrap_or(m.path).trim_end_matches("...")),
    }
    .to_string()
}

pub use crate::session::ai_result_suffix;

/// Tools whose result opens in a new view (the reference "Apply to New View").
/// The text of an error as a tool window shows it: the engine names the parameter or the
/// command it refused (`invalid parameter \`x\`: `, `operation \`x\` is not supported for this
/// image: `), which the console and the scripts keep; a dialog shows the reason alone.
pub(crate) fn plain_error(text: &str) -> String {
    let mut out = text.to_string();
    for (head, tail) in [("invalid parameter `", "`: "), ("operation `", "` is not supported for this image: ")] {
        while let Some(start) = out.find(head) {
            let Some(len) = out[start + head.len()..].find(tail) else { break };
            out.replace_range(start..start + head.len() + len + tail.len(), "");
        }
    }
    out.trim().to_string()
}

/// The rows of each effect of FX.
fn fx_rows(effect: &str) -> &'static [&'static str] {
    match effect {
        "soft_focus" => &["opacity", "blur_radius", "blend_mode"],
        "bloom" => &["opacity", "threshold", "blur_radius", "brightness", "luma_recovery", "blend_mode"],
        "vignette" => &["amount", "radius", "softness"],
        "split_tone" => &["shadow_hue", "highlight_hue", "balance", "strength"],
        "film_grain" => &["intensity", "size", "mono"],
        _ => &["opacity", "blur_radius", "glow_brightness", "highlight_protect", "luma_recovery", "blend_mode"],
    }
}

/// The windows whose group boxes stand in two columns: those with a preview, but FX, whose
/// short boxes read better in one.
fn two_columns(command: &str) -> bool {
    (previewable(command) && command != "fx") || command == "nb_integration"
}

/// The channels a tool works on, when it works on one kind of image only: 3 for the colour
/// tools, 1 for the monochrome ones (the engine refuses the other kind).
pub(crate) fn required_channels(command: &str) -> Option<usize> {
    match command {
        "background_neutralization"
        | "scnr"
        | "whitebalance"
        | "recombine_luminance"
        | "nbextract"
        | "nb_integration"
        | "swap_rb"
        | "planetproj" => Some(3),
        "isophote" | "debayer" | "mono_to_rgb" => Some(1),
        _ => None,
    }
}

pub fn new_view_command(command: &str) -> bool {
    matches!(command, "perfectpalette" | "nb_rgb_stars" | "star_recomposition" | "blend" | "wcs_mosaic_builder")
}

/// The types of Create Mask: label and key.
const MASK_TYPES: [(&str, &str); 13] = [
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

/// Initial tool window size (`sub->resize(...)` values where the reference sets one).
/// Whether the crop rectangle of the Rotate & Crop dialog has an area.
fn crop_drawn(values: &Value) -> bool {
    let n = |k: &str| values.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    (n("crop_w") > 0.0 && n("crop_h") > 0.0) || (n("width") > 0.0 && n("height") > 0.0)
}

/// The middle of the crop rectangle is not on an image of this size: nothing of it would be left.
fn crop_outside(values: &Value, [w, h]: [usize; 2]) -> bool {
    let n = |k: &str| values.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let (x, y) = if n("crop_w") > 0.0 && n("crop_h") > 0.0 {
        (n("cx"), n("cy"))
    } else {
        (n("left") + n("width") / 2.0, n("top") + n("height") / 2.0)
    };
    !(0.0..w as f64).contains(&x) || !(0.0..h as f64).contains(&y)
}

/// The Rotate & Crop dialog after a crop: the angle back to 0 and no box on the image, ready for
/// the next one.
fn clear_crop(values: &mut Value) {
    for key in ["left", "top", "width", "height", "angle", "cx", "cy", "crop_w", "crop_h"] {
        values[key] = json!(0);
    }
}

pub fn tool_size(command: &str, n_params: usize) -> [f32; 2] {
    if let Some(l) = crate::tstar_dialogs::layout_for(command) {
        return l.size;
    }
    match command {
        "ghs" => [450.0, 650.0],
        // The reference sub-window sizes: the explicit `sub->resize` of MainWindow, or the DialogBase
        // size plus the 6 x 36 px of the sub-window chrome (`setupToolSubwindow`).
        "asinh" => [420.0, 300.0],
        "scnr" => [356.0, 196.0],
        "binning" => [206.0, 116.0],
        "resample" => [306.0, 156.0],
        // DialogBase sizes (MagentaCorrection 380x180, Saturation 500x250, TemperatureTint
        // 420x120) plus the title bar and the Apply row; Extract Luminance sub->resize(400, 350).
        "magenta_correction" => [386.0, 216.0],
        "saturation" => [500.0, 330.0],
        "temperature_tint" => [420.0, 220.0],
        "extract_luminance" => [400.0, 350.0],
        "star_stretch" => [456.0, 236.0],
        // CBEDialog.cpp: minimum width 380, four form rows and the Apply row.
        "cbe" => [420.0, 300.0],
        "hips_fetch" => [460.0, 180.0],
        // the label of the JSON file row is long in every language, then its Browse button
        "jsonmetadata" => [640.0, 230.0],
        // One column under the three product tabs; the Italian and German rows are the longest.
        "rcastro" => [620.0, 760.0],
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
        "recombine_luminance" => [450.0, 200.0],
        // the canvas and its row of buttons
        "dynpsf" => [720.0, 700.0],
        // The point toolbar (Start, End, Mid, Undo, Clear All, Zoom In, Zoom Out, Fit) on one row.
        "linear_defect" => [940.0, 720.0],
        "veralux_hms" => [470.0, 490.0],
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
        // The group boxes take the room of their frames and titles.
        _ if PARAM_GROUPS.iter().any(|(c, _)| *c == command) => {
            [if two_columns(command) { 880.0 } else { 560.0 }, grouped_window_height(command)]
        }
        _ => [420.0, (150.0 + 46.0 * n_params as f32).min(700.0)],
    }
}

fn num(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Text of a read-only row ([`ParamKind::Info`]) for the target image, or the placeholder the reference
/// shows when there is no image ("Detected: (no image)") or no pattern ("Detected: (unknown)").
fn info_text(source: InfoSource, image: Option<&astrot_core::Image>) -> String {
    match (source, image) {
        (InfoSource::BayerPattern, None) => "(no image)".to_string(),
        (InfoSource::BayerPattern, Some(img)) => astrot_engine::detect_pattern_from_header(img).unwrap_or_else(|| "(unknown)".to_string()),
    }
}

/// One parameter row. Returns true when the value changed. `docs` lists the open images
/// (id, title) for view selectors; `infos` carries the text of the read-only rows.
impl AstroTApp {
    /// The histogram of a document, [`crate::histplot::BINS`] bins per channel over the whole
    /// frame, kept until the pixels change.
    /// What the GHS panel of window `id` draws for `doc`, brought up to date with the values.
    pub(crate) fn ghs_panel(&mut self, id: u64, doc: u64, values: &Value) -> Option<crate::ghsdialog::PanelData> {
        let revision = self.session.doc(doc)?.revision;
        let frame = self.frame_arc(doc)?;
        let (settled, wake) = (!self.slider_drag, self.repaint.clone());
        Some(self.ghs_panels.entry(id).or_default().refresh(doc, revision, &frame, values, settled, wake).clone())
    }

    pub(crate) fn histogram_of(&mut self, doc: u64) -> Option<std::sync::Arc<Vec<Vec<f32>>>> {
        let revision = self.session.doc(doc)?.revision;
        let current = |c: &Option<(u64, u64, crate::app::Histogram)>| c.as_ref().is_some_and(|(cd, rev, _)| *cd == doc && *rev == revision);
        if current(&self.hist_cache) {
            return self.hist_cache.as_ref().map(|c| c.2.clone());
        }
        // counted on a thread of its own; the previous histogram stays meanwhile
        match &self.hist_pending {
            Some((d, r, rx)) if *d == doc && *r == revision => {
                if let Ok(hist) = rx.try_recv() {
                    self.hist_cache = Some((doc, revision, hist.clone()));
                    self.hist_pending = None;
                    return Some(hist);
                }
            }
            _ => {
                let frame = self.frame_arc(doc)?;
                let (tx, rx) = std::sync::mpsc::channel();
                let wake = self.repaint.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(std::sync::Arc::new(crate::mdi::in_background(|| crate::histplot::counts(&frame))));
                    if let Some(ctx) = wake {
                        ctx.request_repaint();
                    }
                });
                self.hist_pending = Some((doc, revision, rx));
            }
        }
        self.hist_cache.as_ref().filter(|c| c.0 == doc).map(|c| c.2.clone())
    }

    /// The histogram of Solar Post-Processing before its tone curve: the stack after the
    /// normalisation, the deconvolution and the unsharp masks of `values`, counted on the proxy.
    pub(crate) fn solar_histogram(&mut self, doc: u64, values: &Value) -> Option<crate::app::Histogram> {
        let d = self.session.doc(doc)?;
        let mut v = if values.is_object() { values.clone() } else { json!({}) };
        if let Some(map) = v.as_object_mut() {
            for k in ["curve", "smooth", "gamma_mode", "gamma", "palette"] {
                map.remove(k);
            }
            map.insert("stage".into(), json!("masked"));
            map.insert("preset".into(), json!(""));
            map.insert("save_preset".into(), json!(""));
        }
        let key = format!("{doc}:{}:{v}", d.revision);
        if let Some((k, h)) = &self.solar_hist_cache
            && *k == key
        {
            return Some(h.clone());
        }
        let proxy = crate::mdi::proxy_image(&d.image, crate::mdi::PREVIEW_SIDE)?;
        let mut engine = astrot_engine::Engine::new();
        engine.image = Some(proxy);
        engine.exec_json("solar_process", &v).ok()?;
        let out = engine.image.take()?;
        let hist = std::sync::Arc::new(crate::histplot::counts(&out));
        self.solar_hist_cache = Some((key, hist.clone()));
        Some(hist)
    }

    /// "Load..." and "Save..." of Solar Post-Processing: a settings file read into the rows of
    /// the window, or the rows written to one. The image is not touched.
    pub(crate) fn solar_preset_file(&mut self, window: u64, key: &str, path: &str) {
        let Some(values) = self.state.window(window).and_then(|w| match &w.kind {
            WindowKind::Tool { values, .. } => Some(values.clone()),
            _ => None,
        }) else {
            return;
        };
        if key == "solar_preset_save" {
            let path = astrot_core::paths::with_default_extension(path, "xml").to_string_lossy().into_owned();
            let written = astrot_engine::solar_preset_xml(&values)
                .map_err(|e| e.to_string())
                .and_then(|xml| astrot_core::atomic::save(&path, xml).map_err(|e| e.to_string()));
            match written {
                Ok(()) => self.session.log(LogLevel::Info, format!("Settings saved to {path}")),
                Err(e) => self.session.log(LogLevel::Error, format!("Cannot save the settings to {path}: {e}")),
            }
            return;
        }
        let read = astrot_core::textfile::read(path)
            .map_err(|e| e.to_string())
            .and_then(|text| astrot_engine::solar_preset_values(&text, &values).map_err(|e| e.to_string()));
        match read {
            Ok(new) => {
                if let Some(w) = self.state.window_mut(window)
                    && let WindowKind::Tool { values, .. } = &mut w.kind
                {
                    *values = new;
                }
                self.session.log(LogLevel::Info, format!("Settings read from {path}"));
            }
            Err(e) => self.session.log(LogLevel::Error, format!("Cannot read the settings of {path}: {e}")),
        }
    }
}

impl AstroTApp {
    /// The Low / High line of a stretch window, counted on the whole frame by a worker thread:
    /// the value of the last finished count is shown while the next one runs, and a count starts
    /// again with the values of the moment once the previous one is done. Nothing is counted
    /// while a slider or a marker is dragged: the curve and the histogram follow the pointer, the
    /// count of the whole frame comes when it is released.
    pub(crate) fn full_clip_stats(&mut self, ui: &egui::Ui, id: u64, command: &str, doc: u64, values: &Value) -> Option<(f64, f64)> {
        let revision = self.session.doc(doc)?.revision;
        let mut shown = values.clone();
        if let Some(m) = shown.as_object_mut() {
            m.retain(|k, _| !k.starts_with('_') && k != "sel_rect" && k != "preview");
        }
        let key = format!("{command}:{shown}:doc={doc}:rev={revision}");
        let entry = self.clip_stats.entry(id).or_default();
        if let Some((pending_key, rx)) = entry.pending.as_ref() {
            match rx.try_recv() {
                Ok(value) => {
                    entry.key = pending_key.clone();
                    entry.value = value;
                    entry.pending = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => entry.pending = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let running = entry.pending.is_some();
        let stale = entry.key != key;
        if stale && !running && !self.slider_drag {
            let frame = self.frame_arc(doc)?;
            let spec = self.session.engine.find(command);
            let base = self.session.engine.dialog_defaults(command);
            let params = match spec {
                Some(spec) => normalize_lists(spec.params, base.as_ref(), shown.clone()),
                None => shown.clone(),
            };
            let (tx, rx) = std::sync::mpsc::channel();
            let command = command.to_string();
            std::thread::spawn(move || {
                let value = crate::mdi::in_background(|| {
                    let mut engine = astrot_engine::Engine::new();
                    engine.image = Some((*frame).clone());
                    engine.exec_json(&command, &params).ok().and_then(|_| engine.image.as_ref().map(clip_fractions))
                });
                let _ = tx.send(value);
            });
            if let Some(entry) = self.clip_stats.get_mut(&id) {
                entry.pending = Some((key.clone(), rx));
            }
        }
        if self.clip_stats.get(&id).is_some_and(|e| e.pending.is_some()) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
        }
        if self.clip_stats.get(&id).is_some_and(|e| e.key == key) {
            return self.clip_stats.get(&id).and_then(|e| e.value);
        }
        // the whole frame is not counted yet: the proxy, at once, so the line follows the slider
        if let Some((k, v)) = self.clip_stats.get(&id).and_then(|e| e.estimate.clone())
            && k == key
        {
            return v;
        }
        let proxy = self.doc_proxy(doc)?;
        let spec = self.session.engine.find(command);
        let base = self.session.engine.dialog_defaults(command);
        let params = match spec {
            Some(spec) => normalize_lists(spec.params, base.as_ref(), shown),
            None => shown,
        };
        // shares of samples: a quarter of the preview copy counts them as well
        let mut engine = astrot_engine::Engine::new();
        engine.image = Some(crate::mdi::proxy_image(&proxy, 1024)?);
        let value = engine.exec_json(command, &params).ok().and_then(|_| engine.image.as_ref().map(clip_fractions));
        if let Some(entry) = self.clip_stats.get_mut(&id) {
            entry.estimate = Some((key, value));
        }
        value
    }
}

/// The ticks of a matplotlib axis (`MaxNLocator`): steps of 1, 2, 2.5, 5 or 10 times a power of
/// ten, at most `n` + 1 of them inside `[lo, hi]`.
fn nice_ticks(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    let span = hi - lo;
    // a NaN span is no span either
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(span > 0.0) || !span.is_finite() {
        return vec![lo];
    }
    let raw = span / n as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * mag).find(|s| span / s <= n as f64).unwrap_or(10.0 * mag);
    let first = (lo / step).ceil() * step;
    let mut out = Vec::new();
    let mut k = 0.0;
    while first + k * step <= hi + step * 1e-9 {
        out.push(first + k * step);
        k += 1.0;
    }
    out
}

/// A tick label as matplotlib writes it: no trailing zeros.
fn format_tick(v: f64) -> String {
    let v = if v.abs() < 1e-12 { 0.0 } else { v };
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

/// The `QMessageBox::information` of the reference after a plate solve (`PlateSolvingDialog`), a
/// photometric (`PCCDialog`) or a spectrophotometric (`SPCCDialog`) calibration: the title and
/// the text, translated.
pub(crate) fn completion_notice(command: &str, data: Option<&Value>) -> Option<(String, String)> {
    let num = |v: &Value, i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(0.0);
    match command {
        "platesolve" => {
            Some((crate::l10n::t("Success").to_string(), crate::l10n::t("Plate solving successful.\nSolution applied.").to_string()))
        }
        "pcc" => {
            let d = data?;
            let (k, bg, off) = (d.get("k")?, d.get("background")?, d.get("offset")?);
            let mut text = crate::l10n::t(
                "Factors (K):\nR: %1\nG: %2\nB: %3\n\nBackground Ref (Detected):\nR: %4\nG: %5\nB: %6\n\nComputed Offsets:\nR: %7\nG: %8\nB: %9",
            )
            .to_string();
            // `arg(kw, 0, 'f', 6)` for the factors, `arg(.., 0, 'e', 5)` for the backgrounds and
            // the offsets
            let values: Vec<String> = (0..3)
                .map(|c| format!("{:.6}", num(k, c)))
                .chain((0..3).map(|c| astrot_core::cfmt::fmt_e_card(num(bg, c), 5)))
                .chain((0..3).map(|c| astrot_core::cfmt::fmt_e_card(num(off, c), 5)))
                .collect();
            for (i, v) in values.iter().enumerate() {
                text = text.replace(&format!("%{}", i + 1), v);
            }
            Some((crate::l10n::t("PCC Result").to_string(), text))
        }
        "spcc" => {
            let d = data?;
            let stars = d.get("stars").and_then(Value::as_u64).unwrap_or(0);
            let k = d.get("k")?;
            let g = num(k, 1);
            let (r, b) = if g != 0.0 { (num(k, 0) / g, num(k, 2) / g) } else { (num(k, 0), num(k, 2)) };
            let sigma = |key: &str| d.get(key).and_then(|f| f.get("sigma")).and_then(Value::as_f64).unwrap_or(0.0);
            // The same formula as the Results group of the window.
            let (rg, bg) = (sigma("rg"), sigma("bg"));
            let rms = ((rg * rg + bg * bg) / 2.0).sqrt();
            let model = d.get("model").and_then(Value::as_str).unwrap_or("affine");
            let text =
                crate::l10n::t("Calibration applied using %1 stars.\nModel: %2\nR scale @ x=1: %3\nB scale @ x=1: %4\nRMS residual: %5")
                    .replace("%5", &format!("{rms:.4}"))
                    .replace("%4", &format!("{b:.4}"))
                    .replace("%3", &format!("{r:.4}"))
                    .replace("%2", model)
                    .replace("%1", &stars.to_string());
            Some((crate::l10n::t("SPCC Complete").to_string(), text))
        }
        _ => None,
    }
}

/// Fractions of the samples at or under 0 and at or over 1 (the clipping line of the stretch
/// dialogs).
fn clip_fractions(img: &astrot_core::Image) -> (f64, f64) {
    let data = img.data();
    let lo = crate::parx::count(data, |v| *v <= 0.0);
    let hi = crate::parx::count(data, |v| *v >= 1.0);
    let n = data.len().max(1) as f64;
    (lo as f64 / n, hi as f64 / n)
}

/// The label of a parameter row with its colon (the labels written as the reference's already end with one).
fn form_label(label: &str) -> String {
    crate::l10n::t(&label_stem(label)).to_string()
}

/// The label of a row with its colon, in English.
pub(crate) fn label_stem(label: &str) -> String {
    format!("{}:", label.strip_suffix(':').unwrap_or(label))
}

/// The group boxes of the long tool windows: each title starts at the row of its key and runs
/// to the next one. Windows not listed keep one plain list of rows.
pub(crate) const PARAM_GROUPS: &[(&str, &[(&str, &str)])] = &[
    (
        "mpp",
        &[
            ("seqname", "Sequence"),
            ("stack_percent", "Stacking"),
            ("align", "Alignment"),
            ("min_brightness", "Alignment Points"),
            ("skip_failed_aps", "Options"),
            ("avi_bayer", "Bayer and Background"),
        ],
    ),
    (
        "register_mpp",
        &[("seqname", "Sequence"), ("align", "Alignment"), ("min_brightness", "Alignment Points"), ("fast_changing", "Options")],
    ),
    ("stack_mpp", &[("seqname", "Sequence"), ("stack_percent", "Stacking"), ("bg_fraction", "Background"), ("skip_failed_aps", "Options")]),
    (
        "planetarystacker",
        &[
            ("sequence", "Sequence"),
            ("keep", "Stacking"),
            ("ap_step", "Alignment Points"),
            ("skip_failed_aps", "Options"),
            ("derot", "Derotation"),
        ],
    ),
    ("rcastro", &[("product", "Tool"), ("correct_only", "Sharpening"), ("stars", "Stars and Tiles"), ("mode", "Denoise")]),
    ("isophote", &[("cx", "Starting Ellipse"), ("minsma", "Fitting"), ("fix_center", "Constraints"), ("model", "Output Files")]),
    ("selective_lum", &[("mode", "Selection"), ("intensity", "Adjustments"), ("luminance", "Tone")]),
    (
        "planetproj",
        &[
            ("mode", "Projection"),
            ("rings", "Rings and Galaxy"),
            ("ps_gamma", "Pseudo Surface"),
            ("pad", "Area"),
            ("starfield", "Starfield"),
        ],
    ),
    ("fx", &[("effect", "Effect"), ("blur_radius", "Parameters"), ("blend_mode", "Blending")]),
    ("nb_integration", &[("ha", "Frames"), ("ha_hue", "Hue"), ("ha_amount", "Amount"), ("ha_sat", "Saturation"), ("ha_levels", "Levels")]),
    ("field_rotation", &[("lat", "Site and Target"), ("exposure", "Exposure and Sensor")]),
    ("makepsf", &[("form", "Kernel"), ("profile", "Profile"), ("dia", "Optics"), ("sym", "Kernel Size"), ("blind_l0", "Blind Estimation")]),
    ("seqapplyreg", &[("seq", "Sequence"), ("scale", "Output"), ("filter_fwhm", "Frame Filters"), ("drizzle", "Drizzle")]),
    (
        "subsky",
        &[("method", "Model"), ("samples", "Samples"), ("scale", "Smoothing"), ("protect", "Protection"), ("downsample", "Correction")],
    ),
    ("setfindstar", &[("reset", ""), ("radius", "Detection"), ("relax", "Checks")]),
    ("seqprofile", &[("sequence", "Sequence"), ("from", "Cut"), ("savedat", "Output")]),
    ("profile", &[("from", "Cut"), ("savedat", "Output")]),
    ("seqccm", &[("m00", "Color Matrix"), ("prefix", "Output")]),
    ("astrobin_export", &[("frames_dir", "Light Frames"), ("fnumber", "Acquisition Details"), ("filters", "Filters"), ("out", "Output")]),
];

/// Where the group boxes of a two-column window pass to the right column: the cut, in the order
/// of the boxes, that leaves the two columns closest in height (a box counts its rows and the
/// room of its frame and title).
pub(crate) fn two_column_split(boxes: &[(&str, &[Param])]) -> usize {
    let weight = |rows: &[Param]| rows.len() + 2;
    let total: usize = boxes.iter().map(|(_, r)| weight(r)).sum();
    let mut left = 0;
    let mut best = (usize::MAX, 1);
    for (i, (_, rows)) in boxes.iter().enumerate().take(boxes.len().saturating_sub(1)) {
        left += weight(rows);
        let tallest = left.max(total - left);
        if tallest < best.0 {
            best = (tallest, i + 1);
        }
    }
    best.1
}

/// The height of a two-column grouped window: its taller column plus the title and button rows.
fn grouped_window_height(command: &str) -> f32 {
    let Some(spec) = astrot_engine::Engine::new().find(command).map(|s| s.params) else {
        return 600.0;
    };
    let boxes: Vec<(&str, &[Param])> = param_groups(command, spec).into_iter().filter(|(t, _)| !t.is_empty()).collect();
    let loose: usize = param_groups(command, spec).iter().filter(|(t, _)| t.is_empty()).map(|(_, r)| r.len()).sum();
    let column = |b: &[(&str, &[Param])]| b.iter().map(|(_, r)| r.len() as f32 * 30.0 + 56.0).sum::<f32>();
    // A window without a preview shows its boxes in one column (see `tool_ui`).
    let tallest = if two_columns(command) {
        let split = two_column_split(&boxes);
        column(&boxes[..split]).max(column(&boxes[split..]))
    } else {
        column(&boxes)
    };
    // FX shows the rows of one effect at a time: the window fits the effect with the most.
    let fx_most = 1 + ["orton_glow", "soft_focus", "bloom", "vignette", "split_tone", "film_grain"]
        .iter()
        .map(|e| fx_rows(e).len())
        .max()
        .unwrap_or(0);
    let tallest = if command == "fx" { 3.0 * 56.0 + fx_most as f32 * 38.0 } else { tallest };
    // The Preview box under the rows of a window that has one.
    let preview = if previewable(command) { 26.0 } else { 0.0 };
    (tallest + loose as f32 * 30.0 + 108.0 + preview).clamp(300.0, 920.0)
}

/// The rows of a tool window cut into the group boxes of [`PARAM_GROUPS`]; a window without
/// groups is one untitled run.
pub(crate) fn param_groups<'a>(command: &str, params: &'a [Param]) -> Vec<(&'static str, &'a [Param])> {
    let Some((_, starts)) = PARAM_GROUPS.iter().find(|(c, _)| *c == command) else {
        return vec![("", params)];
    };
    let mut out: Vec<(&'static str, &'a [Param])> = Vec::new();
    let mut begin = 0;
    let mut title = "";
    for (i, p) in params.iter().enumerate() {
        if let Some((_, t)) = starts.iter().find(|(k, _)| *k == p.key) {
            if i > begin {
                out.push((title, &params[begin..i]));
            }
            begin = i;
            title = t;
        }
    }
    if begin < params.len() {
        out.push((title, &params[begin..]));
    }
    out
}

/// The widest range a number shows a slider for.
const SLIDER_RANGE: f64 = crate::qt::SLIDER_RANGE;

/// The rows that hold several files, one per line or separated by commas.
fn lists_files(command: &str, p: &Param) -> bool {
    matches!(p.kind, ParamKind::Text { multiline: true, .. }) && (p.key == "files" || (command, p.key) == ("supernova_scan", "search"))
}

/// The text of a row of several lines. True when it changed.
fn text_area(command: &str, ui: &mut egui::Ui, p: &Param, values: &mut Value) -> bool {
    let mut v = values.get(p.key).and_then(Value::as_str).unwrap_or("").to_string();
    let r = ui.add(egui::TextEdit::multiline(&mut v).desired_rows(4).code_editor().desired_width(f32::INFINITY));
    let changed = r.changed();
    if let Some(tip) = crate::tooltips::for_param(command, p) {
        crate::tooltips::attach(r, &tip);
    }
    if changed {
        values[p.key] = json!(v);
    }
    changed
}

/// The rows that name channels of the image (`1,3`; empty for all of them).
fn picks_channels(command: &str, key: &str) -> bool {
    key == "channels" && matches!(command, "banding_reduction" | "linear_defect")
}

/// "Channels:" as the three boxes Red, Green and Blue; the last one on stays on.
fn channels_row(ui: &mut egui::Ui, command: &str, p: &Param, values: &mut Value) -> bool {
    use crate::qt;
    let text = values.get(p.key).and_then(Value::as_str).unwrap_or("").to_string();
    let mut on = ["1", "2", "3"].map(|n| text.trim().is_empty() || text.split(',').any(|t| t.trim() == n));
    let mut changed = false;
    qt::row(ui, |ui| {
        qt::label(ui, &form_label(p.label));
        for (k, name) in ["Red", "Green", "Blue"].into_iter().enumerate() {
            let mut v = on[k];
            let r = qt::check(ui, &mut v, name);
            if r.changed() && (v || on.iter().filter(|o| **o).count() > 1) {
                on[k] = v;
                changed = true;
            }
            if let Some(tip) = crate::tooltips::for_param(command, p) {
                crate::tooltips::attach(r, &tip);
            }
            ui.add_space(8.0);
        }
    });
    if changed {
        let list: Vec<&str> = ["1", "2", "3"].into_iter().zip(on).filter(|(_, o)| *o).map(|(n, _)| n).collect();
        values[p.key] = json!(if list.len() == 3 { String::new() } else { list.join(",") });
    }
    changed
}

/// The margin of the signature (`20,20`) as the two numbers it is made of.
fn margin_row(ui: &mut egui::Ui, command: &str, p: &Param, values: &mut Value) -> bool {
    use crate::qt;
    let text = values.get(p.key).and_then(Value::as_str).unwrap_or("").to_string();
    let mut v = [20.0f64; 2];
    for (v, t) in v.iter_mut().zip(text.split(',')) {
        *v = t.trim().parse().unwrap_or(*v);
    }
    let mut changed = false;
    qt::row(ui, |ui| {
        qt::label(ui, &form_label(p.label));
        for (axis, v) in ["X:", "Y:"].into_iter().zip(&mut v) {
            qt::label(ui, axis);
            let r = qt::spin(ui, v, 0.0, 65_535.0, 0, 1.0, 80.0);
            changed |= r.changed();
            if let Some(tip) = crate::tooltips::for_param(command, p) {
                crate::tooltips::attach(r, &tip);
            }
            ui.add_space(8.0);
        }
    });
    if changed {
        values[p.key] = json!(format!("{},{}", v[0], v[1]));
    }
    changed
}

/// The column and the row of a star stop at the edges of the image.
fn within_frame(command: &str, p: &Param, frame: Option<[usize; 3]>) -> Param {
    let kind = match (command, p.key, p.kind, frame) {
        ("dynpsf", "x" | "y", ParamKind::Int { min, default, .. }, Some([w, h, _])) => {
            ParamKind::Int { min, max: (if p.key == "x" { w } else { h }).saturating_sub(1) as i64, default }
        }
        (_, _, kind, _) => kind,
    };
    Param { key: p.key, label: p.label, kind, tooltip: p.tooltip }
}

/// Whether two rows go on one: two checkboxes, or two number boxes without a slider, whose labels
/// fit half of the width.
fn side_by_side(ui: &egui::Ui, command: &str, a: &Param, b: &Param) -> bool {
    // The two ends of a line.
    if command == "linear_defect" && (a.key, b.key) == ("p0", "p1") {
        return true;
    }
    let half = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
    let text = |t: &str| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        ui.painter().layout_no_wrap(t.to_string(), font, Color32::WHITE).size().x
    };
    let needs = |p: &Param| match p.kind {
        ParamKind::Bool { .. } => Some((0, text(crate::l10n::t(p.label)) + 26.0)),
        ParamKind::Int { min, max, .. } if (max - min) as f64 > SLIDER_RANGE => {
            Some((1, text(&form_label(p.label)) + crate::qt::spin_width(min as f64, max as f64, 0) + 12.0))
        }
        _ => None,
    };
    match (needs(a), needs(b)) {
        (Some((ka, wa)), Some((kb, wb))) => ka == kb && wa <= half && wb <= half,
        _ => false,
    }
}

pub(crate) fn param_row(
    command: &str,
    ui: &mut egui::Ui,
    p: &Param,
    values: &mut Value,
    docs: &[(u64, String)],
    infos: &[(String, String)],
) -> bool {
    use crate::qt;
    let mut changed = false;
    let tooltip = crate::tooltips::for_param(command, p);
    let tip = |r: egui::Response| match tooltip.as_deref() {
        Some(text) => crate::tooltips::attach(r, text),
        None => r,
    };
    match p.kind {
        // The reference's read-only labels ("Detected:" beside the Bayer pattern combo), grey.
        ParamKind::Info { .. } => {
            let text = infos.iter().find(|(k, _)| k == p.key).map_or("(no image)", |(_, t)| t.as_str());
            let r = qt::row(ui, |ui| {
                qt::label(ui, &form_label(p.label));
                ui.label(RichText::new(crate::l10n::t(text)).color(PALETTE.status_text))
            });
            tip(r);
        }
        ParamKind::View { optional } => {
            let cur = values.get(p.key).and_then(Value::as_u64);
            let mut options: Vec<(String, String)> = Vec::new();
            if optional {
                options.push((String::new(), "(none)".to_string()));
            }
            options.extend(docs.iter().map(|(id, title)| (id.to_string(), title.clone())));
            let mut current = cur.map(|d| d.to_string()).unwrap_or_default();
            qt::row(ui, |ui| {
                qt::label(ui, &form_label(p.label));
                let w = ui.available_width() - 8.0;
                let (selected, response) = qt::combo_with_response(ui, ("generic.view", command, p.key), &mut current, &options, w);
                tip(response);
                if selected {
                    values[p.key] = if current.is_empty() { Value::Null } else { json!(current.parse::<u64>().unwrap_or(0)) };
                    changed = true;
                }
            });
        }
        // A file on disk: the path as typed or picked. The tool window draws this row itself so
        // the Browse button can reach the window state; this arm keeps the text editable.
        ParamKind::Path { .. } => {
            let mut text = values.get(p.key).and_then(Value::as_str).unwrap_or_default().to_string();
            qt::row(ui, |ui| {
                qt::label(ui, &form_label(p.label));
                let w = (ui.available_width() - 8.0).max(80.0);
                let r = ui.add_sized(
                    [w, qt::ROW_H],
                    egui::TextEdit::singleline(&mut text)
                        .hint_text(crate::examples::of_param(command, p))
                        .margin(egui::Margin::symmetric(4, 3)),
                );
                if r.changed() {
                    values[p.key] = json!(text);
                    changed = true;
                }
                tip(r);
            });
        }
        ParamKind::Float { min, max, step, decimals, .. } => {
            let mut v = num(values, p.key).clamp(min, max);
            let percent = command == "clahe" && p.key == "opacity";
            let sliding = max - min > 0.0 && max - min <= SLIDER_RANGE;
            qt::row(ui, |ui| {
                qt::label(ui, &form_label(p.label));
                qt::right(ui, |ui| {
                    let w = qt::spin_width(min, max, decimals as usize);
                    let r = if percent {
                        qt::spin_suffix(ui, &mut v, (min, max, decimals as usize, step), w, "%")
                    } else {
                        qt::spin(ui, &mut v, min, max, decimals as usize, step, w)
                    };
                    let r = tip(r);
                    changed |= r.changed();
                    if sliding {
                        // The useful values of the edge preserving filter are all near the start of its range.
                        let top = if (command, p.key) == ("epf", "sigma_col") { 100.0 } else { max };
                        let mut moved = v.min(top);
                        let r = qt::slider(ui, &mut moved, min, top);
                        if r.changed() {
                            v = if step > 0.0 { ((moved / step).round() * step).clamp(min, max) } else { moved };
                            changed = true;
                        }
                        tip(r);
                    }
                });
            });
            if changed {
                values[p.key] = json!(v);
            }
        }
        ParamKind::Int { min, max, .. } => {
            let mut v = values.get(p.key).and_then(Value::as_i64).unwrap_or(min).clamp(min, max);
            let clahe_grid = command == "clahe" && p.key == "size";
            let sliding = max > min && (max - min) as f64 <= SLIDER_RANGE;
            qt::row(ui, |ui| {
                qt::label(ui, &if clahe_grid { "Grid Size:".to_string() } else { form_label(p.label) });
                qt::right(ui, |ui| {
                    let mut f = v as f64;
                    let r = qt::spin(ui, &mut f, min as f64, max as f64, 0, 1.0, qt::spin_width(min as f64, max as f64, 0));
                    let r = tip(r);
                    if r.changed() {
                        v = f.round() as i64;
                        changed = true;
                    }
                    if clahe_grid {
                        ui.label(format!("{v}x{v}"));
                    }
                    if sliding {
                        let mut moved = v as f64;
                        let r = qt::slider(ui, &mut moved, min as f64, max as f64);
                        if r.changed() {
                            v = moved.round() as i64;
                            changed = true;
                        }
                        tip(r);
                    }
                });
            });
            if changed {
                values[p.key] = json!(v);
            }
        }
        ParamKind::Bool { .. } => {
            let mut v = values.get(p.key).and_then(Value::as_bool).unwrap_or(false);
            // GHSDialog::onChannelToggled restores the last checked RGB button instead of
            // allowing an empty channel selection. Keep the same invariant in the schema UI.
            let r = ui.add_enabled_ui(param_enabled(command, p.key, values), |ui| qt::check(ui, &mut v, p.label)).inner;
            let r = tip(r);
            if r.changed() {
                values[p.key] = json!(v);
                changed = true;
            }
        }
        ParamKind::Choice { options, .. } => {
            let mut cur = values.get(p.key).and_then(Value::as_str).unwrap_or("").to_string();
            let list: Vec<(String, String)> = crate::parx::map_collect(options, |(v, l)| (v.to_string(), l.to_string()));
            qt::row(ui, |ui| {
                qt::label(ui, &form_label(p.label));
                let w = ui.available_width() - 8.0;
                let (selected, response) = qt::combo_with_response(ui, ("generic.choice", command, p.key), &mut cur, &list, w);
                tip(response);
                if selected {
                    values[p.key] = json!(cur);
                    changed = true;
                }
            });
        }
        ParamKind::Text { multiline, .. } => {
            let mut v = values.get(p.key).and_then(Value::as_str).unwrap_or("").to_string();
            let r = if multiline {
                qt::label(ui, &form_label(p.label));
                ui.add(
                    egui::TextEdit::multiline(&mut v)
                        .hint_text(crate::examples::of_param(command, p))
                        .desired_rows(4)
                        .code_editor()
                        .desired_width(f32::INFINITY),
                )
            } else {
                qt::row(ui, |ui| {
                    qt::label(ui, &form_label(p.label));
                    let w = (ui.available_width() - 8.0).max(80.0);
                    ui.add_sized(
                        [w, qt::ROW_H],
                        egui::TextEdit::singleline(&mut v)
                            .hint_text(crate::examples::of_param(command, p))
                            .margin(egui::Margin::symmetric(4, 3)),
                    )
                })
            };
            let r = tip(r);
            if command == "catsearch" && r.lost_focus() {
                v = astrot_core::names::object(&v);
                values[p.key] = json!(v);
                changed = true;
            }
            if r.changed() {
                values[p.key] = json!(v);
                changed = true;
            }
        }
        ParamKind::IntChoice { options, .. } => {
            let mut cur = values.get(p.key).and_then(Value::as_i64).unwrap_or(0).to_string();
            let list: Vec<(String, String)> = crate::parx::map_collect(options, |(v, l)| (v.to_string(), l.to_string()));
            qt::row(ui, |ui| {
                qt::label(ui, &form_label(p.label));
                let w = ui.available_width() - 8.0;
                let (selected, response) = qt::combo_with_response(ui, ("generic.ichoice", command, p.key), &mut cur, &list, w);
                tip(response);
                if selected {
                    values[p.key] = json!(cur.parse::<i64>().unwrap_or(0));
                    changed = true;
                }
            });
        }
    }
    changed
}

impl AstroTApp {
    /// Takes `excess` off the height of the tool window `id` (a negative excess makes it taller),
    /// within 95 % of the workspace in height and 90 % in width: a window that would pass the
    /// bottom edge moves up instead of hiding rows, and past that its rows scroll. A window already
    /// taller is not cut by asking for more room. True when it changed.
    fn fit_tool_height(&mut self, id: u64, excess: f32) -> bool {
        let [mdi_w, mdi_h] = self.state.mdi_size;
        let Some(w) = self.state.window_mut(id) else { return false };
        let before = w.rect;
        w.rect[3] =
            (w.rect[3] - excess).clamp(100.0, (mdi_h * crate::state::MAX_HEIGHT).floor().max(if excess < 0.0 { w.rect[3] } else { 100.0 }));
        w.rect[2] = w.rect[2].min((mdi_w * 0.9).floor().max(100.0));
        if w.rect[1] + w.rect[3] > mdi_h - 10.0 {
            w.rect[1] = (mdi_h - 10.0 - w.rect[3]).max(0.0).floor();
        }
        if w.rect[0] + w.rect[2] > mdi_w - 10.0 {
            w.rect[0] = (mdi_w - 10.0 - w.rect[2]).max(0.0).floor();
        }
        let changed = w.rect != before;
        if changed {
            self.state.keep_centred(id, before);
        }
        changed
    }

    /// Widens the tool window `id` by the `lack` its sliders reported (`qt::slider_deficit`),
    /// within 90 % of the workspace. When the sliders did not get at least half of the last
    /// widening (they sit in a column of fixed width), or the window has no more room, that column
    /// grows too (`qt::add_column_extra`). True when something changed.
    fn fit_tool_width(&mut self, ctx: &egui::Context, id: u64, lack: f32) -> bool {
        let key = egui::Id::unique(("tool.widen", id));
        let last: Option<f32> = ctx.data(|d| d.get_temp(key));
        if lack <= 2.0 {
            return false;
        }
        let [mdi_w, _] = self.state.mdi_size;
        let Some(w) = self.state.window_mut(id) else { return false };
        let before = w.rect;
        let widest = (mdi_w * 0.9).floor().max(before[2]);
        // No room beside the window: the column takes it from the rest of the content.
        let full = w.maximized || before[2] >= widest;
        let grown = (full || last.is_some_and(|l| lack >= l * 0.5)) && crate::qt::add_column_extra(ctx, id, lack);
        if full {
            return grown;
        }
        if !grown && last.is_some_and(|l| lack >= l * 0.5) {
            return false;
        }
        w.rect[2] = (w.rect[2] + lack.ceil()).min(widest);
        if w.rect[0] + w.rect[2] > mdi_w - 10.0 {
            w.rect[0] = (mdi_w - 10.0 - w.rect[2]).max(0.0).floor();
        }
        let changed = w.rect != before;
        if changed {
            ctx.data_mut(|d| d.insert_temp(key, lack));
            self.state.keep_centred(id, before);
        }
        changed
    }

    /// The rows of `rows`, one under the other: the checkboxes and the number boxes that have no
    /// slider go two on a row when both fit. `frame` is the size and the channels of the image.
    #[allow(clippy::too_many_arguments)]
    fn param_rows_ui(
        &mut self,
        ui: &mut egui::Ui,
        id: u64,
        command: &str,
        rows: &[&Param],
        values: &mut Value,
        docs: &[(u64, String)],
        infos: &[(String, String)],
        frame: Option<[usize; 3]>,
    ) -> bool {
        let mut changed = false;
        // The channels of a mono image are one: there is nothing to choose.
        let rows: Vec<Param> = rows
            .iter()
            .filter(|p| !(picks_channels(command, p.key) && frame.is_some_and(|f| f[2] < 3)))
            .map(|p| within_frame(command, p, frame))
            .collect();
        let mut row = |app: &mut Self, ui: &mut egui::Ui, p: &Param| {
            let enabled = param_enabled(command, p.key, values);
            changed |= ui
                .add_enabled_ui(enabled, |ui| match p.kind {
                    ParamKind::Path { .. } => app.path_row_ui(ui, id, command, p, values),
                    _ if lists_files(command, p) => {
                        crate::qt::row(ui, |ui| {
                            crate::qt::label(ui, &form_label(p.label));
                            crate::qt::right(ui, |ui| {
                                let browse = crate::qt::button(ui, "Browse...", false);
                                app.note_rect(&format!("window.{id}.{}.browse", p.key), browse.rect);
                                if browse.clicked() {
                                    app.pending.push(Pending::PickToolFile { window: id, key: format!("list:{}", p.key) });
                                }
                            });
                        });
                        text_area(command, ui, p, values)
                    }
                    _ if file_role(command, p).is_some() => app.path_row_ui(ui, id, command, p, values),
                    _ if (command, p.key) == ("signature_insert", "margin") => margin_row(ui, command, p, values),
                    _ if picks_channels(command, p.key) => channels_row(ui, command, p, values),
                    _ => param_row(command, ui, p, values, docs, infos),
                })
                .inner;
        };
        let mut i = 0;
        while i < rows.len() {
            if let Some(next) = rows.get(i + 1).filter(|n| side_by_side(ui, command, &rows[i], n)) {
                ui.columns(2, |cols| {
                    row(self, &mut cols[0], &rows[i]);
                    row(self, &mut cols[1], next);
                });
                i += 2;
            } else {
                row(self, ui, &rows[i]);
                i += 1;
            }
            ui.add_space(2.0);
        }
        changed
    }

    pub(crate) fn tool_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::Tool { command, target, mut values, mut preview }) = self.state.window(id).map(|w| w.kind.clone()) else {
            return;
        };
        let Some(spec) = self.session.engine.find(&command) else { return };
        let (params, needs_image) = (spec.params, spec.needs_image);
        if let Some(layout) = crate::tstar_dialogs::layout_for(&command) {
            self.tstar_tool_ui(ui, id, layout, (command, target, values, preview), params, needs_image);
            return;
        }
        crate::qt::style(ui);
        if target.is_none() && needs_image {
            ui.label(RichText::new(crate::l10n::t("No image: open one first.")).color(t.status_text));
            ui.add_space(4.0);
        }
        let mut changed = false;
        let frame = target.and_then(|d| self.session.doc(d)).map(|d| [d.image.width(), d.image.height(), d.image.channels()]);
        let docs: Vec<(u64, String)> = crate::parx::map_collect(&self.session.docs[..], |d| (d.id, d.title.clone()));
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
        // MaskGenerationDialog hosts the reference's MaskCanvas: the shape editor opens above the
        // parameter rows of the Create Mask window.
        if command == "create_mask" {
            self.mask_canvas_ui(ui, id, target, &values);
            ui.add_space(4.0);
            changed |= self.mask_dialog_controls_ui(ui, id, &mut values);
        }
        // The repair windows take the points of the defect on the frame itself.
        if !crate::defectcanvas::slots_of(&command).is_empty() {
            changed |= self.defect_canvas_ui(ui, id, target, &command, &mut values);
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
        // The reference ApplyMaskDialog: named masks and the luminance of the other open views.
        if command == "apply_mask" {
            changed |= self.apply_mask_dialog_ui(ui, id, target, &mut values);
        }
        // The reference GHSDialog hosts the histogram widget above its rows: the frame's histogram, the
        // ghost of the frame the dialog opened on, the transfer curve and the clipping numbers.
        if command == "ghs" {
            changed |= self.ghs_panel_ui(ui, id, target, &mut values);
            ui.add_space(4.0);
        }
        // Planet Derotation: the rotation from the times of the frame and of a reference frame.
        if command == "derotate" {
            changed |= self.derotate_times_ui(ui, id, target, &mut values);
        }
        // RCAstro: the three products are three pages, picked with the tabs at the top.
        if command == "rcastro" {
            let current = values.get("product").and_then(Value::as_str).unwrap_or("bxt").to_string();
            ui.horizontal(|ui| {
                for (product, label) in [("bxt", "BlurXTerminator"), ("nxt", "NoiseXTerminator"), ("sxt", "StarXTerminator")] {
                    if ui.selectable_label(current == product, RichText::new(self.tr(label)).strong()).clicked() && current != product {
                        values["product"] = json!(product);
                        changed = true;
                    }
                }
            });
            ui.separator();
        }
        // Under the rows: the Preview box when the tool has one, the button row and the padding.
        // What is between the rows and the buttons is measured in every frame (`tail`), so a window
        // as tall as its rows shows all of them.
        let tail_key = egui::Id::unique(("tool.tail", id));
        let tail: f32 = ui.data(|d| d.get_temp(tail_key)).unwrap_or(if previewable(&command) { 44.0 } else { 18.0 });
        let below = crate::qt::ROW_H + 5.0 + tail;
        let params_height = if command == "clahe" { 240.0 } else { (ui.available_height() - below).max(48.0) };
        let effect = values.get("effect").cloned();
        let scroll =
            egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(params_height).quiet(ui, ("tool.params", id), |ui| {
                // MaskGenerationDialog draws its own parameter rows (the canvas section above);
                // the baked spec rows of create_mask are the CLI surface, not the dialog.
                if command == "create_mask" || command == "apply_mask" {
                    return;
                }
                // The long windows show their rows in group boxes, as the reference dialogs do: in two
                // columns beside a preview, else in one; the untitled rows come first.
                let groups = param_groups(&command, params);
                // A box whose rows are all hidden (another tab, another mode) is left out.
                let boxed: Vec<(&str, &[Param])> = groups
                    .iter()
                    .filter(|(t, rows)| !t.is_empty() && rows.iter().any(|p| param_visible(&command, p.key, &values)))
                    .copied()
                    .collect();
                let mut draw = |ui: &mut egui::Ui, title: &str, rows: &[Param]| {
                    let mut rows_ui = |ui: &mut egui::Ui| {
                        let shown: Vec<&Param> = rows.iter().filter(|p| param_visible(&command, p.key, &values)).collect();
                        changed |= self.param_rows_ui(ui, id, &command, &shown, &mut values, &docs, &infos, frame);
                    };
                    if title.is_empty() {
                        rows_ui(ui);
                    } else {
                        crate::qt::group(ui, title, rows_ui);
                        ui.add_space(4.0);
                    }
                };
                for (title, rows) in groups.iter().filter(|(t, _)| t.is_empty()) {
                    draw(ui, title, rows);
                }
                // Two columns only beside a preview; a window without one keeps a single column.
                if boxed.len() < 2 || !two_columns(&command) {
                    for (title, rows) in &boxed {
                        draw(ui, title, rows);
                    }
                    return;
                }
                let split = two_column_split(&boxed);
                ui.columns(2, |cols| {
                    let (left, right) = cols.split_at_mut(1);
                    for (title, rows) in &boxed[..split] {
                        draw(&mut left[0], title, rows);
                    }
                    for (title, rows) in &boxed[split..] {
                        draw(&mut right[0], title, rows);
                    }
                });
            });
        if command == "fx" && values.get("effect") != effect.as_ref() {
            take_effect_defaults(&self.session.engine, &mut values);
        }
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
        if command == "clahe" {
            let was_preview = preview;
            let r = crate::qt::check(ui, &mut preview, "Preview");
            self.note_rect(&format!("window.{id}.preview"), r.rect);
            changed |= r.changed();
            clahe_preview_now = !was_preview && preview && r.changed();
        }
        if command == "clahe" {
            ui.add_space(4.0);
            self.clahe_preview_ui(ui, id, target, &values, preview, clahe_preview_now);
        }
        // The buttons sit on the bottom edge of the window, as the button row of a dialog does.
        let tail = ui.cursor().min.y - scroll.inner_rect.max.y;
        crate::qt::remember_size(ui, tail_key, tail);
        let room = ui.available_height() - crate::qt::ROW_H - 1.0;
        // A window opens as tall as its content: the bottom edge sits a few pixels under the
        // button row, the space left under the last row is taken off and rows the scroll area
        // hides grow it, in the first frames only, so a window the user resizes keeps its size.
        let hidden = (scroll.content_size.y - scroll.inner_rect.height()).max(0.0);
        ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tool.hidden", id)), hidden));
        let fit_key = egui::Id::unique(("tool.autofit", id));
        // Another set of rows on show (a window with two modes) fits the window again.
        let shown: u64 =
            params.iter().enumerate().filter(|(_, p)| param_visible(&command, p.key, &values)).fold(0, |m, (i, _)| m | (1u64 << (i % 64)));
        let shown_key = egui::Id::unique(("tool.rows_shown", id));
        if ui.data(|d| d.get_temp::<u64>(shown_key)) != Some(shown) {
            ui.data_mut(|d| {
                d.insert_temp(shown_key, shown);
                d.remove::<u32>(fit_key);
            });
        }
        let frames: u32 = ui.data(|d| d.get_temp(fit_key)).unwrap_or(0);
        // A window sized by its content follows its rows in every frame; the others fit in their
        // first frames only and then keep the size the user gives them.
        let always = self.state.window(id).is_some_and(|w| crate::mdi::sized_by_content(&w.kind));
        if (always || frames < 6) && !matches!(command.as_str(), "create_mask" | "apply_mask" | "clahe") {
            ui.data_mut(|d| d.insert_temp(fit_key, frames.saturating_add(1)));
            let excess = room - 8.0 - hidden;
            if excess.abs() > 2.0 && self.fit_tool_height(id, excess) {
                crate::qt::lay_out_again(ui.ctx());
            }
            let lack = crate::qt::slider_deficit(ui.ctx(), id);
            if self.fit_tool_width(ui.ctx(), id, lack) {
                crate::qt::lay_out_again(ui.ctx());
            }
        }
        ui.add_space(room.max(4.0));
        ui.horizontal(|ui| {
            // The reference MaskGenerationDialog's action row: "Preview Mask" opens the LivePreview at the
            // small resolution; "Clear Shapes" empties the canvas (MaskCanvas::clearShapes).
            if command == "create_mask" {
                let gen_btn = ui.button(self.tr("Preview Mask"));
                self.note_rect(&format!("window.{id}.genpreview"), gen_btn.rect);
                if gen_btn.clicked() {
                    self.pending.push(Pending::GenMaskPreview(id));
                }
                let clear_btn = ui.button(self.tr("Clear Shapes"));
                self.note_rect(&format!("window.{id}.clearshapes"), clear_btn.rect);
                if clear_btn.clicked()
                    && let Some(entry) = self.mask_canvases.inner.get_mut(&id)
                {
                    entry.shapes.clear();
                    entry.selected = None;
                }
            } else {
                let reset = crate::qt::button(ui, "Reset", false);
                self.note_rect(&format!("window.{id}.reset"), reset.rect);
                if reset.clicked() {
                    self.pending.push(Pending::ResetTool(id));
                }
                if previewable(&command) && command != "clahe" {
                    let r = crate::qt::check(ui, &mut preview, "Preview");
                    self.note_rect(&format!("window.{id}.preview"), r.rect);
                    changed |= r.changed();
                }
            }
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let apply = ui.add_enabled(
                    target.is_some() || !needs_image,
                    egui::Button::new(
                        RichText::new(crate::l10n::t(if command == "create_mask" { "OK" } else { "Apply" })).color(Color32::WHITE),
                    )
                    .min_size(egui::vec2(75.0, crate::qt::ROW_H)),
                );
                self.note_rect(&format!("window.{id}.apply"), apply.rect);
                if apply.clicked() || (apply.enabled() && self.enter_for == Some(id)) {
                    self.pending.push(Pending::ApplyTool(id));
                }
                let cancel = crate::qt::button(ui, if command == "create_mask" { "Cancel" } else { "Close" }, false);
                self.note_rect(&format!("window.{id}.cancel"), cancel.rect);
                if cancel.clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            });
        });
        if changed && let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Tool { command, target, values, preview };
        }
    }

    /// A tool window with the layout of its reference dialog (`crate::tstar_dialogs`): the Fusion
    /// palette, the rows of the dialog, the options of the engine the dialog does not show, then
    /// the buttons of the dialog at the bottom of the window.
    fn tstar_tool_ui(
        &mut self,
        ui: &mut egui::Ui,
        id: u64,
        layout: crate::tstar_dialogs::Layout,
        (command, target, mut values, mut preview): (String, Option<u64>, Value, bool),
        params: &'static [astrot_engine::Param],
        needs_image: bool,
    ) {
        crate::qt::style(ui);
        // The reference PCCDistributionDialog paints the pairs of the last calibration over its window.
        if command == "pcc_distribution" {
            self.pcc_distribution_ui(ui, id, &values);
            return;
        }
        let image_size = target.and_then(|d| self.session.doc(d)).map(|d| (d.image.width(), d.image.height()));
        // The reference's Low / High line: the stretch of the whole frame counted, live, whether the
        // preview is on or not (`updateClippingStatsOnly` while a slider moves).
        let clip = match (command.as_str(), target) {
            ("asinh" | "mtf" | "ghs", Some(doc)) => self.full_clip_stats(ui, id, &command, doc, &values),
            _ => None,
        };
        let _ = preview;
        let docs: Vec<(u64, String)> = crate::parx::map_collect(&self.session.docs[..], |d| (d.id, d.title.clone()));
        let bayer = target
            .and_then(|d| self.session.doc(d))
            .map(|d| info_text(InfoSource::BayerPattern, Some(&d.image)))
            .filter(|s| !s.starts_with('('));
        let hist = if command == "solar_process" {
            // the histogram before the curve follows the rows of the last "Update Preview"
            let shown: Value =
                ui.data(|d| d.get_temp::<Value>(egui::Id::unique(("tstar.preview.values", id)))).unwrap_or_else(|| values.clone());
            target.and_then(|d| self.solar_histogram(d, &shown))
        } else if crate::tstar_dialogs::draws_histogram(&command) {
            target.and_then(|d| self.histogram_of(d))
        } else {
            None
        };
        let reserve_id = egui::Id::unique(("tstar.reserve", id));
        let reserve: f32 = ui.data(|d| d.get_temp(reserve_id)).unwrap_or(0.0);
        let ghs = match (command.as_str(), target) {
            ("ghs", Some(doc)) => self.ghs_panel(id, doc, &values),
            _ => None,
        };
        // The tangent point of the plate solution, for the catalogue dialogs that report it.
        let wcs_center = if crate::tstar_dialogs::reads_wcs(&command) {
            target.and_then(|d| self.session.doc(d)).and_then(|d| astrot_core::wcs::Wcs::from_meta(&d.image.meta)).map(|w| w.crval)
        } else {
            None
        };
        let spcc = if crate::tstar_dialogs::lists_spcc(&command) { self.spcc_lists() } else { None };
        // The profile the target carries, by the name inside the ICC file.
        let icc_name = if command == "icctool" {
            target
                .and_then(|d| self.session.doc(d))
                .and_then(|d| d.image.meta.icc_profile.clone())
                .and_then(|bytes| astrot_color::icc::from_bytes(&bytes))
                .and_then(|p| astrot_color::icc::description(&p))
        } else {
            None
        };
        // `updateScaleFromMetadata`: FOCALLEN, XPIXSZ and the pointing of the header.
        let hints = matches!(command.as_str(), "platesolve" | "focal_plane").then(|| {
            let meta = target.and_then(|d| self.session.doc(d)).map(|d| &d.image.meta);
            let get = |k: &str| meta.and_then(|m| m.get_f64(k));
            let aperture_mm = get("APTDIA").filter(|v| *v > 0.0).or_else(|| Some(get("FOCALLEN")? / get("FOCRATIO").filter(|v| *v > 0.0)?));
            crate::tstar_dialogs::SolveHints {
                focal_mm: get("FOCALLEN"),
                pixel_um: get("XPIXSZ"),
                aperture_mm,
                ra: get("RA"),
                dec: get("DEC"),
            }
        });
        // The names resolved since the last frame (`SimbadSearcher::objectFound`).
        let (done, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.lookups).into_iter().partition(|(w, _)| *w == id);
        self.lookups = waiting;
        let mut resolved = false;
        for (w, rx) in done {
            match rx.0.try_recv() {
                Ok(answer) => {
                    let line = match answer {
                        Ok((ra, dec)) => {
                            values["ra"] = json!(ra);
                            values["dec"] = json!(dec);
                            ui.data_mut(|d| {
                                d.insert_temp(egui::Id::unique(("tstar.text", id, "ra".to_string())), astrot_core::cfmt::fmt_g(ra));
                                d.insert_temp(egui::Id::unique(("tstar.text", id, "dec".to_string())), astrot_core::cfmt::fmt_g(dec));
                            });
                            resolved = true;
                            format!("Simbad found: RA {}, Dec {}", astrot_core::cfmt::fmt_g(ra), astrot_core::cfmt::fmt_g(dec))
                        }
                        Err(e) => format!("Simbad Error: {e}"),
                    };
                    self.tool_results.entry(id).or_default().log.push(line);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => self.lookups.push((w, rx)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        let spike_count = if command == "astrospike" {
            let threshold = values.get("threshold").and_then(Value::as_f64).unwrap_or(80.0) as f32;
            target
                .and_then(|d| self.spike_detection(d))
                .and_then(|found| found.get().map(|all| (astrot_ops::spikes::filter_stars(all, threshold).len(), all.len())))
        } else {
            None
        };
        let result = self.tool_results.get(&id).cloned();
        let running = self.job.as_ref().is_some_and(|j| j.window == id) || self.continuum_job.as_ref().is_some_and(|j| j.window == id);
        if running
            && command == "convert_raw_fits"
            && let Some((_, fraction)) = &self.live_progress
        {
            ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tstar.convert.progress", id)), *fraction));
        }
        let ctx = crate::tstar_dialogs::DialogCtx {
            ghs,
            reserve,
            hist,
            views: docs.clone(),
            target,
            bayer,
            clip,
            image_size,
            image_top_down: target.and_then(|d| self.session.doc(d)).is_some_and(|d| d.image.meta.display_top_down),
            spcc,
            result,
            active: self.state.active == Some(id),
            running,
            time: self.time,
            view_dims: if matches!(command.as_str(), "nb_normalization" | "nb_rgb_stars" | "blend" | "continuum_subtract") {
                crate::parx::map_collect(&self.session.docs[..], |d| (d.id, d.image.width(), d.image.height(), d.image.channels()))
            } else {
                Vec::new()
            },
            wcs_views: if command == "wcs_mosaic_builder" {
                self.session
                    .docs
                    .iter()
                    .filter(|d| astrot_core::wcs::Wcs::from_meta(&d.image.meta).is_some())
                    .map(|d| (d.id, d.title.clone()))
                    .collect()
            } else {
                Vec::new()
            },
            hints,
            image_refs: if command == "pm" { self.pixel_math_refs().into_iter().map(|(_, t)| t).collect() } else { Vec::new() },
            wcs_center,
            icc_name,
            spike_count,
            pcc_chart: self.session.engine.prefs.contains_key("pcc.last_distribution"),
            header_cards: if command == "header_edit" {
                target
                    .and_then(|d| self.session.doc(d))
                    .map(|d| {
                        d.image
                            .meta
                            .cards
                            .iter()
                            .map(|c| {
                                (
                                    c.key.clone(),
                                    match &c.value {
                                        astrot_core::CardValue::None => String::new(),
                                        astrot_core::CardValue::Logical(b) => if *b { "T" } else { "F" }.to_string(),
                                        astrot_core::CardValue::Int(v) => v.to_string(),
                                        astrot_core::CardValue::Real(v) => astrot_core::cfmt::fmt_g(*v),
                                        astrot_core::CardValue::Str(t) => t.clone(),
                                    },
                                    c.comment.clone(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            },
        };
        // The body scrolls above the bar of the buttons, which stays on the bottom edge of the
        // window whatever its size: Apply, Cancel and the other buttons are always in view.
        let bar_key = egui::Id::unique(("tstar.bar", id));
        // The windows that draw their buttons in the body have no bar.
        let no_bar = layout.buttons.is_empty() && layout.footer.is_none();
        let bar_guess = if no_bar { 0.0 } else { crate::qt::ROW_H + layout.footer.map_or(0.0, |(_, h)| h) + 2.0 * crate::qt::SPACING };
        let bar_h: f32 = ui.data(|d| d.get_temp(bar_key)).unwrap_or(bar_guess);
        let body_max = (ui.available_height() - bar_h).max(60.0);
        // The windows of a fixed size fill the height they are told: what their content took
        // beyond it (the spacing between its parts) is taken off and what it left is given to it,
        // so it ends on the bottom edge of the window, nothing scrolls and no strip stays empty.
        let fills = crate::tstar_dialogs::previews_inside(&command)
            || crate::tstar_dialogs::keeps_size(&command)
            || crate::aligncorners::shows(&command, &values);
        let over_key = egui::Id::unique(("tstar.over", id));
        let over: f32 = if fills { ui.data(|d| d.get_temp(over_key)).unwrap_or(0.0) } else { 0.0 };
        ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tool.hidden", id)), 0.0_f32));
        let body = egui::ScrollArea::vertical().max_height(body_max).auto_shrink([false, true]).quiet(ui, ("tstar.body", id), |ui| {
            if over != 0.0 {
                ui.set_max_height((ui.available_height() - over).max(60.0));
            }
            let mut changed;
            let rest: Vec<&'static astrot_engine::Param>;
            let slots: Vec<(&'static str, egui::Rect)>;
            let mut annot_action: Option<&'static str> = None;
            let nb_action;
            let (open_spectral, open_chart);
            let inner_clicked: Option<crate::tstar_dialogs::Clicked>;
            {
                let mut form = crate::tstar_dialogs::Form::new(id, &command, &mut values, params);
                form.preview = preview;
                (layout.body)(&mut form, ui, &ctx);
                changed = form.changed || resolved;
                if !form.log.is_empty() {
                    self.tool_results.entry(id).or_default().log.append(&mut form.log);
                }
                // `SimbadSearcher::search`, on a worker thread.
                if form.action == Some("simbad")
                    && let Some(name) = form.arg.take()
                {
                    if self.session.engine.online {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let repaint = self.repaint.clone();
                        let (awaited, over) = astrot_net::awaited();
                        std::thread::spawn(move || {
                            let _ = tx.send(astrot_net::while_awaited(over, || astrot_net::sesame(&name)));
                            if let Some(c) = repaint {
                                c.request_repaint();
                            }
                        });
                        self.lookups.push((id, (rx, awaited)));
                    } else {
                        let line = "Simbad Error: the session is offline: run `online` to allow the network".to_string();
                        self.tool_results.entry(id).or_default().log.push(line);
                    }
                }
                preview = form.preview;
                if let Some(r) = form.preview_rect {
                    self.note_rect(&format!("window.{id}.preview"), r);
                }
                for (name, r) in &form.notes {
                    self.note_rect(&format!("window.{id}.{name}"), *r);
                }
                if let Some(key) = form.pick {
                    self.pending.push(Pending::PickToolFile { window: id, key: key.to_string() });
                }
                if let Some(line) = form.exec {
                    self.pending.push(Pending::ExecLine(line.to_string()));
                }
                changed |= self.channel_action(ui, id, &command, target, &mut form);
                // `HistogramStretchDialog::onAutoStretch`: the linked parameters of the display auto
                // stretch on the active channels, at the target median of the toolbar.
                if form.action == Some("auto_stretch")
                    && let Some(d) = target.and_then(|d| self.session.doc(d))
                {
                    let mask: Vec<bool> = form
                        .values
                        .get("channels")
                        .and_then(Value::as_array)
                        .map(|a| crate::parx::map_collect(&a[..], |v| v.as_bool().unwrap_or(true)))
                        .unwrap_or_else(|| vec![true; 3]);
                    let p = astrot_stretch::stf::active_params(&d.image, self.state.display.target_median, &mask);
                    form.set("shadows", json!(p.shadows));
                    form.set("midtones", json!(p.midtones));
                    form.set("highlights", json!(p.highlights));
                    changed = true;
                }
                // `SPCCDialog::onOpenSaspViewer`: the summary of the spectral database.
                if let Some(a) = form.action.filter(|a| a.starts_with("annot_")) {
                    annot_action = Some(a);
                }
                nb_action = form.action.filter(|a| a.starts_with("nb_"));
                // the file the Save sheet of macOS picked: the export runs with it once
                if let Some(path) =
                    form.values.as_object_mut().and_then(|m| m.remove("av_resume")).and_then(|v| v.as_str().map(str::to_string))
                {
                    let typed = form.values.get("av_out").cloned();
                    form.set("av_out", json!(path));
                    self.aavso_action(ui, id, target, "aavso_batch_export", &mut form);
                    form.set("av_out", typed.unwrap_or(Value::Null));
                    changed = true;
                }
                match form.action {
                    // `DistortionGridDialog._open_unwarp` and its Close
                    Some(a @ ("aavso_add" | "aavso_delete" | "aavso_clear" | "aavso_batch_export")) => {
                        self.aavso_action(ui, id, target, a, &mut form);
                        changed = true;
                    }
                    Some("take_view") => {
                        if let Some((key, doc)) = form.arg.as_deref().and_then(|a| a.split_once('|'))
                            && let Ok(doc) = doc.parse()
                        {
                            self.take_view(form.values, key, doc);
                            changed = true;
                        }
                    }
                    Some("region_forget") => {
                        if let Some(name) = form.arg.clone() {
                            self.pending.push(Pending::ExecLine(format!("magnitude_measure \"-forget={name}\"")));
                        }
                    }
                    Some("psf_save") => {
                        let v = |k: &str| form.values.get(k).cloned().unwrap_or(Value::Null);
                        let out = v("out").as_str().unwrap_or("").to_string();
                        let detection = if v("auto").as_bool().unwrap_or(true) {
                            format!("-auto=on -stars={}", v("stars").as_f64().unwrap_or(1000.0))
                        } else {
                            format!("-thresh={}", v("thresh").as_f64().unwrap_or(15.0))
                        };
                        self.pending.push(Pending::ExecLine(format!("psf_viewer {detection} \"-out={out}\"")));
                    }
                    Some("distortion_unwarp") => self.pending.push(Pending::OpenTool("unwarp".into())),
                    Some("distortion_close") => self.pending.push(Pending::CloseWindow(id)),
                    Some("deconv_psf_save") => {
                        let title = target.and_then(|t| self.session.doc(t)).map(|d| d.title.clone()).unwrap_or_default();
                        let stem = crate::filedlg::name_for(&title);
                        let name = if stem.is_empty() { "psf.fit".to_string() } else { format!("{stem}_psf.fit") };
                        self.pending.push(Pending::ExecLine(format!("makepsf save \"{name}\"")));
                    }
                    Some("deconv_psf_stars") => self.pending.push(Pending::ExecLine("makepsf stars".into())),
                    Some("deconv_psf_clear") => self.pending.push(Pending::ExecLine("makepsf clear".into())),
                    _ => {}
                }
                open_spectral = form.action == Some("spectral_viewer");
                open_chart = form.action == Some("pcc_distribution");
                rest = form.rest();
                slots = form.notes.clone();
                inner_clicked = form.inner_clicked.take();
            }
            if open_spectral {
                self.open_spectral_viewer(&values, ctx.spcc.as_deref());
            }
            if open_chart {
                self.pending.push(Pending::OpenTool("pcc_distribution".into()));
            }
            // The viewer shows the result while Preview is on (always, for the dialogs without the box).
            let live = preview || !layout.preview;
            self.fill_slots(ui, id, target, &command, &values, live, &slots);
            if let Some(a) = annot_action {
                self.annot_action(id, target, a, &values);
            }
            match nb_action {
                Some("nb_solve") => self.pending.push(Pending::OpenTool("platesolve".into())),
                Some(step) => self.pending.push(Pending::NbExtract { window: id, step }),
                None => {}
            }
            if command == "annotate" {
                self.text_prompt_ui(ui);
            }
            let extras_top = ui.cursor().min.y;
            // The options of the engine and the reference versions of the tool, after the reference rows.
            let in_buttons = |key: &str| layout.buttons.iter().any(|b| matches!(b, crate::tstar_dialogs::Btn::Check(_, k) if *k == key));
            let rest: Vec<&'static astrot_engine::Param> =
                rest.into_iter().filter(|p| !matches!(p.kind, ParamKind::Info { .. }) && !in_buttons(p.key)).collect();
            if !rest.is_empty() {
                // The window grows with the options up to the height of the workspace, then they
                // scroll: the buttons and the footer stay in view.
                let below = crate::qt::ROW_H + layout.footer.map_or(0.0, |(_, h)| h) + 2.0 * crate::qt::SPACING + 4.0;
                let above = ui.cursor().min.y - ui.max_rect().top();
                // The title bar and the margins: what the window has around its content.
                let chrome = self.state.window(id).map_or(48.0, |w| (w.rect[3] - ui.max_rect().height()).max(0.0));
                let limit = (self.state.mdi_size[1] - chrome - above - below).max(80.0);
                let extras_out =
                    egui::ScrollArea::vertical().max_height(limit).auto_shrink([false, true]).quiet(ui, ("tstar.extras", id), |ui| {
                        crate::qt::group(ui, "", |ui| {
                            let frame = image_size.map(|(w, h)| [w, h, 3]);
                            changed |= self.param_rows_ui(ui, id, &command, &rest, &mut values, &docs, &[], frame);
                        });
                    });
                let hidden = (extras_out.content_size.y - extras_out.inner_rect.height()).max(0.0);
                ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tool.hidden", id)), hidden));
            }
            let extras_h = ui.cursor().min.y - extras_top;
            crate::qt::remember_size(ui, reserve_id, extras_h.max(0.0));
            (changed, inner_clicked)
        });
        let (mut changed, inner_clicked) = body.inner;
        // Rows the body scrolls ask for room too, as the rows of the options do.
        let mut body_hidden = (body.content_size.y - body.inner_rect.height()).max(0.0);
        if fills {
            let next = (over + (body.content_size.y - body_max).round()).clamp(-FILL_SLACK, FILL_SLACK);
            if next != over {
                crate::qt::remember_size(ui, over_key, next);
            }
            if next < FILL_SLACK {
                body_hidden = 0.0;
            }
        }
        ui.data_mut(|d| {
            let key = egui::Id::unique(("tool.hidden", id));
            let hidden: f32 = d.get_temp(key).unwrap_or(0.0);
            d.insert_temp(key, hidden.max(body_hidden));
        });
        let footer_h = layout.footer.map_or(0.0, |(_, h)| h);
        let room = ui.available_height() - if no_bar { 0.0 } else { crate::qt::ROW_H + 2.0 + footer_h };
        // A window opens as tall as its content: the space left under the last row is taken off
        // and a content that does not fit grows it, in the first frames only, so a window the
        // user resizes keeps the size chosen.
        let fit_key = egui::Id::unique(("tstar.autofit", id));
        // A choice that adds or takes away rows fits the window once more.
        let sig_key = egui::Id::unique(("tstar.layout_sig", id));
        let sig = crate::tstar_dialogs::layout_signature(&command, &values);
        if ui.data(|d| d.get_temp::<u64>(sig_key)).is_some_and(|old| old != sig) {
            ui.data_mut(|d| d.remove::<u32>(fit_key));
        }
        ui.data_mut(|d| d.insert_temp(sig_key, sig));
        let frames: u32 = ui.data(|d| d.get_temp(fit_key)).unwrap_or(0);
        // The rows a scroll area hides ask for room too. The fit goes on for a few frames after
        // them, so a window that grew for rows not yet measured takes back what it does not use.
        let hidden: f32 = ui.data(|d| d.get_temp(egui::Id::unique(("tool.hidden", id)))).unwrap_or(0.0);
        let always = self.state.window(id).is_some_and(|w| crate::mdi::sized_by_content(&w.kind));
        // A size given by hand stays.
        if always || (frames < 16 && !self.user_sized.contains(&id)) {
            ui.data_mut(|d| d.insert_temp(fit_key, frames.saturating_add(1)));
            // The windows of a fixed size (a preview fills them) only grow: for rows they hide,
            // or for a content that passes their bottom edge (the buttons would be cut off).
            let fixed = fills;
            // Below 2 px a hidden part is the rounding of the layout, not a row: growing for it
            // moves the rows by a fraction of a pixel and the window would never settle.
            let hides = hidden > 2.0;
            let room = match (fixed, hides) {
                (_, true) => room.min(0.0).min(-hidden),
                (true, false) => room.min(0.0),
                (false, false) => room,
            };
            if room.abs() > 2.0 && self.fit_tool_height(id, room) {
                crate::qt::lay_out_again(ui.ctx());
            }
            let lack = crate::qt::slider_deficit(ui.ctx(), id);
            if self.fit_tool_width(ui.ctx(), id, lack) {
                crate::qt::lay_out_again(ui.ctx());
            }
        }
        if room > 0.0 {
            ui.add_space(room);
        }
        let bar_top = ui.cursor().min.y;
        let clicked = if let Some(c) = inner_clicked {
            c
        } else if layout.buttons.is_empty() {
            crate::tstar_dialogs::Clicked::default()
        } else {
            let mut form = crate::tstar_dialogs::Form::new(id, &command, &mut values, params);
            form.preview = preview;
            let ready = match command.as_str() {
                "convert_raw_fits" => form.values.get("raw_files").and_then(Value::as_array).is_some_and(|a| !a.is_empty()),
                "wcs_mosaic_builder" => form.values.get("selected").and_then(Value::as_array).is_some_and(|a| a.len() >= 2),
                _ => true,
            };
            // Undo and Redo of the brush are grey while there is nothing to undo or redo.
            if command == "correction_brush"
                && let Some(w) = self.brush.get(&id)
            {
                if w.undo.is_empty() {
                    form.disabled.push("brush_undo");
                }
                if w.redo.is_empty() {
                    form.disabled.push("brush_redo");
                }
            }
            if command == "align_views" {
                // the corners are the ones of one colour image
                if form.values.get("align_mode").and_then(Value::as_str) != Some("channels") {
                    form.hidden.push("align_preview");
                } else if crate::aligncorners::shows(&command, form.values) {
                    form.renamed.push(("align_preview", "Hide Preview"));
                }
            }
            form.running = running;
            let c = form.buttons(ui, layout.buttons, (target.is_some() || !needs_image) && ready);
            changed |= form.changed;
            preview = form.preview;
            if let Some(r) = form.preview_rect {
                self.note_rect(&format!("window.{id}.preview"), r);
            }
            c
        };
        for (name, r) in &clicked.rects {
            self.note_rect(&format!("window.{id}.{name}"), *r);
        }
        let mut clicked = clicked;
        if self.enter_for == Some(id) {
            match clicked.main {
                Some("apply") => clicked.apply = true,
                Some(action) => clicked.action = Some(action),
                None => {}
            }
        }
        if let Some((footer, _)) = layout.footer {
            let mut form = crate::tstar_dialogs::Form::new(id, &command, &mut values, params);
            footer(&mut form, ui, &ctx);
        }
        // What the buttons and the footer take, for the room of the body in the next frame.
        let bar = if no_bar { 0.0 } else { (ui.cursor().min.y - bar_top).max(crate::qt::ROW_H) };
        crate::qt::remember_size(ui, bar_key, bar);
        if clicked.apply && command == "convert_raw_fits" {
            self.convert_raw_run(ui, id, &mut values);
            changed = true;
        } else if clicked.apply && command == "crop_rotate" && !crop_drawn(&values) {
            self.session.log(LogLevel::Warning, "Draw the crop on the image or type its size first.");
        } else if clicked.apply {
            self.pending.push(Pending::ApplyTool(id));
        }
        if let Some(a @ ("hdr_set" | "hdr_delete" | "hdr_import" | "hdr_save")) = clicked.action {
            self.header_action(id, target, a, &values);
        }
        changed |= self.refresh_view_files(&command, &mut values);
        if clicked.action == Some("batch_crop") {
            changed |= self.batch_crop(&mut values);
        }
        if clicked.reset {
            self.pending.push(Pending::ResetTool(id));
        }
        if let Some(line) = clicked.exec {
            self.pending.push(Pending::ExecLine(line.to_string()));
        }
        // `ABEDialog::clearPolys`.
        // `MultiscaleDecompDialog::onApplyToImage` / `onSendToNewImage`.
        if let Some(a @ ("apply_image" | "new_image")) = clicked.action {
            values["apply_to"] = json!(if a == "new_image" { "1" } else { "0" });
            changed = true;
            self.pending.push(Pending::ApplyTool(id));
        }
        if clicked.action == Some("nb_extract") {
            self.pending.push(Pending::NbExtract { window: id, step: "nb_extract" });
        }
        // Frequency Separation: "Push LF", "Push HF" and "Combine to New View".
        if let Some(a @ ("push_lf" | "push_hf" | "push_combined")) = clicked.action {
            self.push_layer(ui.ctx(), id, target, &command, &values, a);
        }
        if let Some(a) = clicked.action.filter(|a| a.starts_with("brush_")) {
            self.brush_action(id, target, a);
        }
        if clicked.action == Some("refresh_align") {
            changed |= self.refresh_align(ui, id, &mut values);
        }
        if clicked.action == Some("align_preview") {
            self.toggle_corners(id, &mut values);
            changed = true;
        }
        if crate::aligncorners::shows(&command, &values) {
            self.refresh_corners(ui.ctx(), id, &values);
        }
        if clicked.action == Some("align_run") {
            self.align_run(ui, id, &values);
        }
        if clicked.action == Some("continuum_run") {
            self.continuum_run(ui, id, &values);
        }
        if clicked.action == Some("refresh_continuum") {
            changed |= self.refresh_continuum(ui, id, &mut values);
        }
        if clicked.action == Some("clear_continuum") {
            if let Some(m) = values.as_object_mut() {
                for k in ["ha", "sii", "oiii", "hao3", "s2o3", "red", "green", "osc"] {
                    m.remove(k);
                    m.remove(&format!("{k}_sl"));
                }
            }
            ui.data_mut(|d| {
                for k in ["ha", "sii", "oiii", "hao3", "s2o3", "red", "green", "osc"] {
                    d.remove::<String>(crate::tstar_dialogs::slot_label_id(id, k));
                    d.remove::<String>(crate::tstar_dialogs::slot_label_id(id, &format!("{k}_sl")));
                }
                d.insert_temp(egui::Id::unique(("tstar.slot.status", id)), "All loaded images cleared.".to_string());
            });
            changed = true;
        }
        if clicked.action == Some("clear_exclusions") {
            values["exclude"] = json!([]);
            changed = true;
        }
        if clicked.stop || (clicked.close && running) {
            self.stop_work();
        }
        if clicked.close {
            self.closing.entry(id).or_insert(self.time);
        }
        if changed && let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Tool { command, target, values, preview };
        }
    }

    fn open_views(&self) -> Vec<(u64, String)> {
        self.session.docs.iter().map(|d| (d.id, d.title.clone())).collect()
    }

    /// The open image `doc` as a file a command reads.
    pub(crate) fn view_file(&self, doc: u64) -> Result<std::path::PathBuf, String> {
        let doc = self.session.doc(doc).ok_or("the selected image is closed")?;
        let dir = astrot_core::scratch::views();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("view{}-r{}.fit", doc.id, doc.revision));
        // the applications of the tests share the folder and give their images the same numbers
        if path.is_file() && !cfg!(test) {
            return Ok(path);
        }
        let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
        astrot_io::save(&path, &doc.image, &opts).map_err(|e| e.to_string())?;
        // the copies of the earlier states go, but the last, which a preview may still be reading
        let mut old: Vec<(u64, std::path::PathBuf)> = astrot_core::disk::entries(&dir)
            .into_iter()
            .filter_map(|p| view_of(p.to_str()?).filter(|(d, r)| *d == doc.id && *r < doc.revision).map(|(_, r)| (r, p)))
            .collect();
        old.sort();
        old.pop();
        for (_, path) in old.into_iter().filter(|_| !cfg!(test)) {
            let _ = std::fs::remove_file(path);
        }
        Ok(path)
    }

    /// The open images chosen in the file rows of a tool follow the changes made to them.
    fn refresh_view_files(&mut self, command: &str, values: &mut Value) -> bool {
        let mut changed = false;
        for key in image_rows(command) {
            let Some((doc, revision)) = values.get(*key).and_then(Value::as_str).and_then(view_of) else { continue };
            if self.session.doc(doc).is_some_and(|d| d.revision != revision)
                && let Ok(path) = self.view_file(doc)
            {
                values[*key] = json!(path.to_string_lossy());
                changed = true;
            }
        }
        changed
    }

    /// Puts the open image `doc` in the row `key`.
    fn take_view(&mut self, values: &mut Value, key: &str, doc: u64) {
        match self.view_file(doc) {
            Ok(path) => values[key] = json!(path.to_string_lossy()),
            Err(e) => self.session.log(LogLevel::Error, e),
        }
    }

    /// A file row of a tool window: the path as typed, and Browse which opens the file browser in
    /// pick mode (the chosen file lands in this row of this window). Where the file is an image,
    /// Browse lists the open ones too.
    pub(crate) fn path_row_ui(&mut self, ui: &mut egui::Ui, id: u64, command: &str, p: &Param, values: &mut Value) -> bool {
        let mut changed = false;
        let tooltip = crate::tooltips::for_param(command, p);
        crate::qt::row(ui, |ui| {
            crate::qt::label(ui, &form_label(p.label));
            let path = values.get(p.key).and_then(Value::as_str).unwrap_or_default().to_string();
            let views = if image_rows(command).contains(&p.key) { self.open_views() } else { Vec::new() };
            let mut text = view_title(&path, &views).unwrap_or(&path).to_string();
            let width = (ui.available_width() - crate::qt::button_room(ui, "Browse...") - 4.0).max(80.0);
            let r = ui.add_sized(
                [width, crate::qt::ROW_H],
                egui::TextEdit::singleline(&mut text)
                    .hint_text(crate::examples::of_param(command, p))
                    .margin(egui::Margin::symmetric(4, 3)),
            );
            self.note_rect(&format!("window.{id}.{}", p.key), r.rect);
            if r.changed() {
                values[p.key] = json!(text);
                changed = true;
            }
            if let Some(text) = tooltip.as_deref() {
                crate::tooltips::attach(r, text);
            }
            let browse = crate::qt::button(ui, self.tr("Browse..."), false);
            self.note_rect(&format!("window.{id}.{}.browse", p.key), browse.rect);
            match image_menu(&browse, &views) {
                Some(ImageChoice::File) => self.pending.push(Pending::PickToolFile { window: id, key: p.key.to_string() }),
                Some(ImageChoice::View(doc)) => {
                    self.take_view(values, p.key, doc);
                    changed = true;
                }
                None => {}
            }
            if let Some(text) = tooltip.as_deref() {
                crate::tooltips::attach(browse, text);
            }
        });
        changed
    }

    /// MaskGenerationDialog's own parameter rows of the Create Mask window (the reference draws them
    /// between the canvas and the action buttons): Mask Type combo, Edge Blur slider, the
    /// Range Selection and Color Mask groups shown only for their type, and the Preview
    /// Visualization group (stretch + size). Values bind to the window tool state.
    fn mask_dialog_controls_ui(&mut self, ui: &mut egui::Ui, id: u64, values: &mut Value) -> bool {
        use crate::qt;
        let g = |v: &Value, k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
        let b = |v: &Value, k: &str, d: bool| v.get(k).and_then(Value::as_bool).unwrap_or(d);
        let set = |v: &mut Value, k: &str, x: Value| {
            if let Some(m) = v.as_object_mut() {
                m.insert(k.into(), x);
            }
        };
        let mut changed = false;
        // The 13 entries of the Mask Type combo, in their order.
        let cur_type = values.get("mask_type").and_then(Value::as_str).unwrap_or("binary").to_string();
        // "Mask Type:" with its combo, then "Edge Blur (px):" with the slider from 0 to 300 and
        // its value, all on one row.
        qt::row(ui, |ui| {
            qt::label(ui, "Mask Type:");
            let options: Vec<(String, String)> = MASK_TYPES.iter().map(|(l, t)| ((*t).to_string(), self.tr(l).to_string())).collect();
            let mut current = cur_type.clone();
            if qt::combo(ui, ("mask.type", id), &mut current, &options, 150.0) {
                set(values, "mask_type", Value::String(current));
                changed = true;
            }
            ui.add_space(12.0);
            qt::label(ui, "Edge Blur (px):");
            let mut blur = g(values, "blur", 0.0).round();
            if qt::value_slider(ui, &mut blur, (0.0, 300.0, 0, 1.0), "") {
                set(values, "blur", Value::from(blur.round()));
                changed = true;
            }
        });
        // Range Selection (shown with the Range Selection type): the three limits as sliders
        // from 0 to 100 shown as hundredths, the internal blur from 0 to 200, and the four
        // check boxes in the last column.
        if cur_type == "range" {
            qt::group(ui, self.tr("Range Selection"), |ui| {
                let mut link = b(values, "link", false);
                let mut lo = (g(values, "lo", 0.0) * 100.0).round().clamp(0.0, 100.0);
                let mut up = (g(values, "hi", 1.0) * 100.0).round().clamp(0.0, 100.0);
                let mut fz = (g(values, "fuzz", 0.0) * 100.0).round().clamp(0.0, 100.0);
                let mut smooth = g(values, "smooth", 3.0).round().clamp(0.0, 200.0);
                let mut screen = b(values, "screen", false);
                let mut use_light = b(values, "uselight", true);
                let mut invrange = b(values, "invrange", false);
                let mut rebuild = false;
                let names = ["Lower Limit:", "Upper Limit:", "Fuzziness:", "Internal Blur:"];
                let lw = crate::tstar_dialogs::Form::form_width(ui, &names);
                let flags = ["Link Limits", "Screening", "Use Lightness", "Invert Range"];
                // the box of a check, its gap and the longest of the four names
                let flag_w = 24.0 + flags.iter().map(|l| qt::text_width(ui, self.tr(l))).fold(0.0, f32::max).ceil();
                for (i, name) in names.iter().enumerate() {
                    qt::row(ui, |ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(lw, qt::ROW_H), egui::Sense::hover());
                        ui.painter().text(
                            r.left_center(),
                            egui::Align2::LEFT_CENTER,
                            self.tr(name),
                            egui::FontId::proportional(13.0),
                            egui::Color32::WHITE,
                        );
                        qt::right(ui, |ui| {
                            let flag = match i {
                                0 => &mut link,
                                1 => &mut screen,
                                2 => &mut use_light,
                                _ => &mut invrange,
                            };
                            let label = flags[i];
                            let (rc, _) = ui.allocate_exact_size(egui::vec2(flag_w, qt::ROW_H), egui::Sense::hover());
                            ui.scope_builder(
                                egui::UiBuilder::new().max_rect(rc).layout(egui::Layout::left_to_right(egui::Align::Center)),
                                |ui| {
                                    if qt::check(ui, flag, self.tr(label)).changed() {
                                        rebuild = true;
                                    }
                                },
                            );
                            let (value, max) = match i {
                                0 => (&mut lo, 100.0),
                                1 => (&mut up, 100.0),
                                2 => (&mut fz, 100.0),
                                _ => (&mut smooth, 200.0),
                            };
                            // The limits are kept in hundredths and shown from 0 to 1.
                            let (scale, decimals, suffix) = if i < 3 { (100.0, 2, "") } else { (1.0, 0, " px") };
                            let mut shown = *value / scale;
                            if qt::value_slider(ui, &mut shown, (0.0, max / scale, decimals, 1.0 / scale), suffix) {
                                *value = (shown * scale).round();
                                rebuild = true;
                            }
                        });
                    });
                }
                if link {
                    up = lo;
                }
                if rebuild {
                    set(values, "lo", Value::from(lo / 100.0));
                    set(values, "hi", Value::from(up / 100.0));
                    set(values, "fuzz", Value::from(fz / 100.0));
                    set(values, "smooth", Value::from(smooth));
                    set(values, "screen", Value::from(screen));
                    set(values, "uselight", Value::from(use_light));
                    set(values, "invrange", Value::from(invrange));
                    set(values, "link", Value::from(link));
                    changed = true;
                }
            });
        }
        // Color Mask (the eight colour types): the fuzziness in degrees from 0 to 60.
        if ["red", "orange", "yellow", "green", "cyan", "blue", "violet", "magenta"].contains(&cur_type.as_str()) {
            qt::group(ui, self.tr("Color Mask"), |ui| {
                qt::row(ui, |ui| {
                    qt::label(ui, "Fuzziness (deg):");
                    let mut fuzz = g(values, "colorfuzz", 0.0).round().clamp(0.0, 60.0);
                    if qt::value_slider(ui, &mut fuzz, (0.0, 60.0, 0, 1.0), " deg") {
                        set(values, "colorfuzz", Value::from(fuzz.round()));
                        changed = true;
                    }
                });
            });
        }
        // Preview Visualization: the stretch of the preview and its size.
        qt::group(ui, self.tr("Preview Visualization"), |ui| {
            qt::row(ui, |ui| {
                qt::label(ui, "Stretch:");
                const STRETCHES: [&str; 6] = ["Linear", "Auto Stretch", "Histogram", "ArcSinh", "Sqrt", "Log"];
                let options: Vec<(String, String)> =
                    STRETCHES.iter().enumerate().map(|(i, l)| (i.to_string(), self.tr(l).to_string())).collect();
                let mut cur = values.get("stretch").and_then(Value::as_u64).unwrap_or(0).min(5).to_string();
                if qt::combo(ui, ("mask.stretch", id), &mut cur, &options, 150.0) {
                    set(values, "stretch", Value::from(cur.parse::<u64>().unwrap_or(0)));
                    changed = true;
                }
                ui.add_space(12.0);
                qt::label(ui, "Size:");
                let sizes = [("0".to_string(), "512px".to_string()), ("1".to_string(), "1024px".to_string())];
                let mut cur = values.get("psz").and_then(Value::as_u64).unwrap_or(1).min(1).to_string();
                if qt::combo(ui, ("mask.size", id), &mut cur, &sizes, 100.0) {
                    set(values, "psz", Value::from(cur.parse::<u64>().unwrap_or(1)));
                    changed = true;
                }
            });
        });
        changed
    }

    /// The reference's CLAHE dialog has its own image canvas rather than previewing over the MDI view.
    /// The plot of the photometric calibration dialog.
    ///
    /// The reference's `PCCDistributionDialog` draws the pairs of expected and measured colour ratios it
    /// kept from the last calibration in two panels. AstroT writes the same pairs with
    /// `pcc -dist=file.csv`, so the window reads that file back and draws it: the picture and
    /// the command then show the same numbers, and the window follows the file when it changes.
    fn pcc_distribution_ui(&mut self, ui: &mut egui::Ui, id: u64, values: &Value) {
        let t = PALETTE;
        let name = values.get("dist").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        // The file of the window when there is one; otherwise the pairs the last calibration left in the engine.
        let last = self.session.engine.prefs.get("pcc.last_distribution").cloned();
        let path = self.session.engine.resolve(&name);
        let cache = self.dist_plots.entry(id).or_default();
        let shown = if !name.is_empty() && path.is_file() {
            cache.load(&path)
        } else if let Some(text) = last.as_deref() {
            cache.load_text(text)
        } else {
            None
        };
        match shown.cloned() {
            Some(distribution) => {
                let rect = ui.available_rect_before_wrap();
                crate::distplot::plot(ui, rect, &distribution);
                self.note_rect(&format!("window.{id}.distplot"), rect);
            }
            None => {
                ui.label(
                    RichText::new(crate::l10n::t(
                        "No valid PCC result found for this image. Please run Photometric Color Calibration first.",
                    ))
                    .color(t.status_text)
                    .size(crate::theme::TEXT),
                );
            }
        }
    }

    /// The histogram widget of the GHS dialog.
    ///
    /// The reference draws the dialog's histogram with its `HistogramWidget`: the per-channel counts of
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
            let log = ui.checkbox(&mut state.log_scale, crate::l10n::t("Log"));
            self.note_rect(&format!("window.{id}.histlog"), log.rect);
            let grid = ui.checkbox(&mut state.show_grid, crate::l10n::t("Grid"));
            self.note_rect(&format!("window.{id}.histgrid"), grid.rect);
            let curve = ui.checkbox(&mut state.show_curve, crate::l10n::t("Curve"));
            self.note_rect(&format!("window.{id}.histcurve"), curve.rect);
        });
        if state != before {
            values["_hist_log"] = json!(state.log_scale);
            values["_hist_grid"] = json!(state.show_grid);
            values["_hist_curve"] = json!(state.show_curve);
            changed = true;
        }
        let Some(doc) = target else {
            ui.label(RichText::new(crate::l10n::t("No image")).color(t.status_text));
            return changed;
        };
        let Some(data) = self.ghs_panel(id, doc, values) else { return changed };
        let params = crate::ghsdialog::params_from_values(values);
        if let Some(sp) = crate::ghsdialog::panel(ui, &data, &mut state, &params) {
            values["sp"] = json!(f64::from(sp));
            changed = true;
        }
        let stats = ui.label(RichText::new(crate::ghsdialog::statistics_text(&data)).color(t.status_text).size(crate::theme::TEXT));
        self.note_rect(&format!("window.{id}.histstats"), stats.rect);
        let sp = values.get("sp").and_then(Value::as_f64).unwrap_or(f64::from(params.sp));
        ui.label(
            RichText::new(format!("LP {:.4}   SP {sp:.4}   HP {:.4}", f64::from(params.lp), f64::from(params.hp)))
                .color(t.status_text)
                .size(crate::theme::TEXT),
        );
        changed
    }

    /// The preview of the CLAHE dialog, under its rows.
    fn clahe_preview_ui(&mut self, ui: &mut egui::Ui, id: u64, target: Option<u64>, values: &Value, enabled: bool, immediate: bool) {
        let size = Vec2::new(ui.available_width(), ui.available_height().clamp(80.0, 360.0));
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        self.embedded_preview(ui, rect, id, target, "clahe", values, enabled, immediate, false);
    }

    /// The `ImageViewer` a dialog holds (CLAHE, Wavescale HDR): the result of `command` on the
    /// target fitted into `rect`, or the image itself when `enabled` is false. Whether the result
    /// is still being computed.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn embedded_preview(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        id: u64,
        target: Option<u64>,
        command: &str,
        values: &Value,
        enabled: bool,
        immediate: bool,
        zoomable: bool,
    ) -> bool {
        ui.painter().rect_filled(rect, egui::CornerRadius::same(2), Color32::BLACK);
        let Some(doc) = target else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                crate::l10n::t("No image"),
                egui::FontId::proportional(13.0),
                PALETTE.status_text,
            );
            return false;
        };
        // The frame itself is only read when the picture has to be drawn again: a copy of a large
        // image at every frame of the dialog is what made the canvases slow.
        let Some((src_w, src_h, revision, source_top_down)) =
            self.session.doc(doc).map(|d| (d.image.width() as f32, d.image.height() as f32, d.revision, d.image.meta.display_top_down))
        else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                crate::l10n::t("No image"),
                egui::FontId::proportional(13.0),
                PALETTE.status_text,
            );
            return false;
        };
        let (preview, preview_key, pending) = if enabled {
            let (preview, pending) = self.tool_preview_for(id, doc, command, values, !immediate);
            if pending {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
            }
            match preview {
                Some((key, image)) => (Some(image), key, pending),
                None => (None, format!("source:{revision}"), pending),
            }
        } else {
            (None, format!("source:{revision}"), false)
        };
        // A projection has a size of its own, not the one of the image.
        let (src_w, src_h) = match &preview {
            Some(p) if command == "planetproj" => (p.width() as f32, p.height() as f32),
            _ => (src_w, src_h),
        };
        let options = astrot_stretch::display::DisplayOptions {
            max_width: crate::app::MAX_VIEW_SIDE,
            max_height: crate::app::MAX_VIEW_SIDE,
            ..self.state.shown()
        };
        // The dialogs that call `getDisplayImage()` with its defaults show the samples as they are
        // (`Display_Linear`, the identity), whatever the viewer shows.
        let identity = matches!(
            command,
            "raw_editor" | "astrospike" | "clahe" | "morphology" | "selective_color" | "star_halo_removal" | "solar_process"
        );
        let cache_key = format!("{command}-dialog:{doc}:{revision}:{preview_key}:{options:?}:{identity}");
        let top_down = preview.as_ref().map_or(source_top_down, |p| p.meta.display_top_down);
        let needs_render = self.textures.get(&id).is_none_or(|tex| tex.key != cache_key);
        if needs_render {
            let draw = |image: &astrot_core::Image| {
                if identity {
                    crate::viewcolor::render_identity(image, options.max_width, options.max_height)
                } else {
                    crate::viewcolor::render(image, &options)
                }
            };
            let rendered = match &preview {
                Some(image) => draw(image),
                None => match self.session.doc(doc) {
                    Some(d) => draw(&d.image),
                    None => return false,
                },
            };
            if rendered.width > 0 && rendered.height > 0 {
                let dimensions = [rendered.width, rendered.height];
                let color = crate::mdi::color_image(dimensions, &rendered.rgba);
                let tex = ui.ctx().load_texture(format!("{command}-preview-{id}"), color, egui::TextureOptions::LINEAR);
                self.textures.insert(id, crate::app::ViewTex { key: cache_key, tex, image_size: dimensions, layers: None });
            }
        }
        if let Some(tex) = self.textures.get(&id) {
            let [iw, ih] = tex.image_size;
            if iw > 0 && ih > 0 && src_w > 0.0 && src_h > 0.0 {
                // The zoom counts screen pixels per image pixel; the fit is the start. The canvases
                // fit and bound the zoom each their own way.
                let style = CanvasStyle::of(command, src_w.max(src_h));
                let fit = ((rect.width() - 2.0 * style.margin) / src_w).min((rect.height() - 2.0 * style.margin) / src_h) * style.fit_scale;
                let fit = match style.fit_bounds {
                    Some((lo, hi)) => fit.clamp(lo, hi),
                    None => fit,
                };
                let (mut zoom, mut pan) = (fit, Vec2::ZERO);
                if zoomable {
                    let resp = ui.interact(rect, egui::Id::unique(("tstar.view.drag", id)), egui::Sense::drag());
                    let locked = ui.data(|d| d.get_temp::<bool>(egui::Id::unique(("tstar.view.locked", id)))).unwrap_or(false);
                    let moved = if locked { Vec2::ZERO } else { resp.drag_delta() };
                    (zoom, pan) =
                        crate::viewzoom::canvas_view(ui, id, &resp, Vec2::new(src_w, src_h), fit, style.zoom_bounds, moved, locked);
                }
                let image_rect = egui::Rect::from_center_size(rect.center() + pan, Vec2::new(src_w * zoom, src_h * zoom));
                ui.painter().with_clip_rect(rect).image(tex.tex.id(), image_rect, crate::theme::image_uv(top_down), Color32::WHITE);
            }
        } else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                crate::l10n::t("Preview unavailable"),
                egui::FontId::proportional(13.0),
                PALETTE.status_text,
            );
        }
        if enabled {
            let p = ui.painter().with_clip_rect(rect);
            self.preview_sign(&p, rect, None, id, command, false);
        }
        pending
    }

    /// The areas a reference layout reserved for pictures: the preview viewer of the dialog
    /// (`embedded_preview`, at the values of its last "Update Preview", the opacity live, the
    /// original while "Compare" is on) and the luminance mask of Wavescale HDR.
    #[allow(clippy::too_many_arguments)]
    fn fill_slots(
        &mut self,
        ui: &mut egui::Ui,
        id: u64,
        target: Option<u64>,
        command: &str,
        values: &Value,
        live: bool,
        slots: &[(&'static str, egui::Rect)],
    ) {
        for (name, rect) in slots {
            match *name {
                "embedded_preview" => {
                    let compare = ui.data(|d| d.get_temp::<bool>(egui::Id::unique(("tstar.compare", id)))).unwrap_or(false);
                    let mut shown: Value =
                        ui.data(|d| d.get_temp::<Value>(egui::Id::unique(("tstar.preview.values", id)))).unwrap_or_else(|| values.clone());
                    if let Some(opacity) = values.get("opacity") {
                        shown["opacity"] = opacity.clone();
                    }
                    // the high frequencies are shown around the middle grey
                    if command == "freqsep" && shown.get("output").and_then(Value::as_str) == Some("hf") {
                        shown["offset"] = json!(0.5);
                    }
                    let pending = self.embedded_preview(ui, *rect, id, target, command, &shown, live && !compare, false, true);
                    ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tstar.preview.pending", id)), pending));
                }
                "brush_canvas" => self.brush_canvas(ui, *rect, id, target, values),
                "channel_preview" => self.channel_preview(ui, *rect, id, command, values),
                "palette_thumbs" => self.palette_thumbs(ui, id, command, values),
                "aberration_panels" => self.aberration_panels(ui, id, target),
                "distortion_view" => self.distortion_view(ui, *rect, id, target, values),
                "optics_report" => self.optics_report(ui, *rect, id, target),
                "optics_map" => self.optics_map(ui, *rect, id, target),
                "region_canvas" => {
                    let key = if command == "snr_tool" { "roi" } else { "region" };
                    self.region_canvas(ui, *rect, id, target, values, [key, "bg"]);
                }
                "dither_report" => self.dither_report(ui, *rect, id),
                "dither_plots" => self.dither_plots(ui, *rect, id),
                "snr_report" => self.snr_report(ui, *rect, id, target),
                "magnitude_report" => self.magnitude_report(ui, *rect, id, target),
                "psf_histogram" => self.psf_histogram(ui, *rect, id, target),
                "psf_star" => self.psf_star(ui, *rect, id, target),
                "psf_table" => self.psf_table(ui, *rect, id, target),
                "blink_canvas" => self.blink_canvas(ui, *rect, id, values),
                "darkness_mask" => self.dark_mask_ui(ui, *rect, id, target, values),
                "luminance_mask" => {
                    let gamma = values.get("mask_gamma").and_then(Value::as_f64).unwrap_or(5.0) as f32;
                    self.luminance_mask(ui, *rect, id, target, gamma);
                }
                _ => {}
            }
        }
    }

    /// Opens a layer of Frequency Separation, or the combined image, as a new view.
    fn push_layer(&mut self, ctx: &egui::Context, id: u64, target: Option<u64>, command: &str, values: &Value, action: &str) {
        if self.must_wait() {
            return;
        }
        let (output, title) = match action {
            "push_lf" => ("lf", "LF"),
            "push_hf" => ("hf", "HF"),
            _ => ("combined", "Combined"),
        };
        let mut values = match self.resolve_views(command, values.clone()) {
            Ok(v) => v,
            Err(e) => {
                self.session.log(LogLevel::Error, format!("{title}: {}", plain_error(&e.to_string())));
                return;
            }
        };
        values["output"] = json!(output);
        self.start_new_view(ctx, id, target, command, values, title);
    }

    /// `ConversionDialog::onConvert`: every listed file is written in the output folder; the list
    /// shows the ones that worked in green and the ones that failed in red.
    fn convert_raw_run(&mut self, ui: &egui::Ui, id: u64, values: &mut Value) {
        let status = egui::Id::unique(("tstar.slot.status", id));
        let files: Vec<String> = values
            .get("raw_files")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        if files.is_empty() {
            ui.data_mut(|d| d.insert_temp(status, "Please add files to convert.".to_string()));
            return;
        }
        if self.must_wait() {
            return;
        }
        let format = ["fits", "xisf", "tiff"][values.get("format_idx").and_then(Value::as_u64).unwrap_or(0).min(2) as usize];
        let params = json!({
            "files": files.join("\n"),
            "outdir": values.get("outdir").cloned().unwrap_or(json!("")),
            "format": format,
            "bits": if values.get("bits").and_then(Value::as_str) == Some("16") { 16 } else { 32 },
            "debayer": values.get("debayer").and_then(Value::as_bool).unwrap_or(true),
        });
        values["raw_done"] = json!([]);
        ui.data_mut(|d| d.remove::<f32>(egui::Id::unique(("tstar.convert.progress", id))));
        self.start_raw_conversion(ui.ctx(), id, files, params);
    }

    /// `AlignChannelsDialog::onApply`: every checked row is registered against the reference view
    /// and its view takes the warped image (one undo step each).
    /// The buttons of the Header Editor: Set and Delete Selected change the card on the image,
    /// Import takes the cards of another view, Save Changes saves the file.
    fn header_action(&mut self, id: u64, target: Option<u64>, action: &str, values: &Value) {
        if self.must_wait() {
            return;
        }
        let Some(doc) = target else {
            self.session.log(LogLevel::Warning, "Please select an image first.");
            return;
        };
        let text = |k: &str| values.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let result = match action {
            "hdr_save" => {
                self.pending.push(Pending::Ui(crate::menus::UiAction::SaveFile));
                return;
            }
            "hdr_set" => {
                let key = text("key");
                if key.trim().is_empty() {
                    return;
                }
                let params = json!({ "key": key, "value": text("value"), "comment": text("comment"), "delete": false });
                // The window of a step of the history: Set changes that step.
                if let Some(done) = self.apply_edit(id, "header_edit", &params, self.background_jobs) {
                    if let Err(e) = done {
                        self.session.log(LogLevel::Error, format!("Header Editor: {e}"));
                    }
                    return;
                }
                self.session.apply(doc, "header_edit", &params)
            }
            "hdr_delete" => {
                let key = text("_sel");
                if key.is_empty() {
                    return;
                }
                self.session.apply(doc, "header_edit", &json!({ "key": key, "value": "", "comment": "", "delete": true }))
            }
            _ if values.get("from").and_then(Value::as_u64).is_none() => {
                self.session.log(LogLevel::Warning, "No other open images to import from.");
                return;
            }
            _ => match self.resolve_views("header_import", json!({ "from": values.get("from").cloned().unwrap_or(Value::Null) })) {
                Ok(v) => self.session.apply(doc, "header_import", &v),
                Err(e) => {
                    self.session.log(LogLevel::Error, format!("Import Header: {e}"));
                    return;
                }
            },
        };
        match result {
            Ok(out) => {
                for m in out.messages {
                    self.session.log(LogLevel::Info, m);
                }
                self.after_geometry_change(doc);
            }
            Err(e) => self.session.log(LogLevel::Error, format!("Header Editor: {e}")),
        }
    }

    /// `CropRotateDialog::onBatchApply`: the rectangle and the angle of the dialog on every open
    /// image. True when the rectangle and the angle were cleared, as after Apply.
    pub(crate) fn batch_crop(&mut self, values: &mut Value) -> bool {
        if self.must_wait() {
            return false;
        }
        if !crop_drawn(values) {
            self.session.log(LogLevel::Warning, "Draw the crop on the image or type its size first.");
            return false;
        }
        let docs: Vec<(u64, [usize; 2], String)> =
            self.session.docs.iter().map(|d| (d.id, [d.image.width(), d.image.height()], d.title.clone())).collect();
        let mut done = 0usize;
        for (doc, size, title) in docs {
            if crop_outside(values, size) {
                self.session.log(LogLevel::Warning, format!("Batch Crop: the rectangle is outside {title}, which is left as it is"));
                continue;
            }
            match self.session.apply(doc, "crop_rotate", values) {
                Ok(_) => {
                    self.after_geometry_change(doc);
                    done += 1;
                }
                Err(e) => self.session.log(LogLevel::Error, format!("Batch Crop: {e}")),
            }
        }
        self.session.log(LogLevel::Success, format!("Batch Crop applied to {done} images."));
        if done > 0 {
            clear_crop(values);
        }
        done > 0
    }

    /// "Refresh List" of the Align Channels dialog (`AlignChannelsDialog::refreshList`): the combos
    /// are rebuilt from the open views on every frame, so what the button does is drop the
    /// selections of the views that have been closed and report the list it sees now.
    fn refresh_align(&mut self, ui: &egui::Ui, id: u64, values: &mut Value) -> bool {
        let status = egui::Id::unique(("tstar.slot.status", id));
        let open: Vec<u64> = self.session.docs.iter().map(|d| d.id).collect();
        let mut dropped = 0usize;
        if let Some(map) = values.as_object_mut() {
            for k in ["file", "t1", "t2", "t3"] {
                let gone = map.get(k).and_then(Value::as_u64).is_some_and(|d| !open.contains(&d));
                if gone {
                    map.remove(k);
                    dropped += 1;
                }
            }
        }
        let total = open.len();
        let text = if dropped == 0 {
            crate::l10n::t_dyn(&format!("{} view(s) available.", total)).into_owned()
        } else {
            crate::l10n::t_dyn(&format!("{} view(s) available, {} closed view(s) dropped.", total, dropped)).into_owned()
        };
        ui.data_mut(|d| d.insert_temp(status, text));
        dropped > 0
    }

    /// "Refresh" of the Continuum Subtraction dialog: the same pruning of the sixteen file slots
    /// (a view used as a narrowband or continuum source and then closed) plus the count of the
    /// images the dialog holds now.
    fn refresh_continuum(&mut self, ui: &egui::Ui, id: u64, values: &mut Value) -> bool {
        let status = egui::Id::unique(("tstar.slot.status", id));
        let open: Vec<u64> = self.session.docs.iter().map(|d| d.id).collect();
        let slots = [
            "ha", "ha_sl", "sii", "sii_sl", "oiii", "oiii_sl", "hao3", "hao3_sl", "s2o3", "s2o3_sl", "red", "red_sl", "green", "green_sl",
            "osc", "osc_sl",
        ];
        let mut dropped = 0usize;
        let mut loaded = 0usize;
        if let Some(map) = values.as_object_mut() {
            for k in slots {
                match map.get(k) {
                    Some(Value::Number(n)) if n.as_u64().is_some_and(|d| !open.contains(&d)) => {
                        map.remove(k);
                        dropped += 1;
                    }
                    Some(Value::Number(_)) => loaded += 1,
                    Some(Value::String(p)) if !p.is_empty() => loaded += 1,
                    _ => {}
                }
            }
        }
        let text = if dropped == 0 {
            crate::l10n::t_dyn(&format!("{} image(s) loaded.", loaded)).into_owned()
        } else {
            crate::l10n::t_dyn(&format!("{} image(s) loaded, {} closed view(s) dropped.", loaded, dropped)).into_owned()
        };
        ui.data_mut(|d| d.insert_temp(status, text));
        dropped > 0
    }

    pub(crate) fn align_run(&mut self, ui: &egui::Ui, id: u64, values: &Value) {
        let status = egui::Id::unique(("tstar.slot.status", id));
        let say = |ui: &egui::Ui, text: String| ui.data_mut(|d| d.insert_temp(status, text));
        let doc = |k: &str| values.get(k).and_then(Value::as_u64);
        let edits = self.history_edit.is_some_and(|e| e.window == id);
        if edits && values.get("align_mode").and_then(Value::as_str) != Some("channels") {
            say(ui, crate::l10n::t("This window changes a step of the history: it works on the channels of its image.").to_string());
            return;
        }
        // The channels of one colour image: `rgbalign` on the chosen reference channel.
        if values.get("align_mode").and_then(Value::as_str) == Some("channels") {
            let Some(target) = doc("rgb_view").filter(|d| self.session.doc(*d).is_some()) else {
                say(ui, "Select a color image.".into());
                return;
            };
            let (method, reference) = (crate::aligncorners::method_of(values), crate::aligncorners::reference_of(values));
            let mut params = json!({ "method": method, "reference": reference });
            let moves = crate::aligncorners::moves_of(values);
            if moves.iter().flatten().any(|v| *v != 0.0) {
                params["adjust"] = json!(moves);
            }
            if let Some(done) = self.apply_edit(id, "rgbalign", &params, self.background_jobs) {
                if let Err(e) = done {
                    say(ui, e);
                }
                return;
            }
            if self.background_jobs {
                if let Err(e) = self.spawn_tool_job(id, target, "rgbalign".into(), "Align Channels".into(), params, false, None, None) {
                    say(ui, e);
                }
                return;
            }
            match self.session.apply(target, "rgbalign", &params) {
                Ok(out) => {
                    for m in &out.messages {
                        self.session.log(LogLevel::Info, m.clone());
                    }
                    say(ui, out.messages.last().cloned().unwrap_or_default());
                }
                Err(e) => {
                    self.session.log(LogLevel::Error, format!("Align Channels: {e}"));
                    say(ui, e.to_string());
                }
            }
            return;
        }
        let Some(reference) = doc("file").and_then(|d| self.session.doc(d)).map(|d| (d.id, d.image.clone())) else {
            say(ui, "Select a valid reference image.".into());
            return;
        };
        let targets: Vec<u64> = ["1", "2", "3"]
            .iter()
            .filter(|n| values.get(format!("c{n}")).and_then(Value::as_bool).unwrap_or(**n == "1"))
            .filter_map(|n| doc(&format!("t{n}")))
            .filter(|t| *t != reference.0 && self.session.doc(*t).is_some())
            .collect();
        if targets.is_empty() {
            say(ui, "Select at least one image to align, different from the reference.".into());
            return;
        }
        if self.must_wait() {
            return;
        }
        let dir = astrot_core::scratch::views();
        let path = dir.join(format!("align{id}-ref.fit"));
        let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
        let written = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|()| astrot_io::save(&path, &reference.1, &opts).map_err(|e| e.to_string()));
        if let Err(e) = written {
            say(ui, e);
            return;
        }
        let params = json!({
            "file": path.to_string_lossy(),
            "rotation": values.get("rotation").and_then(Value::as_bool).unwrap_or(true),
            "scale": values.get("scale").and_then(Value::as_bool).unwrap_or(false),
            "sigma": values.get("sigma").and_then(Value::as_f64).unwrap_or(4.0),
        });
        let images = targets.into_iter().filter_map(|t| self.session.doc(t).map(|d| (t, d.image.clone()))).collect();
        self.start_alignment(ui.ctx(), id, images, params);
    }

    /// The image a slot of a channel dialog holds: an open view or a file.
    fn slot_image(&mut self, v: Option<&Value>) -> Option<astrot_core::Image> {
        match v? {
            Value::Number(n) => n.as_u64().and_then(|d| self.session.doc(d)).map(|d| d.image.clone()),
            Value::String(path) if !path.is_empty() => {
                let read = astrot_io::load(path);
                read.map_err(|e| self.session.log(LogLevel::Error, format!("{path}: {}", plain_error(&e.to_string())))).ok()
            }
            _ => None,
        }
    }

    /// `extractFromComposite`: the R channel of HaO3 / S2O3 fills the Ha / SII slot, its G channel
    /// the OIII slot (averaged with what is already there).
    fn continuum_composite(&mut self, ui: &egui::Ui, id: u64, form: &mut crate::tstar_dialogs::Form, composite: &str, starless: bool) {
        use crate::tstar_dialogs::slot_label_id;
        let key = format!("{}{}", composite.to_lowercase(), if starless { "_sl" } else { "" });
        let status = egui::Id::unique(("tstar.slot.status", id));
        let Some(img) = self.slot_image(form.values.get(&key)) else { return };
        if img.channels() < 3 {
            ui.data_mut(|d| {
                d.insert_temp(status, format!("{composite} expects a 3-channel color image (R=emission, G=OIII). Cannot extract channels."))
            });
            return;
        }
        let (w, h) = (img.width(), img.height());
        let plane = |c: usize| img.plane(c).map(<[f32]>::to_vec).unwrap_or_default();
        let (red, green) = (plane(0), plane(1));
        let (nb_key, nb_name) = if composite == "HaO3" { ("ha", "Ha") } else { ("sii", "SII") };
        let suffix = if starless { "_sl" } else { "" };
        let tail = if starless { " (starless)" } else { "" };
        if let Ok(path) = Self::write_channel(id, &format!("{nb_key}{suffix}"), &img, red) {
            form.set(&format!("{nb_key}{suffix}"), json!(path));
            let text = if starless { format!("{nb_name} from {composite} (starless)") } else { format!("{nb_name} from {composite} [R]") };
            ui.data_mut(|d| d.insert_temp(slot_label_id(id, &format!("{nb_key}{suffix}")), text));
        }
        let oiii_key = format!("oiii{suffix}");
        let existing = self.slot_image(form.values.get(&oiii_key)).filter(|o| o.width() == w && o.height() == h);
        let (merged, label) = match existing.and_then(|o| o.plane(0).map(<[f32]>::to_vec)) {
            Some(old) => (old.iter().zip(&green).map(|(a, b)| (a + b) * 0.5).collect(), format!("OIII from {composite} (averaged){tail}")),
            None => (green, format!("OIII from {composite}{tail}")),
        };
        if let Ok(path) = Self::write_channel(id, &oiii_key, &img, merged) {
            form.set(&oiii_key, json!(path));
            ui.data_mut(|d| d.insert_temp(slot_label_id(id, &oiii_key), label));
        }
        ui.data_mut(|d| d.insert_temp(status, format!("Loaded {composite}")));
    }

    /// The composite slots are split as soon as an image is there (a view or a picked file).
    fn continuum_sync(&mut self, ui: &egui::Ui, id: u64, form: &mut crate::tstar_dialogs::Form) -> bool {
        let mut changed = false;
        for (key, composite, starless) in
            [("hao3", "HaO3", false), ("hao3_sl", "HaO3", true), ("s2o3", "S2O3", false), ("s2o3_sl", "S2O3", true)]
        {
            let revision = form.values.get(key).and_then(Value::as_u64).and_then(|d| self.session.doc(d)).map(|d| d.revision);
            let chosen = form.values.get(key).filter(|v| !v.is_null()).map(Value::to_string).unwrap_or_default();
            // a view is split again when its image changes
            let sig = revision.map_or(chosen.clone(), |r| format!("{chosen} r{r}"));
            let seen = egui::Id::unique(("tstar.cont.sig", id, key.to_string()));
            let last: String = ui.data(|d| d.get_temp(seen)).unwrap_or_default();
            if sig != last {
                ui.data_mut(|d| d.insert_temp(seen, sig.clone()));
                if !sig.is_empty() {
                    self.continuum_composite(ui, id, form, composite, starless);
                    changed = true;
                }
            }
        }
        changed
    }

    /// `ContinuumSubtractionDialog::getContinuumForFilter`: Ha and SII use the red source, OIII the
    /// green one; the OSC frame stands in when the dedicated slot is empty.
    fn continuum_for(&mut self, form: &Value, filter: &str, starless: bool) -> Option<astrot_core::Image> {
        let sl = if starless { "_sl" } else { "" };
        let direct = if filter == "OIII" { "green" } else { "red" };
        if let Some(img) = self.slot_image(form.get(format!("{direct}{sl}"))) {
            return Some(img);
        }
        let osc = self.slot_image(form.get(format!("osc{sl}")))?;
        if osc.channels() < 3 {
            return None;
        }
        let c = usize::from(filter == "OIII");
        let (w, h) = (osc.width(), osc.height());
        astrot_core::Image::from_planar(w, h, 1, osc.plane(c)?.to_vec()).ok()
    }

    /// `onExecute`: for Ha, SII and OIII the starry pair runs the full pipeline and its recipe goes
    /// to the starless pair; every result opens as `<name> (starry)_ContSub` / `(starless)_ContSub`.
    /// The pairs are checked here and processed by [`crate::continuumjob`].
    fn continuum_run(&mut self, ui: &egui::Ui, id: u64, values: &Value) {
        let status = egui::Id::unique(("tstar.slot.status", id));
        let say = |ui: &egui::Ui, text: String| ui.data_mut(|d| d.insert_temp(status, text));
        if self.engine_busy() {
            self.session.log(LogLevel::Warning, "Another command is running: wait for it to finish.");
            return;
        }
        let num = |k: &str, d: f64| values.get(k).and_then(Value::as_f64).unwrap_or(d);
        let on = |k: &str, d: bool| values.get(k).and_then(Value::as_bool).unwrap_or(d);
        let params = json!({
            "q": num("q", 1.0),
            "linear": on("linear", true),
            "contrast": num("contrast", 0.5),
            "denoise": on("denoise", false),
        });
        let mut passes = Vec::new();
        for (name, key) in [("Ha", "ha"), ("SII", "sii"), ("OIII", "oiii")] {
            for (label, suffix, starless) in [("starry", "", false), ("starless", "_sl", true)] {
                let Some(nb) = self.slot_image(values.get(format!("{key}{suffix}"))) else { continue };
                let Some(cont) = self.continuum_for(values, name, starless) else { continue };
                if nb.width() != cont.width() || nb.height() != cont.height() {
                    say(
                        ui,
                        format!(
                            "{name} {label}: NB ({}x{}) and Continuum ({}x{}) dimensions must match.",
                            nb.width(),
                            nb.height(),
                            cont.width(),
                            cont.height()
                        ),
                    );
                    return;
                }
                passes.push(crate::continuumjob::Pass { name, starless, nb, cont, params: params.clone() });
            }
        }
        if passes.is_empty() {
            say(ui, "Load at least one NB filter + matching continuum (or OSC).".into());
            return;
        }
        self.start_continuum(ui.ctx(), id, passes);
    }

    /// A channel of `of` for a narrowband dialog as a temporary file (the value of `ha`, `oiii` or
    /// `sii`), with the header of the image: the result takes it.
    fn write_channel(id: u64, name: &str, of: &astrot_core::Image, data: Vec<f32>) -> Result<String, String> {
        let dir = astrot_core::scratch::views();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("channel{id}-{name}.fit"));
        let mut img = of.with_data(of.width(), of.height(), 1, data).map_err(|e| e.to_string())?;
        // the profile is the one of three channels
        img.meta.icc_profile = None;
        let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
        astrot_io::save(&path, &img, &opts).map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// The buttons of the narrowband dialogs that need the images: the OSC extractions, the import
    /// of a mapped RGB view, Clear and "Push as New View". Returns true when the values changed.
    fn channel_action(
        &mut self,
        ui: &egui::Ui,
        id: u64,
        command: &str,
        target: Option<u64>,
        form: &mut crate::tstar_dialogs::Form,
    ) -> bool {
        use crate::tstar_dialogs::slot_label_id;
        let synced = command == "continuum_subtract" && self.continuum_sync(ui, id, form);
        let Some(action) = form.action else { return synced };
        let arg = form.arg.clone().unwrap_or_default();
        let status_id = egui::Id::unique(("tstar.slot.status", id));
        let set_status = |ui: &egui::Ui, text: String| ui.data_mut(|d| d.insert_temp(status_id, text));
        let set_label = |ui: &egui::Ui, which: &str, text: String| ui.data_mut(|d| d.insert_temp(slot_label_id(id, which), text));
        let mut changed = synced;
        match action {
            "extract_osc" => {
                let (which, doc) = arg.split_once('|').unwrap_or((&arg, ""));
                let Some(d) = doc.parse::<u64>().ok().and_then(|d| self.session.doc(d)) else { return false };
                let (w, h, c) = (d.image.width(), d.image.height(), d.image.channels());
                if c < 3 {
                    set_status(ui, "OSC requires an RGB image.".into());
                    return false;
                }
                let red = d.image.plane(0).map(<[f32]>::to_vec).unwrap_or_default();
                let gb: Vec<f32> = match (d.image.plane(1), d.image.plane(2)) {
                    (Some(g), Some(b)) => crate::parx::collect_range(g.len(), |i| (g[i] + b[i]) * 0.5),
                    _ => Vec::new(),
                };
                // OSC1 = Ha/OIII (Ha from R), OSC2 = SII/OIII (SII from R); OIII from (G+B)/2.
                let first = if which == "OSC1" { ("ha", "Ha") } else { ("sii", "SII") };
                match (Self::write_channel(id, first.0, &d.image, red), Self::write_channel(id, "oiii", &d.image, gb)) {
                    (Ok(a), Ok(b)) => {
                        form.set(first.0, json!(a));
                        form.set("oiii", json!(b));
                        set_label(ui, first.1, format!("From {which} R"));
                        set_label(ui, "OIII", format!("From {which} G+B"));
                        set_label(ui, which, format!("Extracted from View ({w}x{h})"));
                        set_status(ui, format!("{which} loaded."));
                        changed = true;
                    }
                    (Err(e), _) | (_, Err(e)) => {
                        set_status(ui, e);
                    }
                }
            }
            "import_mapped" => {
                if let Some(idx) = ["SHO", "HSO", "HOS", "HOO"].iter().position(|s| *s == arg) {
                    form.set("scenario", json!(idx));
                    changed = true;
                }
                let Some(d) = target.and_then(|t| self.session.doc(t)) else {
                    set_status(ui, "Select an RGB mapped view first.".into());
                    return changed;
                };
                if d.image.channels() < 3 {
                    set_status(ui, "Import requires an RGB mapped composite (3-channel).".into());
                    return changed;
                }
                let plane = |c: usize| d.image.plane(c).map(<[f32]>::to_vec).unwrap_or_default();
                let (r, g, b) = (plane(0), plane(1), plane(2));
                // SHO: R=SII G=Ha B=OIII; HSO: R=Ha G=SII B=OIII; HOS: R=Ha G=OIII B=SII; HOO: R=Ha, OIII=(G+B)/2.
                let (ha, oiii, sii) = match arg.as_str() {
                    "SHO" => (g, b, Some(r)),
                    "HSO" => (r, b, Some(g)),
                    "HOS" => (r, g, Some(b)),
                    _ => {
                        let mean = crate::parx::collect_range(g.len(), |i| (g[i] + b[i]) * 0.5);
                        (r, mean, None)
                    }
                };
                let written = (Self::write_channel(id, "ha", &d.image, ha), Self::write_channel(id, "oiii", &d.image, oiii));
                if let (Ok(a), Ok(b)) = written {
                    form.set("ha", json!(a));
                    form.set("oiii", json!(b));
                    let text = format!("From {arg} import");
                    set_label(ui, "Ha", text.clone());
                    set_label(ui, "OIII", text.clone());
                    match sii.map(|s| Self::write_channel(id, "sii", &d.image, s)) {
                        Some(Ok(p)) => {
                            form.set("sii", json!(p));
                            set_label(ui, "SII", text);
                        }
                        _ => {
                            if let Some(m) = form.values.as_object_mut() {
                                m.remove("sii");
                            }
                            ui.data_mut(|d| d.remove::<String>(slot_label_id(id, "SII")));
                        }
                    }
                    set_status(ui, format!("Imported {arg} view -> channels split."));
                    changed = true;
                }
            }
            "clear_channels" => {
                if let Some(m) = form.values.as_object_mut() {
                    for k in ["ha", "oiii", "sii", "osc"] {
                        m.remove(k);
                    }
                }
                ui.data_mut(|d| {
                    for w in ["Ha", "OIII", "SII", "OSC", "OSC1", "OSC2"] {
                        d.remove::<String>(slot_label_id(id, w));
                    }
                });
                set_status(ui, "Cleared.".into());
                changed = true;
            }
            "push_new_view" => {
                if self.must_wait() {
                    return changed;
                }
                match self.resolve_views(command, form.values.clone()) {
                    Ok(v) => {
                        let values = self.normalize_lists(command, v);
                        self.start_new_view(ui.ctx(), id, target, command, values, &arg);
                    }
                    Err(e) => {
                        set_status(ui, e);
                    }
                }
            }
            _ => {}
        }
        changed
    }

    /// The nine crops of the Aberration Inspector (`updatePanels`): 20 % of the shorter side, at
    /// least 10 px, clamped inside the image, auto-stretched and fitted in their 140 px panels.
    /// The outcome of `command` on the document `doc`, computed once per revision of the image
    /// and per `line` on a worker thread; `None` while it runs.
    /// The AAVSO batch of the Magnitude Tool: rows of the last measurement, deletion, export.
    fn aavso_action(&mut self, ui: &egui::Ui, id: u64, target: Option<u64>, action: &str, form: &mut crate::tstar_dialogs::Form) {
        let text = |form: &crate::tstar_dialogs::Form, k: &str| {
            form.values.get(k).and_then(Value::as_str).map(str::trim).unwrap_or("").to_string()
        };
        let mut rows: Vec<Value> = form.values.get("av_rows").and_then(Value::as_array).cloned().unwrap_or_default();
        let report = |msg: String, ok: bool| (if ok { LogLevel::Info } else { LogLevel::Warning }, msg);
        let (level, msg) = match action {
            "aavso_add" => {
                let last = ui
                    .data(|d| d.get_temp::<String>(crate::regioncanvas::line_id(id)))
                    .zip(target)
                    .and_then(|(line, doc)| self.analysis(ui, id, doc, line))
                    .and_then(Result::ok)
                    .map(|d| d["object"]["aavso"].clone())
                    .filter(|v| !v.is_null());
                match last {
                    None => report("AAVSO: measure a region first.".into(), false),
                    Some(last) if !last["ra"].as_f64().is_some_and(f64::is_finite) => {
                        report("AAVSO: no target coordinates (need a WCS). Plate-solve the image first.".into(), false)
                    }
                    Some(last) => {
                        let num = |s: String| s.parse::<f64>().ok();
                        let jd = num(text(form, "av_jd")).or(last["jd"].as_f64());
                        let star = text(form, "av_starid");
                        let kname =
                            Some(text(form, "av_kname")).filter(|s| !s.is_empty()).or(last["check"]["name"].as_str().map(str::to_string));
                        let kmag = num(text(form, "av_kmag")).or(last["check"]["vmag"].as_f64());
                        let amass = num(text(form, "av_airmass")).or(last["amass"].as_f64());
                        let filt = Some(text(form, "av_filter")).filter(|s| !s.is_empty());
                        if star.is_empty() {
                            report("AAVSO: give the STARID of the target.".into(), false)
                        } else if let Some(jd) = jd {
                            match astrot_engine::aavso_rows(
                                &last,
                                &star,
                                filt.as_deref(),
                                kname.as_deref().unwrap_or("na"),
                                kmag,
                                amass,
                                jd,
                            ) {
                                Ok(new) => {
                                    let n = new.len();
                                    rows.extend(new.into_iter().map(|r| serde_json::to_value(r).unwrap_or(Value::Null)));
                                    // the fields show what the rows carry
                                    for (k, v) in [("av_kname", kname.unwrap_or_default()), ("av_jd", format!("{jd:.5}"))] {
                                        form.set(k, json!(v));
                                    }
                                    if let Some(m) = kmag {
                                        form.set("av_kmag", json!(format!("{m:.3}")));
                                    }
                                    report(format!("Added {n} row(s) for {star}. Batch now has {} row(s).", rows.len()), true)
                                }
                                Err(e) => report(format!("AAVSO: {e}"), false),
                            }
                        } else {
                            report("AAVSO: no DATE-OBS in the header: give the Julian Date of mid-exposure.".into(), false)
                        }
                    }
                }
            }
            "aavso_delete" => {
                let sel: Vec<bool> = form
                    .values
                    .get("av_sel")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(|v| v.as_bool().unwrap_or(false)).collect())
                    .unwrap_or_default();
                let mut k = 0;
                rows.retain(|_| {
                    k += 1;
                    !sel.get(k - 1).copied().unwrap_or(false)
                });
                form.set("av_sel", json!([]));
                (LogLevel::Info, format!("Batch now has {} row(s).", rows.len()))
            }
            "aavso_clear" => {
                rows.clear();
                (LogLevel::Info, "Batch cleared.".to_string())
            }
            _ => {
                let parsed: Vec<astrot_engine::AavsoRow> = rows.iter().filter_map(|r| serde_json::from_value(r.clone()).ok()).collect();
                let mut names: Vec<&str> = parsed.iter().map(|r| r.name.as_str()).collect();
                names.sort_unstable();
                names.dedup();
                // the observer code of the last export when the field is empty
                let remembered = self.session.engine.prefs.get("aavso.observer_code").cloned().unwrap_or_default();
                let code = Some(text(form, "av_obscode")).filter(|s| !s.is_empty()).unwrap_or(remembered).to_uppercase();
                let default_out = format!("{}_aavso.txt", names.first().copied().unwrap_or("target").replace(' ', "_"));
                let typed = Some(text(form, "av_out")).filter(|s| !s.is_empty());
                // QFileDialog.getSaveFileName("Save AAVSO File", "Text files (*.txt *.dat *.csv)") in the
                // application; the File field for the headless host and the tests
                let out = if self.native_dialogs && typed.is_none() && !parsed.is_empty() && names.len() == 1 && !code.is_empty() {
                    let picked = match crate::filedlg::save_text(crate::l10n::t("Save AAVSO File"), &default_out) {
                        crate::filedlg::Shown::Done(picked) => picked.into_iter().next(),
                        // A dialog that answers later: the export runs again with the file picked.
                        later => {
                            self.file_dialog(later, Box::new(move |app, chosen| app.aavso_resume(id, chosen)));
                            None
                        }
                    };
                    match picked {
                        Some(p) => p,
                        None => {
                            form.set("av_rows", Value::Array(rows));
                            return;
                        }
                    }
                } else {
                    typed.unwrap_or(default_out)
                };
                if parsed.is_empty() {
                    report("Batch is empty.".into(), false)
                } else if names.len() > 1 {
                    report(
                        format!(
                            "This batch mixes STARIDs: {}. AAVSO Extended files are per-target. Export one target at a time (delete the others first).",
                            names.join(", ")
                        ),
                        false,
                    )
                } else if code.is_empty() {
                    report("AAVSO: give the observer code.".into(), false)
                } else {
                    match astrot_engine::aavso_extended(&parsed, &code) {
                        Ok(body) => {
                            self.session.engine.prefs.insert("aavso.observer_code".into(), code.clone());
                            self.session.engine.save_preferences();
                            form.set("av_obscode", json!(code));
                            let path = self.session.engine.resolve(&out);
                            // open(path, "w"): text mode, CRLF line ends on Windows
                            let body = if cfg!(windows) { body.replace('\n', "\r\n") } else { body };
                            match astrot_core::atomic::save(&path, body) {
                                Ok(()) => {
                                    let text = crate::l10n::t("Wrote %1 row(s) \u{2192}\n%2\n\nOpen the AAVSO WebObs upload page now?")
                                        .replace("%1", &parsed.len().to_string())
                                        .replace("%2", &path.display().to_string());
                                    self.message_box = Some(crate::msgbox::MessageBox {
                                        title: crate::l10n::t("Export AAVSO").to_string(),
                                        text,
                                        buttons: vec![crate::msgbox::Answer::OpenWebObs, crate::msgbox::Answer::Close],
                                        topic: crate::msgbox::Topic::OpenUrl("https://apps.aavso.org/v2/data/submit/photometry/".into()),
                                    });
                                    report(format!("Wrote {} row(s) to {}", parsed.len(), path.display()), true)
                                }
                                Err(e) => report(format!("Failed to write file: {e}"), false),
                            }
                        }
                        Err(e) => report(format!("AAVSO: {e}"), false),
                    }
                }
            }
        };
        form.set("av_rows", Value::Array(rows));
        self.session.log(level, msg);
        self.show_console_temporarily(2.0);
    }

    /// The file the Save sheet of macOS picked for the AAVSO export: the export of the window runs
    /// again with it, at its next frame.
    pub(crate) fn aavso_resume(&mut self, window: u64, chosen: Vec<String>) {
        let Some(path) = chosen.into_iter().next() else { return };
        if let Some(WindowKind::Tool { values, .. }) = self.state.window_mut(window).map(|w| &mut w.kind) {
            values["av_resume"] = json!(path);
        }
    }

    pub(crate) fn analysis(&mut self, ui: &egui::Ui, id: u64, doc: u64, line: String) -> Option<Result<std::sync::Arc<Value>, String>> {
        self.analysis_of(ui, id, Some(doc), line)
    }

    /// [`Self::analysis`] for a command that may need no image.
    pub(crate) fn analysis_of(
        &mut self,
        ui: &egui::Ui,
        id: u64,
        doc: Option<u64>,
        line: String,
    ) -> Option<Result<std::sync::Arc<Value>, String>> {
        let revision = match doc {
            Some(d) => self.session.doc(d)?.revision,
            None => 0,
        };
        let key = format!("{line}:doc={doc:?}:rev={revision}");
        let entry = self.analyses.entry(id).or_default();
        if let Some((pending_key, rx)) = entry.pending.as_ref() {
            match rx.try_recv() {
                Ok(value) => {
                    entry.key = pending_key.clone();
                    entry.value = Some(value.map(std::sync::Arc::new));
                    entry.pending = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => entry.pending = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if entry.key != key && entry.pending.is_none() {
            let image = match doc {
                Some(d) => Some(self.session.doc(d)?.image.clone()),
                None => None,
            };
            let (tx, rx) = std::sync::mpsc::channel();
            let job = line.clone();
            std::thread::spawn(move || {
                let mut engine = astrot_engine::Engine::new();
                engine.image = image;
                let value = engine.exec_line(&job).map(|out| out.data.unwrap_or(Value::Null)).map_err(|e| e.to_string());
                let _ = tx.send(value);
            });
            if let Some(entry) = self.analyses.get_mut(&id) {
                entry.pending = Some((key.clone(), rx));
            }
        }
        let entry = self.analyses.get(&id)?;
        if entry.pending.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        if entry.key == key { entry.value.clone() } else { None }
    }

    /// The two panes of `DistortionGridDialog`: "Astrometric Distortion Grid" (the lines of the
    /// frame warped by the SIP displacement times the warp, red, on a dark scene, each node with
    /// its true residual in arc seconds, fitted to the pane) and the "Residual histogram" of the
    /// stars (30 bins, the figure of matplotlib).
    fn distortion_view(&mut self, ui: &mut egui::Ui, rect: egui::Rect, id: u64, target: Option<u64>, values: &Value) {
        let Some(doc) = target else { return };
        let grid = values.get("grid").and_then(Value::as_f64).unwrap_or(10.0).round().max(1.0) as i64;
        let amplify = values.get("amplify").and_then(Value::as_f64).unwrap_or(60.0);
        let outcome = self.analysis(ui, id, doc, format!("astrometric_distortion -grid={grid}"));
        let p = ui.painter().with_clip_rect(rect);
        let half = (rect.width() - 6.0) / 2.0;
        let left = egui::Rect::from_min_size(rect.min, egui::vec2(half, rect.height()));
        let right = egui::Rect::from_min_max(egui::pos2(left.max.x + 6.0, rect.min.y), rect.max);
        let title_h = 28.0;
        p.text(
            egui::pos2(left.center().x, left.min.y + title_h / 2.0),
            egui::Align2::CENTER_CENTER,
            crate::l10n::t("Astrometric Distortion Grid"),
            egui::FontId::proportional(20.0),
            Color32::WHITE,
        );
        let scene_rect = egui::Rect::from_min_max(egui::pos2(left.min.x, left.min.y + title_h), left.max);
        p.rect_filled(scene_rect, 0.0, Color32::from_rgb(30, 30, 30));
        let d = match outcome {
            None => {
                p.text(
                    scene_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    crate::l10n::t("Analyzing\u{2026}"),
                    egui::FontId::proportional(14.0),
                    Color32::LIGHT_GRAY,
                );
                return;
            }
            Some(Err(e)) => {
                let msg = e.rsplit("invalid parameter `astrometric_distortion`: ").next().unwrap_or(&e).to_string();
                p.text(
                    scene_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    crate::l10n::t(&msg),
                    egui::FontId::proportional(14.0),
                    Color32::from_rgb(255, 160, 160),
                );
                return;
            }
            Some(Ok(d)) => d,
        };
        let num = |v: &Value| v.as_f64().unwrap_or(0.0);
        let h = num(&d["height"]);
        let top_down = d["top_down"].as_bool().unwrap_or(false);
        // the scene of the reference is the frame as an array; a FITS frame is shown bottom up
        let place = |x: f64, y: f64, dx: f64, dy: f64| {
            let (sx, sy) = (x + dx * amplify, y + dy * amplify);
            if top_down { (sx, sy) } else { (sx, (h - 1.0) - sy) }
        };
        // `QGraphicsTextItem` of Arial 12 bold at scale 5, set at the node plus 4
        let label_px = 16.0 * 5.0;
        let mut paths: Vec<Vec<(f64, f64)>> = Vec::new();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut grow = |x: f64, y: f64| {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        };
        for line in d["lines"].as_array().into_iter().flatten() {
            let pts: Vec<(f64, f64)> =
                line.as_array().into_iter().flatten().map(|q| place(num(&q[0]), num(&q[1]), num(&q[2]), num(&q[3]))).collect();
            for &(x, y) in &pts {
                grow(x, y);
            }
            paths.push(pts);
        }
        let mut labels: Vec<((f64, f64), String)> = Vec::new();
        for node in d["nodes"].as_array().into_iter().flatten() {
            let (x, y) = place(num(&node[0]), num(&node[1]), num(&node[2]), num(&node[3]));
            let text = format!("{:.1}\"", num(&node[4]));
            let at = (x + 4.0, y + 4.0);
            grow(at.0, at.1);
            grow(at.0 + 0.6 * label_px * text.chars().count() as f64, at.1 + 1.2 * label_px);
            labels.push((at, text));
        }
        if x1 > x0 && y1 > y0 {
            // `fitInView(sceneRect, KeepAspectRatio)`
            let s = (f64::from(scene_rect.width()) / (x1 - x0)).min(f64::from(scene_rect.height()) / (y1 - y0));
            let off = egui::vec2((scene_rect.width() - ((x1 - x0) * s) as f32) / 2.0, (scene_rect.height() - ((y1 - y0) * s) as f32) / 2.0);
            let to = |(x, y): (f64, f64)| scene_rect.min + off + egui::vec2(((x - x0) * s) as f32, ((y - y0) * s) as f32);
            let pen = egui::Stroke::new(1.0, Color32::from_rgb(255, 100, 100));
            for pts in &paths {
                p.add(egui::Shape::line(pts.iter().map(|&q| to(q)).collect(), pen));
            }
            let font = egui::FontId::proportional(((label_px * s) as f32).max(6.0));
            for (at, text) in &labels {
                p.text(to(*at), egui::Align2::LEFT_TOP, text, font.clone(), Color32::from_rgb(200, 200, 200));
            }
        }
        // the figure of the histogram, as matplotlib draws it
        p.rect_filled(right, 0.0, Color32::WHITE);
        let edges: Vec<f64> = d["edges"].as_array().into_iter().flatten().map(num).collect();
        let counts: Vec<f64> = d["counts"].as_array().into_iter().flatten().map(num).collect();
        let axes = egui::Rect::from_min_max(right.min + egui::vec2(62.0, 34.0), right.max - egui::vec2(16.0, 48.0));
        let black = Color32::BLACK;
        let tick_font = egui::FontId::proportional(crate::theme::TEXT);
        p.text(
            egui::pos2(axes.center().x, right.min.y + 16.0),
            egui::Align2::CENTER_CENTER,
            crate::l10n::t("Residual histogram"),
            egui::FontId::proportional(14.0),
            black,
        );
        p.text(
            egui::pos2(axes.center().x, right.max.y - 14.0),
            egui::Align2::CENTER_CENTER,
            crate::l10n::t("Distortion (\u{2033})"),
            egui::FontId::proportional(crate::theme::TEXT),
            black,
        );
        let ylabel = crate::l10n::t("Number of stars");
        let galley = p.layout_no_wrap(ylabel.to_string(), egui::FontId::proportional(crate::theme::TEXT), black);
        let gs = galley.size();
        p.add(
            egui::epaint::TextShape::new(egui::pos2(right.min.x + 6.0, axes.center().y + gs.x / 2.0), galley, black)
                .with_angle(-std::f32::consts::FRAC_PI_2),
        );
        if edges.len() == counts.len() + 1 && !counts.is_empty() {
            // `margins(x=0.05)` of the axes, the counts from zero with 5% above the tallest bar
            let (lo, hi) = (edges[0], edges[edges.len() - 1]);
            let pad = (hi - lo) * 0.05;
            let (vx0, vx1) = (lo - pad, hi + pad);
            let top = counts.iter().copied().fold(0.0, f64::max).max(1.0) * 1.05;
            let fx = |x: f64| axes.min.x + ((x - vx0) / (vx1 - vx0)) as f32 * axes.width();
            let fy = |y: f64| axes.max.y - (y / top) as f32 * axes.height();
            let bar = Color32::from_rgb(0x1f, 0x77, 0xb4);
            for (k, &c) in counts.iter().enumerate() {
                if c <= 0.0 {
                    continue;
                }
                let r = egui::Rect::from_min_max(egui::pos2(fx(edges[k]), fy(c)), egui::pos2(fx(edges[k + 1]), fy(0.0)));
                p.rect_filled(r, 0.0, bar);
                p.rect_stroke(r, 0.0, egui::Stroke::new(1.0, black), egui::StrokeKind::Inside);
            }
            for t in nice_ticks(vx0, vx1, 6) {
                let x = fx(t);
                p.line_segment([egui::pos2(x, axes.max.y), egui::pos2(x, axes.max.y + 4.0)], egui::Stroke::new(1.0, black));
                p.text(egui::pos2(x, axes.max.y + 6.0), egui::Align2::CENTER_TOP, format_tick(t), tick_font.clone(), black);
            }
            for t in nice_ticks(0.0, top, 6) {
                let y = fy(t);
                p.line_segment([egui::pos2(axes.min.x - 4.0, y), egui::pos2(axes.min.x, y)], egui::Stroke::new(1.0, black));
                p.text(egui::pos2(axes.min.x - 6.0, y), egui::Align2::RIGHT_CENTER, format_tick(t), tick_font.clone(), black);
            }
        }
        p.rect_stroke(axes, 0.0, egui::Stroke::new(1.0, black), egui::StrokeKind::Middle);
    }

    fn aberration_panels(&mut self, ui: &mut egui::Ui, id: u64, target: Option<u64>) {
        let tiles: Vec<(String, egui::Rect)> = ui.data(|d| d.get_temp(egui::Id::unique(("tstar.aberr.tiles", id)))).unwrap_or_default();
        let Some((image, revision, doc)) = target.and_then(|d| self.session.doc(d)).map(|d| (d.image.clone(), d.revision, d.id)) else {
            return;
        };
        let (w, h, c) = (image.width(), image.height(), image.channels());
        if w == 0 || h == 0 {
            return;
        }
        let size = ((w.min(h) as f32 * 0.20) as usize).max(10);
        let half = size / 2;
        let xs = [half, w / 2, w.saturating_sub(half)];
        let ys = [half, h / 2, h.saturating_sub(half)];
        let options = astrot_stretch::display::DisplayOptions {
            mode: astrot_stretch::display::DisplayMode::AutoStretch,
            max_width: crate::app::MAX_VIEW_SIDE,
            max_height: crate::app::MAX_VIEW_SIDE,
            ..Default::default()
        };
        for (i, (_, rect)) in tiles.iter().enumerate() {
            let slot = (id.wrapping_mul(64) + i as u64) ^ (1u64 << 57);
            let key = format!("aberr:{doc}:{revision}:{size}");
            if self.aux_textures.get(&slot).is_none_or(|t| t.key != key) {
                let x0 = xs[i % 3].saturating_sub(half).min(w.saturating_sub(size));
                let y0 = ys[if image.meta.display_top_down { i / 3 } else { 2 - i / 3 }].saturating_sub(half).min(h.saturating_sub(size));
                let (cw, ch) = (size.min(w - x0), size.min(h - y0));
                let mut data = Vec::with_capacity(cw * ch * c);
                for plane in image.planes() {
                    for row in 0..ch {
                        let start = (y0 + row) * w + x0;
                        data.extend_from_slice(&plane[start..start + cw]);
                    }
                }
                let crop = image.with_data(cw, ch, c, data).ok();
                self.store_aux_texture_with(ui, slot, key, crop.as_ref(), &options);
            }
            if let Some(t) = self.aux_textures.get(&slot)
                && t.image_size[0] > 1
            {
                let [iw, ih] = t.image_size;
                let fit = (rect.width() / iw as f32).min(rect.height() / ih as f32);
                let shown = egui::Rect::from_center_size(rect.center(), egui::vec2(iw as f32 * fit, ih as f32 * fit));
                ui.painter().with_clip_rect(*rect).image(
                    t.tex.id(),
                    shown,
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
    }

    /// The inputs of a channel dialog at the size of a preview: every view parameter of the command
    /// becomes a file of at most `side` px (a view is taken at its proxy, a picked file is loaded
    /// first). Returns the parameters with the files and the first of the images.
    fn channel_inputs(&mut self, id: u64, tag: &str, command: &str, values: &Value, side: usize) -> Option<(Value, astrot_core::Image)> {
        let spec = self.session.engine.find(command)?;
        let dir = astrot_core::scratch::views();
        let _ = std::fs::create_dir_all(&dir);
        let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
        let mut params = values.clone();
        let mut first: Option<astrot_core::Image> = None;
        if let Some(m) = params.as_object_mut() {
            for key in ["show_preview", "high_res"] {
                m.remove(key);
            }
            for key in ["starless", "base"] {
                if let Some(doc) = m.remove(key).and_then(|v| v.as_u64()) {
                    first = self.session.doc(doc).and_then(|d| crate::mdi::proxy_image(&d.image, side));
                }
            }
        }
        for p in spec.params {
            let ParamKind::View { optional } = p.kind else { continue };
            let source = match values.get(p.key) {
                Some(Value::Number(n)) => n.as_u64().and_then(|d| self.session.doc(d)).map(|d| d.image.clone()),
                Some(Value::String(path)) if !path.is_empty() => astrot_io::load(path).ok(),
                _ => None,
            };
            match source.and_then(|img| crate::mdi::proxy_image(&img, side)) {
                Some(img) => {
                    let path = dir.join(format!("preview{id}-{tag}-{}.fit", p.key));
                    astrot_io::save(&path, &img, &opts).ok()?;
                    params[p.key] = json!(path.to_string_lossy());
                    first.get_or_insert(img);
                }
                None if optional => params[p.key] = Value::Null,
                None => return None,
            }
        }
        let params = self.normalize_lists(command, params);
        first.map(|img| (params, img))
    }

    /// The key a channel preview depends on: the values and the revisions of the views they name.
    fn channel_key(&self, command: &str, values: &Value) -> String {
        let revisions: Vec<(u64, u64)> = values
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
            .filter_map(Value::as_u64)
            .filter_map(|d| self.session.doc(d).map(|doc| (d, doc.revision)))
            .collect();
        format!("{command}:{values}:{revisions:?}")
    }

    /// An image as a texture of the aux store under `slot` (the key tells when it is stale).
    fn store_aux_texture(&mut self, ui: &egui::Ui, slot: u64, key: String, image: Option<&astrot_core::Image>) {
        let options = astrot_stretch::display::DisplayOptions {
            mode: astrot_stretch::display::DisplayMode::Linear,
            max_width: crate::app::MAX_VIEW_SIDE,
            max_height: crate::app::MAX_VIEW_SIDE,
            ..Default::default()
        };
        self.store_aux_texture_with(ui, slot, key, image, &options);
    }

    /// [`Self::store_aux_texture`] with the display options of the caller.
    pub(crate) fn store_aux_texture_with(
        &mut self,
        ui: &egui::Ui,
        slot: u64,
        key: String,
        image: Option<&astrot_core::Image>,
        options: &astrot_stretch::display::DisplayOptions,
    ) {
        self.aux_textures.remove(&slot);
        let rendered = image.map(|img| crate::viewcolor::render(img, options)).filter(|r| r.width > 0 && r.height > 0);
        // A FITS image has its row 0 at the bottom, as the engine shows it.
        let rendered = rendered.map(|mut r| {
            if image.is_some_and(|img| !img.meta.display_top_down) {
                r.rgba = r.rgba.chunks_exact(r.width * 4).rev().flatten().copied().collect();
            }
            r
        });
        let (dims, color) = match rendered {
            Some(r) => ([r.width, r.height], crate::mdi::color_image([r.width, r.height], &r.rgba)),
            // Nothing to show yet: the key still marks this state as computed.
            None => ([1, 1], egui::ColorImage::filled([1, 1], Color32::BLACK)),
        };
        let tex = ui.ctx().load_texture(format!("channel-{slot}"), color, egui::TextureOptions::LINEAR);
        self.aux_textures.insert(slot, crate::app::ViewTex { key, tex, image_size: dims, layers: None });
    }

    /// The preview of a channel dialog (`PerfectPaletteDialog::onCreatePalettes`): the command runs
    /// on the inputs at 2048 px (1024 with the high resolution of Image Blending off) and the result is painted on black with a 1 px #333 border, kept
    /// inside the label as `Qt::KeepAspectRatio` does. It runs again only when a value or one of the
    /// views changed.
    fn channel_preview(&mut self, ui: &mut egui::Ui, rect: egui::Rect, id: u64, command: &str, values: &Value) {
        ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
        ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, Color32::from_rgb(0x33, 0x33, 0x33)), egui::StrokeKind::Inside);
        let key = self.channel_key(command, values);
        let slot = id ^ (1u64 << 60);
        // The result that arrived, if any, with the key of its values.
        let mut arrived = None;
        if let Some((of, rx)) = self.preview_jobs.get(&id) {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                result => {
                    arrived = Some((of.clone(), result.ok().flatten()));
                    self.preview_jobs.remove(&id);
                }
            }
        }
        let of = arrived.as_ref().map(|(of, _)| of.clone()).or_else(|| self.aux_textures.get(&slot).map(|t| t.key.clone()));
        if of.is_none_or(|of| of != key) && !self.preview_jobs.contains_key(&id) {
            let flag = |k: &str| values.get(k).and_then(Value::as_bool).unwrap_or(true);
            let side = if command == "blend" && !flag("high_res") { 1024 } else { crate::mdi::PREVIEW_SIDE };
            let show = command != "blend" || flag("show_preview");
            match self.channel_inputs(id, "main", command, values, side) {
                Some((params, img)) if show && self.background_jobs => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let (command, wake) = (command.to_string(), self.repaint.clone());
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::mdi::in_background(|| {
                            let mut engine = astrot_engine::Engine::new();
                            engine.image = Some(img);
                            engine.exec_json(&command, &params).ok()?;
                            engine.image.take()
                        }));
                        if let Some(ctx) = wake {
                            ctx.request_repaint();
                        }
                    });
                    self.preview_jobs.insert(id, (key.clone(), rx));
                }
                Some((params, img)) if show => arrived = Some((key.clone(), self.session.run_on(img, command, &params).ok())),
                other => arrived = Some((key.clone(), other.map(|(_, img)| img))),
            }
        }
        if let Some((of, result)) = arrived {
            let before = self.aux_textures.get(&slot).map(|t| t.image_size);
            self.store_aux_texture(ui, slot, of, result.as_ref());
            // a preview of another size (the high resolution switched) keeps the picture in place
            if let (Some([w0, _]), Some([w1, _])) = (before, self.aux_textures.get(&slot).map(|t| t.image_size))
                && w0 > 1
                && w1 > 1
                && w0 != w1
            {
                let ratio = w0 as f32 / w1 as f32;
                ui.data_mut(|d| {
                    for k in ["tstar.view.zoom", "tstar.view.zoom_now"] {
                        let k = egui::Id::unique((k, id));
                        if let Some(z) = d.get_temp::<f32>(k) {
                            d.insert_temp(k, z * ratio);
                        }
                    }
                });
            }
        }
        let clipped = ui.painter().with_clip_rect(rect);
        let Some([iw, ih]) = self.aux_textures.get(&slot).map(|t| t.image_size).filter(|s| s[0] > 1) else {
            self.preview_sign(&clipped, rect, None, id, command, false);
            return;
        };
        let size = egui::vec2(iw as f32, ih as f32);
        let fit = (rect.width() / size.x).min(rect.height() / size.y);
        // the zoom is told in pixels of the images, not of their reduced copy
        let full = values.as_object().into_iter().flat_map(|m| m.values()).filter_map(Value::as_u64).find_map(|d| self.session.doc(d));
        crate::viewzoom::set_canvas_unit(ui, id, full.map_or(1.0, |d| size.x / d.image.width().max(1) as f32));
        let resp = ui.interact(rect, egui::Id::unique(("tstar.view.drag", id)), egui::Sense::drag());
        let (zoom, pan) = crate::viewzoom::canvas_view(ui, id, &resp, size, fit, (0.05, 40.0), resp.drag_delta(), false);
        // Past the pixels of the reduced copy the preview is worked out at full size.
        let sharp = slot ^ (1u64 << 57);
        let magnified = zoom * ui.ctx().pixels_per_point() > 1.0;
        if magnified {
            self.sharp_channel_preview(ui, id, sharp, command, values, &key);
        }
        let Some(t) = self
            .aux_textures
            .get(&sharp)
            .filter(|t| magnified && t.key == key && t.image_size[0] > 1)
            .or_else(|| self.aux_textures.get(&slot))
        else {
            return;
        };
        ui.painter().with_clip_rect(rect).image(
            t.tex.id(),
            egui::Rect::from_center_size(rect.center() + pan, size * zoom),
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        self.preview_sign(&clipped, rect, None, id, command, false);
    }

    /// The preview of a channel dialog at the full size of its images, worked out on a thread of
    /// its own and kept under `slot` with the key of the values it belongs to. The views it reads
    /// are written once per revision.
    fn sharp_channel_preview(&mut self, ui: &egui::Ui, id: u64, slot: u64, command: &str, values: &Value, key: &str) {
        let done = self.sharp_channels.get(&id).and_then(|s| s.job.as_ref()).and_then(|(k, rx)| match rx.try_recv() {
            Ok(image) => Some((k.clone(), image)),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some((k.clone(), None)),
        });
        if let Some((of, image)) = done {
            if let Some(s) = self.sharp_channels.get_mut(&id) {
                s.job = None;
            }
            if of == key {
                self.store_aux_texture(ui, slot, of, image.as_ref());
            }
        }
        let busy = self.sharp_channels.get(&id).is_some_and(|s| s.job.is_some());
        if busy || self.slider_drag || self.aux_textures.get(&slot).is_some_and(|t| t.key == key) {
            return;
        }
        let Some(spec) = self.session.engine.find(command) else { return };
        let dir = astrot_core::scratch::views();
        let mut params = values.clone();
        // the view the command starts from, then the ones it reads from files
        let mut own = None;
        if let Some(m) = params.as_object_mut() {
            m.remove("show_preview");
            m.remove("high_res");
            for k in ["starless", "base"] {
                own = m.remove(k).and_then(|v| v.as_u64()).map(|d| (k, d)).or(own);
            }
        }
        let mut views: Vec<(&'static str, u64)> = own.into_iter().collect();
        let mut first = None;
        for p in spec.params {
            let ParamKind::View { optional } = p.kind else { continue };
            match values.get(p.key) {
                Some(Value::Number(n)) if n.as_u64().is_some_and(|d| self.session.doc(d).is_some()) => {
                    let Some(d) = n.as_u64() else { return };
                    views.push((p.key, d));
                    first.get_or_insert(p.key);
                }
                Some(Value::String(path)) if !path.is_empty() => {
                    first.get_or_insert(p.key);
                }
                _ if optional => params[p.key] = Value::Null,
                _ => return,
            }
        }
        let mut save = Vec::new();
        let mut start = None;
        for (k, doc) in views {
            let Some(d) = self.session.doc(doc) else { return };
            let path = dir.join(format!("sharp{id}-{k}.fit"));
            let of = (doc, d.revision);
            let kept = self.sharp_channels.entry(id).or_default();
            if kept.files.get(k).is_none_or(|(o, p)| *o != of || !p.is_file()) {
                save.push((path.clone(), d.image.clone()));
                kept.files.insert(k, (of, path.clone()));
            }
            if own.is_some_and(|(o, _)| o == k) {
                start = Some(path);
            } else {
                params[k] = json!(path.to_string_lossy());
            }
        }
        let start = start.or_else(|| first.and_then(|k| params[k].as_str()).map(std::path::PathBuf::from));
        let Some(start) = start else { return };
        let params = self.normalize_lists(command, params);
        let run = command != "blend" || values.get("show_preview").and_then(Value::as_bool).unwrap_or(true);
        let (tx, rx) = std::sync::mpsc::channel();
        let (command, wake) = (command.to_string(), self.repaint.clone());
        std::thread::spawn(move || {
            let out = crate::mdi::in_background(|| {
                let _ = std::fs::create_dir_all(&dir);
                let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() };
                for (path, image) in &save {
                    astrot_io::save(path, image, &opts).ok()?;
                }
                let mut engine = astrot_engine::Engine::new();
                engine.image = Some(astrot_io::load(&start).ok()?);
                if run {
                    engine.exec_json(&command, &params).ok()?;
                }
                engine.image.take()
            });
            let _ = tx.send(out);
            if let Some(ctx) = wake {
                ctx.request_repaint();
            }
        });
        self.sharp_channels.entry(id).or_default().job = Some((key.to_string(), rx));
    }

    /// Lets go of the full size preview of a channel dialog and of the files it read.
    pub(crate) fn drop_sharp_channels(&mut self, id: u64) {
        let slot = id ^ (1u64 << 60);
        self.aux_textures.remove(&slot);
        self.aux_textures.remove(&(slot ^ (1u64 << 57)));
        if let Some(kept) = self.sharp_channels.remove(&id) {
            for (_, path) in kept.files.into_values() {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    /// The thumbnails of the palette tiles (`tstar.palette.tiles`, left by the dialog): each
    /// palette is rendered at 160 px with the current intensities and stretch and painted in the
    /// top of its tile; two a frame, so the dialog stays alive while they are computed.
    fn palette_thumbs(&mut self, ui: &mut egui::Ui, id: u64, command: &str, values: &Value) {
        let tiles: Vec<(String, egui::Rect)> = ui.data(|d| d.get_temp(egui::Id::unique(("tstar.palette.tiles", id)))).unwrap_or_default();
        let mut base = values.clone();
        if let Some(m) = base.as_object_mut() {
            m.remove("palette");
        }
        let family = self.channel_key(command, &base);
        let mut budget = 2;
        let mut pending = false;
        let mut inputs: Option<(Value, astrot_core::Image)> = None;
        for (i, (name, rect)) in tiles.iter().enumerate() {
            let slot = (id.wrapping_mul(64) + i as u64) ^ (1u64 << 58);
            let key = format!("{family}:{name}");
            if self.aux_textures.get(&slot).is_none_or(|t| t.key != key) {
                if budget == 0 {
                    pending = true;
                    continue;
                }
                budget -= 1;
                if inputs.is_none() {
                    inputs = self.channel_inputs(id, "thumb", command, values, 160);
                }
                let result = inputs.as_ref().and_then(|(params, img)| {
                    let mut p = params.clone();
                    p["palette"] = json!(name);
                    self.session.run_on(img.clone(), command, &p).ok()
                });
                self.store_aux_texture(ui, slot, key, result.as_ref());
            }
            let thumb = egui::Rect::from_min_max(rect.min + egui::vec2(3.0, 3.0), egui::pos2(rect.max.x - 3.0, rect.max.y - 22.0));
            ui.painter().rect_filled(thumb, 0.0, Color32::BLACK);
            if let Some(t) = self.aux_textures.get(&slot)
                && t.image_size[0] > 1
            {
                let [iw, ih] = t.image_size;
                let fit = (thumb.width() / iw as f32).min(thumb.height() / ih as f32);
                let shown = egui::Rect::from_center_size(thumb.center(), egui::vec2(iw as f32 * fit, ih as f32 * fit));
                ui.painter().with_clip_rect(thumb).image(
                    t.tex.id(),
                    shown,
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
        if pending {
            ui.ctx().request_repaint();
        }
    }

    /// The Blink Comparator on the frames of `dir` (of the sequence `seq`, or its images), for the
    /// Stacking window `window` when it comes from there.
    pub(crate) fn open_film(&mut self, dir: &str, seq: &str, window: Option<u64>) {
        let id = match self.open_tool("blink_comparator") {
            Ok(id) => id,
            Err(e) => {
                self.report_error(&e);
                return;
            }
        };
        if let Some(repaint) = &self.repaint {
            crate::film::forget(repaint, id);
        }
        if let Some(WindowKind::Tool { values, .. }) = self.state.window_mut(id).map(|w| &mut w.kind) {
            values["frames"] = json!(true);
            values["frames_dir"] = json!(dir);
            values["frames_home"] = json!(dir);
            values["frames_seq"] = json!(seq);
            values["frames_window"] = json!(window);
        }
    }

    /// `BlinkCanvas`: the shown view on #1a1a1a, the wheel zooming by 1.1 (0.05 to 100) and a left
    /// drag panning; "No Image" without a view. Each view keeps its own texture, so the blink does
    /// not render again.
    fn blink_canvas(&mut self, ui: &mut egui::Ui, rect: egui::Rect, id: u64, values: &Value) {
        ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(26, 26, 26));
        if values.get("frames").and_then(Value::as_bool).unwrap_or(false) {
            let ctx = ui.ctx().clone();
            match crate::film::picture(&ctx, id) {
                Ok((tex, size, top_down, marked)) => {
                    Self::blink_view(ui, rect, id, &tex, Vec2::new(size[0] as f32, size[1] as f32), top_down);
                    if marked {
                        ui.painter().rect_stroke(
                            rect,
                            0.0,
                            egui::Stroke::new(3.0, crate::theme::PALETTE.log_error),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                Err(text) => {
                    let font = egui::FontId::proportional(13.0);
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, font, Color32::WHITE);
                }
            }
            return;
        }
        let views: Vec<(u64, String)> = crate::parx::map_collect(&self.session.docs[..], |d| (d.id, d.title.clone()));
        let idx = crate::tstar_dialogs::blink_index(ui, id, values, self.time);
        let Some(doc) = crate::tstar_dialogs::blink_doc(values, if idx == 0 { "view1" } else { "view2" }, &views) else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                crate::l10n::t("No Image"),
                egui::FontId::proportional(13.0),
                Color32::WHITE,
            );
            return;
        };
        let Some(d) = self.session.doc(doc) else { return };
        let (src_w, src_h) = (d.image.width() as f32, d.image.height() as f32);
        let auto = values.get("autostretch").and_then(Value::as_bool).unwrap_or(false);
        let options = astrot_stretch::display::DisplayOptions {
            mode: if auto { astrot_stretch::display::DisplayMode::AutoStretch } else { astrot_stretch::display::DisplayMode::Linear },
            max_width: crate::app::MAX_VIEW_SIDE,
            max_height: crate::app::MAX_VIEW_SIDE,
            ..Default::default()
        };
        let slot = id ^ (1u64 << 62) ^ ((idx as u64) << 61);
        let top_down = d.image.meta.display_top_down;
        let key = format!("blink:{doc}:{}:{auto}", d.revision);
        if self.aux_textures.get(&slot).is_none_or(|t| t.key != key) {
            let rendered = crate::viewcolor::render(&d.image, &options);
            if rendered.width == 0 || rendered.height == 0 {
                return;
            }
            let dims = [rendered.width, rendered.height];
            let color = crate::mdi::color_image(dims, &rendered.rgba);
            let tex = ui.ctx().load_texture(format!("blink-{slot}"), color, egui::TextureOptions::LINEAR);
            self.aux_textures.insert(slot, crate::app::ViewTex { key, tex, image_size: dims, layers: None });
        }
        if let Some(tex) = self.aux_textures.get(&slot).map(|t| t.tex.clone()) {
            Self::blink_view(ui, rect, id, &tex, Vec2::new(src_w, src_h), top_down);
        }
    }

    /// A picture of `size` image pixels in the canvas, with its zoom and its pan.
    fn blink_view(ui: &mut egui::Ui, rect: egui::Rect, id: u64, tex: &egui::TextureHandle, size: Vec2, top_down: bool) {
        let (src_w, src_h) = (size.x, size.y);
        let fit = (rect.width() / src_w).min(rect.height() / src_h);
        let resp = ui.interact(rect, egui::Id::unique(("tstar.blink.canvas", id)), egui::Sense::drag());
        let (zoom, pan) = crate::viewzoom::canvas_view(ui, id, &resp, size, fit, (0.05, 100.0), resp.drag_delta(), false);
        let image_rect = egui::Rect::from_center_size(rect.center() + pan, Vec2::new(src_w * zoom, src_h * zoom));
        ui.painter().with_clip_rect(rect).image(tex.id(), image_rect, crate::theme::image_uv(top_down), Color32::WHITE);
    }

    /// The `QGraphicsView` of `CorrectionBrushDialog`: the working copy, the wheel zooming by 1.15
    /// (0.05 to 8), a right drag panning, the red circle of the radius under the cursor, and a left
    /// click healing there (`healAt`) with the engine `correction_brush` on the working copy.
    fn brush_canvas(&mut self, ui: &mut egui::Ui, rect: egui::Rect, id: u64, target: Option<u64>, values: &Value) {
        ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
        let Some(doc) = target else { return };
        if !self.brush.contains_key(&id) {
            let Some(d) = self.session.doc(doc) else { return };
            self.brush.insert(id, crate::app::BrushWork { image: d.image.clone(), undo: Vec::new(), redo: Vec::new(), version: 0 });
        }
        let Some(work) = self.brush.get(&id) else { return };
        let (src_w, src_h) = (work.image.width() as f32, work.image.height() as f32);
        if src_w <= 0.0 || src_h <= 0.0 {
            return;
        }
        // "Auto-stretch preview", "Target Median:" and "Linked channels".
        let auto = values.get("autostretch").and_then(Value::as_bool).unwrap_or(false);
        let median = values.get("target_median").and_then(Value::as_f64).unwrap_or(0.25) as f32;
        let linked = values.get("linked").and_then(Value::as_bool).unwrap_or(true);
        let options = astrot_stretch::display::DisplayOptions {
            mode: if auto { astrot_stretch::display::DisplayMode::AutoStretch } else { astrot_stretch::display::DisplayMode::Linear },
            linked,
            target_median: median,
            max_width: crate::app::MAX_VIEW_SIDE,
            max_height: crate::app::MAX_VIEW_SIDE,
            ..Default::default()
        };
        let top_down = work.image.meta.display_top_down;
        let key = format!("brush:{id}:{}:{options:?}", work.version);
        if self.aux_textures.get(&id).is_none_or(|t| t.key != key) {
            let rendered = crate::viewcolor::render(&work.image, &options);
            if rendered.width == 0 || rendered.height == 0 {
                return;
            }
            let dims = [rendered.width, rendered.height];
            let color = crate::mdi::color_image(dims, &rendered.rgba);
            let tex = ui.ctx().load_texture(format!("brush-{id}"), color, egui::TextureOptions::LINEAR);
            self.aux_textures.insert(id, crate::app::ViewTex { key, tex, image_size: dims, layers: None });
        }
        let fit = (rect.width() / src_w).min(rect.height() / src_h);
        let resp = ui.interact(rect, egui::Id::unique(("tstar.brush", id)), egui::Sense::click_and_drag());
        let moved = if resp.dragged_by(egui::PointerButton::Secondary) { resp.drag_delta() } else { Vec2::ZERO };
        let (zoom, pan) = crate::viewzoom::canvas_view(ui, id, &resp, Vec2::new(src_w, src_h), fit, (0.05, 8.0), moved, true);
        let image_rect = egui::Rect::from_center_size(rect.center() + pan, Vec2::new(src_w * zoom, src_h * zoom));
        if let Some(t) = self.aux_textures.get(&id) {
            ui.painter().with_clip_rect(rect).image(t.tex.id(), image_rect, crate::theme::image_uv(top_down), Color32::WHITE);
        }
        let radius = values.get("radius").and_then(Value::as_f64).unwrap_or(12.0) as f32;
        // The clone stamp: Ctrl+click sets the source; the first click after it fixes the offset
        // between the brush and the source, and every later click copies from that offset (the
        // aligned stamp of the reference). Both are held in view pixels of the working copy.
        let clone = values.get("method").and_then(Value::as_str) == Some("Clone");
        let source_key = egui::Id::unique(("tstar.brush.source", id));
        let offset_key = egui::Id::unique(("tstar.brush.offset", id));
        let source: Option<Vec2> = ui.data(|d| d.get_temp(source_key));
        let offset: Option<Vec2> = ui.data(|d| d.get_temp(offset_key));
        if let Some(pos) = resp.hover_pos() {
            ui.painter().with_clip_rect(rect).circle_stroke(pos, radius * zoom, egui::Stroke::new(1.0, Color32::RED));
            // The point the next click copies from.
            let from = match (offset, source) {
                (Some(off), _) => Some(image_rect.min + ((pos - image_rect.min) / zoom + off) * zoom),
                (None, Some(src)) => Some(image_rect.min + src * zoom),
                _ => None,
            };
            if clone && let Some(c) = from {
                let green = egui::Stroke::new(1.5, Color32::from_rgb(0x40, 0xe0, 0x60));
                let p = ui.painter().with_clip_rect(rect);
                p.circle_stroke(c, radius * zoom, green);
                p.line_segment([c - Vec2::new(6.0, 0.0), c + Vec2::new(6.0, 0.0)], green);
                p.line_segment([c - Vec2::new(0.0, 6.0), c + Vec2::new(0.0, 6.0)], green);
            }
        }
        let ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
        if clone
            && ctrl
            && resp.clicked_by(egui::PointerButton::Primary)
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let at = (pos - image_rect.min) / zoom;
            if at.x >= 0.0 && at.y >= 0.0 && at.x < src_w && at.y < src_h {
                ui.data_mut(|d| {
                    d.insert_temp(source_key, at);
                    d.remove::<Vec2>(offset_key);
                });
            }
        } else if resp.clicked_by(egui::PointerButton::Primary)
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let at = (pos - image_rect.min) / zoom;
            if at.x >= 0.0 && at.y >= 0.0 && at.x < src_w && at.y < src_h {
                let mut params = values.clone();
                params["x"] = json!(at.x as i64);
                params["y"] = json!(if top_down { at.y } else { src_h - at.y } as i64);
                if clone {
                    let off = match (offset, source) {
                        (Some(off), _) => off,
                        (None, Some(src)) => {
                            let off = src - at;
                            ui.data_mut(|d| d.insert_temp(offset_key, off));
                            off
                        }
                        (None, None) => {
                            self.session.log(
                                LogLevel::Warning,
                                "Correction Brush: Ctrl+click on the image sets the source of the clone stamp first.",
                            );
                            return;
                        }
                    };
                    let from = at + off;
                    if from.x < 0.0 || from.y < 0.0 || from.x >= src_w || from.y >= src_h {
                        self.session.log(LogLevel::Warning, "Correction Brush: the source of the clone stamp lies outside the image.");
                        return;
                    }
                    params["source"] = json!([from.x as i64, if top_down { from.y } else { src_h - from.y } as i64]);
                }
                // The table names the channels (`rgb`, `rg`, ...); the brush reads three flags.
                if let Some(name) = params.get("channels").and_then(Value::as_str) {
                    let n = name.to_ascii_lowercase();
                    let all = n == "rgb" || n == "all";
                    params["channels"] = json!([all || n.contains('r'), all || n.contains('g'), all || n.contains('b')]);
                }
                let before = self.brush.get(&id).map(|w| w.image.clone());
                if let Some(before) = before {
                    match self.session.run_on(before.clone(), "correction_brush", &params) {
                        Ok(after) => {
                            if let Some(w) = self.brush.get_mut(&id) {
                                w.undo.push(before);
                                w.redo.clear();
                                w.image = after;
                                w.version += 1;
                            }
                        }
                        Err(e) => self.session.log(LogLevel::Error, format!("Correction Brush: {e}")),
                    }
                }
            }
        }
    }

    /// Apply of the mosaic window: the selected images as they are in memory, on the worker thread;
    /// the mosaic opens as a new image.
    fn wcs_mosaic_apply(&mut self, id: u64, values: &Value, background: bool) -> Result<(), String> {
        let selected: Vec<u64> =
            values.get("selected").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
        if selected.len() < 2 {
            return Err("Insufficient valid images or missing anchor.".into());
        }
        let (mut frames, mut names) = (Vec::new(), Vec::new());
        for doc in &selected {
            let d = self.session.doc(*doc).ok_or("a selected image is closed")?;
            frames.push(d.image.clone());
            names.push(d.title.clone());
        }
        let reference =
            values.get("reference_doc").and_then(Value::as_u64).and_then(|r| selected.iter().position(|d| *d == r)).unwrap_or(0);
        let feather = values.get("feather").and_then(Value::as_u64).unwrap_or(100);
        let params = json!({ "files": names, "reference": reference, "feather": feather });
        let (command, title) = ("wcs_mosaic_builder".to_string(), "WCS Mosaic Builder".to_string());
        let doc = selected[reference];
        self.session.engine.mosaic_frames = frames;
        if background {
            let started = self.spawn_tool_job(id, doc, command, title, params, false, None, Some("Mosaic".into()));
            if started.is_err() {
                self.session.engine.mosaic_frames.clear();
            }
            return started;
        }
        let mut job = match self.session.prepare_apply(doc, &command, &params) {
            Ok(job) => job,
            Err(e) => {
                self.session.engine.mosaic_frames.clear();
                return Err(e.to_string());
            }
        };
        job.new_view = Some("Mosaic".into());
        let result = crate::session::ApplyJob::run(&mut self.session.engine, &job);
        let result = self.session.finish_apply(job, result);
        self.tool_applied(id, doc, command, title, params, false, None, result)
    }

    /// The key of what the objects of an Annotation Tool are placed from: the solution of the
    /// image (tangent point, reference pixel, matrix), its size and the ticked catalogues.
    fn annot_key(&self, doc: u64, values: &Value) -> Option<String> {
        let d = self.session.doc(doc)?;
        let wcs = astrot_core::wcs::Wcs::from_meta(&d.image.meta)?;
        let ticked: Vec<bool> = crate::tstar_dialogs::ANNOT_CATALOGS
            .iter()
            .map(|(key, ..)| values.get(*key).and_then(Value::as_bool).unwrap_or(false))
            .collect();
        Some(format!("{:?} {:?} {:?} {}x{} {ticked:?}", wcs.crval, wcs.crpix, wcs.cd, d.image.width(), d.image.height()))
    }

    /// The Annotation Tools place their objects from the solution of the image: they find them
    /// when they open and again whenever the solution moves (a turn, a flip, a crop) or the
    /// catalogues change, folded or not.
    pub(crate) fn annotations_follow(&mut self) {
        // the objects are the engine's, which comes back with its own at the end of the work
        if self.engine_busy() {
            return;
        }
        let tools: Vec<(u64, Option<u64>, Value)> = self
            .state
            .windows
            .iter()
            .filter_map(|w| match &w.kind {
                WindowKind::Tool { command, target, values, .. } if command == "annotate" => Some((w.id, *target, values.clone())),
                _ => None,
            })
            .collect();
        for (id, target, values) in tools {
            let Some(doc) = target else { continue };
            let Some(key) = self.annot_key(doc, &values) else { continue };
            if self.annot_shown.get(&id) != Some(&(doc, key.clone())) {
                self.annot_shown.insert(id, (doc, key));
                self.annot_action(id, target, "annot_run", &values);
            }
        }
    }

    /// The buttons of `AnnotationToolDialog`: Undo, Redo and Clear All on the shapes of the image,
    /// and the objects of the checked catalogues (`refreshAutomaticAnnotations`, `annot_run`).
    fn annot_action(&mut self, id: u64, target: Option<u64>, action: &str, values: &Value) {
        let Some(doc) = target else { return };
        let layer = self.annot.entry(doc).or_default();
        match action {
            "annot_undo" => {
                if let Some(s) = layer.shapes.pop() {
                    layer.redo.push(s);
                }
            }
            "annot_redo" => {
                if let Some(s) = layer.redo.pop() {
                    layer.shapes.push(s);
                }
            }
            "annot_clear" => {
                layer.shapes.clear();
                layer.redo.clear();
                if self.annotation_doc == Some(doc) {
                    self.annotation_doc = None;
                }
            }
            "annot_run" if self.must_wait() => {}
            "annot_run" => {
                // `refreshAutomaticAnnotations`: the ticked catalogues, merged in the order of the
                // dialog, drawn by the overlay of the reference (see `catalog_overlay`).
                let catalogs: Vec<&str> = crate::tstar_dialogs::ANNOT_CATALOGS
                    .iter()
                    .filter(|(key, ..)| values.get(*key).and_then(Value::as_bool).unwrap_or(false))
                    .map(|(.., name)| *name)
                    .collect();
                let line =
                    format!("annotate_objects -catalog={}", if catalogs.is_empty() { "none".to_string() } else { catalogs.join(",") });
                // the overlay of the tool replaces the tags a `show` or a search left
                self.session.engine.annotations.clear();
                let status = if catalogs.is_empty() {
                    self.session.engine.catalog_objects.clear();
                    self.annotation_doc = Some(doc);
                    "Annotations updated. Found 0 unique objects.".to_string()
                } else {
                    match self.session.exec_line(Some(doc), &line) {
                        Ok((_, out)) => {
                            self.annotation_doc = Some(doc);
                            out.messages.first().cloned().unwrap_or_default()
                        }
                        Err(e) => format!("Error: {e}"),
                    }
                };
                self.tool_results.entry(id).or_default().status = status;
            }
            _ => {}
        }
    }

    /// The `QInputDialog` of the Text tool ("Text Label", "Enter text:"): OK adds the label where
    /// the image was clicked.
    fn text_prompt_ui(&mut self, ui: &mut egui::Ui) {
        let Some(mut prompt) = self.text_prompt.take() else { return };
        let mut done: Option<bool> = None;
        egui::Window::new(crate::l10n::t("Text Label"))
            .id(egui::Id::unique("text.label"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ui.ctx(), |ui| {
                crate::qt::style(ui);
                ui.label(crate::l10n::t("Enter text:"));
                let r = ui.add(egui::TextEdit::singleline(&mut prompt.text).hint_text(crate::examples::shown("M42")).desired_width(260.0));
                // read before the focus is asked again, which would hide that Enter took it
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = Some(true);
                }
                r.request_focus();
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(crate::l10n::t("OK")).min_size(Vec2::new(75.0, crate::qt::ROW_H))).clicked() {
                        done = Some(true);
                    }
                    if ui.add(egui::Button::new(crate::l10n::t("Cancel")).min_size(Vec2::new(75.0, crate::qt::ROW_H))).clicked() {
                        done = Some(false);
                    }
                });
            });
        match done {
            Some(true) if !prompt.text.trim().is_empty() => {
                let layer = self.annot.entry(prompt.doc).or_default();
                layer.shapes.push(crate::app::AnnotShape { kind: 4, a: prompt.at, b: prompt.at, color: prompt.color, text: prompt.text });
                layer.redo.clear();
            }
            Some(_) => {}
            None => self.text_prompt = Some(prompt),
        }
    }

    /// The buttons of `CorrectionBrushDialog` that act on its working copy.
    fn brush_action(&mut self, id: u64, target: Option<u64>, action: &str) {
        match action {
            "brush_undo" => {
                if let Some(w) = self.brush.get_mut(&id)
                    && let Some(prev) = w.undo.pop()
                {
                    w.redo.push(std::mem::replace(&mut w.image, prev));
                    w.version += 1;
                }
            }
            "brush_redo" => {
                if let Some(w) = self.brush.get_mut(&id)
                    && let Some(next) = w.redo.pop()
                {
                    w.undo.push(std::mem::replace(&mut w.image, next));
                    w.version += 1;
                }
            }
            // `onApply`: the working copy becomes the document, as one undo step, and the dialog
            // closes.
            "brush_apply" => {
                if self.must_wait() {
                    return;
                }
                if let (Some(doc), Some(w)) = (target, self.brush.get(&id)) {
                    let image = w.image.clone();
                    match self.session.replace_image(doc, image, "Correction Brush") {
                        Ok(()) => {
                            self.session.log(LogLevel::Success, "Correction Brush applied.");
                            self.show_console_temporarily(2.0);
                            self.closing.entry(id).or_insert(self.time);
                        }
                        Err(e) => self.session.log(LogLevel::Error, format!("Correction Brush: {e}")),
                    }
                }
            }
            _ => {}
        }
    }

    /// `WavescaleHDRDialog::updateQuickMask`: the Rec. 709 luminance of the image, sampled to at
    /// most 400 px, raised to the mask gamma, fitted into `rect`.
    fn luminance_mask(&mut self, ui: &mut egui::Ui, rect: egui::Rect, id: u64, target: Option<u64>, gamma: f32) {
        let Some(d) = target.and_then(|t| self.session.doc(t)) else { return };
        let top_down = d.image.meta.display_top_down;
        let key = format!("lmask:{}:{}:{gamma:.2}", d.id, d.revision);
        if self.aux_textures.get(&id).is_none_or(|t| t.key != key) {
            let img = &d.image;
            let (w, h) = (img.width(), img.height());
            if w == 0 || h == 0 {
                return;
            }
            let scale = (400.0 / w.max(h) as f32).min(1.0);
            let (cw, ch) = (((w as f32 * scale) as usize).max(1), ((h as f32 * scale) as usize).max(1));
            let planes: Vec<&[f32]> = img.planes().collect();
            let mut bytes = vec![0u8; cw * ch];
            crate::parx::chunks_exact_mut_enum(&mut bytes, cw, |y, row| {
                let sy = ((y as f32 / scale) as usize).min(h - 1);
                for (x, slot) in row.iter_mut().enumerate() {
                    let sx = ((x as f32 / scale) as usize).min(w - 1);
                    let i = sy * w + sx;
                    let r = planes[0][i];
                    let g = planes.get(1).map_or(r, |p| p[i]);
                    let b = planes.get(2).map_or(r, |p| p[i]);
                    let mut v = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0);
                    if (gamma - 1.0).abs() > 0.01 {
                        v = v.powf(gamma);
                    }
                    *slot = (v * 255.0) as u8;
                }
            });
            let color = egui::ColorImage::from_gray([cw, ch], &bytes);
            let tex = ui.ctx().load_texture(format!("lmask-{id}"), color, egui::TextureOptions::LINEAR);
            self.aux_textures.insert(id, crate::app::ViewTex { key, tex, image_size: [cw, ch], layers: None });
        }
        if let Some(t) = self.aux_textures.get(&id) {
            let [iw, ih] = t.image_size;
            let s = (rect.width() / iw as f32).min(rect.height() / ih as f32);
            let r = egui::Rect::from_center_size(rect.center(), Vec2::new(iw as f32 * s, ih as f32 * s));
            ui.painter().image(t.tex.id(), r, crate::theme::image_uv(top_down), Color32::WHITE);
        }
    }

    pub(crate) fn reset_tool(&mut self, id: u64) {
        // `SPCCDialog::onReset`: the image goes back to the buffer the dialog opened on and the
        // results clear; the selections stay.
        if let Some(WindowKind::Tool { command, target, .. }) = self.state.window(id).map(|w| w.kind.clone())
            && crate::tstar_dialogs::stays_open(&command)
        {
            let applied = self.tool_results.remove(&id).map_or(0, |r| r.applied);
            if let Some(doc) = target {
                // only the steps of this window: the ones other tools made after them stay
                let own = self.session.engine.find(&command).map_or(command.clone(), |s| s.name.to_string());
                let mut undone = 0;
                while undone < applied {
                    let last = self.session.doc(doc).and_then(|d| d.history.last()).and_then(|h| h.split(' ').next());
                    if last != Some(own.as_str()) || self.session.undo(doc).is_err() {
                        break;
                    }
                    undone += 1;
                }
                if undone > 0 {
                    self.after_geometry_change(doc);
                }
                if undone < applied {
                    self.session.log(LogLevel::Warning, "Other tools changed the image after this one: use the history to go back.");
                }
            }
            return;
        }
        if let Some(WindowKind::Tool { command, .. }) = self.state.window(id).map(|w| w.kind.clone()) {
            self.reset_tool_state(id, &command);
        }
        let Some(WindowKind::Tool { command, target, preview, .. }) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let Some(spec) = self.session.engine.find(&command) else { return };
        let Some(base) = self.session.engine.dialog_defaults(&command) else { return };
        let mut values = overlay_defaults(spec.params, base);
        if let Some(init) = crate::tstar_dialogs::layout_for(&command).and_then(|l| l.init) {
            init(&mut values);
        }
        if command == "create_mask" {
            values = crate::maskcanvas::mask_dialog_values();
        }
        let preview = if command == "clahe" { true } else { preview };
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Tool { command: command.clone(), target, values: values.clone(), preview };
        }
        if command == "clahe"
            && let Some(doc) = target
        {
            // The reference's Reset path calls updatePreview immediately after restoring defaults.
            let _ = self.tool_preview_for(id, doc, &command, &values, false);
        }
    }

    /// `generatePreview`: generate the mask at the dialog size (`getGeneratedMask(smallW,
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
        if mask.is_empty() || !crate::parx::any(&mask, |v| *v > 0.0) {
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

    /// The reference applyMaskAction: the mask the Apply Mask dialog picked becomes the document mask.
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
                    self.show_console_temporarily(2.0);
                    self.close_window(id);
                    Ok(())
                }
                Err(e) => {
                    self.session.log(LogLevel::Error, format!("{title}: {}", plain_error(&e.to_string())));
                    Err(e.to_string())
                }
            }
        } else {
            let Some((mask, mw, mh)) = self.apply_mask_data(&key, true, Some(doc)) else {
                let msg = self.tr("Invalid mask data").to_string();
                self.session.log(LogLevel::Error, format!("{title}: {}", plain_error(&msg)));
                return Err(msg);
            };
            let (w, h) = self.session.doc(doc).map(|d| (d.image.width(), d.image.height())).unwrap_or((0, 0));
            let (mask, resized) =
                if (mw, mh) != (w, h) { (astrot_engine::mask_resize_bilinear(&mask, mw, mh, w, h).into(), true) } else { (mask, false) };
            self.session.attach_mask(doc, mask, "apply_mask").map_err(|e| e.to_string())?;
            if resized {
                self.session.log(LogLevel::Info, self.tr("Applied mask resized to match image.").to_string());
            }
            self.session.log(LogLevel::Info, self.tr("Mask Applied: %1").replace("%1", &key));
            self.session.log(LogLevel::Success, format!("{title} Applied to {doc_title}"));
            self.show_console_temporarily(2.0);
            self.close_window(id);
            Ok(())
        }
    }

    /// OK of Create Mask: the mask of the shapes and of the type goes on the image. With no shape
    /// under Binary, or nothing of the chosen type in the image, there is no mask to make: the
    /// window says so and stays.
    fn create_mask_apply(&mut self, id: u64, target: Option<u64>, title: &str, values: &Value) -> Result<(), String> {
        let Some((doc, w, h)) = target.and_then(|d| self.session.doc(d).map(|x| (d, x.image.width(), x.image.height()))) else {
            self.session.log(LogLevel::Warning, "Please select an image first.");
            return Err("No Image: please select an image first".into());
        };
        let (pw, ph) = crate::app::AstroTApp::mask_canvas_proxy(w, h);
        let shapes = self.mask_canvases.inner.get(&id).map_or_else(|| json!([]), |canvas| canvas.shapes_json(pw, ph, w, h));
        let pack = crate::maskcanvas::mask_dialog_pack(values);
        let mut params = pack.params;
        params["shapes"] = shapes;
        params["blur"] = json!(pack.blur);
        // the undone steps come back when no mask is made
        let redo = self.session.doc(doc).map(|d| d.redo.clone()).unwrap_or_default();
        let out = match self.session.apply(doc, "mask_shapes", &params) {
            Ok(out) => out,
            Err(e) => {
                if let Ok(d) = self.session.doc_mut(doc) {
                    d.redo = redo;
                }
                let msg = e.to_string();
                self.session.log(LogLevel::Error, format!("{title}: {}", plain_error(&msg)));
                return Err(msg);
            }
        };
        if self.session.doc(doc).and_then(|d| d.mask.as_ref()).is_none_or(|m| m.iter().all(|v| *v <= 0.0)) {
            let _ = self.session.undo(doc);
            if let Ok(d) = self.session.doc_mut(doc) {
                d.redo = redo;
            }
            let msg = "No mask data generated. Please draw shapes or select a mask type.";
            self.session.log(LogLevel::Warning, msg);
            self.message_box = Some(crate::msgbox::MessageBox {
                title: self.tr(title).to_string(),
                text: self.tr(msg).to_string(),
                buttons: vec![crate::msgbox::Answer::Ok],
                topic: crate::msgbox::Topic::Notice,
            });
            return Err(msg.into());
        }
        for m in out.messages {
            self.session.log(LogLevel::Info, m);
        }
        let doc_title = self.session.doc(doc).map(|d| d.title.clone()).unwrap_or_default();
        self.session.log(LogLevel::Success, format!("{title} Applied to {doc_title}"));
        self.show_console_temporarily(2.0);
        self.mask_created(id, doc, values);
        Ok(())
    }

    /// The reference createMaskAction: OK closes the mask dialog, then the "Save Mask" input asks
    /// for a name, with the type of the mask already in it.
    fn mask_created(&mut self, id: u64, doc: u64, values: &Value) {
        let kind = values.get("mask_type").and_then(Value::as_str).unwrap_or("binary");
        let label = MASK_TYPES.iter().find(|(_, t)| *t == kind).map_or("Mask", |(l, _)| l);
        self.mask_name = Some((doc, self.tr(label).to_string()));
        self.close_window(id);
    }

    pub(crate) fn apply_tool(&mut self, id: u64) -> Result<(), String> {
        self.apply_tool_in(id, false)
    }

    /// Apply of a tool window; with `background` the command of an image runs on a worker
    /// thread (the reference runs its tools in worker threads) and the result lands in a later frame.
    pub(crate) fn apply_tool_in(&mut self, id: u64, background: bool) -> Result<(), String> {
        let Some(WindowKind::Tool { command, target, values, preview }) = self.state.window(id).map(|w| w.kind.clone()) else {
            return Err(format!("window {id} is not a tool window"));
        };
        // The tabs of Convolution / Deconvolution and of Denoise each run their own tool.
        let (command, values) = match command.as_str() {
            "deconv" => crate::tstar_dialogs::deconv_tab_request(&values).unwrap_or((command, values)),
            "denoise" => crate::tstar_dialogs::denoise_tab_request(&values).unwrap_or((command, values)),
            _ => (command, values),
        };
        let title = tool_title(&command);
        // "Show Mask" only changes what the viewer of the dialog shows: Apply adjusts the colours.
        let mut values = values;
        if command == "selective_color"
            && let Some(map) = values.as_object_mut()
        {
            map.remove("show_mask");
        }
        // The rectangle the symmetry point of GHS was taken from only stays on the image.
        if let Some(map) = values.as_object_mut() {
            map.remove("sel_rect");
        }
        // The layer the multiscale viewer shows is not what Apply writes.
        if command == "multiscale_decomp"
            && let Some(map) = values.as_object_mut()
        {
            map.remove("view");
        }
        // Create Mask runs as mask_shapes, which knows the types of the dialog: the shapes of the
        // canvas, or the whole image for a type without shapes, replace the current mask.
        if command == "create_mask" {
            return self.create_mask_apply(id, target, &title, &values);
        }
        // Blending or recomposing an image with itself changes nothing: a second image is needed.
        if matches!(command.as_str(), "blend" | "star_recomposition") {
            let own_key = if command == "blend" { "base" } else { "starless" };
            let base = values.get(own_key).and_then(Value::as_u64).or(target);
            let other = values.get("file").and_then(Value::as_u64);
            if base.is_some() && base == other {
                let msg = crate::l10n::t("The two images are the same: open a second image and choose it.").to_string();
                self.session.log(LogLevel::Error, format!("{}: {msg}", crate::l10n::t(&title)));
                return Err(msg);
            }
        }
        if command == "background_neutralization"
            && ["width", "height"].iter().any(|k| values.get(*k).and_then(Value::as_f64).unwrap_or(0.0) <= 0.0)
        {
            let msg = crate::l10n::t("Draw a rectangle on a dark area of the image first.").to_string();
            self.session.log(LogLevel::Error, format!("{}: {msg}", crate::l10n::t(&title)));
            return Err(msg);
        }
        let mut next_ghs_values = (command == "ghs").then(|| values.clone());
        let values = self.resolve_views(&command, values)?;
        let values = self.normalize_lists(&command, values);
        let values = if command == "pm" { self.pixel_math_values(values)? } else { values };
        // `WCSMosaicDialog::onApply`: the selected views, the reference among them and the
        // feathering go to the engine; the mosaic opens as the new view "Mosaic".
        if command == "wcs_mosaic_builder" {
            return self.wcs_mosaic_apply(id, &values, background);
        }
        // `StarRecompositionDialog::onApply`: the starless view of the combo is the image the
        // command works on, and the result is the new view "<starless>_recomposed".
        let mut values = values;
        let mut target = target;
        let mut recomposed = None;
        let (own_key, suffix) = if command == "blend" { ("base", "_blended") } else { ("starless", "_recomposed") };
        if matches!(command.as_str(), "star_recomposition" | "blend")
            && let Some(m) = values.as_object_mut()
        {
            m.remove("show_preview");
            m.remove("high_res");
            if let Some(doc) = m.remove(own_key).and_then(|v| v.as_u64()) {
                target = Some(doc);
                recomposed = self.session.doc(doc).map(|d| crate::mdi::child_title(&d.title, suffix));
            }
        }
        // Apply writes the combined image whatever the layer on show.
        if command == "freqsep" {
            values["output"] = json!("combined");
        }
        // The window of a step of the history: its new settings, then the steps after it.
        if let Some(done) = self.apply_edit(id, &command, &values, background) {
            return done;
        }
        // "Apply to: Create new view" of the dialogs that offer it.
        let to_new_view = values.get("apply_to").and_then(Value::as_str) == Some("1");
        if new_view_command(&command) || to_new_view {
            // `PerfectPaletteDialog::onApply`: the new view is named after the palette.
            let new_title = match (command.as_str(), values.get("palette").and_then(Value::as_str)) {
                ("perfectpalette", Some(p)) => format!("Palette_{p}"),
                _ => recomposed.clone().unwrap_or_else(|| title.clone()),
            };
            // With an image to work on, the command runs on the worker thread like every other
            // Apply (the interface stays live); its result opens as the new view when it lands.
            if background && let Some(doc) = target {
                return self.spawn_tool_job(id, doc, command, title, values, preview, None, Some(new_title));
            }
            if target.is_none() {
                return self.run_without_image(id, command, title, values, new_title, background);
            }
            return match self.session.apply_new_view(target, &command, &values, &new_title) {
                Ok((doc_id, out)) => {
                    for m in out.messages {
                        self.session.log(LogLevel::Info, m);
                    }
                    self.session.log(LogLevel::Success, format!("{title} completed"));
                    self.show_console_temporarily(2.0);
                    self.show_doc(doc_id);
                    self.close_window(id);
                    Ok(())
                }
                Err(e) => {
                    self.session.log(LogLevel::Error, format!("{title}: {}", plain_error(&e.to_string())));
                    Err(e.to_string())
                }
            };
        }
        // Commands that do not operate on an image (project management, downloads, ...) run
        // directly on the engine instead of going through session.apply.
        let needs_image = self.session.engine.find(&command).map(|s| s.needs_image).unwrap_or(true);
        // Without an image, or a download even with one: running it is no change of that image.
        // (The other commands that need no image still work on it when there is one.)
        if !needs_image && (target.is_none() || command.starts_with("download_")) {
            let new_title = title.clone();
            return self.run_without_image(id, command, title, values, new_title, background);
        }
        let doc = target.ok_or("No Image: please select an image first")?;
        // The reference ApplyMaskDialog OK: attach the picked mask (it does not multiply the pixels).
        if command == "apply_mask" {
            return self.apply_mask_dialog_exec(id, doc, &values);
        }
        let next_ghs = next_ghs_values.take();
        // The AI tools leave the image as it was and open their result as a new image
        // ("<title>_starless", "<title>_cc", ...), as their dialogs of the reference do.
        let new_view =
            ai_result_suffix(&command, &values).and_then(|s| self.session.doc(doc).map(|d| crate::mdi::child_title(&d.title, s)));
        if crate::tstar_dialogs::keeps_log(&command) {
            self.tool_results.entry(id).or_default().log =
                if command == "platesolve" { solve_log_head(&values) } else { vec!["Starting...".to_string()] };
        }
        if background {
            return self.spawn_tool_job(id, doc, command, title, values, preview, next_ghs, new_view);
        }
        let result = match self.session.prepare_apply(doc, &command, &values) {
            Ok(mut job) => {
                job.new_view = new_view;
                let result = crate::session::ApplyJob::run(&mut self.session.engine, &job);
                self.session.finish_apply(job, result)
            }
            Err(e) => Err(e),
        };
        self.tool_applied(id, doc, command, title, values, preview, next_ghs, result)
    }

    /// The command of a tool window on the worker thread: the engine is lent to it, and
    /// [`AstroTApp::tool_applied`] takes the result in a later frame; `new_view` opens the result
    /// as a new image with that title instead of changing `doc`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn_tool_job(
        &mut self,
        id: u64,
        doc: u64,
        command: String,
        title: String,
        values: Value,
        preview: bool,
        next_ghs: Option<Value>,
        new_view: Option<String>,
    ) -> Result<(), String> {
        let mut job = self.session.prepare_apply(doc, &command, &values).map_err(|e| e.to_string())?;
        job.new_view = new_view;
        self.spawn_job(id, job, command, title, values, preview, next_ghs)
    }

    /// A step of the history made again on the worker thread.
    pub(crate) fn spawn_step(
        &mut self,
        job: crate::session::ApplyJob,
        command: String,
        title: String,
        values: Value,
    ) -> Result<(), String> {
        let window = self.history_edit.map_or(0, |e| e.window);
        self.spawn_job(window, job, command, title, values, false, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_job(
        &mut self,
        id: u64,
        job: crate::session::ApplyJob,
        command: String,
        title: String,
        values: Value,
        preview: bool,
        next_ghs: Option<Value>,
    ) -> Result<(), String> {
        astrot_core::stop::clear();
        let mut engine = self.session.lend_engine();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.repaint.clone();
        let worker = job.clone();
        let spawned = std::thread::Builder::new().name("astrot-tool".into()).spawn(move || {
            let result =
                astrot_core::stop::run(|| astrot_core::catch_panic("tool", || crate::session::ApplyJob::run(&mut engine, &worker)))
                    .unwrap_or(Err(astrot_core::Error::Cancelled));
            let _ = tx.send((engine, result));
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
        if let Err(e) = spawned {
            return Err(format!("{title}: the worker thread could not start: {e}"));
        }
        self.session.log(LogLevel::Info, format!("Processing {title}..."));
        self.job =
            Some(crate::app::ToolJob { rx, job, window: id, command, title, values, preview, next_ghs, started: self.time, closed: false });
        Ok(())
    }

    /// The end of a tool Apply, on the interface thread: the log lines, the console, the window
    /// that closes or stays for the next round.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tool_applied(
        &mut self,
        id: u64,
        doc: u64,
        command: String,
        title: String,
        values: Value,
        preview: bool,
        mut next_ghs_values: Option<Value>,
        result: astrot_core::Result<astrot_engine::Outcome>,
    ) -> Result<(), String> {
        // "Continue Anyway" is for one run.
        if let Some(WindowKind::Tool { values, .. }) = self.state.window_mut(id).map(|w| &mut w.kind)
            && values.get("nocheck").is_some()
        {
            values["nocheck"] = json!(false);
        }
        match result {
            Ok(out) => {
                if command.eq_ignore_ascii_case("show") {
                    self.annotation_doc = Some(doc);
                }
                let messages = out.messages.clone();
                for m in out.messages {
                    self.session.log(LogLevel::Info, m);
                }
                let doc_title = self.session.doc(doc).map(|d| d.title.clone()).unwrap_or_default();
                // An AI tool opens its result as a new image, named in its messages above.
                let opens_view = ai_result_suffix(&command, &values).is_some()
                    || new_view_command(&command)
                    || values.get("apply_to").and_then(Value::as_str) == Some("1");
                if opens_view && !self.session.created_docs.is_empty() {
                    self.session.log(LogLevel::Success, format!("{title} completed"));
                } else {
                    self.session.log(LogLevel::Success, format!("{title} Applied to {doc_title}"));
                }
                self.show_console_temporarily(2.0);
                // the box the reference opens once a solution or a calibration is in the image
                if let Some((box_title, text)) = completion_notice(&command, out.data.as_ref()) {
                    self.message_box = Some(crate::msgbox::MessageBox {
                        title: box_title,
                        text,
                        buttons: vec![crate::msgbox::Answer::Ok],
                        topic: crate::msgbox::Topic::Notice,
                    });
                }
                self.after_geometry_change(doc);
                // The isophote fit opens its profile window through the same path as the console.
                if command.eq_ignore_ascii_case("isophote") {
                    self.update_display_overlays(doc, &command, false, out.data.as_ref());
                }
                if let Some(mut values) = next_ghs_values.take() {
                    // The reference keeps GHSDialog open for iterative stretches and clears only D/B/BP;
                    // symmetry, clipping, colour model, channels, and the preview state persist.
                    values["d"] = json!(0.0);
                    values["b"] = json!(0.0);
                    values["bp"] = json!(0.0);
                    if let Some(window) = self.state.window_mut(id) {
                        window.kind = WindowKind::Tool { command, target: Some(doc), values, preview };
                    }
                } else if crate::tstar_dialogs::stays_open(&command) {
                    // `SPCCDialog::onCalibrationFinished` and `PlateSolvingDialog::onSolverFinished`:
                    // the dialog stays with its results.
                    let crval = self.session.doc(doc).and_then(|d| astrot_core::wcs::Wcs::from_meta(&d.image.meta)).map(|w| w.crval);
                    let entry = self.tool_results.entry(id).or_default();
                    if command == "abe" {
                        // `onApply` clears the selections; the dialog stays for another run.
                        entry.status = "ABE applied.".into();
                        if let Some(WindowKind::Tool { values, .. }) = self.state.window_mut(id).map(|w| &mut w.kind) {
                            values["exclude"] = json!([]);
                        }
                    } else if command == "platesolve" {
                        entry.log.extend(messages);
                        entry.log.push("Solved!".into());
                        if let Some([a, b]) = crval {
                            entry.log.push(format!("CRVAL: {a:.5}, {b:.5}"));
                        }
                    } else {
                        // The line of the figures as data is for the scripts.
                        entry.log.extend(messages.into_iter().filter(|m| !m.starts_with('{')));
                        entry.log.push("Calibration complete.".into());
                        entry.status = "Calibration complete.".into();
                    }
                    entry.data = out.data;
                    entry.applied += 1;
                } else if command == "crop_rotate" {
                    // The tool stays for the next crop, with its rectangle and its angle cleared.
                    if let Some(WindowKind::Tool { values, .. }) = self.state.window_mut(id).map(|w| &mut w.kind) {
                        clear_crop(values);
                    }
                } else if crate::tstar_dialogs::iterative(&command) {
                    self.reset_tool(id);
                } else {
                    self.close_window(id);
                }
                Ok(())
            }
            Err(astrot_core::Error::Cancelled) => {
                self.session.log(LogLevel::Warning, format!("{title}: {}", crate::l10n::t(crate::linejobs::STOPPED)));
                if let Some(entry) = self.tool_results.get_mut(&id) {
                    entry.status = crate::linejobs::STOPPED.into();
                    entry.log.push(crate::linejobs::STOPPED.into());
                }
                Ok(())
            }
            Err(e) => {
                if command == "platesolve" {
                    let entry = self.tool_results.entry(id).or_default();
                    entry.log.push(format!("Failed: {e}"));
                } else if crate::tstar_dialogs::stays_open(&command) {
                    let entry = self.tool_results.entry(id).or_default();
                    entry.status = "Calibration failed.".into();
                    entry.log.push(format!("Failed: {}", plain_error(&e.to_string())));
                }
                self.session.log(LogLevel::Error, format!("{title}: {}", plain_error(&e.to_string())));
                if e.to_string().contains(astrot_engine::WCS_MISMATCH) {
                    self.ask_about_solution(id, doc);
                }
                Err(e.to_string())
            }
        }
    }

    /// The question of a calibration whose plate solution does not fit the stars.
    fn ask_about_solution(&mut self, window: u64, doc: u64) {
        use crate::msgbox::{Answer, MessageBox, Topic};
        self.message_box = Some(MessageBox {
            title: self.tr("Wrong Plate Solution").to_string(),
            text: self
                .tr("The stars of the image are not where the plate solution puts them. The calibration would take its colors from the wrong stars, with no other sign of it. Plate solve the image again, then repeat the calibration.")
                .to_string(),
            buttons: vec![Answer::PlateSolve, Answer::ContinueAnyway, Answer::Cancel],
            topic: Topic::WrongSolution { window, doc },
        });
    }

    /// The lists of the SPCC database, read on first use.
    fn spcc_lists(&mut self) -> Option<std::sync::Arc<astrot_engine::SpccLists>> {
        self.spcc_lists.get_or_insert_with(|| astrot_engine::spcc_lists().ok().map(std::sync::Arc::new)).clone()
    }

    /// Replace every view parameter (an open document id) by a temporary FITS copy of that
    /// document, the file path the engine command expects.
    /// The dialog values with the text fields that stand for lists split into them.
    fn normalize_lists(&self, command: &str, values: Value) -> Value {
        let Some(spec) = self.session.engine.find(command) else { return values };
        let base = self.session.engine.dialog_defaults(command);
        normalize_lists(spec.params, base.as_ref(), values)
    }

    /// `MainWindow::getImageRefsForPixelMath`: the open image views, last activated first, at
    /// most ten (document, title).
    pub(crate) fn pixel_math_refs(&self) -> Vec<(u64, String)> {
        self.state
            .windows
            .iter()
            .rev()
            .filter_map(|w| match &w.kind {
                WindowKind::Image { doc } if self.session.doc(*doc).is_some() => Some((*doc, w.title.clone())),
                _ => None,
            })
            .take(10)
            .collect()
    }

    /// The dialog runs the reference kernel (`PixelMathDialog::onApply`): the open views become the
    /// references `I1`..`I10`, written as temporary FITS copies for the engine. An expression
    /// with `$name$` inputs is the word list kernel of the engine and keeps its own options.
    fn pixel_math_values(&mut self, mut values: Value) -> Result<Value, String> {
        let expr = values.get("expression").and_then(Value::as_str).unwrap_or_default().to_string();
        if expr.trim().is_empty() {
            return Err("Pixel Math: enter an expression".into());
        }
        if expr.contains('$') {
            return Ok(values);
        }
        let mut refs = Vec::new();
        for (doc, _) in self.pixel_math_refs() {
            if self.session.doc(doc).is_some() {
                refs.push(json!(self.view_file(doc)?.to_string_lossy()));
            }
        }
        values["tstar"] = json!(true);
        values["refs"] = Value::Array(refs);
        Ok(values)
    }

    pub(crate) fn resolve_views(&mut self, command: &str, mut values: Value) -> Result<Value, String> {
        let Some(spec) = self.session.engine.find(command) else { return Ok(values) };
        for p in spec.params {
            let ParamKind::View { optional } = p.kind else {
                // an open image given to a row that reads a file
                if let Some(doc) = values.get(p.key).and_then(Value::as_u64).filter(|_| image_rows(command).contains(&p.key)) {
                    values[p.key] = json!(self.view_file(doc).map_err(|e| format!("{}: {e}", p.label))?.to_string_lossy());
                }
                continue;
            };
            if values.get(p.key).and_then(Value::as_str).is_some_and(|s| !s.is_empty()) {
                continue;
            }
            match values.get(p.key).and_then(Value::as_u64) {
                Some(id) => {
                    let path = self.view_file(id).map_err(|e| format!("{}: {e}", p.label))?;
                    values[p.key] = json!(path.to_string_lossy());
                }
                None if optional => values[p.key] = Value::Null,
                None => return Err(format!("{}: Please select an image first.", p.label.trim().trim_end_matches(':'))),
            }
        }
        Ok(values)
    }

    /// `Save Options` (MainWindow.cpp:2309-2363): Format read-only row, Bit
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
        } else if ext == "webp" {
            "WebP".to_string()
        } else {
            ext.to_ascii_uppercase()
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.tr("Format:")).color(t.console_text));
            ui.label(RichText::new(format_label.clone()).color(t.console_text));
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.tr("Bit Depth:")).color(t.console_text));
            let selected = options[depth_idx].0;
            egui::ComboBox::from_id_salt(format!("saveopts.depth.{id}"))
                .selected_text(RichText::new(self.tr(selected)).color(t.console_text))
                .show_ui(ui, |ui| {
                    for (i, (label, _)) in options.iter().enumerate() {
                        let l = self.tr(label);
                        let l2 = l.to_string();
                        crate::qt::menu_pick(ui, &mut depth_idx, i, RichText::new(l2).color(t.console_text));
                    }
                });
        });
        ui.add_space(4.0);
        if ext == "webp" {
            // The options of `save_webp`: lossy at a quality, or lossless.
            let (mut quality, mut lossless) = self.session.webp;
            ui.horizontal(|ui| {
                ui.label(RichText::new(self.tr("Quality:")).color(t.console_text));
                ui.add_enabled(!lossless, egui::DragValue::new(&mut quality).range(0.0..=100.0).speed(1.0).fixed_decimals(0));
            });
            ui.checkbox(&mut lossless, RichText::new(self.tr("Lossless")).color(t.console_text));
            self.session.webp = (quality, lossless);
            ui.add_space(4.0);
        }
        // `MainWindow` save options: the box needs the Image Annotator open, and the raw data
        // formats (FITS, XISF) cannot take burnt annotations; TIFF, PNG and JPG can.
        let annotator = self.annotator_values().is_some();
        let raw = matches!(ext.as_str(), "fit" | "fits" | "fts" | "xisf");
        let enabled = annotator && !raw;
        if !enabled {
            burn = false;
        }
        let cb = egui::Checkbox::new(&mut burn, RichText::new(self.tr("Burn Annotations")).color(t.console_text));
        ui.add_enabled(enabled, cb).on_hover_text(if raw {
            self.tr("Cannot burn annotations into raw data formats (FITS/XISF)")
        } else if annotator {
            self.tr("Burn the annotations into the saved image")
        } else {
            self.tr("Open Image Annotator first")
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let save = ui.add(egui::Button::new(RichText::new(self.tr("Save")).color(Color32::WHITE)));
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
                    let ext = std::path::Path::new(&path).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                    // Extensions the reference's Save As dialog offers (MainWindow.cpp:2300), with WebP.
                    let can_save = SAVE_EXTENSIONS.contains(&ext.as_str());
                    if can_save {
                        // The reference Save Options dialog.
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
            BrowserMode::ProjectOpen | BrowserMode::ProjectSave => self.project_file_chosen(mode, path),
            BrowserMode::ProjectRelink => self.project_relink_chosen(Some(path)),
            BrowserMode::Pick | BrowserMode::PickSave | BrowserMode::PickDir | BrowserMode::PickMany => {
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
                match astrot_core::textfile::read(&pb) {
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
            BrowserMode::JsSave if self.state.script_runner_save.is_some() => {
                let window = self.state.script_runner_save.take().unwrap_or_default();
                let p2 = astrot_core::paths::with_default_extension(&path, "atsf");
                let text = match self.state.window(window).map(|w| &w.kind) {
                    Some(WindowKind::ScriptRunner(f)) => f.text.clone(),
                    _ => String::new(),
                };
                match astrot_core::atomic::save(&p2, text.as_bytes()) {
                    Ok(()) => {
                        if let Some(w) = self.state.window_mut(window)
                            && let WindowKind::ScriptRunner(f) = &mut w.kind
                        {
                            f.file = p2.file_name().map(|n| n.to_string_lossy().into_owned());
                        }
                    }
                    Err(e) => self.session.log(LogLevel::Error, format!("Failed to save script: {}: {e}", p2.display())),
                }
            }
            BrowserMode::JsSave => {
                let p2 = astrot_core::paths::with_default_extension(&path, "js");
                match astrot_core::atomic::save(&p2, self.state.js_editor.as_bytes()) {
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
            ui.label(crate::l10n::t("Folder:"));
            ui.add(
                egui::TextEdit::singleline(&mut dir)
                    .hint_text(crate::examples::shown(crate::examples::FOLDER))
                    .desired_width(ui.available_width() - 44.0),
            );
            if ui.button(crate::l10n::t("Up")).clicked()
                && let Some(parent) = std::path::Path::new(&dir).parent()
            {
                navigate = Some(parent.display().to_string());
            }
        });
        // The reference MainWindow::openFile filters (MainWindow.cpp:2203-2221):
        // FITS, XISF, TIFF, PNG/JPG and the full LibRaw camera-RAW list.
        // Save As offers the five the reference formats (FITS/XISF/TIFF/PNG/JPG).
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
                .aside(ui, |ui| {
                    for (is_dir, n) in &entries {
                        let label = if *is_dir { format!("[{n}]") } else { n.clone() };
                        let r = crate::qt::list_row(
                            ui,
                            name == *n,
                            RichText::new(label).color(if *is_dir { t.text_blue } else { t.console_text }),
                        );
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
        if !matches!(mode, BrowserMode::Home | BrowserMode::PickDir | BrowserMode::ProjectRelink) {
            ui.horizontal(|ui| {
                ui.label(crate::l10n::t("File name:"));
                ui.add(egui::TextEdit::singleline(&mut name).hint_text(crate::examples::shown("M42.fit")).desired_width(f32::INFINITY));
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
                    BrowserMode::PickSave => "Save",
                    BrowserMode::PickDir => "Select Folder",
                    BrowserMode::PickMany => "Select",
                    BrowserMode::ProjectOpen => "Open",
                    BrowserMode::ProjectSave => "Save",
                    BrowserMode::ProjectRelink => "Select Folder",
                };
                let r = ui.add(egui::Button::new(RichText::new(crate::l10n::t(ok)).color(Color32::WHITE)));
                self.note_rect(&format!("window.{id}.ok"), r.rect);
                if r.clicked() {
                    choose = Some(if matches!(mode, BrowserMode::Home | BrowserMode::PickDir | BrowserMode::ProjectRelink) {
                        dir.clone()
                    } else {
                        std::path::Path::new(&dir).join(&name).display().to_string()
                    });
                }
                if ui.button(crate::l10n::t("Cancel")).clicked() {
                    if self.file_browser_answer(id, None) {
                        // who asked has been told
                    } else if matches!(mode, BrowserMode::ProjectOpen | BrowserMode::ProjectSave) {
                        self.project_dialog_cancelled();
                    } else if mode == BrowserMode::ProjectRelink {
                        self.project_relink_chosen(None);
                    }
                    self.pending.push(Pending::CloseWindow(id));
                }
            });
        });
        if let Some(n) = navigate {
            dir = n;
        }
        if let Some(path) = choose {
            if !self.file_browser_answer(id, Some(path.clone())) {
                self.browse_chosen(mode, path, Some(id));
            }
            self.pending.push(Pending::CloseWindow(id));
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Browser { mode, dir, name };
        }
    }

    /// The Settings dialog (`SettingsDialog`), in
    /// groups (General, Paths and Integrations, Cosmic Clarity, the star database, RCAstro, the
    /// stacking defaults and the engine), one under the other. Changes are edited in a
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
        egui::ScrollArea::vertical().auto_shrink([false, false]).quiet(ui, ("settings.body", id), |ui| {
            // One column: every group under the one before, so the window never needs a
            // horizontal scroll to reach OK and Cancel.
                crate::qt::group(ui, self.tr("General"), |ui| {
                    const NAMES: [&[&str]; 2] =
                        [&["Language:", "Color profile:"], &["Convert profiles:", "Display stretch:"]];
                    ui.columns(columns_for(ui, &NAMES, 150.0), |cols| {
                        let last = cols.len() - 1;
                        let widths = [labels_width(&cols[0], NAMES[0]), labels_width(&cols[0], NAMES[1])];
                        let width = if last == 0 { [widths[0].max(widths[1]); 2] } else { widths };
                        let langs: Vec<(crate::l10n::Lang, String)> = crate::l10n::Lang::ALL
                            .iter()
                            .map(|(_, l)| (*l, if *l == crate::l10n::Lang::System { self.tr(l.name()) } else { l.name() }.to_string()))
                            .collect();
                        let words = |list: &[&str]| -> Vec<(String, String)> { list.iter().map(|v| (v.to_string(), crate::l10n::t(v).to_string())).collect() };
                        let modes: Vec<(astrot_stretch::display::DisplayMode, String)> =
                            astrot_stretch::display::DisplayMode::ALL.iter().map(|(m, name)| (*m, crate::l10n::t(name).to_string())).collect();
                        field(&mut cols[0], width[0], NAMES[0][0], |ui| list_of(ui, ("settings.lang", id), &langs, &mut d.language));
                        field(&mut cols[0], width[0], NAMES[0][1], |ui| {
                            list_of(ui, ("settings.wsp", id), &words(&["sRGB", "AdobeRGB", "ProPhotoRGB", "LinearRGB"]), &mut d.workspace_profile);
                        });
                        field(&mut cols[last], width[1], NAMES[1][0], |ui| {
                            list_of(ui, ("settings.acp", id), &words(&["Ask", "Never", "Always"]), &mut d.auto_conversion);
                        });
                        field(&mut cols[last], width[1], NAMES[1][1], |ui| list_of(ui, ("settings.stretch", id), &modes, &mut d.default_stretch));
                    });
                    ui.add_space(4.0);
                    // On macOS and Linux the console is the terminal AstroT was started from.
                    let boxes: Vec<(&mut bool, &str, &str)> = [
                        Some((&mut d.check_updates, "Check for updates on startup", "")),
                        Some((&mut d.show_welcome, "Show welcome screen", "")),
                        Some((&mut d.show_start_panel, "Show \"What would you like to do?\"", "")),
                        Some((
                            &mut d.no_time_limits,
                            "No time limit on long operations",
                            "AI tools, plate solving and large downloads stop after a generous deadline; on, they have no deadline at all (slow computers and connections)",
                        )),
                        Some((&mut d.stf_24bit, "24-bit Autostretch (Smoother gradients)", "")),
                        Some((
                            &mut d.hide_magnifier,
                            "Hide Magnifier Viewer",
                            "The magnifier follows the pointer over the image; this hides it.",
                        )),
                        cfg!(windows).then_some((
                            &mut d.console_window,
                            "Open the console window with AstroT",
                            "A console window next to AstroT prints the log and runs the commands typed in it, as the command line of the Console panel does",
                        )),
                    ]
                    .into_iter()
                    .flatten()
                    .collect();
                    let names: Vec<&str> = boxes.iter().map(|b| b.1).collect();
                    ui.columns(columns_for(ui, &[&names, &names], 26.0), |cols| {
                        let across = cols.len();
                        for (i, (on, name, tip)) in boxes.into_iter().enumerate() {
                            let r = cols[i % across].checkbox(on, crate::l10n::t(name));
                            if !tip.is_empty() {
                                r.on_hover_text(crate::l10n::t(tip));
                            }
                        }
                    });
                    ui.add_space(4.0);
                    // The reference only checks at start-up; the button opens the update window on
                    // demand, which is the same command the console runs (`check_updates`).
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(self.tr("Check for updates now")).clicked() {
                            check_now = true;
                        }
                        if ui.button(self.tr("Welcome to AstroT")).clicked() {
                            self.pending.push(Pending::Ui(crate::menus::UiAction::WelcomeScreen));
                        }
                        if ui.button(self.tr("Open Log Folder")).clicked() {
                            self.pending.push(Pending::Ui(crate::menus::UiAction::OpenLogFolder));
                        }
                    });
                });
                ui.add_space(4.0);
                crate::qt::group(ui, self.tr("Paths and Integrations"), |ui| {
                    const PAGE: &str = "Open the official download page in the browser";
                    let w = labels_width(
                        ui,
                        &[
                            "GraXpert Executable:",
                            "StarNet Executable:",
                            "ASTAP Executable:",
                            "ASTAP Database Folder:",
                            "Project Files Root:",
                            "ASTAP Extra Args:",
                        ],
                    );
                    let mut browse = |field: &str| self.pending.push(Pending::PickToolFile { window: id, key: format!("settings_{field}") });
                    let row = PathRow { width: w, hint: "", program: None, page: None };
                    let graxpert = Some(("https://github.com/Steffenhir/GraXpert/releases", PAGE));
                    if (PathRow { program: Some(Program::GraXpert), page: graxpert, ..row }).show(ui, "GraXpert Executable:", &mut d.graxpert_path) {
                        browse("graxpert_path");
                    }
                    let starnet = PathRow { program: Some(Program::StarNet), page: Some(("https://starnetastro.com/cli-tools/starnet/", PAGE)), ..row };
                    if starnet.show(ui, "StarNet Executable:", &mut d.starnet_path) {
                        browse("starnet_path");
                    }
                    let astap = Some(("https://www.hnsky.org/astap.htm", PAGE));
                    if (PathRow { program: Some(Program::Astap), page: astap, ..row }).show(ui, "ASTAP Executable:", &mut d.astap_exe) {
                        browse("astap_exe");
                    }
                    if row.show(ui, "ASTAP Database Folder:", &mut d.astap_database) {
                        browse("astap_database_dir");
                    }
                    if (PathRow { hint: "Default: the data folder of AstroT", ..row }).show(ui, "Project Files Root:", &mut d.project_root) {
                        browse("project_root_dir");
                    }
                    field(ui, w, "ASTAP Extra Args:", |ui| {
                        ui.add(egui::TextEdit::singleline(&mut d.astap_extra_args).hint_text(crate::examples::shown("-z 2 -s 500")).desired_width(ui.available_width()));
                    });
                });

                ui.add_space(4.0);
                crate::qt::group(ui, self.tr("AI Components"), |ui| {
                    use astrot_engine::AiComponents;
                    let state = astrot_engine::ai_components(&self.session.engine);
                    let (text, button) = match state {
                        AiComponents::Included => ("They are part of this AstroT.", None),
                        AiComponents::Installed(_) => ("They are on this computer.", Some("Check")),
                        AiComponents::Outdated(_) => ("The ones on this computer are of another version.", Some("Update")),
                        AiComponents::Missing => ("They are not on this computer yet: the AI tools need them.", Some("Download")),
                    };
                    ui.horizontal(|ui| {
                        if let Some(button) = button {
                            let tip = crate::l10n::t("What Cosmic Clarity, GraXpert, StarNet++, the Aberration Remover and the Python scripts run on");
                            if ui.button(crate::l10n::t(button)).on_hover_text(tip).clicked() {
                                self.pending.push(Pending::Ui(crate::menus::UiAction::DownloadAiComponents));
                            }
                        }
                        ui.label(RichText::new(crate::l10n::t(text)).small().color(t.status_text));
                    });
                });

                ui.add_space(4.0);
                crate::qt::group(ui, self.tr("Cosmic Clarity"), |ui| {
                // Its AI runtime and models are installed automatically the first time it runs.
                {
                    let models_ok = self.found_tools.cosmic_models.is_some();
                    let runtime_ok = self.found_tools.cosmic_runtime.is_some();
                    for (ok, path, label) in [
                        (models_ok, &self.found_tools.cosmic_models, "Cosmic Clarity models:"),
                        (runtime_ok, &self.found_tools.cosmic_runtime, "AI runtime:"),
                    ] {
                        if let Some(p) = path.as_ref().filter(|_| ok) {
                            ui.label(RichText::new(format!("{} {p}", crate::l10n::t(label))).small().color(t.status_text));
                        }
                    }
                    if !(models_ok && runtime_ok) {
                        let text = crate::l10n::t("The AI runtime and the models are installed automatically the first time Cosmic Clarity runs.");
                        ui.label(RichText::new(text).small().color(t.status_text));
                    }
                    ui.horizontal(|ui| {
                        if !(models_ok && runtime_ok) {
                            let tip = crate::l10n::t("Install the AI runtime and the models now instead of at the first use");
                            if ui.button(self.tr("Install Now")).on_hover_text(tip).clicked() {
                                self.pending.push(Pending::ExecLine("cosmic_setup".into()));
                            }
                        }
                        let tip = crate::l10n::t("Reinstall the AI runtime of Cosmic Clarity and add any missing model");
                        if ui.button(self.tr("Repair")).on_hover_text(tip).clicked() {
                            self.pending.push(Pending::ExecLine("cosmic_setup -repair".into()));
                        }
                        if ui.button(self.tr("Search Again")).on_hover_text(crate::l10n::t("Look again for the installed programs and models")).clicked() {
                            self.found_tools = astrot_engine::discover_tools();
                            fill_found_tools(&mut d, &self.found_tools);
                        }
                    });
                }
                });

                ui.add_space(4.0);
                // The reference SettingsDialog: ASTAP Star Database group with its own downloader.
                crate::qt::group(ui, self.tr("ASTAP Star Database"), |ui| {
                {
                    let installed = !d.astap_database.trim().is_empty() && std::path::Path::new(d.astap_database.trim()).is_dir();
                    // the native solver (the default) needs no database: an unset folder is no error
                    let status_text = if installed { "ASTAP database folder set." } else { "Found automatically next to ASTAP." };
                    ui.label(RichText::new(crate::l10n::t(status_text)).small().color(t.status_text));
                }
                ui.horizontal(|ui| {
                    if ui.button(self.tr("Download ASTAP D50 Star Database")).clicked() {
                        self.pending.push(Pending::ExecLine("download_astap".into()));
                    }
                    let dl_tip = crate::l10n::t("Open the official download page in the browser");
                    if ui.button(self.tr("Open Download Page")).on_hover_text(dl_tip).clicked() {
                        crate::updates_ui::open_in_browser("https://www.hnsky.org/astap.htm");
                    }
                });
                });
                // `rcastro.py`: the executable, the licenses and the model managers of the RCAstro tools.
                ui.add_space(4.0);
                crate::qt::group(ui, crate::l10n::t("RCAstro Command Line"), |ui| {
                    let exe = d.rcastro_exe.trim().to_string();
                    let line = |app: &mut Self, text: String| {
                        app.session.engine.prefs.insert("rcastro.exe_path".into(), exe.clone());
                        app.pending.push(Pending::ExecLine(text));
                    };
                    let w = labels_width(ui, &["Executable:", "Compute Device:"]);
                    let page = "https://www.rc-astro.com/stand-alone-rc-astro-tools-installation-instructions/";
                    let row = PathRow {
                        width: w,
                        hint: "",
                        program: Some(Program::RcAstro),
                        page: Some((page, "Open the official download page in the browser")),
                    };
                    if row.show(ui, "Executable:", &mut d.rcastro_exe) {
                        self.pending.push(Pending::PickToolFile { window: id, key: "settings_rcastro_exe".into() });
                    }
                    let devices = ["auto", "gpu", "cpu", "gpu0", "gpu1"].map(|v| (v.to_string(), crate::l10n::t(v).to_string()));
                    field(ui, w, "Compute Device:", |ui| list_of(ui, ("settings.rcengine", id), &devices, &mut d.rcastro_engine));
                    ui.horizontal(|ui| {
                        if ui.button(crate::l10n::t("Download All Models")).on_hover_text(crate::l10n::t("Downloads now the AI models of the activated tools. Without it, RCAstro downloads each model the first time the tool runs.")).clicked() {
                            line(self, "rcastro -download_models".into());
                        }
                        if ui.button(crate::l10n::t("Upgrade RCAstro CLI")).on_hover_text(crate::l10n::t("Downloads and starts the installer of the latest RCAstro command line.")).clicked() {
                            line(self, "rcastro -upgrade".into());
                        }
                        if ui.button(crate::l10n::t("List Devices")).on_hover_text(crate::l10n::t("Lists the graphics cards and processors RCAstro can use.")).clicked() {
                            line(self, "rcastro -list_devices".into());
                        }
                        if ui.button(crate::l10n::t("Probe Version")).on_hover_text(crate::l10n::t("Reads the version of RCAstro and the options it supports.")).clicked() {
                            line(self, "rcastro -probe".into());
                        }
                    });
                    ui.separator();
                    // The licenses are activated once by RCAstro itself: AstroT asks for no email
                    // or key and only reads their status.
                    ui.label(crate::l10n::t(
                        "Activate the licenses once with RCAstro itself (in a terminal: rc-astro license). AstroT never asks for them.",
                    ));
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("License status:"));
                        for (product, label) in [("bxt", "BlurXTerminator"), ("sxt", "StarXTerminator"), ("nxt", "NoiseXTerminator")] {
                            if ui.button(label).on_hover_text(crate::l10n::t("Shows whether this tool is activated on this computer.")).clicked() {
                                line(self, format!("rcastro -status -product={product}"));
                            }
                        }
                    });
                });
                ui.add_space(4.0);
                crate::qt::group(ui, self.tr("Stacking defaults"), |ui| {
                    const NAMES: [&[&str]; 2] = [&["Rejection:", "Drizzle scale:"], &["Normalization:", "Best frames:"]];
                    ui.columns(columns_for(ui, &NAMES, 150.0), |cols| {
                        let last = cols.len() - 1;
                        let width = [labels_width(&cols[0], NAMES[0]), labels_width(&cols[0], NAMES[1])];
                        let words = |list: &[&str]| -> Vec<(String, String)> { list.iter().map(|v| (v.to_string(), crate::l10n::t(v).to_string())).collect() };
                        field(&mut cols[0], width[0], NAMES[0][0], |ui| {
                            let list = words(&["none", "percentile", "sigma", "mad", "median", "winsorized", "linear", "gesd"]);
                            list_of(ui, ("settings.rej", id), &list, &mut d.stack_rejection);
                        });
                        field(&mut cols[0], width[0], NAMES[0][1], |ui| {
                            ui.add(egui::DragValue::new(&mut d.drizzle_scale).range(0.1..=3.0).speed(0.1));
                        });
                        field(&mut cols[last], width[1], NAMES[1][0], |ui| {
                            let list = words(&["none", "additive", "multiplicative", "additive+scaling", "multiplicative+scaling"]);
                            list_of(ui, ("settings.norm", id), &list, &mut d.stack_norm);
                        });
                        field(&mut cols[last], width[1], NAMES[1][1], |ui| {
                            ui.add(egui::DragValue::new(&mut d.planet_stack_percent).range(1..=100).suffix(" %"));
                        });
                    });
                    ui.checkbox(&mut d.run_warnings, self.tr("Warn before stacking and calibration")).on_hover_text(crate::l10n::t(
                        "Before the run, shows the settings that would spoil the result and the masters that do not match the lights, each with a button that corrects it",
                    ));
                });
                ui.add_space(4.0);
                crate::qt::group(ui, self.tr("Engine"), |ui| {
                    const NAMES: [&[&str]; 2] = [&["Threads (0 = all cores):", "FITS extension:"], &["Save format:"]];
                    ui.columns(columns_for(ui, &NAMES, 110.0), |cols| {
                        let last = cols.len() - 1;
                        let width = [labels_width(&cols[0], NAMES[0]), labels_width(&cols[0], NAMES[1])];
                        field(&mut cols[0], width[0], NAMES[0][0], |ui| {
                            ui.add(egui::DragValue::new(&mut d.threads).range(0..=256));
                        });
                        field(&mut cols[0], width[0], NAMES[0][1], |ui| {
                            ui.add(egui::TextEdit::singleline(&mut d.fits_ext).hint_text("fit").desired_width(60.0));
                        });
                        field(&mut cols[last], width[1], NAMES[1][0], |ui| {
                            use crate::settings::SaveBits;
                            let list = [(SaveBits::Bits16, self.tr("16-bit").to_string()), (SaveBits::Bits32F, self.tr("32-bit float").to_string())];
                            list_of(ui, ("settings.savebits", id), &list, &mut d.save_format);
                        });
                    });
                    let width = labels_width(ui, &["Scripts folder:"]);
                    let row = PathRow { width, hint: "", program: None, page: None };
                    if row.show(ui, "Scripts folder:", &mut d.scripts_dir) {
                        self.pending.push(Pending::PickToolFile { window: id, key: "settings_scripts_dir_dir".into() });
                    }
                });
        });

        if check_now {
            // The check runs now, with the draft the user is looking at; the window opens beside
            // the Settings dialog, which stays as it is until OK or Cancel.
            self.start_update_check(true);
            if !self.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Update)) {
                self.state.add_window("Check for updates", WindowKind::Update, [660.0, 560.0]);
            }
        }
        if ok_clicked {
            self.pending.push(crate::app::Pending::ApplySettings { id, draft: Box::new(d.clone()) });
        }
        if cancel_clicked {
            self.pending.push(Pending::CloseWindow(id));
        }

        if let Some(w) = self.state.window_mut(id)
            && let WindowKind::Settings { draft } = &mut w.kind
        {
            **draft = d;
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
        let mut draft = Box::new(self.settings.clone());
        self.found_tools = astrot_engine::discover_tools();
        fill_found_tools(&mut draft, &self.found_tools);
        let id = self.state.add_window(self.tr("Settings"), WindowKind::Settings { draft }, [720.0, 775.0]);
        self.state.activate(id);
        id
    }

    /// Apply a confirmed settings draft to the reference, the engine and the session store
    /// (`SettingsDialog::saveSettings` writes QSettings on OK; every change works without
    /// a restart here).
    pub(crate) fn apply_settings(&mut self, id: u64, draft: crate::settings::AppSettings) {
        let old_default_stretch = self.settings.default_stretch;
        // The values this window does not show may have changed since it was opened.
        self.settings = crate::settings::AppSettings {
            first_steps_done: self.settings.first_steps_done,
            start_panel: std::mem::take(&mut self.settings.start_panel),
            masters_dir: std::mem::take(&mut self.settings.masters_dir),
            ..draft
        };
        self.settings.native_paths();
        self.session.default_profile = self.workspace_profile_name();
        self.settings.apply_to_engine(&mut self.session.engine);
        self.session.engine.save_preferences();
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

/// The most the body of a window that fills its height may take beyond it and still be fitted
/// by lowering it; past this the rows really do not fit and the window grows or scrolls.
const FILL_SLACK: f32 = 60.0;

/// What the Browse button of a text row chooses: a file to read, where to write, or a folder.
/// The rows of a command that read an image from a file: an open image does as well.
pub(crate) fn image_rows(command: &str) -> &'static [&'static str] {
    match command {
        "nb_integration" => &["ha", "sii", "oiii"],
        "rgbcomp" => &["red", "green", "blue"],
        "header_import" | "copy_astrometry" => &["from"],
        "cbe" => &["reference"],
        "register" => &["flat", "extref"],
        "seqapplyreg" => &["flat"],
        "wavescale_dark_enhance" => &["mask"],
        "supernova_scan" => &["ref_image"],
        "seqrl" | "seqsb" | "seqwiener" => &["loadpsf"],
        "start_ls" => &["dark", "flat"],
        "calibrate" => &["bias", "dark", "flat"],
        "calibrate_single" => &["bias", "dark", "flat", "target"],
        "mask_from_channel" | "mask_from_lum" => &["filename"],
        "addmax" | "addwcs" | "fdiv" | "iadd" | "idiv" | "imul" | "isub" => &["file"],
        _ => &[],
    }
}

/// The open image and its revision behind a file of [`AstroTApp::view_file`].
fn view_of(path: &str) -> Option<(u64, u64)> {
    let path = std::path::Path::new(path);
    let (doc, revision) = path.file_name()?.to_str()?.strip_prefix("view")?.strip_suffix(".fit")?.split_once("-r")?;
    let found = (doc.parse().ok()?, revision.parse().ok()?);
    (path.parent()? == astrot_core::scratch::views()).then_some(found)
}

/// The title of the open image behind `path`, when it is one.
pub(crate) fn view_title<'a>(path: &str, views: &'a [(u64, String)]) -> Option<&'a str> {
    let (doc, _) = view_of(path)?;
    views.iter().find(|v| v.0 == doc).map(|v| v.1.trim_end_matches('*'))
}

pub(crate) enum ImageChoice {
    File,
    View(u64),
}

/// The list a button opens to choose an image: the open ones, then a file. With no image open the
/// button goes straight to the files.
pub(crate) fn image_menu(button: &egui::Response, views: &[(u64, String)]) -> Option<ImageChoice> {
    if views.is_empty() {
        return button.clicked().then_some(ImageChoice::File);
    }
    let mut chosen = None;
    egui::Popup::menu(button).show(|ui| {
        let file = crate::l10n::t("From File...");
        let mut texts: Vec<&str> = views.iter().map(|v| v.1.trim_end_matches('*')).collect();
        texts.push(file);
        crate::qt::menu_fit(ui, &texts);
        for (doc, title) in views {
            if crate::qt::menu_item(ui, false, title.trim_end_matches('*')).clicked() {
                chosen = Some(ImageChoice::View(*doc));
            }
        }
        ui.separator();
        if crate::qt::menu_item(ui, false, file).clicked() {
            chosen = Some(ImageChoice::File);
        }
    });
    chosen
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileRole {
    Open,
    Save,
    Folder,
}

/// The text rows that name a file or a folder get the Browse button of the reference's file rows (its
/// dialogs pair every path with a `QFileDialog`). The row says what it is through its key, its
/// label and its tooltip: names, prefixes, sequences, coordinates and patterns stay plain text.
pub(crate) fn file_role(command: &str, p: &Param) -> Option<FileRole> {
    let ParamKind::Text { default, multiline: false } = p.kind else { return None };
    if matches!((command, p.key), ("signature_insert", "image") | ("nb_integration", "ha" | "sii" | "oiii")) {
        return Some(FileRole::Open);
    }
    let key = p.key;
    let label = p.label.to_ascii_lowercase();
    let tip = p.tooltip.to_ascii_lowercase();
    if default.contains(',')
        || matches!(key, "prefix" | "mask" | "pattern" | "name" | "mode" | "source")
        || label.contains("prefix")
        || label.contains("sequence")
        || label.contains("pattern")
        || label.contains("mask")
        || tip.starts_with("name of the new")
    {
        return None;
    }
    let folder_key = matches!(key, "dir" | "folder" | "dest" | "outdir") || key.ends_with("_dir");
    if folder_key || label.contains("folder") || label.contains("directory") || tip.contains("of a directory") {
        return Some(FileRole::Folder);
    }
    let named_file = matches!(
        key,
        "file"
            | "path"
            | "from"
            | "ref"
            | "reference"
            | "ref_image"
            | "catfile"
            | "dat"
            | "disto_file"
            | "model"
            | "filename"
            | "out"
            | "output"
            | "profile"
    ) || label.contains("file")
        || label.contains("csv");
    if !named_file {
        return None;
    }
    let writes = command.starts_with("save")
        || command.starts_with("export")
        || matches!(key, "out" | "output")
        || label.contains("output")
        || label.contains("save")
        || tip.contains("written")
        || tip.contains("writes")
        || tip.starts_with("save as")
        || tip.starts_with("where ")
        || tip.contains(" into a ");
    // "File the command reads or writes": a file to read, unless the command is a save.
    let reads = tip.contains("reads") && !command.starts_with("save");
    Some(if writes && !reads { FileRole::Save } else { FileRole::Open })
}

/// The extensions of the Save: the reference's (`MainWindow::saveFile`), then WebP.
const SAVE_EXTENSIONS: &[&str] = &["fit", "fits", "fts", "xisf", "tif", "tiff", "png", "jpg", "jpeg", "webp"];

/// Extension accepted by the built-in file browser for the given mode.
/// Mirrors `MainWindow::openFile` (FITS/XISF/TIFF/PNG/JPG/RAW) and
/// `MainWindow::saveFile` filters (FITS/XISF/TIFF/PNG/JPG).
pub fn save_file_accept(mode: BrowserMode, ext: &str) -> bool {
    match mode {
        BrowserMode::Open => {
            ["fit", "fits", "fts", "fz", "xisf", "tif", "tiff", "png", "jpg", "jpeg", "webp", "bmp", "jxl", "pnm", "ppm", "pgm"]
                .contains(&ext)
                || astrot_io::raw::is_raw_ext(ext)
        }
        BrowserMode::Save => SAVE_EXTENSIONS.contains(&ext),
        BrowserMode::Script => ["atsf", "ssf"].contains(&ext),
        BrowserMode::JsEdit | BrowserMode::JsSave => ext == "js",
        // A pick row takes any file the browser shows: the command decides what it can read.
        BrowserMode::Pick | BrowserMode::PickSave | BrowserMode::PickMany => true,
        BrowserMode::ProjectOpen | BrowserMode::ProjectSave => ext == "astrotproj",
        BrowserMode::Home | BrowserMode::PickDir | BrowserMode::ProjectRelink => false,
    }
}

/// A row of the Settings that names a program or a folder: the text takes all the width its mark
/// and its buttons leave, up to the right edge of the group.
#[derive(Clone, Copy)]
struct PathRow {
    /// Width of the column of the labels.
    width: f32,
    hint: &'static str,
    /// The program the path must be; none for a folder.
    program: Option<Program>,
    /// The page of the Download button and what it says under the pointer.
    page: Option<(&'static str, &'static str)>,
}

impl PathRow {
    /// Draws the row; true when Browse was pressed.
    fn show(self, ui: &mut egui::Ui, label: &str, value: &mut String) -> bool {
        let mut browse = false;
        field(ui, self.width, label, |ui| {
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some((url, tip)) = self.page
                    && ui.button(crate::l10n::t("Download")).on_hover_text(crate::l10n::t(tip)).clicked()
                {
                    crate::updates_ui::open_in_browser(url);
                }
                browse = ui.button(crate::l10n::t("Browse...")).clicked();
                match self.program {
                    Some(program) => program_mark(ui, value, program),
                    None => {
                        ui.label(path_mark(value, true))
                            .on_hover_text(crate::l10n::t("Type a full path, or paste it: green means the path exists on disk."));
                    }
                }
                ui.add(egui::TextEdit::singleline(value).hint_text(crate::l10n::t(self.hint)).desired_width(ui.available_width()));
            });
        });
        browse
    }
}

/// A list of the Settings: each value with the name it shows, up to 220 px.
fn list_of<T: Clone + PartialEq>(ui: &mut egui::Ui, id: (&str, u64), items: &[(T, String)], value: &mut T) {
    let shown = items.iter().find(|x| x.0 == *value).map_or("", |x| x.1.as_str());
    // the gap leaves the next column its own room
    let width = (ui.available_width() - 14.0).min(220.0);
    egui::ComboBox::from_id_salt(id).selected_text(shown).width(width).truncate().show_ui(ui, |ui| {
        for (v, name) in items {
            crate::qt::menu_pick(ui, value, v.clone(), name);
        }
    });
}

/// Path validity marker of the Paths and Integrations rows: green when the path exists with the
/// expected kind (file or directory), gray "none" when empty, red when the type is wrong.
pub(crate) fn path_mark(value: &str, want_dir: bool) -> RichText {
    let t = PALETTE;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return RichText::new(crate::l10n::t("none")).small().color(t.status_text);
    }
    let p = std::path::Path::new(trimmed);
    let ok = if want_dir { p.is_dir() } else { p.is_file() };
    if ok {
        RichText::new(crate::l10n::t("ok")).small().color(t.log_success)
    } else {
        RichText::new(crate::l10n::t("missing")).small().color(t.log_error)
    }
}

/// The marker of the row of an external program: green only when the path is the program itself,
/// with what is wrong and what to do when the pointer is over it.
fn program_mark(ui: &mut egui::Ui, value: &str, program: Program) {
    let t = PALETTE;
    let (text, color, tip) = if value.trim().is_empty() {
        ("none", t.status_text, "Type a full path, or paste it: green means the program is there.")
    } else {
        match astrot_engine::check_program(value, program) {
            ProgramPath::Ready(_) => ("ok", t.log_success, "Type a full path, or paste it: green means the program is there."),
            ProgramPath::Installer => (
                "installer",
                t.log_error,
                "This file is the installer, not the program. Open it to install the program, then press Search Again.",
            ),
            ProgramPath::NotExecutable => {
                ("not a program", t.log_error, "This computer cannot start this file. Choose the executable of the program.")
            }
            ProgramPath::Missing => {
                ("missing", t.log_error, "The program is not at this path. Choose its executable, or press Search Again.")
            }
        }
    };
    ui.label(RichText::new(crate::l10n::t(text)).small().color(color)).on_hover_text(crate::l10n::t(tip));
}

/// The values of a tool that belong to its image: what its window reads in the header, and the
/// points, the boxes and the regions drawn on the frame.
pub(crate) fn keys_of_image(command: &str, values: &serde_json::Map<String, Value>) -> Vec<&'static str> {
    let mut keys: Vec<&'static str> = match command {
        "platesolve" => vec!["ra", "dec", "pixelscale"],
        "resample" => vec!["width", "height"],
        "focal_plane" => vec!["pixel", "focal", "aperture"],
        "crop_rotate" => vec!["angle", "cx", "cy", "crop_w", "crop_h"],
        "isophote" => vec!["cx", "cy"],
        "dynpsf" => vec!["x", "y"],
        "linear_defect" => vec!["p0", "p1", "mid"],
        "snr_tool" => vec!["roi", "bg"],
        _ => Vec::new(),
    };
    if values.contains_key("region") {
        keys.extend(["region", "bg"]);
    }
    // four numbers that together are a box
    const BOX: [&str; 4] = ["left", "top", "width", "height"];
    if BOX.iter().all(|k| values.contains_key(*k)) {
        keys.extend(BOX);
    }
    keys.extend(["sel_rect", "ls_cx", "ls_cy"].into_iter().filter(|k| values.contains_key(*k)));
    // the lists of points and polygons
    keys.extend(["exclude", "samples_at", "stars"].into_iter().filter(|k| values.get(*k).is_some_and(Value::is_array)));
    keys
}

/// The first lines of the log of `PlateSolvingDialog::onSolve`, which clears it.
fn solve_log_head(values: &Value) -> Vec<String> {
    let g = |k: &str| values.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    vec![
        "Starting Solver...".to_string(),
        format!(
            "Parameters: RA={}, Dec={}, Radius={}, PixelScale={:.3}",
            astrot_core::cfmt::fmt_g(g("ra")),
            astrot_core::cfmt::fmt_g(g("dec")),
            astrot_core::cfmt::fmt_g(g("radius")),
            g("pixelscale")
        ),
    ]
}

/// How a preview canvas fits and bounds its zoom (screen pixels per image pixel).
#[derive(Debug, Clone, Copy)]
pub(crate) struct CanvasStyle {
    /// Margin kept on every side by the fit.
    margin: f32,
    /// Factor applied to the fit.
    fit_scale: f32,
    /// Bounds of the fit.
    fit_bounds: Option<(f32, f32)>,
    /// Bounds of the zoom.
    zoom_bounds: (f32, f32),
}

impl CanvasStyle {
    pub(crate) fn of(command: &str, longest_side: f32) -> Self {
        match command {
            // RawEditorCanvas: fitToView (20 px margin, capped at 1:1 on the preview of at most
            // 2048 px), from 0.05 to 20 (preview pixels)
            "raw_editor" => {
                let sf = if longest_side > 2048.0 { 2048.0 / longest_side } else { 1.0 };
                Self { margin: 10.0, fit_scale: 1.0, fit_bounds: Some((0.05 * sf, sf)), zoom_bounds: (0.05 * sf, 20.0 * sf) }
            }
            // QGraphicsView::fitInView (2 px margin)
            "multiscale" | "multiscale_decomp" => Self { margin: 2.0, fit_scale: 1.0, fit_bounds: None, zoom_bounds: (0.02, 40.0) },
            // AstroSpikeCanvas: 0.95 of the fit
            "astrospike" => Self { margin: 0.0, fit_scale: 0.95, fit_bounds: None, zoom_bounds: (0.02, 40.0) },
            _ => Self { margin: 0.0, fit_scale: 1.0, fit_bounds: None, zoom_bounds: (0.05, 20.0) },
        }
    }
}

/// The paths of the Settings that are empty or do not lead to the program (an installer, a file
/// that is gone), filled with the programs found on this computer.
fn fill_found_tools(d: &mut crate::settings::AppSettings, found: &astrot_engine::ToolPaths) {
    for (field, value, program) in [
        (&mut d.graxpert_path, &found.graxpert, Some(Program::GraXpert)),
        (&mut d.starnet_path, &found.starnet, Some(Program::StarNet)),
        (&mut d.astap_exe, &found.astap_exe, Some(Program::Astap)),
        (&mut d.astap_database, &found.astap_db, None),
        (&mut d.rcastro_exe, &found.rcastro, Some(Program::RcAstro)),
    ] {
        let unusable = program.is_some_and(|p| !matches!(astrot_engine::check_program(field, p), ProgramPath::Ready(_)));
        if (field.trim().is_empty() || unusable)
            && let Some(v) = value
        {
            *field = v.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tool window shows the reason of an engine error, without the parameter or the command
    /// the engine names for the console.
    #[test]
    fn a_dialog_error_keeps_the_reason_alone() {
        assert_eq!(plain_error("invalid parameter `nbextract`: it must be plate solved"), "it must be plate solved");
        assert_eq!(
            plain_error("Recombine: operation `recombine_luminance` is not supported for this image: needs a mono source"),
            "Recombine: needs a mono source"
        );
        assert_eq!(plain_error("script error at line 3: no such file"), "script error at line 3: no such file");
        assert_eq!(plain_error("invalid parameter `x"), "invalid parameter `x", "an unclosed name stays as written");
    }

    /// The rows that read an image name a parameter of their command, take the title of an open
    /// image, give the command its file, and follow the changes made to it.
    #[test]
    fn an_open_image_does_where_a_file_is_asked() {
        let mut app = AstroTApp::new();
        for spec in app.session.engine.commands() {
            for key in image_rows(spec.name) {
                assert!(spec.params.iter().any(|p| p.key == *key), "{} has no `{key}`", spec.name);
            }
        }
        let sky = crate::session::synthetic_sky(40, 30, 1, 1).unwrap();
        let doc = app.session.add_image("Ha.fit", sky, None);
        let mut values = json!({});
        app.take_view(&mut values, "ha", doc);
        let path = values["ha"].as_str().unwrap().to_string();
        assert!(std::path::Path::new(&path).is_file());
        assert_eq!(view_title(&path, &app.open_views()), Some("Ha.fit"));
        assert_eq!(view_title("C:/x/view1-r1.fit", &app.open_views()), None, "a file of the user keeps its name");
        assert!(!app.refresh_view_files("nb_integration", &mut values));
        app.session.apply(doc, "neg", &json!({})).unwrap();
        assert!(app.refresh_view_files("nb_integration", &mut values));
        assert_ne!(values["ha"].as_str().unwrap(), path);
        // the Import of the Header Editor gives the number of the image
        let read = app.resolve_views("header_import", json!({ "from": doc })).unwrap();
        assert!(read["from"].as_str().is_some_and(|p| std::path::Path::new(p).is_file()), "{read}");
    }

    /// The file rows of the tool windows and what their Browse chooses.
    #[test]
    fn text_rows_that_name_files_get_their_browse_role() {
        let engine = astrot_engine::Engine::new();
        let role = |c: &str, k: &str| {
            let spec = engine.find(c).expect(c);
            let p = spec.params.iter().find(|p| p.key == k).expect(k);
            file_role(c, p)
        };
        assert_eq!(role("jsonmetadata", "out"), Some(FileRole::Save));
        assert_eq!(role("copy_astrometry", "from"), Some(FileRole::Open));
        assert_eq!(role("hips_fetch", "out"), Some(FileRole::Save));
        // a name or the coordinates of a line are not files
        if std::env::var_os("ASTROT_DUMP_ROLES").is_some() {
            for spec in engine.commands() {
                for p in spec.params {
                    if let Some(r) = file_role(spec.name, p) {
                        eprintln!("{:<28} {:<12} {:<8?} {:<40} {}", spec.name, p.key, r, p.label, p.tooltip);
                    }
                }
            }
        }
    }

    #[test]
    fn the_calibration_and_solve_boxes_are_the_ones_of_tstar() {
        // the texts are those of the language of the session: compared through the catalogue
        let t = |s: &str| crate::l10n::t(s).to_string();
        let (title, text) = completion_notice("platesolve", None).expect("the solve box");
        assert_eq!((title, text), (t("Success"), t("Plate solving successful.\nSolution applied.")));
        let data = json!({ "k": [1.1, 1.0, 0.9], "background": [0.01, 0.02, 0.03], "offset": [0.0, 0.001, -0.002] });
        let (title, text) = completion_notice("pcc", Some(&data)).expect("the PCC box");
        assert_eq!(title, t("PCC Result"));
        assert!(text.contains("1.100000") && text.contains("0.900000") && text.contains("1.00000e-02"), "{text}");
        assert!(text.ends_with("-2.00000e-03") && !text.contains('%'), "{text}");
        let data = json!({ "k": [1.2, 1.0, 0.8], "stars": 42, "rg": {"sigma": 0.02}, "bg": {"sigma": 0.04} });
        let (title, text) = completion_notice("spcc", Some(&data)).expect("the SPCC box");
        assert_eq!(title, t("SPCC Complete"));
        assert!(text.contains("42") && text.contains("affine") && text.contains("1.2000") && text.contains("0.0316"), "{text}");
        let data_diag = json!({ "k": [1.2, 1.0, 0.8], "model": "diagonal", "stars": 42, "rg": {"sigma": 0.02}, "bg": {"sigma": 0.04} });
        let (_, text_diag) = completion_notice("spcc", Some(&data_diag)).expect("the diagonal SPCC box");
        assert!(text_diag.contains("diagonal") && !text_diag.contains("affine"), "{text_diag}");
        let data_mat = json!({ "k": [1.2, 1.0, 0.8], "model": "matrix", "stars": 42, "rg": {"sigma": 0.02}, "bg": {"sigma": 0.04} });
        let (_, text_mat) = completion_notice("spcc", Some(&data_mat)).expect("the matrix SPCC box");
        assert!(text_mat.contains("matrix"), "{text_mat}");
        assert!(completion_notice("asinh", None).is_none());
    }

    /// A text field over a list parameter is split before the command runs: the frames of a
    /// mosaic become a list of files, the control points of a curve a list of numbers.
    #[test]
    fn list_text_fields_are_split_into_the_canonical_list() {
        let engine = astrot_engine::Engine::new();
        let mosaic = engine.find("wcs_mosaic_builder").expect("the mosaic command").params;
        let base = engine.dialog_defaults("wcs_mosaic_builder");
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

    /// Every group box starts at a row its window really has, so no row falls out of a box and
    /// the boxes keep every row of the window, in order.
    #[test]
    fn the_group_boxes_start_at_rows_of_their_window() {
        let e = astrot_engine::Engine::new();
        for (command, starts) in PARAM_GROUPS {
            let spec = e.find(command).unwrap_or_else(|| panic!("{command} is a command")).params;
            for (key, _) in *starts {
                assert!(spec.iter().any(|p| p.key == *key), "{command}.{key} is not a row of the window");
            }
            let groups = param_groups(command, spec);
            assert_eq!(groups.iter().map(|(_, rows)| rows.len()).sum::<usize>(), spec.len(), "{command}");
            assert!(!groups[0].0.is_empty() || starts[0].1.is_empty(), "{command}: the first rows sit outside any box");
        }
    }

    #[test]
    fn overlay_writes_every_param_default() {
        let e = astrot_engine::Engine::new();
        for c in ["asinh", "ghs", "astro_stretch", "mtf", "scnr", "binxy", "resample", "crop", "pm", "perfectpalette"] {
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
        // The reference DebayerDialog: "Detected: (no image)" without a target, "Detected: (unknown)"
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
        let base = s.engine.dialog_defaults("perfectpalette").unwrap();
        let spec = s.engine.find("perfectpalette").unwrap();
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
        let (doc, _) = s.apply_new_view(None, "perfectpalette", &values, "Perfect Palette").unwrap();
        let out = &s.doc(doc).unwrap().image;
        assert_eq!(out.channels(), 3);
        // SHO without SII: R = SII = Ha copy, G = Ha, B = OIII, divided by the maximum.
        assert_eq!(out.plane(0).unwrap()[0], 1.0);
        assert_eq!(out.plane(1).unwrap()[0], 1.0);
        assert!((out.plane(2).unwrap()[0] - 2.0 / 3.0).abs() < 1e-6);
        assert!(new_view_command("perfectpalette"));
    }

    /// The value of a start in one spelling: the lists as text, the channels by their letters.
    fn plain(v: &Value) -> String {
        match v {
            Value::Null => String::new(),
            Value::Array(a) if a.len() == 3 && a.iter().all(Value::is_boolean) => {
                "rgb".chars().zip(a).filter(|(_, on)| on.as_bool() == Some(true)).map(|(c, _)| c).collect()
            }
            Value::Array(a) => a.iter().map(plain).collect::<Vec<_>>().join(","),
            Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), |x| format!("{:.6}", x as f32)),
            Value::String(s) => match s.trim().parse::<f64>() {
                Ok(x) => format!("{:.6}", x as f32),
                Err(_) if s.contains([',', '\n']) => s.split([',', '\n']).map(|w| plain(&json!(w.trim()))).collect::<Vec<_>>().join(","),
                Err(_) => s.trim().to_ascii_lowercase(),
            },
            other => other.to_string(),
        }
    }

    fn at<'a>(values: &'a Value, key: &str) -> &'a Value {
        values.get(key).or_else(|| key.split('.').try_fold(values, |v, k| v.get(k))).unwrap_or(&Value::Null)
    }

    /// What the window of a command opens on.
    fn window_start(e: &astrot_engine::Engine, spec: &astrot_engine::CommandSpec) -> Option<Value> {
        let mut window = overlay_defaults(spec.params, e.dialog_defaults(spec.name)?);
        if let Some(init) = crate::tstar_dialogs::layout_for(spec.name).and_then(|l| l.init) {
            init(&mut window);
        }
        Some(window)
    }

    /// The rows with a start of their own, by command (all of them for an empty list): the example of
    /// a place, a name or a size to give, and what only a window does (its views, its rectangle).
    const START_OF_THE_WINDOW: &[(&str, &[&str])] = &[
        ("astrobin_export", &["out"]),
        ("background_neutralization", &["width", "height"]),
        ("boxselect", &["op"]),
        ("conesearch", &["tag", "log"]),
        ("convert", &["out"]),
        ("crop", &["w", "h"]),
        ("crop_rotate", &["rotated"]),
        ("curves", &["points"]),
        ("debayer", &["method"]),
        ("derotate", &["r"]),
        ("dynpsf", &["x", "y"]),
        ("eqcrop", &[]),
        ("field_rotation", &["ra", "dec"]),
        ("gaia_library", &["action"]),
        ("isophote", &["open_views"]),
        ("profile", &["from", "to"]),
        ("raw_editor", &["luma_curve", "red_curve", "green_curve", "blue_curve"]),
        ("register_comet", &[]),
        ("rgradient", &[]),
        ("seqprofile", &["from", "to"]),
        ("seqpsf", &["seq"]),
        ("seqsubsky", &["seq", "method"]),
        ("show", &["name"]),
        ("slap", &[]),
        ("star_analysis", &["list"]),
        ("subsky", &["method"]),
        ("thresh", &[]),
        ("wcs_mosaic_builder", &["files"]),
    ];

    /// The rows a bare command leaves empty, and fills with the same value when it runs.
    const START_IN_THE_COMMAND: &[(&str, &[&str])] = &[
        ("catquery", &["out"]),
        ("ccm", &[]),
        ("cosme", &["hot", "cold"]),
        ("cosme_cfa", &["hot", "cold"]),
        ("findstar", &["layer"]),
        ("histogram", &["bins"]),
        ("icc_assign", &["intent"]),
        ("icc_convert_to", &["intent"]),
        ("import", &["bayer"]),
        ("larsen", &["center"]),
        ("makepsf", &[]),
        ("mpp", &[]),
        ("nbextract", &[]),
        ("pcc", &["limitmag"]),
        ("pm", &["rescale"]),
        ("psf", &["channel"]),
        ("register_mpp", &[]),
        ("resample", &["width", "height"]),
        ("seqapplyreg", &[]),
        ("seqccm", &[]),
        ("seqfindstar", &["layer", "maxstars"]),
        ("seqpsf", &["channel"]),
        ("seqrl", &[]),
        ("setfindstar", &[]),
        ("spcc", &["rwl", "gwl", "bwl"]),
        ("stack_mpp", &[]),
        ("start_ls", &[]),
        ("trixel", &["p"]),
    ];

    fn known_start(command: &str, key: &str) -> bool {
        let listed = |(name, keys): &(&str, &[&str])| *name == command && (keys.is_empty() || keys.contains(&key));
        START_OF_THE_WINDOW.iter().any(listed) || START_IN_THE_COMMAND.iter().any(listed)
    }

    #[test]
    fn a_command_without_options_does_what_its_window_opens_on() {
        let e = astrot_engine::Engine::new();
        let mut different = Vec::new();
        for spec in e.commands().iter().filter(|s| !s.params.is_empty()) {
            let Some(window) = window_start(&e, spec) else { continue };
            let Some((words, bare)) = e.bare_values(spec.name) else {
                different.push(format!("{}: the defaults do not parse", spec.name));
                continue;
            };
            for p in spec.params {
                let (w, c) = (plain(at(&window, p.key)), plain(at(&bare, p.key)));
                // An empty row is one to fill: the command holds the word it cannot do without.
                let to_fill = w.is_empty() && !words.is_empty();
                let known = known_start(spec.name, p.key) || (spec.name == "fx" && !fx_rows("orton_glow").contains(&p.key));
                if w != c && !to_fill && !known {
                    different.push(format!("{}.{}: window `{w}`, command `{c}`", spec.name, p.key));
                }
            }
        }
        let fx = e.commands().iter().find(|s| s.name == "fx").expect("the effects");
        for effect in ["orton_glow", "soft_focus", "bloom", "vignette", "split_tone", "film_grain"] {
            let mut window = window_start(&e, fx).expect("the window");
            window["effect"] = json!(effect);
            take_effect_defaults(&e, &mut window);
            let line = (fx.parse)(&[format!("-effect={effect}")]).expect("the effect");
            for key in fx_rows(effect) {
                if plain(&window[*key]) != plain(&line[*key]) {
                    different.push(format!("fx {effect}.{key}: window {}, command {}", window[*key], line[*key]));
                }
            }
        }
        assert!(different.is_empty(), "{} differences:\n{}", different.len(), different.join("\n"));
    }

    #[test]
    fn a_process_of_the_script_console_starts_as_its_window() {
        let e = astrot_engine::Engine::new();
        let mut different = Vec::new();
        for (id, line) in crate::jsconsole::process_default_lines() {
            let Ok(mut words) = astrot_engine::words::split(&line) else { continue };
            let name = words.remove(0);
            let Ok((canon, values)) = e.parse_words(&name, &words) else { continue };
            let Some(spec) = e.find(&canon).filter(|s| !s.params.is_empty()) else { continue };
            let Some(window) = window_start(&e, spec) else { continue };
            for p in spec.params {
                let (w, c) = (plain(at(&window, p.key)), plain(at(&values, p.key)));
                let known = known_start(spec.name, p.key);
                if w != c && !w.is_empty() && !c.is_empty() && !known {
                    different.push(format!("{id} ({canon}).{}: window `{w}`, console `{c}`", p.key));
                }
            }
        }
        assert!(different.is_empty(), "{} differences:\n{}", different.len(), different.join("\n"));
    }
}
