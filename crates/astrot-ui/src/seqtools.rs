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
// -----------------------------------------------------------------------------

use crate::qt::QuietScroll;
use egui::{Color32, Layout, RichText};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending, ShownResult};
use crate::session::LogLevel;
use crate::state::WindowKind;
use crate::theme::PALETTE;

/// Visible work folder created inside the source folder for the linked sequence. `link` only
/// lists the files of the current folder, so the links never feed back into a later run.
pub const STACK_WORKDIR: &str = "astrot_process";
/// The sequence of the frames of several nights together.
const NIGHTS_SEQ: &str = "astrot_nights";
pub(crate) const STACK_SEQ: &str = "astrot_stack";

/// The folders of the stacked image and of the masters, next to the frames they come from.
const RESULT_DIR: &str = "astrot_result";
/// Refused before a run: its result would have no name.
const NO_OUTPUT: &str = "Give the result a file name in 'Save to'.";
const MASTER_DIR: &str = "masters";

/// Prefix `register -drizzle` gives to the registered frames, which is also the sequence the
/// drizzle weights are named after (`drizztmp/<prefix><name><n>.fit`).
pub const REGISTER_PREFIX: &str = "r_";

/// Working folder and sequence name of the Planet window (lucky imaging of the discs).
pub const PLANET_WORKDIR: &str = "astrot_planet";
const PLANET_SEQ: &str = "astrot_planet";

/// Quote a whole word for a console line (the engine only honours a quote at the start of a
/// word, so options are quoted as `"-out=/a b/c.fit"`, never as `-out="..."`).
pub(crate) fn q(word: &str) -> String {
    format!("\"{word}\"")
}

/// Resolve `p` against `base` when it is relative (masters, outputs and work folders typed in
/// the forms are relative to the lights folder, not to the work folder the script `cd`s into).
fn abs_from(base: &str, p: &str) -> String {
    let path = std::path::Path::new(p);
    if p.is_empty() || path.is_absolute() { p.to_string() } else { std::path::Path::new(base).join(path).display().to_string() }
}

/// Removes the frames, the `.seq` and the conversion list of the sequence `seq` from `dir`, before
/// it is written again: frames left by a longer run, or a `.seq` with the statistics of other
/// frames, would end up in the next stack. Everything else is left alone.
pub fn clear_seq(dir: &std::path::Path, seq: &str) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with(seq) && e.path().is_file() {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Same sweep for the links of the Planet window, with the `.seq` of the sequences made from them.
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

/// The line that makes the sequence `seq` from the images of `folder`: the FITS files are linked,
/// the RAW files (or the TIFF, PNG and XISF ones) are converted, as the scripts do.
pub(crate) fn import_line(folder: &str, seq: &str, out: &str) -> String {
    use astrot_seq::convert::{FolderImages, folder_images};
    match folder_images(std::path::Path::new(folder)).0 {
        // the rows of the window keep their numbers also after a file that cannot be read
        FolderImages::Raw => format!("convert {seq} -raw -places {out}"),
        FolderImages::Other => format!("convert {seq} -places {out}"),
        FolderImages::Fits | FolderImages::None => format!("link {seq} {out}"),
    }
}

/// The frames of the sequence `seq` (its name ends with `_`) in the folder `dir`, in order.
pub(crate) fn seq_frames(dir: &std::path::Path, seq: &str) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    names.retain(|n| {
        n.strip_prefix(seq).and_then(|r| r.split_once('.')).is_some_and(|(number, ext)| {
            !number.is_empty()
                && number.bytes().all(|c| c.is_ascii_digit())
                && ["fit", "fts"].iter().any(|e| ext.to_ascii_lowercase().starts_with(e))
        })
    });
    names.sort_by(|a, b| astrot_seq::convert::natural_cmp(a, b));
    names
}

/// The sequences the earlier steps left in the working folder `dir`: the calibrated frames and
/// the registered ones.
fn steps_in(dir: &std::path::Path) -> Vec<String> {
    let own = format!("{STACK_SEQ}_");
    let mut out: Vec<String> = astrot_core::disk::entries(dir)
        .iter()
        .filter_map(|p| p.file_name()?.to_string_lossy().strip_suffix(".seq").map(str::to_string))
        .collect();
    // the scripts call the lights `light`
    let step = |s: &str| ["pp_", "bkg_", REGISTER_PREFIX].iter().any(|made| s.starts_with(made)) && s.ends_with("light_");
    out.retain(|s| ((*s != own && s.ends_with(&own)) || step(s)) && !seq_frames(dir, s).is_empty());
    out.sort();
    out
}

/// The `process` folder where a script left the calibrated or registered lights of `folder`, the
/// working folder of the script or its `lights`.
fn script_steps(folder: &str) -> Option<String> {
    let folder = std::path::Path::new(folder);
    let own = folder.file_name().is_some_and(|n| n.eq_ignore_ascii_case("lights")).then(|| folder.parent()).flatten();
    own.into_iter().chain([folder]).map(|d| d.join("process")).find(|d| !steps_in(d).is_empty()).map(|d| d.display().to_string())
}

/// The working folder of the earlier steps on `folder`: the one of the window, or the one of a
/// script when the window has done none. The one found for another folder is left.
fn work_of(folder: &str, work: &str, usual: &std::path::Path) -> Option<String> {
    let script = std::path::Path::new(work.trim()).file_name().is_some_and(|n| n == "process");
    let found =
        (work.trim().is_empty() || script).then(|| steps_in(usual).is_empty() || script).filter(|v| *v).and_then(|_| script_steps(folder));
    if script || found.is_some() { Some(found.unwrap_or_default()) } else { None }
}

/// The line of the log that says where the frames of a script are.
fn script_line(work: &str) -> String {
    crate::l10n::t("Frames prepared by a script found in %1").replace("%1", work)
}

/// What the "Frames:" list of the windows calls a sequence.
fn step_label(seq: &str) -> &'static str {
    if seq.is_empty() {
        "Frames of the folder"
    } else if seq.starts_with(REGISTER_PREFIX) {
        "Registered frames"
    } else {
        "Calibrated frames"
    }
}

/// The "Frames:" list: the images of the folder, or the result of an earlier step. True when
/// another one is chosen.
fn step_combo(ui: &mut egui::Ui, id: (&str, u64), steps: &[String], seq: &mut String) -> bool {
    let text = |s: &str| {
        let label = crate::l10n::t(step_label(s));
        if s.is_empty() { label.to_string() } else { format!("{label} ({s})") }
    };
    let before = seq.clone();
    ui.horizontal(|ui| {
        ui.label(crate::l10n::t("Frames:"));
        let options: Vec<(String, String)> =
            std::iter::once("").chain(steps.iter().map(String::as_str)).map(|s| (s.to_string(), text(s))).collect();
        let width = ui.available_width().min(280.0);
        crate::qt::combo_fixed(ui, id, seq, &options, width);
    });
    *seq != before
}

/// Whether the frame `path` is an undebayered colour one, and its pattern as an index of
/// [`DEBAYER_PATTERNS`] when the file names it.
pub(crate) fn frame_mosaic(path: &std::path::Path) -> (bool, Option<usize>) {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if astrot_io::raw::is_raw_ext(&ext) {
        return (true, None);
    }
    let Ok(reader) = astrot_fits::FitsImageReader::open(path) else { return (false, None) };
    let Some(pattern) = reader.value("BAYERPAT").and_then(|v| v.as_str()).map(|s| s.trim().to_uppercase()) else { return (false, None) };
    (!pattern.is_empty(), DEBAYER_PATTERNS.iter().position(|p| *p == pattern))
}

/// The median level of a master, 0 to 1.
fn master_level(path: &str) -> Option<f32> {
    let image = astrot_io::load(path).ok()?;
    let data = image.data();
    let step = (data.len() / 100_000).max(1);
    let mut v: Vec<f32> = data.iter().step_by(step).copied().filter(|x| x.is_finite()).collect();
    let mid = v.len() / 2;
    (!v.is_empty()).then(|| *v.select_nth_unstable_by(mid, f32::total_cmp).1)
}

/// The reference Debayer "Pattern" combo: the engine `sensor_pattern` order (`set debayer.pattern=`).
pub const DEBAYER_PATTERNS: [&str; 8] = ["RGGB", "BGGR", "GBRG", "GRBG", "X-Trans 1", "X-Trans 2", "X-Trans 3", "X-Trans 4"];

/// The tooltip of the external reference.
const EXTERNAL_TIP: &str =
    "A FITS image outside the sequence: align the frames of every night on the same one, and they can be stacked together";

/// The reference Debayer "Algorithm" combo (PreprocessingDialog): Bilinear and VNG exist in the engine's
/// `interpolation_method` enum (0 and 1); Super Pixel has no `calibrate -debayer` equivalent.
/// RCD, the one the scripts use, comes first in the list of the window.
pub const DEBAYER_ALGOS: [&str; 4] = ["Bilinear", "VNG", "Super Pixel", "RCD"];
/// The value of `debayer.interpolation` of each algorithm.
const DEBAYER_VALUES: [usize; 4] = [0, 1, 0, 8];

/// Debayering methods of the multipoint engine (`mpp -demosaic` values the command accepts,
/// the enumeration of the reference planetary stacking stage).
pub const PLANET_DEBAYER: [&str; 10] = ["none", "bilinear", "vng", "ahd", "amaze", "dcb", "hphd", "igv", "lmmse", "rcd"];

/// Drizzle kernels of the registration stage (`register -kernel=`, the reference enumeration
/// in the same order as the command's `DrizzleKernel`).
pub const DRIZZLE_KERNELS: [&str; 6] = ["square", "point", "turbo", "gaussian", "lanczos2", "lanczos3"];

/// Analysis-tab metric combo entries (`StackingDialog`'s plot combo, same order).
pub const STACK_METRICS: &[&str] = &["FWHM", "Roundness", "Background", "Star Count", "Quality Score"];

/// `(frame #, metric)` series of the Analysis tab (`StackingDialog::updatePlot`): one point
/// per image of the sequence of `file` (a `.seq`), frame numbers 1-based on x, values of the registration layer
/// on y (0.0 for an image with no data on that layer, the reference's zero-initialised fallthrough).
/// `None` when the sequence has no registration data at all (the reference's "No quality data available").
pub fn plot_series(file: &std::path::Path, metric: usize) -> Option<Vec<(f64, f64)>> {
    let text = std::fs::read_to_string(file).ok()?;
    let seq = astrot_seq::seqfile::Sequence::parse(&text, file.parent()?.to_path_buf()).ok()?;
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
    /// The smart telescope the frames of `folder` come from (the folder it was read for, the kind
    /// of [`smart_telescope`] and the JPG files of the folder).
    #[serde(default)]
    pub smart: (String, usize, usize),
    /// The working folder of the earlier steps; empty: `astrot_process` in the folder.
    #[serde(default)]
    pub work: String,
    /// The sequence to stack in the working folder; empty: the images of the folder.
    #[serde(default)]
    pub seq: String,
    /// The sequences the earlier steps left, for the "Frames:" list.
    #[serde(default)]
    pub steps: Vec<String>,
    /// FITS files of the folder in `link` order, with their selection flag.
    pub files: Vec<(String, bool)>,
    /// The registered sequences of other nights, stacked together with this one.
    #[serde(default)]
    pub nights: Vec<Night>,
    pub reference: Option<usize>,
    pub tab: usize,
    pub filter: usize,
    pub method: usize,
    pub rejection: usize,
    /// The rejection the two values below belong to: picking another one loads its own values,
    /// as the engine's `on_comborejection_changed` does.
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
    /// `autocrop` on the result: the empty borders the frames left are cut away.
    #[serde(default)]
    pub autocrop: bool,
    /// `register -drizzle -scale=2`: the registration keeps the drizzle weight maps the stack
    /// integrates (the reference window's "Enable Drizzle 2x").
    #[serde(default)]
    pub drizzle: bool,
    /// Fraction of the input pixel that is drizzled (`register -pixfrac=`).
    #[serde(default)]
    pub drizzle_pixfrac: f64,
    /// Output scale of the drizzle (`register -scale=`; engine: 1.0, from 0.1 to 3).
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
    /// Images-table row selection mirrored into the Analysis plot (the reference's bidirectional
    /// plot-to-table selection: clicking a point selects the row).
    #[serde(skip)]
    pub table_sel: Option<usize>,
    /// Run counter incremented by every Start, so the stale Analysis plot is reloaded.
    #[serde(skip)]
    pub run_counter: u64,
}

/// A sequence of another night: its path without an extension, and its frames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Night {
    pub path: String,
    pub frames: usize,
}

impl Night {
    /// The folder of the sequence and its name.
    fn parts(&self) -> (std::path::PathBuf, String) {
        let p = std::path::Path::new(&self.path);
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        (p.parent().map(std::path::Path::to_path_buf).unwrap_or_default(), name)
    }

    fn files(&self) -> Vec<std::path::PathBuf> {
        let (dir, name) = self.parts();
        seq_frames(&dir, &name).into_iter().map(|n| dir.join(n)).collect()
    }
}

/// Width, height, channels and bits of a frame.
fn frame_format(path: &std::path::Path) -> Option<(usize, usize, usize, u32)> {
    let r = astrot_fits::FitsImageReader::open(path).ok()?;
    Some((r.width(), r.height(), r.channels(), r.bitpix().unsigned_abs() as u32))
}

