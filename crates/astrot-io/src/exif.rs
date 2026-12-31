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

//! The shooting data of a RAW file built on TIFF (CR2, NEF, ARW, DNG, PEF, ORF, RW2 and the
//! others): exposure, aperture, ISO, focal length and the date of the shot, written to the
//! header as `readraw_in_cfa` of the reference writes them from LibRaw.

use astrot_core::{CardValue, Image, Metadata, Result};

const EXPOSURE_TIME: u16 = 0x829a;
const F_NUMBER: u16 = 0x829d;
const EXIF_IFD: u16 = 0x8769;
const ISO_SPEED: u16 = 0x8827;
const DATE_TIME_ORIGINAL: u16 = 0x9003;
const FOCAL_LENGTH: u16 = 0x920a;
const DATE_TIME: u16 = 0x0132;
const ORIENTATION: u16 = 0x0112;

/// A TIFF stream in its byte order.
struct Tiff<'a> {
    bytes: &'a [u8],
    little: bool,
}

impl Tiff<'_> {
    fn u16_at(&self, at: usize) -> Option<u16> {
        let b = self.bytes.get(at..at + 2)?;
        Some(if self.little { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    }

    fn u32_at(&self, at: usize) -> Option<u32> {
        let b = self.bytes.get(at..at + 4)?;
        let a = [b[0], b[1], b[2], b[3]];
        Some(if self.little { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) })
    }

    /// The entries of the directory at `offset`: tag, type, count and the offset of the value
    /// (the entry itself when the value fits in four bytes).
    fn entries(&self, offset: usize) -> Vec<(u16, u16, u32, usize)> {
        let Some(n) = self.u16_at(offset) else { return Vec::new() };
        (0..usize::from(n))
            .filter_map(|i| {
                let at = offset + 2 + 12 * i;
                let (tag, kind, count) = (self.u16_at(at)?, self.u16_at(at + 2)?, self.u32_at(at + 4)?);
                let size = match kind {
                    1 | 2 | 6 | 7 => 1,
                    3 | 8 => 2,
                    4 | 9 | 11 => 4,
                    5 | 10 | 12 => 8,
                    _ => return None,
                } * count as usize;
                let value = if size <= 4 { at + 8 } else { self.u32_at(at + 8)? as usize };
                Some((tag, kind, count, value))
            })
            .collect()
    }

    /// LibRaw `getreal`: the value of an entry as a number, whatever its type.
    fn real(&self, kind: u16, at: usize) -> Option<f64> {
        match kind {
            3 => self.u16_at(at).map(f64::from),
            4 => self.u32_at(at).map(f64::from),
            8 => self.u16_at(at).map(|v| f64::from(v as i16)),
            9 => self.u32_at(at).map(|v| f64::from(v as i32)),
            5 | 10 => {
                let (num, den) = (self.u32_at(at)?, self.u32_at(at + 4)?);
                if den == 0 {
                    return None;
                }
                Some(if kind == 5 { f64::from(num) / f64::from(den) } else { f64::from(num as i32) / f64::from(den as i32) })
            }
            _ => None,
        }
    }

    fn text(&self, at: usize, count: u32) -> Option<String> {
        let b = self.bytes.get(at..at + count as usize)?;
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        Some(String::from_utf8_lossy(&b[..end]).trim().to_string())
    }
}

/// The EXIF block of a JPEG: the TIFF stream of its APP1 segment.
pub(crate) fn of_jpeg(data: &[u8]) -> Option<&[u8]> {
    let mut at = 2;
    while let Some(&[0xFF, marker, hi, lo]) = data.get(at..at + 4) {
        let end = at + 2 + usize::from(u16::from_be_bytes([hi, lo]));
        if marker == 0xE1
            && let Some(block) = data.get(at + 4..end).and_then(|b| b.strip_prefix(b"Exif\0\0"))
        {
            return Some(block);
        }
        if marker == 0xDA {
            return None;
        }
        at = end;
    }
    None
}

