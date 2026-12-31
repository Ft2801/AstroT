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

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use astrot_core::{Card, CardValue, Error, Metadata, Result, RowOrder, SampleFormat};

use crate::source::{Opened, Source};
use crate::tilecomp::Tiles;
use crate::{BLOCK, CARD, bytes_per_sample, card, is_sequence_image_hdu, is_structural, parse_card, source_format};

/// An open FITS file positioned on its first image HDU.
#[derive(Debug)]
pub struct FitsImageReader {
    file: File,
    path: PathBuf,
    cards: Vec<Card>,
    bitpix: i64,
    width: usize,
    height: usize,
    channels: usize,
    data_offset: u64,
    bzero: f64,
    bscale: f64,
    /// The tiles of a compressed image (`ZIMAGE`), decoded as their rows are asked for.
    tiles: Option<Packed>,
}

/// The compressed image of a reader.
#[derive(Debug)]
struct Packed {
    tiles: Tiles,
    /// For each channel the last row of tiles decoded and its number, while rows of it are left:
    /// a stack asks for a few rows at a time.
    kept: Vec<Option<(usize, Vec<f32>)>>,
}

impl Packed {
    fn rows(&mut self, src: &mut dyn Source, channel: usize, y0: usize, h: usize, (bscale, bzero): (f64, f64)) -> Result<Vec<f32>> {
        let (w, height, _) = self.tiles.dims();
        let (band, end) = (self.tiles.band(), y0 + h);
        let mut out = Vec::with_capacity(h * w);
        let mut y = y0;
        while y < end {
            let ty = y / band;
            if let Some((_, rows)) = self.kept[channel].as_ref().filter(|k| k.0 == ty) {
                let to = end.min(((ty + 1) * band).min(height));
                out.extend_from_slice(&rows[(y - ty * band) * w..(to - ty * band) * w]);
                y = to;
                continue;
            }
            // several rows of tiles at once, as long as they stay small
            let most = (CHUNK_SAMPLES * 16 / (w * band).max(1)).max(1);
            let last = end.div_ceil(band).min(ty + most);
            let mut rows = self.tiles.rows(src, channel, ty..last)?;
            if bscale != 1.0 || bzero != 0.0 {
                crate::parx::each_mut(&mut rows[..], |v| *v = (*v as f64 * bscale + bzero) as f32);
            }
            let whole = (last * band).min(height);
            let to = end.min(whole);
            out.extend_from_slice(&rows[(y - ty * band) * w..(to - ty * band) * w]);
            self.kept[channel] = (to < whole).then(|| (last - 1, rows.split_off(((last - 1 - ty) * band) * w)));
            y = to;
        }
        Ok(out)
    }
}

fn read_header(file: &mut File, path: &Path, start: u64) -> Result<(Vec<Card>, u64)> {
    let mut cards = Vec::new();
    let mut pos = start;
    let mut block = vec![0u8; BLOCK];
    loop {
        file.seek(SeekFrom::Start(pos)).map_err(|e| Error::io(path, e))?;
        file.read_exact(&mut block).map_err(|_| Error::format("FITS", "truncated header (no END card)"))?;
        pos += BLOCK as u64;
        for raw in block.as_chunks::<CARD>().0 {
            let text: String = raw.iter().map(|&b| if b.is_ascii() { b as char } else { '?' }).collect();
            if text.starts_with("END") && text[3..].trim().is_empty() {
                return Ok((cards, pos));
            }
            if let Some(c) = parse_card(&text) {
                card::push_with_continue(&mut cards, c);
            }
        }
        if cards.len() > 100_000 {
            return Err(Error::format("FITS", "header too long"));
        }
    }
}

/// The raw 80-character header records (END excluded) of the HDU [`FitsImageReader::open`]
/// would read: the primary HDU or the first image extension holding a 2-D or 3-D image.
/// Used where the engine hands cfitsio's own card text to the user (`seqheader`).
pub fn image_header_records(path: impl AsRef<Path>) -> Result<Vec<String>> {
    image_header_records_at(path, 0)
}

