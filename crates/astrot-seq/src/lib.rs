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
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The policy above is about production code: a test that cannot fail loudly is not a test.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable))]
// The element loops run on every core through `parx`, which indexes rows by position.
#![allow(clippy::needless_range_loop)]

pub use astrot_core::cfmt;
pub mod convert;
pub mod filter;
pub mod frames;
pub mod import;
pub mod parallel;
use astrot_par as parx;
pub mod seqfile;

pub use frames::{Frame, Lane, SerStackMeta, StatsLevel, frame_stats};
pub use seqfile::{ImgParam, NULL_OVERLAP_STAT, OverlapStats, RegParam, SeqStats, SeqType, Sequence, pair_index};

use std::collections::BTreeMap;
use std::path::Path;

use astrot_core::{Error, Image, Result, SampleFormat};

/// the engine `get_index_and_basename`: `base` + digits + `ext` (case-sensitive suffix). Returns
/// `(basename, index, fixed)`; `fixed` is the digit count when the number has leading zeros.
pub fn index_and_basename(file: &str, ext: &str) -> Option<(String, i32, i32)> {
    let stem = file.strip_suffix(ext)?;
    if file.len() < ext.len() + 2 {
        return None;
    }
    let b = stem.as_bytes();
    let digit_idx = b.len().checked_sub(1)?;
    if !b[digit_idx].is_ascii_digit() {
        return None;
    }
    let mut i = digit_idx as i64;
    let mut first_zero: i64 = -1;
    while i >= 0 && b[i as usize].is_ascii_digit() {
        if b[i as usize] == b'0' && first_zero < 0 {
            first_zero = i;
        }
        if b[i as usize] != b'0' && first_zero > 0 {
            first_zero = -1;
        }
        i -= 1;
    }
    let start = (i + 1) as usize;
    if start == 0 {
        return None;
    }
    let fixed = if first_zero >= 0 { (digit_idx - start + 1) as i32 } else { 0 };
    let index = stem[start..].parse::<i64>().ok()?.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    Some((stem[..start].to_string(), index, fixed))
}

/// the engine `check_seq` + `buildseqfile` for regular FITS sequences: scan `dir` for files named
/// `<base><number><ext>` and write a `.seq` file for every base with at least two images that
/// has none yet. Returns the names of the sequences found.
pub fn check_seq(dir: &Path, ext: &str) -> Result<Vec<String>> {
    let mut names = check_seq_of(dir, ext)?;
    // the compressed frames are a sequence too, where no plain ones have its name
    if !ext.ends_with(".fz") {
        for name in check_seq_of(dir, &format!("{ext}.fz"))? {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    Ok(names)
}

fn check_seq_of(dir: &Path, ext: &str) -> Result<Vec<String>> {
    // the numbers of the frames of each name, and the length they are written with
    let mut found: BTreeMap<String, (std::collections::BTreeSet<i32>, i32)> = BTreeMap::new();
    let mut names = Vec::new();
    for ent in std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))?.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if astrot_core::disk::hidden(&name) {
            continue;
        }
        // A SER capture is a sequence by itself.
        if let Some(base) = name.strip_suffix(".ser").or_else(|| name.strip_suffix(".SER"))
            && !dir.join(format!("{base}.seq")).exists()
            && let Ok(reader) = astrot_io::ser::SerReader::open(dir.join(&name))
        {
            let head = reader.header();
            let mut seq = Sequence::new_regular(dir.to_path_buf(), base, 0, head.frame_count as i32, 0);
            seq.seq_type = SeqType::Ser;
            seq.rx = head.width;
            seq.ry = head.height;
            seq.nb_layers = head.color.planes() as i32;
            seq.bitpix = if matches!(head.depth, astrot_io::ser::SerDepth::U8) { 8 } else { 20 };
            seq.write()?;
            names.push(base.to_string());
        }
        let tail = name.len().checked_sub(ext.len()).and_then(|at| name.get(at..));
        if name.len() < 4 || !tail.is_some_and(|t| t.eq_ignore_ascii_case(ext)) {
            continue;
        }
        if let Some((base, idx, fixed)) = index_and_basename(&name, ext) {
            let e = found.entry(base).or_insert_with(|| (Default::default(), fixed));
            e.0.insert(idx);
            e.1 = e.1.max(fixed);
        }
    }
    for (base, (numbers, fixed)) in found {
        let (Some(&beg), Some(&end)) = (numbers.first(), numbers.last()) else { continue };
        if beg == end || end <= 0 {
            continue;
        }
        let mut seq = Sequence::new_regular(dir.to_path_buf(), base.clone(), beg, 0, fixed);
        seq.fz = ext.ends_with(".fz");
        seq.imgparam.clear();
        for i in numbers {
            let fname = if fixed <= 1 { format!("{base}{i}{ext}") } else { format!("{base}{i:0width$}{ext}", width = fixed as usize) };
            if dir.join(&fname).is_file() {
                seq.imgparam.push(ImgParam { filenum: i, incl: true, rx: 0, ry: 0 });
            }
        }
        seq.number = seq.imgparam.len() as i32;
        seq.selnum = seq.number;
        if !seq.seq_path().exists() {
            seq.write()?;
        }
        names.push(base);
    }
    Ok(names)
}