/// How the camera was held (tag 274): 1 upright, 3 upside down, 6 and 8 on its sides, the even
/// values below 5 and the odd ones above it mirrored.
pub(crate) fn orientation(bytes: &[u8]) -> Option<u16> {
    let little = match bytes.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let tiff = Tiff { bytes, little };
    let first = tiff.u32_at(4)? as usize;
    tiff.entries(first).iter().find(|(tag, ..)| *tag == ORIENTATION).and_then(|&(_, _, _, at)| tiff.u16_at(at))
}

/// [`orientation`] of a JPEG or TIFF file, 1 for the others.
pub(crate) fn orientation_of(path: &std::path::Path, format: crate::FileFormat) -> u16 {
    let found = match format {
        crate::FileFormat::Jpeg => std::fs::read(path).ok().and_then(|data| orientation(of_jpeg(&data)?)),
        crate::FileFormat::Tiff => std::fs::File::open(path).ok().and_then(|f| {
            let mut dec = tiff::decoder::Decoder::new(std::io::BufReader::new(f)).ok()?;
            dec.get_tag_u32(tiff::tags::Tag::Orientation).ok().and_then(|v| u16::try_from(v).ok())
        }),
        _ => None,
    };
    found.filter(|v| (1..=8).contains(v)).unwrap_or(1)
}

/// The picture, held from its bottom row, turned upright for an [`orientation`] from 2 to 8.
pub(crate) fn upright(img: &Image, turn: u16) -> Result<Image> {
    let (w, h) = (img.width(), img.height());
    let (nw, nh) = if turn > 4 { (h, w) } else { (w, h) };
    let mut data = vec![0f32; img.data().len()];
    for (plane, out) in img.data().chunks_exact(w * h).zip(data.chunks_exact_mut(w * h)) {
        crate::parx::chunks_exact_mut_enum(out, nw, |row, line| {
            let y = nh - 1 - row;
            for (x, v) in line.iter_mut().enumerate() {
                // the pixel of the file, from its top row, that shows at (x, y)
                let (sx, sy) = match turn {
                    2 => (w - 1 - x, y),
                    3 => (w - 1 - x, h - 1 - y),
                    4 => (x, h - 1 - y),
                    5 => (y, x),
                    6 => (y, h - 1 - x),
                    7 => (w - 1 - y, h - 1 - x),
                    _ => (w - 1 - y, x),
                };
                *v = plane[(h - 1 - sy) * w + sx];
            }
        });
    }
    img.with_data(nw, nh, img.channels(), data)
}

/// The shooting data found in the TIFF directories of the file.
#[derive(Debug, Default, PartialEq)]
struct Shot {
    exposure: Option<f32>,
    aperture: Option<f32>,
    iso: Option<f32>,
    focal: Option<f32>,
    date: Option<String>,
}

fn read_shot(bytes: &[u8]) -> Option<Shot> {
    let little = match bytes.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let tiff = Tiff { bytes, little };
    let mut shot = Shot::default();
    let mut exif = None;
    let mut ifd = tiff.u32_at(4)? as usize;
    let mut seen = Vec::new();
    // Every directory of the chain, then the EXIF directory the first one points to.
    while ifd != 0 && ifd < bytes.len() && !seen.contains(&ifd) && seen.len() < 16 {
        seen.push(ifd);
        let entries = tiff.entries(ifd);
        for &(tag, _, count, at) in &entries {
            match tag {
                EXIF_IFD if exif.is_none() => exif = tiff.u32_at(at).map(|v| v as usize),
                DATE_TIME if shot.date.is_none() => shot.date = tiff.text(at, count),
                _ => {}
            }
        }
        let next = ifd + 2 + 12 * entries.len();
        ifd = tiff.u32_at(next).unwrap_or(0) as usize;
    }
    if let Some(exif) = exif {
        read_exif(&tiff, exif, &mut shot);
    }
    Some(shot)
}

