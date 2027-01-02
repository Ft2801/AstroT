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

//! The disk space a run needs, reckoned from its frames before it starts.

use std::path::{Path, PathBuf};

use crate::seqtools::{PrepForm, RegisterForm, StackingForm};
use crate::state::WindowKind;

/// What a run writes, where, and the names of the files of an earlier run it replaces.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Need {
    pub bytes: u64,
    pub dir: PathBuf,
    pub replaces: Vec<String>,
}

/// The size of a frame: pixels, channels and bytes per sample.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Frame {
    pixels: u64,
    channels: u64,
    sample: u64,
}

impl Frame {
    fn of(path: &Path) -> Option<Self> {
        if let Ok(r) = astrot_fits::FitsImageReader::open(path) {
            let sample = (r.bitpix().unsigned_abs() / 8).max(1);
            return Some(Self { pixels: (r.width() * r.height()) as u64, channels: r.channels() as u64, sample });
        }
        // Another format: a camera file is packed to about half of its 16-bit samples.
        let len = std::fs::metadata(path).ok()?.len();
        Some(Self { pixels: len, channels: 1, sample: 2 })
    }

    fn bytes(self) -> u64 {
        self.pixels * self.channels * self.sample
    }

    fn with(self, channels: u64, sample: u64) -> Self {
        Self { channels, sample, ..self }
    }
}

fn is_fits(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["fit", "fits", "fts", "fz"].contains(&e.to_ascii_lowercase().as_str()))
}

/// The bytes of the sequence made from the images of a folder: links take none.
fn imported(first: &Path, frame: Frame, count: u64) -> u64 {
    if is_fits(first) && astrot_seq::convert::symlinks_allowed() { 0 } else { frame.bytes() * count }
}

fn calibration(f: &PrepForm, sample: u64) -> Option<Need> {
    let first = PathBuf::from(f.first_light()?);
    let count = match f.lights.len() {
        0 => astrot_seq::convert::folder_images(Path::new(&f.lights_folder)).1.len(),
        n => n,
    } as u64;
    let frame = Frame::of(&first)?;
    let channels = if f.debayer { 3 } else { frame.channels };
    Some(Need {
        bytes: imported(&first, frame, count) + frame.with(channels, sample).bytes() * count,
        dir: f.work_dir().into(),
        replaces: vec![crate::seqtools::STACK_SEQ.into(), format!("{}{}", f.prefix, crate::seqtools::STACK_SEQ)],
    })
}

fn registration(f: &RegisterForm, sample: u64) -> Option<Need> {
    let first = PathBuf::from(f.frame_path(f.files.first()?));
    let count = f.files.len() as u64;
    let frame = Frame::of(&first)?;
    let import = if f.seq.is_empty() { imported(&first, frame, count) } else { 0 };
    // the debayered frames are written once before their registration, and once after
    let debayer = f.seq.is_empty() && f.debayer;
    let (channels, copies) = if debayer { (3, 2) } else { (frame.channels, 1) };
    Some(Need {
        bytes: import + frame.with(channels, sample).bytes() * count * copies,
        dir: f.work_path(),
        replaces: vec![format!("{}{}", crate::seqtools::REGISTER_PREFIX, f.seq_name())],
    })
}

fn stacking(f: &StackingForm, sample: u64) -> Option<Need> {
    let first = PathBuf::from(f.frame_path(&f.files.first()?.0));
    let own = f.files.len() as u64;
    let frame = Frame::of(&first)?;
    let mosaic = (f.debayer || f.drizzle) && f.first_is_mosaic();
    let channels = if mosaic { 3 } else { frame.channels };
    let mut bytes = frame.with(channels, 4).bytes();
    if f.seq.is_empty() {
        bytes += imported(&first, frame, own);
        if f.debayer || f.fix_banding || f.fix_bad_lines {
            bytes += frame.with(if f.debayer { channels } else { frame.channels }, sample).bytes() * own;
        }
    }
    if !f.nights.is_empty() {
        bytes += imported(&first, frame, own + f.nights.iter().map(|n| n.frames as u64).sum::<u64>());
    }
    if f.drizzle {
        // a registered frame and its weights
        let scaled = frame.pixels as f64 * f.drizzle_scale * f.drizzle_scale;
        bytes += (scaled * (channels * 4 * 2) as f64) as u64 * own;
    }
    Some(Need { bytes, dir: f.work_dir().into(), replaces: f.written() })
}

