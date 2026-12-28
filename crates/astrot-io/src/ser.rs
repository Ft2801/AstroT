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

use astrot_core::{Error, Image, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Length of the SER header (`SER_HEADER_LEN`).
pub const SER_HEADER_LEN: usize = 178;
/// Ticks between 0001-01-01 and 1970-01-01 (`SER_TIME_1970`).
pub const SER_TIME_1970: u64 = 621_355_968_000_000_000;
/// Byte length of the "LUCAM-RECORDER" file id.
const FILE_ID: &[u8; 14] = b"LUCAM-RECORDER";

/// `ser_color`: the colour id of the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SerColor {
    Mono,
    BayerRggb,
    BayerGrbg,
    BayerGbrg,
    BayerBggr,
    Rgb,
    Bgr,
}

impl SerColor {
    /// The integer written in the header.
    pub fn id(self) -> i32 {
        match self {
            SerColor::Mono => 0,
            SerColor::BayerRggb => 8,
            SerColor::BayerGrbg => 9,
            SerColor::BayerGbrg => 10,
            SerColor::BayerBggr => 11,
            SerColor::Rgb => 100,
            SerColor::Bgr => 101,
        }
    }

    /// Planes stored per pixel.
    pub fn planes(self) -> usize {
        match self {
            SerColor::Rgb | SerColor::Bgr => 3,
            _ => 1,
        }
    }

    /// The Bayer pattern of the header, if the file is a CFA one.
    pub fn bayer_pattern(self) -> Option<&'static str> {
        match self {
            SerColor::BayerRggb => Some("RGGB"),
            SerColor::BayerGrbg => Some("GRBG"),
            SerColor::BayerGbrg => Some("GBRG"),
            SerColor::BayerBggr => Some("BGGR"),
            _ => None,
        }
    }

    fn from_bayer(pattern: &str) -> Option<SerColor> {
        match pattern.trim().to_ascii_uppercase().as_str() {
            "RGGB" => Some(SerColor::BayerRggb),
            "GRBG" => Some(SerColor::BayerGrbg),
            "GBRG" => Some(SerColor::BayerGbrg),
            "BGGR" => Some(SerColor::BayerBggr),
            _ => None,
        }
    }
}

/// Bits per sample of the frames: SER stores 8 or 16 bit samples only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SerDepth {
    U8,
    U16,
}

impl SerDepth {
    /// The `PixelDepthInBits` header value.
    pub fn bits(self) -> i32 {
        match self {
            SerDepth::U8 => 8,
            SerDepth::U16 => 16,
        }
    }

    fn bytes(self) -> usize {
        match self {
            SerDepth::U8 => 1,
            SerDepth::U16 => 2,
        }
    }
}

/// the engine `flip_bayer_pattern` for a top-down image: the vertical flip swaps the first two rows
/// of the pattern, so RGGB becomes GBRG and BGGR becomes GRBG.
fn flip_bayer_pattern(pattern: &str) -> String {
    match pattern.trim().to_ascii_uppercase().as_str() {
        "RGGB" => "GBRG".into(),
        "GBRG" => "RGGB".into(),
        "BGGR" => "GRBG".into(),
        "GRBG" => "BGGR".into(),
        other => other.to_ascii_uppercase(),
    }
}

/// the engine `date_time_to_ser_timestamp`: 100 ns ticks, with `DATE-OBS` read as UTC.
///
/// The accepted forms are the FITS ones: `YYYY-MM-DDTHH:MM:SS[.sss]`, with a space instead of
/// the `T`, an optional trailing `Z`, and dates without a time. Anything else returns `None` and
/// the frame records no timestamp, as a frame without `DATE-OBS` does.
pub fn date_obs_to_ser_timestamp(date_obs: &str) -> Option<u64> {
    let s = date_obs.trim().trim_end_matches('Z');
    let (date, time) = match s.split_once(['T', 't']) {
        Some((d, t)) => (d, t),
        None => match s.split_once(' ') {
            Some((d, t)) => (d, t),
            None => (s, ""),
        },
    };
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.trim().parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut hms = time.split(':');
    let hour: i64 = hms.next().filter(|v| !v.is_empty()).unwrap_or("0").parse().ok()?;
    let minute: i64 = hms.next().unwrap_or("0").parse().ok()?;
    let (second, frac) = match hms.next() {
        Some(v) => match v.split_once('.') {
            Some((a, b)) => (a, b),
            None => (v, "0"),
        },
        None => ("0", "0"),
    };
    let second: i64 = second.parse().ok()?;
    if !(0..=59).contains(&minute) || !(0..=59).contains(&second) || !(0..=23).contains(&hour) {
        return None;
    }
    // Days from 0001-01-01, in the proleptic Gregorian calendar (Howard Hinnant's days_from_civil
    // rebased on year 1): the SER epoch is 0001-01-01T00:00:00.
    let y = year - 1;
    let era_days = y * 365 + y / 4 - y / 100 + y / 400;
    const MONTH_START: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let mut days = era_days + MONTH_START[(month - 1) as usize] + day - 1;
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    if leap && month > 2 {
        days += 1;
    }
    if days < 0 {
        return None;
    }
    let fraction = if frac == "0" {
        0
    } else {
        // Hundred-nanosecond ticks of the fractional second, truncated to 7 digits like the engine's
        // microsecond field times ten.
        let digits: String = frac.chars().take(7).collect();
        let scale = 10u64.pow(7 - digits.len() as u32);
        digits.parse::<u64>().ok()? * scale
    };
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second;
    Some(seconds as u64 * 10_000_000 + fraction)
}