/// The values of an EXIF directory.
fn read_exif(tiff: &Tiff, offset: usize, shot: &mut Shot) {
    for (tag, kind, count, at) in tiff.entries(offset) {
        let real = || tiff.real(kind, at).filter(|v| v.is_finite()).map(|v| v as f32);
        match tag {
            EXPOSURE_TIME => shot.exposure = real(),
            F_NUMBER => shot.aperture = real(),
            ISO_SPEED => shot.iso = real(),
            FOCAL_LENGTH => shot.focal = real(),
            DATE_TIME_ORIGINAL => shot.date = tiff.text(at, count).or(shot.date.take()),
            _ => {}
        }
    }
}

/// The shooting data of a CR3: the EXIF directory is the first one of the TIFF stream in its box
/// `CMT2`, which is near the beginning of the file.
fn read_cr3(bytes: &[u8]) -> Option<Shot> {
    let start = bytes.get(..bytes.len().min(1 << 16))?;
    let at = start.windows(6).position(|w| w == b"CMT2II" || w == b"CMT2MM")?;
    let tiff = Tiff { bytes: &bytes[at + 4..], little: bytes[at + 4] == b'I' };
    let mut shot = Shot::default();
    read_exif(&tiff, tiff.u32_at(4)? as usize, &mut shot);
    Some(shot)
}

/// LibRaw `get_timestamp` then the engine `g_date_time_new_from_unix_utc`: the date of the camera
/// is local time, turned into the instant of the shot and written in UTC.
fn date_obs(exif: &str) -> Option<String> {
    use chrono::TimeZone;
    let naive = chrono::NaiveDateTime::parse_from_str(exif.trim(), "%Y:%m:%d %H:%M:%S").ok()?;
    let local = chrono::Local.from_local_datetime(&naive).earliest()?;
    Some(local.with_timezone(&chrono::Utc).format("%Y-%m-%dT%H:%M:%S").to_string())
}

