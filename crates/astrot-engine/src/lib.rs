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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The policy above is about production code: a test that cannot fail loudly is not a test,
// so the unit tests of this crate may unwrap, expect and assert directly.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable, clippy::approx_constant))]
// The element loops run on every core through `parx`, which indexes rows by position.
#![allow(clippy::needless_range_loop)]

mod commands;
pub use astrot_calib::DARK_TEMPERATURE_TOLERANCE;
pub mod frames;
pub use commands::moving;
pub use commands::period;
pub use commands::solar_objects;
pub use commands::timeseries;
pub mod limits;
mod live_watch;
use astrot_par as parx;
mod registry;
mod script;
pub mod words;

pub use commands::aavso_batch::{AavsoRow, format_extended as aavso_extended, rows_of as aavso_rows};
pub use commands::acquisition::{Acquisition, FilterTotal, acquisition_summary, integration_forecast};
pub use commands::ai_ops::uses_ai_components;
pub use commands::ai_runtime::{AiComponents, ai_components};
pub use commands::annotate::{BurnOptions as BurnAnnotations, burn as burn_annotations, items_of as annotation_items};
pub use commands::astrospike::spike_stars as astrospike_stars;
pub use commands::batch_process::{batch_refusal, bundles_file, images_of};
pub use commands::colour::{RgbLayer, compose_lrgb, compose_rgb_layers};
pub use commands::debayer::detect_pattern_from_header;
pub use commands::external_tools::{
    CosmicPlan, Program, ProgramPath, ToolPaths, check_program, cosmic_plan, cosmic_plan_command, cosmic_ready, discover_tools,
};
pub use commands::icc::in_srgb;
pub use commands::limited_by_mask;
pub use commands::live_filters::{LiveFrame, LiveFrameStatus};
pub use commands::live_run::{LIVE_ERROR_FILE, LIVE_ERROR_SESSION, LiveStackControl};
pub use commands::measure::kept_region_names;
pub use commands::panelstats::{PanelStats, PanelStatus, tstar_panel_stats};
pub use commands::params::normalize_lists;
pub use commands::pixelmath::merge_headers;
pub use commands::process_dialogs::resize_bilinear as mask_resize_bilinear;
pub use commands::rgbalign::{ChannelFit, ChannelMoves, MOVE_REACH, channel_fit};
pub use commands::shapes_mask as mask_preview_from_shapes;
pub use commands::solar::{preset_values as solar_preset_values, preset_xml as solar_preset_xml};
pub use commands::surface_mosaic::{surface_panel, upright};
pub use commands::wcs_check::WCS_MISMATCH;
pub use commands::web_export::{WebOptions, web_bytes, web_picture, web_shown};
pub use commands::{
    CalibrationPoint, SpccCurveRole, SpccLists, SpccPlotCurve, SpccViewerQuery, display_luts as tstar_display_luts, generate_tstar_mask,
    lut_lookup as tstar_lut_lookup, parse_distribution, read_distribution, spcc_lists, spcc_selection_curves,
};
pub use registry::{CommandSpec, InfoSource, Origin, Param, ParamKind};
pub use script::{ScriptLine, parse_script};

use std::path::{Path, PathBuf};

use astrot_core::{Error, Image, Result, RowOrder, SampleFormat};
use serde_json::{Value, json};

/// What a command produced.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Outcome {
    /// Human-readable output (the engine prints these as `log:` lines).
    pub messages: Vec<String>,
    /// Structured result (e.g. statistics) for programmatic callers.
    pub data: Option<Value>,
}

impl Outcome {
    pub fn msg(m: impl Into<String>) -> Self {
        Self { messages: vec![m.into()], data: None }
    }
}

/// The deconvolution kernel of the session (the engine `com.kernel`, `com.kernelsize` and
/// `com.kernelchannels`): a square of `size` by `size` samples, `channels` of them, row major,
/// with its current row orientation tracked so deconvolution and save/load can reconcile FITS row order.
#[derive(Debug, Clone, PartialEq)]
pub struct Kernel {
    pub size: usize,
    pub channels: usize,
    /// Row order in which the PSF samples are currently stored.
    pub orientation: RowOrder,
    pub data: Vec<f32>,
}

/// One executed command, as stored in the engine history.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    pub command: String,
    pub params: Value,
    /// AstroT version that executed the command.
    pub version: &'static str,
    /// Seconds since the Unix epoch (UTC) when the command finished.
    pub unix_time: u64,
}

/// The commands that move the pixels of the whole frame, whatever their values: the mask goes
/// through the same command. `crop_rotate` and `autocrop` move the mask themselves.
const MOVES_PIXELS: &[&str] = &["crop", "mirror", "rotate", "binxy", "binning", "resample", "resizecanvas"];

/// A rectangle in the engine selection coordinates (`com.selection`): `x` from the left edge, `y`
/// from the top edge of the displayed image, `w` x `h` pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Selection {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl Selection {
    /// `true` when the rectangle lies inside a `width` x `height` image.
    pub fn fits(&self, width: usize, height: usize) -> bool {
        self.w > 0 && self.h > 0 && self.x + self.w <= width && self.y + self.h <= height
    }
}

/// The measurements of one `seqpsf` run (the engine `com.seq.photometry[i]`): the magnitude of every
/// frame of a sequence, in their order, `None` where the frame had none.
#[derive(Debug, Clone, PartialEq)]
pub struct PhotometrySet {
    /// Name of the sequence the measurements were made on.
    pub sequence: String,
    /// Magnitude of each frame; `None` when the star or its photometry was not found.
    pub magnitudes: Vec<Option<f64>>,
    /// Error of the magnitude of each frame (`psf->s_mag`).
    pub errors: Vec<Option<f64>>,
    /// Signal-to-noise ratio of each frame, in decibels (`psf->SNR`).
    pub snrs: Vec<Option<f64>>,
}

/// The photometry of the session: the engine `com.magOffset`, `com.seq.photometry`,
/// `com.seq.reference_star` and `com.seq.reference_mag`.
#[derive(Debug, Clone, PartialEq)]
pub struct Photometry {
    /// `com.magOffset`: what `setmag` has added to the magnitudes, `unsetmag` taking it away.
    pub offset: f64,
    /// One set of measurements per `seqpsf` run, twenty of them at most (`MAX_SEQPSF`).
    pub sets: Vec<PhotometrySet>,
    /// `com.seq.reference_star`: the set `seqsetmag` gave a magnitude to, -1 when none has.
    pub reference_star: i32,
    /// `com.seq.reference_mag`: -1001 when no reference magnitude is set.
    pub reference_mag: f64,
}

impl Default for Photometry {
    fn default() -> Self {
        Self { offset: 0.0, sets: Vec::new(), reference_star: -1, reference_mag: -1001.0 }
    }
}

/// The key of the outcome data that asks a frontend to run [`Engine::run_live_session`]:
/// its value is the rest of the command line (`""` when the line ended with the arguments).
pub const LIVE_WATCH: &str = "__live_watch__";

/// Whether an outcome of `start_ls` opened a polling session (the files are watched).
#[must_use]
fn watch_started(out: &Outcome, state: Option<&LiveStackState>) -> bool {
    let asked = out.data.as_ref().and_then(|d| d.get("watch_files")).and_then(serde_json::Value::as_bool);
    asked == Some(true) && state.is_some_and(|st| st.watch_files && st.watch.is_some())
}

/// The rest of the command line when `start_ls -watch_files` opened a session.
#[must_use]
pub fn live_watch_request(out: &Outcome) -> Option<&str> {
    out.data.as_ref()?.get(LIVE_WATCH)?.as_str()
}

