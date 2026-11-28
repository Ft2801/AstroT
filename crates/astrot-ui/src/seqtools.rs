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
// -----------------------------------------------------------------------------

use egui::{Color32, Layout, RichText};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending};
use crate::session::LogLevel;
use crate::state::WindowKind;
use crate::theme::PALETTE;

/// Visible work folder created inside the source folder for the linked sequence. `link` only
/// lists the files of the current folder, so the links never feed back into a later run.
pub const STACK_WORKDIR: &str = "astrot_process";
const STACK_SEQ: &str = "astrot_stack";

/// Prefix `register -drizzle` gives to the registered frames, which is also the sequence the
/// drizzle weights are named after (`drizztmp/<prefix><name><n>.fit`).
pub const REGISTER_PREFIX: &str = "r_";

/// Working folder and sequence name of the Planet window (lucky imaging of the discs).
pub const PLANET_WORKDIR: &str = "astrot_planet";
const PLANET_SEQ: &str = "astrot_planet";

/// Quote a whole word for a console line (the engine only honours a quote at the start of a
/// word, so options are quoted as `"-out=/a b/c.fit"`, never as `-out="..."`).
fn q(word: &str) -> String {
    format!("\"{word}\"")
}

/// Resolve `p` against `base` when it is relative (masters, outputs and work folders typed in
/// the forms are relative to the lights folder, not to the work folder the script `cd`s into).
fn abs_from(base: &str, p: &str) -> String {
    let path = std::path::Path::new(p);
    if p.is_empty() || path.is_absolute() { p.to_string() } else { std::path::Path::new(base).join(path).display().to_string() }
}

/// Remove the links and the cached `.seq` of a previous run from `dir`: stale links with
/// higher indices, or a `.seq` holding statistics of other frames, would leak into the next
/// stack. Other files (calibrated outputs, user files) are left alone.
pub fn clear_previous_links(dir: &std::path::Path) {
    clear_links_of(dir, STACK_SEQ);
}

/// Same sweep for any sequence name: the Planet window keeps its own links.
pub fn clear_links_of(dir: &std::path::Path, seq: &str) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with(&format!("{seq}_")) || name.ends_with(&format!("{seq}_.seq")) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// TStar Debayer "Pattern" combo: the engine `sensor_pattern` order (`set debayer.pattern=`).
pub const DEBAYER_PATTERNS: [&str; 8] = ["RGGB", "BGGR", "GBRG", "GRBG", "X-Trans 1", "X-Trans 2", "X-Trans 3", "X-Trans 4"];

/// TStar Debayer "Algorithm" combo (PreprocessingDialog): Bilinear and VNG exist in the engine's
/// `interpolation_method` enum (0 and 1); Super Pixel has no `calibrate -debayer` equivalent.
pub const DEBAYER_ALGOS: [&str; 3] = ["Bilinear", "VNG", "Super Pixel"];

/// Debayering methods of the multipoint engine (`mpp -demosaic` values the command accepts,
/// the enumeration of the reference planetary stacking stage).
pub const PLANET_DEBAYER: [&str; 10] = ["none", "bilinear", "vng", "ahd", "amaze", "dcb", "hphd", "igv", "lmmse", "rcd"];
/// The demosaic of the frames the lucky engine stacks (`-debayer=`): `cfa` stacks the samples of
/// the sensor in their colour, without interpolation.
pub const LUCKY_DEBAYER: [&str; 6] = ["lmmse", "rcd", "vng", "amaze", "bilinear", "cfa"];
/// The sharpness measure of the lucky engine (`-quality=`).
pub const LUCKY_QUALITY: [&str; 2] = ["Laplacian", "Classic"];

/// Drizzle kernels of the registration stage (`register -kernel=`, the reference enumeration
/// in the same order as the command's `DrizzleKernel`).
pub const DRIZZLE_KERNELS: [&str; 6] = ["square", "point", "turbo", "gaussian", "lanczos2", "lanczos3"];

/// Analysis-tab metric combo entries (TStar `StackingDialog`'s plot combo, same order).
pub const STACK_METRICS: &[&str] = &["FWHM", "Roundness", "Background", "Star Count", "Quality Score"];

/// `(frame #, metric)` series of the Analysis tab (TStar `StackingDialog::updatePlot`): one point
/// per image of the linked sequence, frame numbers 1-based on x, values of the registration layer
/// on y (0.0 for an image with no data on that layer, TStar's zero-initialised fallthrough).
/// `None` when the sequence has no registration data at all (TStar's "No quality data available").
pub fn plot_series(folder: &str, metric: usize) -> Option<Vec<(f64, f64)>> {
    let path = std::path::Path::new(folder).join(STACK_WORKDIR).join(format!("{STACK_SEQ}_.seq"));
    let text = std::fs::read_to_string(path).ok()?;
    let seq = astrot_seq::seqfile::Sequence::parse(&text, std::path::PathBuf::from(folder)).ok()?;
    if seq.regparam.is_empty() {
        return None;
    }
    let layer = seq.registration_layer().unwrap_or(0);
    // `regparam` is indexed by layer first: one vector of per-image data per layer.
    let regs = seq.regparam.get(layer)?.as_ref()?;
    let series = regs
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let y = match metric.min(STACK_METRICS.len() - 1) {
                1 => r.roundness as f64,
                2 => r.background_lvl as f64,
                3 => r.number_of_stars as f64,
                4 => r.quality,
                _ => r.fwhm as f64,
            };
            (i as f64 + 1.0, y)
        })
        .collect();
    Some(series)
}

const METHODS: &[&str] = &["Mean", "Median", "Sum", "Maximum", "Minimum"];
const REJECTIONS: &[&str] =
    &["None", "Percentile", "Sigma Clipping", "MAD Clipping", "Sigma-Median", "Winsorized Sigma", "Linear Fit", "Generalized ESD"];
const NORMS: &[&str] = &["None", "Additive", "Multiplicative", "Additive + Scaling", "Multiplicative + Scaling"];
// the weightings of the reference engine (`-weight=nbstars|wfwhm|noise|nbstack`)
const WEIGHTS: &[&str] = &["None", "Star Count", "FWHM", "Noise", "Stack Count"];
const FILTERS: &[&str] =
    &["All Images", "Selected", "Best FWHM", "Best Weighted FWHM", "Best Roundness", "Best Background", "Best Star Count", "Best Quality"];

fn first_frame() -> usize {
    1
}

/// One position of the comet in one frame of the sequence (1-based frame number, pixel centre).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CometPick {
    pub frame: usize,
    pub x: f64,
    pub y: f64,
}

impl Default for CometPick {
    fn default() -> Self {
        Self { frame: 1, x: 0.0, y: 0.0 }
    }
}

/// Cached Analysis plot: the metric, the run counter and the series it was loaded with.
pub type PlotCache = (usize, u64, Option<Vec<(f64, f64)>>);

/// State of the Image Stacking window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackingForm {
    pub folder: String,
    /// FITS files of the folder in `link` order, with their selection flag.
    pub files: Vec<(String, bool)>,
    pub reference: Option<usize>,
    pub tab: usize,
    pub filter: usize,
    pub method: usize,
    pub rejection: usize,
    /// The rejection the two values below belong to: picking another one loads its own values,
    /// as Siril's `on_comborejection_changed` does.
    pub rejection_values_of: usize,
    pub sig_low: f64,
    pub sig_high: f64,
    pub norm: usize,
    pub weighting: usize,
    pub force32: bool,
    pub output_norm: bool,
    pub equalize_rgb: bool,
    pub rejmaps: bool,
    pub fastnorm: bool,
    /// `stack -overlap_norm` (mean stacking with overlap renormalisation).
    #[serde(default)]
    pub overlap_norm: bool,
    /// `stack -maximize`: canvas placement that keeps every registered frame
    /// (drizzle framing; `apply_registration` supports it, REG-001 installed).
    #[serde(default)]
    pub maximize: bool,
    /// `register -drizzle -scale=2`: the registration keeps the drizzle weight maps the stack
    /// integrates (the reference window's "Enable Drizzle 2x").
    #[serde(default)]
    pub drizzle: bool,
    /// Fraction of the input pixel that is drizzled (`register -pixfrac=`).
    #[serde(default)]
    pub drizzle_pixfrac: f64,
    /// Output scale of the drizzle (`register -scale=`; Siril: 1.0, from 0.1 to 3).
    pub drizzle_scale: f64,
    /// Drizzle kernel, index of [`DRIZZLE_KERNELS`] (`register -kernel=`).
    #[serde(default)]
    pub drizzle_kernel: usize,
    /// `stack -upscale`: plain 2x upscaling of the integrated frame, without a drizzle kernel.
    #[serde(default)]
    pub upscale: bool,
    /// `stack -feather=` blending: enabled row checkbox (mean stacking only,
    /// engine rule) with its pixel width in `feather`.
    #[serde(default)]
    pub feather_enabled: bool,
    #[serde(default)]
    pub feather: u32,
    pub output: String,
    /// Quality filters of the registration data: frames outside the bounds never reach the
    /// stack. A bound set to zero is off.
    #[serde(default)]
    pub q_enabled: bool,
    #[serde(default)]
    pub q_fwhm: f64,
    #[serde(default)]
    pub q_round: f64,
    #[serde(default)]
    pub q_bkg: f64,
    #[serde(default)]
    pub q_nbstars: i32,
    /// Preprocessing of the linked sequence, run with `calibrate` before the stack.
    #[serde(default)]
    pub debayer: bool,
    #[serde(default)]
    pub fix_banding: bool,
    #[serde(default)]
    pub fix_bad_lines: bool,
    /// Comet tab: the object at two picked frames gives the velocity the registration uses.
    #[serde(default)]
    pub comet_enabled: bool,
    #[serde(default)]
    pub comet_a: CometPick,
    /// The frame the Comet tab shows (1-based), and the pick the next click on it sets
    /// (0: first, 1: last).
    #[serde(default = "first_frame")]
    pub comet_view: usize,
    #[serde(default)]
    pub comet_pick: Option<usize>,
    /// Which of the two positions have been picked.
    #[serde(default)]
    pub comet_set: [bool; 2],
    #[serde(default)]
    pub comet_b: CometPick,
    pub log: Vec<String>,
    pub done: bool,
    /// Analysis tab: selected metric, combo order of [`STACK_METRICS`].
    #[serde(default)]
    pub plot_metric: usize,
    /// Cached Analysis plot as `(metric, run counter, series)`; reloading is due whenever the
    /// first two differ from the form's current values (metric switched, or Start ran again).
    #[serde(skip)]
    pub plot: Option<PlotCache>,
    /// Images-table row selection mirrored into the Analysis plot (TStar's bidirectional
    /// plot-to-table selection: clicking a point selects the row).
    #[serde(skip)]
    pub table_sel: Option<usize>,
    /// Run counter incremented by every Start, so the stale Analysis plot is reloaded.
    #[serde(skip)]
    pub run_counter: u64,
}

impl StackingForm {
    pub fn new(folder: String) -> Self {
        let mut f = Self {
            output: std::path::Path::new(&folder).join("stacked.fit").display().to_string(),
            folder,
            files: Vec::new(),
            reference: None,
            tab: 0,
            filter: 0,
            // Siril's defaults (`settings.c`: STACK_SUM, Winsorized 3/3, additive with scaling).
            method: 2,
            rejection: 5,
            rejection_values_of: 5,
            sig_low: 3.0,
            sig_high: 3.0,
            norm: 3,
            weighting: 0,
            force32: true,
            output_norm: false,
            equalize_rgb: false,
            rejmaps: false,
            fastnorm: false,
            overlap_norm: false,
            maximize: false,
            drizzle: false,
            drizzle_pixfrac: 1.0,
            drizzle_scale: 1.0,
            drizzle_kernel: 0,
            upscale: false,
            feather_enabled: false,
            feather: 16,
            q_enabled: false,
            q_fwhm: 0.0,
            q_round: 0.0,
            q_bkg: 0.0,
            q_nbstars: 0,
            debayer: false,
            fix_banding: false,
            fix_bad_lines: false,
            comet_enabled: false,
            comet_a: CometPick::default(),
            comet_view: 1,
            comet_pick: None,
            comet_set: [false; 2],
            comet_b: CometPick { frame: 2, ..CometPick::default() },
            log: Vec::new(),
            done: false,
            plot_metric: 0,
            plot: None,
            table_sel: None,
            run_counter: 0,
        };
        f.scan();
        f
    }