/// `ser_timestamp_to_date_time` / `ser_read_frame_date` / `date_time_to_FITS_date`: the FITS
/// date of a SER timestamp (100 ns ticks since 0001-01-01), as the engine writes it.
///
/// The computation mirrors glib: an integer number of unix seconds from the ticks above the
/// 1970 epoch, then `g_date_time_add_seconds(dt, (gdouble) us / 10000000.0)`, whose span is
/// `(double)us / 1e7 * 1e6` truncated to an integer number of microseconds. `None` when glib
/// would return NULL: a timestamp before 1970 or past 9999-12-31.
pub fn ser_timestamp_to_fits_date(timestamp: u64) -> Option<String> {
    let t1970 = timestamp.wrapping_sub(SER_TIME_1970);
    let secs = (t1970 / 10_000_000) as i64;
    let us = (t1970 % 10_000_000) as u32;
    // g_date_time_add_seconds: `seconds * USEC_PER_SECOND` in double, cast to GTimeSpan.
    let span = (f64::from(us) / 10_000_000.0 * 1_000_000.0) as i64;
    let instant = i128::from(secs) * 1_000_000 + i128::from(span) + 719_163i128 * 86_400 * 1_000_000;
    // g_date_time_from_instant: `instant < 0 || instant > 1e18` returns NULL; the day count must
    // fall in [1, 3652059] (0001-01-01 .. 9999-12-31).
    if !(0..=1_000_000_000_000_000_000i128).contains(&instant) {
        return None;
    }
    let day_us = 86_400i128 * 1_000_000;
    let days = instant / day_us;
    if !(1..=3_652_059).contains(&days) {
        return None;
    }
    let usec = (instant % day_us) as i64;
    let (y, m, d) = astrot_core::time::civil_from_days((days - 719_163) as i64);
    let sod = usec / 1_000_000;
    let micro = usec % 1_000_000;
    let base = format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", sod / 3600, (sod / 60) % 60, sod % 60);
    Some(if micro != 0 { format!("{base}.{micro:06}") } else { base })
}

/// Metadata of the frames, as the header records it.
#[derive(Debug, Clone, Default)]
struct FrameInfo {
    width: usize,
    height: usize,
    color: Option<SerColor>,
    depth: Option<SerDepth>,
}

impl FrameInfo {
    /// The properties the engine compares before adding a frame to an open SER.
    fn compatible(&self, other: &FrameInfo) -> bool {
        self.width == other.width && self.height == other.height && self.color == other.color && self.depth == other.depth
    }
}

/// Writer for one SER file.
///
/// Frames are appended in order; the header is rewritten when the file is closed, once the frame
/// count is known, and the timestamps are appended after the last frame.
#[derive(Debug)]
pub struct SerWriter {
    path: PathBuf,
    file: File,
    /// The frames go to a file beside `path`, which takes its place once it is complete: a run that
    /// fails leaves the previous film as it was, and a `path` that is another name of the original
    /// film never empties it.
    staged: astrot_core::atomic::StagedFile,
    info: FrameInfo,
    planes: usize,
    frames: u32,
    /// One entry per frame written; `None` when the frame had no `DATE-OBS`.
    timestamps: Vec<Option<u64>>,
    observer: [u8; 40],
    instrument: [u8; 40],
    telescope: [u8; 40],
    date: u64,
}

fn fixed40(meta: &astrot_core::Metadata, key: &str) -> [u8; 40] {
    let mut out = [0u8; 40];
    if let Some(v) = meta.get_str(key) {
        let bytes = v.trim_end_matches('\0').as_bytes();
        let n = bytes.len().min(40);
        out[..n].copy_from_slice(&bytes[..n]);
    }
    out
}

impl SerWriter {
    /// Create an empty SER file (the engine `ser_create_file` with `overwrite`).
    ///
    /// The header is written straight away with zero geometry and zero frames, exactly as the engine
    /// does, and rewritten by [`SerWriter::finish`].
    pub fn create(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let staged = astrot_core::atomic::StagedFile::new(&path)?;
        let file = staged.create()?;
        let mut writer = SerWriter {
            path,
            file,
            staged,
            info: FrameInfo::default(),
            planes: 0,
            frames: 0,
            timestamps: Vec::new(),
            observer: [0; 40],
            instrument: [0; 40],
            telescope: [0; 40],
            date: 0,
        };
        writer.write_header(&mut Vec::new())?;
        Ok(writer)
    }

    /// The path this writer writes to.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Frames written so far.
    pub fn frame_count(&self) -> u32 {
        self.frames
    }