/// Write the shooting data of the RAW file to the header: `DATE-OBS`, `EXPTIME`, `APERTURE`,
/// `ISOSPEED` and `FOCALLEN`, each only when the file carries a positive value.
pub(crate) fn shooting_cards(bytes: &[u8], meta: &mut Metadata) {
    // a RAF file keeps them in the JPEG it carries, whose place is written at byte 84
    let raf = || {
        let at = bytes.starts_with(b"FUJIFILM").then(|| bytes.get(84..88))??;
        of_jpeg(bytes.get(u32::from_be_bytes([at[0], at[1], at[2], at[3]]) as usize..)?)
    };
    let block = if bytes.starts_with(&[0xFF, 0xD8]) { of_jpeg(bytes) } else { raf() };
    let found = if bytes.get(4..12) == Some(b"ftypcrx ") { read_cr3(bytes) } else { read_shot(block.unwrap_or(bytes)) };
    let Some(shot) = found else { return };
    if let Some(date) = shot.date.as_deref().and_then(date_obs) {
        meta.set("DATE-OBS", CardValue::Str(date), "YYYY-MM-DDThh:mm:ss observation start, UT");
    }
    let positive = |v: Option<f32>| v.filter(|v| *v > 0.0).map(f64::from);
    if let Some(v) = positive(shot.exposure) {
        meta.set("EXPTIME", CardValue::Real(v), "[s] Exposure time duration");
    }
    if let Some(v) = positive(shot.aperture) {
        meta.set("APERTURE", CardValue::Real(v), "Aperture of the instrument");
    }
    if let Some(v) = positive(shot.iso) {
        meta.set("ISOSPEED", CardValue::Real(v), "ISO camera setting");
    }
    if let Some(v) = positive(shot.focal) {
        meta.set("FOCALLEN", CardValue::Real(v), "[mm] Focal length");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A little-endian TIFF with IFD0 pointing to an EXIF directory of five entries.
    fn sample() -> Vec<u8> {
        let mut b = b"II*\0".to_vec();
        b.extend(8u32.to_le_bytes());
        // IFD0 at 8: one entry (the EXIF pointer), next IFD 0.
        b.extend(1u16.to_le_bytes());
        b.extend(EXIF_IFD.to_le_bytes());
        b.extend(4u16.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b.extend(26u32.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        // EXIF IFD at 26: five entries, values after it at 26 + 2 + 60 + 4 = 92.
        let entries: [(u16, u16, u32, u32); 5] = [
            (EXPOSURE_TIME, 5, 1, 92),
            (F_NUMBER, 5, 1, 100),
            (ISO_SPEED, 3, 1, 1600),
            (DATE_TIME_ORIGINAL, 2, 20, 108),
            (FOCAL_LENGTH, 5, 1, 128),
        ];
        b.extend(5u16.to_le_bytes());
        for (tag, kind, count, value) in entries {
            b.extend(tag.to_le_bytes());
            b.extend(kind.to_le_bytes());
            b.extend(count.to_le_bytes());
            b.extend(value.to_le_bytes());
        }
        b.extend(0u32.to_le_bytes());
        for (num, den) in [(612u32, 10u32), (2, 1)] {
            b.extend(num.to_le_bytes());
            b.extend(den.to_le_bytes());
        }
        b.extend(b"2015:06:20 00:18:33\0");
        b.extend(100u32.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b
    }

    #[test]
    fn the_shooting_data_of_the_exif_directory_is_read() {
        let shot = read_shot(&sample()).unwrap();
        assert_eq!(shot.exposure, Some(61.2));
        assert_eq!(shot.aperture, Some(2.0));
        assert_eq!(shot.iso, Some(1600.0));
        assert_eq!(shot.focal, Some(100.0));
        assert_eq!(shot.date.as_deref(), Some("2015:06:20 00:18:33"));
        let mut meta = Metadata::default();
        shooting_cards(&sample(), &mut meta);
        // The single precision value of LibRaw, as the reference writes it.
        assert_eq!(meta.get_f64("EXPTIME"), Some(f64::from(61.2f32)));
        assert_eq!(meta.get_f64("ISOSPEED"), Some(1600.0));
        assert!(meta.get_str("DATE-OBS").is_some_and(|d| d.len() == 19 && d.contains('T')));
    }

    /// A JPEG, and a RAF file that carries one, give the data of their EXIF block.
    #[test]
    fn the_shooting_data_of_an_embedded_jpeg_is_read() {
        let exif = sample();
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        jpeg.extend(((exif.len() + 8) as u16).to_be_bytes());
        jpeg.extend(b"Exif\0\0");
        jpeg.extend(&exif);
        let mut raf = b"FUJIFILM".to_vec();
        raf.resize(84, 0);
        raf.extend(100u32.to_be_bytes());
        raf.resize(100, 0);
        raf.extend(&jpeg);
        for bytes in [jpeg, raf] {
            let mut meta = Metadata::default();
            shooting_cards(&bytes, &mut meta);
            assert_eq!(meta.get_f64("ISOSPEED"), Some(1600.0));
        }
    }

    /// A CR3 keeps the EXIF directory as the first one of the TIFF stream in its box.
    #[test]
    fn the_shooting_data_of_a_cr3_is_read() {
        let mut exif = sample();
        exif[4..8].copy_from_slice(&26u32.to_le_bytes());
        let mut cr3 = b"\0\0\0\x18ftypcrx \0\0\0\x01crx isom".to_vec();
        cr3.extend(((exif.len() + 8) as u32).to_be_bytes());
        cr3.extend(b"CMT2");
        cr3.extend(&exif);
        let mut meta = Metadata::default();
        shooting_cards(&cr3, &mut meta);
        assert_eq!(meta.get_f64("EXPTIME"), Some(f64::from(61.2f32)));
        assert_eq!(meta.get_f64("ISOSPEED"), Some(1600.0));
        assert!(meta.get_str("DATE-OBS").is_some());
    }

    #[test]
    fn a_file_that_is_not_a_tiff_has_no_shooting_data() {
        let mut meta = Metadata::default();
        shooting_cards(b"not a tiff", &mut meta);
        assert!(meta.get_str("DATE-OBS").is_none());
    }
}
