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

//! What the frames of a folder are, read from their headers and, where these say nothing, from
//! the names of the files and of their folders; and the folders of the preprocessing scripts
//! (`lights`, `darks`, `flats`, `biases`) made from them, each group of lights with the
//! calibration frames that go with it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use astrot_core::{Error, Metadata, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// How many files are read at most, and how deep the folders are followed.
const MAX_FILES: usize = 50_000;
const MAX_DEPTH: usize = 6;
/// The temperatures of a dark and of the lights that still go together, in degrees.
const WARMER: f64 = 5.0;
/// Two temperatures further apart than this belong to two groups.
const STEP: f64 = 1.5;
/// The weight of a value one of the two headers does not tell: more than any difference allowed.
const UNKNOWN: f64 = 1000.0;
/// The folder of the result, and the list of what was put in it.
pub const OUT_DIR: &str = "astrot_frames";
const LIST_FILE: &str = "astrot_frames.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FrameKind {
    Light,
    Dark,
    Flat,
    DarkFlat,
    Bias,
}

impl FrameKind {
    pub const ALL: [FrameKind; 5] = [Self::Light, Self::Dark, Self::Flat, Self::DarkFlat, Self::Bias];

    /// The word of the command.
    pub fn word(self) -> &'static str {
        ["light", "dark", "flat", "darkflat", "bias"][self as usize]
    }

    pub fn label(self) -> &'static str {
        ["Lights", "Darks", "Flats", "Dark flats", "Bias"][self as usize]
    }

    /// The folder the scripts find these frames in.
    fn folder(self) -> &'static str {
        ["lights", "darks", "flats", "darkflats", "biases"][self as usize]
    }
}

/// How a frame was taken.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    /// Width and height, 0 when the header does not tell them.
    pub size: (usize, usize),
    pub exposure: Option<f64>,
    pub gain: Option<f64>,
    pub offset: Option<f64>,
    pub temperature: Option<f64>,
    pub filter: String,
}

pub fn shot_of(meta: &Metadata, w: usize, h: usize) -> Shot {
    let first = |keys: &[&str]| keys.iter().find_map(|k| meta.get_f64(k));
    // the capture programs write -1 for a value they do not know
    let known = |v: Option<f64>| v.filter(|v| *v >= 0.0);
    Shot {
        size: (w, h),
        exposure: first(&["EXPTIME", "EXPOSURE"]).filter(|v| *v > 0.0),
        gain: known(first(&["GAIN", "ISOSPEED"])),
        offset: known(first(&["OFFSET", "BLKLEVEL"])),
        temperature: first(&["CCD-TEMP"]),
        filter: meta.get_str("FILTER").map(filter_name).unwrap_or_default(),
    }
}

/// The filters and the ways of writing them.
const FILTERS: [(&str, &[&str]); 7] = [
    ("L", &["l", "lum", "luminance"]),
    ("R", &["r", "red"]),
    ("G", &["g", "green"]),
    ("B", &["b", "blue"]),
    ("Ha", &["h", "ha", "halpha"]),
    ("OIII", &["o", "oiii", "o3"]),
    ("SII", &["s", "sii", "s2"]),
];

/// One name for a filter however it is written; a name of no known filter stays as it is.
pub fn filter_name(text: &str) -> String {
    let key: String = text.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    if ["", "none", "nofilter", "empty", "null"].contains(&key.as_str()) {
        return String::new();
    }
    FILTERS.iter().find(|(_, names)| names.contains(&key.as_str())).map_or_else(|| text.trim().to_string(), |(name, _)| (*name).to_string())
}

/// The filter the name of a file tells. The names of one letter count only for the flats, where
/// they are not part of the name of an object.
fn filter_in(name: &str, flat: bool) -> String {
    let words = name.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase);
    let known = |w: &String| {
        (flat && ["l", "r", "g", "b"].contains(&w.as_str())) || (w.len() > 1 && FILTERS.iter().any(|(_, n)| n.contains(&w.as_str())))
    };
    words.into_iter().find(known).map(|w| filter_name(&w)).unwrap_or_default()
}