    /// List the folder's FITS files the way `link` will order them.
    pub fn scan(&mut self) {
        let mut names: Vec<String> = std::fs::read_dir(&self.folder)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().is_file())
                    .filter_map(|e| e.file_name().to_str().map(str::to_string))
                    .filter(|n| {
                        let l = n.to_ascii_lowercase();
                        !n.starts_with('.') && (l.ends_with(".fit") || l.ends_with(".fits") || l.ends_with(".fts"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        names.sort_by(|a, b| astrot_seq::convert::natural_cmp(a, b));
        self.files = names.into_iter().map(|n| (n, true)).collect();
        self.reference = None;
    }

    /// Siril `on_comborejection_changed`: the values, their labels and their range follow the
    /// rejection (sigma 3/3, linear fit 5/5, percentile 3/3 brought into its 0 to 1 range,
    /// GESD 0.3 outliers and 0.05 significance).
    pub fn sync_rejection_values(&mut self) {
        if self.rejection == self.rejection_values_of {
            return;
        }
        self.rejection_values_of = self.rejection;
        let (lo, hi) = match self.rejection {
            1 => (1.0, 1.0),
            6 => (5.0, 5.0),
            7 => (0.3, 0.05),
            _ => (3.0, 3.0),
        };
        self.sig_low = lo;
        self.sig_high = hi;
    }

    /// The labels and the range of the two rejection values (Siril's spin buttons).
    pub fn rejection_rows(&self) -> (&'static str, &'static str, f64) {
        match self.rejection {
            1 => ("Percentile low:", "Percentile high:", 1.0),
            6 => ("Linear low:", "Linear high:", 10.0),
            7 => ("ESD Outliers:", "ESD Significance:", 1.0),
            _ => ("Sigma Low:", "Sigma High:", 10.0),
        }
    }

    /// the engine method words for the current parameters.
    pub fn stack_words(&self) -> String {
        let mut w = match self.method {
            1 => "med".to_string(),
            2 => "sum".to_string(),
            3 => "max".to_string(),
            4 => "min".to_string(),
            _ => {
                let r = ["n", "p", "s", "a", "m", "w", "l", "g"][self.rejection.min(7)];
                if r == "n" { "rej n".to_string() } else { format!("rej {r} {} {}", self.sig_low, self.sig_high) }
            }
        };
        if self.method <= 1 {
            let n = ["", "add", "mul", "addscale", "mulscale"][self.norm.min(4)];
            if n.is_empty() {
                w.push_str(" -nonorm");
            } else {
                w.push_str(&format!(" -norm={n}"));
                if self.fastnorm {
                    w.push_str(" -fastnorm");
                }
                if self.equalize_rgb {
                    w.push_str(" -rgb_equal");
                }
            }
            if self.output_norm {
                w.push_str(" -output_norm");
            }
        }
        if self.method == 0 {
            match self.weighting {
                1 => w.push_str(" -weight=nbstars"),
                2 => w.push_str(" -weight=wfwhm"),
                3 => w.push_str(" -weight=noise"),
                4 => w.push_str(" -weight=nbstack"),
                _ => {}
            }
            if self.rejmaps && self.rejection != 0 {
                w.push_str(" -rejmaps");
            }
            if self.overlap_norm {
                w.push_str(" -overlap_norm");
            }
            if self.feather_enabled && self.feather > 0 {
                w.push_str(&format!(" -feather={}", self.feather));
            }
        }
        if self.maximize {
            w.push_str(" -maximize");
        }
        if self.upscale {
            w.push_str(" -upscale");
        }
        if self.filter == 1 {
            w.push_str(" -filter-incl");
        }
        // The bounds of the quality group, as the registration-data filters of the command.
        if self.q_enabled {
            if self.q_fwhm > 0.0 {
                w.push_str(&format!(" -filter-fwhm={}", self.q_fwhm));
            }
            if self.q_round > 0.0 {
                w.push_str(&format!(" -filter-round={}", self.q_round));
            }
            if self.q_bkg > 0.0 {
                w.push_str(&format!(" -filter-bkg={}", self.q_bkg));
            }
            if self.q_nbstars > 0 {
                w.push_str(&format!(" -filter-nbstars={}", self.q_nbstars));
            }
        }
        if self.force32 {
            w.push_str(" -32b");
        }
        w
    }

    /// Every console line Start runs, in order.
    pub fn script(&self) -> Vec<String> {
        let mut lines =
            vec![format!("cd {}", q(&self.folder)), format!("link {STACK_SEQ} -out={STACK_WORKDIR}"), format!("cd {STACK_WORKDIR}")];
        for (i, (_, sel)) in self.files.iter().enumerate() {
            if !sel {
                lines.push(format!("unselect {STACK_SEQ}_ {} {}", i + 1, i + 1));
            }
        }
        if let Some(r) = self.reference {
            lines.push(format!("setref {STACK_SEQ}_ {}", r + 1));
        }
        // Preprocessing of the linked sequence: one calibrate line carries the three switches.
        let mut prep = Vec::new();
        if self.debayer {
            prep.push("-debayer".to_string());
        }
        if self.fix_banding {
            prep.push("-fixbanding".to_string());
        }
        if self.fix_bad_lines {
            prep.push("-bad_lines".to_string());
        }
        if !prep.is_empty() {
            lines.push(format!("calibrate {STACK_SEQ}_ {}", prep.join(" ")));
        }
        // Drizzle: the weights the stack integrates are written by the registration stage, so
        // the window registers the sequence itself when the box is on, at the scale of the
        // window (Siril's registration: 1.0 by default; no `-upscale` is emitted for it).
        if self.drizzle {
            let mut words = vec!["-drizzle".to_string(), format!("-scale={}", self.drizzle_scale)];
            if self.drizzle_pixfrac > 0.0 {
                words.push(format!("-pixfrac={}", self.drizzle_pixfrac));
            }
            words.push(format!("-kernel={}", DRIZZLE_KERNELS[self.drizzle_kernel.min(DRIZZLE_KERNELS.len() - 1)]));
            lines.push(format!("register {STACK_SEQ}_ {}", words.join(" ")));
        }
        // The comet: two picked positions give the velocity of the object, which the star
        // registration of the stack compensates.
        if self.comet_enabled && self.comet_set == [true, true] && self.comet_a.frame != self.comet_b.frame {
            lines.push(format!(
                "register_comet {STACK_SEQ}_ -at={},{},{} -at={},{},{}",
                self.comet_a.frame, self.comet_a.x, self.comet_a.y, self.comet_b.frame, self.comet_b.x, self.comet_b.y
            ));
        }
        // The drizzle weights are named after the registered sequence, so that is the one the
        // stack integrates when the box is on.
        let stack_seq = if self.drizzle { format!("{REGISTER_PREFIX}{STACK_SEQ}_") } else { format!("{STACK_SEQ}_") };
        lines.push(format!("stack {stack_seq} {} {}", self.stack_words(), q(&format!("-out={}", self.output_path()))));
        lines.push(format!("cd {}", q(&self.folder)));
        lines
    }

    /// Output file, relative names being taken from the source folder.
    pub fn output_path(&self) -> String {
        abs_from(&self.folder, &self.output)
    }
}

/// Alignment modes of the multipoint engine (`planetarystacker -align=`).
pub const PLANET_ALIGN: [&str; 2] = ["planet", "surface"];
/// Stacking engines of the multipoint stage (`planetarystacker -engine=`).
pub const PLANET_ENGINES: [&str; 3] = ["lucky", "warp", "patch"];
/// The profiles of the window (`planetarystacker -profile=`): the planetary defaults, or the
/// solar ones (surface, exact grid, the four shares).
pub const PLANET_PROFILES: [&str; 2] = ["Planetary", "Solar"];
/// Where the alignment points go (`planetarystacker -ap-select=`): its labels and its values.
pub const AP_SELECT: [&str; 4] = ["Automatic", "Disc", "Disc + prominences", "Manual ROI"];
const AP_SELECT_VALUES: [&str; 4] = ["auto", "disc", "prominences", "roi"];
/// The shares of the frames the solar profile stacks from one analysis.
pub const SOLAR_SHARES: &str = "5,10,20,40";

fn default_prom_margin() -> f64 {
    0.15
}
fn default_prom_ratio() -> f64 {
    0.25
}

/// State of the Planet Stacking window (menu Stacking). It writes the `planetarystacker` line of
/// the multipoint engine: alignment points, per-point searches, lucky-frame percentage, the
/// rotation of the disc and the output. Every control is one documented option of the command,
/// so the window cannot express anything the engine does not run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanetForm {
    pub folder: String,
    /// FITS, SER and AVI files of the folder in `link` order, with their selection flag.
    pub files: Vec<(String, bool)>,
    pub reference: Option<usize>,
    /// Index of [`PLANET_ALIGN`].
    pub align: usize,
    /// Index of [`PLANET_ENGINES`].
    pub engine: usize,
    /// Index of [`PLANET_DEBAYER`].
    pub debayer: usize,
    /// Percentage of the frames the engine keeps for the stack (`-keep=`).
    pub keep: i32,
    /// Side of the window of an alignment point (`-ap-size=`, lucky engine).
    pub ap_size: i32,
    /// Spacing of the grid of alignment points (`-ap-spacing=`, lucky engine).
    pub ap_spacing: i32,
    /// Mean brightness a window needs to become a point (`-ap-min=`, lucky engine).
    pub ap_min: f64,
    /// Brightness above which a pixel belongs to the disc (`-disc-threshold=`, lucky engine).
    pub disc_threshold: f64,
    /// Centre the disc in the frame (`-center`, lucky engine).
    pub center: bool,
    /// Index of [`LUCKY_QUALITY`] (`-quality=`).
    pub quality: usize,
    /// Side of the box that smooths the frames before the Laplacian (`-noise=`).
    pub noise: i32,
    /// Every alignment point keeps its own best frames (`-local`; off, the default: the frames
    /// ranked over the whole frame).
    pub local: bool,
    /// Index of [`LUCKY_DEBAYER`].
    pub lucky_debayer: usize,
    /// Frames kept by the stack itself (`-stack-frames=`, negative: every kept frame).
    pub stack_frames: i32,
    /// Spacing of the alignment point grid in pixels (`-ap-step=`, 0: engine default).
    pub ap_step: i32,
    pub half_box: i32,
    pub search_width: i32,
    pub search_global: i32,
    pub min_structure: f64,
    pub min_brightness: i32,
    pub min_contrast: i32,
    pub shift_smooth: f64,
    pub skip_failed_aps: bool,
    pub no_normalize: bool,
    pub force32: bool,
    /// Derotation of the disc: needs a step, or a period with its interval.
    pub derot: bool,
    pub derot_cx: f64,
    pub derot_cy: f64,
    pub derot_r: f64,
    pub derot_step: f64,
    pub derot_period: f64,
    pub derot_interval: f64,
    /// Index of [`PLANET_PROFILES`].
    #[serde(default)]
    pub profile: usize,
    /// Index of [`AP_SELECT`] (lucky engine).
    #[serde(default)]
    pub ap_select: usize,
    /// The rectangle of the manual selection: x, y, width, height.
    #[serde(default)]
    pub roi: [i32; 4],
    /// The ring beyond the limb, a share of the radius, and the brightness its points need.
    #[serde(default = "default_prom_margin")]
    pub prom_margin: f64,
    #[serde(default = "default_prom_ratio")]
    pub prom_ratio: f64,
    /// The surface grid with the size and spacing given (`-exact-grid`).
    #[serde(default)]
    pub exact_grid: bool,
    /// Several shares stacked from one analysis (`-keeps=`), empty: the Keep share only.
    #[serde(default)]
    pub keeps: String,
    pub output: String,
    pub log: Vec<String>,
    pub done: bool,
}

impl PlanetForm {
    pub fn new(folder: String) -> Self {
        let mut f = Self {
            output: std::path::Path::new(&folder).join("planet_stack.fit").display().to_string(),
            folder,
            files: Vec::new(),
            reference: None,
            align: 0,
            engine: 0,
            debayer: 0,
            keep: 20,
            ap_size: 48,
            ap_spacing: 28,
            ap_min: 0.118,
            disc_threshold: 0.05,
            center: false,
            quality: 0,
            noise: 6,
            local: false,
            lucky_debayer: 0,
            stack_frames: -1,
            ap_step: 0,
            half_box: 24,
            search_width: 14,
            search_global: 34,
            min_structure: 0.04,
            min_brightness: 10,
            min_contrast: 0,
            shift_smooth: 2.5,
            skip_failed_aps: false,
            no_normalize: false,
            force32: true,
            derot: false,
            derot_cx: 0.0,
            derot_cy: 0.0,
            derot_r: 0.0,
            derot_step: 0.0,
            derot_period: 0.0,
            derot_interval: 0.0,
            profile: 0,
            ap_select: 0,
            roi: [0, 0, 0, 0],
            prom_margin: default_prom_margin(),
            prom_ratio: default_prom_ratio(),
            exact_grid: false,
            keeps: String::new(),
            log: Vec::new(),
            done: false,
        };
        f.scan();
        f
    }

    /// The profile of the window: the solar one aligns on the surface, keeps the grid it is
    /// given and stacks the four shares; the planetary one goes back to the planetary defaults.
    pub fn set_profile(&mut self, profile: usize) {
        self.profile = profile;
        if profile == 1 {
            self.engine = 0;
            self.align = 1;
            self.exact_grid = true;
            self.keeps = SOLAR_SHARES.into();
        } else {
            self.align = 0;
            self.exact_grid = false;
            self.keeps.clear();
            self.ap_select = 0;
        }
    }

    /// The files Start writes: one per share when several are stacked.
    pub fn output_paths(&self) -> Vec<String> {
        let base = self.output_path();
        let shares: Vec<&str> = self.keeps.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if self.engine != 0 || shares.len() < 2 {
            return vec![base];
        }
        let path = std::path::Path::new(&base);
        let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_else(|| "fit".into());
        let stem = base.strip_suffix(&format!(".{ext}")).unwrap_or(&base).to_string();
        shares.iter().map(|s| format!("{stem}_{s}pct.{ext}")).collect()
    }

    /// The map of the alignment points "Show Alignment Points" writes.
    pub fn ap_map_path(&self) -> String {
        abs_from(&self.folder, "planet_aps.fit")
    }

    /// The lines of "Show Alignment Points": the sequence as Start builds it, then the points of
    /// the first frame and their map, without a stack.
    pub fn ap_script(&self) -> Vec<String> {
        let mut lines = self.script();
        if let Some(l) = lines.iter_mut().find(|l| l.starts_with("planetarystacker ")) {
            let seq = l.split_whitespace().nth(1).unwrap_or_default().to_string();
            *l = format!("planetarystacker {seq} {} -ap-only {}", self.command_words(), q(&format!("-ap-map={}", self.ap_map_path())));
        }
        lines
    }

    /// Folder receiving the links of the sequence.
    pub fn work_dir(&self) -> String {
        abs_from(&self.folder, PLANET_WORKDIR)
    }

    /// Files the window lists: the frames `link` accepts (FITS) and the captures `import` reads.
    pub fn scan(&mut self) {
        let mut names: Vec<String> = std::fs::read_dir(&self.folder)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().is_file())
                    .filter_map(|e| e.file_name().to_str().map(str::to_string))
                    .filter(|n| {
                        let l = n.to_ascii_lowercase();
                        // the files the window writes itself (the imported capture, the map of
                        // the points) are not frames: a second run would read them as frames
                        !n.starts_with('.')
                            && !l.starts_with(&format!("{PLANET_SEQ}."))
                            && l != "planet_aps.fit"
                            && (l.ends_with(".fit")
                                || l.ends_with(".fits")
                                || l.ends_with(".fts")
                                || l.ends_with(".ser")
                                || l.ends_with(".avi"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        names.sort_by(|a, b| astrot_seq::convert::natural_cmp(a, b));
        self.files = names.into_iter().map(|n| (n, true)).collect();
        self.reference = None;
    }

    /// 1-based index of the row in the frames `link` numbers (captures are not linked).
    pub fn fits_rank(&self, row: usize) -> Option<usize> {
        if row >= self.files.len() || is_capture(&self.files[row].0) {
            return None;
        }
        Some(self.files[..row].iter().filter(|(n, _)| !is_capture(n)).count() + 1)
    }

    /// The capture of the folder, when the window has to import one (single SER or AVI).
    pub fn capture(&self) -> Option<&str> {
        let caps: Vec<&str> = self.files.iter().filter(|(n, _)| is_capture(n)).map(|(n, _)| n.as_str()).collect();
        (caps.len() == 1).then(|| caps[0])
    }

    /// Options of the `planetarystacker` line, one per control of the window.
    pub fn command_words(&self) -> String {
        if self.engine == 0 {
            let mut w = vec![
                format!("-align={}", PLANET_ALIGN[self.align.min(PLANET_ALIGN.len() - 1)]),
                "-engine=lucky".to_string(),
                format!("-keep={}", self.keep),
                format!("-ap-size={}", self.ap_size),
                format!("-ap-spacing={}", self.ap_spacing),
                format!("-ap-min={}", self.ap_min),
                format!("-disc-threshold={}", self.disc_threshold),
            ];
            if self.center {
                w.push("-center".into());
            }
            if self.quality == 1 {
                w.push("-quality=classic".into());
            } else if self.noise != 6 {
                w.push(format!("-noise={}", self.noise));
            }
            if self.local {
                w.push("-local".into());
            }
            if self.lucky_debayer != 0 {
                w.push(format!("-debayer={}", LUCKY_DEBAYER[self.lucky_debayer.min(LUCKY_DEBAYER.len() - 1)]));
            }
            if self.force32 {
                w.push("-32b".into());
            }
            // the options of the solar workflow: none of them on the planetary defaults
            if self.profile == 1 {
                w.push("-profile=solar".into());
            }
            match self.ap_select.min(AP_SELECT_VALUES.len() - 1) {
                0 => {}
                s => w.push(format!("-ap-select={}", AP_SELECT_VALUES[s])),
            }
            if self.ap_select == 2 {
                w.push(format!("-prom-margin={}", self.prom_margin));
                w.push(format!("-prom-ratio={}", self.prom_ratio));
            }
            if self.ap_select == 3 {
                let [x, y, rw, rh] = self.roi;
                w.push(format!("-roi={x},{y},{rw},{rh}"));
            }
            if self.exact_grid {
                w.push("-exact-grid".into());
            }
            let shares: Vec<&str> = self.keeps.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
            if !shares.is_empty() {
                w.push(format!("-keeps={}", shares.join(",")));
            }
            return w.join(" ");
        }
        let mut w: Vec<String> = vec![
            format!("-align={}", PLANET_ALIGN[self.align.min(PLANET_ALIGN.len() - 1)]),
            format!("-engine={}", PLANET_ENGINES[self.engine.min(PLANET_ENGINES.len() - 1)]),
            format!("-debayer={}", PLANET_DEBAYER[self.debayer.min(PLANET_DEBAYER.len() - 1)]),
            format!("-keep={}", self.keep),
            format!("-half-box={}", self.half_box),
            format!("-search-width={}", self.search_width),
            format!("-search-global={}", self.search_global),
            format!("-min-structure={}", self.min_structure),
            format!("-min-brightness={}", self.min_brightness),
            format!("-shift-smooth={}", self.shift_smooth),
        ];
        if self.ap_step > 0 {
            w.push(format!("-ap-step={}", self.ap_step));
        }
        if self.stack_frames > 0 {
            w.push(format!("-stack-frames={}", self.stack_frames));
        }
        if self.min_contrast > 0 {
            w.push(format!("-min-contrast={}", self.min_contrast));
        }
        if self.skip_failed_aps {
            w.push("-skip-failed-aps".into());
        }
        if self.no_normalize {
            w.push("-no-normalize".into());
        }
        if self.force32 {
            w.push("-32b".into());
        }
        if self.derot {
            w.push("-derot".into());
            if self.derot_cx > 0.0 {
                w.push(format!("-derot-cx={}", self.derot_cx));
            }
            if self.derot_cy > 0.0 {
                w.push(format!("-derot-cy={}", self.derot_cy));
            }
            if self.derot_r > 0.0 {
                w.push(format!("-derot-r={}", self.derot_r));
            }
            if self.derot_step != 0.0 {
                w.push(format!("-derot-step={}", self.derot_step));
            }
            if self.derot_period > 0.0 {
                w.push(format!("-derot-period={}", self.derot_period));
            }
            if self.derot_interval > 0.0 {
                w.push(format!("-derot-interval={}", self.derot_interval));
            }
        }
        w.join(" ")
    }

    /// Option combinations the engine refuses, reported before any line runs.
    pub fn script_error(&self) -> Option<String> {
        if !(1..=100).contains(&self.keep) {
            return Some("-keep must run from 1 to 100".into());
        }
        if self.engine == 0 && self.derot {
            return Some("the disc is derotated by the warp and patch engines".into());
        }
        if self.derot && self.derot_step == 0.0 && !(self.derot_period > 0.0 && self.derot_interval > 0.0) {
            return Some(
                "Derotation needs the rotation of the disc: set a step in degrees per frame, or a period together with its interval".into(),
            );
        }
        if self.half_box <= 0 || self.search_width <= 0 || self.search_global <= 0 {
            return Some("The box and search sizes must be positive".into());
        }
        if self.engine == 0 && self.ap_select == 3 && (self.roi[2] < 16 || self.roi[3] < 16 || self.roi[0] < 0 || self.roi[1] < 0) {
            return Some("The manual ROI needs its corner and a size of 16 pixels at least".into());
        }
        let shares: Vec<&str> = self.keeps.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if self.engine == 0 && shares.iter().any(|s| !s.parse::<f64>().is_ok_and(|v| (0.1..=100.0).contains(&v))) {
            return Some("Every share of the stacks must run from 0.1 to 100".into());
        }
        None
    }

    /// Every console line Start runs, in order.
    pub fn script(&self) -> Vec<String> {
        let mut lines = vec![format!("cd {}", q(&self.folder))];
        // A capture of the folder (SER or AVI) is opened as a sequence first: the multipoint
        // engine reads the frames of a sequence, so the capture is imported into one. Otherwise
        // the FITS files are linked in a work folder, as the stacking window does.
        // `import` names the sequence after the container it writes (`astrot_planet.ser`), while
        // `link` appends the usual trailing underscore to the name it is given.
        let seq = match self.capture() {
            Some(file) => {
                lines.push(format!("import {PLANET_SEQ} {}", q(&format!("-from={file}"))));
                PLANET_SEQ.to_string()
            }
            None => {
                lines.push(format!("link {PLANET_SEQ} -out={PLANET_WORKDIR}"));
                lines.push(format!("cd {}", q(&self.work_dir())));
                // `link` numbers the FITS files only, so the row indices of the list (which also
                // shows captures) are mapped onto the ranks of the linked frames.
                for (i, (_name, sel)) in self.files.iter().enumerate() {
                    if !sel && let Some(rank) = self.fits_rank(i) {
                        lines.push(format!("unselect {PLANET_SEQ}_ {rank} {rank}"));
                    }
                }
                if let Some(rank) = self.reference.and_then(|r| self.fits_rank(r)) {
                    lines.push(format!("setref {PLANET_SEQ}_ {rank}"));
                }
                format!("{PLANET_SEQ}_")
            }
        };
        lines.push(format!("planetarystacker {seq} {} {}", self.command_words(), q(&format!("-out={}", self.output_path()))));
        lines.push(format!("cd {}", q(&self.folder)));
        lines
    }

    /// Output file, relative names being taken from the source folder.
    pub fn output_path(&self) -> String {
        abs_from(&self.folder, &self.output)
    }
}

/// A capture container the window can open as a sequence.
fn is_capture(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".ser") || l.ends_with(".avi")
}

/// State of the Image Calibration window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrepForm {
    pub bias: String,
    pub dark: String,
    pub flat: String,
    pub use_bias: bool,
    pub use_dark: bool,
    pub use_flat: bool,
    pub dark_optim: bool,
    pub bias_value: i64,
    /// TStar "Fix banding" check box: `calibrate -fixbanding` (sensor fixes, GPL TStar).
    #[serde(default)]
    pub fix_banding: bool,
    /// TStar "Fix bad lines" check box: `calibrate -bad_lines` (sensor fixes, GPL TStar).
    #[serde(default)]
    pub bad_lines: bool,
    /// TStar "Fix X-Trans" check box: `calibrate -fix_xtrans` (the engine, fixed AF pixels).
    #[serde(default)]
    pub fix_xtrans: bool,
    /// TStar "Dark for Flat" (optional master): the flat is calibrated with it first, with a
    /// the engine `calibrate_single -dark=` pre-step writing `df_<name>.fit` in the work folder.
    #[serde(default)]
    pub darkflat: String,
    /// TStar "Pedestal" (ADU added with the dark subtraction): the engine's documented negative-bias
    /// pedestal (`-bias="=-p"`, the "not excluding all neg values here to allow defining a
    /// pedestal" branch of `process_calibrate`) keeps the addition before the flat division,
    /// where TStar applies it. Mutually exclusive with a real bias master or level.
    #[serde(default)]
    pub pedestal: f64,
    /// TStar Debayer "Pattern" combo: index in [`DEBAYER_PATTERNS`], applied with
    /// `set debayer.pattern=` before `calibrate -debayer`.
    #[serde(default)]
    pub bayer_pattern: usize,
    /// TStar Debayer "Algorithm" combo: index in [`DEBAYER_ALGOS`]. Super Pixel is refused: the engine
    /// has no super-pixel interpolation in `calibrate -debayer`.
    #[serde(default)]
    pub debayer_algo: usize,
    pub prefix: String,
    pub cfa_equalize: bool,
    /// "Debayer:" check box: `calibrate -debayer` (the engine's demosaicing after calibration).
    pub debayer: bool,
    pub cosmetic: bool,
    pub hot_sigma: f64,
    pub cold_sigma: f64,
    pub lights_folder: String,
    /// The light frames picked one by one (TStar "Add Files..."); empty: the whole folder.
    #[serde(default)]
    pub lights: Vec<String>,
    /// The frames picked for a master that is being created, as (kind, path).
    #[serde(default)]
    pub sources: Vec<(String, String)>,
    /// Output directory; empty means the `astrot_process` work folder of the lights folder.
    #[serde(default)]
    pub output_dir: String,
    pub log: Vec<String>,
}

impl PrepForm {
    pub fn new(folder: String) -> Self {
        Self {
            bias: String::new(),
            dark: String::new(),
            flat: String::new(),
            use_bias: true,
            use_dark: true,
            use_flat: true,
            dark_optim: false,
            bias_value: 0,
            fix_banding: false,
            bad_lines: false,
            fix_xtrans: false,
            darkflat: String::new(),
            pedestal: 0.0,
            bayer_pattern: 0,
            debayer_algo: 0,
            prefix: "pp_".into(),
            cfa_equalize: false,
            debayer: false,
            cosmetic: true,
            hot_sigma: 3.0,
            cold_sigma: 0.0,
            lights_folder: folder,
            lights: Vec::new(),
            sources: Vec::new(),
            output_dir: String::new(),
            log: Vec::new(),
        }
    }

    /// Folder receiving the links and the calibrated frames.
    pub fn work_dir(&self) -> String {
        if self.output_dir.trim().is_empty() {
            abs_from(&self.lights_folder, STACK_WORKDIR)
        } else {
            abs_from(&self.lights_folder, self.output_dir.trim())
        }
    }

    /// TStar option combinations the engine cannot express, refused before any line runs.
    pub fn script_error(&self) -> Option<String> {
        if self.debayer && self.debayer_algo == 2 {
            return Some(
                "Debayer algorithm Super Pixel has no Pipeline calibrate -debayer equivalent (its 2x2 binning halves the image); choose Bilinear or VNG".into(),
            );
        }
        if self.pedestal != 0.0 && self.use_bias && (self.bias_value != 0 || !self.bias.is_empty()) {
            return Some(
                "Pedestal is mapped to Pipeline's negative-bias pedestal, so it cannot be combined with a bias master or level; clear one of the two".into(),
            );
        }
        None
    }

    /// the engine `calibrate_single` output name of the flat pre-step (`<prefix><stem>.fit`).
    pub fn darkflat_flat_name(&self) -> String {
        let stem = std::path::Path::new(self.flat.trim()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        format!("df_{stem}.fit")
    }

    pub fn script(&self) -> Vec<String> {
        let base = &self.lights_folder;
        let work = self.work_dir();
        let mut pre = Vec::new();
        // TStar "Dark for Flat": flat -= darkflat before the light calibration. the engine's
        // `calibrate_single` performs exactly that subtraction and writes the master flat in
        // the working folder, where the following `calibrate` picks it up as `-flat=`.
        let flat_arg = if !self.darkflat.trim().is_empty() && !self.flat.trim().is_empty() {
            pre.push(format!(
                "calibrate_single {} {} -prefix=df_",
                q(&abs_from(base, &self.flat)),
                q(&format!("-dark={}", abs_from(base, &self.darkflat)))
            ));
            self.darkflat_flat_name()
        } else {
            abs_from(base, &self.flat)
        };
        // TStar Debayer group: the engine reads the same pattern/interpolation preferences of
        // `calibrate -debayer` through `set` (`debayer.pattern` 0..7, `debayer.interpolation`
        // 0/1 in the engine's enum; TStar's Bilinear and VNG are exactly those two values).
        if self.debayer {
            pre.push(format!("set debayer.pattern={}", self.bayer_pattern.min(DEBAYER_PATTERNS.len() - 1)));
            pre.push(format!("set debayer.interpolation={}", self.debayer_algo.min(1)));
        }
        let mut cal = format!("calibrate {STACK_SEQ}_");
        if self.use_bias {
            if self.bias_value != 0 {
                cal.push_str(&format!(" \"-bias=={}\"", self.bias_value));
            } else if !self.bias.is_empty() {
                cal.push_str(&format!(" {}", q(&format!("-bias={}", abs_from(base, &self.bias)))));
            } else if self.pedestal != 0.0 {
                // the engine's pedestal: subtracting a negative bias level adds it, before the flat
                // division, exactly where TStar adds its pedestal.
                cal.push_str(&format!(" \"-bias==-{}\"", self.pedestal));
            }
        }
        if self.use_dark && !self.dark.is_empty() {
            cal.push_str(&format!(" {}", q(&format!("-dark={}", abs_from(base, &self.dark)))));
            if self.cosmetic {
                cal.push_str(&format!(" -cc=dark {} {}", self.cold_sigma, self.hot_sigma));
            }
            if self.dark_optim {
                cal.push_str(" -opt");
            }
        }
        if self.use_flat && !self.flat.is_empty() {
            cal.push_str(&format!(" {}", q(&format!("-flat={flat_arg}"))));
            if self.cfa_equalize {
                cal.push_str(" -cfa -equalize_cfa");
            }
        }
        if self.debayer {
            cal.push_str(" -debayer");
        }
        if self.fix_banding {
            cal.push_str(" -fixbanding");
        }
        if self.bad_lines {
            cal.push_str(" -bad_lines");
        }
        if self.fix_xtrans {
            cal.push_str(" -fix_xtrans");
        }
        cal.push_str(&format!(" -prefix={}", self.prefix));
        let mut lines =
            vec![format!("cd {}", q(base)), format!("link {STACK_SEQ} {}", q(&format!("-out={work}"))), format!("cd {}", q(&work))];
        lines.extend(pre);
        lines.push(cal);
        lines.push(format!("cd {}", q(base)));
        lines
    }
}

/// `FormatDto` of the y axis labels of the Analysis plot (two decimals like TStar's 2-decimal
/// percentage labels elsewhere; the plot itself draws raw values).
/// TStar `RegistrationDialog` ("Image Registration", 900 x 700): the sequence of the folder, the
/// reference and the settings of the star alignment. The run is the `register` of the engine on
/// the linked sequence; the table reads back what it measured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegisterForm {
    pub folder: String,
    pub files: Vec<String>,
    pub reference: Option<usize>,
    pub selected_row: Option<usize>,
    pub sigma: f64,
    pub min_stars: i64,
    pub max_stars: i64,
    pub tolerance: f64,
    pub allow_rotation: bool,
    pub high_precision: bool,
    pub output_dir: String,
    pub log: Vec<String>,
    pub summary: String,
    /// Per file after a run: `(shift x, shift y, stars)`; `None` for a frame that did not register.
    #[serde(default)]
    pub results: Vec<Option<(f64, f64, i32)>>,
    #[serde(default)]
    pub progress: f32,
}

impl RegisterForm {
    pub fn new(folder: String) -> Self {
        Self {
            folder,
            files: Vec::new(),
            reference: None,
            selected_row: None,
            sigma: 4.0,
            min_stars: 20,
            max_stars: 500,
            tolerance: 0.002,
            allow_rotation: true,
            high_precision: true,
            output_dir: String::new(),
            log: Vec::new(),
            summary: String::new(),
            results: Vec::new(),
            progress: 0.0,
        }
    }

    pub fn work_dir(&self) -> String {
        if self.output_dir.trim().is_empty() { STACK_WORKDIR.to_string() } else { self.output_dir.trim().to_string() }
    }

    /// `RegistrationDialog::onLoadSequence`: the FITS files of the folder in natural order.
    pub fn scan(&mut self) {
        let mut names: Vec<String> = std::fs::read_dir(&self.folder)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().is_file())
                    .filter_map(|e| e.file_name().to_str().map(str::to_string))
                    .filter(|n| {
                        let l = n.to_ascii_lowercase();
                        !n.starts_with('.') && (l.ends_with(".fit") || l.ends_with(".fits") || l.ends_with(".fts"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        names.sort_by(|a, b| astrot_seq::convert::natural_cmp(a, b));
        self.files = names;
        self.reference = None;
        self.selected_row = None;
        self.results.clear();
    }

    /// `onAutoFindReference`: the frame with the most stars of the last run, the first one before.
    pub fn auto_reference(&mut self) {
        let best = self.results.iter().enumerate().filter_map(|(i, r)| r.map(|r| (i, r.2))).max_by_key(|(_, stars)| *stars).map(|(i, _)| i);
        self.reference = best.or(if self.files.is_empty() { None } else { Some(0) });
    }

    pub fn script(&self) -> Vec<String> {
        let wd = self.work_dir();
        let mut lines =
            vec![format!("cd {}", q(&self.folder)), format!("link {STACK_SEQ} {}", q(&format!("-out={wd}"))), format!("cd {}", q(&wd))];
        if let Some(r) = self.reference {
            lines.push(format!("setref {STACK_SEQ}_ {}", r + 1));
        }
        // The detection threshold of the dialog counts sigmas of the background; the star finder
        // of the engine multiplies its own by five.
        lines.push(format!("setfindstar -sigma={}", self.sigma / 5.0));
        let transf = if self.allow_rotation { "similarity" } else { "shift" };
        lines.push(format!(
            "register {STACK_SEQ}_ -transf={transf} -minpairs={} -maxstars={} -interp={}",
            self.min_stars.clamp(4, 500),
            self.max_stars.clamp(100, 2000),
            if self.high_precision { "lanczos4" } else { "linear" }
        ));
        lines.push(format!("cd {}", q(&self.folder)));
        lines
    }

    /// The table after a run: the translation and the star count of every frame.
    pub fn read_results(&mut self) {
        self.results = vec![None; self.files.len()];
        let path = std::path::Path::new(&self.folder).join(self.work_dir()).join(format!("{STACK_SEQ}_.seq"));
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let Ok(seq) = astrot_seq::seqfile::Sequence::parse(&text, std::path::PathBuf::from(&self.folder)) else { return };
        let layer = seq.registration_layer().unwrap_or(0);
        let Some(Some(regs)) = seq.regparam.get(layer) else { return };
        for (i, r) in regs.iter().enumerate().take(self.files.len()) {
            let (dx, dy) = r.translation();
            if r.number_of_stars > 0 {
                self.results[i] = Some((dx, dy, r.number_of_stars));
            }
        }
    }
}

fn axis_label(v: f64) -> String {
    format!("{v:.2}")
}

/// TStar `SimplePlotWidget` port for the Analysis tab: dark plot area with (60,60,60) grid lines,
/// a (0,120,215) polyline, white radius-2 dots, red radius-4 dots on selected images. Clicking a
/// dot (nearest within 100 px, TStar's pick radius) mirrors `pointSelected` into the images-table
/// row selection.
fn draw_series_plot(ui: &mut egui::Ui, series: &[(f64, f64)], selected: &[bool], table_sel: &mut Option<usize>) {
    let bg = Color32::from_rgb(30, 30, 30);
    let gridc = Color32::from_rgb(60, 60, 60);
    let linec = Color32::from_rgb(0, 120, 215);
    let pointc = Color32::WHITE;
    let selc = Color32::from_rgb(255, 0, 0);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 240.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_rgb(40, 40, 40));
    let (left, bottom, top, right) = (48.0, 26.0, 18.0, 8.0);
    let plot =
        egui::Rect::from_min_max(egui::pos2(rect.min.x + left, rect.min.y + top), egui::pos2(rect.max.x - right, rect.max.y - bottom));
    painter.rect_filled(plot, 0.0, bg);
    let n = series.len().max(1) as f64;
    let (mut ymin, mut ymax) = (f64::INFINITY, f64::NEG_INFINITY);
    for &(_, y) in series {
        ymin = ymin.min(y);
        ymax = ymax.max(y);
    }
    if !ymin.is_finite() {
        (ymin, ymax) = (0.0, 1.0);
    }
    if (ymax - ymin).abs() < 1e-12 {
        ymin -= 0.5;
        ymax += 0.5;
    }
    let to_screen = |x: f64, y: f64| {
        egui::pos2(
            plot.min.x + ((x - 1.0) / (n - 1.0).max(1.0)) as f32 * plot.width(),
            plot.max.y - ((y - ymin) / (ymax - ymin)) as f32 * plot.height(),
        )
    };
    for g in 0..=4 {
        let y = plot.min.y + plot.height() * g as f32 / 4.0;
        painter.line_segment([egui::pos2(plot.min.x, y), egui::pos2(plot.max.x, y)], egui::Stroke::new(1.0, gridc));
        let val = ymax - (ymax - ymin) * g as f64 / 4.0;
        painter.text(
            egui::pos2(plot.min.x - 4.0, y),
            egui::Align2::RIGHT_CENTER,
            axis_label(val),
            egui::FontId::monospace(10.0),
            Color32::from_rgb(200, 200, 200),
        );
    }
    for g in 1..4 {
        let x = plot.min.x + plot.width() * g as f32 / 4.0;
        painter.line_segment([egui::pos2(x, plot.min.y), egui::pos2(x, plot.max.y)], egui::Stroke::new(1.0, gridc));
    }
    painter.text(
        egui::pos2(rect.center().x, rect.min.y + 2.0),
        egui::Align2::CENTER_TOP,
        crate::l10n::t("Quality plot"),
        egui::FontId::proportional(11.0),
        Color32::from_rgb(200, 200, 200),
    );
    painter.text(
        egui::pos2(rect.center().x, rect.max.y - 2.0),
        egui::Align2::CENTER_BOTTOM,
        crate::l10n::t("Frame #"),
        egui::FontId::proportional(11.0),
        Color32::from_rgb(200, 200, 200),
    );
    let pts: Vec<egui::Pos2> = crate::parx::map_collect(series, |&(x, y)| to_screen(x, y));
    if pts.len() > 1 {
        painter.add(egui::Shape::line(pts.clone(), egui::Stroke::new(2.0, linec)));
    }
    let mut nearest: Option<(usize, f32)> = None;
    if let Some(hover) = response.hover_pos() {
        for (i, p) in pts.iter().enumerate() {
            let d = hover.distance(*p);
            if d <= 100.0 && nearest.map(|(_, bd)| d < bd).unwrap_or(true) {
                nearest = Some((i, d));
            }
        }
    }
    for (i, p) in pts.iter().enumerate() {
        let sel = selected.get(i).copied().unwrap_or(false);
        let hover = nearest.map(|(h, _)| h == i).unwrap_or(false);
        let (c, r) = if sel {
            (selc, 4.0)
        } else if hover {
            (pointc, 4.0)
        } else {
            (pointc, 2.0)
        };
        painter.circle_filled(*p, r, c);
    }
    if response.clicked() {
        if let Some((i, _)) = nearest {
            *table_sel = Some(i);
        }
    }
}

/// Analysis tab of the Stacking window (TStar `StackingDialog::setupPlotTab` + `updatePlot`):
/// metric combo above, the quality plot below, or the "No quality data available" text when the
/// sequence has no registration data yet.
/// Comet page of the Stacking window: the two positions of the object that give its velocity.
/// The registration compensates the motion on the star alignment, and the resulting shifts go
/// into the same `stack` line as every other setting.
impl AstroTApp {
    /// The frame of the Comet tab as a texture: the stretched frame kept until the file changes,
    /// with the size of the frame in pixels.
    fn comet_preview(&mut self, ui: &mut egui::Ui, id: u64, path: &str) -> Option<(egui::TextureId, [usize; 2], [usize; 2])> {
        let slot = id ^ (1u64 << 58);
        let dims_id = egui::Id::unique(("comet.dims", id));
        if self.aux_textures.get(&slot).is_none_or(|t| t.key != path) {
            let image = astrot_io::load(path).ok();
            let dims = image.as_ref().map_or([0, 0], |i| [i.width(), i.height()]);
            let options = astrot_stretch::display::DisplayOptions { max_width: 1024, max_height: 1024, ..Default::default() };
            self.store_aux_texture_with(ui, slot, path.to_string(), image.as_ref(), &options);
            ui.data_mut(|d| d.insert_temp(dims_id, dims));
        }
        let tex = self.aux_textures.get(&slot)?;
        let full = ui.data(|d| d.get_temp::<[usize; 2]>(dims_id))?;
        (full[0] > 0 && full[1] > 0).then_some((tex.tex.id(), tex.image_size, full))
    }

    /// Comet page of the Stacking window (`StackingDialog` comet tab): "Pick First" and
    /// "Pick Last" then a click on the comet centre in the frame shown, the status line and
    /// "Compute Comet Shifts". The two positions go to `register_comet` of the engine, whose
    /// shifts are applied on the star alignment at the stack.
    fn comet_tab_ui(&mut self, ui: &mut egui::Ui, f: &mut StackingForm, id: u64) {
        let t = PALETTE;
        group(ui, crate::l10n::t("Comet Alignment"), |ui| {
            ui.label(
                "1. Choose the first frame, click 'Pick First', then click the comet centre.\n2. Choose the last frame, click 'Pick Last', then click the comet centre.\n3. Click 'Compute Comet Shifts' to interpolate the motion of the comet.",
            );
            let frames = f.files.len().max(1);
            f.comet_view = f.comet_view.clamp(1, frames);
            ui.horizontal(|ui| {
                ui.label(crate::l10n::t("Frame:"));
                ui.add(egui::DragValue::new(&mut f.comet_view).range(1..=frames).speed(1.0).fixed_decimals(0));
                if ui.selectable_label(f.comet_pick == Some(0), crate::l10n::t("Pick First")).clicked() {
                    f.comet_pick = Some(0);
                }
                if ui.selectable_label(f.comet_pick == Some(1), crate::l10n::t("Pick Last")).clicked() {
                    f.comet_pick = Some(1);
                }
            });
            let status = match f.comet_set {
                [false, false] => "Status: No comet positions set.".to_string(),
                [true, false] => format!("Status: First position set (frame {}).", f.comet_a.frame),
                [false, true] => format!("Status: Last position set (frame {}).", f.comet_b.frame),
                [true, true] => format!("Status: First (frame {}) and Last (frame {}) positions set.", f.comet_a.frame, f.comet_b.frame),
            };
            ui.label(RichText::new(status).color(t.status_text));
            if let Some(name) = f.files.get(f.comet_view - 1).map(|x| x.0.clone()) {
                let path = abs_from(&f.folder, &name);
                if let Some((tex, shown, full)) = self.comet_preview(ui, id, &path) {
                    let room = egui::vec2(ui.available_width(), 300.0);
                    let s = (room.x / shown[0] as f32).min(room.y / shown[1] as f32).min(1.0);
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(shown[0] as f32, shown[1] as f32) * s, egui::Sense::click());
                    ui.painter().image(tex, rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
                    let to_screen = |p: &CometPick| {
                        egui::pos2(
                            rect.left() + (p.x as f32 / full[0] as f32) * rect.width(),
                            rect.top() + ((full[1] as f32 - p.y as f32) / full[1] as f32) * rect.height(),
                        )
                    };
                    for (k, pick) in [&f.comet_a, &f.comet_b].into_iter().enumerate() {
                        if f.comet_set[k] && pick.frame == f.comet_view {
                            ui.painter().circle_stroke(to_screen(pick), 8.0, egui::Stroke::new(2.0, Color32::YELLOW));
                        }
                    }
                    if resp.hovered() && f.comet_pick.is_some() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                    }
                    if resp.clicked()
                        && let (Some(k), Some(pos)) = (f.comet_pick, resp.interact_pointer_pos())
                    {
                        let x = ((pos.x - rect.left()) / rect.width() * full[0] as f32) as f64;
                        let y = full[1] as f64 - ((pos.y - rect.top()) / rect.height() * full[1] as f32) as f64;
                        let pick = CometPick { frame: f.comet_view, x, y };
                        if k == 0 {
                            f.comet_a = pick;
                        } else {
                            f.comet_b = pick;
                        }
                        f.comet_set[k] = true;
                        f.comet_pick = None;
                    }
                }
            } else {
                ui.label(RichText::new(crate::l10n::t("Load a folder of frames in the Images tab first.")).color(t.status_text));
            }
            if ui.button(crate::l10n::t("Compute Comet Shifts")).clicked() {
                if f.comet_set != [true, true] || f.comet_a.frame == f.comet_b.frame {
                    self.session
                        .log(LogLevel::Warning, "Comet: set the first and the last position on two different frames first.".to_string());
                } else {
                    let df = (f.comet_b.frame as f64) - (f.comet_a.frame as f64);
                    f.comet_enabled = true;
                    f.log.push(format!(
                        "Comet shifts ready: dx {:.3} px/frame, dy {:.3} px/frame; they are applied on the star alignment at the stack.",
                        (f.comet_b.x - f.comet_a.x) / df,
                        (f.comet_b.y - f.comet_a.y) / df
                    ));
                }
            }
            ui.checkbox(&mut f.comet_enabled, crate::l10n::t("Align on the comet"));
        });
    }
}

fn analysis_tab(ui: &mut egui::Ui, f: &mut StackingForm, id: u64) {
    if !matches!(&f.plot, Some((m, c, _)) if *m == f.plot_metric && *c == f.run_counter) {
        let series = plot_series(&f.folder, f.plot_metric);
        f.plot = Some((f.plot_metric, f.run_counter, series));
    }
    group(ui, crate::l10n::t("Analysis"), |ui| {
        ui.horizontal(|ui| {
            ui.label(crate::l10n::t("Metric:"));
            egui::ComboBox::from_id_salt(("stack_metric", id))
                .selected_text(crate::l10n::t(STACK_METRICS[f.plot_metric]))
                .width(160.0)
                .show_ui(ui, |ui| {
                    for (i, name) in STACK_METRICS.iter().enumerate() {
                        ui.selectable_value(&mut f.plot_metric, i, crate::l10n::t(name));
                    }
                });
        });
        match &f.plot {
            Some((_, _, Some(series))) if !series.is_empty() => {
                let metric = STACK_METRICS[f.plot_metric];
                ui.label(format!("{metric} vs Frame"));
                let selected: Vec<bool> = crate::parx::map_collect(&f.files[..], |x| x.1);
                draw_series_plot(ui, series, &selected, &mut f.table_sel);
            }
            _ => {
                ui.label(crate::l10n::t("No quality data available"));
            }
        }
    });
}

fn group(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let t = PALETTE;
    egui::Frame::NONE.stroke(egui::Stroke::new(1.0, t.sub_border)).corner_radius(3.0).inner_margin(egui::Margin::symmetric(8, 6)).show(
        ui,
        |ui| {
            ui.label(RichText::new(crate::l10n::t(title)).strong().color(t.text));
            ui.add_space(2.0);
            add(ui);
        },
    );
}

fn combo(ui: &mut egui::Ui, id: (&str, u64), label: &str, items: &[&str], sel: &mut usize, enabled_upto: usize) {
    ui.horizontal(|ui| {
        ui.label(crate::l10n::t(&format!("{label}:")));
        egui::ComboBox::from_id_salt(id).selected_text(crate::l10n::t(items.get(*sel).copied().unwrap_or(""))).width(180.0).show_ui(
            ui,
            |ui| {
                for (i, it) in items.iter().enumerate() {
                    ui.add_enabled_ui(i < enabled_upto, |ui| {
                        ui.selectable_value(sel, i, crate::l10n::t(it));
                    });
                }
            },
        );
    });
}

pub(crate) fn run_lines(app: &mut AstroTApp, lines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for l in lines {
        match app.session.exec_line(None, l) {
            Ok((_, o)) => out.extend(o.messages),
            Err(e) => {
                out.push(format!("error: {e}"));
                break;
            }
        }
    }
    out
}

impl AstroTApp {
    pub(crate) fn stacking_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::Stacking(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let mut start = false;
        let mut open_result = false;
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.horizontal(|ui| {
                for (i, name) in ["Images", "Analysis", "Comet"].iter().enumerate() {
                    if ui.selectable_label(f.tab == i, crate::l10n::t(name)).clicked() {
                        f.tab = i;
                    }
                }
            });
            if f.tab == 1 {
                analysis_tab(ui, &mut f, id);
            }
            if f.tab == 2 {
                self.comet_tab_ui(ui, &mut f, id);
            }
            if f.tab == 0 {
                group(ui, crate::l10n::t("Image Sequence"), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Folder:"));
                        ui.add(egui::TextEdit::singleline(&mut f.folder).desired_width(ui.available_width() - 110.0));
                        if ui.button(crate::l10n::t("Load Folder...")).clicked() {
                            f.scan();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(crate::l10n::t("Select All")).clicked() {
                            f.files.iter_mut().for_each(|x| x.1 = true);
                        }
                        if ui.button(crate::l10n::t("Deselect All")).clicked() {
                            f.files.iter_mut().for_each(|x| x.1 = false);
                        }
                    });
                    egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt(("stack_files", id)).max_height(260.0).auto_shrink([false, false]).show(
                            ui,
                            |ui| {
                                let mut set_ref = None;
                                for (i, (name, sel)) in f.files.iter_mut().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.checkbox(sel, "");
                                        let is_ref = f.reference == Some(i);
                                        let mut label = if is_ref { format!("{name}  (reference)") } else { name.clone() };
                                        if f.table_sel == Some(i) {
                                            label = format!("» {label}");
                                        }
                                        if ui
                                            .selectable_label(is_ref, RichText::new(label).color(t.console_text))
                                            .on_hover_text(crate::l10n::t("click to set the reference image"))
                                            .clicked()
                                        {
                                            set_ref = Some(i);
                                        }
                                    });
                                }
                                if let Some(i) = set_ref {
                                    f.reference = Some(i);
                                }
                            },
                        );
                    });
                    combo(ui, ("stack_filter", id), "Filter", FILTERS, &mut f.filter, 2);
                    let n_sel = f.files.iter().filter(|x| x.1).count();
                    ui.label(if f.files.is_empty() {
                        crate::l10n::t("No sequence loaded").to_string()
                    } else {
                        format!("{} images, {} selected", f.files.len(), n_sel)
                    });
                });
            }
            let ui = &mut cols[1];
            if f.tab == 0 {
                group(ui, crate::l10n::t("Stacking Parameters"), |ui| {
                    combo(ui, ("stack_method", id), "Method", METHODS, &mut f.method, METHODS.len());
                    ui.add_enabled_ui(f.method == 0, |ui| {
                        combo(ui, ("stack_rej", id), "Rejection", REJECTIONS, &mut f.rejection, REJECTIONS.len());
                        f.sync_rejection_values();
                        let (low, high, max) = f.rejection_rows();
                        let speed = if max <= 1.0 { 0.01 } else { 0.1 };
                        ui.add_enabled_ui(f.rejection != 0, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(crate::l10n::t(low));
                                ui.add(egui::DragValue::new(&mut f.sig_low).range(0.0..=max).speed(speed).fixed_decimals(2));
                                ui.label(crate::l10n::t(high));
                                ui.add(egui::DragValue::new(&mut f.sig_high).range(0.0..=max).speed(speed).fixed_decimals(2));
                            });
                        });
                    });
                    ui.add_enabled_ui(f.method <= 1, |ui| combo(ui, ("stack_norm", id), "Normalization", NORMS, &mut f.norm, NORMS.len()));
                    ui.add_enabled_ui(f.method == 0, |ui| {
                        combo(ui, ("stack_weight", id), "Weighting", WEIGHTS, &mut f.weighting, WEIGHTS.len())
                    });
                    ui.checkbox(&mut f.force32, crate::l10n::t("32-bit output"));
                    ui.checkbox(&mut f.output_norm, crate::l10n::t("Normalize output to [0,1]"));
                    ui.checkbox(&mut f.equalize_rgb, crate::l10n::t("Equalize RGB channels"));
                    ui.checkbox(&mut f.maximize, crate::l10n::t("Maximize framing"));
                    ui.checkbox(&mut f.rejmaps, crate::l10n::t("Create rejection maps"));
                    ui.checkbox(&mut f.fastnorm, crate::l10n::t("Fast normalization"));
                    ui.add_enabled_ui(f.method == 0, |ui| {
                        ui.checkbox(&mut f.overlap_norm, crate::l10n::t("Normalize on overlaps"));
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut f.feather_enabled, crate::l10n::t("Feather blending:"));
                            ui.add_enabled(
                                f.feather_enabled,
                                egui::DragValue::new(&mut f.feather).range(1..=2000).speed(1.0).fixed_decimals(0),
                            );
                        });
                    });
                    ui.checkbox(&mut f.drizzle, crate::l10n::t("Enable Drizzle")).on_hover_text(crate::l10n::t(
                        "registers the sequence with -drizzle at the scale below and integrates the weight maps",
                    ));
                    ui.add_enabled_ui(f.drizzle, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(crate::l10n::t("Scale:"));
                            ui.add(egui::DragValue::new(&mut f.drizzle_scale).range(0.1..=3.0).speed(0.1).fixed_decimals(2))
                                .on_hover_text(crate::l10n::t("output scale of the drizzle (register -scale=)"));
                            ui.label(crate::l10n::t("Pixfrac:"));
                            ui.add(egui::DragValue::new(&mut f.drizzle_pixfrac).range(0.1..=10.0).speed(0.05).fixed_decimals(2))
                                .on_hover_text(crate::l10n::t(
                                    "fraction of the input pixel that reaches the output grid (register -pixfrac=)",
                                ));
                            egui::ComboBox::from_id_salt(("stack_drizzle_kernel", id))
                                .selected_text(crate::l10n::t(DRIZZLE_KERNELS[f.drizzle_kernel.min(DRIZZLE_KERNELS.len() - 1)]))
                                .width(100.0)
                                .show_ui(ui, |ui| {
                                    for (i, name) in DRIZZLE_KERNELS.iter().enumerate() {
                                        ui.selectable_value(&mut f.drizzle_kernel, i, crate::l10n::t(name));
                                    }
                                });
                        });
                    });
                    ui.checkbox(&mut f.upscale, crate::l10n::t("Upscale 2x at stacking"))
                        .on_hover_text(crate::l10n::t("stack -upscale: doubles the integrated frame without a drizzle kernel"));
                    ui.checkbox(&mut f.debayer, crate::l10n::t("Debayer (CFA Images)"));
                    ui.checkbox(&mut f.fix_banding, crate::l10n::t("Fix banding"));
                    ui.checkbox(&mut f.fix_bad_lines, crate::l10n::t("Fix bad lines"));
                });
                group(ui, crate::l10n::t("Quality Filters"), |ui| {
                    ui.checkbox(&mut f.q_enabled, crate::l10n::t("Drop frames outside the bounds"));
                    ui.add_enabled_ui(f.q_enabled, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(crate::l10n::t("FWHM max:"));
                            ui.add(egui::DragValue::new(&mut f.q_fwhm).range(0.0..=50.0).speed(0.05).fixed_decimals(2))
                                .on_hover_text(crate::l10n::t("0 leaves the bound off"));
                            ui.label(crate::l10n::t("Roundness min:"));
                            ui.add(egui::DragValue::new(&mut f.q_round).range(0.0..=1.0).speed(0.01).fixed_decimals(2));
                        });
                        ui.horizontal(|ui| {
                            ui.label(crate::l10n::t("Background max:"));
                            ui.add(egui::DragValue::new(&mut f.q_bkg).range(0.0..=1.0).speed(0.005).fixed_decimals(3));
                            ui.label(crate::l10n::t("Stars min:"));
                            ui.add(egui::DragValue::new(&mut f.q_nbstars).range(0..=5000).speed(1.0).fixed_decimals(0));
                        });
                    });
                });
                group(ui, crate::l10n::t("Output"), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Save to:"));
                        ui.add(egui::TextEdit::singleline(&mut f.output).desired_width(f32::INFINITY));
                    });
                });
            }
        });
        // The log takes what the rows above leave, so the buttons sit on the bottom edge.
        let log_h = (ui.available_height() - 84.0).max(60.0);
        group(ui, crate::l10n::t("Progress"), |ui| {
            egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("stack_log", id))
                    .max_height(log_h)
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for l in &f.log {
                            ui.label(RichText::new(crate::l10n::t(l)).monospace().size(11.0).color(if l.starts_with("error") {
                                t.log_error
                            } else {
                                t.console_text
                            }));
                        }
                    });
            });
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let r = ui.add(
                    egui::Button::new(RichText::new(crate::l10n::t("Start Stacking")).color(Color32::WHITE))
                        .fill(t.highlight)
                        .min_size(egui::vec2(120.0, 0.0)),
                );
                self.note_rect(&format!("window.{id}.start"), r.rect);
                if r.clicked() {
                    start = true;
                }
                if f.done && ui.button(crate::l10n::t("Open Result")).clicked() {
                    open_result = true;
                }
                if ui.button(crate::l10n::t("Cancel")).clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            });
        });
        if start {
            clear_previous_links(&std::path::Path::new(&f.folder).join(STACK_WORKDIR));
            f.run_counter += 1;
            f.plot = None;
            let lines = f.script();
            f.log = crate::parx::map_collect(&lines[..], |l| format!("> {l}"));
            if let Some(w) = self.state.window_mut(id) {
                w.kind = WindowKind::Stacking(f.clone());
            }
            self.run_lines_then(id, lines, move |app, out| {
                let Some(w) = app.state.window_mut(id) else { return };
                let WindowKind::Stacking(f) = &mut w.kind else { return };
                f.done = !out.iter().any(|l| l.starts_with("error"));
                f.log.extend(out);
                if f.done {
                    let path = f.output_path();
                    app.pending.push(Pending::OpenPath(path));
                }
            });
            if let Some(WindowKind::Stacking(now)) = self.state.window(id).map(|w| w.kind.clone()) {
                f = now;
            }
        }
        if open_result {
            let path = f.output_path();
            self.pending.push(Pending::OpenPath(path));
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Stacking(f);
        }
    }

    pub(crate) fn preprocessing_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::Preprocessing(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let mut start = false;
        let mut pick: Option<String> = None;
        // The frames chosen for a master arrive one by one: once the file browser is gone they
        // are all here, and the master is stacked from them.
        let browsing = self.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Browser { .. }));
        if !f.sources.is_empty() && !browsing {
            let sources = std::mem::take(&mut f.sources);
            if self.background_jobs {
                match self.plan_master(&sources) {
                    Ok(plan) => {
                        f.log.extend(plan.head.clone());
                        if let Some(w) = self.state.window_mut(id) {
                            w.kind = WindowKind::Preprocessing(f.clone());
                        }
                        let lines = plan.lines.clone();
                        self.run_lines_then(id, lines, move |app, out| {
                            let Some(WindowKind::Preprocessing(mut now)) = app.state.window(id).map(|w| w.kind.clone()) else { return };
                            let tail = app.finish_master(&mut now, plan, out);
                            now.log.extend(tail);
                            if let Some(w) = app.state.window_mut(id) {
                                w.kind = WindowKind::Preprocessing(now);
                            }
                        });
                    }
                    Err(msg) => f.log.extend(msg),
                }
            } else {
                let lines = self.build_master(&mut f, &sources);
                f.log.extend(lines);
            }
        }
        group(ui, crate::l10n::t("Master Calibration Frames"), |ui| {
            ui.columns(4, |cols| {
                for (i, (label, kind)) in [("Bias:", "bias"), ("Dark:", "dark"), ("Flat:", "flat")].into_iter().enumerate() {
                    let ui = &mut cols[i];
                    ui.label(label);
                    let value = match i {
                        0 => &mut f.bias,
                        1 => &mut f.dark,
                        _ => &mut f.flat,
                    };
                    ui.add(egui::TextEdit::singleline(value).desired_width(ui.available_width()).hint_text(crate::l10n::t("Select or create...")));
                    ui.horizontal(|ui| {
                        if ui.button("...").on_hover_text(crate::l10n::t("Choose an existing master")).clicked() {
                            pick = Some(format!("prep_{kind}"));
                        }
                        if ui
                            .button(crate::l10n::t("Create"))
                            .on_hover_text(crate::l10n::t("Stack the frames you choose into a master (rejection 3 3, as the stacking tool)"))
                            .clicked()
                        {
                            pick = Some(format!("prep_{kind}_files"));
                        }
                    });
                }
                let ui = &mut cols[3];
                ui.label(crate::l10n::t("Dark for Flat:"));
                ui.add(egui::TextEdit::singleline(&mut f.darkflat).desired_width(ui.available_width()).hint_text(crate::l10n::t("(Optional)"))).on_hover_text(
                    crate::l10n::t("master dark matched to the flat: the flat is calibrated with it first (Pipeline calibrate_single -dark=, output df_<flat>.fit)"),
                );
                ui.horizontal(|ui| {
                    if ui.button("...").clicked() {
                        pick = Some("prep_darkflat".into());
                    }
                });
            });
        });
        group(ui, crate::l10n::t("Calibration Options"), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut f.use_bias, crate::l10n::t("Use Bias calibration"));
                ui.checkbox(&mut f.use_dark, crate::l10n::t("Use Dark calibration"));
                ui.checkbox(&mut f.use_flat, crate::l10n::t("Use Flat calibration"));
                ui.checkbox(&mut f.dark_optim, crate::l10n::t("Optimize dark scaling"));
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut f.fix_banding, crate::l10n::t("Fix banding")).on_hover_text(crate::l10n::t(
                    "repairs the horizontal CMOS readout banding before/after dark subtraction (calibrate -fixbanding)",
                ));
                ui.checkbox(&mut f.bad_lines, crate::l10n::t("Fix bad lines")).on_hover_text(crate::l10n::t(
                    "interpolates defective rows and columns from the good neighbours (calibrate -bad_lines)",
                ));
                ui.checkbox(&mut f.fix_xtrans, crate::l10n::t("Fix X-Trans"))
                    .on_hover_text(crate::l10n::t("corrects the auto-focus pixels of the Fuji X-Trans masters (calibrate -fix_xtrans)"));
            });
            ui.horizontal(|ui| {
                ui.label(crate::l10n::t("Bias value:"));
                ui.add(egui::DragValue::new(&mut f.bias_value).range(0..=65535))
                    .on_hover_text(crate::l10n::t("synthetic offset in ADU (0: use the master bias)"));
                ui.label(crate::l10n::t("Pedestal:"));
                ui.add(egui::DragValue::new(&mut f.pedestal).range(0.0..=10000.0).speed(1.0)).on_hover_text(crate::l10n::t(
                    "ADU added after the dark subtraction (Pipeline pedestal through a negative bias level)",
                ));
                ui.label(crate::l10n::t("Prefix:"));
                ui.add(egui::TextEdit::singleline(&mut f.prefix).desired_width(60.0));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut f.debayer, crate::l10n::t("Debayer:")).on_hover_text(crate::l10n::t(
                    "demosaic the calibrated frames with the debayer preferences (Pipeline calibrate -debayer)",
                ));
                ui.add_enabled_ui(f.debayer, |ui| {
                    egui::ComboBox::from_id_salt(("prep_pattern", id))
                        .selected_text(DEBAYER_PATTERNS[f.bayer_pattern.min(7)])
                        .width(100.0)
                        .show_ui(ui, |ui| {
                            for (i, name) in DEBAYER_PATTERNS.iter().enumerate() {
                                ui.selectable_value(&mut f.bayer_pattern, i, crate::l10n::t(name));
                            }
                        });
                    egui::ComboBox::from_id_salt(("prep_algo", id))
                        .selected_text(crate::l10n::t(DEBAYER_ALGOS[f.debayer_algo.min(2)]))
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            for (i, name) in DEBAYER_ALGOS.iter().enumerate() {
                                ui.selectable_value(&mut f.debayer_algo, i, crate::l10n::t(name));
                            }
                        });
                });
                ui.checkbox(&mut f.cfa_equalize, crate::l10n::t("Equalize CFA"));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut f.cosmetic, crate::l10n::t("Cosmetic correction:"));
                ui.label(crate::l10n::t("From Master Dark"));
                ui.label(crate::l10n::t("Hot sigma:"));
                ui.add(egui::DragValue::new(&mut f.hot_sigma).range(0.0..=10.0).speed(0.1));
                ui.label(crate::l10n::t("Cold sigma:"));
                ui.add(egui::DragValue::new(&mut f.cold_sigma).range(0.0..=10.0).speed(0.1))
                    .on_hover_text(crate::l10n::t("0 disables cold pixel detection"));
            });
        });
        group(ui, crate::l10n::t("Light Frames to Calibrate"), |ui| {
            let selected_id = egui::Id::unique(("prep.light", id));
            let mut selected: Option<usize> = ui.data(|d| d.get_temp(selected_id)).flatten();
            ui.horizontal(|ui| {
                if ui.button(crate::l10n::t("Add Files...")).clicked() {
                    pick = Some("prep_lights_files".into());
                }
                if ui.button(crate::l10n::t("Remove")).clicked()
                    && let Some(i) = selected.take().filter(|i| *i < f.lights.len())
                {
                    f.lights.remove(i);
                }
                if ui.button(crate::l10n::t("Clear All")).clicked() {
                    f.lights.clear();
                    selected = None;
                }
                ui.label(RichText::new(crate::l10n::t_dyn(&format!("{} files", f.lights.len()))).color(t.status_text));
            });
            egui::Frame::NONE.fill(t.base).inner_margin(2.0).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt(("prep_lights", id)).max_height(86.0).auto_shrink([false, false]).show(ui, |ui| {
                    if f.lights.is_empty() {
                        ui.label(RichText::new(crate::l10n::t("(the frames of the folder)")).color(t.status_text).italics());
                    }
                    for (i, path) in f.lights.clone().iter().enumerate() {
                        let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        if ui.selectable_label(selected == Some(i), name).on_hover_text(path).clicked() {
                            selected = Some(i);
                        }
                    }
                });
            });
            ui.data_mut(|d| d.insert_temp(selected_id, selected));
            ui.horizontal(|ui| {
                ui.label(crate::l10n::t("Folder:"));
                ui.add(egui::TextEdit::singleline(&mut f.lights_folder).desired_width(ui.available_width() - 40.0));
                if ui.button("...").clicked() {
                    pick = Some("prep_lights_dir".into());
                }
            });
            ui.horizontal(|ui| {
                ui.label(crate::l10n::t("Output directory:"));
                ui.add(
                    egui::TextEdit::singleline(&mut f.output_dir)
                        .desired_width(ui.available_width() - 40.0)
                        .hint_text(format!("(Same as input)/{STACK_WORKDIR}")),
                );
                if ui.button("...").clicked() {
                    pick = Some("prep_output_dir".into());
                }
            });
        });
        // The log takes what the rows above leave, so the buttons sit on the bottom edge.
        let log_h = (ui.available_height() - 84.0).max(60.0);
        group(ui, crate::l10n::t("Progress"), |ui| {
            egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("prep_log", id))
                    .max_height(log_h)
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for l in &f.log {
                            ui.label(RichText::new(crate::l10n::t(l)).monospace().size(11.0).color(if l.starts_with("error") {
                                t.log_error
                            } else {
                                t.console_text
                            }));
                        }
                    });
            });
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let r = ui.add(
                    egui::Button::new(RichText::new(crate::l10n::t("Start Calibration")).color(Color32::WHITE))
                        .fill(t.highlight)
                        .min_size(egui::vec2(120.0, 0.0)),
                );
                self.note_rect(&format!("window.{id}.start"), r.rect);
                if r.clicked() {
                    start = true;
                }
                if ui.button(crate::l10n::t("Cancel")).clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            });
        });
        if let Some(key) = pick {
            self.pending.push(Pending::PickToolFile { window: id, key });
        }
        if start {
            match f.script_error() {
                Some(err) => {
                    f.log = vec![format!("error: {err}")];
                }
                None => {
                    // The frames picked one by one are gathered into a folder of their own, next to
                    // the first of them; the folder of the window is then not read.
                    let mut run = f.clone();
                    if let Some(first) = f.lights.first() {
                        let parent = std::path::Path::new(first).parent().map(std::path::Path::to_path_buf).unwrap_or_default();
                        let stage = parent.join("astrot_lights_selection");
                        let _ = std::fs::remove_dir_all(&stage);
                        let copied = std::fs::create_dir_all(&stage).is_ok()
                            && f.lights
                                .iter()
                                .all(|p| std::path::Path::new(p).file_name().is_some_and(|n| std::fs::copy(p, stage.join(n)).is_ok()));
                        if !copied {
                            f.log = vec!["error: the selected light frames could not be gathered".into()];
                            if let Some(w) = self.state.window_mut(id) {
                                w.kind = WindowKind::Preprocessing(f);
                            }
                            return;
                        }
                        run.lights_folder = stage.display().to_string();
                        if run.output_dir.trim().is_empty() {
                            run.output_dir = parent.join(STACK_WORKDIR).display().to_string();
                        }
                    }
                    clear_previous_links(std::path::Path::new(&run.work_dir()));
                    let lines = run.script();
                    f.log = crate::parx::map_collect(&lines[..], |l| format!("> {l}"));
                    if let Some(w) = self.state.window_mut(id) {
                        w.kind = WindowKind::Preprocessing(f.clone());
                    }
                    self.run_lines_then(id, lines, move |app, out| {
                        if let Some(w) = app.state.window_mut(id)
                            && let WindowKind::Preprocessing(f) = &mut w.kind
                        {
                            f.log.extend(out);
                        }
                    });
                    if let Some(WindowKind::Preprocessing(now)) = self.state.window(id).map(|w| w.kind.clone()) {
                        f = now;
                    }
                }
            }
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Preprocessing(f);
        }
    }
}