impl StackingForm {
    /// Adds the sequence of another night from its `.seq` file or one of its frames: it must be
    /// registered, and its frames like the ones already here, as they are stacked pixel on pixel.
    pub(crate) fn add_night(&mut self, picked: &str) -> Result<(), String> {
        let p = std::path::Path::new(picked);
        let stem = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let name = if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("seq")) {
            stem
        } else {
            stem.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()
        };
        let mut night = Night { path: p.with_file_name(&name).display().to_string(), frames: 0 };
        let files = night.files();
        night.frames = files.len();
        let own = std::path::Path::new(&self.work_dir()).join(&self.seq);
        let same = |a: &std::path::Path, b: &std::path::Path| std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok();
        let (dir, _) = night.parts();
        let Some(first) = files.first().filter(|_| name.ends_with('_')) else {
            return Err(crate::l10n::t("There are no frames of a sequence there: choose its .seq file, or one of its frames.").into());
        };
        if !name.starts_with(REGISTER_PREFIX) || !self.seq.starts_with(REGISTER_PREFIX) {
            return Err(crate::l10n::t("Only registered sequences (r_...) can be stacked together: register each night first, the later ones on an image of the first.").into());
        }
        if self.nights.iter().any(|n| n.path == night.path) || name == self.seq && own.parent().is_some_and(|o| same(o, &dir)) {
            return Err(crate::l10n::t("This sequence is already in the list.").into());
        }
        let ours = self.files.first().and_then(|f| frame_format(std::path::Path::new(&self.frame_path(&f.0))));
        let theirs = frame_format(first);
        if let (Some(a), Some(b)) = (ours, theirs)
            && a != b
        {
            let show = |f: (usize, usize, usize, u32)| format!("{}x{}, {} ch, {} bit", f.0, f.1, f.2, f.3);
            return Err(crate::l10n::t(
                "The frames are not alike (%1 against %2): register this night on an image of the first one, with the same settings.",
            )
            .replace("%1", &show(b))
            .replace("%2", &show(a)));
        }
        self.nights.push(night);
        Ok(())
    }

    pub fn new(folder: String) -> Self {
        Self::with_work(folder, String::new())
    }

    /// The result of a stack of `folder`, away from its frames: a second run would take it as one
    /// of them.
    pub fn result_of(folder: &str) -> String {
        std::path::Path::new(folder).join(RESULT_DIR).join("stacked.fit").display().to_string()
    }

    /// The window on `folder`, whose earlier steps are in `work` (empty: `astrot_process`).
    pub fn with_work(folder: String, work: String) -> Self {
        let mut f = Self {
            output: Self::result_of(&folder),
            folder,
            smart: (String::new(), 0, 0),
            work,
            seq: String::new(),
            steps: Vec::new(),
            files: Vec::new(),
            nights: Vec::new(),
            reference: None,
            tab: 0,
            filter: 0,
            // Average with rejection, the stack of the preprocessing scripts.
            method: 0,
            rejection: 5,
            rejection_values_of: 5,
            sig_low: 3.0,
            sig_high: 3.0,
            norm: 3,
            weighting: 0,
            force32: true,
            output_norm: true,
            equalize_rgb: true,
            rejmaps: false,
            fastnorm: false,
            overlap_norm: false,
            maximize: false,
            autocrop: false,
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

    pub fn work_dir(&self) -> String {
        abs_from(&self.folder, if self.work.trim().is_empty() { STACK_WORKDIR } else { self.work.trim() })
    }

    /// The frames to stack: the registered ones when there are some, else the calibrated ones,
    /// else the images of the folder.
    pub fn scan(&mut self) {
        if let Some(work) = work_of(&self.folder, &self.work, std::path::Path::new(&abs_from(&self.folder, STACK_WORKDIR)))
            && work != self.work
        {
            self.log.extend((!work.is_empty()).then(|| script_line(&work)));
            self.work = work;
        }
        self.steps = steps_in(std::path::Path::new(&self.work_dir()));
        // the registered frames written last, and not the ones of an earlier attempt
        let work = self.work_dir();
        let written = |s: &str| {
            let dir = std::path::Path::new(&work);
            seq_frames(dir, s).first().and_then(|f| dir.join(f).metadata().ok()?.modified().ok())
        };
        let registered = self.steps.iter().filter(|s| s.starts_with(REGISTER_PREFIX)).max_by_key(|s| (written(s), s.len()));
        self.seq = registered.or(self.steps.first()).cloned().unwrap_or_default();
        self.list_frames();
    }

    /// The frames of the chosen sequence, in the order the engine numbers them.
    pub fn list_frames(&mut self) {
        let names = if self.seq.is_empty() {
            astrot_seq::convert::folder_images(std::path::Path::new(&self.folder)).1
        } else {
            seq_frames(std::path::Path::new(&self.work_dir()), &self.seq)
        };
        self.files = names.into_iter().map(|n| (n, true)).collect();
        self.debayer = self.needs_debayer();
        self.reference = None;
        self.table_sel = None;
        self.plot = None;
    }

    /// Reads the frames again before a run, which numbers the files that are there now: the
    /// ticks, the reference and the picks of the comet stay with their frames.
    fn refresh(&mut self) {
        let old = self.files.clone();
        let debayer = self.debayer;
        let of = |i: usize| old.get(i).map(|f| f.0.clone());
        let (reference, picks) = (self.reference.and_then(of), [&self.comet_a, &self.comet_b].map(|p| of(p.frame.wrapping_sub(1))));
        let (row, plot) = (self.table_sel, self.plot.take());
        self.list_frames();
        if self.files.iter().map(|f| &f.0).eq(old.iter().map(|f| &f.0)) {
            (self.table_sel, self.plot, self.debayer) = (row, plot, debayer);
        }
        let ticked: std::collections::HashMap<&str, bool> = old.iter().map(|o| (o.0.as_str(), o.1)).collect();
        for f in &mut self.files {
            f.1 = ticked.get(f.0.as_str()).copied().unwrap_or(true);
        }
        let place = |name: Option<String>| name.and_then(|n| self.files.iter().position(|f| f.0 == n));
        let (reference, picks) = (place(reference), picks.map(place));
        self.reference = reference;
        for (k, at) in picks.into_iter().enumerate() {
            let pick = if k == 0 { &mut self.comet_a } else { &mut self.comet_b };
            match at {
                Some(i) => pick.frame = i + 1,
                None => self.comet_set[k] = false,
            }
        }
    }

    /// Whether the run leaves out the frames without a tick.
    fn leaves_out(&self) -> bool {
        self.filter == 1 && self.files.iter().any(|f| !f.1)
    }

    /// The comet is picked on two frames and wanted.
    fn follows_comet(&self) -> bool {
        self.comet_enabled && self.comet_set == [true, true] && self.comet_a.frame != self.comet_b.frame
    }

    /// The file of the frame `name` of the list.
    pub fn frame_path(&self, name: &str) -> String {
        if self.seq.is_empty() { abs_from(&self.folder, name) } else { abs_from(&self.work_dir(), name) }
    }

    /// Sets the scale of the drizzle that suits the frames and says why in the log.
    fn suggest_scale(&mut self) {
        let dir = self.work_dir();
        let of = |seq: &str| crate::stack_advice::sampling_of(&std::path::Path::new(&dir).join(format!("{seq}.seq")));
        let line = match of(self.unregistered()).or_else(|| of(&self.seq)) {
            Some(mut s) => {
                s.frames = s.frames.min(self.files.iter().filter(|x| x.1).count().max(1));
                let (scale, why) = crate::stack_advice::drizzle_scale_for(&s, self.first_is_mosaic());
                self.drizzle_scale = scale;
                let text = crate::l10n::t("Suggested scale: %1x (stars of %2 px, %3 frames).");
                let text = text.replace("%1", &scale.to_string()).replace("%2", &format!("{:.1}", s.fwhm));
                format!("{} {}", text.replace("%3", &s.frames.to_string()), crate::l10n::t(why))
            }
            None => crate::l10n::t("Register the frames first: the scale is chosen from the stars the registration measures.").to_string(),
        };
        self.log.push(line);
    }

    /// The first frame of the list is an undebayered colour one.
    pub(crate) fn first_is_mosaic(&self) -> bool {
        // drizzle takes the frames before their registration
        self.files.first().is_some_and(|f| frame_mosaic(std::path::Path::new(&self.frame_path(&f.0))).0)
    }

    /// The frames of the folder are undebayered colour ones, which a stack without drizzle would
    /// turn into a grey image crossed by the grid of the sensor.
    fn needs_debayer(&self) -> bool {
        self.seq.is_empty() && !self.drizzle && self.first_is_mosaic()
    }

    /// The stack would mix the colours of the sensor: undebayered frames, and nothing set to
    /// debayer them.
    pub(crate) fn mixes_the_mosaic(&self) -> bool {
        !self.drizzle && !(self.seq.is_empty() && self.debayer) && self.first_is_mosaic()
    }

    /// Goes back to the frames of the folder, debayered.
    pub(crate) fn debayer_the_folder(&mut self) {
        if !self.seq.is_empty() {
            self.seq.clear();
            self.list_frames();
        }
        self.debayer = true;
    }

    /// The files whose headers tell how the frames to stack were taken. Files of a format
    /// without a header are looked up as the run converted them.
    fn acquisition_files(&self) -> Vec<std::path::PathBuf> {
        let is_fits = |n: &str| {
            let n = n.to_ascii_lowercase();
            [".fit", ".fits", ".fts", ".fz"].iter().any(|e| n.ends_with(e))
        };
        let work = self.work_dir();
        let converted = if self.files.iter().all(|f| is_fits(&f.0)) {
            Vec::new()
        } else {
            seq_frames(std::path::Path::new(&work), &format!("{STACK_SEQ}_"))
        };
        self.files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.1 || self.filter == 0)
            .filter_map(|(i, f)| match converted.get(i) {
                Some(name) => Some(abs_from(&work, name).into()),
                None => is_fits(&f.0).then(|| self.frame_path(&f.0).into()),
            })
            .chain(self.nights.iter().flat_map(Night::files))
            .collect()
    }

    /// The sequences the run writes, which are cleared before it.
    pub(crate) fn written(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.seq.is_empty() {
            let own = format!("{STACK_SEQ}_");
            if self.debayer || self.fix_banding || self.fix_bad_lines {
                out.push(format!("pp_{own}"));
            }
            out.push(own);
        }
        if self.drizzle {
            let from = out.first().cloned().unwrap_or_else(|| self.unregistered().to_string());
            out.push(format!("{REGISTER_PREFIX}{from}"));
        }
        if !self.nights.is_empty() {
            out.push(format!("{NIGHTS_SEQ}_"));
        }
        out
    }

    /// The chosen sequence before its registration: drizzle registers the frames itself, and
    /// frames already resampled must not be resampled again.
    fn unregistered(&self) -> &str {
        let parent = self.seq.strip_prefix(REGISTER_PREFIX).unwrap_or(&self.seq);
        if seq_frames(std::path::Path::new(&self.work_dir()), parent).is_empty() { &self.seq } else { parent }
    }

    /// Why the run cannot start.
    pub fn script_error(&self) -> Option<String> {
        if !self.nights.is_empty() {
            let no = |what: &str| Some(crate::l10n::t(what).to_string());
            if !self.seq.starts_with(REGISTER_PREFIX) {
                return no(
                    "Only registered sequences (r_...) can be stacked together: register each night first, the later ones on an image of the first.",
                );
            }
            if self.drizzle || self.comet_enabled {
                return no("Drizzle and the comet alignment work on one night: turn them off, or remove the other nights.");
            }
            if self.q_enabled || self.weighting == 1 || self.weighting == 2 {
                return no(
                    "The quality filters and the weights by stars or FWHM need the registration data of one night: turn them off, or weight by noise.",
                );
            }
            if let Some(gone) = self.nights.iter().find(|n| n.files().is_empty()) {
                return Some(crate::l10n::t("The frames of %1 are no longer there.").replace("%1", &gone.path));
            }
        }
        let used = self.files.iter().filter(|x| x.1 || self.filter == 0).count();
        if self.nights.is_empty() && !self.files.is_empty() && used < 2 {
            return Some("select at least two frames to stack".into());
        }
        if self.output.trim().is_empty() {
            return Some(NO_OUTPUT.into());
        }
        if self.comet_enabled && !self.follows_comet() {
            return Some("Comet: set the first and the last position on two different frames first.".into());
        }
        let out = self.output_path();
        let out = std::path::Path::new(&out);
        let name = out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let taken =
            self.seq.is_empty() && out.parent() == Some(std::path::Path::new(&self.folder)) && self.files.iter().any(|f| f.0 == name);
        taken.then(|| format!("the result {name} is also one of the frames: save it to another folder"))
    }

    /// The engine `on_comborejection_changed`: the values, their labels and their range follow the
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

    /// The labels and the range of the two rejection values (the engine's spin buttons).
    pub fn rejection_rows(&self) -> (&'static str, &'static str, f64) {
        match self.rejection {
            1 => ("Percentile low:", "Percentile high:", 1.0),
            6 => ("Linear low:", "Linear high:", 10.0),
            7 => ("ESD Outliers:", "ESD Significance:", 1.0),
            _ => ("Sigma Low:", "Sigma High:", 10.0),
        }
    }

    /// The engine method words for the current parameters.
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
        let mut lines = vec![format!("cd {}", q(&self.folder))];
        let usual = self.work.trim().is_empty();
        let mut seq = if self.seq.is_empty() {
            let out = if usual { format!("-out={STACK_WORKDIR}") } else { q(&format!("-out={}", self.work_dir())) };
            lines.push(import_line(&self.folder, STACK_SEQ, &out));
            format!("{STACK_SEQ}_")
        } else if self.drizzle {
            self.unregistered().to_string()
        } else {
            self.seq.clone()
        };
        lines.push(if usual { format!("cd {STACK_WORKDIR}") } else { format!("cd {}", q(&self.work_dir())) });
        // The number of a frame in the sequence: frames the registration left out are missing
        // from the registered list but not from the one drizzle starts from.
        let all =
            if !self.seq.is_empty() && seq != self.seq { seq_frames(std::path::Path::new(&self.work_dir()), &seq) } else { Vec::new() };
        // The nights together: this one comes first, so its frames keep their numbers.
        if !self.nights.is_empty() {
            let mut words = vec![seq.clone()];
            words.extend(self.nights.iter().map(|n| q(&n.path)));
            lines.push(format!("merge {} {NIGHTS_SEQ}", words.join(" ")));
            seq = format!("{NIGHTS_SEQ}_");
        }
        let number = |i: usize| {
            let name = self.files.get(i).and_then(|f| f.0.strip_prefix(REGISTER_PREFIX));
            name.and_then(|n| all.iter().position(|a| a == n)).unwrap_or(i) + 1
        };
        // A sequence keeps the frames an earlier run left out.
        if !self.seq.is_empty() {
            let count = all.len().max(self.files.len()) + self.nights.iter().map(|n| n.frames).sum::<usize>();
            lines.push(format!("select {seq} 1 {}", count.max(1)));
        }
        for (i, (_, sel)) in self.files.iter().enumerate() {
            if !sel {
                lines.push(format!("unselect {seq} {} {}", number(i), number(i)));
            }
        }
        let setref = |seq: &str| self.reference.map(|r| format!("setref {seq} {}", number(r)));
        lines.extend(setref(&seq));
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
        if !prep.is_empty() && self.seq.is_empty() {
            lines.push(format!("calibrate {seq} {}", prep.join(" ")));
            seq = format!("pp_{seq}");
            // the new sequence takes the ticks of the frames, not the reference
            lines.extend(setref(&seq));
        }
        let comet = self.follows_comet();
        // The positions of the comet, as `register_comet` reads them: on frames already registered
        // they are among the stars, on the other ones they also follow the drift of the mount.
        let raw = if self.seq.starts_with(REGISTER_PREFIX) { "" } else { " -raw" };
        let at = |p: &CometPick| format!("-at={},{},{}", number(p.frame - 1), p.x, p.y);
        let comet_line = |seq: &str| format!("register_comet {seq} {} {}{raw}", at(&self.comet_a), at(&self.comet_b));
        // Drizzle: the weights the stack integrates are written by the registration stage, so
        // the window registers the sequence itself when the box is on, at the scale of the
        // window (the engine's registration: 1.0 by default; no `-upscale` is emitted for it).
        if self.drizzle {
            let mut words = vec!["-drizzle".to_string(), format!("-scale={}", self.drizzle_scale)];
            if self.drizzle_pixfrac > 0.0 {
                words.push(format!("-pixfrac={}", self.drizzle_pixfrac));
            }
            words.push(format!("-kernel={}", DRIZZLE_KERNELS[self.drizzle_kernel.min(DRIZZLE_KERNELS.len() - 1)]));
            let some = self.leaves_out();
            if comet {
                // The comet moves the registration before the frames are drizzled with it.
                lines.push(format!("register {seq} -2pass{}", if some { " -selected" } else { "" }));
                lines.extend(setref(&seq));
                lines.push(comet_line(&seq));
                lines.push(format!("seqapplyreg {seq} {}{}", words.join(" "), if some { " -filter-incl" } else { "" }));
            } else {
                // The registration takes every frame, and ticks the ones it registers.
                if some {
                    words.push("-selected".into());
                }
                lines.push(format!("register {seq} {}", words.join(" ")));
            }
            // The drizzle weights are named after the registered sequence, so that is the one the
            // stack integrates.
            seq = format!("{REGISTER_PREFIX}{seq}");
        } else if comet {
            // `register_comet` adds to the registration of the sequence, so frames that have none
            // yet are registered first: shifts only, which is what the stack applies, and without
            // writing a second set of frames.
            if !seq.starts_with(REGISTER_PREFIX) {
                lines.push(format!("register {seq} -2pass -transf=shift{}", if self.leaves_out() { " -selected" } else { "" }));
                // The two-pass registration elects a reference of its own.
                lines.extend(setref(&seq));
            }
            lines.push(comet_line(&seq));
        }
        lines.push(format!("stack {seq} {} {}", self.stack_words(), q(&format!("-out={}", self.output_path()))));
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
/// The labels of [`PLANET_ALIGN`].
const PLANET_ALIGN_LABELS: [&str; 2] = ["Planet", "Surface"];
/// Stacking engines of the multipoint stage (`planetarystacker -engine=`).
pub const PLANET_ENGINES: [&str; 2] = ["warp", "patch"];
/// The profiles of the window (`planetarystacker -profile=`): the planetary defaults, or the
/// solar ones (surface and the four shares).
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
/// the multipoint engine: alignment points, per-point searches, kept-frame percentage, the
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
    /// The exhaustive registration of the reference (`-exhaustive`): slower, the result of the
    /// reference planetary stacker; off, the fast profile.
    pub exhaustive: bool,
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
    /// Index of [`AP_SELECT`].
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
    /// Several shares stacked from one analysis (`-keeps=`), empty: the Keep share only.
    #[serde(default)]
    pub keeps: String,
    /// The frames are calibrated before the stack, with a master or a film of darks and of flats.
    #[serde(default)]
    pub calibrate: bool,
    #[serde(default)]
    pub dark: String,
    #[serde(default)]
    pub flat: String,
    pub output: String,
    pub log: Vec<String>,
    pub done: bool,
}

impl PlanetForm {
    pub fn new(folder: String) -> Self {
        let mut f = Self {
            // away from the frames: a second run would take it as one of them
            output: std::path::Path::new(&folder).join(RESULT_DIR).join("planet_stack.fit").display().to_string(),
            folder,
            files: Vec::new(),
            reference: None,
            align: 0,
            engine: 0,
            debayer: 0,
            keep: 20,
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
            exhaustive: false,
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
            keeps: String::new(),
            calibrate: false,
            dark: String::new(),
            flat: String::new(),
            log: Vec::new(),
            done: false,
        };
        f.scan();
        f
    }

    /// The profile of the window: the solar one aligns on the surface and stacks the four shares;
    /// the planetary one goes back to the planetary defaults.
    pub fn set_profile(&mut self, profile: usize) {
        self.profile = profile;
        if profile == 1 {
            self.engine = 0;
            self.align = 1;
            self.keeps = SOLAR_SHARES.into();
        } else {
            self.align = 0;
            self.keeps.clear();
            self.ap_select = 0;
        }
    }

    /// The files Start writes: one per share when several are stacked.
    pub fn output_paths(&self) -> Vec<String> {
        let base = self.output_path();
        let shares: Vec<&str> = self.keeps.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if shares.len() < 2 {
            return vec![base];
        }
        let path = std::path::Path::new(&base);
        let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_else(|| "fit".into());
        let stem = base.strip_suffix(&format!(".{ext}")).unwrap_or(&base).to_string();
        shares.iter().map(|s| format!("{stem}_{s}pct.{ext}")).collect()
    }

    /// The map of the alignment points "Show Alignment Points" writes.
    pub fn ap_map_path(&self) -> String {
        abs_from(&self.folder, &format!("{RESULT_DIR}/planet_aps.fit"))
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
        use astrot_seq::convert::{FolderImages, folder_images};
        let folder = std::path::Path::new(&self.folder);
        // the capture the window imports is not one of the folder
        let mut names: Vec<String> = astrot_core::disk::entries(folder)
            .iter()
            .filter_map(|p| p.file_name()?.to_str().map(str::to_string))
            .filter(|n| is_capture(n) && !n.to_ascii_lowercase().starts_with(PLANET_SEQ))
            .collect();
        // the frames are the ones `link` numbers: without the results of earlier stacks
        if let (FolderImages::Fits, frames) = folder_images(folder) {
            // the files the window calibrates for itself are not frames: they go before every run
            let own = [PLANET_SEQ.to_string(), format!("pp_{PLANET_SEQ}")];
            names.extend(frames.into_iter().filter(|n| !own.iter().any(|o| n.to_ascii_lowercase().starts_with(o.as_str()))));
        }
        names.sort_by(|a, b| astrot_seq::convert::natural_cmp(a, b));
        // One capture is stacked at a time: with several in the folder the first one has the tick.
        let first = names.iter().position(|n| is_capture(n));
        self.files = names.into_iter().enumerate().map(|(i, n)| (!is_capture(&n) || Some(i) == first, n)).map(|(on, n)| (n, on)).collect();
        self.reference = None;
    }

    /// 1-based index of the row in the frames `link` numbers (captures are not linked).
    pub fn fits_rank(&self, row: usize) -> Option<usize> {
        if row >= self.files.len() || is_capture(&self.files[row].0) {
            return None;
        }
        Some(self.files[..row].iter().filter(|(n, _)| !is_capture(n)).count() + 1)
    }

    /// The capture to import: the SER or AVI with a tick, when there is only one.
    pub fn capture(&self) -> Option<&str> {
        let caps = self.captures();
        (caps.len() == 1).then(|| caps[0])
    }

    /// The captures with a tick.
    fn captures(&self) -> Vec<&str> {
        self.files.iter().filter(|(n, on)| *on && is_capture(n)).map(|(n, _)| n.as_str()).collect()
    }

    /// Reads the frames again before a run, which numbers the files that are there now.
    fn refresh(&mut self) {
        let old = self.files.clone();
        let reference = self.reference.and_then(|i| old.get(i)).map(|f| f.0.clone());
        self.scan();
        let ticked: std::collections::HashMap<&str, bool> = old.iter().map(|o| (o.0.as_str(), o.1)).collect();
        for f in &mut self.files {
            f.1 = ticked.get(f.0.as_str()).copied().unwrap_or(true);
        }
        self.reference = reference.and_then(|n| self.files.iter().position(|f| f.0 == n));
    }