/// The runs of letters of a name, in small letters.
fn letters(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

/// The kind of frame a header value or a name tells.
pub fn kind_in(text: &str) -> Option<FrameKind> {
    let s = text.to_lowercase();
    let words = letters(&s);
    // the name of an object can hold "dark", and "twilight" is said of the flats
    if words.iter().any(|w| w.starts_with("light") || w == "masterlight" || w == "science") {
        return Some(FrameKind::Light);
    }
    match (s.contains("dark"), s.contains("flat")) {
        (true, true) => Some(FrameKind::DarkFlat),
        (true, false) => Some(FrameKind::Dark),
        (false, true) => Some(FrameKind::Flat),
        // the offset is also a setting of the camera, written in the names of its frames
        _ if s.contains("bias") || words.iter().any(|w| w == "zero") || words.first().is_some_and(|w| w.starts_with("offset")) => {
            Some(FrameKind::Bias)
        }
        _ => None,
    }
}

/// The kind a folder is named after: a folder made for it (`darks`, `Flat 2`), not one that has
/// the word in the name of an object.
fn folder_kind(name: &str) -> Option<FrameKind> {
    const OTHER: [&str; 6] = ["frame", "frames", "master", "masters", "gain", "temp"];
    let words: Vec<String> = letters(name).into_iter().filter(|w| w.len() > 3 && !OTHER.contains(&w.as_str())).collect();
    let made = |w: &String| {
        let one = w.trim_end_matches('s');
        ["light", "dark", "flat", "offset", "bia", "biase", "darkflat", "flatdark"].contains(&one)
    };
    let plural = words.iter().any(|w| made(w) && (w.ends_with('s')));
    (plural || (!words.is_empty() && words.iter().all(made))).then(|| kind_in(&words.join(" "))).flatten()
}

/// One frame of the folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub path: PathBuf,
    pub kind: Option<FrameKind>,
    pub shot: Shot,
    /// The object of a light; the folder it is in when the header has none.
    pub object: String,
    /// The evening the night began, `YYYY-MM-DD`, or nothing.
    pub night: String,
    /// The header or the name says that it is a stack.
    pub master: bool,
    /// An undebayered colour frame.
    pub mosaic: bool,
    /// The script of the smart telescope that took it.
    pub smart: Option<Smart>,
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Smart {
    Seestar,
    Dwarf,
}

/// The smart telescope a header names (`TELESCOP`, `INSTRUME`, `CREATOR`, `CAMERA`).
pub fn smart_of(meta: &Metadata) -> Option<Smart> {
    ["TELESCOP", "INSTRUME", "CREATOR", "CAMERA"].iter().filter_map(|k| meta.get_str(k)).find_map(|v| {
        let v = v.trim().to_ascii_uppercase();
        if v.contains("SEESTAR") || v.starts_with("S50") || v.starts_with("S30") {
            Some(Smart::Seestar)
        } else {
            v.contains("DWARF").then_some(Smart::Dwarf)
        }
    })
}

/// The day of a night, counted from a fixed one.
pub fn day_of(date: &str) -> Option<i64> {
    let day = chrono::NaiveDate::parse_from_str(date.trim().get(..10)?, "%Y-%m-%d").ok()?;
    Some(chrono::Datelike::num_days_from_ce(&day).into())
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Reads the header of a frame of the folder `root`.
pub fn read_frame(path: &Path, root: &Path) -> Result<Frame> {
    let (meta, w, h) = astrot_io::read_header(path)?;
    let mut shot = shot_of(&meta, w, h);
    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let folders: Vec<String> = path.ancestors().skip(1).take_while(|p| p.starts_with(root)).map(name_of).collect();
    let own_folder = folders.first().and_then(|f| folder_kind(f));
    let header = ["IMAGETYP", "FRAMETYP", "FRAME"]
        .iter()
        .find_map(|k| meta.get_str(k))
        .and_then(|t| if t.trim().eq_ignore_ascii_case("object") { Some(FrameKind::Light) } else { kind_in(t) });
    let named = kind_in(&name);
    let kind = match header {
        // the dark of the flats often says only "dark" in its header
        Some(FrameKind::Dark) if named == Some(FrameKind::DarkFlat) || own_folder == Some(FrameKind::DarkFlat) => Some(FrameKind::DarkFlat),
        // some programs write "light" in every frame, and the folder tells what it is
        Some(FrameKind::Light) if named != Some(FrameKind::Light) => own_folder.or(header),
        Some(_) => header,
        None => named.or_else(|| folders.iter().find_map(|f| folder_kind(f))).or_else(|| folders.iter().find_map(|f| kind_in(f))),
    };
    if shot.filter.is_empty() && matches!(kind, Some(FrameKind::Flat | FrameKind::Light)) {
        shot.filter = filter_in(&name, kind == Some(FrameKind::Flat));
    }
    let object = meta.get_str("OBJECT").map(|o| astrot_core::names::object(o.trim())).filter(|o| !o.is_empty()).or_else(|| {
        let inside = folders.len().saturating_sub(1);
        folders[..inside].iter().find(|f| folder_kind(f).is_none() && f.chars().any(char::is_alphabetic)).cloned()
    });
    let night = meta.get_str("DATE-OBS").map(|d| {
        let offset = chrono::Local::now().fixed_offset().offset().to_owned();
        crate::commands::astrobin::night_date(d, true, offset)
    });
    let small = name.to_lowercase();
    let count = ["STACKCNT", "NCOMBINE"].iter().find_map(|k| meta.get_i64(k)).unwrap_or(1);
    let raw = path.extension().and_then(|e| e.to_str()).is_some_and(astrot_io::raw::is_raw_ext);
    Ok(Frame {
        kind,
        shot,
        object: object.unwrap_or_default(),
        night: night.filter(|n| day_of(n).is_some()).unwrap_or_default(),
        master: count > 1 || small.contains("master") || small.contains("stack"),
        mosaic: raw || meta.bayer_pattern().is_some_and(|p| !p.is_empty()),
        smart: smart_of(&meta),
        bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        path: path.to_path_buf(),
    })
}

pub(crate) fn is_frame(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        let e = e.to_ascii_lowercase();
        ["fit", "fits", "fts", "fz", "xisf", "tif", "tiff"].contains(&e.as_str()) || astrot_io::raw::is_raw_ext(&e)
    })
}

