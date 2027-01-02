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

//! The Multi-Night Stacking window: a folder for each night, calibrated with the bias, the darks
//! and the flats of that night (or with the shared ones), all the nights registered on the same
//! frame and stacked together. The run is made of the commands of the other windows, shown in the
//! console.

use crate::qt::QuietScroll;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::{Color32, RichText};
use serde::{Deserialize, Serialize};

use crate::app::{AstroTApp, Pending, ShownResult};
use crate::l10n::t;
use crate::qt;
use crate::seqtools::{StackingForm, clear_seq, field, frame_mosaic, import_line, measure, measured, progress_column, q, seq_frames};
use crate::state::WindowKind;

/// Where the calibration frames of a kind come from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    #[default]
    None,
    /// A master that is ready.
    Master(String),
    /// A folder of single frames, and how many: the master is made from them.
    Frames(String, usize),
}

/// The kinds of calibration frames, in the order their masters are made.
const KINDS: [&str; 4] = ["Bias", "Dark flats", "Darks", "Flats"];
const BIAS: usize = 0;
const DARK_FLAT: usize = 1;
const DARK: usize = 2;
const FLAT: usize = 3;

/// One night of the list.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NightFolder {
    pub folder: String,
    pub lights: String,
    pub frames: usize,
    pub calibration: [Source; 4],
    /// The filters the headers of the lights name.
    pub filters: Vec<String>,
    /// The lights are undebayered colour frames.
    pub mosaic: bool,
    /// The exposure time of the lights in seconds; zero when their headers do not tell it.
    pub exposure: f64,
    /// The folder holds lights of other exposure times too, which are a row of their own.
    pub shared_folder: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NightsForm {
    pub nights: Vec<NightFolder>,
    /// A folder with the calibration frames the nights do not have of their own.
    pub shared: String,
    /// The lights of each exposure time are stacked by themselves and the stacks merged in HDR.
    pub hdr: bool,
    /// The folder of the results; empty: `astrot_nights` beside the first night.
    pub out: String,
    pub log: Vec<String>,
    pub done: bool,
}