/// Session state shared by all commands.
#[derive(Debug)]
pub struct Engine {
    /// Currently loaded image (the engine's "gfit").
    pub image: Option<Image>,
    /// Working directory for relative paths (the engine `cd`).
    pub cwd: PathBuf,
    /// Default FITS extension for bare names (the engine `setext`).
    pub fits_ext: String,
    /// The file of the preferences that outlive a run (`writeinitfile`); the front ends set it.
    pub preferences_file: Option<std::path::PathBuf>,
    /// Sample format used by `save` (the engine `set16bits` / `set32bits`).
    pub save_format: SampleFormat,
    /// Commands applied to the current image, oldest first.
    pub history: Vec<HistoryEntry>,
    /// Worker threads for parallel commands (the engine `setcpu`); `None` = every core.
    pub threads: Option<usize>,
    /// File the current image was loaded from (the engine `com.uniq->filename`), used by commands
    /// that name their outputs after it (`split_cfa`).
    pub image_path: Option<PathBuf>,
    /// The FITS header of the current image as text (the engine `gfit.header`, `copy_header`):
    /// the records of the file when it was loaded or last saved, one per line, then `END`.
    pub(crate) fits_header: Option<String>,
    /// Record executed commands in the image metadata and the session history. Sequence
    /// processing turns it off for the per-frame engines: the engine's sequence image hooks write
    /// their own HISTORY lines (or none) instead of the command line.
    pub record_history: bool,
    /// Current selection (the engine `com.selection`, set by `boxselect`). As in the command line of the reference,
    /// loading or cropping an image does not clear it; front-ends clear it themselves.
    pub selection: Option<Selection>,
    /// The mask of the image (`Mask` menu): one weight per pixel, one where the mask
    /// holds and nothing where it does not, or nothing at all when there is no mask.
    pub mask: Option<astrot_core::Samples>,
    /// The images a command makes beside the current one (the star mask of `starnet -mask`),
    /// each with the suffix of its title; the front ends open them as new views.
    pub extra_views: Vec<(String, Image)>,
    /// The open images the next `wcs_mosaic_builder` joins, in place of files: the mosaic is then
    /// the current image.
    pub mosaic_frames: Vec<Image>,
    /// What the last `sortframes` found, for its window.
    pub frames: Option<frames::Sorted>,
    /// What the last `light_curve` of a folder measured, for its window.
    pub series: Option<timeseries::Series>,
    /// The last period found by `light_period`.
    pub folded: Option<period::Folded>,
    /// The last objects found by `solar_objects`.
    pub solar: Option<Vec<solar_objects::SolarObject>>,
    /// The last objects measured by `moving_objects`.
    pub moving: Option<moving::Moving>,
    /// Whether the mask is drawn over the image (`Show Overlay`).
    pub mask_visible: bool,
    /// Depth the mask weights are stored at (the engine `fit->mask->bitpix`): 8, 16 or 32 bits.
    /// The weights themselves are kept normalized, so the depth only decides how the mask
    /// commands quantize them.
    pub mask_bitpix: u8,
    /// Named mask registry (`MaskManager` singleton): (data, width, height) per name.
    /// The store belongs to the engine so the session keeps it across documents.
    pub masks: std::collections::BTreeMap<String, (astrot_core::Samples, usize, usize)>,
    /// The last measurement of the Magnitude Tool, for its AAVSO rows.
    pub aavso_last: Option<serde_json::Value>,
    /// The AAVSO rows gathered for the submission.
    pub aavso_rows: Vec<commands::aavso_batch::AavsoRow>,
    /// Star detection parameters (the engine `com.pref.starfinder_conf`, set by `setfindstar`).
    pub starfinder: astrot_register::FinderParams,
    /// Wavelet transforms of the red, green and blue layers computed by `wavelet` (the engine keeps
    /// them in `r_rawdata.wave`, `g_rawdata.wave` and `b_rawdata.wave` in the temporary
    /// directory) and used by `wrecons`.
    pub wavelets: [Option<astrot_filters::wavelets::Transform>; 3],
    /// The kernel made by `makepsf` (the engine `com.kernel`), kept for the deconvolution commands.
    pub kernel: Option<Kernel>,
    /// The stars `findstar` measured (the engine `com.stars`): the deconvolution commands build their
    /// PSF from them when they are there and no PSF has been loaded, as `get_kernel` does.
    pub stars: Vec<astrot_register::PsfStar>,
    /// Magnitude offset and photometry of the sequences (the engine `com.magOffset`,
    /// `com.seq.photometry`), which `setmag`, `unsetmag`, `seqsetmag` and `sequnsetmag` keep.
    pub photometry: Photometry,
    /// The engine preferences set by commands (`setmem`, `setcompress`), keyed like the engine's
    /// `set`/`get` variables (`core.mem_ratio`, `core.fits_compress`, ...).
    pub prefs: std::collections::BTreeMap<String, String>,
    /// The loaded sequence (the engine `com.seq`, set by `load_seq`): the sequence the commands that
    /// work on one take when the line does not name it.
    pub sequence: Option<String>,
    /// The engine `online_status`: what `online` and `offline` set, `true` as AstroT starts.
    pub online: bool,

    // NOTE: `require_online` below is the single gate of the network commands.
    /// Set by `exit`: the script stops on the line that asked for it, as the engine leaves its main
    /// loop on `gtk_main_quit`.
    pub exit_requested: bool,
    /// The cut-offs of the display, as `visu` sets them (the engine `gui.lo` and `gui.hi`): the
    /// levels the front end maps to the black and the white of the screen.
    pub visu: Option<(u16, u16)>,
    /// Whether the distortion of the astrometric solution is drawn over the image, as `disto`
    /// asks (the engine `gui.show_wcs_disto`).
    pub disto: bool,
    /// The objects `show` tags over the image: the list the front end draws, in display
    /// coordinates, as the engine keeps the temporary catalogue of the annotations.
    pub annotations: Vec<Annotation>,
    /// The catalogue objects of the Annotation Tool (`annotate_objects`), drawn by the front end
    /// in the style of the reference's annotation overlay.
    pub catalog_objects: Vec<CatalogObject>,
    /// Table documents of the File menu (the engine `create_table`): named columns and
    /// rows of text, kept with the session like the other documents.
    pub tables: Vec<Table>,
    /// Running accumulator of the live stacking session (`livestack`, `start_ls`, `stop_ls`).
    /// Each call to `livestack` adds one frame; the image is replaced with the running mean.
    /// `start_ls` resets the accumulator; `stop_ls` clears it and reports the frame count.
    pub live_stack_state: Option<LiveStackState>,
    /// The handle a frontend keeps while it polls `start_ls -watch_files`: it stops the
    /// session and publishes its progress even when the engine was moved to a worker thread
    /// (cloning the `Arc` outlives the move; the atomics need no `&mut Engine`).
    pub live_control: std::sync::Arc<LiveStackControl>,
    /// The registration hook of the live stacking (`live_stacking_star_align_prepare`): set by
    /// `livestack` around its `register`, it carries the stars of the first frame and whether the
    /// registered frames are written.
    pub(crate) live_reg: Option<LiveRegHook>,
    /// The command runs on a frame turned top down (`commands::top_down`).
    pub(crate) turned: bool,
    registry: Vec<CommandSpec>,
}