/// The images of `dir` and of its folders, without what AstroT and its scripts wrote there.
fn files_in(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let mut paths = astrot_core::disk::entries(dir);
    paths.sort_by(|a, b| astrot_seq::convert::natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
    for p in paths {
        if out.len() >= MAX_FILES {
            return;
        }
        let name = name_of(&p).to_lowercase();
        if p.is_dir() {
            if depth < MAX_DEPTH && !name.starts_with("astrot_") && name != "process" {
                files_in(&p, depth + 1, out);
            }
        } else if is_frame(&p) {
            // the frames calibrated or registered are made from the others; a stack of them, as the
            // master of the calibrated flats, is not
            let made = ["pp_", "r_pp_", "bkg_pp_", "r_bkg_pp_"].iter().any(|made| name.starts_with(made));
            if !made || name.contains("stacked") {
                out.push(p);
            }
        }
    }
}

/// How far a calibration frame (or master) of `kind` is from the lights, `None` when it does not
/// go with them.
pub fn distance(kind: FrameKind, s: &Shot, day: Option<i64>, light: &Shot, light_day: Option<i64>, any_exposure: bool) -> Option<f64> {
    if s.size != light.size && s.size != (0, 0) && light.size != (0, 0) {
        return None;
    }
    let near = |a: Option<f64>, b: Option<f64>, by: f64| match a.zip(b) {
        Some((a, b)) => ((a - b).abs() <= by).then(|| (a - b).abs()),
        None => Some(UNKNOWN),
    };
    let mut d = day.zip(light_day).map_or(0.0, |(a, b)| (a - b).abs() as f64 / 365.0);
    if kind == FrameKind::Flat {
        return match (s.filter.is_empty(), light.filter.is_empty()) {
            (false, false) => s.filter.eq_ignore_ascii_case(&light.filter).then_some(d),
            (true, true) => Some(d),
            _ => Some(d + UNKNOWN),
        };
    }
    d += near(s.gain, light.gain, 0.5)? + near(s.offset, light.offset, 0.5)?;
    if kind == FrameKind::Bias {
        // the bias changes little with the temperature
        return Some(d + s.temperature.zip(light.temperature).map_or(0.0, |(a, b)| (a - b).abs()));
    }
    d += near(s.temperature, light.temperature, WARMER)?;
    d += match s.exposure.zip(light.exposure) {
        // a dark that is scaled is better longer than the lights than shorter
        Some((a, b)) if any_exposure => 100.0 * (a - b).abs() / a.max(b) + if a < b { 50.0 } else { 0.0 },
        Some((a, b)) => ((a - b).abs() <= 0.05 * b).then(|| 100.0 * (a - b).abs() / b)?,
        None => UNKNOWN,
    };
    Some(d)
}

/// A number as the key of a group.
fn key_of(v: Option<f64>) -> i64 {
    v.map_or(-1, |v| (v * 1000.0).round() as i64)
}

/// The masters of `dir`. Three files alike or more, none of them a stack, are single frames.
pub fn masters_in(dir: &Path) -> Vec<Frame> {
    let mut files = Vec::new();
    files_in(dir, 0, &mut files);
    let mut all: Vec<Frame> = crate::parx::tasks(&files[..], |p| read_frame(p, dir).ok()).into_iter().flatten().collect();
    all.retain(|f| f.kind.is_some_and(|k| k != FrameKind::Light));
    let key = |f: &Frame| {
        let s = &f.shot;
        (f.kind, s.size, key_of(s.exposure), key_of(s.gain), key_of(s.offset), s.filter.to_lowercase())
    };
    // the temperatures of the single frames of each kind, in order, and how many have none
    let mut single: HashMap<_, (Vec<f64>, usize)> = HashMap::new();
    for f in all.iter().filter(|f| !f.master) {
        let of = single.entry(key(f)).or_default();
        match f.shot.temperature {
            Some(t) => of.0.push(t),
            None => of.1 += 1,
        }
    }
    single.values_mut().for_each(|(t, _)| t.sort_by(f64::total_cmp));
    all.retain(|f| {
        f.master || {
            let (temps, none) = &single[&key(f)];
            let near = match f.shot.temperature {
                Some(t) => temps.partition_point(|v| *v < t + STEP) - temps.partition_point(|v| *v <= t - STEP),
                None => temps.len(),
            };
            near + none < 3
        }
    });
    all
}

/// The frames alike of a folder: a row of the list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    /// What the frames are, as read or as told.
    pub kind: Option<FrameKind>,
    pub master: bool,
    pub object: String,
    pub shot: Shot,
    pub mosaic: bool,
    pub smart: Option<Smart>,
    /// The files with their night.
    pub files: Vec<(PathBuf, String)>,
    pub bytes: u64,
}

impl Group {
    /// The nights of the frames, in order.
    pub fn nights(&self) -> Vec<String> {
        let mut n: Vec<String> = self.files.iter().map(|f| f.1.clone()).filter(|n| !n.is_empty()).collect();
        n.sort();
        n.dedup();
        n
    }

    /// The exposure, the camera and the filter: `300 s, Gain 100, Ha`.
    pub fn describe(&self) -> String {
        let s = &self.shot;
        let mut out = Vec::new();
        out.extend(s.exposure.map(|v| format!("{} s", number(v))));
        out.extend((!s.filter.is_empty()).then(|| s.filter.clone()));
        out.extend(s.gain.map(|v| format!("Gain {}", number(v))));
        out.extend(s.offset.map(|v| format!("Offset {}", number(v))));
        out.extend(s.temperature.map(|v| format!("{v:.0} °C")));
        out.extend((s.size != (0, 0)).then(|| format!("{}x{}", s.size.0, s.size.1)));
        out.join(", ")
    }
}

/// A number without the digits a header adds to it: `0.000125`, `61.2`, `300`.
fn number(v: f64) -> String {
    let digits = if v.abs() >= 1.0 { 2 } else { 6 };
    let text = format!("{v:.digits$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

/// The lights of a set, with the group of the flats of their nights.
type Part<'a> = (Option<usize>, Vec<&'a (PathBuf, String)>);

/// The lights of a run of a script, with what calibrates them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Set {
    /// The folder of the run: the working folder of the script.
    pub home: PathBuf,
    /// What it holds, `M42 Ha 300s`.
    pub name: String,
    /// Which groups it takes, in the order of [`FrameKind`].
    pub groups: [Option<usize>; 5],
    pub lights: Vec<PathBuf>,
    /// The script made for these frames, when there is one.
    pub script: Option<String>,
    /// What to know before running it.
    pub notes: Vec<String>,
}

/// What a folder holds and how it is divided.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sorted {
    pub root: PathBuf,
    pub out: PathBuf,
    pub groups: Vec<Group>,
    pub sets: Vec<Set>,
    /// Stacks of lights, which are results.
    pub results: usize,
    /// The files whose header cannot be read, with the reason.
    pub unread: Vec<(PathBuf, String)>,
    /// The folders of the sets are on the disk.
    pub done: bool,
}