/// [`image_header_records`] of the `index`th image of the file.
pub fn image_header_records_at(path: impl AsRef<Path>, index: usize) -> Result<Vec<String>> {
    let mut before = index;
    let path = path.as_ref();
    let mut file = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut src = Opened::new(&mut file, path)?;
    let mut start = 0usize;
    while start + BLOCK <= src.size() {
        let mut records = Vec::new();
        let mut cards = Vec::new();
        let mut pos = start;
        let mut ended = false;
        while !ended {
            let block = src.get(pos, pos + BLOCK, "truncated header (no END card)")?;
            pos += BLOCK;
            for raw in block.as_chunks::<CARD>().0 {
                let text: String = raw.iter().map(|&b| if b.is_ascii() { b as char } else { '?' }).collect();
                if text.starts_with("END") && text[3..].trim().is_empty() {
                    ended = true;
                    break;
                }
                if let Some(c) = parse_card(&text) {
                    cards.push(c);
                }
                records.push(text);
            }
        }
        let get_int = |k: &str| cards.iter().find(|c| c.key == k).and_then(|c| c.value.as_i64());
        let bitpix = get_int("BITPIX").ok_or_else(|| Error::format("FITS", "missing BITPIX"))?;
        let naxis = get_int("NAXIS").ok_or_else(|| Error::format("FITS", "missing NAXIS"))?;
        if !(0..=999).contains(&naxis) {
            return Err(Error::format("FITS", format!("invalid NAXIS {naxis}")));
        }
        let mut naxes = Vec::with_capacity(naxis as usize);
        for i in 1..=naxis {
            let axis = get_int(&format!("NAXIS{i}")).ok_or_else(|| Error::format("FITS", format!("missing NAXIS{i}")))?;
            if axis < 0 {
                return Err(Error::format("FITS", format!("negative NAXIS{i}")));
            }
            naxes.push(axis as usize);
        }
        if is_sequence_image_hdu(&cards, &naxes) {
            if before == 0 {
                return Ok(records);
            }
            before -= 1;
        }
        let nelem = if naxes.is_empty() {
            0
        } else {
            naxes.iter().try_fold(1usize, |acc, &axis| acc.checked_mul(axis)).ok_or_else(|| Error::format("FITS", "data size overflow"))?
        };
        let pcount = get_int("PCOUNT").unwrap_or(0).max(0) as usize;
        let gcount = get_int("GCOUNT").unwrap_or(1).max(1) as usize;
        let bps = bytes_per_sample(bitpix)?;
        let data_bytes = nelem
            .checked_add(pcount)
            .and_then(|n| n.checked_mul(gcount))
            .and_then(|n| n.checked_mul(bps))
            .ok_or_else(|| Error::format("FITS", "data size overflow"))?;
        let padded = data_bytes.div_ceil(BLOCK).checked_mul(BLOCK).ok_or_else(|| Error::format("FITS", "data size overflow"))?;
        start = pos.checked_add(padded).ok_or_else(|| Error::format("FITS", "offset overflow"))?;
    }
    Err(Error::format("FITS", "no image HDU found"))
}

/// Width, height and channels of every image HDU of a file, from the headers alone.
pub fn image_sizes(path: impl AsRef<Path>) -> Result<Vec<[usize; 3]>> {
    let path = path.as_ref();
    let mut file = File::open(path).map_err(|e| Error::io(path, e))?;
    let file_len = file.metadata().map_err(|e| Error::io(path, e))?.len();
    let mut sizes = Vec::new();
    let mut start = 0u64;
    while start + BLOCK as u64 <= file_len {
        let (cards, data_offset) = read_header(&mut file, path, start)?;
        let number = |k: &str| cards.iter().find(|c| c.key == k).and_then(|c| c.value.as_i64());
        let axis = |k: String| usize::try_from(number(&k).unwrap_or(0)).unwrap_or(0);
        let naxes: Vec<usize> = (1..=number("NAXIS").unwrap_or(0).clamp(0, 999)).map(|i| axis(format!("NAXIS{i}"))).collect();
        if is_sequence_image_hdu(&cards, &naxes) {
            let z = if number("ZNAXIS").is_some() { "ZNAXIS" } else { "NAXIS" };
            sizes.push([axis(format!("{z}1")), axis(format!("{z}2")), axis(format!("{z}3")).max(1)]);
        }
        let samples = if naxes.is_empty() { Some(0) } else { naxes.iter().try_fold(1u64, |a, &n| a.checked_mul(n as u64)) };
        let bytes = samples
            .and_then(|n| n.checked_add(number("PCOUNT").unwrap_or(0).max(0) as u64))
            .and_then(|n| n.checked_mul(number("GCOUNT").unwrap_or(1).max(1) as u64))
            .and_then(|n| n.checked_mul(number("BITPIX").unwrap_or(8).unsigned_abs() / 8))
            .and_then(|n| n.div_ceil(BLOCK as u64).checked_mul(BLOCK as u64))
            .and_then(|n| n.checked_add(data_offset));
        start = bytes.ok_or_else(|| Error::format("FITS", "data size overflow"))?;
    }
    Ok(sizes)
}