/// A preprocessing script: its folders of frames converted, the lights calibrated and registered.
fn script(text: &str, home: &Path, sample: u64) -> Option<Need> {
    let lines: Vec<String> = text.lines().map(|l| l.trim().to_ascii_lowercase()).filter(|l| !l.starts_with('#')).collect();
    let sample = lines
        .iter()
        .rev()
        .find_map(|l| match l.as_str() {
            "set16bits" => Some(2),
            "set32bits" => Some(4),
            _ => None,
        })
        .unwrap_or(sample);
    let mut bytes = 0;
    for name in crate::scriptrunner::frame_folders(text) {
        let dir = home.join(&name);
        let images = astrot_seq::convert::folder_images(&dir).1;
        let Some(first) = images.first().map(|n| dir.join(n)) else { continue };
        let (count, frame) = (images.len() as u64, Frame::of(&first)?);
        bytes += imported(&first, frame, count);
        if name.starts_with("flats") {
            bytes += frame.with(frame.channels, sample).bytes() * count;
        }
        if name.starts_with("lights") {
            let colour = lines.iter().any(|l| l.starts_with("calibrate ") && l.contains("-debayer"));
            let light = frame.with(if colour { 3 } else { frame.channels }, sample).bytes() * count;
            // every step that writes the frames again
            let steps = lines
                .iter()
                .filter(|l| {
                    let step = l.split_whitespace().next().unwrap_or_default();
                    matches!(step, "calibrate" | "seqapplyreg" | "seqsubsky") && !l.contains("flat ")
                        || step == "register" && !l.contains("-2pass")
                })
                .count() as u64;
            bytes += light * steps;
        }
    }
    (bytes > 0).then(|| Need { bytes, dir: home.join("process"), replaces: vec![String::new()] })
}

/// What the run of a window writes, for the windows that write whole sequences. `sample`: the
/// bytes of the samples the session saves.
pub(crate) fn needed(kind: &WindowKind, home: &Path, sample: u64) -> Option<Need> {
    match kind {
        WindowKind::Preprocessing(f) => calibration(f, sample),
        WindowKind::Registration(f) => registration(f, sample),
        WindowKind::Stacking(f) => stacking(f, sample),
        WindowKind::ScriptRunner(f) => script(&f.expanded(), home, sample),
        _ => None,
    }
}

/// The bytes of the files of an earlier run, which the new one replaces.
fn replaced(need: &Need) -> u64 {
    std::fs::read_dir(&need.dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| need.replaces.iter().any(|r| e.file_name().to_string_lossy().starts_with(r.as_str())))
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

/// The bytes needed and the free ones, when the disk has not enough room.
pub(crate) fn short_of_space(need: &Need) -> Option<(u64, u64)> {
    let free = astrot_core::host::free_disk_bytes(&need.dir)?;
    (need.bytes > free.saturating_add(replaced(need))).then_some((need.bytes, free))
}

/// Gigabytes, as the disks are sold and shown.
pub(crate) fn gigabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1e9)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, frames: usize) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-space-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = astrot_core::Image::from_planar(40, 30, 1, vec![0.1; 1200]).unwrap();
        for i in 0..frames {
            astrot_fits::write_image(dir.join(format!("l_{i}.fit")), &img, astrot_core::SampleFormat::U16).unwrap();
        }
        dir
    }

    #[test]
    fn the_frames_give_the_space_a_run_takes() {
        let dir = folder("prep", 4);
        let mut f = PrepForm::new(dir.display().to_string());
        f.debayer = true;
        let link = if astrot_seq::convert::symlinks_allowed() { 0 } else { 4 * 1200 * 2 };
        let need = needed(&WindowKind::Preprocessing(Box::new(f)), &dir, 4).unwrap();
        assert_eq!(need.bytes, link + 4 * 1200 * 3 * 4);
        assert!(short_of_space(&need).is_none(), "a few kilobytes fit anywhere");
        assert!(short_of_space(&Need { bytes: u64::MAX, ..need }).is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_script_is_reckoned_from_its_folders() {
        let dir = folder("script", 0);
        let lights = folder("lights", 5);
        let _ = std::fs::remove_dir_all(dir.join("lights"));
        std::fs::rename(&lights, dir.join("lights")).unwrap();
        let link = if astrot_seq::convert::symlinks_allowed() { 0 } else { 5 * 1200 * 2 };
        let text = "set16bits\ncd lights\nconvert light -out=../process\ncd ../process\ncalibrate light -debayer\nregister pp_light\nstack r_pp_light rej 3 3";
        assert_eq!(script(text, &dir, 4).unwrap().bytes, link + 2 * 5 * 1200 * 3 * 2);
        assert!(script("autostretch\nsave x", &dir, 4).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