/// Reads the folder `root` and gathers its frames alike.
pub fn scan(root: &Path, out: &Path) -> Result<Sorted> {
    let mut files = Vec::new();
    files_in(root, 0, &mut files);
    files.retain(|f| !f.starts_with(out));
    if files.is_empty() {
        return Err(Error::param("sortframes", format!("no FITS, XISF, TIFF or RAW image in {}", root.display())));
    }
    let (read, total) = (AtomicUsize::new(0), files.len());
    let frames = crate::parx::tasks(&files[..], |p| {
        let frame = read_frame(p, root);
        let n = read.fetch_add(1, Ordering::Relaxed) + 1;
        if n.is_multiple_of(20) || n == total {
            astrot_core::live::progress("Reading the headers", n as f64 / total as f64);
        }
        frame
    });
    let mut sorted = Sorted { root: root.to_path_buf(), out: out.to_path_buf(), ..Sorted::default() };
    type Key = (Option<FrameKind>, bool, String, (usize, usize), String, [i64; 3], String);
    let mut groups: BTreeMap<(bool, Key), Vec<Frame>> = BTreeMap::new();
    for (path, frame) in files.iter().zip(frames) {
        let f = match frame {
            Ok(f) => f,
            Err(e) => {
                sorted.unread.push((path.clone(), e.to_string()));
                continue;
            }
        };
        if f.master && f.kind.is_none_or(|k| k == FrameKind::Light) {
            sorted.results += 1;
            continue;
        }
        let (s, kind) = (&f.shot, f.kind);
        let light = kind == Some(FrameKind::Light);
        // the flats of a night have the exposure each filter needs, and follow the dust of the day
        let flat = kind == Some(FrameKind::Flat);
        let object = match kind {
            Some(FrameKind::Light) => f.object.clone(),
            Some(_) => String::new(),
            None => path.parent().map(name_of).unwrap_or_default(),
        };
        let filter = if light || flat || kind.is_none() { s.filter.clone() } else { String::new() };
        let exposure = if flat || kind == Some(FrameKind::Bias) { -1 } else { key_of(s.exposure) };
        let camera = if flat { [exposure, -1, -1] } else { [exposure, key_of(s.gain), key_of(s.offset)] };
        let night = if flat { f.night.clone() } else { String::new() };
        // the frames of no known kind come last
        groups.entry((kind.is_none(), (kind, f.master, object, s.size, filter, camera, night))).or_default().push(f);
    }
    for ((_, (kind, master, object, _, filter, ..)), frames) in groups {
        for frames in by_temperature(frames, matches!(kind, Some(FrameKind::Dark | FrameKind::DarkFlat | FrameKind::Bias))) {
            let first = &frames[0];
            let temps: Vec<f64> = frames.iter().filter_map(|f| f.shot.temperature).collect();
            let temperature = (!temps.is_empty()).then(|| temps.iter().sum::<f64>() / temps.len() as f64);
            let single = kind.is_some_and(|k| k != FrameKind::Light) && frames.len() == 1;
            sorted.groups.push(Group {
                kind,
                master: master || single,
                object: object.clone(),
                shot: Shot { temperature, filter: filter.clone(), ..first.shot.clone() },
                mosaic: first.mosaic,
                smart: first.smart,
                bytes: frames.iter().map(|f| f.bytes).sum(),
                files: frames.iter().map(|f| (f.path.clone(), f.night.clone())).collect(),
            });
        }
    }
    Ok(sorted)
}

/// Splits the frames where their temperature jumps: the darks of -10 and of -20 degrees.
fn by_temperature(mut frames: Vec<Frame>, split: bool) -> Vec<Vec<Frame>> {
    if !split {
        return vec![frames];
    }
    let of = |f: &Frame| f.shot.temperature.unwrap_or(f64::NEG_INFINITY);
    frames.sort_by(|a, b| of(a).total_cmp(&of(b)));
    let mut out: Vec<Vec<Frame>> = Vec::new();
    for f in frames {
        match out.last_mut() {
            Some(last) if last.last().is_some_and(|p| of(p) == of(&f) || of(&f) - of(p) <= STEP) => last.push(f),
            _ => out.push(vec![f]),
        }
    }
    for g in &mut out {
        g.sort_by(|a, b| astrot_seq::convert::natural_cmp(&a.path.to_string_lossy(), &b.path.to_string_lossy()));
    }
    out
}

impl Sorted {
    /// The kinds told by the user, by the number of the row; `None` leaves the frames out.
    pub fn set_kinds(&mut self, kinds: &[(usize, Option<FrameKind>)]) -> Result<()> {
        for (row, kind) in kinds {
            let n = self.groups.len();
            let Some(g) = row.checked_sub(1).and_then(|i| self.groups.get_mut(i)) else {
                return Err(Error::param("-kind", format!("there is no row {row}, the list has {n}")));
            };
            g.kind = *kind;
            g.master = g.master && *kind != Some(FrameKind::Light);
        }
        Ok(())
    }

    /// The calibration group of `kind` closest to `light`.
    fn best(&self, kind: FrameKind, as_kind: FrameKind, light: &Shot, day: Option<i64>, any: bool) -> Option<usize> {
        let of_kind = self.groups.iter().enumerate().filter(|(_, g)| g.kind == Some(kind));
        of_kind
            .filter_map(|(i, g)| {
                let own = g.files.first().and_then(|f| day_of(&f.1));
                distance(as_kind, &g.shot, own, light, day, any).map(|d| (i, d, g.master))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.2.cmp(&b.2)))
            .map(|(i, ..)| i)
    }