    /// Options of the `planetarystacker` line, one per control of the window.
    pub fn command_words(&self) -> String {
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
        if self.exhaustive {
            w.push("-exhaustive".into());
        }
        if self.force32 {
            w.push("-32b".into());
        }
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
        let shares: Vec<&str> = self.keeps.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if !shares.is_empty() {
            w.push(format!("-keeps={}", shares.join(",")));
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
        if self.captures().len() > 1 {
            return Some("One capture at a time: leave the tick on a single SER or AVI file".into());
        }
        if self.output.trim().is_empty() {
            return Some(NO_OUTPUT.into());
        }
        if self.capture().is_none() && !self.files.is_empty() {
            if self.files.iter().filter(|(n, on)| *on && !is_capture(n)).count() < 2 {
                return Some("select at least two frames to stack".into());
            }
            let out = std::path::PathBuf::from(self.output_path());
            let name = out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if out.parent() == Some(std::path::Path::new(&self.folder)) && self.files.iter().any(|f| f.0 == name) {
                return Some(format!("the result {name} is also one of the frames: save it to another folder"));
            }
        }
        if !(1..=100).contains(&self.keep) {
            return Some("Keep must be between 1 and 100".into());
        }
        if self.engine != 0 && self.derot {
            return Some("The rotation of the disc needs the Warp engine".into());
        }
        if self.derot && self.derot_step == 0.0 && !(self.derot_period > 0.0 && self.derot_interval > 0.0) {
            return Some(
                "Derotation needs the rotation of the disc: set a step in degrees per frame, or a period together with its interval".into(),
            );
        }
        if self.half_box <= 0 || self.search_width <= 0 || self.search_global <= 0 {
            return Some("The box and search sizes must be positive".into());
        }
        if self.ap_select == 3 && (self.roi[2] < 16 || self.roi[3] < 16 || self.roi[0] < 0 || self.roi[1] < 0) {
            return Some("The manual ROI needs its corner and a size of 16 pixels at least".into());
        }
        let shares: Vec<&str> = self.keeps.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if shares.iter().any(|s| !s.parse::<f64>().is_ok_and(|v| (0.1..=100.0).contains(&v))) {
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
        let seq = if self.calibrates() {
            let mut words = String::new();
            for (kind, file, norm) in [("dark", &self.dark, "-nonorm"), ("flat", &self.flat, "-norm=mul")] {
                if file.trim().is_empty() {
                    continue;
                }
                let mut master = abs_from(&self.folder, file.trim());
                if is_capture(&master) {
                    // a film of darks or of flats: its frames make the master
                    let film = format!("{PLANET_SEQ}_{kind}");
                    lines.push(format!("import {film} {} -16b", q(&format!("-from={master}"))));
                    lines.push(format!("stack {film} rej 3 3 {norm} -out={film}_master"));
                    master = format!("{film}_master");
                }
                words += &format!(" {}", q(&format!("-{kind}={master}")));
            }
            // the tint of the light of the flats stays out of a colour film
            if self.capture_is_mosaic() && !self.flat.trim().is_empty() {
                words += " -cfa -equalize_cfa";
            }
            // one file for all the frames, not one for each
            lines.push(format!("calibrate {seq}{words} -fitseq"));
            format!("pp_{seq}")
        } else {
            seq
        };
        lines.push(format!("planetarystacker {seq} {} {}", self.command_words(), q(&format!("-out={}", self.output_path()))));
        lines.push(format!("cd {}", q(&self.folder)));
        lines
    }

    /// The frames are calibrated before the stack.
    fn calibrates(&self) -> bool {
        self.calibrate && !(self.dark.trim().is_empty() && self.flat.trim().is_empty())
    }

    /// The capture is a film of undebayered colour frames.
    fn capture_is_mosaic(&self) -> bool {
        self.capture()
            .and_then(|c| astrot_io::ser::SerReader::open(abs_from(&self.folder, c)).ok())
            .is_some_and(|r| r.header().color.bayer_pattern().is_some())
    }

    /// Removes the calibrated frames and the films of the masters, which a run no longer needs.
    fn clear_calibration(&self) {
        for dir in [self.folder.clone(), self.work_dir()] {
            let dir = std::path::Path::new(&dir);
            for name in [format!("pp_{PLANET_SEQ}"), format!("{PLANET_SEQ}_dark"), format!("{PLANET_SEQ}_flat")] {
                clear_seq(dir, &name);
            }
        }
    }

    /// Removes the sequences of an earlier run from the folder and from the work folder.
    fn clear_run(&self) {
        let dir = std::path::Path::new(&self.folder);
        clear_links_of(dir, PLANET_SEQ);
        clear_links_of(std::path::Path::new(&self.work_dir()), PLANET_SEQ);
        self.clear_calibration();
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

fn yes() -> bool {
    true
}

/// State of the Image Calibration window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrepForm {
    pub bias: String,
    pub dark: String,
    pub flat: String,
    /// The folder [`PrepForm::match_masters`] looks in.
    #[serde(default)]
    pub masters_dir: String,
    /// The lights whose masters were already looked for.
    #[serde(skip)]
    pub searched: Option<String>,
    pub use_bias: bool,
    pub use_dark: bool,
    pub use_flat: bool,
    pub dark_optim: bool,
    pub bias_value: i64,
    /// The reference "Fix banding" check box: `calibrate -fixbanding` (sensor fixes, GPL the reference).
    #[serde(default)]
    pub fix_banding: bool,
    /// The reference "Fix bad lines" check box: `calibrate -bad_lines` (sensor fixes, GPL the reference).
    #[serde(default)]
    pub bad_lines: bool,
    /// The reference "Fix X-Trans" check box: `calibrate -fix_xtrans` (the engine, fixed AF pixels).
    #[serde(default)]
    pub fix_xtrans: bool,
    /// The reference "Dark for Flat" (optional master): the flat is calibrated with it first, with a
    /// the engine `calibrate_single -dark=` pre-step writing `df_<name>.fit` in the work folder.
    #[serde(default)]
    pub darkflat: String,
    /// The reference "Pedestal" (ADU added with the dark subtraction): the engine's documented negative-bias
    /// pedestal (`-bias="=-p"`, the "not excluding all neg values here to allow defining a
    /// pedestal" branch of `process_calibrate`) keeps the addition before the flat division,
    /// where the reference applies it. Mutually exclusive with a real bias master or level.
    #[serde(default)]
    pub pedestal: f64,
    /// The reference Debayer "Pattern" combo: index in [`DEBAYER_PATTERNS`], applied with
    /// `set debayer.pattern=` before `calibrate -debayer`.
    #[serde(default)]
    pub bayer_pattern: usize,
    /// The reference Debayer "Algorithm" combo: index in [`DEBAYER_ALGOS`]. Super Pixel is refused: the engine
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
    /// The light frames picked one by one (the reference "Add Files..."); empty: the whole folder.
    #[serde(default)]
    pub lights: Vec<String>,
    /// The frames picked for a master that is being created, as (kind, path).
    #[serde(default)]
    pub sources: Vec<(String, String)>,
    /// The lights are undebayered colour frames.
    #[serde(default)]
    pub cfa: bool,
    /// The lights [`PrepForm::detect`] has read.
    #[serde(default)]
    pub detected: Option<String>,
    /// The master dark still holds the bias, as a stack of dark frames does.
    #[serde(default = "yes")]
    pub dark_has_bias: bool,
    /// A master flat created here with its bias (or dark) already taken off.
    #[serde(default)]
    pub flat_done: String,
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
            masters_dir: String::new(),
            searched: None,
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
            debayer_algo: 3,
            prefix: "pp_".into(),
            cfa_equalize: false,
            debayer: false,
            cosmetic: true,
            hot_sigma: 3.0,
            cold_sigma: 0.0,
            lights_folder: folder,
            lights: Vec::new(),
            sources: Vec::new(),
            cfa: false,
            detected: None,
            dark_has_bias: true,
            flat_done: String::new(),
            output_dir: String::new(),
            log: Vec::new(),
        }
    }

    /// The first of the lights.
    pub(crate) fn first_light(&self) -> Option<String> {
        self.lights.first().cloned().or_else(|| {
            let dir = std::path::Path::new(&self.lights_folder);
            astrot_seq::convert::folder_images(dir).1.first().map(|n| dir.join(n).display().to_string())
        })
    }

    /// The file of the master `name` of the window.
    pub(crate) fn master_path(&self, name: &str) -> String {
        abs_from(&self.lights_folder, name.trim())
    }

    /// Reads the first light when the lights have changed: undebayered colour frames turn the
    /// colour options on, as in the scripts for these cameras, and the other ones turn them off.
    pub fn detect(&mut self) {
        let key = self.lights.first().unwrap_or(&self.lights_folder).clone();
        if self.detected.as_ref() == Some(&key) {
            return;
        }
        if let Some(path) = self.first_light() {
            let (cfa, pattern) = frame_mosaic(std::path::Path::new(&path));
            self.cfa = cfa;
            self.debayer = cfa;
            self.cfa_equalize = cfa;
            self.bayer_pattern = pattern.unwrap_or(self.bayer_pattern);
        }
        self.detected = Some(key);
    }

    /// The bias comes off the lights only when the master dark does not hold it already (or when
    /// the dark is scaled, which works on a dark without its bias).
    fn bias_on_lights(&self) -> bool {
        !(self.use_dark && !self.dark.trim().is_empty() && !self.dark_optim && self.dark_has_bias)
    }

    /// Whether a bias given in the window is kept off the lights.
    pub fn bias_left_out(&self) -> bool {
        self.use_bias && (self.bias_value != 0 || !self.bias.trim().is_empty()) && !self.bias_on_lights()
    }

    /// Compares the levels of the two masters, to know whether the dark still holds the bias.
    pub fn measure_dark(&mut self) {
        self.dark_has_bias = true;
        if !self.use_dark || !self.use_bias || self.dark.trim().is_empty() {
            return;
        }
        let level = |p: &str| master_level(&abs_from(&self.lights_folder, p.trim()));
        let bias = if self.bias_value != 0 {
            Some(self.bias_value as f32 / 65535.0)
        } else if self.bias.trim().is_empty() {
            None
        } else {
            level(&self.bias)
        };
        if let Some(bias) = bias
            && let Some(dark) = level(&self.dark)
        {
            self.dark_has_bias = dark >= 0.5 * bias;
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

    /// The reference option combinations the engine cannot express, refused before any line runs.
    pub fn script_error(&self) -> Option<String> {
        let odd = |c: char| c.is_whitespace() || c.is_control() || "\\/:*?\"<>|".contains(c);
        if self.prefix.is_empty() || self.prefix.contains(odd) || self.prefix.starts_with(REGISTER_PREFIX) {
            return Some("The prefix needs at least one letter, no spaces or / \\ : * ? \" < > |, and cannot start with r_, which marks the registered frames".into());
        }
        if self.debayer && self.debayer_algo == 2 {
            return Some("Super Pixel cannot be used in the calibration: choose RCD, Bilinear or VNG".into());
        }
        if self.pedestal != 0.0 && self.use_bias && (self.bias_value != 0 || !self.bias.is_empty()) {
            return Some("The pedestal cannot be used together with a bias: clear one of the two".into());
        }
        None
    }

    /// The name of the flat of the pre-step, without the extension, which is the one of the settings.
    pub fn darkflat_flat_name(&self) -> String {
        let stem = std::path::Path::new(self.flat.trim()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        format!("df_{stem}")
    }

    pub fn script(&self) -> Vec<String> {
        let base = &self.lights_folder;
        let work = self.work_dir();
        let mut pre = Vec::new();
        // The reference "Dark for Flat": flat -= darkflat before the light calibration. the engine's
        // `calibrate_single` performs exactly that subtraction and writes the master flat in
        // the working folder, where the following `calibrate` picks it up as `-flat=`.
        let flat_arg = if !self.darkflat.trim().is_empty() && !self.flat.trim().is_empty() && self.flat != self.flat_done {
            pre.push(format!(
                "calibrate_single {} {} -prefix=df_",
                q(&abs_from(base, &self.flat)),
                q(&format!("-dark={}", abs_from(base, &self.darkflat)))
            ));
            self.darkflat_flat_name()
        } else {
            abs_from(base, &self.flat)
        };
        // The reference Debayer group: the engine reads the same pattern/interpolation preferences of
        // `calibrate -debayer` through `set` (`debayer.pattern` 0..7, `debayer.interpolation`
        // 0/1 in the engine's enum; the reference's Bilinear and VNG are exactly those two values).
        if self.debayer {
            pre.push(format!("set debayer.pattern={}", self.bayer_pattern.min(DEBAYER_PATTERNS.len() - 1)));
            pre.push(format!("set debayer.interpolation={}", DEBAYER_VALUES[self.debayer_algo.min(3)]));
        }
        let mut cal = format!("calibrate {STACK_SEQ}_");
        if self.use_bias {
            let level = self.bias_on_lights();
            if self.bias_value != 0 && level {
                cal.push_str(&format!(" \"-bias=={}\"", self.bias_value));
            } else if !self.bias.is_empty() && level {
                cal.push_str(&format!(" {}", q(&format!("-bias={}", abs_from(base, &self.bias)))));
            }
        }
        // The engine's pedestal: subtracting a negative bias level adds it, before the flat
        // division, exactly where the reference adds its pedestal.
        if self.pedestal != 0.0 && !cal.contains("-bias=") {
            cal.push_str(&format!(" \"-bias==-{}\"", self.pedestal));
        }
        if self.use_dark && !self.dark.is_empty() {
            let mut dark = abs_from(base, &self.dark);
            // Scaling a dark that holds the bias would scale the bias too: it comes off first.
            if self.dark_optim && self.dark_has_bias && self.use_bias && (self.bias_value != 0 || !self.bias.is_empty()) {
                let bias = if self.bias_value != 0 { format!("={}", self.bias_value) } else { abs_from(base, &self.bias) };
                pre.push(format!("calibrate_single {} {} -prefix=nb_", q(&dark), q(&format!("-bias={bias}"))));
                let stem = std::path::Path::new(self.dark.trim()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                dark = format!("nb_{stem}");
            }
            cal.push_str(&format!(" {}", q(&format!("-dark={dark}"))));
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
                cal.push_str(" -equalize_cfa");
            }
        }
        // The neighbours of a pixel of a colour sensor are two pixels away: without this a hot
        // pixel takes the value of the other colours.
        if cal.contains(" -equalize_cfa") || (cal.contains(" -cc=") && (self.cfa || self.debayer)) {
            cal.push_str(" -cfa");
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
            vec![format!("cd {}", q(base)), import_line(base, STACK_SEQ, &q(&format!("-out={work}"))), format!("cd {}", q(&work))];
        lines.extend(pre);
        lines.push(cal);
        lines.push(format!("cd {}", q(base)));
        lines
    }
}

/// `FormatDto` of the y axis labels of the Analysis plot (two decimals like the reference's 2-decimal
/// percentage labels elsewhere; the plot itself draws raw values).
/// `RegistrationDialog` ("Image Registration", 900 x 700): the sequence of the folder, the
/// reference and the settings of the star alignment. The run is the `register` of the engine on
/// the linked sequence; the table reads back what it measured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegisterForm {
    pub folder: String,
    /// The sequence to register in the working folder; empty: the images of the folder.
    #[serde(default)]
    pub seq: String,
    /// The calibrated sequences of the working folder, for the "Frames:" list.
    #[serde(default)]
    pub steps: Vec<String>,
    pub files: Vec<String>,
    pub reference: Option<usize>,
    pub selected_row: Option<usize>,
    pub sigma: f64,
    pub min_stars: i64,
    pub max_stars: i64,
    pub allow_rotation: bool,
    pub high_precision: bool,
    pub output_dir: String,
    /// An image outside the sequence to align the frames on; empty: a frame of the sequence.
    #[serde(default)]
    pub external: String,
    /// The frames of the folder are undebayered colour ones: they are debayered first, because a
    /// registration would mix the colours of their pixels.
    #[serde(default)]
    pub debayer: bool,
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
            seq: String::new(),
            steps: Vec::new(),
            files: Vec::new(),
            reference: None,
            selected_row: None,
            // the detection and the match of the `register` command
            sigma: 5.0,
            min_stars: 10,
            max_stars: 2000,
            allow_rotation: true,
            high_precision: true,
            output_dir: String::new(),
            external: String::new(),
            debayer: false,
            log: Vec::new(),
            summary: String::new(),
            results: Vec::new(),
            progress: 0.0,
        }
    }

    pub fn work_dir(&self) -> String {
        if self.output_dir.trim().is_empty() { STACK_WORKDIR.to_string() } else { self.output_dir.trim().to_string() }
    }

    pub(crate) fn work_path(&self) -> std::path::PathBuf {
        std::path::Path::new(&self.folder).join(self.work_dir())
    }

    /// The file of the frame `name` of the list.
    pub(crate) fn frame_path(&self, name: &str) -> String {
        let dir = if self.seq.is_empty() { std::path::PathBuf::from(&self.folder) } else { self.work_path() };
        dir.join(name).display().to_string()
    }

    /// The name of the sequence the run registers.
    pub(crate) fn seq_name(&self) -> String {
        match (self.seq.is_empty(), self.debayer) {
            (true, true) => format!("pp_{STACK_SEQ}_"),
            (true, false) => format!("{STACK_SEQ}_"),
            _ => self.seq.clone(),
        }
    }

    /// `RegistrationDialog::onLoadSequence`: the calibrated frames when there are some, else the
    /// images of the folder.
    pub fn scan(&mut self) {
        if let Some(work) = work_of(&self.folder, &self.output_dir, &std::path::Path::new(&self.folder).join(STACK_WORKDIR))
            && work != self.output_dir
        {
            self.log.extend((!work.is_empty()).then(|| script_line(&work)));
            self.output_dir = work;
        }
        self.steps = steps_in(&self.work_path());
        self.steps.retain(|s| !s.starts_with(REGISTER_PREFIX));
        self.seq = self.steps.first().cloned().unwrap_or_default();
        self.list_frames();
    }

    /// The frames of the chosen sequence, in the order the engine numbers them.
    pub fn list_frames(&mut self) {
        self.files = if self.seq.is_empty() {
            astrot_seq::convert::folder_images(std::path::Path::new(&self.folder)).1
        } else {
            seq_frames(&self.work_path(), &self.seq)
        };
        self.debayer = self.seq.is_empty() && self.files.first().is_some_and(|f| frame_mosaic(std::path::Path::new(&self.frame_path(f))).0);
        self.reference = None;
        self.selected_row = None;
        self.results.clear();
        self.summary = format!("{} images loaded", self.files.len());
        self.progress = 0.0;
    }

    /// Reads the frames again before a run, which numbers the files that are there now.
    fn refresh(&mut self) {
        let old = std::mem::take(&mut self.files);
        let (reference, results, summary) = (self.reference, std::mem::take(&mut self.results), std::mem::take(&mut self.summary));
        self.list_frames();
        if self.files == old {
            (self.results, self.summary) = (results, summary);
        }
        self.reference = reference.and_then(|i| old.get(i)).and_then(|n| self.files.iter().position(|f| f == n));
    }

    /// The file of the external reference.
    fn external_path(&self) -> Option<String> {
        let name = self.external.trim();
        (!name.is_empty()).then(|| abs_from(&self.folder, name))
    }

    /// Why the run cannot start: the external reference has to be a FITS image.
    fn script_error(&self) -> Option<String> {
        let path = self.external_path()?;
        astrot_fits::read_metadata(&path)
            .is_err()
            .then(|| crate::l10n::t("The external reference is not a FITS image that can be read: %1").replace("%1", &path))
    }

    /// `onAutoFindReference`: the frame with the most stars of the last run, the first one before.
    pub fn auto_reference(&mut self) {
        let best = self.results.iter().enumerate().filter_map(|(i, r)| r.map(|r| (i, r.2))).max_by_key(|(_, stars)| *stars).map(|(i, _)| i);
        self.reference = best.or(if self.files.is_empty() { None } else { Some(0) });
    }

    pub fn script(&self) -> Vec<String> {
        let wd = self.work_dir();
        let seq = self.seq_name();
        let mut lines = vec![format!("cd {}", q(&self.folder))];
        if self.seq.is_empty() {
            lines.push(import_line(&self.folder, STACK_SEQ, &q(&format!("-out={wd}"))));
        }
        lines.push(format!("cd {}", q(&wd)));
        if self.seq.is_empty() && self.debayer {
            lines.push(format!("calibrate {STACK_SEQ}_ -debayer"));
        }
        if let Some(r) = self.reference {
            lines.push(format!("setref {seq} {}", r + 1));
        }
        // The detection threshold of the dialog counts sigmas of the background; the star finder
        // of the engine multiplies its own by five.
        lines.push(format!("setfindstar -sigma={}", self.sigma / 5.0));
        let transf = if self.allow_rotation { "homography" } else { "shift" };
        let external = match self.external_path() {
            Some(p) => format!(" {}", q(&format!("-extref={p}"))),
            None => String::new(),
        };
        lines.push(format!(
            "register {seq} -transf={transf} -minpairs={} -maxstars={} -interp={}{external}",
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
        let path = self.work_path().join(format!("{}.seq", self.seq_name()));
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

/// The smart telescopes the Stacking window knows, with their scripts, by the kind
/// [`smart_telescope`] gives (1, 2...).
pub(crate) const SMART_SCRIPTS: [(&str, &str); 2] = [("Seestar", "Seestar_Preprocessing.atsf"), ("DWARF", "Dwarf_Preprocessing.atsf")];

/// The smart telescope that took the frames of `folder`, read in the header of its first FITS
/// file (`TELESCOP`, `INSTRUME`, `CREATOR`, `CAMERA`): 1 a Seestar, 2 a DWARF, 0 another one;
/// with the number of JPG files of the folder, which the conversion would take as frames too.
pub(crate) fn smart_telescope(folder: &std::path::Path) -> (usize, usize) {
    let mut fits: Vec<std::path::PathBuf> = Vec::new();
    let mut jpgs = 0;
    for path in astrot_core::disk::entries(folder) {
        let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
        match ext.as_str() {
            "fit" | "fits" | "fts" | "fz" => fits.push(path),
            "jpg" | "jpeg" => jpgs += 1,
            _ => {}
        }
    }
    fits.sort();
    let Some(first) = fits.first() else { return (0, jpgs) };
    let Ok((meta, ..)) = astrot_fits::read_metadata(first) else { return (0, jpgs) };
    let kind = match astrot_engine::frames::smart_of(&meta) {
        Some(astrot_engine::frames::Smart::Seestar) => 1,
        Some(astrot_engine::frames::Smart::Dwarf) => 2,
        None => 0,
    };
    (kind, jpgs)
}

impl AstroTApp {
    /// The Script Runner on a script of the application, by its name.
    pub(crate) fn open_script_named(&mut self, script: &str) -> bool {
        let Some((_, path)) = self.scan_scripts().into_iter().find(|(name, _)| name.eq_ignore_ascii_case(script)) else {
            self.session.log(crate::session::LogLevel::Error, format!("The script {script} was not found."));
            return false;
        };
        self.open_script_file(&path);
        true
    }

    /// The Script Runner on the script of a smart telescope, set to the frames of `folder`: the
    /// script enters that folder instead of `lights`, so its results land beside it.
    fn open_smart_script(&mut self, script: &str, folder: &str) {
        if !self.open_script_named(script) {
            return;
        }
        if let Some(w) = self.state.windows.iter_mut().find(|w| matches!(w.kind, WindowKind::ScriptRunner(_)))
            && let WindowKind::ScriptRunner(r) = &mut w.kind
        {
            let target = format!("cd \"{}\"", astrot_core::paths::native_text(folder));
            r.text =
                r.text.lines().map(|l| if l.trim() == "cd lights" { target.as_str() } else { l }).collect::<Vec<_>>().join("\n") + "\n";
        }
    }
}

/// `SimplePlotWidget` port for the Analysis tab: dark plot area with (60,60,60) grid lines,
/// a (0,120,215) polyline, white radius-2 dots, red radius-4 dots on selected images. Clicking a
/// dot (nearest within 100 px, the reference's pick radius) mirrors `pointSelected` into the images-table
/// row selection.
pub(crate) fn draw_series_plot(ui: &mut egui::Ui, series: &[(f64, f64)], selected: &[bool], table_sel: &mut Option<usize>) {
    let bg = Color32::from_rgb(30, 30, 30);
    let gridc = Color32::from_rgb(60, 60, 60);
    let linec = Color32::from_rgb(0, 120, 215);
    let pointc = Color32::WHITE;
    let selc = Color32::from_rgb(255, 0, 0);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 240.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_rgb(40, 40, 40));
    let (left, bottom, top, right) = (62.0, 26.0, 22.0, 8.0);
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
            egui::FontId::monospace(crate::theme::TEXT),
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
        egui::FontId::proportional(crate::theme::TEXT),
        Color32::from_rgb(200, 200, 200),
    );
    painter.text(
        egui::pos2(rect.center().x, rect.max.y - 2.0),
        egui::Align2::CENTER_BOTTOM,
        crate::l10n::t("Frame #"),
        egui::FontId::proportional(crate::theme::TEXT),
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
    if response.clicked()
        && let Some((i, _)) = nearest
    {
        *table_sel = Some(i);
    }
}

/// Analysis tab of the Stacking window (`StackingDialog::setupPlotTab` + `updatePlot`):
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
            // each channel on its own: the frames of a colour camera would be all green
            let options =
                astrot_stretch::display::DisplayOptions { linked: false, max_width: 1024, max_height: 1024, ..Default::default() };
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
                crate::l10n::t("1. Choose the first frame, click 'Pick First', then click the comet center.\n2. Choose the last frame, click 'Pick Last', then click the comet center.\n3. Click 'Compute Comet Shifts' to interpolate the motion of the comet."),
            );
            let frames = f.files.len().max(1);
            f.comet_view = f.comet_view.clamp(1, frames);
            ui.horizontal(|ui| {
                ui.label(crate::l10n::t("Frame:"));
                ui.add(egui::DragValue::new(&mut f.comet_view).range(1..=frames).speed(1.0).fixed_decimals(0));
                if tip(ui.selectable_label(f.comet_pick == Some(0), crate::l10n::t("Pick First")), "Pick First").clicked() {
                    f.comet_pick = Some(0);
                }
                if tip(ui.selectable_label(f.comet_pick == Some(1), crate::l10n::t("Pick Last")), "Pick Last").clicked() {
                    f.comet_pick = Some(1);
                }
            });
            let status = match f.comet_set {
                [false, false] => crate::l10n::t("Status: No comet positions set.").to_string(),
                [true, false] => crate::l10n::t("Status: First position set (frame %1).").replace("%1", &f.comet_a.frame.to_string()),
                [false, true] => crate::l10n::t("Status: Last position set (frame %1).").replace("%1", &f.comet_b.frame.to_string()),
                [true, true] => crate::l10n::t("Status: First (frame %1) and Last (frame %2) positions set.")
                    .replace("%1", &f.comet_a.frame.to_string())
                    .replace("%2", &f.comet_b.frame.to_string()),
            };
            ui.label(RichText::new(status).color(t.status_text));
            if let Some(name) = f.files.get(f.comet_view - 1).map(|x| x.0.clone()) {
                let path = f.frame_path(&name);
                if let Some((tex, shown, full)) = self.comet_preview(ui, id, &path) {
                    let room = egui::vec2(ui.available_width(), 300.0);
                    let s = (room.x / shown[0] as f32).min(room.y / shown[1] as f32).min(1.0);
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(shown[0] as f32, shown[1] as f32) * s, egui::Sense::click());
                    ui.painter().image(tex, rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
                    let to_screen = |p: &CometPick| {
                        egui::pos2(
                            rect.left() + (p.x as f32 / full[0] as f32) * rect.width(),
                            rect.top() + (p.y as f32 / full[1] as f32) * rect.height(),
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
                        // rows counted from the top of the frame as it is shown
                        let y = ((pos.y - rect.top()) / rect.height() * full[1] as f32) as f64;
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
            tip(ui.checkbox(&mut f.comet_enabled, crate::l10n::t("Align on the comet")), "Align on the comet");
        });
    }
}

fn analysis_tab(ui: &mut egui::Ui, f: &mut StackingForm, id: u64) {
    if !matches!(&f.plot, Some((m, c, _)) if *m == f.plot_metric && *c == f.run_counter) {
        let seq = if f.seq.is_empty() { format!("{STACK_SEQ}_") } else { f.seq.clone() };
        let series = plot_series(&std::path::Path::new(&f.work_dir()).join(format!("{seq}.seq")), f.plot_metric);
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
                        crate::qt::menu_pick(ui, &mut f.plot_metric, i, crate::l10n::t(name));
                    }
                });
        });
        match &f.plot {
            Some((_, _, Some(series))) if !series.is_empty() => {
                let metric = STACK_METRICS[f.plot_metric];
                ui.label(crate::l10n::t("%1 vs Frame").replace("%1", crate::l10n::t(metric)));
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
            // the frame reaches the right edge whatever its rows take
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(crate::l10n::t(title)).strong().color(t.text));
            ui.add_space(2.0);
            add(ui);
        },
    );
}