/// The live stacking session (`livestacking.c`): the files `live_stack_NNNNN` of the working
/// directory, `live_stack_00001` holding the running stack.
#[derive(Debug, Clone, Default)]
pub struct LiveStackState {
    /// Frames in the stack (`number_of_images_stacked`, the first frame counts as one).
    pub count: usize,
    /// Frames refused: the registration failed or the quality limits refused them.
    pub rejected: usize,
    /// `start_ls -dark=`: resolved master path, width, height and channels.
    pub dark: Option<(std::path::PathBuf, usize, usize, usize)>,
    /// `start_ls -flat=`: resolved master path, width, height and channels.
    pub flat: Option<(std::path::PathBuf, usize, usize, usize)>,
    /// CFA metadata on the configured masters, when provided.
    pub dark_pattern: Option<String>,
    pub flat_pattern: Option<String>,
    /// Remove a linear gradient from each calibrated input frame.
    pub gradient_removal: bool,
    /// The frontend must call `Engine::poll_live_stack` while this flag is set.
    pub watch_files: bool,
    pub(crate) watch: Option<live_watch::LiveWatch>,
    /// The flat is a CFA image: `equalize_cfa` on the calibration.
    pub flat_cfa: bool,
    /// `start_ls -32bits`: 32-bit calibrated frames and stack.
    pub use_32b: bool,
    /// `start_ls -rotate`: a similarity registration (with the registered files) instead of a shift.
    pub rotate: bool,
    /// The running stacks: one (`live_stack_`), or one per filter with `-filters`.
    pub stacks: Vec<commands::live_filters::LiveStack>,
    /// `start_ls -maxfwhm= -minround= -minstars=`: the limits a frame must meet to be stacked.
    pub cull: commands::live_filters::LiveCull,
    /// `start_ls -weighted`: every frame weighs by its quality against the first one.
    pub weighted: bool,
    /// `start_ls -max`: the running stack keeps the brightest value of every pixel.
    pub maximum: bool,
    /// `start_ls -noreg`: the frames are stacked as they come, without aligning the stars.
    pub no_registration: bool,
    /// `start_ls -filters`: one stack per FILTER of the mono frames, composed in colour.
    pub by_filter: bool,
    /// `start_ls -palette=`: how the stacks of the filters are composed.
    pub palette: commands::live_filters::LivePalette,
    /// The frames of the session in the order they came, with their measures.
    pub history: Vec<LiveFrame>,
    /// The weighted FWHM of the first frame: the reference of the weights.
    pub ref_wfwhm: Option<f32>,
    /// The first frame is a CFA image (`use_demosaicing`), unknown before it.
    pub cfa: Option<bool>,
    /// The size of the frames (`seq_rx`, `seq_ry`), known from the first pair.
    pub size: Option<(usize, usize)>,
    /// Number of input channels before optional CFA demosaicing.
    pub input_channels: Option<usize>,
    /// CFA pattern of the first light (if present).
    pub input_pattern: Option<String>,
    /// The stars of the first frame, the reference of every registration.
    pub ref_stars: Option<Vec<astrot_register::PsfStar>>,
}

/// See [`Engine::live_reg`].
#[derive(Debug, Clone, Default)]
pub(crate) struct LiveRegHook {
    /// The stars of the reference, found on the first registration and kept for the session.
    pub(crate) refstars: Option<Vec<astrot_register::PsfStar>>,
    /// `regargs.no_output`: only the registration data are stored (shift registration).
    pub(crate) no_output: bool,
}

/// A table document: a name, the names of the columns and the rows.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Table {
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// One object of the Annotation Tool (`CatalogObject`): a catalogue entry projected on the
/// frame, or a constellation segment.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CatalogObject {
    pub name: String,
    /// The second name of the list (the common name of a star, a cross identification).
    pub alias: String,
    /// Right ascension and declination, in degrees.
    pub ra: f64,
    pub dec: f64,
    /// Major diameter in arcminutes, 0 when the list gives none.
    pub diameter: f64,
    /// Minor diameter in arcminutes and position angle in degrees (east of north), 0 when none.
    pub minor_diameter: f64,
    pub angle_pa: f64,
    pub mag: f64,
    /// `Messier`, `NGC`, `IC`, `LdN`, `Sh2`, `PGC`, `Star`, `ConstellationName` or `Constellation`.
    pub kind: String,
    /// A constellation segment from (`ra`, `dec`) to (`ra_end`, `dec_end`).
    pub is_line: bool,
    pub ra_end: f64,
    pub dec_end: f64,
    /// The projected position (and the other end of a segment), in the pixels of the annotations.
    pub position: (f64, f64),
    pub position_end: (f64, f64),
}

/// One object of an annotation list, as `show` reads it from a catalogue file or from the
/// command line and as the front end draws it over the image.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Annotation {
    /// The name the tag shows, `object` when the list gave none. An empty name is used for
    /// unlabelled catalogue line segments such as the IAU constellation outlines.
    pub name: String,
    /// Right ascension and declination, in degrees.
    pub ra: f64,
    pub dec: f64,
    /// Magnitude, when the list gave one.
    pub mag: Option<f64>,
    /// The type of the object, when the list gave one (a galaxy, a star, a nebula), or a
    /// the engine catalogue style such as `star`, `constellation-line` or `constellation-name`.
    pub kind: Option<String>,
    /// Diameter in arcminutes from an engine annotation catalogue. the engine draws half this value as
    /// the object's angular radius; the UI converts it to pixels using the image WCS.
    #[serde(default)]
    pub diameter_arcmin: Option<f64>,
    /// Optional second endpoint of a catalogue line, in right ascension and declination degrees.
    #[serde(default)]
    pub world_end: Option<(f64, f64)>,
    /// Optional projected second endpoint, in display pixels (`x` from the left, `y` from the
    /// top). It may lie outside the image when the line segment crosses the field.
    #[serde(default)]
    pub end_position: Option<(f64, f64)>,
    /// Projected object position in display pixels (`x` from the left, `y` from the top). It may
    /// lie outside the image when a catalogue circle or line intersects the visible field.
    pub position: Option<(f64, f64)>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

/// Commands whose engine USHORT path converts each WORD with `invnorm`, computes in float
/// and stores `roundf_to_WORD(65535 * out)` (directly or through a 65536-entry LUT).
const USHORT_GENERIC: &[&str] = &["mtf", "invmtf", "autostretch", "asinh"];

/// The preferences the commands of the reference save at once (`writeinitfile`): the depth and the
/// extension of the images, the memory ratio and the compression.
const PERSISTED_PREFS: [&str; 6] = [
    "core.mem_ratio",
    "core.mem_mode",
    "compression.enabled",
    "compression.method",
    "compression.quantization",
    // the AAVSO observer code of the Magnitude Tool (QSettings "AAVSO/observer_code")
    "aavso.observer_code",
];

/// The text fields a command cannot run without: an empty one would be read as the working
/// folder (or as `.fit`).
const REQUIRED_TEXT: &[(&str, &str)] = &[("dither_analysis", "file"), ("save_webp", "file")];

impl Engine {
    /// Path to the verified RAR ONNX model in the local model store, if already downloaded.
    #[must_use]
    pub fn installed_rar_model(&self) -> Option<String> {
        commands::ai_ops::installed_rar_model_path()
    }

    /// The front ends of the application remember the preferences between runs, in the
    /// configuration folder (`$ASTROT_CONFIG`, else the one of the user).
    pub fn enable_preferences(&mut self) {
        let dir = std::env::var_os("ASTROT_CONFIG")
            .map(std::path::PathBuf::from)
            .or_else(|| astrot_core::dirs::config_home().map(|d| d.join("astrot")));
        self.preferences_file = dir.map(|d| d.join("engine.json"));
        self.load_preferences();
    }