    /// Divides the lights in sets: by object, filter, exposure and camera, and by night when the
    /// nights have flats of their own; each with the calibration frames that go with it.
    pub fn plan(&mut self) {
        let mut sets = Vec::new();
        for (at, g) in self.groups.iter().enumerate().filter(|(_, g)| g.kind == Some(FrameKind::Light)) {
            let mut parts: Vec<Part> = Vec::new();
            let mut flat_of: HashMap<&str, Option<usize>> = HashMap::new();
            for file in &g.files {
                let flat =
                    *flat_of.entry(&file.1).or_insert_with(|| self.best(FrameKind::Flat, FrameKind::Flat, &g.shot, day_of(&file.1), false));
                match parts.iter_mut().find(|p| p.0 == flat) {
                    Some(p) => p.1.push(file),
                    None => parts.push((flat, vec![file])),
                }
            }
            let several = parts.len() > 1;
            for (flat, files) in parts {
                let night = files.iter().map(|f| f.1.as_str()).min().unwrap_or_default();
                let s = &g.shot;
                let mut words = vec![if g.object.is_empty() { "Lights".to_string() } else { astrot_core::names::for_file(&g.object) }];
                words.extend((!s.filter.is_empty()).then(|| s.filter.clone()));
                words.extend(s.exposure.map(|v| format!("{}s", number(v))));
                words.extend(several.then(|| night.to_string()));
                let mut set = Set { name: words.join(" "), lights: files.iter().map(|f| f.0.clone()).collect(), ..Set::default() };
                let day = day_of(night);
                set.groups[FrameKind::Light as usize] = Some(at);
                set.groups[FrameKind::Dark as usize] = self.best(FrameKind::Dark, FrameKind::Dark, s, day, false);
                set.groups[FrameKind::Flat as usize] = flat;
                set.groups[FrameKind::Bias as usize] = self.best(FrameKind::Bias, FrameKind::Bias, s, day, false);
                if let Some(f) = flat.map(|i| &self.groups[i]) {
                    set.groups[FrameKind::DarkFlat as usize] = self.best(FrameKind::DarkFlat, FrameKind::Dark, &f.shot, day, true);
                }
                self.advise(&mut set);
                sets.push(set);
            }
        }
        // two sets of one name are told apart by their camera settings, then by a number
        let mut names: HashMap<String, usize> = HashMap::new();
        sets.iter().for_each(|s| *names.entry(s.name.to_lowercase()).or_default() += 1);
        let mut taken = HashSet::new();
        for set in &mut sets {
            let light = set.groups[0].map(|i| &self.groups[i].shot);
            if names[&set.name.to_lowercase()] > 1
                && let Some(gain) = light.and_then(|s| s.gain)
            {
                set.name += &format!(" gain {}", number(gain));
            }
            let base = set.name.clone();
            let mut k = 1;
            while !taken.insert(set.name.to_lowercase()) {
                k += 1;
                set.name = format!("{base} {k}");
            }
        }
        let alone = sets.len() == 1;
        for set in &mut sets {
            set.home = if alone { self.out.clone() } else { self.out.join(folder_name(&set.name)) };
        }
        self.sets = sets;
    }

    /// The group of a kind in a set, when it is made of single frames, or is a master.
    fn of(&self, set: &Set, kind: FrameKind, master: bool) -> Option<&Group> {
        set.groups[kind as usize].map(|i| &self.groups[i]).filter(|g| g.master == master)
    }

    /// The script for the frames of a set, and what is missing.
    fn advise(&self, set: &mut Set) {
        let Some(light) = self.of(set, FrameKind::Light, false) else { return };
        let frames = |k| self.of(set, k, false).is_some();
        let master = |k| self.of(set, k, true).is_some();
        // the dark flats take the place of the bias
        let bias = frames(FrameKind::Bias) || (frames(FrameKind::DarkFlat) && !master(FrameKind::Bias));
        let (dark, flat) = (frames(FrameKind::Dark), frames(FrameKind::Flat));
        let mut notes = Vec::new();
        let elsewhere = |kind: FrameKind| self.groups.iter().filter(|g| g.kind == Some(kind)).map(Group::describe).collect::<Vec<_>>();
        for kind in [FrameKind::Dark, FrameKind::Flat, FrameKind::Bias] {
            let there = elsewhere(kind);
            if set.groups[kind as usize].is_none() && !there.is_empty() {
                let label = kind.label().to_lowercase();
                notes.push(format!("no {label} go with these lights ({}): there are {}", light.describe(), there.join("; ")));
            }
        }
        let masters = [FrameKind::Bias, FrameKind::Dark, FrameKind::Flat].map(master);
        let calibrated = bias || dark || flat || masters.contains(&true);
        let script = if let Some(smart) = light.smart.filter(|_| !calibrated) {
            Some(if smart == Smart::Seestar { "Seestar_Preprocessing" } else { "Dwarf_Preprocessing" })
        } else if masters == [true, true, false] && flat && light.mosaic {
            Some("OSC_Preprocessing_Master_Dark_Bias")
        } else if masters.contains(&true) {
            notes.push("the masters are used by the Calibration window, which finds them by itself".to_string());
            None
        } else {
            if flat && !bias {
                notes.push("the flats are not used by the script: they need bias frames or dark flats".to_string());
            }
            Some(match (light.mosaic, bias, dark, flat && bias) {
                (true, true, true, true) => "OSC_Preprocessing",
                (true, _, false, true) => "OSC_Preprocessing_WithoutDark",
                (true, true, true, false) => "OSC_Preprocessing_NoFlat",
                (true, _, true, _) => "OSC_Preprocessing_WithoutFlat",
                (true, ..) => "OSC_Preprocessing_WithoutDBF",
                (false, true, true, true) => "Mono_Preprocessing",
                (false, _, false, true) => "Mono_Preprocessing_NoDark",
                (false, _, true, _) => "Mono_Preprocessing_WithoutFlat",
                (false, ..) => "Mono_Preprocessing_WithoutDBF",
            })
        };
        (set.script, set.notes) = (script.map(|s| format!("{s}.atsf")), notes);
    }