/// the engine `create_one_regular_seq` (headless end of the generic sequence worker): files named
/// `<root><5 digits><ext>` in `dir` (regular expression `^root(\d{5})\ext$`, `fixed` = 5) form
/// a new sequence, written over any existing `<root>.seq`. Fewer than two matching files: no
/// sequence (the engine logs "Need at least 2 frames to be usable in the engine"), `Ok(None)`.
pub fn create_one_regular_seq(dir: &Path, root: &str, ext: &str) -> Result<Option<Sequence>> {
    regular_seq_of(dir, root, ext, &|_| true)
}

/// [`create_one_regular_seq`] of the files `written` by a process: the frames an earlier run left
/// in the folder under the same name are not part of the sequence.
pub fn regular_seq_of_written(dir: &Path, root: &str, ext: &str, written: &[std::path::PathBuf]) -> Result<Option<Sequence>> {
    let names: std::collections::HashSet<_> = written.iter().filter_map(|p| p.file_name()).collect();
    regular_seq_of(dir, root, ext, &|name| names.contains(std::ffi::OsStr::new(name)))
}

fn regular_seq_of(dir: &Path, root: &str, ext: &str, takes: &dyn Fn(&str) -> bool) -> Result<Option<Sequence>> {
    const FIXED: usize = 5;
    let (mut beg, mut end, mut n) = (i32::MAX, 0i32, 0usize);
    for ent in std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))?.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        let Some(digits) = name.strip_prefix(root).and_then(|r| r.strip_suffix(ext)) else { continue };
        if digits.len() != FIXED || !digits.bytes().all(|b| b.is_ascii_digit()) || !takes(&name) {
            continue;
        }
        let Ok(number) = digits.parse::<i32>() else { continue };
        beg = beg.min(number);
        end = end.max(number);
        n += 1;
    }
    if n < 2 {
        return Ok(None);
    }
    let mut seq = Sequence::new_regular(dir.to_path_buf(), root.to_string(), beg, 0, FIXED as i32);
    seq.fz = ext.ends_with(".fz");
    seq.imgparam.clear();
    for i in beg..=end {
        let name = format!("{root}{i:05}{ext}");
        if takes(&name) && dir.join(&name).is_file() {
            seq.imgparam.push(ImgParam { filenum: i, incl: true, rx: 0, ry: 0 });
        }
    }
    seq.number = seq.imgparam.len() as i32;
    seq.selnum = seq.number;
    seq.write()?;
    Ok(Some(seq))
}

/// A FITS sequence (one frame per HDU, all of one geometry) named without its `.seq`, as `convert
/// -fitseq -out=` leaves it: the metadata file is written next to it.
fn fits_sequence(dir: &Path, name: &str, ext: &str) -> Result<Option<Sequence>> {
    let known = [ext, ".fit", ".fits", ".fts"];
    let base = known.iter().find_map(|e| name.strip_suffix(e)).unwrap_or(name);
    let Some(path) = known.iter().map(|e| dir.join(format!("{base}{e}"))).find(|p| p.is_file()) else { return Ok(None) };
    let sizes = astrot_fits::image_sizes(&path)?;
    if sizes.len() < 2 || sizes.iter().any(|s| *s != sizes[0]) {
        return Ok(None);
    }
    let mut seq = Sequence::new_regular(dir.to_path_buf(), base.to_string(), 0, sizes.len() as i32, 0);
    seq.seq_type = SeqType::FitSeq;
    seq.check_basic_data()?;
    seq.write()?;
    Ok(Some(seq))
}