/// A height measured in the frame before and kept under `key`; `first` until there is one.
pub(crate) fn measured(ui: &egui::Ui, key: egui::Id, first: f32) -> f32 {
    ui.data(|d| d.get_temp(key)).unwrap_or(first)
}

/// Keeps the height `now` under `key` ([`crate::qt::remember_size`]).
pub(crate) fn measure(ui: &egui::Ui, key: egui::Id, now: f32) {
    crate::qt::remember_size(ui, key, now);
}

/// The smallest height of the console of [`progress_column`].
const CONSOLE_MIN: f32 = 72.0;

/// The height of the console and the buttons of [`progress_column`] when the console is at its smallest.
fn progress_min(ui: &egui::Ui, key: (&str, u64)) -> f32 {
    measured(ui, egui::Id::unique(("progress.bar", key)), 90.0) + CONSOLE_MIN
}

/// The rooms of two columns side by side, the first with the share `left` of the width.
fn two_rooms(ui: &egui::Ui, left: f32) -> [egui::UiBuilder; 2] {
    let full = ui.available_rect_before_wrap();
    let gap = ui.spacing().item_spacing.x;
    let x = (full.min.x + (full.width() - gap) * left).round();
    let first = egui::Rect::from_min_max(full.min, egui::pos2(x, full.max.y));
    let second = egui::Rect::from_min_max(egui::pos2(x + gap, full.min.y), full.max);
    [egui::UiBuilder::new().max_rect(first).id_salt("first"), egui::UiBuilder::new().max_rect(second).id_salt("second")]
}

/// How many columns the parameters take in `ui`: two, or one where two are too narrow.
fn columns_across(ui: &egui::Ui) -> usize {
    if ui.available_width() < 560.0 { 1 } else { 2 }
}

/// The columns, as many as `groups` at most, that leave each group of labels its longest name and
/// `value` px for the control after it.
pub(crate) fn columns_for(ui: &egui::Ui, groups: &[&[&str]], value: f32) -> usize {
    let gap = ui.spacing().item_spacing.x;
    let need = groups.iter().map(|g| labels_width(ui, g)).fold(0.0, f32::max) + value + gap;
    (((ui.available_width() + gap) / (need + gap)) as usize).clamp(1, groups.len())
}

/// The width of the longest of `labels`, for the rows of [`field`].
pub(crate) fn labels_width(ui: &egui::Ui, labels: &[&str]) -> f32 {
    labels.iter().map(|l| crate::qt::text_width(ui, crate::l10n::t(l))).fold(0.0, f32::max).ceil()
}

/// What the controls of the stacking windows do, by their label: the text shown under the pointer.
const TIPS: &[(&str, &str)] = &[
    ("Color profile:", "The color profile the images are worked in"),
    ("Convert profiles:", "What to do when an image has a color profile different from the one of the workspace"),
    ("Display stretch:", "How an image is shown when it is opened: its data do not change"),
    ("Best frames:", "The percentage of the sharpest frames Planet Stacking keeps"),
    ("Threads (0 = all cores):", "How many threads the calculations use; 0 uses all the cores of the processor"),
    ("Save format:", "The bits of each value in the FITS files that are saved"),
    ("Scripts folder:", "Another folder whose scripts appear in Run Script"),
    ("Method:", "How the values a pixel has in the frames become one: Mean keeps the most signal, the others are for special cases"),
    ("Rejection:", "How the values that do not belong to the image are left out: satellites, planes, cosmic rays"),
    ("low", "Limit for the values darker than the others: a lower number leaves out more of them"),
    ("high", "Limit for the values brighter than the others, such as satellite trails: a lower number leaves out more of them"),
    ("ESD Outliers:", "Largest share of the frames that can be left out for each pixel"),
    ("ESD Significance:", "Probability of leaving out a good value: a higher number leaves out more"),
    ("Normalization:", "Brings the background of all the frames to the same level before they are combined"),
    ("Weighting:", "Gives more importance to the better frames, judged by the measure you choose"),
    ("Kernel:", "Shape used to spread each pixel on the larger grid: square suits most cases"),
    ("Feather blending:", "Fades the edges of each frame over this many pixels, to hide the joins of a mosaic"),
    ("32-bit output", "Saves the result in 32 bit, with all the shades of the stack: larger files, better for processing"),
    ("Normalize output to [0,1]", "Stretches the values of the result over the whole range from 0 to 1"),
    ("Equalize RGB channels", "Brings the background of red, green and blue to the same level, for a neutral sky"),
    ("Maximize framing", "Keeps the whole area covered by any frame, instead of the area of the reference: needed for mosaics"),
    ("Create rejection maps", "Also saves images that show how many values were left out at each point"),
    ("Fast normalization", "Measures the frames with a quicker method, a little less precise"),
    (
        "Normalize on overlaps",
        "Compares the frames only where they overlap: for mosaics of a few panels. With many frames it takes minutes",
    ),
    ("Debayer (CFA Images)", "Turns the frames of a color camera into color images before stacking"),
    ("Fix banding", "Reduces the horizontal bands some cameras leave in the frames"),
    ("Fix bad lines", "Repairs the rows and the columns of the sensor that do not work"),
    ("Drop frames outside the bounds", "Leaves out the frames that do not reach the quality below, measured by the registration"),
    ("FWHM max:", "Width of the stars in pixels: frames with larger, blurred stars are left out"),
    ("Background max:", "Brightness of the sky from 0 to 1: brighter frames, with clouds or the Moon, are left out"),
    ("Roundness min:", "How round the stars are, 1 is a perfect circle: frames with longer stars are left out"),
    ("Stars min:", "Frames with fewer stars than this are left out"),
    ("Pick First", "Then click the center of the comet in the first frame"),
    ("Pick Last", "Then click the center of the comet in the last frame"),
    ("Align on the comet", "Follows the comet in the stack: the comet stays sharp and the stars become trails"),
    ("Use Bias calibration", "Subtracts the master bias, the signal the camera adds to every frame"),
    ("Use Dark calibration", "Subtracts the master dark: removes the heat signal and the hot pixels"),
    ("Use Flat calibration", "Divides by the master flat: removes the dark corners and the shadows of dust"),
    (
        "Optimize dark scaling",
        "Scales the dark to the noise of each frame, when its exposure or temperature is different; it needs the bias",
    ),
    ("Prefix:", "Letters added to the start of the name of each calibrated file"),
    ("pattern", "Order of the colors on the sensor of the camera"),
    ("algorithm", "Method that rebuilds the colors: RCD gives the finest detail"),
    ("Equalize CFA", "Balances the colors of the master flat, so that it does not tint the calibrated frames"),
    ("Cosmetic correction:", "Replaces the hot and cold pixels found in the master dark with the value of their neighbors"),
    (
        "Hot sigma:",
        "How much brighter than the others a pixel must be to count as hot: a lower number corrects more pixels, 0 turns it off",
    ),
    ("Detection Sigma:", "How much a star must stand out from the background: a lower number finds fainter stars"),
    ("Min Stars:", "Star pairs needed to align a frame: with fewer, the frame is left out"),
    ("Max Stars:", "Most stars used in each frame: more stars, slower search"),
    ("Allow Rotation", "Also corrects the rotation and the perspective between the frames; turned off, only the shift"),
    ("High Precision (subpixel)", "Moves the frames with a finer interpolation, which keeps the stars sharper"),
    ("Auto", "Chooses the best frame as the reference"),
    ("Set Reference", "The others are aligned on the frame selected in the list"),
    ("Profile:", "Starting values for the planets, or for the surface of the Sun"),
    ("Alignment:", "Planet: a whole disc on a dark sky. Surface: the Moon or the Sun filling the frame"),
    ("Engine:", "Warp follows the seeing smoothly over the whole image; Patch stacks a square around each point"),
    (
        "AP selection:",
        "Where the alignment points may go: everywhere, on the disc, on the disc and the prominences, or in an area you choose",
    ),
    ("Show Alignment Points", "Measures the film and opens its image with the points drawn on it, without stacking"),
    ("Planet debayer", "Method that rebuilds the colors of a color camera; none keeps the frames as they are"),
    (
        "Half box:",
        "Half the side of the square compared at each alignment point, in pixels: larger for poor seeing, smaller for fine detail",
    ),
    ("Min structure:", "Points with too little detail are left out: share of the detail of the best point, from 0 to 1"),
    ("Min brightness:", "Points darker than this are left out, on a scale from 0 to 255: keeps them off the sky"),
    ("Min contrast:", "Points where light and dark differ less than this are left out, on a scale from 0 to 255"),
    ("No normalization", "Leaves the brightness of each frame as it is, instead of making it the same in all of them"),
    ("every", "Time between two frames, in seconds"),
];

/// The text of [`TIPS`] for a control, in the language of the interface.
pub(crate) fn tip_text(label: &str) -> Option<&'static str> {
    TIPS.iter().find(|x| x.0 == label).map(|x| crate::l10n::t(x.1))
}

/// Shows the text of [`TIPS`] for `key` under the pointer, also while the control is off.
fn tip(r: egui::Response, key: &str) -> egui::Response {
    match TIPS.iter().find(|x| x.0 == key) {
        Some((_, text)) => r.on_hover_text(crate::l10n::t(text)).on_disabled_hover_text(crate::l10n::t(text)),
        None => r,
    }
}

/// A label at least `width` wide, then its control: the controls of a column start one under the other.
pub(crate) fn field(ui: &mut egui::Ui, width: f32, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let width = width.max(crate::qt::text_width(ui, crate::l10n::t(label)).ceil());
        let size = egui::vec2(width, ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(size);
            tip(ui.label(crate::l10n::t(label)), label);
        });
        add(ui);
    });
}

/// The list of a [`field`] row: up to 220 px, never past the edge of its column.
fn choice(ui: &mut egui::Ui, label: &str, id: (&str, u64), items: &[&str], sel: &mut usize) {
    let width = ui.available_width().min(220.0);
    let shown = crate::l10n::t(items.get(*sel).copied().unwrap_or(""));
    let list = egui::ComboBox::from_id_salt(id).selected_text(shown).width(width).truncate().show_ui(ui, |ui| {
        for (i, it) in items.iter().enumerate() {
            crate::qt::menu_pick(ui, sel, i, crate::l10n::t(it));
        }
    });
    tip(list.response, label);
}

/// "Progress" in the right column of the stacking windows: the rows of `head`, the console, which
/// takes all the height the column has left, and the row of buttons of `foot`, from the right edge.
pub(crate) fn progress_column(
    ui: &mut egui::Ui,
    key: (&str, u64),
    log: &[String],
    head: impl FnOnce(&mut egui::Ui),
    foot: impl FnOnce(&mut egui::Ui),
) {
    let t = PALETTE;
    let bar_key = egui::Id::unique(("progress.bar", key));
    let log_h = (ui.available_height() - measured(ui, bar_key, 90.0)).max(CONSOLE_MIN);
    let top = ui.cursor().min.y;
    group(ui, "Progress", |ui| {
        head(ui);
        egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("progress.log", key))
                .max_height(log_h)
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .aside(ui, |ui| {
                    let runs: Vec<(String, Color32)> = log
                        .iter()
                        .map(|l| {
                            (format!("{}\n", crate::l10n::t_dyn(l)), if l.starts_with("error") { t.log_error } else { t.console_text })
                        })
                        .collect();
                    crate::qt::log_text(ui, egui::Id::unique(("progress.text", key)), &runs, egui::FontId::monospace(crate::theme::TEXT));
                });
        });
    });
    ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(egui::Align::Center), foot));
    let bar = ui.cursor().min.y - top - log_h;
    measure(ui, bar_key, bar);
}

/// The file a stack wrote: `path`, or `path.fz` when the FITS compression was on.
fn written_stack(path: &str) -> String {
    let fz = format!("{path}.fz");
    if !std::path::Path::new(path).is_file() && std::path::Path::new(&fz).is_file() { fz } else { path.to_string() }
}