    /// Append one frame; the first one fixes geometry, colour id and sample depth.
    ///
    /// `depth` is taken from the source sample format: a 16-bit source is written as 16-bit
    /// samples of `round(value * 65535)`, an 8-bit source as bytes of `round(value * 255)`. A
    /// second frame whose geometry, colour id or depth differs is refused with the engine's
    /// "Cannot add an image with different properties to an existing sequence."
    pub fn append(&mut self, img: &Image, depth: SerDepth, messages: &mut Vec<String>) -> Result<()> {
        // the engine flips Bayer patterns of images declared top-down, and always stores frames
        // top-down: an image whose row 0 is already the top needs no reversal.
        // `cfa_is_top_down` (#2034): the row order as the debayering reads it, the
        // header's, else the default of the settings (top-down)
        let top_down = matches!(img.meta.row_order, astrot_core::RowOrder::TopDown | astrot_core::RowOrder::Unspecified);
        let flip_rows = !img.meta.display_top_down;
        let color = if img.channels() >= 3 {
            SerColor::Rgb
        } else {
            match img.meta.get_str("BAYERPAT").and_then(SerColor::from_bayer) {
                Some(pat) => {
                    // on an odd number of rows the last one starts like the first
                    let name = if top_down && img.height().is_multiple_of(2) {
                        flip_bayer_pattern(pat.bayer_pattern().unwrap_or(""))
                    } else {
                        pat.bayer_pattern().unwrap_or("").to_string()
                    };
                    SerColor::from_bayer(&name).unwrap_or(pat)
                }
                None => SerColor::Mono,
            }
        };
        let info = FrameInfo { width: img.width(), height: img.height(), color: Some(color), depth: Some(depth) };
        if self.planes == 0 {
            self.info = info.clone();
            self.planes = color.planes();
            self.observer = fixed40(&img.meta, "OBSERVER");
            self.instrument = fixed40(&img.meta, "INSTRUME");
            self.telescope = fixed40(&img.meta, "TELESCOP");
            self.date = img.meta.get_str("DATE-OBS").and_then(date_obs_to_ser_timestamp).unwrap_or(0);
        } else if !self.info.compatible(&info) {
            return Err(Error::param("SER", "Cannot add an image with different properties to an existing sequence."));
        }
        let (w, h, planes) = (info.width, info.height, self.planes);
        let bpp = depth.bytes();
        let row_bytes = w * planes * bpp;
        let mut bytes = vec![0u8; h * row_bytes];
        // the engine flips the frame to top-down before storing it (`fits_flip_top_to_bottom`).
        if w > 0 && h > 0 {
            if img.channels() >= 3 {
                crate::parx::chunks_exact_mut_enum(&mut bytes, row_bytes, |out_y, row| {
                    let y = if flip_rows { h - 1 - out_y } else { out_y };
                    for x in 0..w {
                        for plane in 0..planes {
                            let v = img.plane(plane).map(|p| p[y * w + x]).unwrap_or(0.0);
                            let dst = (x * planes + plane) * bpp;
                            write_sample(&mut row[dst..dst + bpp], v, depth);
                        }
                    }
                });
            } else {
                let plane = img.plane(0).ok_or_else(|| Error::param("SER", "image has no data"))?;
                crate::parx::chunks_exact_mut_enum(&mut bytes, row_bytes, |out_y, row| {
                    let y = if flip_rows { h - 1 - out_y } else { out_y };
                    for x in 0..w {
                        let dst = x * bpp;
                        write_sample(&mut row[dst..dst + bpp], plane[y * w + x], depth);
                    }
                });
            }
        }
        let offset = SER_HEADER_LEN as u64 + (w * h * planes * depth.bytes()) as u64 * u64::from(self.frames);
        self.file.seek(SeekFrom::Start(offset)).map_err(|e| Error::io(&self.path, e))?;
        self.file.write_all(&bytes).map_err(|e| Error::io(&self.path, e))?;
        self.frames = self.frames.saturating_add(1);
        self.timestamps.push(img.meta.get_str("DATE-OBS").and_then(date_obs_to_ser_timestamp));
        if self.frames == 1 {
            messages.push(format!("setting SER image size as {w}x{h}"));
        }
        Ok(())
    }

    /// True when at least one frame carried `DATE-OBS`.
    pub fn has_timestamps(&self) -> bool {
        self.timestamps.iter().any(Option::is_some)
    }

    /// Write the header and the timestamp trailer, then close. Returns the number of frames.
    pub fn finish(mut self, messages: &mut Vec<String>) -> Result<u32> {
        if self.frames == 0 {
            return Err(Error::param("SER", "The SER sequence is being created with no image in it."));
        }
        self.write_header(messages)?;
        if self.has_timestamps() {
            let frame_bytes = (self.info.width * self.info.height * self.planes * self.info.depth.map(SerDepth::bytes).unwrap_or(2)) as u64;
            let offset = SER_HEADER_LEN as u64 + frame_bytes * u64::from(self.frames);
            self.file.seek(SeekFrom::Start(offset)).map_err(|e| Error::io(&self.path, e))?;
            let mut trailer = Vec::with_capacity(8 * self.timestamps.len());
            for ts in &self.timestamps {
                trailer.extend_from_slice(&ts.unwrap_or(0).to_le_bytes());
            }
            self.file.write_all(&trailer).map_err(|e| Error::io(&self.path, e))?;
        }
        self.file.flush().map_err(|e| Error::io(&self.path, e))?;
        drop(self.file);
        self.staged.publish_quick()?;
        Ok(self.frames)
    }

    fn write_header(&mut self, messages: &mut Vec<String>) -> Result<()> {
        let mut h = [0u8; SER_HEADER_LEN];
        h[..14].copy_from_slice(FILE_ID);
        h[14..18].copy_from_slice(&0i32.to_le_bytes());
        h[18..22].copy_from_slice(&self.info.color.unwrap_or(SerColor::Mono).id().to_le_bytes());
        h[22..26].copy_from_slice(&0i32.to_le_bytes()); // little endian, in the inverted convention SER v2 uses
        h[26..30].copy_from_slice(&(self.info.width as i32).to_le_bytes());
        h[30..34].copy_from_slice(&(self.info.height as i32).to_le_bytes());
        h[34..38].copy_from_slice(&self.info.depth.unwrap_or(SerDepth::U16).bits().to_le_bytes());
        h[38..42].copy_from_slice(&self.frames.to_le_bytes());
        h[42..82].copy_from_slice(&self.observer);
        h[82..122].copy_from_slice(&self.instrument);
        h[122..162].copy_from_slice(&self.telescope);
        h[162..170].copy_from_slice(&self.date.to_le_bytes());
        h[170..178].copy_from_slice(&0u64.to_le_bytes());
        self.file.seek(SeekFrom::Start(0)).map_err(|e| Error::io(&self.path, e))?;
        self.file.write_all(&h).map_err(|e| Error::io(&self.path, e))?;
        let _ = messages;
        Ok(())
    }
}

fn write_sample(dst: &mut [u8], v: f32, depth: SerDepth) {
    match depth {
        SerDepth::U8 => dst[0] = quantize(v, 255.0) as u8,
        SerDepth::U16 => dst.copy_from_slice(&(quantize(v, 65535.0) as u16).to_le_bytes()),
    }
}