    fn load_preferences(&mut self) {
        let Some(text) = self.preferences_file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return };
        match v.get("bits").and_then(serde_json::Value::as_i64) {
            Some(16) => self.save_format = SampleFormat::U16,
            Some(32) => self.save_format = SampleFormat::F32,
            _ => {}
        }
        if let Some(ext) = v.get("ext").and_then(serde_json::Value::as_str) {
            self.fits_ext = ext.to_string();
        }
        for key in PERSISTED_PREFS {
            if let Some(value) = v.get(key).and_then(serde_json::Value::as_str) {
                self.prefs.insert(key.to_string(), value.to_string());
            }
        }
        if let Some(ratio) = self.prefs.get("core.mem_ratio").and_then(|r| r.parse::<f64>().ok()) {
            astrot_seq::parallel::set_memory_ratio(ratio);
        }
    }

    /// `writeinitfile`. A preference that cannot be saved stays for this run only.
    pub fn save_preferences(&self) {
        let Some(file) = self.preferences_file.as_ref() else { return };
        let mut v = serde_json::json!({
            "bits": if self.save_format == SampleFormat::U16 { 16 } else { 32 },
            "ext": self.fits_ext,
        });
        for key in PERSISTED_PREFS {
            if let Some(value) = self.prefs.get(key) {
                v[key] = serde_json::Value::String(value.clone());
            }
        }
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = astrot_core::atomic::save(file, v.to_string()) {
            astrot_core::logger::warning("Settings", &format!("The preferences could not be saved to {}: {e}", file.display()));
        }
    }
}