/// The kind of frames a folder or a file is named after; `Some(None)` for the lights.
fn kind_of(name: &str) -> Option<Option<usize>> {
    use astrot_engine::frames::FrameKind;
    astrot_engine::frames::kind_in(name).map(|kind| match kind {
        FrameKind::Light => None,
        FrameKind::Dark => Some(DARK),
        FrameKind::Flat => Some(FLAT),
        FrameKind::DarkFlat => Some(DARK_FLAT),
        FrameKind::Bias => Some(BIAS),
    })
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let mut out = astrot_core::disk::entries(dir);
    out.retain(|p| p.is_dir());
    out.sort_by(|a, b| astrot_seq::convert::natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
    out
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The images of a folder, with their paths.
fn images(dir: &Path) -> Vec<PathBuf> {
    astrot_seq::convert::folder_images(dir).1.into_iter().map(|n| dir.join(n)).collect()
}

/// The lights of a folder: a master or a stacked image beside them is not one.
fn lights_in(dir: &Path) -> Vec<PathBuf> {
    let mut found = images(dir);
    found.retain(|p| {
        let name = name_of(p).to_lowercase();
        !name.contains("master") && !name.starts_with("stacked")
    });
    found
}

/// The exposure time a header tells, zero when it does not.
fn exposure_of(file: &Path) -> f64 {
    astrot_engine::acquisition_summary(&[file.to_path_buf()]).seconds
}

/// Two exposure times that count as the same one.
fn same_time(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.02 * a.max(b)
}

/// `300 s`, `0.5 s`.
fn seconds(time: f64) -> String {
    format!("{} s", (time * 1000.0).round() / 1000.0)
}

/// The images among `files` taken with `exposure`.
fn of_time(files: Vec<PathBuf>, exposure: f64) -> Vec<PathBuf> {
    let times = astrot_seq::parallel::map_ordered(&files, 16, |f| exposure_of(f));
    files.into_iter().zip(times).filter(|(_, t)| same_time(*t, exposure)).map(|(f, _)| f).collect()
}

/// The darks of `dir` for lights of `exposure`, when it holds darks of more than one time: a master,
/// a folder of its own, or the frames of a folder that mixes them.
fn darks_of(dir: &Path, exposure: f64) -> Option<Source> {
    let named = |f: &PathBuf| kind_of(&name_of(f)) == Some(Some(DARK));
    let folders: Vec<PathBuf> = subfolders(dir).into_iter().filter(named).collect();
    let masters: Vec<PathBuf> = std::iter::once(dir.to_path_buf())
        .chain(subfolders(dir).into_iter().filter(|f| name_of(f).to_lowercase().starts_with("master")))
        .flat_map(|d| images(&d))
        .filter(|f| name_of(f).to_lowercase().contains("master") && named(f))
        .collect();
    if let Some(master) = of_time(masters, exposure).first() {
        return Some(Source::Master(master.display().to_string()));
    }
    folders.into_iter().find_map(|folder| {
        let found = of_time(images(&folder), exposure).len();
        (found > 1).then(|| Source::Frames(folder.display().to_string(), found))
    })
}

/// The calibration frames of `dir`: its folders named after a kind, and the masters among its
/// files (`master_dark.fit`), which win.
fn calibration_in(dir: &Path) -> [Source; 4] {
    let mut out: [Source; 4] = Default::default();
    let mut folders = subfolders(dir);
    let masters: Vec<PathBuf> = folders.iter().filter(|f| name_of(f).to_lowercase().starts_with("master")).cloned().collect();
    folders.retain(|f| !masters.contains(f));
    for folder in folders {
        let Some(Some(kind)) = kind_of(&name_of(&folder)) else { continue };
        let found = images(&folder);
        let source = match found.as_slice() {
            [] => continue,
            [one] => Source::Master(one.display().to_string()),
            many => Source::Frames(folder.display().to_string(), many.len()),
        };
        out[kind] = source;
    }
    for file in std::iter::once(dir.to_path_buf()).chain(masters).flat_map(|d| images(&d)) {
        let name = name_of(&file).to_lowercase();
        if (name.contains("master") || name.contains("stacked"))
            && let Some(Some(kind)) = kind_of(&name)
        {
            out[kind] = Source::Master(file.display().to_string());
        }
    }
    out
}

impl NightFolder {
    /// The night of `folder`: its `lights` folder, or the images of the folder itself. Lights of
    /// several exposure times are a row for each time, the longest first.
    pub fn read(folder: &Path) -> Result<Vec<Self>, String> {
        let lights = subfolders(folder).into_iter().find(|f| kind_of(&name_of(f)) == Some(None)).unwrap_or_else(|| folder.to_path_buf());
        let found = lights_in(&lights);
        let Some(first) = found.first() else {
            return Err(t("There are no lights in %1: put them in the folder, or in a lights folder inside it.")
                .replace("%1", &folder.display().to_string()));
        };
        let summary = astrot_engine::acquisition_summary(&found);
        let mut times: Vec<(f64, usize)> = Vec::new();
        for (n, time) in summary.filters.iter().flat_map(|f| f.exposures.iter().copied()) {
            match times.iter_mut().find(|t| same_time(t.0, time)) {
                Some(known) => known.1 += n,
                None => times.push((time, n)),
            }
        }
        times.sort_by(|a, b| b.0.total_cmp(&a.0));
        // a header that does not tell its time leaves the lights together
        if times.len() < 2 || times.iter().any(|t| t.0 <= 0.0) || times.iter().map(|t| t.1).sum::<usize>() != found.len() {
            times = vec![(times.first().map_or(0.0, |t| t.0), found.len())];
        }
        let mut filters: Vec<String> = summary.filters.into_iter().map(|f| f.name).collect();
        filters.retain(|f| !f.is_empty());
        let calibration = calibration_in(folder);
        let night = |&(exposure, frames): &(f64, usize)| Self {
            folder: folder.display().to_string(),
            lights: lights.display().to_string(),
            frames,
            calibration: calibration.clone(),
            filters: filters.clone(),
            mosaic: frame_mosaic(first).0,
            exposure,
            shared_folder: times.len() > 1,
        };
        Ok(times.iter().map(night).map(Self::with_its_darks).collect())
    }

    /// The darks of the time of the lights, where the folder has them.
    fn with_its_darks(mut self) -> Self {
        if self.calibration[DARK] != Source::None
            && self.exposure > 0.0
            && let Some(darks) = darks_of(Path::new(&self.folder), self.exposure)
        {
            self.calibration[DARK] = darks;
        }
        self
    }

    /// The lights of this row.
    fn files(&self) -> Vec<PathBuf> {
        let found = lights_in(Path::new(&self.lights));
        if self.shared_folder { of_time(found, self.exposure) } else { found }
    }
}

impl NightsForm {
    /// The calibration of a night: its own frames, else the shared ones.
    fn calibration(&self, night: &NightFolder) -> [Source; 4] {
        let from = Path::new(self.shared.trim());
        let mut shared = if self.shared.trim().is_empty() { Default::default() } else { calibration_in(from) };
        if shared[DARK] != Source::None
            && night.calibration[DARK] == Source::None
            && night.exposure > 0.0
            && let Some(darks) = darks_of(from, night.exposure)
        {
            shared[DARK] = darks;
        }
        std::array::from_fn(|k| if night.calibration[k] == Source::None { shared[k].clone() } else { night.calibration[k].clone() })
    }

    pub fn out_dir(&self) -> PathBuf {
        if !self.out.trim().is_empty() {
            return PathBuf::from(self.out.trim());
        }
        let first = self.nights.first().map(|n| PathBuf::from(&n.folder)).unwrap_or_default();
        first.parent().unwrap_or(&first).join("astrot_nights")
    }

    fn work_dir(&self, night: usize) -> PathBuf {
        self.out_dir().join(format!("night_{}", night + 1))
    }

    /// The folder the lights of a night are imported from: their own, or one with the lights alone
    /// when they lie beside other images, as the import takes a whole folder.
    fn lights_dir(&self, night: usize) -> PathBuf {
        let own = PathBuf::from(&self.nights[night].lights);
        if !self.nights[night].shared_folder && lights_in(&own).len() == images(&own).len() {
            own
        } else {
            self.work_dir(night).join("lights")
        }
    }

    pub fn result(&self) -> PathBuf {
        self.out_dir().join("stacked.fit")
    }

    /// The exposure times of the rows, the longest first, with the rows of each.
    fn times(&self) -> Vec<(f64, Vec<usize>)> {
        let mut out: Vec<(f64, Vec<usize>)> = Vec::new();
        for (k, n) in self.nights.iter().enumerate() {
            match out.iter_mut().find(|t| same_time(t.0, n.exposure)) {
                Some(known) => known.1.push(k),
                None => out.push((n.exposure, vec![k])),
            }
        }
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out
    }

    /// The rows have different exposure times, all of them known.
    fn several_times(&self) -> bool {
        self.nights.iter().all(|n| n.exposure > 0.0) && self.times().len() > 1
    }

    /// The stack of one exposure time, beside the result.
    fn stack_of(&self, exposure: f64) -> PathBuf {
        self.out_dir().join(format!("stacked_{}.fit", seconds(exposure).replace(' ', "").replace('.', "_")))
    }

    /// Why the run cannot start.
    pub fn refusal(&self) -> Option<String> {
        if self.nights.len() < 2 {
            return Some(t("Add at least two nights, or a folder with lights of different exposure times.").into());
        }
        let mut filters: Vec<&str> = self.nights.iter().flat_map(|n| n.filters.iter().map(String::as_str)).collect();
        filters.sort_unstable();
        filters.dedup();
        if filters.len() > 1 {
            return Some(
                t("The lights were taken with several filters (%1): stack one filter at a time.").replace("%1", &filters.join(", ")),
            );
        }
        if self.nights.iter().any(|n| n.mosaic != self.nights[0].mosaic) {
            return Some(t("Some nights are color frames and others are not: they cannot be stacked together.").into());
        }
        let few = self.nights.iter().find(|n| n.frames < 2)?;
        Some(t("%1 has a single light: a night needs two at least.").replace("%1", &few.folder))
    }

    /// The lines that make the masters of a night, calibrate its lights and register them on
    /// `reference`, or on one of their own. `made`: the masters made so far, by kind and folder.
    fn night_lines(&self, k: usize, reference: Option<&Path>, made: &mut HashMap<(usize, String), PathBuf>) -> Vec<String> {
        let night = &self.nights[k];
        let work = self.work_dir(k);
        let to = q(&format!("-out={}", work.display()));
        let cd = |dir: &str| format!("cd {}", q(dir));
        let mut lines = Vec::new();
        let mut masters: [Option<String>; 4] = Default::default();
        for (kind, source) in self.calibration(night).into_iter().enumerate() {
            masters[kind] = match source {
                Source::None => None,
                Source::Master(file) => Some(file),
                Source::Frames(folder, _) => {
                    let seq = ["bias", "darkflat", "dark", "flat"][kind];
                    // the flats of a night are taken off with its own bias
                    let mut key =
                        (kind, if kind == FLAT { format!("{folder}|{:?}", (&masters[BIAS], &masters[DARK_FLAT])) } else { folder.clone() });
                    let (mut folder, apart) = (folder, work.join("darks"));
                    if kind == DARK && apart.is_dir() {
                        key.1 += &seconds(night.exposure);
                        folder = apart.display().to_string();
                    }
                    let master = made.entry(key).or_insert_with(|| {
                        let master = work.join(format!("master_{seq}.fit"));
                        lines.extend([cd(&folder), import_line(&folder, seq, &to), cd(&work.display().to_string())]);
                        let mut name = format!("{seq}_");
                        let offset = masters[DARK_FLAT].as_ref().map(|m| ("dark", m)).or(masters[BIAS].as_ref().map(|m| ("bias", m)));
                        if kind == FLAT
                            && let Some((word, file)) = offset
                        {
                            lines.push(format!("calibrate {name} {}", q(&format!("-{word}={file}"))));
                            name = format!("pp_{name}");
                        }
                        let norm = if kind == FLAT { "-norm=mul" } else { "-nonorm" };
                        lines.push(format!("stack {name} rej 3 3 {norm} {}", q(&format!("-out={}", master.display()))));
                        master
                    });
                    Some(master.display().to_string())
                }
            };
        }
        let lights = self.lights_dir(k).display().to_string();
        lines.extend([cd(&lights), import_line(&lights, "light", &to), cd(&work.display().to_string())]);
        let mut calibrate = String::from("calibrate light_");
        match (&masters[DARK], &masters[BIAS]) {
            // the dark holds the bias already
            (Some(dark), _) => {
                calibrate += &format!(" {} -cc=dark", q(&format!("-dark={dark}")));
            }
            (None, Some(bias)) => calibrate += &format!(" {}", q(&format!("-bias={bias}"))),
            _ => {}
        }
        if let Some(flat) = &masters[FLAT] {
            calibrate += &format!(" {}", q(&format!("-flat={flat}")));
        }
        let mut seq = "light_".to_string();
        if night.mosaic {
            calibrate += " -cfa";
            if masters[FLAT].is_some() {
                calibrate += " -equalize_cfa";
            }
            calibrate += " -debayer";
        }
        if calibrate != "calibrate light_" {
            lines.push(calibrate);
            seq = format!("pp_{seq}");
        }
        let on = reference.map(|r| format!(" {}", q(&format!("-extref={}", r.display())))).unwrap_or_default();
        lines.push(format!("register {seq}{on}"));
        lines
    }

    /// The sequence of the lights of a night before the registration, as [`Self::night_lines`] makes it.
    fn calibrated_name(&self, k: usize) -> &'static str {
        let night = &self.nights[k];
        let source = self.calibration(night);
        let calibrated = night.mosaic || [BIAS, DARK, FLAT].iter().any(|kind| source[*kind] != Source::None);
        if calibrated { "pp_light_" } else { "light_" }
    }

    /// The registered sequence of a night, as its folder and its name.
    fn registered(&self, k: usize) -> Option<(PathBuf, String)> {
        let dir = self.work_dir(k);
        ["r_pp_light_", "r_light_"].into_iter().find(|s| !seq_frames(&dir, s).is_empty()).map(|s| (dir, s.to_string()))
    }

    /// The lines of all the nights after the first, and of the stack.
    fn rest_lines(&self, made: &mut HashMap<(usize, String), PathBuf>) -> Option<Vec<String>> {
        let (dir, seq) = self.registered(0)?;
        let reference = dir.join(seq_frames(&dir, &seq).first()?);
        // a night without calibration frames has a sequence with another name
        let registered = |k: usize| if k == 0 { seq.clone() } else { format!("r_{}", self.calibrated_name(k)) };
        let mut lines: Vec<String> = (1..self.nights.len()).flat_map(|k| self.night_lines(k, Some(&reference), made)).collect();
        let hdr = self.hdr && self.several_times();
        // the ratio of the exposures is measured between the stacks, which keep their own scale
        let own = StackingForm { output_norm: !hdr, equalize_rgb: !hdr, ..StackingForm::new(String::new()) };
        let words = own.stack_words();
        let groups = if hdr { self.times() } else { vec![(0.0, (0..self.nights.len()).collect())] };
        lines.push(format!("cd {}", q(&self.out_dir().display().to_string())));
        let mut stacks = Vec::new();
        for (i, (exposure, rows)) in groups.iter().enumerate() {
            let sequences: Vec<String> = rows.iter().map(|k| self.work_dir(*k).join(registered(*k)).display().to_string()).collect();
            let name = if hdr { format!("all_{}_", i + 1) } else { "all_".to_string() };
            // a single sequence is stacked where it is
            let from = if let [one] = sequences.as_slice() {
                q(one)
            } else {
                let from: Vec<String> = sequences.iter().map(|s| q(s)).collect();
                lines.push(format!("merge {} {}", from.join(" "), name.trim_end_matches('_')));
                name
            };
            let to = if hdr { self.stack_of(*exposure) } else { self.result() }.display().to_string();
            lines.push(format!("stack {from} {words} {}", q(&format!("-out={to}"))));
            stacks.push(q(&to));
        }
        if hdr {
            lines.push(format!("hdr {} {}", stacks.join(" "), q(&format!("-out={}", self.result().display()))));
        }
        Some(lines)
    }

    /// Removes the sequences of an earlier run, which would mix with the ones of this one, and
    /// sets the lights apart from the other images of their folder.
    fn clear(&self) -> std::io::Result<()> {
        for k in 0..self.nights.len() {
            let dir = self.work_dir(k);
            std::fs::create_dir_all(&dir)?;
            for seq in ["bias_", "darkflat_", "dark_", "flat_", "pp_flat_", "light_", "pp_light_", "r_light_", "r_pp_light_"] {
                clear_seq(&dir, seq);
            }
            let apart = dir.join("lights");
            if apart.is_dir() {
                std::fs::remove_dir_all(&apart)?;
            }
            if self.lights_dir(k) == apart {
                set_apart(&self.nights[k].files(), &apart)?;
            }
            // the darks of one time, out of a folder that mixes them
            let apart = dir.join("darks");
            if apart.is_dir() {
                std::fs::remove_dir_all(&apart)?;
            }
            if let Source::Frames(folder, n) = &self.calibration(&self.nights[k])[DARK]
                && images(Path::new(folder)).len() != *n
            {
                set_apart(&of_time(images(Path::new(folder)), self.nights[k].exposure), &apart)?;
            }
        }
        clear_seq(&self.out_dir(), "all_");
        for i in 0..self.nights.len() {
            clear_seq(&self.out_dir(), &format!("all_{}_", i + 1));
        }
        Ok(())
    }
}

/// Gives the files a second name in `folder`, which takes no room; a copy on another disk.
fn set_apart(files: &[PathBuf], folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for file in files {
        let to = folder.join(name_of(file));
        if std::fs::hard_link(file, &to).is_err() {
            astrot_core::disk::copy(file, &to)?;
        }
    }
    Ok(())
}

/// What the row of a night says of its calibration: `Bias (20), Darks (master), no Flats`.
fn calibration_text(c: &[Source; 4]) -> (String, bool) {
    let mut parts = Vec::new();
    for kind in [BIAS, DARK, FLAT, DARK_FLAT] {
        match &c[kind] {
            Source::Frames(_, n) => parts.push(format!("{} ({n})", t(KINDS[kind]))),
            Source::Master(_) => parts.push(format!("{} ({})", t(KINDS[kind]), t("master"))),
            Source::None => {}
        }
    }
    let missing = c[DARK] == Source::None || c[FLAT] == Source::None;
    for (kind, text) in [(DARK, "no darks"), (FLAT, "no flats")] {
        if c[kind] == Source::None {
            parts.push(t(text).to_string());
        }
    }
    (parts.join(", "), missing)
}

impl AstroTApp {
    pub(crate) fn open_nights(&mut self) -> u64 {
        if let Some(id) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::Nights(_))).map(|w| w.id) {
            self.state.activate(id);
            return id;
        }
        self.state.add_window("Multi-Night Stacking", WindowKind::Nights(Box::default()), [1060.0, 600.0])
    }

    fn nights_form(&mut self, id: u64) -> Option<&mut NightsForm> {
        match self.state.window_mut(id).map(|w| &mut w.kind) {
            Some(WindowKind::Nights(f)) => Some(f),
            _ => None,
        }
    }

    /// Adds the night of `folder`, or every night in it when it holds a folder for each.
    pub(crate) fn add_nights(&mut self, id: u64, folder: &str) {
        let dir = Path::new(folder);
        let mut found = match NightFolder::read(dir) {
            Ok(rows) => rows,
            Err(e) => {
                // the folder of an earlier stack of the nights holds their frames, and is not one of them
                let made = |d: &Path| name_of(d).starts_with("astrot_") || d.join("night_1").is_dir();
                let inside: Vec<NightFolder> =
                    subfolders(dir).iter().filter(|d| !made(d)).filter_map(|d| NightFolder::read(d).ok()).flatten().collect();
                if inside.is_empty() {
                    if let Some(f) = self.nights_form(id) {
                        f.log.push(format!("error: {e}"));
                    }
                    return;
                }
                inside
            }
        };
        if let Some(f) = self.nights_form(id) {
            found.retain(|n| !f.nights.iter().any(|o| o.folder == n.folder));
            let before = f.several_times();
            f.nights.append(&mut found);
            // lights of different times are taken to be merged
            if !before && f.several_times() {
                f.hdr = true;
            }
            f.done = false;
        }
    }

    fn nights_dialog(&mut self, id: u64, key: &'static str, start: &str) {
        if !self.native_dialogs || self.file_sheet.is_some() {
            return;
        }
        let start = if Path::new(start).is_dir() { start.to_string() } else { self.session.engine.cwd.display().to_string() };
        let shown = crate::filedlg::run(crate::state::BrowserMode::PickDir, t("Select Folder"), &start, "");
        self.file_dialog(
            shown,
            Box::new(move |app, chosen| {
                let Some(path) = chosen.into_iter().next() else { return };
                if key == "night" {
                    app.add_nights(id, &path);
                } else if let Some(f) = app.nights_form(id) {
                    if key == "shared" { f.shared = path } else { f.out = path }
                }
            }),
        );
    }

    pub(crate) fn nights_window_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(mut f) = self.nights_form(id).map(|f| f.clone()) else { return };
        qt::style(ui);
        let running = self.runs_for(id);
        let refusal = f.refusal();
        let (mut browse, mut start, mut open, mut remove) = (None, false, false, None);
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            let rest_key = egui::Id::unique(("nights.rest", id));
            let list_h = (ui.available_height() - measured(ui, rest_key, 260.0) - 2.0).max(90.0);
            let body = egui::ScrollArea::vertical().id_salt(("nights.body", id)).auto_shrink([false, false]).beside(ui, |ui| {
                ui.add_enabled_ui(!running, |ui| {
                    qt::group(ui, "Nights", |ui| {
                        egui::Frame::NONE.fill(qt::BASE).corner_radius(4).inner_margin(6).show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt(("nights.list", id))
                                .max_height(list_h)
                                .min_scrolled_height(list_h)
                                .auto_shrink([false, false])
                                .aside(ui, |ui| {
                                    if f.nights.is_empty() {
                                        let text = "Add the folder of each night, with its lights, darks, flats and bias in folders of their own. A folder that holds several nights adds them all. Lights of different exposure times can be merged in HDR.";
                                        ui.add(egui::Label::new(t(text)).wrap());
                                    }
                                    for (i, n) in f.nights.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            let r = ui.button(t("Remove"));
                                            self.note_rect(&format!("window.{id}.night.{i}.remove"), r.rect);
                                            if r.clicked() {
                                                remove = Some(i);
                                            }
                                        let name = name_of(Path::new(&n.folder));
                                            let mut line = format!("{name}: {}", t("%1 lights").replace("%1", &n.frames.to_string()));
                                            if n.exposure > 0.0 {
                                                line += &format!(", {}", seconds(n.exposure));
                                            }
                                            let width = ui.available_width();
                                            qt::name_row(ui, false, &line, None, width).on_hover_text(&n.folder);
                                            });
                                        let (text, missing) = calibration_text(&f.calibration(n));
                                        let color = if missing { qt::HIGHLIGHT } else { Color32::from_gray(170) };
                                        ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
                                        ui.add_space(4.0);
                                    }
                                });
                        });
                        let r = ui.horizontal(|ui| ui.button(t("Add Night..."))).inner.on_hover_text(t(
                            "The folder of a night, or a folder that holds one folder for each night",
                        ));
                        self.note_rect(&format!("window.{id}.add"), r.rect);
                        if r.clicked() {
                            let near = f.nights.last().and_then(|n| Path::new(&n.folder).parent()).map(|p| p.display().to_string());
                            browse = Some(("night", near.unwrap_or_default()));
                        }
                    });
                    if f.several_times() {
                        let r = ui.checkbox(&mut f.hdr, t("Merge the exposure times in HDR")).on_hover_text(t(
                            "Stacks the lights of each exposure time by themselves and merges the stacks: what is burnt out in the long exposures comes from the short ones",
                        ));
                        self.note_rect(&format!("window.{id}.hdr"), r.rect);
                    }
                    qt::group(ui, "Folders", |ui| {
                        let w = ["Shared frames:", "Save in:"].iter().map(|l| qt::text_width(ui, t(l))).fold(0.0, f32::max).ceil() + 8.0;
                        let out = if f.nights.is_empty() { String::new() } else { f.out_dir().display().to_string() };
                        let rows = [
                            ("Shared frames:", "shared", &mut f.shared, String::new(), "Darks, bias or flats for the nights that have none of their own: folders of frames, or masters"),
                            ("Save in:", "out", &mut f.out, out, "Where the working files and the stack go; the originals are never changed"),
                        ];
                        for (label, key, value, hint, tip) in rows {
                            field(ui, w, label, |ui| {
                                let room = ui.available_width() - qt::button_width(ui, t("Browse..."));
                                ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(room)).on_hover_text(t(tip));
                                let r = ui.button(t("Browse..."));
                                self.note_rect(&format!("window.{id}.browse_{key}"), r.rect);
                                if r.clicked() {
                                    browse = Some((key, value.clone()));
                                }
                            });
                        }
                        if !f.nights.is_empty()
                            && let Some(why) = &refusal
                        {
                            ui.add(egui::Label::new(RichText::new(why).color(qt::HIGHLIGHT)).wrap());
                        }
                    });
                });
            });
            measure(ui, rest_key, body.content_size.y - list_h);
            let ui = &mut cols[1];
            let bar = self.run_bar(id, if f.done { 1.0 } else { 0.0 });
            progress_column(
                ui,
                ("nights", id),
                &f.log,
                |ui| {
                    ui.add(bar);
                },
                |ui| {
                    let r = ui.add_enabled(
                        !running && refusal.is_none(),
                        egui::Button::new(RichText::new(t("Stack the Nights")).color(Color32::WHITE))
                            .fill(qt::HIGHLIGHT)
                            .min_size(egui::vec2(130.0, 0.0)),
                    );
                    self.note_rect(&format!("window.{id}.start"), r.rect);
                    start = r.clicked();
                    if f.done {
                        let r = ui.button(t("Open Result"));
                        self.note_rect(&format!("window.{id}.open_result"), r.rect);
                        open = r.clicked();
                    }
                    if running {
                        self.stop_button(ui, &format!("window.{id}.stop"));
                    } else if ui.button(t("Close")).clicked() {
                        self.pending.push(Pending::CloseWindow(id));
                    }
                },
            );
        });
        if let Some(i) = remove {
            f.nights.remove(i);
            f.done = false;
        }
        if open {
            let path = f.result().display().to_string();
            self.pending.push(Pending::ShowResult(ShownResult { window: id, path, planet: false, rewritten: false }));
        }
        if let Some(now) = self.nights_form(id) {
            *now = f;
        }
        if let Some((key, near)) = browse {
            self.nights_dialog(id, key, &near);
        }
        if start {
            self.nights_start(id);
        }
    }

    /// The first night on its own, then the others on its first registered frame, then the stack.
    pub(crate) fn nights_start(&mut self, id: u64) {
        let Some(f) = self.nights_form(id) else { return };
        f.log.clear();
        f.done = false;
        if let Some(why) = f.refusal() {
            f.log.push(format!("error: {why}"));
            return;
        }
        if let Err(e) = f.clear() {
            f.log.push(format!("error: {}: {e}", f.out_dir().display()));
            return;
        }
        let mut made = HashMap::new();
        let lines = f.night_lines(0, None, &mut made);
        f.log.extend(lines.iter().map(|l| format!("> {l}")));
        self.run_lines_then(id, lines, move |app, out| {
            if !app.nights_told(id, out) {
                return;
            }
            let Some(f) = app.nights_form(id) else { return };
            let Some(lines) = f.rest_lines(&mut made) else {
                f.log.push(format!("error: {}", t("No light of the first night could be registered.")));
                return;
            };
            f.log.extend(lines.iter().map(|l| format!("> {l}")));
            app.run_lines_then(id, lines, move |app, out| {
                if !app.nights_told(id, out) {
                    return;
                }
                let Some(f) = app.nights_form(id) else { return };
                f.done = true;
                let path = f.result().display().to_string();
                let lights: Vec<PathBuf> = (0..f.nights.len())
                    .filter_map(|k| f.registered(k))
                    .flat_map(|(dir, seq)| seq_frames(&dir, &seq).into_iter().map(move |n| dir.join(n)))
                    .collect();
                app.open_acquisition(&lights, &path);
                app.pending.push(Pending::OpenPath(path));
            });
        });
    }

    /// Adds what a run left to the log of the window. False when it failed: the folder in use goes
    /// back to the one of before.
    fn nights_told(&mut self, id: u64, out: Vec<String>) -> bool {
        let failed = out.iter().any(|l| l.starts_with("error"));
        let Some(f) = self.nights_form(id) else { return false };
        f.log.extend(out.into_iter().filter(|l| l != crate::linejobs::STOPPED_LINE));
        if failed {
            let dir = f.out_dir().display().to_string();
            self.back_to(&dir);
        }
        !failed
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const W: usize = 220;
    const H: usize = 160;

    /// A field of stars moved by `dx`, `dy`, as a sensor with the offset `bias` and a vignetting
    /// `vignette` records it.
    fn light(path: &Path, seed: usize, dx: f64, dy: f64, vignette: &dyn Fn(usize, usize) -> f32) {
        let mut data = vec![0.05f32; W * H];
        for k in 0..60usize {
            let (sx, sy) = ((k * 7919 % 1900) as f64 / 10.0 + 12.0 + dx, (k * 104_729 % 1300) as f64 / 10.0 + 12.0 + dy);
            let peak = 0.12 + 0.5 * (k * 37 % 60) as f64 / 60.0;
            for y in (sy as usize).saturating_sub(7)..(sy as usize + 8).min(H) {
                for x in (sx as usize).saturating_sub(7)..(sx as usize + 8).min(W) {
                    let d = (x as f64 - sx).powi(2) + (y as f64 - sy).powi(2);
                    data[y * W + x] += (peak * (-d / 4.5).exp()) as f32;
                }
            }
        }
        let noise = |i: usize| ((i * 48_271 + seed * 7_919) % 1009) as f32 / 1009.0 * 0.002;
        let raw = data.iter().enumerate().map(|(i, v)| v * vignette(i % W, i / W) + 0.1 + noise(i)).collect();
        save(path, raw, &[("EXPTIME", "300"), ("FILTER", "Ha")]);
    }

    fn save(path: &Path, data: Vec<f32>, cards: &[(&str, &str)]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut img = astrot_core::Image::from_planar(W, H, 1, data).unwrap();
        for (k, v) in cards {
            let value = v.parse().map(astrot_core::CardValue::Real).unwrap_or_else(|_| astrot_core::CardValue::Str((*v).to_string()));
            img.meta.set(k, value, "");
        }
        astrot_io::save(path, &img, &astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() }).unwrap();
    }

    /// Two nights with a different vignetting and a different framing: each one is corrected with
    /// its own flats, and the stack has a level sky and the frames of both.
    #[test]
    fn each_night_is_calibrated_with_its_flats_and_all_are_stacked() {
        let dir = std::env::temp_dir().join(format!("astrot nights {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let left = |x: usize, _: usize| 1.0 - 0.5 * x as f32 / W as f32;
        let right = |x: usize, _: usize| 0.5 + 0.5 * x as f32 / W as f32;
        let noise = |i: usize, s: usize| ((i * 48_271 + s * 7_919) % 1009) as f32 / 1009.0 * 0.002;
        for (night, vignette) in [("2026-01-10", &left as &dyn Fn(usize, usize) -> f32), ("2026-01-11", &right)] {
            let at = dir.join("nights").join(night);
            for i in 0..4usize {
                let far = if night.ends_with('1') { 6.0 } else { 0.0 };
                light(&at.join(format!("lights/l_{i}.fit")), i, far + i as f64 * 1.3, far / 2.0 - i as f64 * 0.7, vignette);
                let flat = (0..W * H).map(|k| 0.5 * vignette(k % W, k / W) + 0.1 + noise(k, i)).collect();
                save(&at.join(format!("flats/f_{i}.fit")), flat, &[]);
            }
        }
        // images that are not lights, beside the lights
        for name in ["master_light.fit", "Stacked_4_M42.fit"] {
            save(&dir.join("nights/2026-01-10/lights").join(name), vec![0.9; W * H], &[]);
        }
        for i in 0..4usize {
            save(&dir.join(format!("shared/bias/b_{i}.fit")), (0..W * H).map(|k| 0.1 + noise(k, i + 9)).collect(), &[]);
        }
        let mut app = AstroTApp::new().without_splash();
        let id = app.open_nights();
        app.add_nights(id, &dir.join("nights").display().to_string());
        let f = app.nights_form(id).unwrap();
        assert_eq!(f.nights.iter().map(|n| n.frames).collect::<Vec<_>>(), [4, 4]);
        f.shared = dir.join("shared").display().to_string();
        assert_eq!(f.refusal(), None);
        assert!(f.calibration(&f.nights[0]).iter().filter(|s| **s != Source::None).count() == 2);
        app.nights_start(id);
        let f = app.nights_form(id).unwrap().clone();
        assert!(f.done, "{:#?}", f.log);
        let img = astrot_io::load(f.result()).unwrap();
        assert_eq!(img.meta.get_i64("STACKCNT"), Some(8));
        // the sky of the two sides, far from the borders the framing leaves empty
        let sky = |x0: usize, x1: usize| {
            let mut v: Vec<f32> =
                (30..H - 30).flat_map(|y| (x0..x1).map(move |x| (y, x))).map(|(y, x)| img.data()[y * img.width() + x]).collect();
            v.sort_by(f32::total_cmp);
            v[v.len() / 3]
        };
        let (a, b) = (sky(25, 55), sky(W - 55, W - 25));
        assert!((a / b - 1.0).abs() < 0.05, "the sky is level: {a} {b}");
        if std::env::var_os("KEEP").is_none() {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Lights of two times in one folder, with their darks mixed in another: a row for each time, a
    /// stack for each one, and a result where the star that burns out in the long ones is whole.
    #[test]
    fn two_exposure_times_are_merged_in_hdr() {
        let dir = std::env::temp_dir().join(format!("astrot nights hdr {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (time, gain) in [(300.0f32, 1.0f32), (30.0, 0.1)] {
            for i in 0..4usize {
                let at = dir.join(format!("M42/lights/l_{time}_{i}.fit"));
                light(&at, i + time as usize, i as f64 * 1.3, i as f64 * -0.7, &|_, _| 1.0);
                let mut img = astrot_io::load(&at).unwrap();
                // the sensor is full at one
                img.data_mut().iter_mut().for_each(|v| *v = ((*v - 0.1) * 3.0 * gain + 0.1 + time / 10_000.0).min(1.0));
                save(&at, img.data().to_vec(), &[("EXPTIME", &time.to_string())]);
                let noise = |k: usize| ((k * 48_271 + i * 7_919) % 1009) as f32 / 1009.0 * 0.002;
                let dark = (0..W * H).map(|k| 0.1 + time / 10_000.0 + noise(k)).collect();
                save(&dir.join(format!("M42/darks/d_{time}_{i}.fit")), dark, &[("EXPTIME", &time.to_string())]);
            }
        }
        let mut app = AstroTApp::new().without_splash();
        let id = app.open_nights();
        app.add_nights(id, &dir.join("M42").display().to_string());
        let f = app.nights_form(id).unwrap();
        assert_eq!(f.nights.iter().map(|n| (n.frames, n.exposure)).collect::<Vec<_>>(), [(4, 300.0), (4, 30.0)]);
        assert!(f.hdr && f.refusal().is_none());
        assert!(f.nights.iter().all(|n| matches!(n.calibration[DARK], Source::Frames(_, 4))));
        app.nights_start(id);
        let f = app.nights_form(id).unwrap().clone();
        assert!(f.done, "{:#?}", f.log);
        let highest = |path: PathBuf| {
            let img = astrot_io::load(path).unwrap();
            let top = crate::parx::extremes(img.data()).1;
            img.data().iter().filter(|v| **v > 0.98 * top).count()
        };
        let (long, merged) = (highest(f.stack_of(300.0)), highest(f.result()));
        assert!(long > 20 && merged < 6, "burnt pixels: {long} in the long stack, {merged} in the result");
        if std::env::var_os("KEEP").is_none() {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn the_result_of_an_earlier_stack_is_not_a_night() {
        let dir = std::env::temp_dir().join(format!("astrot nights twice {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for at in ["a/lights", "b/lights", "astrot_nights", "M42/night_1", "M42"] {
            (0..3).for_each(|i| light(&dir.join(format!("{at}/l_{i}.fit")), i, 0.0, 0.0, &|_, _| 1.0));
        }
        let mut app = AstroTApp::new().without_splash();
        let id = app.open_nights();
        app.add_nights(id, &dir.display().to_string());
        let names: Vec<String> = app.nights_form(id).unwrap().nights.iter().map(|n| name_of(Path::new(&n.folder))).collect();
        assert_eq!(names, ["a", "b"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_folders_tell_what_a_night_has() {
        assert_eq!(kind_of("Lights"), Some(None));
        assert_eq!(kind_of("DARKS_300s"), Some(Some(DARK)));
        assert_eq!(kind_of("flat darks"), Some(Some(DARK_FLAT)));
        assert_eq!((kind_of("Flats"), kind_of("bias"), kind_of("M42")), (Some(Some(FLAT)), Some(Some(BIAS)), None));
        let mut f = NightsForm::default();
        assert!(f.refusal().is_some());
        let night = |filter: &str| NightFolder { frames: 5, filters: vec![filter.into()], ..NightFolder::default() };
        f.nights = vec![night("Ha"), night("OIII")];
        assert!(f.refusal().is_some_and(|e| e.contains("Ha, OIII")));
        f.nights = vec![night("Ha"), night("Ha")];
        assert_eq!(f.refusal(), None);
    }
}