fn quantize(v: f32, max: f64) -> u32 {
    if v.is_nan() {
        return 0;
    }
    (f64::from(v) * max).round().clamp(0.0, max) as u32
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use astrot_core::{RowOrder, SampleFormat};

    fn gray(w: usize, h: usize, seed: u16) -> Image {
        let mut img = Image::new(w, h, 1).unwrap();
        for (i, v) in img.data_mut().iter_mut().enumerate() {
            *v = f32::from(seed.wrapping_add(i as u16)) / 65535.0;
        }
        img.meta.source_format = Some(SampleFormat::U16);
        img
    }

    #[test]
    fn a_film_that_is_another_name_of_the_original_never_changes_it() {
        let dir = tmp("link").parent().unwrap().to_path_buf();
        let (original, linked) = (dir.join("original.ser"), dir.join("linked.ser"));
        std::fs::write(&original, b"the film of the user").unwrap();
        std::fs::hard_link(&original, &linked).unwrap();
        // interrupted after one frame, then complete
        let mut w = SerWriter::create(&linked).unwrap();
        w.append(&gray(4, 4, 1), SerDepth::U16, &mut Vec::new()).unwrap();
        drop(w);
        assert_eq!(read(&linked), b"the film of the user");
        let mut w = SerWriter::create(&linked).unwrap();
        w.append(&gray(4, 4, 1), SerDepth::U16, &mut Vec::new()).unwrap();
        w.finish(&mut Vec::new()).unwrap();
        assert_eq!(read(&original), b"the film of the user");
        assert!(read(&linked).starts_with(FILE_ID));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn read(path: &Path) -> Vec<u8> {
        std::fs::read(path).unwrap()
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_ser_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("out.ser")
    }

    #[test]
    fn mono_frames_are_stored_top_down_with_the_reference_header() {
        let path = tmp("mono");
        let mut w = SerWriter::create(&path).unwrap();
        let mut messages = Vec::new();
        w.append(&gray(4, 3, 100), SerDepth::U16, &mut messages).unwrap();
        w.append(&gray(4, 3, 900), SerDepth::U16, &mut messages).unwrap();
        assert_eq!(w.finish(&mut messages).unwrap(), 2);
        let b = read(&path);
        assert_eq!(b.len(), SER_HEADER_LEN + 2 * 4 * 3 * 2);
        assert_eq!(&b[..14], b"LUCAM-RECORDER");
        assert_eq!(i32::from_le_bytes(b[14..18].try_into().unwrap()), 0);
        assert_eq!(i32::from_le_bytes(b[18..22].try_into().unwrap()), 0);
        assert_eq!(i32::from_le_bytes(b[22..26].try_into().unwrap()), 0);
        assert_eq!(i32::from_le_bytes(b[26..30].try_into().unwrap()), 4);
        assert_eq!(i32::from_le_bytes(b[30..34].try_into().unwrap()), 3);
        assert_eq!(i32::from_le_bytes(b[34..38].try_into().unwrap()), 16);
        assert_eq!(u32::from_le_bytes(b[38..42].try_into().unwrap()), 2);
        assert_eq!(&b[42..178], &[0u8; 136]);
        // Rows are reversed: the first stored row is the last row of the image.
        let first = u16::from_le_bytes(b[178..180].try_into().unwrap());
        assert_eq!(first, 100 + 8);
        assert_eq!(messages, vec!["setting SER image size as 4x3".to_string()]);
    }

    #[test]
    fn eight_bit_frames_and_bayer_patterns_follow_the_reference_header() {
        let path = tmp("bayer");
        let mut img = gray(4, 4, 10);
        img.meta.set("BAYERPAT", astrot_core::CardValue::Str("RGGB".into()), "");
        img.meta.row_order = RowOrder::BottomUp;
        let mut w = SerWriter::create(&path).unwrap();
        let mut messages = Vec::new();
        w.append(&img, SerDepth::U8, &mut messages).unwrap();
        w.finish(&mut messages).unwrap();
        let b = read(&path);
        assert_eq!(i32::from_le_bytes(b[18..22].try_into().unwrap()), 8);
        assert_eq!(i32::from_le_bytes(b[34..38].try_into().unwrap()), 8);
        assert_eq!(b.len(), SER_HEADER_LEN + 16);
        // A top-down source has its pattern flipped before writing, as the engine does.
        let mut top = gray(4, 4, 10);
        top.meta.set("BAYERPAT", astrot_core::CardValue::Str("RGGB".into()), "");
        top.meta.row_order = RowOrder::TopDown;
        let path = tmp("bayer_td");
        let mut w = SerWriter::create(&path).unwrap();
        w.append(&top, SerDepth::U16, &mut messages).unwrap();
        w.finish(&mut messages).unwrap();
        assert_eq!(i32::from_le_bytes(read(&path)[18..22].try_into().unwrap()), 10);
        // An unspecified source order uses the default top-down CFA convention too.
        let mut unspecified = gray(4, 4, 10);
        unspecified.meta.set("BAYERPAT", astrot_core::CardValue::Str("RGGB".into()), "");
        let path = tmp("bayer_unspecified");
        let mut w = SerWriter::create(&path).unwrap();
        w.append(&unspecified, SerDepth::U8, &mut messages).unwrap();
        w.finish(&mut messages).unwrap();
        assert_eq!(i32::from_le_bytes(read(&path)[18..22].try_into().unwrap()), 10);
    }

    #[test]
    fn rgb_frames_are_interleaved_per_pixel() {
        let path = tmp("rgb");
        let mut img = Image::new(3, 2, 3).unwrap();
        for c in 0..3 {
            if let Some(p) = img.plane_mut(c) {
                for (i, v) in p.iter_mut().enumerate() {
                    *v = (c as f32 + i as f32 / 10.0) / 10.0;
                }
            }
        }
        let mut w = SerWriter::create(&path).unwrap();
        let mut messages = Vec::new();
        w.append(&img, SerDepth::U16, &mut messages).unwrap();
        w.finish(&mut messages).unwrap();
        let b = read(&path);
        assert_eq!(i32::from_le_bytes(b[18..22].try_into().unwrap()), 100);
        assert_eq!(b.len(), SER_HEADER_LEN + 3 * 2 * 3 * 2);
        let s = |i: usize| u16::from_le_bytes(b[SER_HEADER_LEN + 2 * i..SER_HEADER_LEN + 2 * i + 2].try_into().unwrap());
        // First stored row is the second image row: pixel (row 1, x 0), planes R, G, B, then the
        // next pixel; values are round(v * 65535) of (channel + i / 10) / 10 with i = 3 and 4.
        assert_eq!(s(0), 1966);
        assert_eq!(s(1), 8520);
        assert_eq!(s(2), 15073);
        assert_eq!(s(3), 2621);
    }

    #[test]
    fn timestamps_are_written_as_a_trailer_and_header_copies_metadata() {
        let path = tmp("meta");
        let mut img = gray(2, 2, 0);
        for (k, v) in [
            ("DATE-OBS", "2024-05-01T22:10:30.250"),
            ("INSTRUME", "ZWO ASI2600MM Pro"),
            ("OBSERVER", "Fabio"),
            ("TELESCOP", "Newton 200/1000"),
        ] {
            img.meta.set(k, astrot_core::CardValue::Str(v.into()), "");
        }
        let mut w = SerWriter::create(&path).unwrap();
        let mut messages = Vec::new();
        w.append(&img, SerDepth::U16, &mut messages).unwrap();
        assert!(w.has_timestamps());
        w.finish(&mut messages).unwrap();
        let b = read(&path);
        assert_eq!(u64::from_le_bytes(b[162..170].try_into().unwrap()), 638_501_982_302_500_000);
        assert_eq!(u64::from_le_bytes(b[170..178].try_into().unwrap()), 0);
        assert_eq!(&b[82..102], b"ZWO ASI2600MM Pro\0\0\0");
        assert_eq!(&b[42..47], b"Fabio");
        assert_eq!(&b[122..137], b"Newton 200/1000");
        assert_eq!(b.len(), SER_HEADER_LEN + 2 * 2 * 2 + 8);
        assert_eq!(u64::from_le_bytes(b[b.len() - 8..].try_into().unwrap()), 638_501_982_302_500_000);
    }

    #[test]
    fn date_parsing_matches_the_reference_formats() {
        assert_eq!(date_obs_to_ser_timestamp("2024-05-01T22:10:30"), Some(638_501_982_300_000_000));
        assert_eq!(date_obs_to_ser_timestamp("2024-05-01 22:10:30.25"), Some(638_501_982_302_500_000));
        assert_eq!(date_obs_to_ser_timestamp("2024-05-01T22:10:30Z"), Some(638_501_982_300_000_000));
        assert_eq!(date_obs_to_ser_timestamp("2024-05-01"), Some(638_501_184_000_000_000));
        assert_eq!(date_obs_to_ser_timestamp("not a date"), None);
        assert_eq!(date_obs_to_ser_timestamp("2024-13-01T00:00:00"), None);
    }

    #[test]
    fn a_frame_with_other_properties_is_refused_and_an_empty_file_is_removed() {
        let path = tmp("refuse");
        let mut w = SerWriter::create(&path).unwrap();
        let mut messages = Vec::new();
        w.append(&gray(4, 3, 0), SerDepth::U16, &mut messages).unwrap();
        let err = w.append(&gray(5, 3, 0), SerDepth::U16, &mut messages).unwrap_err().to_string();
        assert!(err.contains("Cannot add an image with different properties to an existing sequence."), "{err}");
        let err = w.append(&gray(4, 3, 0), SerDepth::U8, &mut messages).unwrap_err().to_string();
        assert!(err.contains("different properties"));
        let path = tmp("empty");
        let w = SerWriter::create(&path).unwrap();
        let mut messages = Vec::new();
        assert!(w.finish(&mut messages).is_err());
        assert!(!path.exists());
    }

    /// A capture as the programs write it: a LuID, a Bayer colour id and the depth at their places.
    #[test]
    fn reads_the_header_of_a_camera_capture() {
        let dir = std::env::temp_dir().join(format!("astrot_ser_cam_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cam.ser");
        let mut h = vec![0u8; 178];
        h[..14].copy_from_slice(b"LUCAM-RECORDER");
        for (off, v) in [(14, 4660i32), (18, 8), (22, 0), (26, 4), (30, 2), (34, 8), (38, 2)] {
            h[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        h[42..50].copy_from_slice(b"Observer");
        h[82..90].copy_from_slice(b"ASI224MC");
        h[122..131].copy_from_slice(b"Telescope");
        h.extend_from_slice(&[10u8; 16]);
        std::fs::write(&path, &h).unwrap();
        let r = SerReader::open(&path).unwrap();
        let head = r.header();
        assert_eq!((head.width, head.height, head.frame_count), (4, 2, 2));
        assert_eq!(head.color, SerColor::BayerRggb);
        assert_eq!(head.depth, SerDepth::U8);
        assert_eq!((head.observer.as_str(), head.instrument.as_str(), head.telescope.as_str()), ("Observer", "ASI224MC", "Telescope"));
        assert_eq!(r.frame_span(1), (178 + 8, 8));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A capture whose header flags big-endian samples (byte order 1) is read most significant
    /// byte first by every path of the reader, not only by the whole-frame one.
    #[test]
    fn big_endian_samples_are_read_most_significant_byte_first() {
        let dir = std::env::temp_dir().join(format!("astrot_ser_be_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("be.ser");
        let mut h = vec![0u8; 178];
        h[..14].copy_from_slice(b"LUCAM-RECORDER");
        for (off, v) in [(14, 4660i32), (18, 0), (22, 1), (26, 2), (30, 1), (34, 16), (38, 1)] {
            h[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        // Frame stored top down: the only row of the image. Samples 0x0102, 0x0304.
        h.extend_from_slice(&[0x01, 0x02, 0x03, 0x04]);
        std::fs::write(&path, &h).unwrap();
        let mut r = SerReader::open(&path).unwrap();
        assert!(r.header().big_endian);
        assert_eq!(r.read_rows_u16(0, 0, 0, 1).unwrap(), vec![0x0102, 0x0304]);
        let full = r.frame_planes(0).unwrap();
        assert_eq!(full.len(), 2);
        assert!((full[0] - 258.0 / 65535.0).abs() < 1e-9 && (full[1] - 772.0 / 65535.0).abs() < 1e-9, "{full:?}");
        let rows = r.read_rows_f32(0, 0, 0, 1).unwrap();
        assert_eq!(rows, full);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// An eight bit capture keeps its bytes in the WORD lane of the reader: 0 to 255, the scale
    /// the consumers apply themselves, not a value stretched towards 65535.
    #[test]
    fn eight_bit_samples_keep_their_plain_value_in_the_word_lane() {
        let dir = std::env::temp_dir().join(format!("astrot_ser_u8_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("u8.ser");
        let mut h = vec![0u8; 178];
        h[..14].copy_from_slice(b"LUCAM-RECORDER");
        for (off, v) in [(14, 4660i32), (18, 0), (22, 0), (26, 3), (30, 1), (34, 8), (38, 1)] {
            h[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        h.extend_from_slice(&[0, 128, 255]);
        std::fs::write(&path, &h).unwrap();
        let mut r = SerReader::open(&path).unwrap();
        assert_eq!(r.read_rows_u16(0, 0, 0, 1).unwrap(), vec![0, 128, 255]);
        let full = r.frame_planes(0).unwrap();
        assert!((full[1] - 128.0 / 255.0).abs() < 1e-6, "{full:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn quantization_rounds_and_clamps_like_the_conversion() {
        let mut img = Image::new(4, 1, 1).unwrap();
        img.data_mut().copy_from_slice(&[0.0, 1.0 / 65535.0, 1.6 / 65535.0, 2.0]);
        let path = tmp("quant");
        let mut w = SerWriter::create(&path).unwrap();
        let mut messages = Vec::new();
        w.append(&img, SerDepth::U16, &mut messages).unwrap();
        w.finish(&mut messages).unwrap();
        let b = read(&path);
        let v: Vec<u16> = (0..4).map(|i| u16::from_le_bytes(b[178 + 2 * i..180 + 2 * i].try_into().unwrap())).collect();
        assert_eq!(v, vec![0, 1, 2, 65535]);
    }
}

// =========================================================================== SER reading (the engine `ser_open_file` / `ser_read_frame`)

/// Parsed LUCAM header of an open SER file.
#[derive(Debug, Clone)]
pub struct SerHeader {
    /// Frame width in pixels.
    pub width: usize,
    /// Frame height in pixels.
    pub height: usize,
    /// Colour id of the header.
    pub color: SerColor,
    /// Sample depth of the frames.
    pub depth: SerDepth,
    /// Number of frames as written in the header (the trailer timestamps reduce the apparent
    /// size of the pixel area when present; `SerReader` trusts the header count, as the engine does).
    pub frame_count: u32,
    /// Bits per sample the header declares: words can hold 10, 12 or 14 bit samples.
    pub bits: i32,
    /// The words are stored most significant byte first.
    pub big_endian: bool,
    /// The Observer field, '\\0'-terminated and zero-padded to 40 bytes.
    pub observer: String,
    /// The Instrument field.
    pub instrument: String,
    /// The Telescope field.
    pub telescope: String,
    /// One timestamp per frame when the trailer is present (`ser_has_timestamps`).
    pub timestamps: Vec<u64>,
    /// What was repaired while reading the header: a capture that stopped before writing its
    /// frame count, or a file cut short of the frames the header names.
    pub warnings: Vec<String>,
}

impl SerHeader {
    /// The frame rate the engine derives from the timestamp trailer (`ser_open_file`): the
    /// difference between the first and the last timestamp, in tenths of a millisecond, gives
    /// `(frame_count - 1) * 10000 / diff`. -1 when there are no timestamps or they are all equal.
    pub fn fps(&self) -> f64 {
        if self.timestamps.is_empty() {
            return -1.0;
        }
        let (mut min, mut max) = (u64::MAX, 0u64);
        for &ts in &self.timestamps {
            min = min.min(ts);
            max = max.max(ts);
        }
        let diff_ts = (max - min) as f64 / 1000.0;
        if diff_ts > 0.0 { (self.frame_count as f64 - 1.0) * 10000.0 / diff_ts } else { -1.0 }
    }
}

/// Reader for one SER file (the engine `io/ser.c` reading side: `ser_open_file`,
/// `ser_read_frame`).
///
/// The pixel layout is the exact mirror of the writer: frames are stored top down, 16-bit
/// frames as words in the byte order the header declares and 8-bit frames as bytes, interleaved
/// for the RGB ids.
#[derive(Debug)]
pub struct SerReader {
    path: PathBuf,
    file: File,
    header: SerHeader,
    /// File offset of the pixel data (SER_HEADER_LEN) cached for frame seeks.
    data_offset: u64,
    /// Bytes per frame.
    frame_bytes: u64,
}

fn read_le_i32(b: &[u8], off: usize) -> i32 {
    i32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn nul_string(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).trim().to_string()
}

impl SerReader {
    /// Open and parse a SER file (the engine `ser_open_file`).
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let mut file = File::open(&path).map_err(|e| Error::io(&path, e))?;
        let mut hdr = [0u8; SER_HEADER_LEN];
        if file.read_exact(&mut hdr).is_err() {
            return Err(Error::param(
                "SER",
                format!("{}: reading header failed, the file is shorter than the {SER_HEADER_LEN} bytes of a SER header", path.display()),
            ));
        }
        if &hdr[..FILE_ID.len()] != FILE_ID {
            return Err(Error::param("SER", format!("{}: not a SER file (bad file id)", path.display())));
        }
        // Header of the format: LuID at 14, colour at 18, byte order at 22 (0 is little endian in
        // the convention the capture programs follow), then width, height, depth and frames.
        let big_endian = read_le_i32(&hdr, 22) != 0;
        let width = read_le_i32(&hdr, 26) as usize;
        let height = read_le_i32(&hdr, 30) as usize;
        let bits = read_le_i32(&hdr, 34);
        let declared = read_le_i32(&hdr, 38).max(0) as u32;
        let color = match read_le_i32(&hdr, 18) {
            0 => SerColor::Mono,
            8 => SerColor::BayerRggb,
            9 => SerColor::BayerGrbg,
            10 => SerColor::BayerGbrg,
            11 => SerColor::BayerBggr,
            100 => SerColor::Rgb,
            101 => SerColor::Bgr,
            other => return Err(Error::unsupported("SER", format!("colour id {other}"))),
        };
        let depth = match bits {
            1..=8 => SerDepth::U8,
            9..=16 => SerDepth::U16,
            other => return Err(Error::param("SER", format!("{}: unsupported pixel depth {other} bits", path.display()))),
        };
        if width == 0 || height == 0 {
            return Err(Error::param("SER", format!("{}: empty SER frame geometry", path.display())));
        }
        let planes = color.planes() as u64;
        let bytes = depth.bytes() as u64;
        let frame_bytes = width as u64 * height as u64 * planes * bytes;
        let data_offset = SER_HEADER_LEN as u64;
        let size = file.metadata().map_err(|e| Error::io(&path, e))?.len();
        // `ser_recompute_frame_count`: a capture program that stopped before writing the count
        // leaves 0, the frames the file holds are counted instead. A file cut short of the
        // frames its header names keeps the complete ones (the reference fails on each frame
        // past the end).
        let whole = (size.saturating_sub(data_offset) / frame_bytes.max(1)).min(u64::from(u32::MAX)) as u32;
        let mut warnings = Vec::new();
        let frame_count = if declared == 0 {
            if whole > 0 {
                warnings.push(format!("Trying to fix broken SER file... {whole} frame(s) found in {}", path.display()));
            }
            whole
        } else if declared > whole {
            warnings.push(format!(
                "The SER file {} is truncated: its header names {declared} frame(s), it holds {whole} complete frame(s); the others are skipped.",
                path.display()
            ));
            whole
        } else {
            declared
        };
        let trailer_offset = data_offset + frame_bytes * frame_count as u64;
        // Timestamp trailer (the engine reads it when present: one u64 per frame).
        let mut timestamps = Vec::new();
        if size >= trailer_offset + frame_count as u64 * 8 {
            file.seek(SeekFrom::Start(trailer_offset)).map_err(|e| Error::io(&path, e))?;
            for _ in 0..frame_count {
                let mut tb = [0u8; 8];
                file.read_exact(&mut tb).map_err(|e| Error::io(&path, e))?;
                timestamps.push(u64::from_le_bytes(tb));
            }
        }
        let header = SerHeader {
            width,
            height,
            color,
            depth,
            frame_count,
            bits,
            big_endian,
            observer: nul_string(&hdr[42..82]),
            instrument: nul_string(&hdr[82..122]),
            telescope: nul_string(&hdr[122..162]),
            timestamps,
            warnings,
        };
        let _ = trailer_offset;
        Ok(SerReader { path, file, header, data_offset, frame_bytes })
    }

    /// The parsed header.
    pub fn header(&self) -> &SerHeader {
        &self.header
    }

    /// The path this reader reads from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Bytes of one frame from the file, in file order (top down, plane-interleaved for RGB).
    fn read_frame_raw(&mut self, index: usize) -> Result<Vec<u8>> {
        if index >= self.header.frame_count as usize {
            return Err(Error::param("SER", format!("frame {index} exceeds the {} frames of the file", self.header.frame_count)));
        }
        let off = self.data_offset + self.frame_bytes * index as u64;
        self.file.seek(SeekFrom::Start(off)).map_err(|e| Error::io(&self.path, e))?;
        let mut buf = vec![0u8; self.frame_bytes as usize];
        self.file.read_exact(&mut buf).map_err(|e| Error::io(&self.path, e))?;
        Ok(buf)
    }

    /// Where the samples of frame `index` lie in the file: offset and length in bytes, for callers
    /// that read many frames from many threads.
    pub fn frame_span(&self, index: usize) -> (u64, usize) {
        (self.data_offset + self.frame_bytes * index as u64, self.frame_bytes as usize)
    }

    /// Read the whole frame `index` as normalized float planes (planar, FITS data order with
    /// row 0 at the bottom), mirroring the writer's normalization and row flip.
    pub fn frame_planes(&mut self, index: usize) -> Result<Vec<f32>> {
        let (w, h) = (self.header.width, self.header.height);
        let planes = self.header.color.planes();
        let big = self.header.big_endian;
        let raw = self.read_frame_raw(index)?;
        let mut out = vec![0f32; w * h * planes];
        if w > 0 && h > 0 {
            let depth = self.header.depth;
            for p in 0..planes {
                crate::parx::chunks_exact_mut_enum(&mut out[p * w * h..(p + 1) * w * h], w, |y, row| {
                    let fy = h - 1 - y;
                    match depth {
                        SerDepth::U8 => {
                            for (x, slot) in row.iter_mut().enumerate() {
                                *slot = raw[(fy * w + x) * planes + p] as f32 * (1.0 / 255.0);
                            }
                        }
                        SerDepth::U16 => {
                            for (x, slot) in row.iter_mut().enumerate() {
                                let o = ((fy * w + x) * planes + p) * 2;
                                let word = [raw[o], raw[o + 1]];
                                let v = if big { u16::from_be_bytes(word) } else { u16::from_le_bytes(word) } as f32;
                                *slot = v * (1.0 / 65535.0);
                            }
                        }
                    }
                });
            }
        }
        Ok(out)
    }

    /// Read the rows `y0 .. y0 + h` (FITS data order) of channel `plane` as normalised floats;
    /// the building block of sequence frame access.
    pub fn read_rows_f32(&mut self, index: usize, plane: usize, y0: usize, h: usize) -> Result<Vec<f32>> {
        let (w, fh) = (self.header.width, self.header.height);
        let planes = self.header.color.planes();
        if plane >= planes || y0 + h > fh {
            return Err(Error::param("SER", format!("row range {y0}..{} or plane {plane} out of bounds", y0 + h)));
        }
        let raw = self.read_frame_raw(index)?;
        let mut out = vec![0f32; w * h];
        if w > 0 && h > 0 {
            let depth = self.header.depth;
            crate::parx::chunks_exact_mut_enum(&mut out, w, |dy, row| {
                let fy = fh - 1 - (y0 + dy);
                match depth {
                    SerDepth::U8 => {
                        for (x, slot) in row.iter_mut().enumerate() {
                            *slot = raw[(fy * w + x) * planes + plane] as f32 * (1.0 / 255.0);
                        }
                    }
                    SerDepth::U16 => {
                        let big = self.header.big_endian;
                        for (x, slot) in row.iter_mut().enumerate() {
                            let o = ((fy * w + x) * planes + plane) * 2;
                            let word = [raw[o], raw[o + 1]];
                            let v = if big { u16::from_be_bytes(word) } else { u16::from_le_bytes(word) };
                            *slot = v as f32 * (1.0 / 65535.0);
                        }
                    }
                }
            });
        }
        Ok(out)
    }

    /// Raw u16 values of the rows (the engine `WORD` domain): 16-bit as stored, 8-bit as its
    /// plain value 0 to 255, the same as the `WORD` lane of an 8-bit FITS frame and the engine
    /// `ser_manage_endianess_and_depth`, which casts the bytes to `WORD` without scaling.
    pub fn read_rows_u16(&mut self, index: usize, plane: usize, y0: usize, h: usize) -> Result<Vec<u16>> {
        let (w, fh) = (self.header.width, self.header.height);
        let planes = self.header.color.planes();
        if plane >= planes || y0 + h > fh {
            return Err(Error::param("SER", format!("row range {y0}..{} or plane {plane} out of bounds", y0 + h)));
        }
        let raw = self.read_frame_raw(index)?;
        let mut out = vec![0u16; w * h];
        if w > 0 && h > 0 {
            let depth = self.header.depth;
            crate::parx::chunks_exact_mut_enum(&mut out, w, |dy, row| {
                let fy = fh - 1 - (y0 + dy);
                match depth {
                    SerDepth::U8 => {
                        for (x, slot) in row.iter_mut().enumerate() {
                            // An eight bit sample is kept as its plain value, exactly as the WORD
                            // lane of an eight bit FITS frame and as `ser_manage_endianess_and_depth`
                            // does: the range stays 0 to 255 and the callers scale it themselves.
                            *slot = u16::from(raw[(fy * w + x) * planes + plane]);
                        }
                    }
                    SerDepth::U16 => {
                        let big = self.header.big_endian;
                        for (x, slot) in row.iter_mut().enumerate() {
                            let o = ((fy * w + x) * planes + plane) * 2;
                            let word = [raw[o], raw[o + 1]];
                            *slot = if big { u16::from_be_bytes(word) } else { u16::from_le_bytes(word) };
                        }
                    }
                }
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod timestamp_tests {
    use super::*;

    /// The FITS dates glib's `g_date_time_new_from_unix_utc` + `g_date_time_add_seconds` +
    /// `date_time_to_FITS_date` produce for the same ticks (compiled with glib 2.74 and run as
    /// the oracle of the C engine); a timestamp before 1970 or past 9999 makes glib fail.
    #[test]
    fn ser_timestamps_become_the_fits_dates_of_the_engine() {
        let cases: &[(u64, Option<&str>)] = &[
            (638_501_982_300_000_000, Some("2024-05-01T22:10:30")),
            (638_501_982_302_500_000, Some("2024-05-01T22:10:30.250000")),
            // 2490 ticks: glib's span is (double) 2.49e-4 * 1e6 = 248.99999999999997 -> 248 us.
            (638_501_982_302_490_000, Some("2024-05-01T22:10:30.249000")),
            (SER_TIME_1970, Some("1970-01-01T00:00:00")),
            // 2490 ticks past the epoch: again glib's truncated span gives 248 us, not 249.
            (SER_TIME_1970 + 2_490, Some("1970-01-01T00:00:00.000248")),
            (SER_TIME_1970 + 24_900, Some("1970-01-01T00:00:00.002490")),
            (SER_TIME_1970 + 100_000_000, Some("1970-01-01T00:00:10")),
            (SER_TIME_1970 + 123_456_789, Some("1970-01-01T00:00:12.345678")),
            (639_000_000_000_000_000, Some("2025-11-29T08:00:00")),
            (0, None),
            (SER_TIME_1970 - 1, None),
            (u64::MAX, None),
        ];
        for &(ts, want) in cases {
            assert_eq!(ser_timestamp_to_fits_date(ts).as_deref(), want, "timestamp {ts}");
        }
    }

    /// `ser_open_file`: fps from the trailer, `-1` without timestamps or with equal ones.
    #[test]
    fn fps_comes_from_the_timestamp_trailer() {
        let header = |timestamps: Vec<u64>, frames: u32| SerHeader {
            width: 4,
            height: 4,
            color: SerColor::Mono,
            depth: SerDepth::U16,
            frame_count: frames,
            bits: 16,
            big_endian: false,
            observer: String::new(),
            instrument: String::new(),
            telescope: String::new(),
            timestamps,
            warnings: Vec::new(),
        };
        assert_eq!(header(Vec::new(), 3).fps(), -1.0);
        assert_eq!(header(vec![5, 5, 5], 3).fps(), -1.0);
        // Ten frames one second apart: 1 s = 10^7 ticks, so `diff_ts` = 9e7 / 1000 = 90000
        // (units of 100 us) and fps = (10 - 1) * 10000 / 90000 = 1.
        let ts: Vec<u64> = (0..10).map(|i| 10_000_000 * i).collect();
        let fps = header(ts, 10).fps();
        assert!((fps - 1.0).abs() < 1e-9, "{fps}");
    }
}