/// A master to build: its folders, the lines that stack it and the first lines of its log.
struct MasterPlan {
    kind: String,
    stage: std::path::PathBuf,
    master: std::path::PathBuf,
    back: String,
    lines: Vec<String>,
    head: Vec<String>,
}

impl AstroTApp {
    /// `PreprocessingDialog` "Create": the frames picked for a master are copied to a folder of
    /// their own, linked as a sequence and stacked with the rejection of the stacking tool
    /// (`rej 3 3`, no normalisation for bias and dark, multiplicative for the flat). The master is
    /// written next to the first frame and its name is put in the matching field.
    fn build_master(&mut self, f: &mut PrepForm, sources: &[(String, String)]) -> Vec<String> {
        match self.plan_master(sources) {
            Ok(plan) => {
                let mut out = plan.head.clone();
                let ran = run_lines(self, &plan.lines);
                out.extend(self.finish_master(f, plan, ran));
                out
            }
            Err(out) => out,
        }
    }

    /// The working folder of a master, with its frames, and the lines that stack them.
    fn plan_master(&mut self, sources: &[(String, String)]) -> Result<MasterPlan, Vec<String>> {
        let Some((kind, first)) = sources.first().cloned() else { return Err(Vec::new()) };
        let files: Vec<&String> = sources.iter().filter(|(k, _)| *k == kind).map(|(_, p)| p).collect();
        if files.len() < 3 {
            return Err(vec![format!("error: choose at least three {kind} frames to build a master")]);
        }
        let parent = std::path::Path::new(&first).parent().map(std::path::Path::to_path_buf).unwrap_or_default();
        let stage = std::env::temp_dir().join(format!("astrot-master-{kind}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&stage);
        if std::fs::create_dir_all(&stage).is_err() {
            return Err(vec!["error: the working folder of the master could not be created".into()]);
        }
        for (i, p) in files.iter().enumerate() {
            let ext = std::path::Path::new(p.as_str()).extension().and_then(|e| e.to_str()).unwrap_or("fit");
            if std::fs::copy(p.as_str(), stage.join(format!("frame_{i:05}.{ext}"))).is_err() {
                return Err(vec![format!("error: {p} could not be read")]);
            }
        }
        let master = parent.join(format!("master_{kind}.fit"));
        let seq_dir = stage.join("seq");
        let norm = if kind == "flat" { "-norm=mul" } else { "-nonorm" };
        let back = self.session.engine.cwd.display().to_string();
        let lines = vec![
            format!("cd {}", q(&stage.display().to_string())),
            format!("link mseq {}", q(&format!("-out={}", seq_dir.display()))),
            format!("cd {}", q(&seq_dir.display().to_string())),
            format!("stack mseq_ rej 3 3 {norm} {}", q(&format!("-out={}", master.display()))),
            format!("cd {}", q(&back)),
        ];
        let head = vec![format!("Creating the master {kind} from {} frames...", files.len())];
        Ok(MasterPlan { kind, stage, master, back, lines, head })
    }

    /// The end of a master: the working folder goes away and the field takes its name.
    fn finish_master(&mut self, f: &mut PrepForm, plan: MasterPlan, ran: Vec<String>) -> Vec<String> {
        let MasterPlan { kind, stage, master, back, .. } = plan;
        let mut out = ran;
        let _ = self.session.exec_line(None, &format!("cd {}", q(&back)));
        let _ = std::fs::remove_dir_all(&stage);
        if master.is_file() {
            let name = master.display().to_string();
            match kind.as_str() {
                "bias" => f.bias = name.clone(),
                "dark" => f.dark = name.clone(),
                _ => f.flat = name.clone(),
            }
            out.push(format!("Master {kind} saved: {name}"));
        }
        out
    }

    /// The Planet Stacking window: the frames of the sequence on the left, the alignment points
    /// and the rotation of the disc on the right, then the console of the run.
    pub(crate) fn planet_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::PlanetStacking(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let mut start = false;
        let mut open_result = false;
        let mut show_aps = false;
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            group(ui, crate::l10n::t("Image Sequence"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(crate::l10n::t("Folder:"));
                    ui.add(egui::TextEdit::singleline(&mut f.folder).desired_width(ui.available_width() - 110.0));
                    if ui.button(crate::l10n::t("Load Folder...")).clicked() {
                        f.scan();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button(crate::l10n::t("Select All")).clicked() {
                        f.files.iter_mut().for_each(|x| x.1 = true);
                    }
                    if ui.button(crate::l10n::t("Deselect All")).clicked() {
                        f.files.iter_mut().for_each(|x| x.1 = false);
                    }
                    if let Some(c) = f.capture().map(str::to_string) {
                        ui.label(RichText::new(format!("capture: {c}")).color(t.console_text).size(11.0))
                            .on_hover_text(crate::l10n::t("the file is imported as a sequence before the stack"));
                    }
                });
                egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt(("planet_files", id)).max_height(230.0).auto_shrink([false, false]).show(
                        ui,
                        |ui| {
                            let mut set_ref = None;
                            for (i, (name, sel)) in f.files.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.checkbox(sel, "");
                                    let is_ref = f.reference == Some(i);
                                    let label = if is_ref { format!("{name}  (reference)") } else { name.clone() };
                                    if ui
                                        .selectable_label(is_ref, RichText::new(label).color(t.console_text))
                                        .on_hover_text(crate::l10n::t("click to set the reference image"))
                                        .clicked()
                                    {
                                        set_ref = Some(i);
                                    }
                                });
                            }
                            if let Some(i) = set_ref {
                                f.reference = Some(i);
                            }
                        },
                    );
                });
            });
            group(ui, crate::l10n::t("Alignment Points"), |ui| {
                let mut profile = f.profile;
                combo(ui, ("planet_profile", id), "Profile", &PLANET_PROFILES, &mut profile, PLANET_PROFILES.len());
                if profile != f.profile {
                    f.set_profile(profile);
                }
                combo(ui, ("planet_align", id), "Alignment", &PLANET_ALIGN, &mut f.align, PLANET_ALIGN.len());
                combo(ui, ("planet_engine", id), "Engine", &PLANET_ENGINES, &mut f.engine, PLANET_ENGINES.len());
                if f.engine == 0 {
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("AP size:"));
                        ui.add(egui::DragValue::new(&mut f.ap_size).range(16..=256).speed(1.0).fixed_decimals(0))
                            .on_hover_text(crate::l10n::t("side of the window around each alignment point, in pixels"));
                        ui.label(crate::l10n::t("Spacing:"));
                        ui.add(egui::DragValue::new(&mut f.ap_spacing).range(4..=1024).speed(1.0).fixed_decimals(0))
                            .on_hover_text(crate::l10n::t("distance between the alignment points, in pixels"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Min brightness:"));
                        ui.add(egui::DragValue::new(&mut f.ap_min).range(0.0..=1.0).speed(0.005).fixed_decimals(3))
                            .on_hover_text(crate::l10n::t("mean brightness a window needs to become an alignment point"));
                        ui.label(crate::l10n::t("Disc threshold:"));
                        ui.add(egui::DragValue::new(&mut f.disc_threshold).range(0.0..=1.0).speed(0.005).fixed_decimals(2))
                            .on_hover_text(crate::l10n::t("Pixels above this brightness are used to find the centre of the disc"));
                        ui.checkbox(&mut f.center, crate::l10n::t("Center the disc"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Quality:"));
                        egui::ComboBox::from_id_salt(("lucky_quality", id))
                            .selected_text(crate::l10n::t(LUCKY_QUALITY[f.quality.min(LUCKY_QUALITY.len() - 1)]))
                            .width(110.0)
                            .show_ui(ui, |ui| {
                                for (i, name) in LUCKY_QUALITY.iter().enumerate() {
                                    ui.selectable_value(&mut f.quality, i, crate::l10n::t(name));
                                }
                            });
                        ui.add_enabled_ui(f.quality == 0, |ui| {
                            ui.label(crate::l10n::t("Noise robust:"));
                            ui.add(egui::DragValue::new(&mut f.noise).range(1..=32).speed(1.0).fixed_decimals(0)).on_hover_text(
                                crate::l10n::t("side of the box that smooths the frames before their sharpness is measured"),
                            );
                        });
                        ui.checkbox(&mut f.local, crate::l10n::t("Local (AP) quality"))
                            .on_hover_text(crate::l10n::t("every alignment point stacks its own best frames"));
                    });
                    combo(ui, ("planet_select", id), "AP selection", &AP_SELECT, &mut f.ap_select, AP_SELECT.len());
                    if f.ap_select == 2 {
                        ui.horizontal(|ui| {
                            ui.label(crate::l10n::t("Ring:"));
                            ui.add(egui::DragValue::new(&mut f.prom_margin).range(0.0..=2.0).speed(0.01).fixed_decimals(2))
                                .on_hover_text(crate::l10n::t("width of the ring beyond the limb, a share of the radius of the disc"));
                            ui.label(crate::l10n::t("Ring brightness:"));
                            ui.add(egui::DragValue::new(&mut f.prom_ratio).range(0.0..=1.0).speed(0.01).fixed_decimals(2))
                                .on_hover_text(crate::l10n::t("brightness a point of the ring needs, a share of the minimum on the disc"));
                        });
                    }
                    if f.ap_select == 3 {
                        ui.horizontal(|ui| {
                            ui.label(crate::l10n::t("ROI:"));
                            for (i, tip) in ["x", "y", "width", "height"].iter().enumerate() {
                                ui.add(egui::DragValue::new(&mut f.roi[i]).range(0..=100000).speed(1.0).fixed_decimals(0))
                                    .on_hover_text(crate::l10n::t(tip));
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut f.exact_grid, crate::l10n::t("Exact grid"))
                            .on_hover_text(crate::l10n::t("the surface alignment uses the AP size and spacing as they are"));
                        ui.label(crate::l10n::t("Stacks (%):"));
                        ui.add(egui::TextEdit::singleline(&mut f.keeps).desired_width(110.0).hint_text("5,10,20,40"))
                            .on_hover_text(crate::l10n::t("several shares stacked from one analysis, one file each (empty: Keep)"));
                        let r = ui.button(crate::l10n::t("Show Alignment Points"));
                        self.note_rect(&format!("window.{id}.show_aps"), r.rect);
                        if r.clicked() {
                            show_aps = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Debayer:"));
                        egui::ComboBox::from_id_salt(("lucky_debayer", id))
                            .selected_text(crate::l10n::t(LUCKY_DEBAYER[f.lucky_debayer.min(LUCKY_DEBAYER.len() - 1)]))
                            .width(110.0)
                            .show_ui(ui, |ui| {
                                for (i, name) in LUCKY_DEBAYER.iter().enumerate() {
                                    ui.selectable_value(&mut f.lucky_debayer, i, crate::l10n::t(name));
                                }
                            });
                    });
                }
                if f.engine != 0 {
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Debayer:"));
                        egui::ComboBox::from_id_salt(("planet_debayer", id))
                            .selected_text(crate::l10n::t(PLANET_DEBAYER[f.debayer.min(PLANET_DEBAYER.len() - 1)]))
                            .width(110.0)
                            .show_ui(ui, |ui| {
                                for (i, name) in PLANET_DEBAYER.iter().enumerate() {
                                    ui.selectable_value(&mut f.debayer, i, crate::l10n::t(name));
                                }
                            });
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(crate::l10n::t("Keep:"));
                    ui.add(egui::DragValue::new(&mut f.keep).range(1..=100).speed(1.0).fixed_decimals(0))
                        .on_hover_text(crate::l10n::t("percentage of the frames the engine keeps for the stack"));
                    ui.label("%");
                    ui.checkbox(&mut f.force32, crate::l10n::t("32-bit output"));
                });
                if f.engine != 0 {
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("AP step:"));
                        ui.add(egui::DragValue::new(&mut f.ap_step).range(0..=512).speed(1.0).fixed_decimals(0))
                            .on_hover_text(crate::l10n::t("spacing of the alignment point grid in pixels (0: engine default)"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Half box:"));
                        ui.add(egui::DragValue::new(&mut f.half_box).range(1..=256).speed(1.0).fixed_decimals(0));
                        ui.label(crate::l10n::t("Search:"));
                        ui.add(egui::DragValue::new(&mut f.search_width).range(1..=128).speed(1.0).fixed_decimals(0))
                            .on_hover_text(crate::l10n::t("search half-width of every alignment point in pixels"));
                        ui.label(crate::l10n::t("global:"));
                        ui.add(egui::DragValue::new(&mut f.search_global).range(1..=256).speed(1.0).fixed_decimals(0))
                            .on_hover_text(crate::l10n::t("search width of the global pass that seeds the points"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Min structure:"));
                        ui.add(egui::DragValue::new(&mut f.min_structure).range(0.0..=1.0).speed(0.005).fixed_decimals(3));
                        ui.label(crate::l10n::t("Min brightness:"));
                        ui.add(egui::DragValue::new(&mut f.min_brightness).range(0..=65535).speed(1.0).fixed_decimals(0));
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Min contrast:"));
                        ui.add(egui::DragValue::new(&mut f.min_contrast).range(0..=65535).speed(1.0).fixed_decimals(0));
                        ui.label(crate::l10n::t("Shift smooth:"));
                        ui.add(egui::DragValue::new(&mut f.shift_smooth).range(0.0..=64.0).speed(0.1).fixed_decimals(1))
                            .on_hover_text(crate::l10n::t("smoothing of the shift field over the alignment points, in ap steps"));
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut f.skip_failed_aps, crate::l10n::t("Skip failed APs")).on_hover_text(crate::l10n::t(
                            "alignment points whose search fails are dropped instead of shrinking the stack",
                        ));
                        ui.checkbox(&mut f.no_normalize, crate::l10n::t("No normalization"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Stack frames:"));
                        ui.add(egui::DragValue::new(&mut f.stack_frames).range(-1..=100000).speed(1.0).fixed_decimals(0))
                            .on_hover_text(crate::l10n::t("frames the stack itself integrates (-1: every frame the engine keeps)"));
                    });
                }
            });
            let ui = &mut cols[1];
            group(ui, crate::l10n::t("Rotation of the Disc"), |ui| {
                if f.engine == 0 {
                    f.derot = false;
                }
                ui.add_enabled(f.engine != 0, egui::Checkbox::new(&mut f.derot, crate::l10n::t("Derotate the disc")))
                    .on_hover_text(crate::l10n::t("turns every frame back by the rotation of the planet before stacking"));
                ui.add_enabled_ui(f.derot, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Centre:"));
                        ui.add(egui::DragValue::new(&mut f.derot_cx).range(0.0..=100000.0).speed(1.0).fixed_decimals(1))
                            .on_hover_text(crate::l10n::t("x of the centre (0: middle of the frame)"));
                        ui.add(egui::DragValue::new(&mut f.derot_cy).range(0.0..=100000.0).speed(1.0).fixed_decimals(1))
                            .on_hover_text(crate::l10n::t("y of the centre (0: middle of the frame)"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Radius:"));
                        ui.add(egui::DragValue::new(&mut f.derot_r).range(0.0..=100000.0).speed(1.0).fixed_decimals(1))
                            .on_hover_text(crate::l10n::t("radius of the disc (0: 45% of the shorter side)"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Step:"));
                        ui.add(egui::DragValue::new(&mut f.derot_step).range(-90.0..=90.0).speed(0.01).fixed_decimals(3))
                            .on_hover_text(crate::l10n::t("degrees per frame"));
                        ui.label(crate::l10n::t("or period:"));
                        ui.add(egui::DragValue::new(&mut f.derot_period).range(0.0..=100.0).speed(0.01).fixed_decimals(3))
                            .on_hover_text(crate::l10n::t("rotation period in hours, with the interval below"));
                        ui.label(crate::l10n::t("every"));
                        ui.add(egui::DragValue::new(&mut f.derot_interval).range(0.0..=3600.0).speed(0.1).fixed_decimals(2));
                        ui.label("s");
                    });
                });
            });
            group(ui, crate::l10n::t("Output"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(crate::l10n::t("File:"));
                    ui.add(egui::TextEdit::singleline(&mut f.output).desired_width(ui.available_width()));
                });
                if let Some(err) = f.script_error() {
                    ui.label(RichText::new(err).color(t.log_error).size(11.0));
                }
            });
            // The log takes what the rows above leave, so the buttons sit on the bottom edge.
            let log_h = (ui.available_height() - 84.0).max(60.0);
            group(ui, crate::l10n::t("Progress"), |ui| {
                egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt(("planet_log", id))
                        .max_height(log_h)
                        .auto_shrink([false, false])
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            for l in &f.log {
                                ui.label(RichText::new(crate::l10n::t(l)).monospace().size(11.0).color(if l.starts_with("error") {
                                    t.log_error
                                } else {
                                    t.console_text
                                }));
                            }
                        });
                });
            });
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let r = ui.add(
                    egui::Button::new(RichText::new(crate::l10n::t("Start Stacking")).color(Color32::WHITE))
                        .fill(t.highlight)
                        .min_size(egui::vec2(120.0, 0.0)),
                );
                self.note_rect(&format!("window.{id}.start"), r.rect);
                if r.clicked() {
                    start = true;
                }
                if f.done && ui.button(crate::l10n::t("Open Result")).clicked() {
                    open_result = true;
                }
                if ui.button(crate::l10n::t("Cancel")).clicked() {
                    self.pending.push(Pending::CloseWindow(id));
                }
            });
        });
        if start {
            match f.script_error() {
                Some(err) => {
                    f.log = vec![format!("error: {err}")];
                }
                None => {
                    clear_links_of(std::path::Path::new(&f.folder), PLANET_SEQ);
                    let lines = f.script();
                    f.log = crate::parx::map_collect(&lines[..], |l| format!("> {l}"));
                    if let Some(w) = self.state.window_mut(id) {
                        w.kind = WindowKind::PlanetStacking(f.clone());
                    }
                    self.run_lines_then(id, lines, move |app, out| {
                        let Some(w) = app.state.window_mut(id) else { return };
                        let WindowKind::PlanetStacking(f) = &mut w.kind else { return };
                        f.done = !out.iter().any(|l| l.starts_with("error"));
                        f.log.extend(out);
                        if f.done {
                            for path in f.output_paths() {
                                app.pending.push(Pending::OpenPath(path));
                            }
                        }
                    });
                    if let Some(WindowKind::PlanetStacking(now)) = self.state.window(id).map(|w| w.kind.clone()) {
                        f = now;
                    }
                }
            }
        }
        if open_result {
            for path in f.output_paths() {
                self.pending.push(Pending::OpenPath(path));
            }
        }
        if show_aps {
            match f.script_error() {
                Some(err) => f.log = vec![format!("error: {err}")],
                None => {
                    clear_links_of(std::path::Path::new(&f.folder), PLANET_SEQ);
                    let lines = f.ap_script();
                    f.log = crate::parx::map_collect(&lines[..], |l| format!("> {l}"));
                    if let Some(w) = self.state.window_mut(id) {
                        w.kind = WindowKind::PlanetStacking(f.clone());
                    }
                    self.run_lines_then(id, lines, move |app, out| {
                        let Some(w) = app.state.window_mut(id) else { return };
                        let WindowKind::PlanetStacking(f) = &mut w.kind else { return };
                        let ok = !out.iter().any(|l| l.starts_with("error"));
                        f.log.extend(out);
                        if ok {
                            let path = f.ap_map_path();
                            app.pending.push(Pending::OpenPath(path));
                        }
                    });
                    if let Some(WindowKind::PlanetStacking(now)) = self.state.window(id).map(|w| w.kind.clone()) {
                        f = now;
                    }
                }
            }
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::PlanetStacking(f);
        }
    }
}