/// the engine `load_sequence`: `<name>.seq`, then `<name>_.seq`, else build the `.seq` files of the
/// directory ([`check_seq`]) and retry; finally `seq_check_basic_data`.
pub fn load_sequence(dir: &Path, name: &str, ext: &str) -> Result<Sequence> {
    // an empty field of a window: nothing to look for (and no `.seq` files to build)
    if name.trim().is_empty() {
        return Err(Error::param("sequence", "No sequence loaded"));
    }
    // a sequence of another folder, by its path
    let given = Path::new(name);
    if let (Some(folder), Some(file)) = (given.parent().filter(|p| !p.as_os_str().is_empty()), given.file_name().and_then(|f| f.to_str())) {
        return load_sequence(&dir.join(folder), file, ext);
    }
    let base = name.strip_suffix(".seq").unwrap_or(name);
    // a SER film, by the name of its file
    let film = Path::new(base).extension().is_some_and(|e| e.eq_ignore_ascii_case("ser")) && dir.join(base).is_file();
    let base = if film { &base[..base.len() - 4] } else { base };
    let file = dir.join(format!("{base}.seq"));
    let alt = (!name.ends_with(".seq") && !base.ends_with('_')).then(|| dir.join(format!("{base}_.seq")));
    let exists = |p: &Path| p.is_file();
    if !exists(&file) && !alt.as_deref().is_some_and(exists) {
        if astrot_core::live::active() {
            astrot_core::live::log(&format!("Checking sequences in the directory: {}.", dir.display()));
        }
        check_seq(dir, ext)?;
    }
    let mut seq = if exists(&file) {
        Sequence::read(&file)?
    } else if let Some(a) = alt.as_deref().filter(|p| exists(p)) {
        Sequence::read(a)?
    } else if let Some(cube) = fits_sequence(dir, base, ext)? {
        cube
    } else {
        return Err(Error::param("sequence", format!("No sequence `{name}' found.")));
    };
    seq.check_basic_data()?;
    Ok(seq)
}

/// The date a SER keeps for frame `i`.
fn ser_date(header: &astrot_io::ser::SerHeader, i: usize) -> Option<String> {
    header.timestamps.get(i).filter(|t| **t > 0).and_then(|&t| astrot_io::ser::ser_timestamp_to_fits_date(t))
}

impl Sequence {
    /// Load a frame using its sequence representation. FITSEQ frames are selected by image-HDU
    /// ordinal; regular FITS sequences continue to resolve one file per frame.
    pub fn load_image(&self, i: usize) -> Result<Image> {
        let path = self.image_path(i).ok_or_else(|| {
            Error::io(
                self.dir.join(self.image_basename(i).unwrap_or_default()),
                std::io::Error::new(std::io::ErrorKind::NotFound, "sequence image not found"),
            )
        })?;
        let mut image = match self.seq_type {
            SeqType::Regular => astrot_io::load(&path)?,
            SeqType::FitSeq => astrot_fits::read_image_index(&path, i, false)?,
            SeqType::Ser => {
                let mut r = astrot_io::ser::SerReader::open(&path)?;
                let (w, height, c) = {
                    let h = r.header();
                    (h.width, h.height, h.color.planes())
                };
                let planes = r.frame_planes(i)?;
                let (pattern, depth) = {
                    let h = r.header();
                    (h.color.bayer_pattern().map(str::to_string), h.depth)
                };
                let mut img = Image::from_planar(w, height, c, planes)?;
                img.meta.source_format = Some(match depth {
                    astrot_io::ser::SerDepth::U8 => SampleFormat::U8,
                    astrot_io::ser::SerDepth::U16 => SampleFormat::U16,
                });
                if let Some(p) = pattern {
                    img.meta.set("BAYERPAT", astrot_core::CardValue::Str(p), "");
                    img.meta.set("ROWORDER", astrot_core::CardValue::Str("BOTTOM-UP".into()), "");
                    img.meta.row_order = astrot_core::RowOrder::BottomUp;
                }
                if let Some(date) = ser_date(r.header(), i) {
                    img.meta.set("DATE-OBS", astrot_core::CardValue::Str(date), "");
                }
                // SER frames are stored top down (`ser_read_frame` fills the FITS buffer that
                // way after flipping); the reader hands planes in FITS data order already, so
                // the display convention is the same as a freshly loaded FITS frame.
                img
            }
        };
        image.meta.history.clear();
        Ok(image)
    }