    /// The files of a set and where each one goes.
    fn places(&self, set: &Set) -> Vec<(PathBuf, PathBuf)> {
        let (mut out, mut masters) = (Vec::new(), Vec::new());
        let mut taken: HashSet<PathBuf> = HashSet::new();
        let mut put = |files: &mut dyn Iterator<Item = &PathBuf>, folder: &str| {
            for file in files {
                let name = name_of(file);
                let (stem, ext) = name.split_once('.').unwrap_or((&name, ""));
                let mut to = set.home.join(folder).join(&name);
                let mut k = 1;
                // two frames of one name, from two folders
                while !taken.insert(PathBuf::from(to.to_string_lossy().to_lowercase())) {
                    k += 1;
                    to = set.home.join(folder).join(format!("{stem}_{k}.{ext}"));
                }
                out.push((file.clone(), to));
            }
        };
        put(&mut set.lights.iter(), FrameKind::Light.folder());
        let has_bias = set.groups[FrameKind::Bias as usize].is_some();
        for kind in &FrameKind::ALL[1..] {
            let Some(g) = set.groups[*kind as usize].map(|i| &self.groups[i]) else { continue };
            let kind = if *kind == FrameKind::DarkFlat && !has_bias { FrameKind::Bias } else { *kind };
            if !g.master {
                put(&mut g.files.iter().map(|f| &f.0), kind.folder());
            } else if let Some((file, _)) = g.files.first() {
                let name = name_of(file);
                let ext = name.split_once('.').map_or("fit", |(_, e)| e);
                let to = set.home.join("masters").join(format!("{}_stacked.{}", kind.word(), ext.to_lowercase()));
                masters.push((file.clone(), to));
            }
        }
        out.append(&mut masters);
        out
    }

    /// Makes the folders of the sets. The originals are never touched: a frame gets a second name
    /// on the same disk, which takes no room, and is copied where that is not possible.
    pub fn write(&mut self) -> Result<Vec<String>> {
        let out = self.out.clone();
        let places: Vec<(PathBuf, PathBuf)> = self.sets.iter().flat_map(|s| self.places(s)).collect();
        clear(&out);
        let folders: std::collections::BTreeSet<&Path> = places.iter().filter_map(|p| p.1.parent()).collect();
        for dir in &folders {
            if !astrot_core::disk::entries(dir).is_empty() {
                let text = format!("{} already holds other files: choose another folder for the result", dir.display());
                return Err(Error::param("sortframes", text));
            }
        }
        for dir in &folders {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(*dir, e))?;
        }
        let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let mut put: Vec<Value> = Vec::new();
        let list = out.join(LIST_FILE);
        let save = |put: &[Value]| astrot_core::atomic::save(&list, json!(put).to_string()).map_err(|e| Error::io(&list, e));
        let (mut copied, mut room) = (0usize, None);
        let made = (|| -> Result<()> {
            for (n, (from, to)) in places.iter().enumerate() {
                if astrot_core::stop::requested() {
                    return Err(Error::Cancelled);
                }
                if std::fs::hard_link(from, to).is_err() {
                    if room.is_none() {
                        let need: u64 = places[n..].iter().map(|p| size(&p.0)).sum();
                        let free = astrot_core::host::free_disk_bytes(&out).unwrap_or(u64::MAX);
                        if need > free {
                            let gb = |b: u64| b as f64 / 1e9;
                            let text = format!(
                                "this disk needs copies of the frames, {:.1} GB, and has {:.1} GB free: choose a folder on another disk",
                                gb(need),
                                gb(free)
                            );
                            return Err(Error::param("sortframes", text));
                        }
                        room = Some(need);
                    }
                    astrot_core::disk::copy(from, to).map_err(|e| Error::io(to, e))?;
                    copied += 1;
                }
                put.push(json!({ "file": to, "from": from, "bytes": size(to) }));
                if n % 20 == 0 {
                    astrot_core::live::progress("Making the folders", n as f64 / places.len() as f64);
                }
            }
            Ok(())
        })();
        // the list tells the next run what it can take away, also after one that stopped half way
        save(&put)?;
        made?;
        self.done = true;
        let mut log = vec![format!("{} frames in {} folder(s) under {}", places.len(), self.sets.len(), out.display())];
        if copied > 0 {
            log.push(format!("{copied} of them are copies: this disk cannot give a file a second name"));
        }
        Ok(log)
    }

    /// The lines of the list.
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (i, g) in self.groups.iter().enumerate() {
            let kind = match (g.kind, g.master) {
                (Some(k), true) => format!("Master {}", k.word()),
                (Some(k), false) => k.label().to_string(),
                (None, _) => "Not recognized".to_string(),
            };
            let mut line = format!("{}. {kind}: {}", i + 1, g.files.len());
            for part in [g.object.clone(), g.describe(), g.nights().join(" ")] {
                if !part.is_empty() {
                    line += &format!(", {part}");
                }
            }
            out.push(line);
        }
        if self.results > 0 {
            out.push(format!("{} stacked image(s) left out", self.results));
        }
        out.extend(self.unread.iter().map(|(p, why)| format!("Warning: {} is left out, it cannot be read: {why}", name_of(p))));
        for set in &self.sets {
            let mut parts = vec![format!("{} lights", set.lights.len())];
            for kind in &FrameKind::ALL[1..] {
                if let Some(g) = set.groups[*kind as usize].map(|i| &self.groups[i]) {
                    let label = kind.label().to_lowercase();
                    parts.push(if g.master { format!("master {}", kind.word()) } else { format!("{} {label}", g.files.len()) });
                }
            }
            out.push(format!("{}: {}", set.name, parts.join(", ")));
            out.extend(set.script.iter().map(|s| format!("    script: {s}, in {}", set.home.display())));
            out.extend(set.notes.iter().map(|n| format!("    {n}")));
        }
        out
    }
}

/// A name as a folder.
fn folder_name(name: &str) -> String {
    let good = |c: char| if c.is_alphanumeric() || "-_.+".contains(c) { c } else { '_' };
    name.chars().map(good).collect::<String>().trim_matches(['.', '_']).to_string()
}