impl AstroTApp {
    /// TStar `RegistrationDialog`: "Image Sequence" with Load Images..., the reference and the
    /// table (Filename, Status, Shift X, Shift Y, Stars); "Registration Parameters"; "Progress"
    /// with the bar, the log, the summary and Cancel with Start Registration.
    pub(crate) fn registration_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::Registration(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let mut start = false;
        let mut load = false;
        let mut set_ref = false;
        let mut auto_ref = false;
        let table_h = (ui.available_height() - 360.0).max(80.0);
        group(ui, crate::l10n::t("Image Sequence"), |ui| {
            ui.horizontal(|ui| {
                if ui.button(crate::l10n::t("Load Images...")).clicked() {
                    load = true;
                }
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::l10n::t("Auto")).clicked() {
                        auto_ref = true;
                    }
                    if ui.button(crate::l10n::t("Set Reference")).clicked() {
                        set_ref = true;
                    }
                    let text = match f.reference.and_then(|r| f.files.get(r).map(|n| (r, n))) {
                        Some((r, n)) => format!("{} {n} ({})", crate::l10n::t("Reference:"), r + 1),
                        None => crate::l10n::t("Reference: Not set").to_string(),
                    };
                    ui.label(text);
                });
            });
            egui::Frame::NONE.fill(t.base).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt(("reg_table", id)).max_height(table_h).auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new(("reg_grid", id)).striped(true).num_columns(5).min_col_width(60.0).show(ui, |ui| {
                        for h in ["Filename", "Status", "Shift X", "Shift Y", "Stars"] {
                            ui.label(RichText::new(crate::l10n::t(h)).strong().color(t.text));
                        }
                        ui.end_row();
                        for (i, name) in f.files.clone().iter().enumerate() {
                            let label = if f.reference == Some(i) { format!("{name} [REF]") } else { name.clone() };
                            if ui.selectable_label(f.selected_row == Some(i), label).clicked() {
                                f.selected_row = Some(i);
                            }
                            match f.results.get(i).copied().flatten() {
                                Some((dx, dy, n)) => {
                                    ui.label(crate::l10n::t("OK"));
                                    ui.label(format!("{dx:.1}"));
                                    ui.label(format!("{dy:.1}"));
                                    ui.label(n.to_string());
                                }
                                None => {
                                    for _ in 0..4 {
                                        ui.label("-");
                                    }
                                }
                            }
                            ui.end_row();
                        }
                    });
                });
            });
        });
        group(ui, crate::l10n::t("Registration Parameters"), |ui| {
            egui::Grid::new(("reg_params", id)).num_columns(4).show(ui, |ui| {
                ui.label(crate::l10n::t("Detection Sigma:"));
                ui.add(egui::DragValue::new(&mut f.sigma).range(1.0..=10.0).speed(0.1).fixed_decimals(1));
                ui.label(crate::l10n::t("Min Stars:"));
                ui.add(egui::DragValue::new(&mut f.min_stars).range(5..=100));
                ui.end_row();
                ui.label(crate::l10n::t("Max Stars:"));
                ui.add(egui::DragValue::new(&mut f.max_stars).range(50..=2000));
                ui.label(crate::l10n::t("Match Tolerance:"));
                ui.add(egui::DragValue::new(&mut f.tolerance).range(0.0001..=0.01).speed(0.0001).fixed_decimals(4));
                ui.end_row();
                ui.checkbox(&mut f.allow_rotation, crate::l10n::t("Allow Rotation"));
                ui.label("");
                ui.checkbox(&mut f.high_precision, crate::l10n::t("High Precision (subpixel)"));
                ui.end_row();
                ui.label(crate::l10n::t("Output Directory:"));
                ui.add(
                    egui::TextEdit::singleline(&mut f.output_dir)
                        .desired_width(260.0)
                        .hint_text(crate::l10n::t("Leave empty for source folder")),
                );
                ui.label("");
                if ui.button("...").clicked() {
                    self.pending.push(Pending::PickToolFile { window: id, key: "reg_output_dir".into() });
                }
                ui.end_row();
            });
        });
        let log_h = (ui.available_height() - 110.0).clamp(40.0, 100.0);
        group(ui, crate::l10n::t("Progress"), |ui| {
            ui.add(egui::ProgressBar::new(f.progress).show_percentage());
            egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("reg_log", id))
                    .max_height(log_h)
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for l in &f.log {
                            ui.label(RichText::new(crate::l10n::t(l)).monospace().size(11.0).color(if l.starts_with("error") {
                                t.log_error
                            } else {
                                t.console_text
                            }));
                        }
                    });
            });
            ui.label(&f.summary);
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let r = ui.add_enabled(
                    !f.files.is_empty(),
                    egui::Button::new(RichText::new(crate::l10n::t("Start Registration")).color(Color32::WHITE))
                        .fill(t.highlight)
                        .min_size(egui::vec2(130.0, 0.0)),
                );
                self.note_rect(&format!("window.{id}.start"), r.rect);
                if r.clicked() {
                    start = true;
                }
                ui.add_enabled(false, egui::Button::new(crate::l10n::t("Cancel")));
            });
        });
        if load {
            f.scan();
            f.log.clear();
            f.summary = format!("{} images loaded", f.files.len());
            f.progress = 0.0;
        }
        if set_ref {
            f.reference = f.selected_row;
        }
        if auto_ref {
            f.auto_reference();
        }
        if start {
            clear_previous_links(std::path::Path::new(&f.folder).join(f.work_dir()).as_path());
            let lines = f.script();
            f.log = crate::parx::map_collect(&lines[..], |l| format!("> {l}"));
            if let Some(w) = self.state.window_mut(id) {
                w.kind = WindowKind::Registration(f.clone());
            }
            self.run_lines_then(id, lines, move |app, out| {
                let Some(w) = app.state.window_mut(id) else { return };
                let WindowKind::Registration(f) = &mut w.kind else { return };
                let failed = out.iter().any(|l| l.starts_with("error"));
                f.log.extend(out);
                f.read_results();
                let done = f.results.iter().filter(|r| r.is_some()).count();
                f.progress = 1.0;
                f.summary =
                    if failed { "Registration failed.".to_string() } else { format!("Registered {done} of {} images.", f.files.len()) };
            });
            if let Some(WindowKind::Registration(now)) = self.state.window(id).map(|w| w.kind.clone()) {
                f = now;
            }
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Registration(f);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// `base` joined with `name` the way the forms join them: `Path::join` writes the separator of
    /// the host, `/` on Unix and `\` on Windows (the word parser keeps a backslash as it is).
    fn j(base: &str, name: &str) -> String {
        std::path::Path::new(base).join(name).display().to_string()
    }

    #[test]
    fn the_rejection_values_follow_the_rejection_as_in_siril() {
        let mut f = StackingForm::new("/data".into());
        assert_eq!((f.method, f.rejection, f.norm, f.sig_low, f.sig_high), (2, 5, 3, 3.0, 3.0), "Siril's defaults");
        assert_eq!((f.drizzle_scale, f.drizzle_pixfrac), (1.0, 1.0));
        for (rej, lo, hi, label) in
            [(7, 0.3, 0.05, "ESD Outliers:"), (6, 5.0, 5.0, "Linear low:"), (1, 1.0, 1.0, "Percentile low:"), (2, 3.0, 3.0, "Sigma Low:")]
        {
            f.rejection = rej;
            f.sync_rejection_values();
            assert_eq!((f.sig_low, f.sig_high, f.rejection_rows().0), (lo, hi, label), "rejection {rej}");
        }
        // A value the user typed stays while the rejection stays.
        f.sig_low = 2.5;
        f.sync_rejection_values();
        assert_eq!(f.sig_low, 2.5);
    }

    #[test]
    fn stacking_form_writes_plan_lines() {
        let mut f = StackingForm::new("/nonexistent".into());
        f.files = vec![("a.fit".into(), true), ("b.fit".into(), false), ("c.fit".into(), true)];
        f.reference = Some(2);
        // Siril's default method is the sum; the rest of the test stacks with rejection.
        assert!(f.stack_words().starts_with("sum"), "{}", f.stack_words());
        f.method = 0;
        let s = f.script();
        assert_eq!(s[0], "cd \"/nonexistent\"");
        assert_eq!(s[1], "link astrot_stack -out=astrot_process");
        assert!(s.contains(&"unselect astrot_stack_ 2 2".to_string()));
        assert!(s.contains(&"setref astrot_stack_ 3".to_string()));
        assert_eq!(
            s[s.len() - 2],
            format!("stack astrot_stack_ rej w 3 3 -norm=addscale -32b \"-out={}\"", j("/nonexistent", "stacked.fit"))
        );
        assert_eq!(s[s.len() - 1], "cd \"/nonexistent\"");
        f.output = "out/r.fit".into();
        assert_eq!(f.output_path(), j("/nonexistent", "out/r.fit"));
        f.method = 1;
        f.norm = 0;
        assert_eq!(f.stack_words(), "med -nonorm -32b");

        // The full engine surface of the dialog (TStar StackingDialog options page).
        let mut f = StackingForm::new("/data".into());
        f.method = 0;
        f.maximize = true;
        f.upscale = true;
        f.overlap_norm = true;
        f.feather_enabled = true;
        f.feather = 64;
        f.rejmaps = true;
        assert_eq!(f.stack_words(), "rej w 3 3 -norm=addscale -rejmaps -overlap_norm -feather=64 -maximize -upscale -32b");
    }

    #[test]
    fn the_drizzle_box_registers_with_the_drizzle_kernel() {
        // The box writes a registration stage with the drizzle weights, not a bare upscale:
        // `register -drizzle -scale=2 -pixfrac= -kernel=` and a stack that integrates them.
        let mut f = StackingForm::new("/data".into());
        f.drizzle_scale = 2.0;
        f.method = 0;
        f.drizzle = true;
        f.drizzle_pixfrac = 0.7;
        f.drizzle_kernel = 3;
        let s = f.script();
        assert!(s.contains(&"register astrot_stack_ -drizzle -scale=2 -pixfrac=0.7 -kernel=gaussian".to_string()), "{s:?}");
        let stack = s.iter().find(|l| l.starts_with("stack ")).expect("the stack line");
        assert!(stack.starts_with("stack r_astrot_stack_ "), "the stack integrates the registered sequence: {stack}");
        assert!(!stack.contains("-upscale"), "the drizzle box does not upscale the stack: {stack}");
        assert_eq!(f.stack_words(), "rej w 3 3 -norm=addscale -32b", "the stack line of a drizzled sequence carries no upscale");
        // The separate upscale box keeps the plain 2x output of `stack`.
        let mut f = StackingForm::new("/data".into());
        f.upscale = true;
        assert!(f.stack_words().contains("-upscale"));
        let plain = f.script();
        assert!(!plain.iter().any(|l| l.starts_with("register ")), "no drizzle, no registration stage");
        assert!(plain.iter().any(|l| l.starts_with("stack astrot_stack_ ")), "the stack keeps the linked sequence: {plain:?}");
    }

    #[test]
    fn planet_form_writes_the_multipoint_engine_line() {
        let mut f = PlanetForm::new("/nonexistent".into());
        f.files = vec![("a.fit".into(), true), ("b.fit".into(), false)];
        f.reference = Some(1);
        let s = f.script();
        assert_eq!(s[0], "cd \"/nonexistent\"");
        assert_eq!(s[1], "link astrot_planet -out=astrot_planet");
        assert_eq!(s[2], format!("cd \"{}\"", j("/nonexistent", "astrot_planet")));
        assert!(s.contains(&"unselect astrot_planet_ 2 2".to_string()));
        assert!(s.contains(&"setref astrot_planet_ 2".to_string()));
        let line = s.iter().find(|l| l.starts_with("planetarystacker ")).expect("the engine line");
        assert_eq!(
            *line,
            format!(
                "planetarystacker astrot_planet_ -align=planet -engine=lucky -keep=20 -ap-size=48 -ap-spacing=28 -ap-min=0.118 -disc-threshold=0.05 -32b \
                 \"-out={}\"",
                j("/nonexistent", "planet_stack.fit")
            )
        );
        assert_eq!(s[s.len() - 1], "cd \"/nonexistent\"");
        assert_eq!(f.output_path(), j("/nonexistent", "planet_stack.fit"));

        // The rotation of the disc is expressed by a step, or by a period with its interval.
        f.derot = true;
        assert!(f.script_error().is_some(), "the lucky engine does not derotate");
        f.engine = 1;
        assert!(f.script_error().is_some(), "a derotation without a rotation is refused");
        f.derot_step = 0.25;
        f.derot_r = 120.0;
        let line = f.script().into_iter().find(|l| l.starts_with("planetarystacker ")).expect("the engine line");
        assert!(line.contains("-derot -derot-r=120 -derot-step=0.25"), "{line}");
        f.derot_step = 0.0;
        f.derot_period = 9.9;
        f.derot_interval = 60.0;
        assert!(f.script_error().is_none(), "a period with its interval is enough");
        assert!(f.command_words().contains("-derot-period=9.9 -derot-interval=60"), "{}", f.command_words());

        // Every other control is one option of the command.
        let mut f = PlanetForm::new("/data".into());
        f.align = 1;
        f.engine = 2;
        f.debayer = 8;
        f.keep = 20;
        f.ap_step = 32;
        f.stack_frames = 500;
        f.min_contrast = 4;
        f.skip_failed_aps = true;
        f.no_normalize = true;
        f.force32 = false;
        let words = f.command_words();
        for opt in [
            "-align=surface",
            "-engine=patch",
            "-debayer=lmmse",
            "-keep=20",
            "-ap-step=32",
            "-stack-frames=500",
            "-min-contrast=4",
            "-skip-failed-aps",
            "-no-normalize",
        ] {
            assert!(words.contains(opt), "`{opt}` is written: {words}");
        }
        assert!(!words.contains("-32b"), "the bit depth follows the box: {words}");
    }

    #[test]
    fn create_stacks_the_picked_frames_into_a_master_next_to_them() {
        let dir = std::env::temp_dir().join(format!("astrot_master_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder");
        let mut sources = Vec::new();
        for i in 0..4 {
            let img = astrot_core::Image::from_planar(8, 8, 1, vec![0.1 + 0.01 * i as f32; 64]).expect("the frame");
            let path = dir.join(format!("bias_{i}.fit"));
            astrot_io::save(&path, &img, &astrot_io::SaveOptions::default()).expect("the file");
            sources.push(("bias".to_string(), path.display().to_string()));
        }
        let mut app = crate::AstroTApp::new();
        app.session.engine.cwd = dir.clone();
        let mut f = PrepForm::new(dir.display().to_string());
        let lines = app.build_master(&mut f, &sources);
        let master = dir.join("master_bias.fit");
        assert!(master.is_file(), "the master is written: {lines:?}");
        assert!(f.bias.ends_with("master_bias.fit"), "the field points at it: {}", f.bias);
        let too_few = app.build_master(&mut f, &sources[..2]);
        assert!(too_few[0].starts_with("error"), "{too_few:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn planet_form_imports_a_capture_instead_of_linking() {
        // A SER or AVI of the folder is opened as a sequence: the multipoint engine reads the
        // frames of a sequence, so the window imports the capture first.
        let mut f = PlanetForm::new("/data".into());
        f.files = vec![("capture.ser".into(), true)];
        assert_eq!(f.capture(), Some("capture.ser"));
        let s = f.script();
        assert_eq!(s[1], "import astrot_planet \"-from=capture.ser\"");
        let line = s.iter().find(|l| l.starts_with("planetarystacker ")).expect("the engine line");
        assert!(line.starts_with("planetarystacker astrot_planet -"), "the imported sequence is named after its container: {line}");
        assert!(!s.iter().any(|l| l.starts_with("link ")), "the capture replaces the links: {s:?}");
        f.files.push(("b.avi".into(), true));
        assert_eq!(f.capture(), None, "two captures are ambiguous and go through the links");
        assert!(f.script().iter().any(|l| l.starts_with("link ")));
    }

    #[test]
    fn planet_form_solar_profile_stacks_four_shares_from_one_analysis() {
        let mut f = PlanetForm::new("/data".into());
        let planetary = f.command_words();
        assert!(!planetary.contains("-profile") && !planetary.contains("-keeps") && !planetary.contains("-ap-select"), "{planetary}");
        f.set_profile(1);
        let words = f.command_words();
        for opt in ["-align=surface", "-engine=lucky", "-profile=solar", "-exact-grid", "-keeps=5,10,20,40"] {
            assert!(words.contains(opt), "{opt} in {words}");
        }
        let outs = f.output_paths();
        assert_eq!(outs.len(), 4);
        assert!(outs[0].ends_with("planet_stack_5pct.fit") && outs[3].ends_with("planet_stack_40pct.fit"), "{outs:?}");
        f.ap_select = 3;
        f.roi = [10, 20, 300, 200];
        assert!(f.command_words().contains("-ap-select=roi -roi=10,20,300,200"), "{}", f.command_words());
        f.files = vec![("sun.ser".into(), true)];
        let aps = f.ap_script();
        let line = aps.iter().find(|l| l.starts_with("planetarystacker ")).expect("the engine line");
        assert!(line.contains(" -ap-only ") && line.contains("-ap-map=") && !line.contains("-out="), "{line}");
        f.roi = [10, 20, 8, 200];
        assert!(f.script_error().is_some());
        // back to the planetary profile: the line of before
        f.set_profile(0);
        f.files.clear();
        assert_eq!(f.command_words(), planetary);
    }

    #[test]
    fn the_quality_filters_the_preprocessing_and_the_comet_reach_the_script() {
        let mut f = StackingForm::new("/data".into());
        f.files = vec![("a.fit".into(), true), ("b.fit".into(), true)];
        f.q_enabled = true;
        f.q_fwhm = 3.5;
        f.q_round = 0.8;
        f.q_nbstars = 40;
        f.debayer = true;
        f.fix_banding = true;
        f.fix_bad_lines = true;
        f.comet_enabled = true;
        f.comet_set = [true, true];
        f.comet_a = CometPick { frame: 1, x: 100.0, y: 200.0 };
        f.comet_b = CometPick { frame: 11, x: 105.0, y: 190.0 };
        let s = f.script();
        let stack = s.iter().find(|l| l.starts_with("stack ")).expect("the stack line");
        assert!(stack.contains("-filter-fwhm=3.5"), "{stack}");
        assert!(stack.contains("-filter-round=0.8"), "{stack}");
        assert!(stack.contains("-filter-nbstars=40"), "{stack}");
        assert!(!stack.contains("-filter-bkg"), "a zero bound is off: {stack}");
        assert_eq!(
            s.iter().find(|l| l.starts_with("calibrate ")).map(String::as_str),
            Some("calibrate astrot_stack_ -debayer -fixbanding -bad_lines")
        );
        assert_eq!(
            s.iter().find(|l| l.starts_with("register_comet ")).map(String::as_str),
            Some("register_comet astrot_stack_ -at=1,100,200 -at=11,105,190")
        );
        // The order of the lines: the sequence, its preprocessing, the comet, the stack.
        let pos = |needle: &str| s.iter().position(|l| l.starts_with(needle)).expect(needle);
        assert!(pos("calibrate ") < pos("register_comet ") && pos("register_comet ") < pos("stack "));
        // Without the preprocessing switches the calibrate line is not written at all.
        f.debayer = false;
        f.fix_banding = false;
        f.fix_bad_lines = false;
        assert!(f.script().iter().all(|l| !l.starts_with("calibrate ")));
    }

    #[test]
    fn prep_form_writes_calibrate() {
        let mut p = PrepForm::new("/x".into());
        p.dark = "../masters/dark".into();
        p.flat = "../masters/flat".into();
        let s = p.script();
        assert_eq!(s[1], format!("link astrot_stack \"-out={}\"", j("/x", "astrot_process")));
        assert_eq!(
            s[3],
            format!(
                "calibrate astrot_stack_ \"-dark={}\" -cc=dark 0 3 \"-flat={}\" -prefix=pp_",
                j("/x", "../masters/dark"),
                j("/x", "../masters/flat")
            )
        );
        assert_eq!(s[4], "cd \"/x\"");
        p.output_dir = "/data/cal".into();
        p.bias_value = 1000;
        p.dark = "/abs/dark.fit".into();
        let s = p.script();
        assert_eq!(s[1], "link astrot_stack \"-out=/data/cal\"");
        assert_eq!(s[2], "cd \"/data/cal\"");
        assert!(s[3].starts_with("calibrate astrot_stack_ \"-bias==1000\" \"-dark=/abs/dark.fit\""));
        // Every generated line tokenises without literal quotes left in a word.
        for l in &s {
            assert!(astrot_engine::words::split(l).unwrap().iter().all(|w| !w.contains('"')), "{l}");
        }
    }

    #[test]
    fn clear_previous_links_keeps_other_files() {
        let d = std::env::temp_dir().join(format!("astrot_clear_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["astrot_stack_00001.fit", "astrot_stack_.seq", "pp_astrot_stack_.seq", "pp_astrot_stack_00001.fit", "mine.fit"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        clear_previous_links(&d);
        let mut left: Vec<String> =
            std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, vec!["mine.fit".to_string(), "pp_astrot_stack_00001.fit".to_string()]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn prep_form_dark_flat_pedestal_and_debayer_options() {
        // TStar "Dark for Flat": a real `calibrate_single` pre-step calibrates the master
        // flat, and `calibrate` then divides by its `df_` output in the working folder.
        let mut p = PrepForm::new("/x".into());
        p.flat = "master_flat".into();
        p.darkflat = "master_flat_dark".into();
        let s = p.script();
        assert_eq!(s[3], format!("calibrate_single \"{}\" \"-dark={}\" -prefix=df_", j("/x", "master_flat"), j("/x", "master_flat_dark")));
        assert!(s[4].contains("\"-flat=df_master_flat.fit\""), "{}", s[4]);
        assert_eq!(p.darkflat_flat_name(), "df_master_flat.fit");

        // TStar "Pedestal": the engine's negative bias level, before the flat division.
        let mut p = PrepForm::new("/x".into());
        p.pedestal = 500.0;
        assert_eq!(p.script()[3], "calibrate astrot_stack_ \"-bias==-500\" -prefix=pp_");
        assert_eq!(p.script_error(), None);
        // ...but the single `-bias=` of the engine cannot carry both a real bias and the pedestal.
        p.bias = "master_bias".into();
        assert!(p.script_error().unwrap().contains("cannot be combined with a bias master"));
        p.bias.clear();
        p.bias_value = 256;
        assert!(p.script_error().is_some());

        // TStar Debayer group: the engine preferences of `calibrate -debayer`, set before it runs.
        let mut p = PrepForm::new("/x".into());
        p.debayer = true;
        p.bayer_pattern = 1; // BGGR
        p.debayer_algo = 1; // VNG
        let s = p.script();
        assert_eq!(s[3], "set debayer.pattern=1");
        assert_eq!(s[4], "set debayer.interpolation=1");
        assert!(s[5].ends_with(" -debayer -prefix=pp_"), "{}", s[5]);
        // Super Pixel has no `calibrate -debayer` equivalent and is refused before running.
        p.debayer_algo = 2;
        assert!(p.script_error().unwrap().contains("Super Pixel"));
    }

    #[test]
    fn the_sensor_fixes_of_the_preprocessing_form_reach_calibrate() {
        // TStar's preprocessing group carries the three sensor fixes of `calibrate`: the banding
        // of the CMOS readout, the defective rows and columns, and the auto-focus pixels of a
        // Fuji X-Trans sensor. Each check box writes its own option, in this order, before the
        // output prefix.
        let mut p = PrepForm::new("/x".into());
        p.fix_banding = true;
        let cal = p.script().into_iter().find(|l| l.starts_with("calibrate astrot_stack_")).expect("the calibration line");
        assert!(cal.ends_with(" -fixbanding -prefix=pp_"), "{cal}");
        assert!(!cal.contains("-bad_lines") && !cal.contains("-fix_xtrans"), "{cal}");

        p.bad_lines = true;
        p.fix_xtrans = true;
        let cal = p.script().into_iter().find(|l| l.starts_with("calibrate astrot_stack_")).expect("the calibration line");
        assert!(cal.contains(" -fixbanding -bad_lines -fix_xtrans"), "the three flags keep the reference order: {cal}");

        // They live beside the flat division and the debayer group of the same form.
        let mut p = PrepForm::new("/x".into());
        p.flat = "master_flat".into();
        p.debayer = true;
        p.bad_lines = true;
        let lines = p.script();
        let cal = lines.iter().find(|l| l.starts_with("calibrate astrot_stack_")).expect("the calibration line");
        assert!(cal.contains(&format!("-flat={}", j("/x", "master_flat"))) && cal.contains(" -debayer -bad_lines"), "{cal}");
        assert_eq!(p.script_error(), None, "no combination of the three is refused");
    }

    #[test]
    fn plot_series_reads_the_registration_data_of_the_linked_sequence() {
        // Build the `.seq` the way `register` writes it: R lines with the five metrics the
        // Analysis tab plots. `plot_series` must return one 1-based point per image in the
        // combo order of `STACK_METRICS` (FWHM, Roundness, Background, Star Count, Quality).
        let d = std::env::temp_dir().join(format!("astrot_plot_{}", std::process::id()));
        std::fs::create_dir_all(d.join(STACK_WORKDIR)).unwrap();
        let seq_text = concat!(
            "S astrot_stack_ 1 3 3 0 1 4\nL 1\nI 1 1 0 0\nI 2 1 0 0\nI 3 0 0 0\n",
            "R0 2.50 2.60 0.910 12.5 1024.0 40 H 1 0 0 0 1 0 0 0 1\n",
            "R0 3.00 3.10 0.880 9.5 1100.0 30 H 1 0 0 0 1 0 0 0 1\n",
            "R0 3.50 3.60 0.850 7.0 1200.0 20 H 1 0 0 0 1 0 0 0 1\n",
        );
        std::fs::write(d.join(STACK_WORKDIR).join("astrot_stack_.seq"), seq_text).unwrap();
        let folder = d.display().to_string();
        let fwhm = plot_series(&folder, 0).expect("sequence with registration data");
        assert_eq!(fwhm.len(), 3);
        assert_eq!(fwhm[0], (1.0, 2.5));
        assert_eq!(fwhm[1], (2.0, 3.0));
        assert_eq!(fwhm[2], (3.0, 3.5));
        let round = plot_series(&folder, 1).unwrap();
        // Roundness is stored as f32 in the `R` line: compare with the f32 precision.
        assert!((round[0].1 - 0.91).abs() < 1e-6, "{}", round[0].1);
        let bg = plot_series(&folder, 2).unwrap();
        assert_eq!(bg[2].1, 1200.0);
        let stars = plot_series(&folder, 3).unwrap();
        assert_eq!(stars[1].1, 30.0);
        let quality = plot_series(&folder, 4).unwrap();
        assert_eq!(quality[0].1, 12.5);
        // A sequence without R lines has no quality data: TStar shows "No quality data available".
        std::fs::write(d.join(STACK_WORKDIR).join("astrot_stack_.seq"), "S astrot_stack_ 1 3 3 0 1 4\nI 1 1 0 0\n").unwrap();
        assert_eq!(plot_series(&folder, 0), None);
        // A missing `.seq` is equally "no data" (the window is usable before the first run).
        assert_eq!(plot_series("/nonexistent_folder", 0), None);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