/// `autocrop` on a stacked file: it is cropped where it is, in its own sample format, with the
/// preferences of the session (the compression of the saved file among them).
fn autocrop_file(path: &str, prefs: &std::collections::BTreeMap<String, String>) -> Result<String, String> {
    let mut e = astrot_engine::Engine::new();
    e.prefs = prefs.clone();
    let file = std::path::Path::new(path);
    if let Some(dir) = file.parent().filter(|d| d.is_dir()) {
        e.cwd = dir.to_path_buf();
    }
    let mut run = |line: String| e.exec_line(&line).map_err(|err| err.to_string());
    run(format!("load {}", q(path)))?;
    let out = run("autocrop".to_string())?;
    run(format!("save {}", q(path)))?;
    Ok(out.messages.join(" "))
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
        let mut smart_script: Option<&'static str> = None;
        // The frames and the parameters on the left, the quality filters and the output on the right
        // over the console: a column scrolls when it is taller than the window, while the console
        // and the Start button always stay in view.
        // The list of the frames takes the height the other rows leave.
        // each tab has rows of its own
        let rest_key = egui::Id::unique(("stack.rest", id, f.tab));
        let list_h = (ui.available_height() - measured(ui, rest_key, 900.0) - 2.0).max(100.0);
        let [left, right] = two_rooms(ui, 0.58);
        ui.scope_builder(left, |ui| {
            let body = egui::ScrollArea::vertical().id_salt(("stack_cols", id)).auto_shrink([false, false]).beside(ui, |ui| {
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
                            let width = ui.available_width() - crate::qt::button_width(ui, crate::l10n::t("Load Folder..."));
                            if ui.add(egui::TextEdit::singleline(&mut f.folder).hint_text(crate::examples::shown(crate::examples::FOLDER)).desired_width(width)).lost_focus() {
                                f.scan();
                            }
                            if ui.button(crate::l10n::t("Load Folder...")).clicked() {
                                self.pending.push(Pending::PickToolFile { window: id, key: "stack_folder_dir".into() });
                            }
                        });
                        let steps = f.steps.clone();
                        if step_combo(ui, ("stack_step", id), &steps, &mut f.seq) {
                            f.list_frames();
                        }
                        let left_out = f.files.iter().filter(|x| !x.1).count();
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(crate::l10n::t("Select All")).clicked() {
                                f.files.iter_mut().for_each(|x| x.1 = true);
                            }
                            if ui.button(crate::l10n::t("Deselect All")).clicked() {
                                f.files.iter_mut().for_each(|x| x.1 = false);
                            }
                            let r = ui
                                .add_enabled(!f.files.is_empty(), egui::Button::new(crate::l10n::t("Blink Frames...")))
                                .on_hover_text(crate::l10n::t("Runs the frames like a film, to find the bad ones and leave them out"));
                            self.note_rect(&format!("window.{id}.blink"), r.rect);
                            if r.clicked() {
                                let dir = if f.seq.is_empty() { f.folder.clone() } else { f.work_dir() };
                                self.open_film(&dir, &f.seq, Some(id));
                            }
                            if let Some(marked) = crate::film::marked_for(ui.ctx(), id) {
                                f.files.iter_mut().filter(|x| marked.contains(&x.0)).for_each(|x| x.1 = false);
                            }
                        });
                        egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
                            egui::ScrollArea::vertical().id_salt(("stack_files", id)).max_height(list_h).auto_shrink([false, false]).aside(
                                ui,
                                |ui| {
                                    let mut set_ref = None;
                                    for (i, (name, sel)) in f.files.iter_mut().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.checkbox(sel, "").on_hover_text(crate::l10n::t("Without its tick the frame is left out"));
                                            let is_ref = f.reference == Some(i);
                                            let mut label = if is_ref { format!("{name}  {}", crate::l10n::t("(reference)")) } else { name.clone() };
                                            if f.table_sel == Some(i) {
                                                label = format!("» {label}");
                                            }
                                            let width = ui.available_width();
                                            if crate::qt::name_row(ui, is_ref, &label, Some(t.console_text), width)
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
                        // Leaving a frame out means stacking the others: "All Images" would take it anyway.
                        if f.filter == 0 && f.files.iter().filter(|x| !x.1).count() > left_out {
                            f.filter = 1;
                        }
                        self.nights_ui(ui, &mut f, id);
                        let n_sel = f.files.iter().filter(|x| x.1).count();
                        let count = if f.files.is_empty() {
                            crate::l10n::t("No sequence loaded").to_string()
                        } else {
                            crate::l10n::t("%1 images, %2 selected").replace("%1", &f.files.len().to_string()).replace("%2", &n_sel.to_string())
                        };
                        ui.horizontal_wrapped(|ui| {
                            self.add_night_button(ui, id);
                            ui.label(crate::l10n::t("Filter:"));
                            choice(ui, "", ("stack_filter", id), &FILTERS[..2], &mut f.filter);
                            ui.label(count);
                        });
                        // Frames of a smart telescope: its script does the whole work in one go.
                        if f.smart.0 != f.folder {
                            let (kind, jpgs) = smart_telescope(std::path::Path::new(&f.folder));
                            f.smart = (f.folder.clone(), kind, jpgs);
                        }
                        if let Some((name, script)) = SMART_SCRIPTS.get(f.smart.1.wrapping_sub(1)) {
                            let line = crate::l10n::t("These frames come from a %1: its script converts, calibrates, registers and stacks them, and saves the result next to their folder.")
                                .replace("%1", name);
                            ui.label(RichText::new(line).color(t.console_text));
                            let jpgs = f.smart.2;
                            if jpgs > 0 {
                                let warn = crate::l10n::t("The folder also holds %1 JPG files: move them away first, or the script stacks them with the frames.")
                                    .replace("%1", &jpgs.to_string());
                                ui.label(RichText::new(warn).color(crate::qt::HIGHLIGHT));
                            }
                            let label = crate::l10n::t("Open the %1 Script").replace("%1", name);
                            let r = ui.add_enabled(jpgs == 0, egui::Button::new(label)).on_hover_text(crate::l10n::t("Opens the script in the Script Runner, set to the folder of these frames"));
                            self.note_rect(&format!("window.{id}.smart_script"), r.rect);
                            if r.clicked() {
                                smart_script = Some(*script);
                            }
                        }
                    });
                }
                if f.tab == 0 {
                    group(ui, crate::l10n::t("Stacking Parameters"), |ui| {
                        // the choices and their values in the first column, the options in the second
                        let across = columns_across(ui);
                        ui.columns(across, |cols| {
                        let ui = &mut cols[0];
                        f.sync_rejection_values();
                        let (low, high, max) = f.rejection_rows();
                        let speed = if max <= 1.0 { 0.01 } else { 0.1 };
                        let label_w =
                            labels_width(ui, &["Method:", "Rejection:", low, "Normalization:", "Weighting:"]);
                        field(ui, label_w, "Method:", |ui| choice(ui, "Method:", ("stack_method", id), METHODS, &mut f.method));
                        ui.add_enabled_ui(f.method == 0, |ui| {
                            field(ui, label_w, "Rejection:", |ui| choice(ui, "Rejection:", ("stack_rej", id), REJECTIONS, &mut f.rejection));
                            ui.add_enabled_ui(f.rejection != 0, |ui| {
                                // both on one row where their names leave the room
                                let long = crate::qt::text_width(ui, crate::l10n::t(high)) + 130.0;
                                let paired = label_w + long <= ui.available_width();
                                let hint = if f.rejection == 7 { ["ESD Outliers:", "ESD Significance:"] } else { ["low", "high"] };
                                let low_value = egui::DragValue::new(&mut f.sig_low).range(0.0..=max).speed(speed).fixed_decimals(2);
                                let high_value = egui::DragValue::new(&mut f.sig_high).range(0.0..=max).speed(speed).fixed_decimals(2);
                                if paired {
                                    field(ui, label_w, low, |ui| {
                                        tip(ui.add(low_value), hint[0]);
                                        ui.label(crate::l10n::t(high));
                                        tip(ui.add(high_value), hint[1]);
                                    });
                                } else {
                                    field(ui, label_w, low, |ui| {
                                        tip(ui.add(low_value), hint[0]);
                                    });
                                    field(ui, label_w, high, |ui| {
                                        tip(ui.add(high_value), hint[1]);
                                    });
                                }
                            });
                        });
                        ui.add_enabled_ui(f.method <= 1, |ui| {
                            field(ui, label_w, "Normalization:", |ui| choice(ui, "Normalization:", ("stack_norm", id), NORMS, &mut f.norm));
                        });
                        ui.add_enabled_ui(f.method == 0, |ui| {
                            field(ui, label_w, "Weighting:", |ui| choice(ui, "Weighting:", ("stack_weight", id), WEIGHTS, &mut f.weighting));
                        });
                        let ui = &mut cols[1 % across];
                        let label_w = labels_width(ui, &["Scale:", "Kernel:"]);
                        let r = ui.checkbox(&mut f.drizzle, crate::l10n::t("Enable Drizzle")).on_hover_text(crate::l10n::t(
                            "registers the sequence with -drizzle at the scale below and integrates the weight maps",
                        ));
                        // drizzle rebuilds the colours from the frames as the camera wrote them
                        if r.changed() && f.seq.is_empty() {
                            f.debayer = f.needs_debayer();
                        }
                        ui.add_enabled_ui(f.drizzle, |ui| {
                            field(ui, label_w, "Scale:", |ui| {
                                ui.add(egui::DragValue::new(&mut f.drizzle_scale).range(0.1..=3.0).speed(0.1).fixed_decimals(2))
                                    .on_hover_text(crate::l10n::t("How much bigger the drizzled result is (1 keeps the size)"));
                                ui.label(crate::l10n::t("Pixfrac:"));
                                ui.add(egui::DragValue::new(&mut f.drizzle_pixfrac).range(0.1..=10.0).speed(0.05).fixed_decimals(2))
                                    .on_hover_text(crate::l10n::t(
                                        "fraction of the input pixel that reaches the output grid (register -pixfrac=)",
                                    ));
                            });
                            let r = ui.horizontal(|ui| ui.button(crate::l10n::t("Suggest the Scale"))).inner.on_hover_text(crate::l10n::t(
                                "Chooses the scale from the size of the stars, the number of the frames and how much they moved, as the registration measured them",
                            ));
                            self.note_rect(&format!("window.{id}.suggest_scale"), r.rect);
                            if r.clicked() {
                                f.suggest_scale();
                            }
                            field(ui, label_w, "Kernel:", |ui| choice(ui, "Kernel:", ("stack_drizzle_kernel", id), &DRIZZLE_KERNELS, &mut f.drizzle_kernel));
                        });
                        ui.add_enabled_ui(f.method == 0, |ui| {
                            ui.horizontal(|ui| {
                                tip(ui.checkbox(&mut f.feather_enabled, crate::l10n::t("Feather blending:")), "Feather blending:");
                                ui.add_enabled(
                                    f.feather_enabled,
                                    egui::DragValue::new(&mut f.feather).range(1..=2000).speed(1.0).fixed_decimals(0),
                                );
                            });
                        });
                        ui.checkbox(&mut f.upscale, crate::l10n::t("Upscale 2x at stacking"))
                            .on_hover_text(crate::l10n::t("Doubles the size of the stacked image, a simpler alternative to drizzle"));
                        });
                        // the options side by side; "Debayer", "Fix banding" and "Fix bad lines" work on the
                        // frames of the folder, before any other step
                        ui.columns(across, |cols| {
                            let ui = &mut cols[0];
                        tip(ui.checkbox(&mut f.force32, crate::l10n::t("32-bit output")), "32-bit output");
                        tip(ui.add_enabled(f.method <= 1, egui::Checkbox::new(&mut f.output_norm, crate::l10n::t("Normalize output to [0,1]"))), "Normalize output to [0,1]");
                        tip(ui.add_enabled(
                            f.method <= 1 && f.norm != 0,
                            egui::Checkbox::new(&mut f.equalize_rgb, crate::l10n::t("Equalize RGB channels")),
                        ), "Equalize RGB channels");
                        tip(ui.checkbox(&mut f.maximize, crate::l10n::t("Maximize framing")), "Maximize framing");
                        ui.checkbox(&mut f.autocrop, crate::l10n::t("Crop the empty borders")).on_hover_text(crate::l10n::t(
                            "After the stack, cut away the empty borders and keep the largest rectangle with data on every side",
                        ));
                        tip(ui.add_enabled(
                            f.method == 0 && f.rejection != 0,
                            egui::Checkbox::new(&mut f.rejmaps, crate::l10n::t("Create rejection maps")),
                        ), "Create rejection maps");
                            let ui = &mut cols[1 % across];
                        tip(ui.add_enabled(
                            f.method <= 1 && f.norm != 0,
                            egui::Checkbox::new(&mut f.fastnorm, crate::l10n::t("Fast normalization")),
                        ), "Fast normalization");
                            tip(ui.add_enabled(f.method == 0, egui::Checkbox::new(&mut f.overlap_norm, crate::l10n::t("Normalize on overlaps"))), "Normalize on overlaps");
                            tip(ui.add_enabled(f.seq.is_empty(), egui::Checkbox::new(&mut f.debayer, crate::l10n::t("Debayer (CFA Images)"))), "Debayer (CFA Images)");
                            tip(ui.add_enabled(f.seq.is_empty(), egui::Checkbox::new(&mut f.fix_banding, crate::l10n::t("Fix banding"))), "Fix banding");
                            tip(ui.add_enabled(f.seq.is_empty(), egui::Checkbox::new(&mut f.fix_bad_lines, crate::l10n::t("Fix bad lines"))), "Fix bad lines");
                        });
                    });
                }
            });
            measure(ui, rest_key, body.content_size.y - list_h);
        });
        ui.scope_builder(right, |ui| {
            if f.tab == 0 {
                let room = ui.available_height() - progress_min(ui, ("stack", id));
                egui::ScrollArea::vertical().id_salt(("stack_right", id)).max_height(room.max(60.0)).auto_shrink([false, true]).aside(
                    ui,
                    |ui| {
                        group(ui, crate::l10n::t("Quality Filters"), |ui| {
                            tip(
                                ui.checkbox(&mut f.q_enabled, crate::l10n::t("Drop frames outside the bounds")),
                                "Drop frames outside the bounds",
                            );
                            ui.add_enabled_ui(f.q_enabled, |ui| {
                                let across = if ui.available_width() < 340.0 { 1 } else { 2 };
                                ui.columns(across, |cols| {
                                    let first = labels_width(&cols[0], &["FWHM max:", "Background max:"]);
                                    let second = labels_width(&cols[0], &["Roundness min:", "Stars min:"]);
                                    field(&mut cols[0], first, "FWHM max:", |ui| {
                                        ui.add(egui::DragValue::new(&mut f.q_fwhm).range(0.0..=50.0).speed(0.05).fixed_decimals(2))
                                            .on_hover_text(crate::l10n::t("0 leaves the bound off"));
                                    });
                                    field(&mut cols[0], first, "Background max:", |ui| {
                                        ui.add(egui::DragValue::new(&mut f.q_bkg).range(0.0..=1.0).speed(0.005).fixed_decimals(3));
                                    });
                                    field(&mut cols[1 % across], second, "Roundness min:", |ui| {
                                        ui.add(egui::DragValue::new(&mut f.q_round).range(0.0..=1.0).speed(0.01).fixed_decimals(2));
                                    });
                                    field(&mut cols[1 % across], second, "Stars min:", |ui| {
                                        ui.add(egui::DragValue::new(&mut f.q_nbstars).range(0..=5000).speed(1.0).fixed_decimals(0));
                                    });
                                });
                            });
                        });
                        group(ui, crate::l10n::t("Output"), |ui| {
                            ui.horizontal(|ui| {
                                ui.label(crate::l10n::t("Save to:"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut f.output)
                                        .hint_text(crate::examples::shown("M42_stacked.fit"))
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        });
                    },
                );
            }
            let bar = self.run_bar(id, if f.done { 1.0 } else { 0.0 });
            progress_column(
                ui,
                ("stack", id),
                &f.log,
                |ui| {
                    ui.add(bar);
                },
                |ui| {
                    let r = ui.add(
                        egui::Button::new(RichText::new(crate::l10n::t("Start Stacking")).color(Color32::WHITE))
                            .fill(t.highlight)
                            .min_size(egui::vec2(120.0, 0.0)),
                    );
                    self.note_rect(&format!("window.{id}.start"), r.rect);
                    if r.clicked() {
                        start = true;
                    }
                    if f.done {
                        let r = ui.button(crate::l10n::t("Open Result"));
                        self.note_rect(&format!("window.{id}.open_result"), r.rect);
                        open_result |= r.clicked();
                    }
                    if self.runs_for(id) {
                        self.stop_button(ui, &format!("window.{id}.stop"));
                    } else if ui.button(crate::l10n::t("Cancel")).clicked() {
                        self.pending.push(Pending::CloseWindow(id));
                    }
                },
            );
        });
        if start || self.advice_go == Some(id) {
            f.refresh();
        }
        if start && let Some(err) = f.script_error() {
            f.log = vec![format!("error: {}", crate::l10n::t_dyn(&err))];
            start = false;
        }
        if self.advice_go == Some(id) {
            self.advice_go = None;
            start = f.script_error().is_none();
        } else if start {
            start = self.advice_allows(id, &WindowKind::Stacking(f.clone()));
        }
        if start {
            for seq in f.written() {
                clear_seq(std::path::Path::new(&f.work_dir()), &seq);
            }
            f.run_counter += 1;
            f.plot = None;
            let lines = f.script();
            f.log = crate::parx::map_collect(&lines[..], |l| format!("> {l}"));
            if !f.drizzle && !f.seq.starts_with(REGISTER_PREFIX) {
                f.log.push("These frames are not registered: run the Registration first, unless the stars are already aligned.".into());
            }
            if let Some(w) = self.state.window_mut(id) {
                w.kind = WindowKind::Stacking(f.clone());
            }
            // The comet moves the registration of a sequence made earlier: it is put back after
            // the run, or the next one would move the frames again.
            let kept = (f.follows_comet() && !f.seq.is_empty()).then(|| {
                let seq = if f.drizzle { f.unregistered().to_string() } else { f.seq.clone() };
                let path = std::path::Path::new(&f.work_dir()).join(format!("{seq}.seq"));
                std::fs::read(&path).ok().map(|text| (path, text))
            });
            self.run_lines_then(id, lines, move |app, out| {
                if let Some((path, text)) = kept.flatten()
                    && let Err(e) = astrot_core::atomic::save(&path, text)
                {
                    app.session.log(LogLevel::Error, format!("{}: {e}", path.display()));
                }
                let prefs = app.session.engine.prefs.clone();
                let Some(w) = app.state.window_mut(id) else { return };
                let WindowKind::Stacking(f) = &mut w.kind else { return };
                let folder = f.folder.clone();
                f.done = !out.iter().any(|l| l.starts_with("error"));
                f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
                if f.done {
                    let path = written_stack(&f.output_path());
                    if f.autocrop {
                        f.log.push(autocrop_file(&path, &prefs).unwrap_or_else(|e| format!("error: {e}")));
                    }
                    let frames = f.acquisition_files();
                    app.open_acquisition(&frames, &path);
                    app.pending.push(Pending::OpenPath(path));
                } else {
                    app.back_to(&folder);
                }
            });
            if let Some(WindowKind::Stacking(now)) = self.state.window(id).map(|w| w.kind.clone()) {
                f = now;
            }
        }
        if open_result {
            let path = written_stack(&f.output_path());
            self.pending.push(Pending::ShowResult(ShownResult { window: id, path, planet: false, rewritten: false }));
        }
        let folder = f.folder.clone();
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::Stacking(f);
        }
        if let Some(script) = smart_script {
            self.open_smart_script(script, &folder);
        }
    }

    /// The sequences of other nights under the list of the frames.
    fn nights_ui(&mut self, ui: &mut egui::Ui, f: &mut StackingForm, id: u64) {
        let mut remove = None;
        for (i, n) in f.nights.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.button(crate::l10n::t("Remove"));
                    self.note_rect(&format!("window.{id}.night.{i}.remove"), r.rect);
                    if r.clicked() {
                        remove = Some(i);
                    }
                    let line = crate::l10n::t("+ %1 frames of %2").replace("%1", &n.frames.to_string()).replace("%2", &n.path);
                    let width = ui.available_width();
                    crate::qt::name_row(ui, false, &line, None, width).on_hover_text(&n.path);
                });
            });
        }
        if let Some(i) = remove {
            f.nights.remove(i);
        }
    }

    /// "Add Sequence...": the frames of another night.
    fn add_night_button(&mut self, ui: &mut egui::Ui, id: u64) {
        let r = ui.button(crate::l10n::t("Add Sequence...")).on_hover_text(crate::l10n::t(
            "Stacks the frames of another night with these. Register each night first, the later ones on an image of the first (External reference, in Registration), then choose the .seq file of their r_ sequence.",
        ));
        self.note_rect(&format!("window.{id}.add_night"), r.rect);
        if r.clicked() {
            self.pending.push(Pending::PickToolFile { window: id, key: "stack_add_night".into() });
        }
    }

    pub(crate) fn preprocessing_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::Preprocessing(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let mut start = false;
        let mut pick: Option<String> = None;
        f.detect();
        self.look_for_masters(ui.ctx(), id, &mut f);
        // The frames chosen for a master arrive one by one: once the file browser is gone they
        // are all here, and the master is stacked from them.
        let browsing = self.state.windows.iter().any(|w| matches!(w.kind, WindowKind::Browser { .. }));
        if !f.sources.is_empty() && !browsing {
            let sources = std::mem::take(&mut f.sources);
            if self.background_jobs {
                match self.plan_master(&f, &sources) {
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
        ui.columns(2, |cols| {
            // Everything to set on the left, the console on the right. The list of the light frames
            // takes the height the other rows leave.
            let ui = &mut cols[0];
            let rest_key = egui::Id::unique(("prep.rest", id));
            let list_h = (ui.available_height() - measured(ui, rest_key, 600.0) - 2.0).max(86.0);
            let body = egui::ScrollArea::vertical().id_salt(("prep.body", id)).auto_shrink([false, false]).beside(ui, |ui| {
        group(ui, crate::l10n::t("Master Calibration Frames"), |ui| {
            // two by two where four do not fit side by side
            let across = if ui.available_width() < 520.0 { 2 } else { 4 };
            ui.columns(across, |cols| {
                for (i, (label, kind)) in [("Bias:", "bias"), ("Dark:", "dark"), ("Flat:", "flat")].into_iter().enumerate() {
                    let ui = &mut cols[i % across];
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
                            .on_hover_text(crate::l10n::t("Combines the frames you choose into one master file"))
                            .clicked()
                        {
                            pick = Some(format!("prep_{kind}_files"));
                        }
                    });
                }
                let ui = &mut cols[3 % across];
                ui.label(crate::l10n::t("Dark for Flat:"));
                ui.add(egui::TextEdit::singleline(&mut f.darkflat).desired_width(ui.available_width()).hint_text(crate::l10n::t("(Optional)"))).on_hover_text(
                    crate::l10n::t("master dark matched to the flat: the flat is calibrated with it first (calibrate_single -dark=, output df_<flat>.fit)"),
                );
                ui.horizontal(|ui| {
                    if ui.button("...").clicked() {
                        pick = Some("prep_darkflat".into());
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(crate::l10n::t("Masters folder:"));
                let find = crate::l10n::t("Match to Lights");
                let width = ui.available_width() - crate::qt::button_width(ui, "...") - crate::qt::button_width(ui, find);
                ui.add(
                    egui::TextEdit::singleline(&mut f.masters_dir)
                        .desired_width(width)
                        .hint_text(crate::l10n::t("(Optional) a folder with your masters")),
                );
                if ui.button("...").clicked() {
                    pick = Some("prep_masters_dir".into());
                }
                let r = ui.add_enabled(!f.masters_dir.trim().is_empty(), egui::Button::new(find)).on_hover_text(crate::l10n::t(
                    "Chooses the bias, the dark and the flat taken like the lights: same size, exposure, gain, offset, temperature and filter",
                ));
                self.note_rect(&format!("window.{id}.match"), r.rect);
                if r.clicked() {
                    f.match_masters();
                    self.settings.masters_dir = f.masters_dir.trim().to_string();
                    self.save_masters_dir();
                }
            });
        });
        group(ui, crate::l10n::t("Calibration Options"), |ui| {
            ui.horizontal_wrapped(|ui| {
                tip(ui.checkbox(&mut f.use_bias, crate::l10n::t("Use Bias calibration")), "Use Bias calibration");
                tip(ui.checkbox(&mut f.use_dark, crate::l10n::t("Use Dark calibration")), "Use Dark calibration");
                tip(ui.checkbox(&mut f.use_flat, crate::l10n::t("Use Flat calibration")), "Use Flat calibration");
                tip(ui.add_enabled(
                    f.use_dark && !f.dark.trim().is_empty(),
                    egui::Checkbox::new(&mut f.dark_optim, crate::l10n::t("Optimize dark scaling")),
                ), "Optimize dark scaling");
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut f.fix_banding, crate::l10n::t("Fix banding")).on_hover_text(crate::l10n::t(
                    "repairs the horizontal CMOS readout banding before/after dark subtraction (calibrate -fixbanding)",
                ));
                ui.checkbox(&mut f.bad_lines, crate::l10n::t("Fix bad lines")).on_hover_text(crate::l10n::t(
                    "interpolates defective rows and columns from the good neighbors (calibrate -bad_lines)",
                ));
                ui.checkbox(&mut f.fix_xtrans, crate::l10n::t("Fix X-Trans"))
                    .on_hover_text(crate::l10n::t("Repairs the focus pixels of Fujifilm cameras that show as a faint pattern"));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(crate::l10n::t("Bias value:"));
                ui.add(egui::DragValue::new(&mut f.bias_value).range(0..=65535))
                    .on_hover_text(crate::l10n::t("A fixed bias level to use instead of a master bias file (0: use the master bias)"));
                ui.label(crate::l10n::t("Pedestal:"));
                ui.add(egui::DragValue::new(&mut f.pedestal).range(0.0..=10000.0).speed(1.0)).on_hover_text(crate::l10n::t(
                    "ADU added after the dark subtraction (a pedestal applied as a negative bias level)",
                ));
                ui.label(crate::l10n::t("Prefix:"));
                tip(ui.add(egui::TextEdit::singleline(&mut f.prefix).hint_text("pp_").desired_width(60.0)), "Prefix:");
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut f.debayer, crate::l10n::t("Debayer:")).on_hover_text(crate::l10n::t(
                    "demosaic the calibrated frames with the debayer preferences (calibrate -debayer)",
                ));
                ui.add_enabled_ui(f.debayer, |ui| {
                    let list = egui::ComboBox::from_id_salt(("prep_pattern", id))
                        .selected_text(DEBAYER_PATTERNS[f.bayer_pattern.min(7)])
                        .width(100.0)
                        .show_ui(ui, |ui| {
                            for (i, name) in DEBAYER_PATTERNS.iter().enumerate() {
                                crate::qt::menu_pick(ui, &mut f.bayer_pattern, i, crate::l10n::t(name));
                            }
                        });
                    tip(list.response, "pattern");
                    let list = egui::ComboBox::from_id_salt(("prep_algo", id))
                        .selected_text(crate::l10n::t(DEBAYER_ALGOS[f.debayer_algo.min(3)]))
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            for i in [3, 0, 1, 2] {
                                crate::qt::menu_pick(ui, &mut f.debayer_algo, i, crate::l10n::t(DEBAYER_ALGOS[i]));
                            }
                        });
                    tip(list.response, "algorithm");
                });
                tip(ui.checkbox(&mut f.cfa_equalize, crate::l10n::t("Equalize CFA")), "Equalize CFA");
            });
            ui.horizontal_wrapped(|ui| {
                // the hot and cold pixels are read in the master dark
                ui.add_enabled_ui(f.use_dark && !f.dark.trim().is_empty(), |ui| {
                    tip(ui.checkbox(&mut f.cosmetic, crate::l10n::t("Cosmetic correction:")), "Cosmetic correction:");
                    ui.label(crate::l10n::t("From Master Dark"));
                    ui.label(crate::l10n::t("Hot sigma:"));
                    tip(ui.add(egui::DragValue::new(&mut f.hot_sigma).range(0.0..=10.0).speed(0.1)), "Hot sigma:");
                    ui.label(crate::l10n::t("Cold sigma:"));
                    ui.add(egui::DragValue::new(&mut f.cold_sigma).range(0.0..=10.0).speed(0.1))
                        .on_hover_text(crate::l10n::t("0 disables cold pixel detection"));
                });
            });
        });
        group(ui, crate::l10n::t("Light Frames to Calibrate"), |ui| {
            let selected_id = egui::Id::unique(("prep.light", id));
            let mut selected: Option<usize> = ui.data(|d| d.get_temp(selected_id)).flatten();
            ui.horizontal_wrapped(|ui| {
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
                let r = ui
                    .add_enabled(!f.lights_folder.is_empty(), egui::Button::new(crate::l10n::t("Blink Frames...")))
                    .on_hover_text(crate::l10n::t("Runs the light frames like a film, to move the bad ones out of the folder"));
                self.note_rect(&format!("window.{id}.blink"), r.rect);
                if r.clicked() {
                    self.open_film(&f.lights_folder, "", None);
                }
                ui.label(RichText::new(crate::l10n::t_dyn(&format!("{} files", f.lights.len()))).color(t.status_text));
            });
            egui::Frame::NONE.fill(t.base).inner_margin(2.0).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt(("prep_lights", id)).max_height(list_h).auto_shrink([false, false]).aside(ui, |ui| {
                    if f.lights.is_empty() {
                        ui.label(RichText::new(crate::l10n::t("(the frames of the folder)")).color(t.status_text).italics());
                    }
                    for (i, path) in f.lights.clone().iter().enumerate() {
                        let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        if crate::qt::name_row(ui, selected == Some(i), &name, None, ui.available_width()).on_hover_text(path).clicked() {
                            selected = Some(i);
                        }
                    }
                });
            });
            ui.data_mut(|d| d.insert_temp(selected_id, selected));
            ui.horizontal(|ui| {
                ui.label(crate::l10n::t("Folder:"));
                ui.add(egui::TextEdit::singleline(&mut f.lights_folder).hint_text(crate::examples::shown(crate::examples::FOLDER)).desired_width(ui.available_width() - 40.0));
                if ui.button("...").clicked() {
                    pick = Some("prep_lights_dir".into());
                }
            });
            ui.horizontal(|ui| {
                ui.label(crate::l10n::t("Output directory:"));
                ui.add(
                    egui::TextEdit::singleline(&mut f.output_dir)
                        .desired_width(ui.available_width() - 40.0)
                        .hint_text(format!("{}{}{STACK_WORKDIR}", crate::l10n::t("(Same as input)"), std::path::MAIN_SEPARATOR)),
                );
                if ui.button("...").clicked() {
                    pick = Some("prep_output_dir".into());
                }
            });
        });
            });
            measure(ui, rest_key, body.content_size.y - list_h);
            let ui = &mut cols[1];
            let over = f.log.iter().any(|l| l.starts_with("Calibrated frames ready"));
            let bar = self.run_bar(id, if over { 1.0 } else { 0.0 });
            progress_column(ui, ("prep", id), &f.log, |ui| { ui.add(bar); }, |ui| {
                    let r = ui.add(
                        egui::Button::new(RichText::new(crate::l10n::t("Start Calibration")).color(Color32::WHITE))
                            .fill(t.highlight)
                            .min_size(egui::vec2(120.0, 0.0)),
                    );
                    self.note_rect(&format!("window.{id}.start"), r.rect);
                    if r.clicked() {
                        start = true;
                    }
                    if self.runs_for(id) {
                        self.stop_button(ui, &format!("window.{id}.stop"));
                    } else if ui.button(crate::l10n::t("Cancel")).clicked() {
                        self.pending.push(Pending::CloseWindow(id));
                    }
                });
        });
        if let Some(key) = pick {
            self.pending.push(Pending::PickToolFile { window: id, key });
        }
        if self.advice_go == Some(id) {
            self.advice_go = None;
            start = true;
        } else if start && f.script_error().is_none() {
            start = self.advice_allows(id, &WindowKind::Preprocessing(f.clone()));
        }
        if start {
            match f.script_error() {
                Some(err) => {
                    f.log = vec![format!("error: {}", crate::l10n::t_dyn(&err))];
                }
                None => {
                    // The frames picked one by one are gathered into a folder of their own, next to
                    // the first of them; the folder of the window is then not read.
                    let mut run = f.clone();
                    if let Some(first) = f.lights.first() {
                        let parent = std::path::Path::new(first).parent().map(std::path::Path::to_path_buf).unwrap_or_default();
                        let stage = parent.join("astrot_lights_selection");
                        let _ = std::fs::remove_dir_all(&stage);
                        // numbered: frames of two nights can have the same name
                        let copied = std::fs::create_dir_all(&stage).is_ok()
                            && f.lights.iter().enumerate().all(|(i, p)| {
                                std::path::Path::new(p).file_name().is_some_and(|n| {
                                    // a second name of the same file takes no time and no room; a copy where the disk has none
                                    let to = stage.join(format!("{:05}_{}", i + 1, n.to_string_lossy()));
                                    std::fs::hard_link(p, &to).is_ok() || std::fs::copy(p, &to).is_ok()
                                })
                            });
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
                    run.measure_dark();
                    let work = run.work_dir();
                    for seq in [format!("{STACK_SEQ}_"), format!("{}{STACK_SEQ}_", run.prefix)] {
                        clear_seq(std::path::Path::new(&work), &seq);
                        clear_seq(std::path::Path::new(&work), &format!("{REGISTER_PREFIX}{seq}"));
                    }
                    // The next steps open on this folder, whatever the result is.
                    let folder = match f.lights.first() {
                        Some(first) => std::path::Path::new(first).parent().map(|p| p.display().to_string()).unwrap_or_default(),
                        None => run.lights_folder.clone(),
                    };
                    // The choices of this window are for this run: the scripts keep their own.
                    let kept: Vec<String> = [("debayer.pattern", "0"), ("debayer.interpolation", "8")]
                        .iter()
                        .map(|(k, d)| format!("set {k}={}", self.session.engine.prefs.get(*k).map_or(*d, |v| v.as_str())))
                        .collect();
                    let mut lines = run.script();
                    lines.pop();
                    lines.push(format!("cd {}", q(&folder)));
                    f.log = crate::parx::map_collect(&lines[..], |l| format!("> {l}"));
                    if run.bias_left_out() {
                        f.log.push(
                            "The master dark already holds the bias: the bias is not subtracted from the lights a second time.".into(),
                        );
                    }
                    if let Some(w) = self.state.window_mut(id) {
                        w.kind = WindowKind::Preprocessing(f.clone());
                    }
                    self.run_lines_then(id, lines, move |app, out| {
                        let failed = out.iter().any(|l| l.starts_with("error"));
                        for line in &kept {
                            let _ = app.session.exec_line(None, line);
                        }
                        if failed {
                            app.back_to(&folder);
                        } else {
                            app.step_dir = Some((folder, work));
                        }
                        if let Some(w) = app.state.window_mut(id)
                            && let WindowKind::Preprocessing(f) = &mut w.kind
                        {
                            f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
                            if !failed {
                                f.log.push("Calibrated frames ready: continue with Registration, then Stacking.".into());
                            }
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
    /// The frames lose their bias (or dark) before the stack.
    calibrated: bool,
}

impl AstroTApp {
    /// `PreprocessingDialog` "Create": the frames picked for a master are copied to a folder of
    /// their own, linked as a sequence and stacked with the rejection of the stacking tool
    /// (`rej 3 3`, no normalisation for bias and dark, multiplicative for the flat). The master is
    /// written next to the first frame and its name is put in the matching field.
    fn build_master(&mut self, f: &mut PrepForm, sources: &[(String, String)]) -> Vec<String> {
        match self.plan_master(f, sources) {
            Ok(plan) => {
                let mut out = plan.head.clone();
                let ran = run_lines(self, &plan.lines);
                out.extend(self.finish_master(f, plan, ran));
                out
            }
            Err(out) => out,
        }
    }

    /// The folder of the frames is the current one again after a run that stopped half way.
    pub(crate) fn back_to(&mut self, folder: &str) {
        let _ = self.session.exec_line(None, &format!("cd {}", q(folder)));
    }

    /// The working folder of the earlier steps on `folder`, when it is not the usual one.
    pub(crate) fn step_dir_of(&self, folder: &str) -> String {
        let usual = abs_from(folder, STACK_WORKDIR);
        self.step_dir.as_ref().filter(|(f, w)| f == folder && *w != usual).map(|(_, w)| w.clone()).unwrap_or_default()
    }

    /// The working folder of a master, with its frames, and the lines that stack them.
    fn plan_master(&mut self, f: &PrepForm, sources: &[(String, String)]) -> Result<MasterPlan, Vec<String>> {
        let Some((kind, first)) = sources.first().cloned() else { return Err(Vec::new()) };
        let files: Vec<&String> = sources.iter().filter(|(k, _)| *k == kind).map(|(_, p)| p).collect();
        if files.len() < 3 {
            return Err(vec![format!("error: choose at least three {kind} frames to build a master")]);
        }
        let parent = std::path::Path::new(&first).parent().map(std::path::Path::to_path_buf).unwrap_or_default();
        let stage = astrot_core::scratch::folder().join(format!("astrot-master-{kind}-{}", std::process::id()));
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
        // in a folder of its own: a script run on the same frames would take it as one of them
        let master = parent.join(MASTER_DIR).join(format!("master_{kind}.fit"));
        let seq_dir = stage.join("seq");
        let norm = if kind == "flat" { "-norm=mul" } else { "-nonorm" };
        let back = self.session.engine.cwd.display().to_string();
        let stage_name = stage.display().to_string();
        let mut lines = vec![
            format!("cd {}", q(&stage_name)),
            import_line(&stage_name, "mseq", &q(&format!("-out={}", seq_dir.display()))),
            format!("cd {}", q(&seq_dir.display().to_string())),
        ];
        let mut head = vec![format!("Creating the master {kind} from {} frames...", files.len())];
        // The flats lose their bias before they are averaged: left in, it makes the correction of
        // the vignetting too weak.
        let mut calibrated = false;
        if kind == "flat" {
            let base = &f.lights_folder;
            let offset = if !f.darkflat.trim().is_empty() {
                Some(format!("-dark={}", abs_from(base, f.darkflat.trim())))
            } else if f.use_bias && f.bias_value != 0 {
                Some(format!("-bias=={}", f.bias_value))
            } else if f.use_bias && !f.bias.trim().is_empty() {
                Some(format!("-bias={}", abs_from(base, f.bias.trim())))
            } else {
                None
            };
            match offset {
                Some(word) => {
                    lines.push(format!("calibrate mseq_ {}", q(&word)));
                    calibrated = true;
                }
                None => {
                    head.push("No master bias is set: the flats keep their bias. Create the bias first for a better correction.".into())
                }
            }
        }
        let seq = if calibrated { "pp_mseq_" } else { "mseq_" };
        lines.push(format!("stack {seq} rej 3 3 {norm} {}", q(&format!("-out={}", master.display()))));
        lines.push(format!("cd {}", q(&back)));
        Ok(MasterPlan { kind, stage, master, back, lines, head, calibrated })
    }

    /// The end of a master: the working folder goes away and the field takes its name.
    fn finish_master(&mut self, f: &mut PrepForm, plan: MasterPlan, ran: Vec<String>) -> Vec<String> {
        let MasterPlan { kind, stage, master, back, calibrated, .. } = plan;
        let mut out = ran;
        let failed = out.iter().any(|l| l.starts_with("error"));
        let _ = self.session.exec_line(None, &format!("cd {}", q(&back)));
        let _ = std::fs::remove_dir_all(&stage);
        if !failed && master.is_file() {
            let name = master.display().to_string();
            match kind.as_str() {
                "bias" => f.bias = name.clone(),
                "dark" => f.dark = name.clone(),
                _ => {
                    f.flat = name.clone();
                    f.flat_done = if calibrated { name.clone() } else { String::new() };
                }
            }
            out.push(format!("Master {kind} saved: {name}"));
        }
        out
    }

    /// The bar of a window that runs commands: the step the engine is at and how far it is, and
    /// `rest` when nothing runs.
    pub(crate) fn run_bar(&self, id: u64, rest: f32) -> egui::ProgressBar {
        match self.live_progress.as_ref().filter(|_| self.runs_for(id)) {
            Some((text, fraction)) => {
                egui::ProgressBar::new(*fraction).text(format!("{} {:.0}%", crate::l10n::t_dyn(text), fraction * 100.0))
            }
            None => egui::ProgressBar::new(if self.runs_for(id) { 0.0 } else { rest }).show_percentage(),
        }
    }

    /// The Planet Stacking window: the frames of the sequence, the alignment points and their fine
    /// tuning on the left, the rotation of the disc and the output on the right, over the console.
    pub(crate) fn planet_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::PlanetStacking(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let mut start = false;
        let mut open_result = false;
        let mut show_aps = false;
        let [left, right] = two_rooms(ui, 0.58);
        ui.scope_builder(left, |ui| {
            // the parameters scroll when the window is shorter than they are (small screens,
            // large scaling): the progress and the Start button of the other column stay in view
            let rest_key = egui::Id::unique(("planet.rest", id));
            // the list of the frames takes the height the other rows leave
            let list_h = (ui.available_height() - measured(ui, rest_key, 600.0) - 2.0).max(110.0);
            let body = egui::ScrollArea::vertical().id_salt(("planet_left", id)).auto_shrink([false, false]).beside(ui, |ui| {
            group(ui, crate::l10n::t("Image Sequence"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(crate::l10n::t("Folder:"));
                    ui.add(egui::TextEdit::singleline(&mut f.folder).hint_text(crate::examples::shown(crate::examples::FOLDER)).desired_width(ui.available_width() - crate::qt::button_width(ui, crate::l10n::t("Load Folder..."))));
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
                        let c = crate::qt::elide(ui, &crate::l10n::t("capture: %1").replace("%1", &c), 240.0);
                        ui.label(RichText::new(c).color(t.console_text).size(crate::theme::TEXT))
                            .on_hover_text(crate::l10n::t("the file is imported as a sequence before the stack"));
                    }
                });
                egui::Frame::NONE.fill(t.base).inner_margin(4.0).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt(("planet_files", id)).max_height(list_h).auto_shrink([false, false]).aside(
                        ui,
                        |ui| {
                            let mut set_ref = None;
                            for (i, (name, sel)) in f.files.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.checkbox(sel, "").on_hover_text(crate::l10n::t("Without its tick the frame is left out"));
                                    let is_ref = f.reference == Some(i);
                                    let label = if is_ref { format!("{name}  {}", crate::l10n::t("(reference)")) } else { name.clone() };
                                    let width = ui.available_width();
                                    if crate::qt::name_row(ui, is_ref, &label, Some(t.console_text), width)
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
                ui.columns(columns_for(ui, &[&["Profile:", "Alignment:", "Engine:", "AP selection:"], &["Debayer:", "Stacks (%):", "Keep:"]], 130.0), |cols| {
                    let ui = &mut cols[0];
                    let w = labels_width(ui, &["Profile:", "Alignment:", "Engine:", "AP selection:"]);
                    field(ui, w, "Profile:", |ui| choice(ui, "Profile:", ("planet_profile", id), &PLANET_PROFILES, &mut profile));
                    field(ui, w, "Alignment:", |ui| choice(ui, "Alignment:", ("planet_align", id), &PLANET_ALIGN_LABELS, &mut f.align));
                    field(ui, w, "Engine:", |ui| choice(ui, "Engine:", ("planet_engine", id), &["Warp", "Patch"], &mut f.engine));
                    field(ui, w, "AP selection:", |ui| choice(ui, "AP selection:", ("planet_select", id), &AP_SELECT, &mut f.ap_select));
                    let last = cols.len() - 1;
let ui = &mut cols[last];
                    let w = labels_width(ui, &["Debayer:", "Stacks (%):", "Keep:"]);
                    field(ui, w, "Debayer:", |ui| choice(ui, "Planet debayer", ("planet_debayer", id), &PLANET_DEBAYER, &mut f.debayer));
                    field(ui, w, "Stacks (%):", |ui| {
                        let width = ui.available_width().min(220.0);
                        ui.add(egui::TextEdit::singleline(&mut f.keeps).desired_width(width).hint_text("5,10,20,40"))
                            .on_hover_text(crate::l10n::t("Several stacks at once with different percentages of the best frames, one file each (empty: the Keep value)"));
                    });
                    field(ui, w, "Keep:", |ui| {
                        ui.add(egui::DragValue::new(&mut f.keep).range(1..=100).speed(1.0).fixed_decimals(0)).on_hover_text(crate::l10n::t("Percentage of the best frames kept for stacking"));
                        ui.label("%");
                    });
                    tip(ui.checkbox(&mut f.force32, crate::l10n::t("32-bit output")), "32-bit output");
                });
                if profile != f.profile {
                    f.set_profile(profile);
                }
                if f.ap_select == 2 {
                    ui.columns(columns_for(ui, &[&["Ring:"], &["Ring brightness:"]], 60.0), |cols| {
                        field(&mut cols[0], 0.0, "Ring:", |ui| { ui.add(egui::DragValue::new(&mut f.prom_margin).range(0.0..=2.0).speed(0.01).fixed_decimals(2)).on_hover_text(crate::l10n::t("How wide the area just outside the disc edge is, compared with the disc radius")); });

                        let last = cols.len() - 1;
let ui = &mut cols[last];
                        field(ui, 0.0, "Ring brightness:", |ui| { ui.add(egui::DragValue::new(&mut f.prom_ratio).range(0.0..=1.0).speed(0.01).fixed_decimals(2)).on_hover_text(crate::l10n::t("How bright a point just outside the disc edge must be to count, compared with the darkest part of the disc")); });

                    });
                }
                if f.ap_select == 3 {
                    field(ui, 0.0, "ROI:", |ui| {
                        for (i, tip) in ["x", "y", "width", "height"].iter().enumerate() {
                            ui.add(egui::DragValue::new(&mut f.roi[i]).range(0..=100000).speed(1.0).fixed_decimals(0)).on_hover_text(crate::l10n::t(tip));
                        }
                    });
                }
                let r = tip(ui.button(crate::l10n::t("Show Alignment Points")), "Show Alignment Points");
                self.note_rect(&format!("window.{id}.show_aps"), r.rect);
                if r.clicked() {
                    show_aps = true;
                }
            });
            group(ui, crate::l10n::t("Advanced"), |ui| {
                // three columns of numbers, or fewer where their names need the room
                const NUMBERS: [&[&str]; 3] =
                    [&["AP step:", "Half box:", "Stack frames:"], &["Search:", "global:", "Shift smooth:"], &["Min structure:", "Min brightness:", "Min contrast:"]];
                ui.columns(columns_for(ui, &NUMBERS, 48.0), |cols| {
                    let across = cols.len();
                    // the columns that share the room keep one width of the labels
                    let w: Vec<f32> = (0..across).map(|c| (0..3).filter(|k| k % across == c).map(|k| labels_width(&cols[0], NUMBERS[k])).fold(0.0, f32::max)).collect();
                    let ui = &mut cols[0];
                    field(ui, w[0], "AP step:", |ui| { ui.add(egui::DragValue::new(&mut f.ap_step).range(0..=512).speed(1.0).fixed_decimals(0)).on_hover_text(crate::l10n::t("Distance between alignment points, in pixels (0: chosen automatically)")); });

                    field(ui, w[0], "Half box:", |ui| { tip(ui.add(egui::DragValue::new(&mut f.half_box).range(1..=256).speed(1.0).fixed_decimals(0)), "Half box:"); });

                    field(ui, w[0], "Stack frames:", |ui| { ui.add(egui::DragValue::new(&mut f.stack_frames).range(-1..=100000).speed(1.0).fixed_decimals(0)).on_hover_text(crate::l10n::t("How many frames are combined (-1: every frame that was kept)")); });

                    let ui = &mut cols[1 % across];
                    field(ui, w[1 % across], "Search:", |ui| { ui.add(egui::DragValue::new(&mut f.search_width).range(1..=128).speed(1.0).fixed_decimals(0)).on_hover_text(crate::l10n::t("How far each alignment point may move to find its match, in pixels")); });

                    field(ui, w[1 % across], "global:", |ui| { ui.add(egui::DragValue::new(&mut f.search_global).range(1..=256).speed(1.0).fixed_decimals(0)).on_hover_text(crate::l10n::t("How far the whole image may move between frames, in pixels")); });

                    field(ui, w[1 % across], "Shift smooth:", |ui| { ui.add(egui::DragValue::new(&mut f.shift_smooth).range(0.0..=64.0).speed(0.1).fixed_decimals(1)).on_hover_text(crate::l10n::t("How much the movements of neighboring alignment points are smoothed together")); });

                    let ui = &mut cols[2 % across];
                    field(ui, w[2 % across], "Min structure:", |ui| { tip(ui.add(egui::DragValue::new(&mut f.min_structure).range(0.0..=1.0).speed(0.005).fixed_decimals(3)), "Min structure:"); });

                    field(ui, w[2 % across], "Min brightness:", |ui| { tip(ui.add(egui::DragValue::new(&mut f.min_brightness).range(0..=65535).speed(1.0).fixed_decimals(0)), "Min brightness:"); });

                    field(ui, w[2 % across], "Min contrast:", |ui| { tip(ui.add(egui::DragValue::new(&mut f.min_contrast).range(0..=65535).speed(1.0).fixed_decimals(0)), "Min contrast:"); });

                });
                const CHECKS: [&[&str]; 3] = [&["Skip failed APs"], &["No normalization"], &["Exhaustive registration (slower)"]];
                ui.columns(columns_for(ui, &CHECKS, 24.0), |cols| {
                    let across = cols.len();
                    cols[0].checkbox(&mut f.skip_failed_aps, crate::l10n::t("Skip failed APs"))
                        .on_hover_text(crate::l10n::t("Alignment points that cannot be matched are skipped, instead of stacking fewer frames"));
                    tip(cols[1 % across].checkbox(&mut f.no_normalize, crate::l10n::t("No normalization")), "No normalization");
                    cols[2 % across].checkbox(&mut f.exhaustive, crate::l10n::t("Exhaustive registration (slower)")).on_hover_text(crate::l10n::t(
                        "every alignment point searched by exhaustive correlation, with a second pass on a refined reference: several times slower, the result of the classic method",
                    ));
                });
            });
            });
            measure(ui, rest_key, body.content_size.y - list_h);
        });
        ui.scope_builder(right, |ui| {
            let room = ui.available_height() - progress_min(ui, ("planet", id));
            egui::ScrollArea::vertical().id_salt(("planet_right", id)).max_height(room.max(60.0)).auto_shrink([false, true]).aside(
                ui,
                |ui| {
                    group(ui, crate::l10n::t("Rotation of the Disc"), |ui| {
                        if f.engine != 0 {
                            f.derot = false;
                        }
                        ui.add_enabled(f.engine == 0, egui::Checkbox::new(&mut f.derot, crate::l10n::t("Derotate the disc")))
                            .on_hover_text(crate::l10n::t("turns every frame back by the rotation of the planet before stacking"));
                        ui.add_enabled_ui(f.derot, |ui| {
                            const ROWS: [&[&str]; 2] = [&["Center:", "Step:"], &["Radius:", "or period:"]];
                            // the widest row holds two numbers and the word between them
                            let values = 150.0 + labels_width(ui, &["every"]);
                            ui.columns(columns_for(ui, &ROWS, values), |cols| {
                                let ui = &mut cols[0];
                                let w = labels_width(ui, ROWS[0]);
                                field(ui, w, "Center:", |ui| {
                                    ui.add(egui::DragValue::new(&mut f.derot_cx).range(0.0..=100000.0).speed(1.0).fixed_decimals(1))
                                        .on_hover_text(crate::l10n::t(
                                            "Horizontal position of the center on the stacked image (0: found on its own)",
                                        ));
                                    ui.add(egui::DragValue::new(&mut f.derot_cy).range(0.0..=100000.0).speed(1.0).fixed_decimals(1))
                                        .on_hover_text(crate::l10n::t(
                                            "Vertical position of the center on the stacked image (0: found on its own)",
                                        ));
                                });
                                field(ui, w, "Step:", |ui| {
                                    ui.add(egui::DragValue::new(&mut f.derot_step).range(-90.0..=90.0).speed(0.01).fixed_decimals(3))
                                        .on_hover_text(crate::l10n::t("degrees per frame"));
                                });

                                let last = cols.len() - 1;
                                let ui = &mut cols[last];
                                let w = labels_width(ui, ROWS[1]);
                                field(ui, w, "Radius:", |ui| {
                                    ui.add(egui::DragValue::new(&mut f.derot_r).range(0.0..=100000.0).speed(1.0).fixed_decimals(1))
                                        .on_hover_text(crate::l10n::t("Radius of the disc in pixels (0: found on its own)"));
                                });

                                field(ui, w, "or period:", |ui| {
                                    ui.add(egui::DragValue::new(&mut f.derot_period).range(0.0..=100.0).speed(0.01).fixed_decimals(3))
                                        .on_hover_text(crate::l10n::t(
                                            "How many hours the planet takes to turn once; used with the time span below",
                                        ));
                                    ui.label(crate::l10n::t("every"));
                                    tip(
                                        ui.add(
                                            egui::DragValue::new(&mut f.derot_interval).range(0.0..=3600.0).speed(0.01).fixed_decimals(4),
                                        ),
                                        "every",
                                    );
                                    ui.label("s");
                                });
                            });
                        });
                    });
                    group(ui, crate::l10n::t("Calibration"), |ui| {
                        let r = ui.checkbox(&mut f.calibrate, crate::l10n::t("Dark and flat before the stack")).on_hover_text(crate::l10n::t(
                            "Optional: removes the hot pixels, the amplifier glow and the dust of the sensor from every frame. Without it the frames are stacked as they are",
                        ));
                        self.note_rect(&format!("window.{id}.calibrate"), r.rect);
                        if f.calibrate {
                            let w = labels_width(ui, &["Dark:", "Flat:"]);
                            for (label, key, value) in [("Dark:", "dark", &mut f.dark), ("Flat:", "flat", &mut f.flat)] {
                                field(ui, w, label, |ui| {
                                    let room = ui.available_width() - crate::qt::button_width(ui, crate::l10n::t("Browse..."));
                                    ui.add(egui::TextEdit::singleline(value).hint_text(crate::examples::shown(crate::examples::of("calibrate", key).unwrap_or_default())).desired_width(room)).on_hover_text(crate::l10n::t(
                                        "A master, or a SER or AVI film taken with the same area of the sensor: its frames make the master. Empty: not used",
                                    ));
                                    if ui.button(crate::l10n::t("Browse...")).clicked() {
                                        self.pending.push(Pending::PickToolFile { window: id, key: format!("planet_{key}") });
                                    }
                                });
                            }
                        }
                    });
                    group(ui, crate::l10n::t("Output"), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(crate::l10n::t("File:"));
                            ui.add(egui::TextEdit::singleline(&mut f.output).hint_text(crate::examples::shown("M42_stacked.fit")).desired_width(ui.available_width()));
                        });
                        if let Some(err) = f.script_error() {
                            ui.label(RichText::new(crate::l10n::t_dyn(&err)).color(t.log_error).size(crate::theme::TEXT));
                        }
                    });
                },
            );
            // full once a run is over, the map of the points as well
            let over = f.done || f.log.iter().any(|l| l.contains("alignment points saved to"));
            let bar = self.run_bar(id, if over { 1.0 } else { 0.0 });
            progress_column(
                ui,
                ("planet", id),
                &f.log,
                |ui| {
                    ui.add(bar);
                },
                |ui| {
                    let r = ui.add(
                        egui::Button::new(RichText::new(crate::l10n::t("Start Stacking")).color(Color32::WHITE))
                            .fill(t.highlight)
                            .min_size(egui::vec2(120.0, 0.0)),
                    );
                    self.note_rect(&format!("window.{id}.start"), r.rect);
                    if r.clicked() {
                        start = true;
                    }
                    if f.done {
                        let r = ui.button(crate::l10n::t("Open Result"));
                        self.note_rect(&format!("window.{id}.open_result"), r.rect);
                        open_result |= r.clicked();
                    }
                    if self.runs_for(id) {
                        self.stop_button(ui, &format!("window.{id}.stop"));
                    } else if ui.button(crate::l10n::t("Cancel")).clicked() {
                        self.pending.push(Pending::CloseWindow(id));
                    }
                },
            );
        });
        if start || show_aps {
            f.refresh();
        }
        if start {
            match f.script_error() {
                Some(err) => {
                    f.log = vec![format!("error: {}", crate::l10n::t_dyn(&err))];
                }
                None => {
                    f.clear_run();
                    let lines = f.script();
                    f.log = crate::parx::map_collect(&lines[..], |l| format!("> {l}"));
                    if let Some(w) = self.state.window_mut(id) {
                        w.kind = WindowKind::PlanetStacking(f.clone());
                    }
                    self.run_lines_then(id, lines, move |app, out| {
                        let Some(w) = app.state.window_mut(id) else { return };
                        let WindowKind::PlanetStacking(f) = &mut w.kind else { return };
                        f.clear_calibration();
                        f.done = !out.iter().any(|l| l.starts_with("error"));
                        f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
                        if f.done {
                            for path in f.output_paths() {
                                app.pending.push(Pending::OpenPlanet(path));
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
                self.pending.push(Pending::ShowResult(ShownResult { window: id, path, planet: true, rewritten: false }));
            }
        }
        if show_aps {
            match f.script_error() {
                Some(err) => f.log = vec![format!("error: {}", crate::l10n::t_dyn(&err))],
                None => {
                    f.clear_run();
                    let lines = f.ap_script();
                    f.log = crate::parx::map_collect(&lines[..], |l| format!("> {l}"));
                    if let Some(w) = self.state.window_mut(id) {
                        w.kind = WindowKind::PlanetStacking(f.clone());
                    }
                    self.run_lines_then(id, lines, move |app, out| {
                        let Some(w) = app.state.window_mut(id) else { return };
                        let WindowKind::PlanetStacking(f) = &mut w.kind else { return };
                        f.clear_calibration();
                        let ok = !out.iter().any(|l| l.starts_with("error"));
                        f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
                        if ok {
                            let path = f.ap_map_path();
                            app.pending.push(Pending::ShowResult(ShownResult { window: id, path, planet: true, rewritten: true }));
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
    /// `RegistrationDialog`: "Image Sequence" with Load Images..., the reference and the
    /// table (Filename, Status, Shift X, Shift Y, Stars); "Registration Parameters"; "Progress"
    /// with the bar, the log, the summary and Cancel with Start Registration.
    pub(crate) fn registration_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let t = PALETTE;
        let Some(WindowKind::Registration(mut f)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        let mut start = false;
        let mut load = false;
        let mut set_ref = false;
        let mut auto_ref = false;
        ui.columns(2, |cols| {
            // Everything to set on the left, the console on the right. The table takes the height
            // the other rows leave.
            let ui = &mut cols[0];
            let rest_key = egui::Id::unique(("reg.rest", id));
            let table_h = (ui.available_height() - measured(ui, rest_key, 600.0) - 2.0).max(80.0);
            let body = egui::ScrollArea::vertical().id_salt(("reg.body", id)).auto_shrink([false, false]).beside(ui, |ui| {
                group(ui, crate::l10n::t("Image Sequence"), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Folder:"));
                        let width = ui.available_width() - crate::qt::button_width(ui, crate::l10n::t("Load Images..."));
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut f.folder)
                                    .hint_text(crate::examples::shown(crate::examples::FOLDER))
                                    .desired_width(width),
                            )
                            .lost_focus()
                        {
                            load = true;
                        }
                        if ui.button(crate::l10n::t("Load Images...")).clicked() {
                            self.pending.push(Pending::PickToolFile { window: id, key: "reg_folder_dir".into() });
                        }
                    });
                    let steps = f.steps.clone();
                    if step_combo(ui, ("reg_step", id), &steps, &mut f.seq) {
                        f.list_frames();
                    }
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if tip(ui.button(crate::l10n::t("Auto")), "Auto").clicked() {
                                auto_ref = true;
                            }
                            if tip(ui.button(crate::l10n::t("Set Reference")), "Set Reference").clicked() {
                                set_ref = true;
                            }
                            let outside = f.external.trim();
                            let text = match f.reference.and_then(|r| f.files.get(r).map(|n| (r, n))) {
                                _ if !outside.is_empty() => {
                                    let name = std::path::Path::new(outside).file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
                                    format!("{} {name}", crate::l10n::t("Reference:"))
                                }
                                Some((r, n)) => format!("{} {n} ({})", crate::l10n::t("Reference:"), r + 1),
                                None => crate::l10n::t("Reference: Not set").to_string(),
                            };
                            crate::qt::name_label(ui, &text);
                        });
                    });
                    egui::Frame::NONE.fill(t.base).show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt(("reg_table", id)).max_height(table_h).auto_shrink([false, false]).aside(
                            ui,
                            |ui| {
                                // the names take what the four columns of numbers leave, up to the right edge
                                let gap = ui.spacing().item_spacing.x;
                                let heads = ["Status", "Shift X", "Shift Y", "Stars"].map(crate::l10n::t);
                                let numbers: f32 = heads.iter().map(|h| crate::qt::text_width(ui, h).max(60.0) + gap).sum();
                                let name_w = (ui.available_width() - numbers).max(120.0);
                                egui::Grid::new(("reg_grid", id)).striped(true).num_columns(5).min_col_width(60.0).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.set_min_width(name_w);
                                        ui.label(RichText::new(crate::l10n::t("Filename")).strong().color(t.text));
                                    });
                                    for h in heads {
                                        ui.label(RichText::new(h).strong().color(t.text));
                                    }
                                    ui.end_row();
                                    for (i, name) in f.files.clone().iter().enumerate() {
                                        let label = if f.reference == Some(i) && f.external.trim().is_empty() {
                                            format!("{name} [REF]")
                                        } else {
                                            name.clone()
                                        };
                                        if crate::qt::name_row(ui, f.selected_row == Some(i), &label, None, name_w).clicked() {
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
                            },
                        );
                    });
                });
                group(ui, crate::l10n::t("Registration Parameters"), |ui| {
                    // the numbers in the first column, the choices in the second
                    ui.columns(2, |cols| {
                        cols[0].horizontal(|ui| {
                            ui.label(crate::l10n::t("Detection Sigma:"));
                            tip(
                                ui.add(egui::DragValue::new(&mut f.sigma).range(1.0..=10.0).speed(0.1).fixed_decimals(1)),
                                "Detection Sigma:",
                            );
                        });
                        cols[0].horizontal(|ui| {
                            ui.label(crate::l10n::t("Min Stars:"));
                            tip(ui.add(egui::DragValue::new(&mut f.min_stars).range(5..=100)), "Min Stars:");
                        });
                        cols[0].horizontal(|ui| {
                            ui.label(crate::l10n::t("Max Stars:"));
                            tip(ui.add(egui::DragValue::new(&mut f.max_stars).range(50..=2000)), "Max Stars:");
                        });
                        tip(cols[1].checkbox(&mut f.allow_rotation, crate::l10n::t("Allow Rotation")), "Allow Rotation");
                        tip(
                            cols[1].checkbox(&mut f.high_precision, crate::l10n::t("High Precision (subpixel)")),
                            "High Precision (subpixel)",
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("External reference:")).on_hover_text(crate::l10n::t(EXTERNAL_TIP));
                        let width = ui.available_width() - crate::qt::button_width(ui, "...");
                        ui.add(
                            egui::TextEdit::singleline(&mut f.external)
                                .desired_width(width)
                                .hint_text(crate::l10n::t("Leave empty to align on a frame of the sequence")),
                        )
                        .on_hover_text(crate::l10n::t(EXTERNAL_TIP));
                        if ui.button("...").clicked() {
                            self.pending.push(Pending::PickToolFile { window: id, key: "reg_external".into() });
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::l10n::t("Output Directory:"));
                        let width = ui.available_width() - crate::qt::button_width(ui, "...");
                        ui.add(
                            egui::TextEdit::singleline(&mut f.output_dir)
                                .desired_width(width)
                                .hint_text(crate::l10n::t("Leave empty for the astrot_process folder of the source")),
                        );
                        if ui.button("...").clicked() {
                            self.pending.push(Pending::PickToolFile { window: id, key: "reg_output_dir".into() });
                        }
                    });
                });
            });
            measure(ui, rest_key, body.content_size.y - table_h);
            let ui = &mut cols[1];
            let bar = self.run_bar(id, f.progress);
            progress_column(
                ui,
                ("reg", id),
                &f.log,
                |ui| {
                    ui.add(bar);
                    if !f.summary.is_empty() {
                        ui.label(crate::l10n::t_dyn(&f.summary));
                    }
                },
                |ui| {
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
                    // Closes the window, as in the other stacking windows.
                    if self.runs_for(id) {
                        self.stop_button(ui, &format!("window.{id}.stop"));
                    } else if ui.button(crate::l10n::t("Cancel")).clicked() {
                        self.pending.push(Pending::CloseWindow(id));
                    }
                },
            );
        });
        if load {
            f.scan();
            f.log.clear();
        }
        if set_ref {
            f.reference = f.selected_row;
            f.external.clear();
        }
        if auto_ref {
            f.auto_reference();
            f.external.clear();
        }
        if start || self.advice_go == Some(id) {
            f.refresh();
        }
        if start && let Some(err) = f.script_error() {
            f.log = vec![format!("error: {}", crate::l10n::t_dyn(&err))];
            start = false;
        }
        if self.advice_go == Some(id) {
            self.advice_go = None;
            start = true;
        } else if start {
            start = self.advice_allows(id, &WindowKind::Registration(f.clone()));
        }
        if start {
            let name = f.seq_name();
            if f.seq.is_empty() {
                clear_seq(&f.work_path(), &format!("{STACK_SEQ}_"));
                clear_seq(&f.work_path(), &name);
            }
            clear_seq(&f.work_path(), &format!("{REGISTER_PREFIX}{name}"));
            let lines = f.script();
            f.log = crate::parx::map_collect(&lines[..], |l| format!("> {l}"));
            if let Some(w) = self.state.window_mut(id) {
                w.kind = WindowKind::Registration(f.clone());
            }
            self.run_lines_then(id, lines, move |app, out| {
                let Some(w) = app.state.window_mut(id) else { return };
                let WindowKind::Registration(f) = &mut w.kind else { return };
                let failed = out.iter().any(|l| l.starts_with("error"));
                let (folder, work) = (f.folder.clone(), f.work_path().display().to_string());
                let out_stopped = out.iter().any(|l| l == crate::linejobs::STOPPED_LINE);
                f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
                f.read_results();
                let done = f.results.iter().filter(|r| r.is_some()).count();
                f.progress = if failed || out_stopped { 0.0 } else { 1.0 };
                f.summary = if out_stopped {
                    "Stopped by the user.".to_string()
                } else if failed {
                    "Registration failed.".to_string()
                } else {
                    format!("Registered {done} of {} images.", f.files.len())
                };
                if failed {
                    app.back_to(&folder);
                } else {
                    app.step_dir = Some((folder, work));
                }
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

    #[test]
    fn the_frames_of_a_smart_telescope_are_known_by_their_header() {
        let dir = std::env::temp_dir().join(format!("astrot_smart_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fits = |name: &str, telescop: &str| {
            let mut h = String::new();
            for card in ["SIMPLE  =                    T", "BITPIX  =                    8", "NAXIS   =                    0"] {
                h.push_str(&format!("{card:<80}"));
            }
            h.push_str(&format!("{:<80}", format!("TELESCOP= '{telescop}'")));
            h.push_str(&format!("{:<80}", "END"));
            while !h.len().is_multiple_of(2880) {
                h.push(' ');
            }
            std::fs::write(dir.join(name), h).unwrap();
        };
        fits("Light_001.fit", "Seestar S50");
        assert_eq!(smart_telescope(&dir), (1, 0));
        std::fs::write(dir.join("Light_001.jpg"), b"x").unwrap();
        assert_eq!(smart_telescope(&dir), (1, 1));
        std::fs::remove_file(dir.join("Light_001.jpg")).unwrap();
        fits("Light_001.fit", "DWARFIII");
        assert_eq!(smart_telescope(&dir), (2, 0));
        fits("Light_001.fit", "Celestron 8");
        assert_eq!(smart_telescope(&dir), (0, 0));
        // the scripts named in the table are shipped
        for (_, script) in SMART_SCRIPTS {
            let text =
                std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts").join(script)).unwrap();
            assert!(text.lines().any(|l| l.trim() == "cd lights"), "{script}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `base` joined with `name` the way the forms join them: `Path::join` writes the separator of
    /// the host, `/` on Unix and `\` on Windows (the word parser keeps a backslash as it is).
    fn j(base: &str, name: &str) -> String {
        std::path::Path::new(base).join(name).display().to_string()
    }

    #[test]
    fn the_rejection_values_follow_the_rejection_as_in_siril() {
        let mut f = StackingForm::new("/data".into());
        assert_eq!((f.method, f.rejection, f.norm, f.sig_low, f.sig_high), (0, 5, 3, 3.0, 3.0), "the stack of the scripts");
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
        let s = f.script();
        assert_eq!(s[0], "cd \"/nonexistent\"");
        assert_eq!(s[1], "link astrot_stack -out=astrot_process");
        assert!(s.contains(&"unselect astrot_stack_ 2 2".to_string()));
        assert!(s.contains(&"setref astrot_stack_ 3".to_string()));
        assert_eq!(
            s[s.len() - 2],
            format!(
                "stack astrot_stack_ rej w 3 3 -norm=addscale -rgb_equal -output_norm -32b \"-out={}\"",
                j(&j("/nonexistent", "astrot_result"), "stacked.fit")
            )
        );
        assert_eq!(s[s.len() - 1], "cd \"/nonexistent\"");
        f.output = "out/r.fit".into();
        assert_eq!(f.output_path(), j("/nonexistent", "out/r.fit"));
        f.method = 1;
        f.norm = 0;
        assert_eq!(f.stack_words(), "med -nonorm -output_norm -32b");

        // The full engine surface of the dialog (the reference StackingDialog options page).
        let mut f = StackingForm::new("/data".into());
        f.method = 0;
        f.maximize = true;
        f.upscale = true;
        f.overlap_norm = true;
        f.feather_enabled = true;
        f.feather = 64;
        f.rejmaps = true;
        assert_eq!(
            f.stack_words(),
            "rej w 3 3 -norm=addscale -rgb_equal -output_norm -rejmaps -overlap_norm -feather=64 -maximize -upscale -32b"
        );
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
        assert_eq!(
            f.stack_words(),
            "rej w 3 3 -norm=addscale -rgb_equal -output_norm -32b",
            "the stack line of a drizzled sequence carries no upscale"
        );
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
                "planetarystacker astrot_planet_ -align=planet -engine=warp -debayer=none -keep=20 -half-box=24 -search-width=14 -search-global=34 -min-structure=0.04 -min-brightness=10 -shift-smooth=2.5 -32b \
                 \"-out={}\"",
                j(&j("/nonexistent", "astrot_result"), "planet_stack.fit")
            )
        );
        assert_eq!(s[s.len() - 1], "cd \"/nonexistent\"");
        assert_eq!(f.output_path(), j(&j("/nonexistent", "astrot_result"), "planet_stack.fit"));

        // The rotation of the disc is expressed by a step, or by a period with its interval.
        f.files[1].1 = true;
        f.derot = true;
        assert!(f.script_error().is_some(), "a derotation without a rotation is refused");
        f.engine = 1;
        assert!(f.script_error().is_some(), "the patch engine does not derotate");
        f.engine = 0;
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
        f.engine = 1;
        f.debayer = 8;
        f.keep = 20;
        f.ap_step = 32;
        f.stack_frames = 500;
        f.min_contrast = 4;
        f.skip_failed_aps = true;
        f.no_normalize = true;
        f.exhaustive = true;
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
            "-exhaustive",
        ] {
            assert!(words.contains(opt), "`{opt}` is written: {words}");
        }
        assert!(!words.contains("-32b"), "the bit depth follows the box: {words}");
    }

    /// Raw colour frames are debayered before they are registered or stacked, without asking; the
    /// box is the user's afterwards, and drizzle takes the frames as they are.
    #[test]
    fn raw_colour_frames_are_debayered() {
        let dir = std::env::temp_dir().join(format!("astrot_raw_colour_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 1..=3 {
            let mut image = astrot_core::Image::new(8, 8, 1).unwrap();
            image.meta.set("BAYERPAT", astrot_core::CardValue::Str("GRBG".into()), "");
            astrot_io::save(dir.join(format!("light_{i}.fit")), &image, &astrot_io::SaveOptions::default()).unwrap();
        }
        let folder = dir.display().to_string();
        let mut reg = RegisterForm::new(folder.clone());
        reg.scan();
        reg.reference = Some(1);
        let lines = reg.script();
        let at = |start: &str| lines.iter().position(|l| l.starts_with(start)).unwrap_or_else(|| panic!("{start}: {lines:?}"));
        assert!(at("calibrate astrot_stack_ -debayer") < at("setref pp_astrot_stack_ 2"));
        assert!(at("setref") < at("register pp_astrot_stack_ "));

        let mut f = StackingForm::new(folder);
        assert!(f.debayer && !f.mixes_the_mosaic());
        f.debayer = false;
        f.refresh();
        assert!(!f.debayer && f.mixes_the_mosaic(), "the choice of the user stays, and is warned about");
        f.debayer_the_folder();
        assert!(!f.mixes_the_mosaic());
        f.drizzle = true;
        assert!(!f.needs_debayer() && !f.mixes_the_mosaic());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_external_reference_goes_to_the_registration() {
        let mut f = RegisterForm::new("/x".into());
        assert!(!f.script().iter().any(|l| l.contains("-extref")) && f.script_error().is_none());
        f.external = " other night/ref.fit ".into();
        assert!(
            f.script().iter().any(|l| l.starts_with("register ") && l.contains("\"-extref=") && l.contains("ref.fit\"")),
            "{:?}",
            f.script()
        );
        assert!(f.script_error().is_some(), "the file is not there");
    }

    #[test]
    fn create_stacks_the_picked_frames_into_a_master() {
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
        let master = dir.join("masters").join("master_bias.fit");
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
        assert_eq!(f.capture(), None);
        assert!(f.script_error().is_some_and(|e| e.starts_with("One capture at a time")));
        f.files[0].1 = false;
        assert_eq!(f.capture(), Some("b.avi"), "the tick chooses the capture");
        assert_eq!(f.script_error(), None);
    }

    #[test]
    fn a_folder_with_several_captures_ticks_the_first() {
        let dir = std::env::temp_dir().join(format!("astrot_planet_captures_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["b.ser", "a.avi", "c.ser"] {
            std::fs::write(dir.join(n), b"x").unwrap();
        }
        let f = PlanetForm::new(dir.to_string_lossy().into_owned());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(f.files, [("a.avi".to_string(), true), ("b.ser".to_string(), false), ("c.ser".to_string(), false)]);
        assert_eq!(f.script_error(), None);
    }

    #[test]
    fn planet_form_solar_profile_stacks_four_shares_from_one_analysis() {
        let mut f = PlanetForm::new("/data".into());
        let planetary = f.command_words();
        assert!(!planetary.contains("-profile") && !planetary.contains("-keeps") && !planetary.contains("-ap-select"), "{planetary}");
        f.set_profile(1);
        let words = f.command_words();
        for opt in ["-align=surface", "-engine=warp", "-profile=solar", "-keeps=5,10,20,40"] {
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

    /// What the window shows (ticks, reference, comet) holds in the sequence that is stacked, also
    /// when a step before the stack writes a new one.
    #[test]
    fn the_ticks_and_the_reference_reach_the_stacked_sequence() {
        let mut f = StackingForm::new("/data".into());
        f.files = (1..=4).map(|i| (format!("{i}.fit"), i != 2)).collect();
        f.filter = 1;
        f.reference = Some(2);
        f.fix_banding = true;
        let s = f.script();
        assert!(s.contains(&"setref pp_astrot_stack_ 3".to_string()), "{s:?}");
        f.fix_banding = false;
        f.drizzle = true;
        let line = |f: &StackingForm, word: &str| f.script().into_iter().find(|l| l.starts_with(word)).unwrap_or_default();
        assert!(line(&f, "register ").ends_with(" -selected"));
        f.filter = 0;
        assert!(!line(&f, "register ").contains("-selected"), "all the images");
        // the comet moves the registration before the drizzle
        f.comet_enabled = true;
        f.comet_set = [true, true];
        f.comet_b.frame = 4;
        let s = f.script();
        let at = |w: &str| s.iter().position(|l| l.starts_with(w)).expect(w);
        assert!(at("register ") < at("register_comet ") && at("register_comet ") < at("seqapplyreg astrot_stack_ -drizzle"), "{s:?}");
        f.comet_set[1] = false;
        assert!(f.script_error().is_some(), "one position is not enough");
        f.comet_enabled = false;
        f.output.clear();
        assert_eq!(f.script_error().as_deref(), Some(NO_OUTPUT));
        // a sequence made earlier may hold the ticks of another run
        f.seq = "r_astrot_stack_".into();
        f.drizzle = false;
        assert_eq!(line(&f, "select "), "select r_astrot_stack_ 1 4");
        let mut p = PrepForm::new("/data".into());
        p.pedestal = 200.0;
        p.use_bias = false;
        assert!(p.script().iter().any(|l| l.contains("-bias==-200")), "{:?}", p.script());
        for bad in ["", "a/b_", "my pp", "r_"] {
            p.prefix = bad.into();
            assert!(p.script_error().is_some(), "{bad}");
        }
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
        assert!(stack.starts_with("stack pp_astrot_stack_ "), "the preprocessed frames are the ones stacked: {stack}");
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
            Some("register_comet pp_astrot_stack_ -at=1,100,200 -at=11,105,190 -raw")
        );
        // The comet accumulates on a registration layer: without drizzle the window writes it.
        assert!(s.contains(&"register pp_astrot_stack_ -2pass -transf=shift".to_string()), "the comet needs the registration: {s:?}");
        // The order of the lines: the sequence, its preprocessing, the registration, the comet, the stack.
        let pos = |needle: &str| s.iter().position(|l| l.starts_with(needle)).expect(needle);
        assert!(
            pos("calibrate ") < pos("register ") && pos("register ") < pos("register_comet ") && pos("register_comet ") < pos("stack "),
            "{s:?}"
        );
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
        assert!(s[3].starts_with("calibrate astrot_stack_ \"-dark=/abs/dark.fit\""), "the dark holds the bias: {}", s[3]);
        assert!(p.bias_left_out());
        p.dark_has_bias = false;
        assert!(p.script()[3].starts_with("calibrate astrot_stack_ \"-bias==1000\" \"-dark=/abs/dark.fit\""));
        p.dark_has_bias = true;
        p.use_dark = false;
        assert!(p.script()[3].starts_with("calibrate astrot_stack_ \"-bias==1000\" \"-flat="), "without a dark the bias comes off");
        // Every generated line tokenises without literal quotes left in a word.
        for l in &s {
            assert!(astrot_engine::words::split(l).unwrap().iter().all(|w| !w.contains('"')), "{l}");
        }
    }

    #[test]
    fn the_sequence_of_another_night_joins_the_stack() {
        let root = std::env::temp_dir().join(format!("astrot_nights_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let night = |name: &str, seq: &str, frames: usize, w: usize| {
            let dir = root.join(name).join(STACK_WORKDIR);
            std::fs::create_dir_all(&dir).unwrap();
            for i in 1..=frames {
                // no two pixels alike: a flat frame has no statistics
                let pixels = (0..w * 8).map(|k| 0.2 + ((k * 7919 + i * 104_729) % 997) as f32 * 1e-4).collect();
                let img = astrot_core::Image::from_planar(w, 8, 1, pixels).unwrap();
                astrot_fits::write_image(dir.join(format!("{seq}{i:05}.fit")), &img, astrot_core::SampleFormat::U16).unwrap();
            }
            let mut s = astrot_seq::seqfile::Sequence::new_regular(dir.clone(), seq, 1, frames as i32, 5);
            (s.rx, s.ry, s.nb_layers, s.bitpix) = (w, 8, 1, 16);
            s.write().unwrap();
            dir
        };
        night("one", "r_astrot_stack_", 3, 10);
        let two = night("two", "r_astrot_stack_", 2, 10);
        let other = night("three", "r_astrot_stack_", 2, 12);
        let raw = night("four", "astrot_stack_", 2, 10);
        let mut f = StackingForm::new(root.join("one").display().to_string());
        f.scan();
        assert_eq!((f.seq.as_str(), f.files.len()), ("r_astrot_stack_", 3));
        f.files[1].1 = false;
        let file = |d: &std::path::Path, n: &str| d.join(n).display().to_string();
        f.add_night(&file(&two, "r_astrot_stack_.seq")).unwrap();
        assert!(f.add_night(&file(&two, "r_astrot_stack_00002.fit")).is_err(), "already there");
        assert!(f.add_night(&file(&other, "r_astrot_stack_00001.fit")).unwrap_err().contains("12x8"));
        assert!(f.add_night(&file(&raw, "astrot_stack_00001.fit")).is_err(), "not registered");
        assert_eq!(f.nights.iter().map(|n| n.frames).collect::<Vec<_>>(), [2]);
        assert_eq!(f.script_error(), None);
        let lines = f.script();
        let merge = lines.iter().position(|l| l.starts_with("merge r_astrot_stack_ ") && l.ends_with(" astrot_nights")).unwrap();
        assert_eq!(lines[merge + 1..merge + 3], ["select astrot_nights_ 1 5", "unselect astrot_nights_ 2 2"]);
        assert!(lines.iter().any(|l| l.starts_with("stack astrot_nights_ ")), "{lines:?}");
        f.output = root.join("out.fit").display().to_string();
        let mut app = AstroTApp::new().without_splash();
        let out = run_lines(&mut app, &f.script());
        assert!(!out.iter().any(|l| l.starts_with("error")), "{out:?}");
        assert!(root.join("out.fit").is_file());
        f.weighting = 1;
        assert!(f.script_error().is_some(), "the merged sequence has no registration data");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The calibration of a film is off until it is asked for, and its files are not frames.
    #[test]
    fn a_film_is_calibrated_only_when_asked() {
        let dir = std::env::temp_dir().join(format!("astrot-planet-cal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["a.ser", "astrot_planet.ser", "astrot_planet_dark.ser", "pp_astrot_planet.fit"] {
            std::fs::write(dir.join(n), b"").unwrap();
        }
        let mut f = PlanetForm::new(dir.display().to_string());
        assert_eq!(f.files.len(), 1, "{:?}", f.files);
        (f.dark, f.flat) = ("dark.ser".into(), "flat.fit".into());
        assert!(!f.script().iter().any(|l| l.starts_with("calibrate")));
        f.calibrate = true;
        let lines = f.script();
        assert!(lines.iter().any(|l| l.starts_with("stack astrot_planet_dark rej 3 3 -nonorm")), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains("astrot_planet_flat")), "a master is used as it is");
        assert!(lines.iter().any(|l| l.starts_with("planetarystacker pp_astrot_planet ")));
        f.clear_calibration();
        assert!(dir.join("a.ser").exists() && dir.join("astrot_planet.ser").exists() && !dir.join("pp_astrot_planet.fit").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_seq_keeps_the_other_files() {
        let d = std::env::temp_dir().join(format!("astrot_clear_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["astrot_stack_00001.fit", "astrot_stack_.seq", "pp_astrot_stack_.seq", "pp_astrot_stack_00001.fit", "mine.fit"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        clear_seq(&d, "astrot_stack_");
        let mut left: Vec<String> =
            std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, vec!["mine.fit", "pp_astrot_stack_.seq", "pp_astrot_stack_00001.fit"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn prep_form_dark_flat_pedestal_and_debayer_options() {
        // The reference "Dark for Flat": a real `calibrate_single` pre-step calibrates the master
        // flat, and `calibrate` then divides by its `df_` output in the working folder.
        let mut p = PrepForm::new("/x".into());
        p.flat = "master_flat".into();
        p.darkflat = "master_flat_dark".into();
        let s = p.script();
        assert_eq!(s[3], format!("calibrate_single \"{}\" \"-dark={}\" -prefix=df_", j("/x", "master_flat"), j("/x", "master_flat_dark")));
        assert!(s[4].contains("\"-flat=df_master_flat\""), "{}", s[4]);
        assert_eq!(p.darkflat_flat_name(), "df_master_flat");

        // The reference "Pedestal": The engine's negative bias level, before the flat division.
        let mut p = PrepForm::new("/x".into());
        p.pedestal = 500.0;
        assert_eq!(p.script()[3], "calibrate astrot_stack_ \"-bias==-500\" -prefix=pp_");
        assert_eq!(p.script_error(), None);
        // ...but the single `-bias=` of the engine cannot carry both a real bias and the pedestal.
        p.bias = "master_bias".into();
        assert!(p.script_error().unwrap().contains("cannot be used together with a bias"));
        p.bias.clear();
        p.bias_value = 256;
        assert!(p.script_error().is_some());

        // The reference Debayer group: the engine preferences of `calibrate -debayer`, set before it runs.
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
        // The reference's preprocessing group carries the three sensor fixes of `calibrate`: the banding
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
        let file = d.join(STACK_WORKDIR).join("astrot_stack_.seq");
        let fwhm = plot_series(&file, 0).expect("sequence with registration data");
        assert_eq!(fwhm.len(), 3);
        assert_eq!(fwhm[0], (1.0, 2.5));
        assert_eq!(fwhm[1], (2.0, 3.0));
        assert_eq!(fwhm[2], (3.0, 3.5));
        let round = plot_series(&file, 1).unwrap();
        // Roundness is stored as f32 in the `R` line: compare with the f32 precision.
        assert!((round[0].1 - 0.91).abs() < 1e-6, "{}", round[0].1);
        let bg = plot_series(&file, 2).unwrap();
        assert_eq!(bg[2].1, 1200.0);
        let stars = plot_series(&file, 3).unwrap();
        assert_eq!(stars[1].1, 30.0);
        let quality = plot_series(&file, 4).unwrap();
        assert_eq!(quality[0].1, 12.5);
        // A sequence without R lines has no quality data: the reference shows "No quality data available".
        std::fs::write(d.join(STACK_WORKDIR).join("astrot_stack_.seq"), "S astrot_stack_ 1 3 3 0 1 4\nI 1 1 0 0\n").unwrap();
        assert_eq!(plot_series(&file, 0), None);
        // A missing `.seq` is equally "no data" (the window is usable before the first run).
        assert_eq!(plot_series(std::path::Path::new("/nonexistent/x.seq"), 0), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A session of a colour camera on disk: 64 stars on a vignetted field, a bias, hot pixels.
    fn session_folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot prep {name} {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (w, h) = (256usize, 192usize);
        let noise = |i: usize, k: usize| ((i.wrapping_mul(2654435761).wrapping_add(k * 7919) >> 7) % 17) as f32 - 8.0;
        let hot = |i: usize| if i % 977 == 5 { 9000.0 } else { 0.0 };
        let write = |kind: &str, k: usize, value: &dyn Fn(usize, usize) -> f32| {
            let folder = dir.join(kind);
            std::fs::create_dir_all(&folder).unwrap();
            let data = (0..w * h).map(|i| ((value(i % w, i / w) + noise(i, k)) / 65535.0).clamp(0.0, 1.0)).collect();
            let mut img = astrot_core::Image::from_planar(w, h, 1, data).unwrap();
            img.meta.set("BAYERPAT", astrot_core::CardValue::Str("RGGB".into()), "");
            let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::U16, ..Default::default() };
            astrot_io::save(folder.join(format!("{kind}_{k}.fit")), &img, &opts).unwrap();
        };
        let vignette = |x: usize, y: usize| 1.0 - 0.4 * (((x as f32 - 128.0) / 128.0).powi(2) + ((y as f32 - 96.0) / 96.0).powi(2)) / 2.0;
        for k in 0..4 {
            write("bias", k, &|_, _| 500.0);
            write("dark", k, &|x, y| 540.0 + hot(y * w + x));
            write("flat", k, &|x, y| 500.0 + 24000.0 * vignette(x, y));
            write("light", k, &|x, y| {
                let stars: f32 = (0..40)
                    .map(|s| {
                        let (sx, sy) = (12.0 + (s * 53 % 232) as f32 + 1.5 * k as f32, 12.0 + (s * 37 % 168) as f32 + k as f32);
                        (4000.0 + 400.0 * s as f32) * (-((x as f32 - sx).powi(2) + (y as f32 - sy).powi(2)) / 5.0).exp()
                    })
                    .sum();
                540.0 + hot(y * w + x) + (600.0 + stars) * vignette(x, y)
            });
        }
        dir
    }

    /// The three windows one after the other with their defaults: masters, calibration,
    /// registration, stack, and the stack a second time.
    #[test]
    fn the_windows_lead_from_the_frames_to_the_stack() {
        let dir = session_folder("windows");
        let frames = |kind: &str| -> Vec<(String, String)> {
            (0..4).map(|k| (kind.to_string(), dir.join(kind).join(format!("{kind}_{k}.fit")).display().to_string())).collect()
        };
        let mut app = crate::AstroTApp::new();
        let lights = dir.join("light").display().to_string();
        let mut prep = PrepForm::new(lights.clone());
        prep.detect();
        assert!(prep.cfa && prep.debayer && prep.cfa_equalize, "the camera pattern turns the color options on");
        for kind in ["bias", "dark", "flat"] {
            let out = app.build_master(&mut prep, &frames(kind));
            assert!(!out.iter().any(|l| l.starts_with("error")), "{kind}: {out:?}");
        }
        let flat = master_level(&prep.flat).unwrap() * 65535.0;
        let raw = master_level(&frames("flat")[0].1).unwrap() * 65535.0;
        assert!((raw - flat - 500.0).abs() < 30.0, "the bias is out of the flat: {raw} {flat}");
        prep.measure_dark();
        assert!(prep.dark_has_bias && prep.bias_left_out());
        let out = run_lines(&mut app, &prep.script());
        assert!(!out.iter().any(|l| l.starts_with("error") || l.contains("negative pixels")), "{out:?}");

        let mut reg = RegisterForm::new(lights.clone());
        reg.scan();
        assert_eq!((reg.seq.as_str(), reg.files.len()), ("pp_astrot_stack_", 4), "the calibrated frames, and only those");
        let out = run_lines(&mut app, &reg.script());
        assert!(!out.iter().any(|l| l.starts_with("error")), "{out:?}");
        reg.read_results();
        assert!(reg.results.iter().all(Option::is_some), "{:?}", reg.results);

        for run in 0..2 {
            let stack = StackingForm::new(lights.clone());
            assert_eq!((stack.seq.as_str(), stack.files.len()), ("r_pp_astrot_stack_", 4), "run {run}");
            assert_eq!(stack.script_error(), None);
            let out = run_lines(&mut app, &stack.script());
            assert!(!out.iter().any(|l| l.starts_with("error")), "run {run}: {out:?}");
            let result = astrot_io::load(stack.output_path()).unwrap();
            assert_eq!(result.channels(), 3);
        }
        // The frames of the folder can still be stacked, also a second time.
        for run in 0..2 {
            let mut stack = StackingForm::new(lights.clone());
            stack.seq.clear();
            stack.list_frames();
            assert_eq!(stack.files.len(), 4, "run {run}");
            let out = run_lines(&mut app, &stack.script());
            assert!(!out.iter().any(|l| l.starts_with("error")), "run {run}: {out:?}");
        }
        // Drizzle starts from the calibrated frames, not from the ones already resampled.
        let mut stack = StackingForm::new(lights);
        stack.drizzle = true;
        stack.files[1].1 = false;
        let s = stack.script();
        assert!(s.contains(&"unselect pp_astrot_stack_ 2 2".to_string()), "{s:?}");
        assert!(s.iter().any(|l| l.starts_with("register pp_astrot_stack_ -drizzle")), "{s:?}");
        // A scaled dark loses its bias first, and the lights lose theirs on their own.
        prep.dark_optim = true;
        let s = prep.script();
        assert!(s.iter().any(|l| l.starts_with("calibrate_single ") && l.contains("master_dark.fit") && l.contains("-bias=")), "{s:?}");
        let out = run_lines(&mut app, &s);
        assert!(!out.iter().any(|l| l.starts_with("error") || l.contains("negative pixels")), "{out:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Every text shown over a control of the stacking windows reads in the four other languages.
    #[test]
    fn the_tips_of_the_controls_are_translated() {
        use crate::l10n::{Lang, tr};
        for (key, text) in TIPS {
            for lang in [Lang::It, Lang::Es, Lang::Fr, Lang::De] {
                assert_ne!(tr(lang, text), *text, "{key}");
            }
        }
    }

    #[test]
    fn raw_and_other_images_are_converted() {
        let dir = std::env::temp_dir().join(format!("astrot_import_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let folder = dir.display().to_string();
        let line = || import_line(&folder, "s", "-out=o");
        std::fs::write(dir.join("a.png"), b"x").unwrap();
        assert_eq!(line(), "convert s -places -out=o");
        std::fs::write(dir.join("a.cr2"), b"x").unwrap();
        assert_eq!(line(), "convert s -raw -places -out=o");
        assert_eq!(astrot_seq::convert::folder_images(&dir).1, ["a.cr2"], "the preview stays out");
        std::fs::write(dir.join("a.fit"), b"x").unwrap();
        assert_eq!(line(), "link s -out=o");
        // a result written among the frames would be one of them at the next run
        let mut f = StackingForm::new(folder.clone());
        f.files = vec![("a.fit".into(), true), ("stacked.fit".into(), true)];
        assert_eq!(f.script_error(), None);
        f.output = dir.join("stacked.fit").display().to_string();
        assert!(f.script_error().unwrap().contains("stacked.fit"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