impl Engine {
    /// Runs a command on every channel of the image as a mono frame of its own, and puts the
    /// results together; an error leaves the image as it was.
    fn each_channel(&mut self, canon: &str, exec: registry::ExecFn, params: &Value) -> Result<Outcome> {
        let whole = self.image.take().ok_or_else(|| Error::param(canon, "no image loaded"))?;
        let mut done = Vec::new();
        let (mut data, mut size) = (Vec::new(), None);
        let mut run = |e: &mut Self| -> Result<()> {
            for c in 0..whole.channels() {
                let plane = whole.plane(c).map(<[f32]>::to_vec).unwrap_or_default();
                e.image = Some(whole.with_data(whole.width(), whole.height(), 1, plane)?);
                done.push(astrot_core::catch_panic(canon, || exec(e, params))?);
                let out = e.image()?;
                if out.channels() != 1 || size.is_some_and(|s| s != (out.width(), out.height())) {
                    return Err(Error::unsupported(canon, "this tool needs a mono or an RGB image: split the channels first"));
                }
                size = Some((out.width(), out.height()));
                data.extend_from_slice(out.data());
            }
            Ok(())
        };
        let ran = run(self);
        let (Ok(()), Some((w, h)), Some(last)) = (&ran, size, self.image.as_ref()) else {
            self.image = Some(whole);
            return Err(ran.err().unwrap_or_else(|| Error::param(canon, "no image loaded")));
        };
        self.image = Some(last.with_data(w, h, whole.channels(), data)?);
        let mut first = done.remove(0);
        first.messages.push(format!("{} channels: each one processed on its own", whole.channels()));
        Ok(first)
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            image: None,
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            fits_ext: "fit".into(),
            preferences_file: None,
            save_format: SampleFormat::F32,
            history: Vec::new(),
            threads: None,
            image_path: None,
            fits_header: None,
            record_history: true,
            selection: None,
            mask: None,
            extra_views: Vec::new(),
            mosaic_frames: Vec::new(),
            frames: None,
            series: None,
            folded: None,
            solar: None,
            moving: None,
            mask_visible: false,
            mask_bitpix: 32,
            masks: std::collections::BTreeMap::new(),
            aavso_last: None,
            aavso_rows: Vec::new(),
            starfinder: astrot_register::FinderParams::default(),
            kernel: None,
            stars: Vec::new(),
            photometry: Photometry::default(),
            wavelets: [None, None, None],
            prefs: std::collections::BTreeMap::new(),
            sequence: None,
            online: true,
            exit_requested: false,
            visu: None,
            disto: false,
            annotations: Vec::new(),
            catalog_objects: Vec::new(),
            tables: Vec::new(),
            live_stack_state: None,
            live_control: std::sync::Arc::new(commands::live_run::LiveStackControl::default()),
            live_reg: None,
            turned: false,
            registry: commands::all(),
        }
    }

    /// All registered commands, sorted by name.
    pub fn commands(&self) -> &[CommandSpec] {
        &self.registry
    }

    /// Whether the command, with these parameters, works on the current image: the commands that
    /// need one, the linear fit unless it is given two files, the star removal unless it is given a sequence, and the RCAstro tools unless they only manage the CLI (probe, devices, models,
    /// upgrade, license status).
    pub fn works_on_image(&self, canon: &str, params: &serde_json::Value) -> bool {
        match self.find(canon) {
            Some(s) if s.name == "rcastro" => !commands::rcastro_is_management(params),
            // the levels of the image are fitted, unless two files are named
            Some(s) if s.name == "linear_fit" => params.get("target").is_none_or(serde_json::Value::is_null),
            // the loaded image, unless a sequence is named
            Some(s) if s.name == "starnet" => params.get("method").and_then(serde_json::Value::as_str) != Some("sequence"),
            Some(s) => s.needs_image,
            None => false,
        }
    }

    /// Look a command up by name or alias (case-insensitive).
    pub fn find(&self, name: &str) -> Option<&CommandSpec> {
        let l = name.to_ascii_lowercase();
        self.registry.iter().find(|c| c.name == l || c.aliases.iter().any(|a| *a == l))
    }

    /// Resolve a path against the working directory.
    pub fn resolve(&self, p: &str) -> PathBuf {
        let p = commands::expand_home(p);
        let path = Path::new(&p);
        astrot_core::paths::native(&if path.is_absolute() { path.to_path_buf() } else { self.cwd.join(path) })
    }

    /// The image a name without its extension stands for, in the working directory: the FITS
    /// spellings first, then the other formats.
    pub fn find_image(&self, name: &str) -> Option<PathBuf> {
        commands::find_input(self, name).ok()
    }

    /// The file of an image a command names, with its extension or without; the path as it was
    /// typed when there is none, for the message of who opens it.
    pub fn image_path(&self, name: &str) -> PathBuf {
        let name = commands::expand_home(name);
        self.find_image(&name).unwrap_or_else(|| self.resolve(&name))
    }

    /// The engine's thread budget (`com.max_thread`): the `setcpu` value, every core otherwise.
    pub fn max_threads(&self) -> usize {
        self.threads.unwrap_or_else(astrot_core::host::cores).max(1)
    }

    /// The loaded image or [`Error::NoImage`].
    pub fn image(&self) -> Result<&Image> {
        self.image.as_ref().ok_or(Error::NoImage)
    }

    /// Mutable loaded image or [`Error::NoImage`].
    pub fn image_mut(&mut self) -> Result<&mut Image> {
        self.image.as_mut().ok_or(Error::NoImage)
    }

    /// Parse word arguments into canonical JSON parameters without executing.
    pub fn parse_words(&self, name: &str, args: &[String]) -> Result<(String, Value)> {
        let spec = self.find(name).ok_or_else(|| Error::UnknownCommand(name.to_string()))?;
        // The engine scans the arguments of a mask-aware command for `-mask`, in any position, and
        // sets a flag instead of passing it to the operation. Doing the same here keeps every
        // parser free of the option.
        // The alias of a consolidated tool carries the settings of the spelling it replaces.
        let mut cleaned: Vec<String> = commands::alias_words(name).iter().map(|w| (*w).to_string()).collect();
        let mut wants_mask = false;
        for a in args {
            if a == "-mask" && commands::mask_aware(spec.name) {
                wants_mask = true;
            } else if a == "-mask" && spec.records_history && !spec.usage.contains("-mask") {
                return Err(Error::param("mask", format!("{} does not take -mask", spec.name)));
            } else {
                cleaned.push(a.clone());
            }
        }
        let mut params = (spec.parse)(&cleaned).map_err(|err| own_usage(spec, err))?;
        if let Some(word) = unused_word(spec, &cleaned, commands::alias_words(name).len(), &params) {
            return Err(Error::param("arguments", format!("unknown argument `{word}`")));
        }
        if wants_mask && let Value::Object(map) = &mut params {
            map.insert("mask".to_string(), Value::Bool(true));
        }
        Ok((spec.name.to_string(), params))
    }

    /// The parameters of `name` with the fixed settings of its spelling: an alias of a consolidated
    /// tool (`mirrory`, `rot90cw`, ...) adds its canned words under the given parameters, so a
    /// button or a script that names the alias with no parameters runs what the alias stands for.
    pub fn with_alias_params(&self, name: &str, params: &Value) -> Result<Value> {
        if commands::alias_words(name).is_empty() {
            return Ok(params.clone());
        }
        let (_, mut base) = self.parse_words(name, &[])?;
        if let (Value::Object(map), Value::Object(given)) = (&mut base, params) {
            for (k, v) in given {
                map.insert(k.clone(), v.clone());
            }
        }
        Ok(base)
    }

    /// The mask as a frame laid out like the image, for a command that moves the pixels: `None`
    /// for the other commands, and without a mask of the size of the image.
    fn mask_companion(&self, canon: &str) -> Option<Image> {
        let (img, mask) = (self.image.as_ref()?, self.mask.as_ref()?);
        if !MOVES_PIXELS.contains(&canon) || mask.len() != img.pixel_count() {
            return None;
        }
        let mut frame = Image::from_samples(img.width(), img.height(), 1, mask.clone()).ok()?;
        frame.meta = img.meta.clone();
        frame.meta.source_format = Some(SampleFormat::F32);
        frame.meta.plan_float = true;
        Some(frame)
    }

    /// A command that moves the pixels, on the image and then on its mask: the weights stay on the
    /// pixels they were drawn on. A mask that cannot follow is dropped.
    fn exec_with_mask(&mut self, canon: &str, params: &Value, companion: Image) -> Result<Outcome> {
        let mask = self.mask.take();
        let out = match self.exec_json(canon, params) {
            Ok(out) => out,
            Err(err) => {
                self.mask = mask;
                return Err(err);
            }
        };
        // The new border of a canvas is outside the mask; the bins of a mask are averaged.
        let mut params = params.clone();
        if let Some(map) = params.as_object_mut() {
            for (key, value) in [("fill", json!(0.0)), ("sum", json!(false))] {
                if map.contains_key(key) {
                    map.insert(key.into(), value);
                }
            }
        }
        let image = self.image.replace(companion);
        let (path, header, recorded) =
            (self.image_path.clone(), self.fits_header.clone(), std::mem::replace(&mut self.record_history, false));
        let moved = self.exec_json(canon, &params);
        let frame = std::mem::replace(&mut self.image, image);
        (self.image_path, self.fits_header, self.record_history) = (path, header, recorded);
        let size = self.image.as_ref().map(|i| (i.width(), i.height()));
        if let (Ok(_), Some(mut frame)) = (moved, frame)
            && size == Some((frame.width(), frame.height()))
        {
            frame.map_inplace(|v| v.clamp(0.0, 1.0));
            self.mask = Some(frame.into_samples());
        }
        Ok(out)
    }

    /// Execute a command given canonical JSON parameters.
    pub fn exec_json(&mut self, name: &str, params: &Value) -> Result<Outcome> {
        let cores = self.max_threads();
        let mut out = astrot_core::host::with_cores(cores, || self.run_json(name, params))?;
        for line in &mut out.messages {
            if let std::borrow::Cow::Owned(text) = astrot_core::paths::in_line(line) {
                *line = text;
            }
        }
        Ok(out)
    }

    fn run_json(&mut self, name: &str, params: &Value) -> Result<Outcome> {
        let aliased = self.with_alias_params(name, params)?;
        let params = &aliased;
        limits::publish(&self.prefs);
        commands::publish_fftw(self);
        let spec = self.find(name).ok_or_else(|| Error::UnknownCommand(name.to_string()))?;
        let (canon, needs, records, exec) = (spec.name, spec.needs_image, spec.records_history, spec.exec);
        if needs && self.image.is_none() {
            return Err(Error::NoImage);
        }
        if let Some(companion) = self.mask_companion(canon) {
            return self.exec_with_mask(canon, params, companion);
        }
        // The engine's USHORT code paths read each WORD as `w * (1.0f / 65535)` and store
        // `roundf_to_WORD(65535 * out)`; feeding the float kernel the same inputs makes it
        // reproduce those paths exactly (LUT based ones included). See USHORT-001.
        let ushort_generic = records && USHORT_GENERIC.contains(&canon) && self.image.as_ref().is_some_and(commands::plan_ushort);
        if ushort_generic && let Some(img) = self.image.as_mut() {
            commands::to_plan_ushort_floats(img);
        }
        // `-mask`: the processed image is blended with the image as it was before the command
        // (`blend_fits_with_mask`), so the planes are kept aside first.
        let mask_flag = params.get("mask").and_then(Value::as_bool).unwrap_or(false) && commands::mask_aware(canon) && self.mask.is_some();
        let original: Option<Image> = if mask_flag { self.image.clone() } else { None };
        // A row of a window that addresses a field of a nested object (`inner.d`) is written into
        // that object before the command reads its parameters.
        let expanded = commands::params::expand_dotted(params);
        // The text fields of a window that stand for a list or an optional value are turned
        // into what the command reads, whoever sent them (window, console, script, control).
        let expanded = match (commands::params::table(canon), self.dialog_defaults(canon)) {
            (Some(t), Some(base)) => commands::params::normalize_lists(t.params, Some(&base), expanded),
            _ => expanded,
        };
        let expanded = commands::params::rows_over_words(canon, self.dialog_defaults(canon).as_ref(), expanded);
        let params = &expanded;
        let mosaic = needs && self.image.as_ref().is_some_and(commands::is_mosaic);
        let size_before = self.image.as_ref().map(|img| (img.width(), img.height()));
        // A window whose image or file is still to be chosen says so, before the command reads an
        // empty name as the working folder.
        if let Some(t) = commands::params::table(canon) {
            for p in t.params {
                let Some(v) = params.get(p.key) else { continue };
                let empty = v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty());
                let label = p.label.trim().trim_end_matches(':');
                match p.kind {
                    ParamKind::View { optional: false } if empty => {
                        return Err(Error::param(p.key, format!("{label}: please select an image first.")));
                    }
                    ParamKind::Path { optional: false } if empty => {
                        return Err(Error::param(p.key, format!("{label}: no file selected.")));
                    }
                    // Text fields that name the second image or the file of the command.
                    ParamKind::Text { .. } if empty && REQUIRED_TEXT.contains(&(canon, p.key)) => {
                        let what = if p.key == "with" { "please select an image first." } else { "no file selected." };
                        return Err(Error::param(p.key, format!("{label}: {what}")));
                    }
                    _ => {}
                }
            }
        }
        // The dialog of a command whose parameters are the line itself: the rows of the window
        // are rendered back into that line, so a widget reaches the command.
        let rebuilt = commands::params::row_line(canon).filter(|_| commands::params::has_rows(canon, params)).map(|template| {
            let mut p = params.clone();
            if let Some(o) = p.as_object_mut() {
                o.insert("args".into(), json!(commands::params::render_line(template, params)));
            }
            p
        });
        let params = rebuilt.as_ref().unwrap_or(params);
        // The ported tools that depend on where a pixel is run on the frame as their reference
        // holds it, top down (`commands::top_down`).
        // A measure gives the very same frame back, not a copy turned twice.
        let kept = commands::top_down::ONLY_MEASURE.contains(&canon).then(|| (self.image.clone(), self.mask.clone()));
        let view = (commands::top_down::TOP_DOWN_VIEW.contains(&canon)
            && self.image.as_ref().is_some_and(|img| commands::top_down::runs_turned(canon, img)))
        .then(|| {
            let mask = self.mask.as_mut();
            self.image.as_mut().map(|img| commands::top_down::enter(img, mask))
        })
        .flatten();
        let turned = match (&view, &self.image) {
            (Some(_), Some(img)) => commands::top_down::turn_points(canon, params, img.height()),
            _ => None,
        };
        let params = turned.as_ref().unwrap_or(params);
        // Never crash: a panic inside a command (or a decoder it calls) becomes an error.
        self.turned = view.is_some();
        let channels = self.image.as_ref().map_or(0, astrot_core::Image::channels);
        let odd = channels == 2 || channels > 3;
        let result = if odd && commands::MONO_OR_RGB.contains(&canon) {
            Err(Error::unsupported(canon, "this tool needs a mono or an RGB image: split the channels first"))
        } else if odd && commands::EACH_CHANNEL.contains(&canon) {
            self.each_channel(canon, exec, params)
        } else {
            astrot_core::catch_panic(canon, || exec(self, params))
        };
        self.turned = false;
        if let Some((image, mask)) = kept {
            (self.image, self.mask) = (image, mask);
        } else if let Some(view) = view {
            let mask = self.mask.as_mut();
            if let Some(img) = self.image.as_mut() {
                commands::top_down::leave(img, mask, view);
            }
        }
        let mut out = result?;
        if mosaic && let Some(img) = self.image.as_mut() {
            commands::after_mosaic(canon, img, &mut out);
        }
        // The engine turns integer images into float only in these operations (`soper` and
        // `fdiv` always, `imoper` unless set16bits); see `Metadata::`float``.
        let promotes = match canon {
            "fmul" | "fdiv" => true,
            "iadd" | "isub" | "imul" | "idiv" => self.save_format != SampleFormat::U16,
            _ => false,
        };
        if promotes && let Some(img) = self.image.as_mut() {
            img.meta.plan_float = true;
        }
        // The engine stores the result of every USHORT operation as WORDs (USHORT-001).
        if records
            && let Some(img) = self.image.as_mut()
            && commands::plan_ushort(img)
        {
            if ushort_generic {
                commands::store_roundf_words(img);
            } else {
                commands::quantize_words(img);
            }
        }
        if let Some(original) = original {
            // The reference writes WORDs before blending, so the blend runs on the stored depth.
            let byte_depth = self.image.as_ref().is_some_and(commands::plan_depth_is_byte);
            commands::blend_processed(self, &original, byte_depth);
        }
        if records && self.record_history {
            // The image HISTORY carries only the lines the commands write themselves (the
            // engine's `fit->history`); the session history keeps every command for replay.
            if let Some(img) = self.image.as_mut() {
                for line in commands::history::lines(canon, params, size_before) {
                    img.meta.push_history(line);
                }
            }
            let unix_time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            self.history.push(HistoryEntry {
                command: canon.to_string(),
                params: params.clone(),
                version: env!("CARGO_PKG_VERSION"),
                unix_time,
            });
        }
        Ok(out)
    }

    /// Default canonical parameters of a command's tool dialog (`None` without a dialog).
    pub fn dialog_defaults(&self, name: &str) -> Option<Value> {
        let spec = self.find(name)?;
        let table = commands::params::table(spec.name)?;
        let mut words = words::split(table.defaults).ok()?;
        // The window of an alias opens on the settings the alias always carried (`project_new`
        // opens the workspace form, `rldeconv` the Richardson-Lucy method, ...).
        let canned = commands::alias_words(name);
        if !canned.is_empty() {
            let mut with: Vec<String> = crate::parx::map_collect(canned, |w| (*w).to_string());
            with.append(&mut words);
            words = with;
        }
        (spec.parse)(&words).ok()
    }

    /// The canonical parameters of a command written with nothing but the words it cannot do
    /// without: what its window has to open on (`None` without a window).
    #[doc(hidden)]
    pub fn bare_values(&self, name: &str) -> Option<(Vec<String>, Value)> {
        let spec = self.find(name)?;
        let mut args = words::split(commands::params::table(spec.name)?.defaults).ok()?;
        for i in (0..args.len()).rev() {
            let word = args.remove(i);
            if (spec.parse)(&args).is_err() {
                args.insert(i, word);
            }
        }
        let values = (spec.parse)(&args).ok()?;
        Some((args, values))
    }

    /// Execute a command given as script words (`["asinh", "-human", "10"]`).
    pub fn exec_words(&mut self, words: &[String]) -> Result<Outcome> {
        let (name, args) = words.split_first().ok_or_else(|| Error::param("command", "empty command line"))?;
        let (canon, params) = self.parse_words(name, args)?;
        self.exec_json(&canon, &params)
    }

    /// Process at most one stable file for a `start_ls -watch_files` session.
    /// Embedders must call this periodically; the CLI does so until stop/exit.
    /// An unreadable or incompatible frame is explicitly reported and skipped
    /// until the file changes; a directory error is returned to the frontend.
    pub fn poll_live_stack(&mut self) -> Result<Option<Outcome>> {
        let next = {
            let Some(st) = self.live_stack_state.as_mut() else { return Ok(None) };
            let Some(watch) = st.watch.as_mut() else { return Ok(None) };
            match watch.next_ready(std::time::Instant::now()) {
                Ok(next) => next,
                Err(err) => {
                    // A directory that cannot be scanned ends the session here: the frontends
                    // cannot recover a watcher that lost its folder, and the loop must stop.
                    self.live_stack_state = None;
                    return Err(Error::param("watch_files", format!("Cannot scan watch directory: {err}")));
                }
            }
        };
        let Some(path) = next else { return Ok(None) };
        let result = self.exec_json("livestack", &json!({ "args": [path.to_string_lossy()] }));
        let Some(st) = self.live_stack_state.as_mut() else {
            // `stop_ls` ran while the frame was processed: the session is over.
            return Err(Error::param("watch_files", "live stacking session ended while processing a frame"));
        };
        if let Some(watch) = st.watch.as_mut() {
            watch.mark(&path, result.is_ok());
        }
        match result {
            Ok(mut out) => {
                out.messages.insert(0, format!("Watching: {}", path.display()));
                Ok(Some(out))
            }
            Err(err) => {
                // `livestack` counted the frame and kept it in the history when it was read;
                // a frame refused before that (unreadable, another size) is added here.
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if st.history.last().is_none_or(|f| f.file != name || f.status != LiveFrameStatus::Failed) {
                    st.rejected += 1;
                    st.history.push(LiveFrame {
                        number: st.history.len() + 1,
                        file: name,
                        status: LiveFrameStatus::Failed,
                        reason: err.to_string(),
                        ..LiveFrame::default()
                    });
                }
                Ok(Some(Outcome {
                    messages: vec![format!("Rejected watched frame {}: {err}", path.display())],
                    data: Some(json!({ "stacked": st.count, "rejected": st.rejected, "error": err.to_string() })),
                }))
            }
        }
    }

    /// Run the polling loop of a `start_ls -watch_files` session until it stops and give the
    /// engine back (the session is left open: `stop_ls` reports its counters). `log` receives
    /// the messages as they happen; they are also appended to `messages`. A failure on the
    /// watched folder ends the loop and is returned together with the engine, never instead of it.
    pub fn run_live_loop(self, log: impl FnMut(&str), messages: &mut Vec<String>) -> (Engine, Option<Error>) {
        let control = self.live_control.clone();
        commands::live_run::run_live_loop(self, &control, log, messages)
    }

    /// Parse one script/console line without running it. Returns the canonical command name.
    /// The console uses it to prove that a generated process line is valid before an image is
    /// available.
    pub fn check_line(&self, line: &str) -> Result<String> {
        let w = words::split(line)?;
        let (name, args) = w.split_first().ok_or_else(|| Error::param("command", "empty command line"))?;
        let (canon, _) = self.parse_words(name, args)?;
        Ok(canon)
    }

    /// Execute one script/console line (comments and blank lines are no-ops), with the syntax
    /// and the semantics of the commands of the reference.
    pub fn exec_line(&mut self, line: &str) -> Result<Outcome> {
        // A line broken after `start_ls -watch_files` (or `start_ls -watch_files stop_ls`
        // on one line) can read as an unknown option: the command that follows the
        // opening of the session is taken out here and run once the session stops.
        let mut after = String::new();
        let mut cleaned = line.to_string();
        if let Some(next) = commands::live_run::deferred_command(self, line) {
            cleaned = "stop_ls".to_string();
            after = next;
        }
        let w = words::split(&cleaned)?;
        if w.is_empty() {
            return Ok(Outcome::default());
        }
        let mut out = match self.exec_words(&w) {
            Ok(out) => out,
            Err(err) => {
                // The session was opened and the parser refused the rest of the line
                // (a command typed after the options): run it after the session.
                if self.live_stack_state.as_ref().is_some_and(|st| st.watch.is_some()) {
                    let next = commands::live_run::deferred_command(self, line);
                    if let Some(next) = next {
                        let mut o = self.exec_line("stop_ls")?;
                        let mut run = self.exec_line(&next)?;
                        run.messages.splice(0..0, o.messages.drain(..));
                        return Ok(run);
                    }
                }
                return Err(err);
            }
        };
        if let Some(note) = words::quote_warning(&w) {
            out.messages.insert(0, note);
        }
        // `start_ls -watch_files` hands the line back until the session stops: the
        // frontend runs the loop (`run_live_session`) before the next command.
        if watch_started(&out, self.live_stack_state.as_ref()) {
            out.data = Some(json!({ LIVE_WATCH: after }));
        }
        Ok(out)
    }

    /// Run the polling loop of the `start_ls -watch_files` session the last command opened,
    /// then the command that followed on the line (`rest`, possibly empty).
    ///
    /// The loop runs on a copy of the engine, so the caller keeps its own state; when it ends
    /// (a stop request, the window Stop button, Ctrl+C on the CLI) the finished engine, with
    /// the running stack as its image, replaces this one and `stop_ls` closes the session.
    /// `log` receives the messages of the frames as they are stacked.
    pub fn run_live_session(&mut self, rest: &str, mut log: impl FnMut(&str)) -> Result<Outcome> {
        // The loop owns the engine while it runs (an `Engine` is not `Clone`: its
        // identity is kept with a move). The caller does not use it in the meantime:
        // the CLI runs the loop inside the command line, the window on its worker.
        let engine = std::mem::take(self);
        let mut collected = Vec::new();
        let (engine, failure) = engine.run_live_loop(|m| log(m), &mut collected);
        *self = engine;
        if let Some(err) = failure {
            return Err(err);
        }
        let control = self.live_control.clone();
        let (frames, rejected) = (control.frames(), control.rejected());
        let mut out = if self.live_stack_state.is_some() { self.exec_line("stop_ls")? } else { Outcome::default() };
        out.data = Some(json!({ "stacked": frames, "rejected": rejected }));
        if rest.trim().is_empty() {
            return Ok(out);
        }
        let mut deferred = self.exec_line(rest)?;
        deferred.messages.splice(0..0, out.messages);
        Ok(deferred)
    }

    /// Run a whole script (`.atsf`, or `.ssf`, which is the same language); stops at the first
    /// failing line, as the reference does.
    pub fn run_script(&mut self, text: &str) -> Result<Vec<Outcome>> {
        let mut outs = Vec::new();
        self.run_script_into(text, &mut outs)?;
        Ok(outs)
    }

    fn run_script_into(&mut self, text: &str, outs: &mut Vec<Outcome>) -> Result<()> {
        use astrot_core::live::{self, Kind};
        let t_start = std::time::Instant::now();
        // The console of the reference shows the comments of a script as it reaches them.
        let raw: Vec<&str> = text.lines().collect();
        let mut next_raw = 0usize;
        let comments_until = |from: &mut usize, to: usize| {
            for l in raw.iter().take(to).skip(*from) {
                if l.trim_start().starts_with('#') {
                    live::emit(Kind::Log, l.trim_end());
                }
            }
            *from = to;
        };
        for line in parse_script(text)? {
            // `exit` asks for the end of the script: the lines that follow are not run.
            if self.exit_requested {
                break;
            }
            comments_until(&mut next_raw, line.number);
            // `processcommand`: with a live log the command is announced before it runs and its
            // lines are printed while it runs, as the reference's console does.
            let live = live::active();
            let note = words::quote_warning(&line.words);
            if live {
                if let Some(name) = line.words.first() {
                    live::emit(Kind::Log, &format!("Running command: {name}"));
                }
                if let Some(n) = &note {
                    live::emit(Kind::Log, n);
                }
            }
            match self.exec_words(&line.words) {
                Ok(mut o) => {
                    if live {
                        // The console of the reference shows the log only, not the data a
                        // command hands back to a caller.
                        live::flush(&mut o.messages);
                        o.data = None;
                    } else if let Some(note) = note {
                        o.messages.insert(0, note);
                    }
                    outs.push(o)
                }
                Err(e) => return Err(Error::Script { line: line.number, reason: e.to_string() }),
            }
        }
        if live::active() && !self.exit_requested {
            comments_until(&mut next_raw, raw.len());
            live::emit(Kind::Log, "Script execution finished successfully.");
            live::time_msg("Total execution time", t_start);
        }
        Ok(())
    }
}