/// Samples read at a time by the row readers.
const CHUNK_SAMPLES: usize = 1 << 18;

impl FitsImageReader {
    /// Open `path` and locate its first HDU holding a 2-D or 3-D image.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::open_image_index(path, 0)
    }

    /// Open the `image_index`th 2-D/3-D image HDU (zero-based, ignoring non-image HDUs).
    pub fn open_image_index(path: impl AsRef<Path>, image_index: usize) -> Result<Self> {
        let path = path.as_ref();
        let mut file = File::open(path).map_err(|e| Error::io(path, e))?;
        let file_len = file.metadata().map_err(|e| Error::io(path, e))?.len();
        let mut start = 0u64;
        let mut first = true;
        let mut found_images = 0usize;
        while start + BLOCK as u64 <= file_len {
            let (cards, data_offset) = read_header(&mut file, path, start)?;
            if first && cards.first().map(|c| c.key.as_str()) != Some("SIMPLE") {
                return Err(Error::format("FITS", "missing SIMPLE keyword"));
            }
            first = false;
            let get_int = |k: &str| cards.iter().find(|c| c.key == k).and_then(|c| c.value.as_i64());
            let bitpix = get_int("BITPIX").ok_or_else(|| Error::format("FITS", "missing BITPIX"))?;
            let naxis = get_int("NAXIS").ok_or_else(|| Error::format("FITS", "missing NAXIS"))?;
            if !(0..=999).contains(&naxis) {
                return Err(Error::format("FITS", format!("invalid NAXIS {naxis}")));
            }
            let mut naxes = Vec::with_capacity(naxis as usize);
            for i in 1..=naxis {
                let axis = get_int(&format!("NAXIS{i}")).ok_or_else(|| Error::format("FITS", format!("missing NAXIS{i}")))?;
                if axis < 0 {
                    return Err(Error::format("FITS", format!("negative NAXIS{i}")));
                }
                naxes.push(axis as usize);
            }
            let bps = bytes_per_sample(bitpix)?;
            let nelem = if naxes.is_empty() {
                0
            } else {
                naxes
                    .iter()
                    .try_fold(1usize, |acc, &axis| acc.checked_mul(axis))
                    .ok_or_else(|| Error::format("FITS", "data size overflow"))?
            };
            let pcount = get_int("PCOUNT").unwrap_or(0).max(0) as usize;
            let gcount = get_int("GCOUNT").unwrap_or(1).max(1) as usize;
            let data_bytes = nelem
                .checked_add(pcount)
                .and_then(|n| n.checked_mul(gcount))
                .and_then(|n| n.checked_mul(bps))
                .ok_or_else(|| Error::format("FITS", "data size overflow"))?;
            let is_image = is_sequence_image_hdu(&cards, &naxes);
            if is_image {
                if found_images == image_index {
                    let zimage = cards.iter().any(|c| c.key == "ZIMAGE" && c.value.as_bool() == Some(true));
                    if zimage {
                        let zbp = cards
                            .iter()
                            .find(|c| c.key == "ZBITPIX")
                            .and_then(|c| c.value.as_i64())
                            .ok_or_else(|| Error::format("FITS", "missing ZBITPIX"))?;
                        let g = |k: &str| cards.iter().find(|c| c.key == k).and_then(|c| c.value.as_i64()).unwrap_or(0).max(0) as usize;
                        let (zw, zh) = (g("ZNAXIS1"), g("ZNAXIS2"));
                        let zc = g("ZNAXIS3").max(1);
                        let znd = g("ZNAXIS");
                        if znd > 3 || (znd == 3 && zc > astrot_core::MAX_CHANNELS) {
                            return Err(Error::unsupported("read FITS", "compressed image with more than 3 axes"));
                        }
                        let hdu = crate::Hdu {
                            cards: cards.clone(),
                            bitpix,
                            naxes: naxes.clone(),
                            data_offset: data_offset as usize,
                            data_len: data_bytes,
                        };
                        let tiles = Tiles::open(&mut Opened::new(&mut file, path)?, &hdu)?;
                        let value = |k: &str| cards.iter().find(|c| c.key == k).and_then(|c| c.value.as_f64());
                        let (bzero, bscale) = (value("BZERO").unwrap_or(0.0), value("BSCALE").unwrap_or(1.0));
                        let cleaned: Vec<Card> = crate::zimage_cards(&cards);
                        return Ok(Self {
                            file,
                            path: path.to_path_buf(),
                            bitpix: zbp,
                            width: zw,
                            height: zh,
                            channels: tiles.dims().2,
                            data_offset,
                            bzero,
                            bscale,
                            cards: cleaned,
                            tiles: Some(Packed { kept: vec![None; tiles.dims().2], tiles }),
                        });
                    }
                    if naxes.iter().skip(3).any(|&n| n != 1) {
                        return Err(Error::unsupported("read FITS", "images with more than 3 axes"));
                    }
                    let data_bytes = u64::try_from(data_bytes).map_err(|_| Error::format("FITS", "data size overflow"))?;
                    let need = data_offset.checked_add(data_bytes).ok_or_else(|| Error::format("FITS", "data size overflow"))?;
                    if need > file_len {
                        return Err(Error::format("FITS", "truncated data unit"));
                    }
                    let value = |k: &str| cards.iter().find(|c| c.key == k).and_then(|c| c.value.as_f64());
                    let (bzero, bscale) = (value("BZERO").unwrap_or(0.0), value("BSCALE").unwrap_or(1.0));
                    return Ok(Self {
                        file,
                        path: path.to_path_buf(),
                        bitpix,
                        width: naxes[0],
                        height: naxes[1],
                        channels: naxes.get(2).copied().unwrap_or(1),
                        data_offset,
                        bzero,
                        bscale,
                        tiles: None,
                        cards,
                    });
                }
                found_images += 1;
            }
            let padded = data_bytes.div_ceil(BLOCK).checked_mul(BLOCK).ok_or_else(|| Error::format("FITS", "data size overflow"))?;
            let padded = u64::try_from(padded).map_err(|_| Error::format("FITS", "data size overflow"))?;
            start = data_offset.checked_add(padded).ok_or_else(|| Error::format("FITS", "offset overflow"))?;
        }
        if found_images == 0 {
            Err(Error::format("FITS", "no image HDU found"))
        } else {
            Err(Error::param("hdu", format!("image index {image_index} not found; file has {found_images} image HDU(s)")))
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn channels(&self) -> usize {
        self.channels
    }
    pub fn bitpix(&self) -> i64 {
        self.bitpix
    }
    /// Sample format of the file (unsigned 16-bit is recognised through `BZERO = 32768`).
    pub fn sample_format(&self) -> SampleFormat {
        source_format(self.bitpix, self.bzero)
    }
    /// All header cards of the image HDU, structural ones included.
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }
    /// Metadata as [`crate::read_image`] would produce it (structural cards removed).
    pub fn metadata(&self) -> Metadata {
        let mut meta = Metadata { source_format: Some(self.sample_format()), ..Metadata::default() };
        meta.cards = self.cards.iter().filter(|c| !is_structural(&c.key)).cloned().collect();
        meta.row_order = match meta.get_str("ROWORDER").map(|s| s.trim().to_ascii_uppercase()) {
            Some(s) if s == "TOP-DOWN" => RowOrder::TopDown,
            Some(s) if s == "BOTTOM-UP" => RowOrder::BottomUp,
            _ => RowOrder::Unspecified,
        };
        meta
    }
    /// First card value with this key.
    pub fn value(&self, key: &str) -> Option<&CardValue> {
        self.cards.iter().find(|c| c.key.eq_ignore_ascii_case(key)).map(|c| &c.value)
    }

    /// Physical values of rows `y0 .. y0 + h` (file order) of one channel.
    pub fn read_rows(&mut self, channel: usize, y0: usize, h: usize) -> Result<Vec<f32>> {
        if channel >= self.channels || y0 + h > self.height {
            return Err(Error::param(
                "rows",
                format!("rows {y0}+{h} of channel {channel} outside {}x{}x{}", self.width, self.height, self.channels),
            ));
        }
        if let Some(packed) = &mut self.tiles {
            let mut src = Opened::new(&mut self.file, &self.path)?;
            return packed.rows(&mut src, channel, y0, h, (self.bscale, self.bzero));
        }
        let bps = bytes_per_sample(self.bitpix)?;
        let first = (channel * self.height + y0) * self.width;
        let n = h * self.width;
        let mut from = self.data_offset + (first * bps) as u64;
        // The samples are read a slice at a time into one small buffer and decoded straight into
        // the result, without a second copy of the rows in their file encoding.
        let mut out = vec![0.0f32; n];
        let mut raw = vec![0u8; CHUNK_SAMPLES.min(n.max(1)) * bps];
        for part in out.chunks_mut(CHUNK_SAMPLES) {
            let buf = &mut raw[..part.len() * bps];
            astrot_core::disk::read_at(&mut self.file, &self.path, from, buf).map_err(|e| Error::io(&self.path, e))?;
            from += buf.len() as u64;
            crate::decode_samples(buf, part, self.bitpix, self.bscale, self.bzero)?;
        }
        Ok(out)
    }

    /// Rows `y0 .. y0 + h` of one channel of a 16-bit integer file as the engine `WORD` values,
    /// `None` for any other file. The values are the ones of the file (stored value plus `BZERO`);
    /// a signed file, without the offset, can hold negative ones, which a word brings to 0.
    pub fn read_rows_words(&mut self, channel: usize, y0: usize, h: usize) -> Result<Option<Vec<u16>>> {
        self.rows_of_words(channel, y0, h, |v| v.max(0) as u16)
    }

    /// The rows of a 16-bit integer file as `value * scale` floats, the negative ones of a signed
    /// file kept.
    pub fn read_rows_words_scaled(&mut self, channel: usize, y0: usize, h: usize, scale: f32) -> Result<Option<Vec<f32>>> {
        self.rows_of_words(channel, y0, h, |v| v as f32 * scale)
    }

    fn rows_of_words<T: Copy + Default>(&mut self, channel: usize, y0: usize, h: usize, map: impl Fn(i32) -> T) -> Result<Option<Vec<T>>> {
        if self.bitpix != 16 || self.bscale != 1.0 || !(self.bzero == 0.0 || self.bzero == 32768.0) || self.tiles.is_some() {
            return Ok(None);
        }
        if channel >= self.channels || y0 + h > self.height {
            return Err(Error::param(
                "rows",
                format!("rows {y0}+{h} of channel {channel} outside {}x{}x{}", self.width, self.height, self.channels),
            ));
        }
        let first = (channel * self.height + y0) * self.width;
        let n = h * self.width;
        let mut from = self.data_offset + (first * 2) as u64;
        let mut out = vec![T::default(); n];
        let zero = self.bzero as i32;
        let mut raw = vec![0u8; CHUNK_SAMPLES.min(n.max(1)) * 2];
        for part in out.chunks_mut(CHUNK_SAMPLES) {
            let buf = &mut raw[..part.len() * 2];
            astrot_core::disk::read_at(&mut self.file, &self.path, from, buf).map_err(|e| Error::io(&self.path, e))?;
            from += buf.len() as u64;
            for (o, b) in part.iter_mut().zip(buf.as_chunks::<2>().0.iter()) {
                *o = map(i32::from(i16::from_be_bytes([b[0], b[1]])) + zero);
            }
        }
        Ok(Some(out))
    }

    /// Physical values of a whole channel.
    pub fn read_channel(&mut self, channel: usize) -> Result<Vec<f32>> {
        let h = self.height;
        self.read_rows(channel, 0, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    #[test]
    fn reads_rows_of_a_written_file() {
        let dir = std::env::temp_dir().join(format!("astrot-fits-reader-{}", std::process::id()));
        std::fs::create_dir_all(&dir).ok();
        let p = dir.join("r.fit");
        let data: Vec<f32> = (0..(4 * 3 * 2)).map(|i| i as f32 / 100.0).collect();
        let img = Image::from_planar(4, 3, 2, data.clone()).ok();
        assert!(img.is_some());
        if let Some(img) = img {
            assert!(crate::write_image(&p, &img, SampleFormat::F32).is_ok());
            let r = FitsImageReader::open(&p);
            assert!(r.is_ok());
            if let Ok(mut r) = r {
                assert_eq!((r.width(), r.height(), r.channels(), r.bitpix()), (4, 3, 2, -32));
                let rows = r.read_rows(1, 1, 2).unwrap_or_default();
                assert_eq!(rows, data[16..24].to_vec());
                assert!(r.read_rows(2, 0, 1).is_err());
            }
            let u = crate::write_image(&p, &img, SampleFormat::U16);
            assert!(u.is_ok());
            if let Ok(mut r) = FitsImageReader::open(&p) {
                assert_eq!(r.sample_format(), SampleFormat::U16);
                let rows = r.read_rows(0, 0, 1).unwrap_or_default();
                assert_eq!(rows.len(), 4);
                assert!((rows[1] - (0.01f32 * 65535.0).round()).abs() < 1.0);
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
/// The rows of a compressed image, asked for in any order and size, are the ones of the whole
/// image, whatever the compression and the tiles.
#[test]
fn the_rows_of_a_compressed_image_are_the_ones_of_the_whole_image() {
    use crate::{CompressPlan, CompressType};
    let dir = std::env::temp_dir().join(format!("astrot-fits-rows-fz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let (w, h, c) = (61usize, 90usize, 2usize);
    let data: Vec<f32> = (0..w * h * c).map(|i| 0.2 + ((i * 7919) % 1000) as f32 / 4000.0).collect();
    let img = astrot_core::Image::from_planar(w, h, c, data).expect("an image");
    let kinds = [CompressType::Rice1, CompressType::GZip1, CompressType::GZip2];
    for (k, (ctype, tile)) in kinds.into_iter().flat_map(|t| [(t, None), (t, Some((20, 7))), (t, Some((61, 90)))]).enumerate() {
        for sample in [SampleFormat::U16, SampleFormat::F32] {
            let p = dir.join(format!("{k}.fz"));
            crate::tilecomp::write_zimage_image(&p, &img, sample, &CompressPlan { ctype, tile, ..Default::default() }).expect("written");
            let whole = crate::read_image(&p, crate::ReadOptions { raw_values: true, ..Default::default() }).expect("read");
            let mut r = FitsImageReader::open(&p).expect("opened");
            assert_eq!((r.width(), r.height(), r.channels()), (w, h, c));
            for (ch, y0, n) in
                [(0, 0, h), (1, 0, h), (0, 3, 1), (1, 3, 1), (0, 4, 1), (1, 4, 9), (0, 5, 40), (0, 45, 45), (1, 89, 1), (0, 0, 2)]
            {
                let rows = r.read_rows(ch, y0, n).expect("rows");
                let first = (ch * h + y0) * w;
                let same = rows.iter().zip(&whole.data()[first..first + n * w]).all(|(a, b)| a.to_bits() == b.to_bits());
                assert!(rows.len() == n * w && same, "{ctype:?} {tile:?} {sample:?} {ch} {y0} {n}");
            }
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// A `ZIMAGE` (tile-compressed) HDU is read like a plain FITS frame (compressed FITSEQ).
#[test]
fn open_image_index_decodes_compressed_frames() {
    let dir = std::env::temp_dir().join(format!("astrot-fits-reader-fz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).ok();
    let p = dir.join("c.fz");
    let (w, h) = (37usize, 53usize);
    let data: Vec<f32> = (0..w * h).map(|i| (i as f32 * 0.5).round()).collect();
    let planes = vec![data.clone()];
    crate::tilecomp::write_zimage(w, h, 1, &planes, 16, Some(32768), &[], &crate::CompressPlan::default())
        .and_then(|bytes| std::fs::write(&p, bytes).map_err(|e| Error::io(&p, e)))
        .expect("the compressed file is written");
    let mut r = FitsImageReader::open(&p).expect("a ZIMAGE HDU opens");
    assert_eq!((r.width(), r.height(), r.channels(), r.bitpix()), (w, h, 1, 16));
    assert_eq!(r.sample_format(), SampleFormat::U16);
    // Logical values (BZERO applied), identical across whole reads and slices.
    let ch = r.read_channel(0).expect("the channel decodes");
    assert_eq!(ch, data);
    let rows = r.read_rows(0, 10, 3).expect("the row slice decodes");
    assert_eq!(rows, data[10 * w..13 * w].to_vec());
    std::fs::remove_dir_all(&dir).ok();
}