/// Takes away what an earlier run put in `out`: only the files of its list that did not change and
/// whose original is still there.
fn clear(out: &Path) {
    let list = out.join(LIST_FILE);
    let Ok(text) = std::fs::read_to_string(&list) else { return };
    let items: Vec<Value> = serde_json::from_str(&text).unwrap_or_default();
    let mut folders = HashSet::new();
    for item in &items {
        let path = |k: &str| item.get(k).and_then(Value::as_str).map(PathBuf::from);
        let (Some(file), Some(from)) = (path("file"), path("from")) else { continue };
        let bytes = item.get("bytes").and_then(Value::as_u64);
        let same = |p: &Path| std::fs::metadata(p).ok().map(|m| m.len()) == bytes;
        if file.starts_with(out) && same(&file) && same(&from) && std::fs::remove_file(&file).is_ok() {
            folders.extend(file.parent().map(Path::to_path_buf));
        }
    }
    // the folders left empty, and the one of the set when nothing else is in it
    for dir in folders {
        let _ = std::fs::remove_dir(&dir);
        let _ = dir.parent().filter(|p| *p != out).map(std::fs::remove_dir);
    }
    let _ = std::fs::remove_file(&list);
}

const USAGE: &str = "sortframes [folder] [-out=folder] [-kind=row:{light|dark|flat|darkflat|bias|skip},...] [-list]";