impl Engine {
    /// Refuses a command that needs the network while the session is offline.
    ///
    /// The engine `set_online_status` is a real switch: `offline` must stop every command that would
    /// reach a server, and it must say why instead of failing later with a connection error.
    pub fn require_online(&self, command: &str) -> Result<()> {
        if self.online {
            return Ok(());
        }
        Err(Error::param(command, "the session is offline: run `online` to allow the command to use the network"))
    }
}

/// The first word of a line that its command does not read: an option absent from the usage, a
/// switch with a value or an option without its own, or a word too many. `canned` is the number of leading words an alias adds by itself.
///
/// The word is put to the parser again with other values: a word that is read changes the
/// parameters with one of them, or is refused.
fn unused_word<'a>(spec: &CommandSpec, args: &'a [String], canned: usize, params: &Value) -> Option<&'a str> {
    // `-key` in the usage as it is written: a switch, or an option with its value
    let documented = |key: &str, valued: bool| {
        let (usage, name) = (spec.usage.to_ascii_lowercase(), format!("-{}", key.to_ascii_lowercase()));
        usage.match_indices(&name).any(|(at, _)| {
            let inside = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
            let after = &usage[at + name.len()..];
            if usage[..at].ends_with(inside) || after.starts_with(inside) {
                return false;
            }
            after.starts_with("[=") || after.starts_with('=') == valued
        })
    };
    (canned..args.len()).map(|i| (i, args[i].as_str())).find_map(|(i, word)| {
        let key =
            word.strip_prefix('-').filter(|k| k.starts_with(|c: char| c.is_ascii_alphabetic())).map(|k| k.split('=').next().unwrap_or(k));
        if key.is_some_and(|k| documented(k, word.contains('='))) {
            return None;
        }
        let same = |words: &[String]| (spec.parse)(words).is_ok_and(|v| v == *params);
        let mut without = args.to_vec();
        without.remove(i);
        let unread = same(&without)
            && ["zzqx", "0.123", "7", "1"].iter().all(|probe| {
                let mut other = args.to_vec();
                other[i] = key.map_or_else(|| (*probe).to_string(), |k| format!("-{k}={probe}"));
                same(&other)
            });
        unread.then_some(word)
    })
}