    /// [`Sequence::load_image`] with the scaling of [`astrot_io::load_plan`].
    pub fn load_plan_image(&self, i: usize) -> Result<Image> {
        match (self.seq_type, self.image_path(i)) {
            (SeqType::Regular, Some(path)) => astrot_io::load_plan(&path),
            (SeqType::FitSeq, Some(path)) => astrot_io::load_plan_index(&path, i),
            _ => self.load_image(i),
        }
    }

    /// The header of frame `i` as [`Self::load_image`] gives it and its size (width, height, channels):
    /// the pixels are read only where the format keeps no header apart.
    pub fn frame_header(&self, i: usize) -> Result<(astrot_core::Metadata, [usize; 3])> {
        let fits = match (self.seq_type, self.image_path(i)) {
            (SeqType::Regular, Some(path)) if astrot_io::detect(&path) == Some(astrot_io::FileFormat::Fits) => Some((path, 0)),
            (SeqType::FitSeq, Some(path)) => Some((path, i)),
            _ => None,
        };
        if let Some(reader) = fits.and_then(|(path, index)| astrot_fits::FitsImageReader::open_image_index(path, index).ok()) {
            let mut meta = reader.metadata();
            meta.history.clear();
            return Ok((meta, [reader.width(), reader.height(), reader.channels()]));
        }
        let image = self.load_image(i)?;
        let size = [image.width(), image.height(), image.channels()];
        Ok((image.meta, size))
    }

    /// The header of frame `i` alone, wherever the sequence keeps its frames.
    pub fn frame_metadata(&self, i: usize) -> Result<astrot_core::Metadata> {
        let path =
            self.image_path(i).ok_or_else(|| Error::param("sequence", format!("image {} of sequence {} not found", i + 1, self.name)))?;
        match self.seq_type {
            SeqType::Regular => Ok(astrot_fits::read_metadata(&path)?.0),
            SeqType::FitSeq => Ok(astrot_fits::FitsImageReader::open_image_index(&path, i)?.metadata()),
            SeqType::Ser => {
                let reader = astrot_io::ser::SerReader::open(&path)?;
                let mut meta = astrot_core::Metadata::default();
                if let Some(p) = reader.header().color.bayer_pattern() {
                    meta.set("BAYERPAT", astrot_core::CardValue::Str(p.to_string()), "");
                    meta.set("ROWORDER", astrot_core::CardValue::Str("BOTTOM-UP".into()), "");
                }
                if let Some(date) = ser_date(reader.header(), i) {
                    meta.set("DATE-OBS", astrot_core::CardValue::Str(date), "");
                }
                Ok(meta)
            }
        }
    }

    /// the engine `seq_check_basic_data`: open the first image to learn size, layers and type.
    pub fn check_basic_data(&mut self) -> Result<()> {
        // a first file cut short does not hide the others; when none opens, its error is the one told
        let mut opened = (0..self.imgparam.len()).filter(|&i| self.image_path(i).is_some()).map(|i| Frame::open_sequence(self, i));
        let first = opened
            .next()
            .map(|first| first.or_else(|error| opened.find_map(Result::ok).ok_or(error)))
            .ok_or_else(|| Error::format("sequence", format!("no image of sequence {} found in {}", self.name, self.dir.display())))?;
        let f = first?;
        self.rx = f.width();
        self.ry = f.height();
        self.bitpix = frames::plan_bitpix(f.format());
        let layers = f.channels() as i32;
        if self.nb_layers != layers {
            self.nb_layers = layers;
            let n = self.number.max(0) as usize;
            self.regparam.resize(layers as usize, None);
            self.stats.resize(layers as usize, vec![None; n]);
        }
        Ok(())
    }

    /// Data representation the engine uses for this sequence (needs [`Sequence::check_basic_data`]).
    pub fn lane(&self) -> Lane {
        match self.bitpix {
            8 | 16 | 20 => Lane::U16,
            _ => Lane::F32,
        }
    }