fn parse(args: &[String]) -> Result<Value> {
    let folders = words::positionals(args);
    if folders.len() > 1 {
        return Err(words::usage_err(USAGE));
    }
    let mut kinds = Vec::new();
    for pair in words::opt(args, "kind").unwrap_or_default().split(',').filter(|p| !p.is_empty()) {
        let row = pair.split_once(':').and_then(|(row, kind)| Some((row.parse::<usize>().ok()?, kind.to_ascii_lowercase())));
        let row = row.filter(|(_, k)| k == "skip" || FrameKind::ALL.iter().any(|f| f.word() == k));
        let Some((row, kind)) = row else {
            return Err(Error::param("-kind", format!("`{pair}` is not a row and a kind, like 3:dark")));
        };
        kinds.push(json!([row, kind]));
    }
    Ok(json!({
        "folder": folders.first().copied().unwrap_or("."),
        "out": words::opt(args, "out").unwrap_or_default(),
        "kinds": kinds,
        "list": words::flag(args, "list"),
    }))
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let text = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    let root = e.resolve(&text("folder"));
    if !root.is_dir() {
        return Err(Error::param("sortframes", format!("{} is not a folder", root.display())));
    }
    let out = if text("out").is_empty() { root.join(OUT_DIR) } else { e.resolve(&text("out")) };
    if root.starts_with(&out) {
        return Err(Error::param("-out", "the result cannot go in the folder of the frames: choose a folder of its own"));
    }
    let kinds: Vec<(usize, Option<FrameKind>)> = p
        .get("kinds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            Some((v.get(0)?.as_u64()? as usize, FrameKind::ALL.into_iter().find(|k| Some(k.word()) == v.get(1).and_then(Value::as_str))))
        })
        .collect();
    let mut sorted = scan(&root, &out)?;
    sorted.set_kinds(&kinds)?;
    sorted.plan();
    let mut messages = sorted.lines();
    let list = p.get("list").and_then(Value::as_bool).unwrap_or(false);
    if !list {
        if sorted.sets.is_empty() {
            astrot_core::live::flush(&mut messages);
            return Err(Error::param("sortframes", "no lights among these images"));
        }
        messages.extend(sorted.write()?);
    }
    let data = json!(sorted);
    e.frames = Some(sorted);
    Ok(Outcome { messages, data: Some(data) })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "sortframes",
        aliases: &[],
        usage: USAGE,
        summary: "Tell the lights, darks, flats, dark flats and bias of a folder apart from their headers, and make the folders of the preprocessing scripts from them (default: `astrot_frames` in the same folder). `-list` only shows what was found, `-kind=` corrects what a row of that list is. The originals are not changed",
        origins: &[Origin::Application],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::{CardValue, Image};

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("astrot-frames-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A tiny frame with its header: kind, exposure, filter, date, temperature.
    fn frame(path: &Path, kind: &str, exposure: f64, filter: &str, date: &str, temperature: f64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut img = Image::from_planar(4, 3, 1, vec![0.1; 12]).unwrap();
        let text = |t: &str| CardValue::Str(t.into());
        if !kind.is_empty() {
            img.meta.set("IMAGETYP", text(kind), "");
        }
        if kind.starts_with("Light") {
            img.meta.set("OBJECT", text("M 42"), "");
        }
        if !filter.is_empty() {
            img.meta.set("FILTER", text(filter), "");
        }
        img.meta.set("EXPTIME", CardValue::Real(exposure), "");
        img.meta.set("GAIN", CardValue::Int(100), "");
        img.meta.set("CCD-TEMP", CardValue::Real(temperature), "");
        img.meta.set("DATE-OBS", text(date), "");
        astrot_io::save(path, &img, &astrot_io::SaveOptions::default()).unwrap();
    }

    #[test]
    fn the_kind_is_read_in_headers_names_and_folders() {
        use FrameKind::*;
        for (text, kind) in [
            ("Light Frame", Some(Light)),
            ("Dark Shark Nebula_LIGHT_001", Some(Light)),
            ("masterDark_300s", Some(Dark)),
            ("FlatDark", Some(DarkFlat)),
            ("twilight flat", Some(Flat)),
            ("Offset_001", Some(Bias)),
            ("M42_300s_gain100_offset50", None),
            ("zero", Some(Bias)),
        ] {
            assert_eq!(kind_in(text), kind, "{text}");
        }
        for (text, kind) in [
            ("darks_300s", Some(Dark)),
            ("Flat", Some(Flat)),
            ("BIAS 2", Some(Bias)),
            ("Dark Shark Nebula", None),
            ("M42 flats", Some(Flat)),
        ] {
            assert_eq!(folder_kind(text), kind, "{text}");
        }
        assert_eq!(
            [filter_name("H-alpha"), filter_name("O3"), filter_name("L-Ultimate"), filter_name("None")],
            ["Ha", "OIII", "L-Ultimate", ""]
        );
        assert_eq!((filter_in("flat_r_001", true), filter_in("m42_r_001", false)), ("R".into(), String::new()));
    }

    /// Two nights with their flats, darks of two exposures and two temperatures, one master, and a
    /// frame of no kind: each set gets what goes with it, the originals stay, and a second run
    /// takes the place of the first.
    #[test]
    fn each_set_gets_the_calibration_that_goes_with_it() {
        let d = folder("sets");
        for (n, day) in [("n1", "2024-11-03"), ("n2", "2024-11-20")] {
            for i in 0..3 {
                frame(&d.join(format!("{n}/M42_{i}.fit")), "Light Frame", 300.0, "Ha", &format!("{day}T22:00:0{i}"), -10.1);
                frame(&d.join(format!("{n}/flat_{i}.fit")), "Flat Field", 1.5 + f64::from(i), "h", &format!("{day}T18:00:0{i}"), -5.0);
            }
        }
        for i in 0..4 {
            frame(&d.join(format!("lib/d300_{i}.fit")), "Dark", 300.0, "", "2024-10-01T10:00:00", -10.0);
            frame(&d.join(format!("lib/d300w_{i}.fit")), "Dark", 300.0, "", "2024-10-01T10:00:00", -3.0);
            frame(&d.join(format!("lib/d60_{i}.fit")), "Dark", 60.0, "", "2024-10-01T10:00:00", -10.0);
        }
        frame(&d.join("lib/masterBias.fit"), "", 0.001, "", "2024-10-01T10:00:00", -10.0);
        frame(&d.join("other/x.fit"), "", 5.0, "", "", 0.0);
        std::fs::write(d.join("n1/._M42_0.fit"), b"finder").unwrap();
        std::fs::write(d.join("n1/broken.fit"), b"no").unwrap();
        let mut e = Engine::new();
        e.cwd = d.clone();
        let out = e.exec_line("sortframes").unwrap();
        let s = e.frames.clone().unwrap();
        assert_eq!((s.sets.len(), s.unread.len(), s.done), (2, 1, true), "{:#?}", out.messages);
        let names: Vec<&str> = s.sets.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["M42 Ha 300s 2024-11-03", "M42 Ha 300s 2024-11-20"]);
        for (set, night) in s.sets.iter().zip(["n1", "n2"]) {
            let count = |k: &str| astrot_core::disk::entries(&set.home.join(k)).len();
            assert_eq!([count("lights"), count("darks"), count("flats"), count("biases")], [3, 4, 3, 0], "{:?}", set.home);
            assert!(set.home.join("masters/bias_stacked.fit").is_file());
            let flat = s.groups[set.groups[2].unwrap()].files[0].0.clone();
            assert!(flat.starts_with(d.join(night)), "{flat:?}");
            let dark = &s.groups[set.groups[1].unwrap()].shot;
            assert_eq!((dark.exposure, dark.temperature), (Some(300.0), Some(-10.0)));
        }
        let unknown = s.groups.iter().position(|g| g.kind.is_none()).unwrap();
        assert_eq!((unknown + 1, s.groups[unknown].object.as_str()), (s.groups.len(), "other"));
        assert!(d.join("n1/M42_0.fit").is_file());
        // the row told by hand becomes a set of its own, and the result is made again
        e.exec_line(&format!("sortframes -kind={}:light", unknown + 1)).unwrap();
        assert_eq!(e.frames.as_ref().unwrap().sets.len(), 3);
        assert!(e.exec_line("sortframes -kind=99:dark").is_err() && e.exec_line("sortframes -kind=1:lamp").is_err());
        // nothing that is not ours is taken away
        std::fs::write(s.sets[0].home.join("lights/mine.fit"), b"mine").unwrap();
        assert!(e.exec_line("sortframes").is_err());
        assert!(s.sets[0].home.join("lights/mine.fit").is_file());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Frames without headers, named by their folders, and the dark flats in the place of the bias.
    #[test]
    fn the_folders_tell_the_kind_and_the_script() {
        let d = folder("names");
        for i in 0..3 {
            for (k, t) in [("Lights", 30.0), ("Dark 30s", 30.0), ("flats", 0.5), ("dark flats", 0.5)] {
                frame(&d.join(format!("{k}/IMG_{i}.fit")), "", t, "", "", 0.0);
            }
        }
        let mut e = Engine::new();
        e.cwd = d.clone();
        e.exec_line("sortframes -list").unwrap();
        let s = e.frames.clone().unwrap();
        assert!(!s.done && !d.join(OUT_DIR).exists());
        assert_eq!((s.sets.len(), s.sets[0].home.clone()), (1, d.join(OUT_DIR)));
        assert_eq!(s.sets[0].script.as_deref(), Some("Mono_Preprocessing.atsf"));
        let to: HashSet<String> = s.places(&s.sets[0]).iter().filter_map(|p| p.1.parent().map(name_of)).collect();
        assert_eq!(to, ["lights", "darks", "flats", "biases"].map(String::from).into());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Three single frames alike are not masters, a lone file is.
    #[test]
    fn single_frames_are_not_masters() {
        let d = folder("masters");
        for i in 0..3 {
            frame(&d.join(format!("dark_{i}.fit")), "Dark", 300.0, "", "", -10.0 + f64::from(i) * 0.2);
        }
        frame(&d.join("dark_60.fit"), "Dark", 60.0, "", "", -10.0);
        frame(&d.join("masterDark.fit"), "Dark", 300.0, "", "", -10.0);
        let found: Vec<String> = masters_in(&d).iter().map(|m| name_of(&m.path)).collect();
        assert_eq!(found, ["dark_60.fit", "masterDark.fit"]);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