/// Commands that share a parser show their own syntax, not the one of the command it was written for.
fn own_usage(spec: &CommandSpec, err: Error) -> Error {
    let Error::InvalidParameter { name, reason } = err else { return err };
    let other = reason.find("usage: ").map(|i| i + "usage: ".len()).filter(|&i| {
        let word = reason[i..].split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or_default();
        !word.is_empty() && !word.eq_ignore_ascii_case(spec.name)
    });
    let reason = other.map_or_else(|| reason.clone(), |i| format!("{}{}", &reason[..i], spec.usage));
    Error::InvalidParameter { name, reason }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_command_shows_its_own_syntax() {
        let e = Engine::new();
        let many: Vec<String> = "a b c d e f g h i j k".split(' ').map(String::from).collect();
        for spec in e.commands() {
            for words in [&many[..], &many[..0], &["-zz=1".to_string()]] {
                let text = e.parse_words(spec.name, words).err().map(|err| err.to_string()).unwrap_or_default();
                if let Some((_, usage)) = text.split_once("usage: ") {
                    assert!(usage.to_ascii_lowercase().starts_with(&spec.name.to_ascii_lowercase()), "{}: {text}", spec.name);
                }
            }
        }
    }

    /// Every alias reaches the command of its family, and no alias is a second name of another
    /// command: the one tool per family rests on this.
    #[test]
    fn every_alias_reaches_its_canonical_command() {
        let e = Engine::new();
        let mut seen: Vec<(&str, &str)> = Vec::new();
        for spec in e.commands() {
            for alias in spec.aliases {
                let found = e.find(alias).unwrap_or_else(|| panic!("the alias `{alias}` of {} resolves nowhere", spec.name));
                assert_eq!(found.name, spec.name, "the alias `{alias}` lands on {}", found.name);
                if let Some((_, other)) = seen.iter().find(|(a, _)| a == alias) {
                    panic!("the alias `{alias}` belongs to {other} and to {}", spec.name);
                }
                seen.push((alias, spec.name));
            }
        }
    }

    /// The canned words of an alias are the settings of a family that was merged: an entry whose
    /// name is no longer an alias of anything is a leftover of a merge that went wrong.
    #[test]
    fn every_canned_word_belongs_to_an_alias() {
        let e = Engine::new();
        let mut problems: Vec<String> = Vec::new();
        for (name, words) in commands::ALIAS_WORDS.iter().copied() {
            match e.find(name) {
                None => problems.push(format!("`{name}` is spelled out but nothing answers to it")),
                Some(spec) if !spec.aliases.contains(&name) => {
                    problems.push(format!("`{name}` has canned words but is a command, not an alias of {}", spec.name));
                }
                Some(spec) => {
                    // The words of the alias must be understood by the tool it reaches. An alias
                    // that also needs a mandatory argument of its own (a degree, a level, two
                    // points) answers with its usage line, and that is not a leftover.
                    let line: Vec<String> = words.iter().map(|w| (*w).to_string()).collect();
                    if let Err(err) = e.parse_words(spec.name, &line) {
                        let text = err.to_string();
                        if !(text.contains("usage:") || text.contains("required") || text.contains("must be")) {
                            problems.push(format!("`{name}` -> {}: {text}", spec.name));
                        }
                    }
                }
            }
        }
        assert!(problems.is_empty(), "{} canned word(s) do not reach a tool:\n{}", problems.len(), problems.join("\n"));
    }

    /// Every dialog belongs to a command of the registry: a table left behind by a merge opens a
    /// window no entry can reach.
    #[test]
    fn no_dialog_is_orphaned() {
        let e = Engine::new();
        let orphans: Vec<&str> = commands::params::TABLES.iter().map(|t| t.command).filter(|c| e.find(c).is_none()).collect();
        assert!(orphans.is_empty(), "{} orphan dialog(s): {}", orphans.len(), orphans.join(", "));
    }

    #[test]
    fn registry_names_are_unique_and_lowercase() {
        let e = Engine::new();
        let mut seen = std::collections::HashSet::new();
        for c in e.commands() {
            assert_eq!(c.name, c.name.to_ascii_lowercase());
            assert!(seen.insert(c.name), "duplicate {}", c.name);
            for a in c.aliases {
                assert!(seen.insert(a), "duplicate alias {a}");
            }
        }
        assert!(e.commands().len() >= 30, "{}", e.commands().len());
    }

    #[test]
    fn needs_image_is_enforced() {
        let mut e = Engine::new();
        assert!(matches!(e.exec_line("asinh 10"), Err(Error::NoImage)));
        assert!(matches!(e.exec_line("nosuchcmd"), Err(Error::UnknownCommand(_))));
    }

    #[test]
    fn script_pipeline_end_to_end() {
        let dir = std::env::temp_dir().join(format!("astrot-engine-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let n = 64 * 48;
        let img = Image::from_planar(64, 48, 1, (0..n).map(|i| 0.01 + 0.0001 * (i % 97) as f32).collect()).unwrap();
        astrot_io::save(dir.join("in.fit"), &img, &astrot_io::SaveOptions::default()).unwrap();
        let mut e = Engine::new();
        let script = format!(
            "# test\nrequires 1.2.0\ncd \"{}\"\nload in\nautostretch\nasinh -human 5\ncrop 2 3 40 30\nmirrorx\nsave out\nstat\n",
            dir.display()
        );
        let outs = e.run_script(&script).unwrap();
        assert!(outs.last().unwrap().messages.iter().any(|m| m.contains("Mean")));
        let back = astrot_io::load(dir.join("out.fit")).unwrap();
        assert_eq!((back.width(), back.height()), (40, 30));
        // The file carries the lines of the reference's `gfit.history`, not the parameters.
        let history: Vec<&str> = back.meta.cards.iter().filter(|c| c.key == "HISTORY").map(|c| c.comment.as_str()).collect();
        assert!(history.contains(&"Asinh stretch (amount: 5.0, offset: 0.0, human: yes)"), "{history:?}");
        assert!(history.contains(&"Crop (x=2, y=3, w=40, h=30)"), "{history:?}");
        assert_eq!(e.history.len(), 4);
        // JSON replay of the recorded history reproduces the same pixels
        let mut e2 = Engine::new();
        e2.image = Some(astrot_io::load(dir.join("in.fit")).unwrap());
        for h in &e.history {
            e2.exec_json(&h.command, &h.params).unwrap();
        }
        assert_eq!(e2.image.as_ref().unwrap().data(), e.image.as_ref().unwrap().data());
        let err = e.run_script("load nothere.fit\n").unwrap_err();
        assert!(matches!(err, Error::Script { line: 1, .. }));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A word a command does not read is an error, whatever the command: nothing is ignored.
    #[test]
    fn a_word_no_command_reads_is_refused() {
        let e = Engine::new();
        let parse = |line: &str| {
            let w = words::split(line).expect("the words");
            e.parse_words(&w[0], &w[1..])
        };
        for line in [
            "blend -file=b.fit",
            "wavescale_hdr -scale=3",
            "magenta_correction 0.5",
            "nb_normalization -fromimage -noscnr=1",
            "extract 5 x",
            "fx -blend_mode=2",
            "stack s_ rej 3 3 -norm=other",
            "extract_haoiii -resample=other",
            "findstar -layer=7",
            "veralux_hms -space=other",
            "veralux_hms -mode=other",
            "veralux_alchemy -sensor=other",
            "histogram -bins=many",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
        for line in [
            "blend -with=b.fit -opacity=1 -mode=normal",
            "nb_normalization -fromimage -noscnr",
            "fx -blend_mode=screen",
            "stack s_ rej 3 3 -norm=addscale",
            "veralux_hms -space=Sony_IMX571 -mode=scientific",
            "veralux_alchemy -sensor=Generic_OSC",
            "mirrory",
            "satu 1",
            "autostretch",
        ] {
            assert!(parse(line).is_ok(), "{line}");
        }
    }
}