    /// Store freshly computed statistics of image `i` (all layers).
    pub fn set_stats(&mut self, i: usize, stats: &[SeqStats]) {
        let n = self.number.max(0) as usize;
        if self.stats.len() < stats.len() {
            self.stats.resize(stats.len(), vec![None; n]);
        }
        for (l, s) in stats.iter().enumerate() {
            if let Some(slot) = self.stats.get_mut(l).and_then(|v| v.get_mut(i)) {
                *slot = Some(*s);
            }
        }
    }
}

#[cfg(test)]
mod fitseq_tests {
    use super::*;
    use astrot_core::{Card, CardValue, SampleFormat};
    use astrot_fits::FitsSequenceWriter;

    #[test]
    fn compressed_frames_are_a_sequence_from_any_folder() {
        let dir = std::env::temp_dir().join(format!("astrot-seq-fz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("work")).expect("temporary directory");
        let image = Image::from_planar(40, 30, 1, (0..1200).map(|i| i as f32 / 1200.0).collect()).expect("image");
        let plan = astrot_fits::CompressPlan::default();
        for i in 1..=3 {
            let path = dir.join(format!("bkg_{i:05}.fit.fz"));
            astrot_fits::tilecomp::write_zimage_image(&path, &image, SampleFormat::U16, &plan).expect("compressed frame");
        }
        // found without its `.seq`, then written by a tool, then with a flag that does not tell
        assert_eq!(load_sequence(&dir, "bkg_", ".fit").expect("scanned").number, 3);
        let mut seq = create_one_regular_seq(&dir, "bkg_", ".fit.fz").expect("written").expect("three frames");
        assert!(seq.fz && load_sequence(&dir, "bkg_", ".fit").expect("read back").fz);
        seq.fz = false;
        seq.write().expect("rewritten");
        assert_eq!(load_sequence(&dir.join("work"), "../bkg_", ".fit").expect("by its path").rx, 40);
        assert!(load_sequence(&dir, "../none_", ".fit").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fitseq_sequence_reads_each_frame_from_its_image_hdu() {
        let dir = std::env::temp_dir().join(format!("astrot-seq-fitseq-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temporary directory");
        let path = dir.join("cube.fit");
        let first = Image::from_planar(3, 2, 1, vec![0.0, 0.1, 0.2, 0.3, 0.4, 0.5]).expect("first image");
        let mut second = Image::from_planar(3, 2, 1, vec![0.9, 0.8, 0.7, 0.6, 0.5, 0.4]).expect("second image");
        second.meta.cards.push(Card::new("FILTER", CardValue::Str("R".into()), ""));
        let mut writer = FitsSequenceWriter::create(&path, &first, SampleFormat::F32).expect("writer");
        writer.append(&second).expect("second frame");
        writer.finish().expect("finish");

        let mut seq = Sequence::new_regular(&dir, "cube", 0, 2, 0);
        seq.seq_type = SeqType::FitSeq;
        assert_eq!(seq.image_path(0), Some(path.clone()));
        assert_eq!(seq.image_path(1), Some(path.clone()));
        assert!(seq.image_path(2).is_none());
        // without its `.seq`, by its name or by the one of the file
        for name in ["cube", "cube.fit"] {
            let found = load_sequence(&dir, name, ".fit").expect("the sequence is recognized");
            assert_eq!((found.seq_type, found.number, found.rx, found.ry), (SeqType::FitSeq, 2, 3, 2));
            std::fs::remove_file(dir.join("cube.seq")).expect("the metadata file was written");
        }
        seq.check_basic_data().expect("sequence metadata");
        assert_eq!((seq.rx, seq.ry, seq.nb_layers), (3, 2, 1));

        let loaded = seq.load_image(1).expect("second HDU image");
        assert_eq!(loaded.data(), second.data());
        assert_eq!(loaded.meta.get_str("FILTER"), Some("R"));
        let mut frame = Frame::open_sequence(&seq, 1).expect("stream second HDU");
        assert_eq!(frame.read_rows_f32(0, 0, 2).expect("read rows"), second.data());
        assert_eq!(frame.reader().expect("FITS-backed frame").value("FILTER").and_then(|v| v.as_str()), Some("R"));
        std::fs::remove_dir_all(dir).expect("cleanup");
    }
}
