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

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The policy above is about production code: a test that cannot fail loudly is not a test.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable, clippy::approx_constant))]
// The element loops run on every core through `parx`, which indexes rows by position.
#![allow(clippy::needless_range_loop)]

pub mod anim;
pub mod avi;
mod exif;
pub mod export;
pub mod gainmap;
mod header;
pub use header::read_header;
pub mod jpeg;
pub mod jpeg_turbo;
mod picture;
pub use picture::read_webp_bytes;
pub mod raw;
pub mod ser;

use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;

use astrot_core::{Error, Image, Result, SampleFormat};

pub use astrot_xisf::{Codec as XisfCodec, WriteOptions as XisfOptions};

use astrot_par as parx;

/// Supported container formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileFormat {
    Fits,
    Xisf,
    Tiff,
    Png,
    Jpeg,
    /// Read only: `savewebp` writes it with its own options.
    Webp,
    /// Read only.
    Bmp,
    /// Read only: `savejxl` writes it with its own options.
    Jxl,
    /// Read only: `savepnm` writes it.
    Pnm,
}

impl FileFormat {
    /// Canonical extension used when a script gives a bare name (the engine `setext`).
    pub fn extension(self) -> &'static str {
        match self {
            Self::Fits => "fit",
            Self::Xisf => "xisf",
            Self::Tiff => "tif",
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Bmp => "bmp",
            Self::Jxl => "jxl",
            Self::Pnm => "pnm",
        }
    }

    /// Whether the file is a picture, saved from its top row by the caller of [`save`] (an XISF
    /// starts from it too, and its own writer sees to that).
    pub fn top_row_first(self) -> bool {
        matches!(self, Self::Tiff | Self::Png | Self::Jpeg | Self::Webp | Self::Bmp | Self::Jxl | Self::Pnm)
    }

    /// Format from a file extension (case-insensitive).
    pub fn from_extension(ext: &str) -> Option<Self> {
        Some(match ext.to_ascii_lowercase().as_str() {
            "fit" | "fits" | "fts" => Self::Fits,
            "xisf" => Self::Xisf,
            "tif" | "tiff" => Self::Tiff,
            "png" => Self::Png,
            "jpg" | "jpeg" => Self::Jpeg,
            "webp" => Self::Webp,
            "bmp" => Self::Bmp,
            "jxl" => Self::Jxl,
            "pnm" | "ppm" | "pgm" => Self::Pnm,
            _ => return None,
        })
    }
}

/// Detect the format from the extension, falling back to magic bytes.
pub fn detect(path: &Path) -> Option<FileFormat> {
    if let Some(f) = path.extension().and_then(|e| e.to_str()).and_then(FileFormat::from_extension) {
        return Some(f);
    }
    let mut head = [0u8; 12];
    let n = std::io::Read::read(&mut File::open(path).ok()?, &mut head).ok()?;
    let head = &head[..n];
    if head.starts_with(b"SIMPLE") {
        Some(FileFormat::Fits)
    } else if head.starts_with(b"XISF0100") {
        Some(FileFormat::Xisf)
    } else if head.starts_with(b"II*\0") || head.starts_with(b"MM\0*") {
        Some(FileFormat::Tiff)
    } else if head.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some(FileFormat::Png)
    } else if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(FileFormat::Jpeg)
    } else if head.starts_with(b"RIFF") && n >= 12 && &head[8..12] == b"WEBP" {
        Some(FileFormat::Webp)
    } else if head.starts_with(b"BM") {
        Some(FileFormat::Bmp)
    } else if head.starts_with(&[0xFF, 0x0A]) || head.starts_with(&[0, 0, 0, 12, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A]) {
        // the bare codestream, or the container
        Some(FileFormat::Jxl)
    } else if n >= 3 && matches!(&head[..2], b"P5" | b"P6") && head[2].is_ascii_whitespace() {
        Some(FileFormat::Pnm)
    } else {
        None
    }
}

/// Load any supported image.
pub fn load(path: impl AsRef<Path>) -> Result<Image> {
    load_with(path, raw::RawOptions::default())
}

/// [`load`] with explicit RAW decoder options; every other format ignores them.
pub fn load_with(path: impl AsRef<Path>, raw_opts: raw::RawOptions) -> Result<Image> {
    let path = path.as_ref();
    if path.extension().and_then(|e| e.to_str()).is_some_and(raw::is_raw_ext) {
        let mut img = raw::decode_raw_with(path, raw_opts)?;
        img.meta.history.clear();
        return Ok(img);
    }
    let fmt = detect(path).ok_or_else(|| Error::unsupported("load", format!("unknown file type: {}", path.display())))?;
    let mut img = match fmt {
        FileFormat::Fits => astrot_fits::read_image(path, astrot_fits::ReadOptions::default())?,
        FileFormat::Xisf => astrot_xisf::read_image(path)?,
        FileFormat::Tiff => read_tiff(path)?,
        FileFormat::Png => read_png(path)?,
        FileFormat::Jpeg => jpeg::read_jpeg(path)?,
        FileFormat::Webp => picture::read_webp(path)?,
        FileFormat::Bmp => picture::read_bmp(path)?,
        FileFormat::Jxl => picture::read_jxl(path)?,
        FileFormat::Pnm => picture::read_pnm(path)?,
    };
    img.meta.history.clear();
    hold_bottom_up(&mut img);
    Ok(img)
}

/// Load an image with its rows in the order of the file, whatever the format: the files a program
/// started by the application wrote from a frame that was handed over row by row.
pub fn load_as_stored(path: impl AsRef<Path>) -> Result<Image> {
    let path = path.as_ref();
    let mut img = load(path)?;
    if detect(path).is_some_and(FileFormat::top_row_first) {
        flip_rows(&mut img);
        img.meta.display_top_down = true;
        img.meta.remove("ROWORDER");
    }
    Ok(img)
}

/// A picture file starts from its top row, a FITS frame from the bottom one. The picture is turned
/// over as it is read, so that every frame is held the same way: pictures and FITS frames can be
/// combined, and what is written as FITS is upright.
fn hold_bottom_up(img: &mut Image) {
    if img.meta.display_top_down {
        flip_rows(img);
        img.meta.display_top_down = false;
        img.meta.row_order = astrot_core::RowOrder::BottomUp;
        img.meta.set("ROWORDER", astrot_core::CardValue::Str("BOTTOM-UP".into()), "Order of the rows in image array");
    }
}

/// The engine `INV_USHRT_MAX_SINGLE` (decimal literal in the main header of the engine).
const INV_USHRT_MAX_SINGLE: f32 = 0.000_015_259_022;
/// The engine `INV_UCHAR_MAX_SINGLE`.
const INV_UCHAR_MAX_SINGLE: f32 = 0.003_921_568_6;

/// Load an image the way the engine does (`read_fits_with_convert`): FITS integer data scaled
/// to [0, 1] (signed 16-bit shifted by 32768 first) and float data kept as stored unless the
/// `DATAMAX` keyword exceeds 10, in which case it is divided by 65535 ("Normalizing input data
/// to our float range [0, 1]"). [`load`] applies the reference's rule instead (float data whose
/// maximum looks like 8 or 16-bit ADU is normalised). Other formats load as with [`load`].
pub fn load_plan(path: impl AsRef<Path>) -> Result<Image> {
    load_plan_with(path, raw::RawOptions::default())
}

/// A snapshot of a workspace project read back as it was in memory: a float FITS whose samples
/// keep their range (no normalisation), like the reference's `.tsnap` buffers.
pub fn load_snapshot(path: impl AsRef<Path>) -> Result<Image> {
    astrot_fits::read_image(path.as_ref(), astrot_fits::ReadOptions { raw_values: true, ..Default::default() })
}

/// [`load_snapshot`] of a file already read.
pub fn load_snapshot_bytes(bytes: &[u8]) -> Result<Image> {
    astrot_fits::read_image_bytes(bytes, astrot_fits::ReadOptions { raw_values: true, ..Default::default() })
}

/// The most images [`load_all_plan`] opens from one file.
pub const MAX_IMAGES_PER_FILE: usize = 32;

/// A line of the log when a file holds more images than the ones opened.
fn say_left_out(path: &Path, n: usize) {
    if n > MAX_IMAGES_PER_FILE {
        astrot_core::live::log(&format!("Warning: {} holds {n} images, only the first {MAX_IMAGES_PER_FILE} are opened", path.display()));
    }
}

/// Every image of a file, as the reference opens it (`MainWindow::loadImageFile`): each image HDU of a
/// multi-extension FITS and each image of an XISF, with its name (`EXTNAME`, or its number) when
/// the file holds more than one; a single image otherwise. A picture taken with the camera on its
/// side is turned as its EXIF data says. A FITS sequence (one frame per HDU)
/// opens its first frame, as a single image. Each image is read as [`load_plan`] reads it.
pub fn load_all_plan(path: impl AsRef<Path>) -> Result<Vec<(Option<String>, Image)>> {
    let path = path.as_ref();
    match detect(path) {
        Some(FileFormat::Fits) => {
            let (list, sequence) = astrot_fits::image_hdus(path)?;
            if list.len() <= 1 || sequence {
                return Ok(vec![(None, load_plan(path)?)]);
            }
            say_left_out(path, list.len());
            list.iter()
                .take(MAX_IMAGES_PER_FILE)
                .enumerate()
                .map(|(k, (hdu, name))| {
                    let raw = astrot_fits::read_image(path, astrot_fits::ReadOptions { hdu: Some(*hdu), raw_values: true })?;
                    let img = match plan_normalise(raw)? {
                        Some(img) => img,
                        None => astrot_fits::read_image(path, astrot_fits::ReadOptions { hdu: Some(*hdu), ..Default::default() })?,
                    };
                    Ok((Some(name.clone().unwrap_or_else(|| k.to_string())), img))
                })
                .collect()
        }
        Some(FileFormat::Xisf) => {
            let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
            let n = astrot_xisf::image_count(&bytes);
            if n <= 1 {
                let mut img = astrot_xisf::read_image_bytes(&bytes, 0)?;
                img.meta.history.clear();
                hold_bottom_up(&mut img);
                return Ok(vec![(None, img)]);
            }
            say_left_out(path, n);
            (0..n.min(MAX_IMAGES_PER_FILE))
                .map(|i| {
                    let mut img = astrot_xisf::read_image_bytes(&bytes, i)?;
                    img.meta.history.clear();
                    hold_bottom_up(&mut img);
                    Ok((Some(i.to_string()), img))
                })
                .collect()
        }
        _ => Ok(vec![(None, load_upright(path)?)]),
    }
}

/// [`load_plan`] of a picture, turned as its EXIF data says when the camera was on its side.
pub fn load_upright(path: impl AsRef<Path>) -> Result<Image> {
    let path = path.as_ref();
    let img = load_plan(path)?;
    let turn = detect(path).filter(|f| !matches!(f, FileFormat::Fits | FileFormat::Xisf)).map_or(1, |f| exif::orientation_of(path, f));
    if turn > 1 { exif::upright(&img, turn) } else { Ok(img) }
}

/// [`load_plan`] with explicit RAW decoder options; every other format ignores them.
pub fn load_plan_with(path: impl AsRef<Path>, raw_opts: raw::RawOptions) -> Result<Image> {
    let path = path.as_ref();
    if detect(path) != Some(FileFormat::Fits) {
        return load_with(path, raw_opts);
    }
    let raw = astrot_fits::read_image(path, astrot_fits::ReadOptions { raw_values: true, ..Default::default() })?;
    match plan_normalise(raw)? {
        Some(img) => Ok(img),
        // 32-bit integers: the reference's rule (the engine's `convert_data_float` is not reproduced here).
        None => load(path),
    }
}

/// Frame `index` of a FITS that holds one image per HDU, read as [`load_plan`] reads a file.
pub fn load_plan_index(path: impl AsRef<Path>, index: usize) -> Result<Image> {
    let path = path.as_ref();
    match plan_normalise(astrot_fits::read_image_index(path, index, true)?)? {
        Some(img) => Ok(img),
        None => astrot_fits::read_image_index(path, index, false),
    }
}

/// The scaling of [`load_plan`] on the physical values of a FITS image; `None` for the sample
/// types it leaves to the reference's rule of [`load`].
fn plan_normalise(mut img: Image) -> Result<Option<Image>> {
    let datamax = img.meta.get_f64("DATAMAX").unwrap_or(0.0);
    match img.meta.source_format {
        Some(SampleFormat::U8) => img.map_inplace(|v| v * INV_UCHAR_MAX_SINGLE),
        Some(SampleFormat::U16 | SampleFormat::I16) => img.map_inplace(|v| v * INV_USHRT_MAX_SINGLE),
        Some(SampleFormat::F32 | SampleFormat::F64) => {
            if datamax > 10.0 {
                img.map_inplace(|v| v * INV_USHRT_MAX_SINGLE);
            } else if datamax == 0.0 {
                // No DATAMAX to go by: float samples on the scale of an 8 or 16-bit sensor are
                // brought to [0, 1] as the reference opens them (`selectNormalisationDivisor`); data
                // already in [0, 1] or of another scale stay as stored.
                let max = {
                    use rayon::prelude::*;
                    img.data()
                        .par_chunks(1 << 16)
                        .map(|c| c.iter().copied().filter(|v| v.is_finite()).fold(f32::MIN, f32::max))
                        .reduce(|| f32::MIN, f32::max)
                };
                if let Some(scale) = astrot_fits::normalisation_divisor(-32, max) {
                    img.map_inplace(|v| v / scale);
                }
            }
        }
        _ => return Ok(None),
    }
    img.meta.history.clear();
    Ok(Some(img))
}

/// Save options.
pub use astrot_fits::{CompressPlan, CompressType, DitherMethod, tilecomp};

#[derive(Debug, Clone)]
pub struct SaveOptions {
    /// Container; `None` = from the extension.
    pub format: Option<FileFormat>,
    /// Sample format (FITS/XISF/TIFF honour it; PNG supports U8/U16).
    pub sample: SampleFormat,
    pub xisf: XisfOptions,
    /// FITS: add the CHECKSUM and DATASUM keywords.
    pub fits_checksum: bool,
    /// JPEG: quality 10..100; the reference's Save dialog writes JPEG at quality 100.
    pub jpeg_quality: u8,
    /// TIFF: Adobe Deflate compression (the engine `-deflate`).
    pub tiff_deflate: bool,
    /// TIFF: ImageDescription text (AstroTIFF header with the engine `-astro`).
    pub tiff_description: Option<String>,
    /// Write the rows in reverse order (the exports in the engine frame, see `Metadata::display_top_down`).
    pub flip_rows: bool,
    /// FITS: write the image tile-compressed (`ZIMAGE` BINTABLE extension), the engine's
    /// `setcompress` preference. `None` = plain primary-HDU write.
    pub fits_compress: Option<astrot_fits::CompressPlan>,
}

impl Default for SaveOptions {
    fn default() -> Self {
        Self {
            format: None,
            sample: SampleFormat::F32,
            xisf: XisfOptions::default(),
            fits_checksum: false,
            fits_compress: None,
            jpeg_quality: 100,
            tiff_deflate: false,
            tiff_description: None,
            flip_rows: false,
        }
    }
}

/// Save an image so that the file shows it as the window does, whatever the format of the
/// extension: the pictures from the top row of the view, a FITS frame from the bottom one.
pub fn save_as_shown(path: impl AsRef<Path>, img: &Image, opts: &SaveOptions) -> Result<()> {
    let path = path.as_ref();
    let format = opts.format.or_else(|| path.extension().and_then(|e| e.to_str()).and_then(FileFormat::from_extension));
    let top_down = img.meta.display_top_down;
    match format {
        Some(f) if f.top_row_first() => save(path, img, &SaveOptions { flip_rows: !top_down, ..opts.clone() }),
        Some(FileFormat::Fits) if top_down => {
            let mut out = img.clone();
            out.meta.set("ROWORDER", astrot_core::CardValue::Str("TOP-DOWN".into()), "Order of the rows in image array");
            save(path, &out, &SaveOptions { flip_rows: true, ..opts.clone() })
        }
        _ => save(path, img, opts),
    }
}

/// Save an image.
pub fn save(path: impl AsRef<Path>, img: &Image, opts: &SaveOptions) -> Result<()> {
    let path = path.as_ref();
    if opts.flip_rows {
        let mut flipped = img.clone();
        flip_rows(&mut flipped);
        let o = SaveOptions { flip_rows: false, ..opts.clone() };
        return save(path, &flipped, &o);
    }
    let fmt = opts
        .format
        .or_else(|| path.extension().and_then(|e| e.to_str()).and_then(FileFormat::from_extension))
        .ok_or_else(|| Error::unsupported("save", format!("cannot infer format from {}", path.display())))?;
    match fmt {
        FileFormat::Fits => {
            if let Some(plan) = &opts.fits_compress {
                astrot_fits::tilecomp::write_zimage_image_checksum(path, img, opts.sample, plan, opts.fits_checksum)
            } else {
                astrot_fits::write_image_checksum(path, img, opts.sample, opts.fits_checksum)
            }
        }
        FileFormat::Xisf => astrot_xisf::write_image(path, img, opts.sample, opts.xisf),
        FileFormat::Tiff => write_tiff(path, img, opts),
        FileFormat::Png => write_png(path, img, opts.sample),
        FileFormat::Jpeg => {
            let bytes = export::jpeg_bytes(img, opts.jpeg_quality, false)?;
            astrot_core::atomic::write_atomic_unless_identical(path, &bytes)
        }
        FileFormat::Webp | FileFormat::Bmp | FileFormat::Jxl | FileFormat::Pnm => {
            Err(Error::unsupported("save", format!("{} files are only read here: {}", fmt.extension(), path.display())))
        }
    }
}

/// The samples a file must not carry to be read the same way everywhere, brought in range: the
/// floats have no declared scale, and a program that finds one above 1 takes the whole picture
/// for one of 8 or 16 bits and shows it black, or leaves holes where a sample is not a number.
/// What is above 1 becomes 1 (the display shows it so) and what is not finite 0; the formats that
/// declare the range 0 to 1 lose the negative samples too. An image on another scale (its highest
/// sample above 10) keeps its values. `None` when there is nothing to change, the image and the
/// number of samples changed otherwise.
pub fn in_range(img: &Image, format: FileFormat) -> Option<(Image, usize)> {
    let high = crate::parx::blocks(img.data(), |_, part| part.iter().copied().filter(|v| v.is_finite()).fold(0.0f32, f32::max))
        .into_iter()
        .fold(0.0, f32::max);
    let top = if high > 10.0 { f32::MAX } else { 1.0 };
    let low = if format == FileFormat::Fits || high > 10.0 { f32::MIN } else { 0.0 };
    let fits = |v: f32| v.is_finite() && v >= low && v <= top;
    let changed = crate::parx::count(img.data(), |v| !fits(*v));
    if changed == 0 {
        return None;
    }
    let mut out = img.clone();
    crate::parx::each_mut(out.data_mut(), |v| {
        *v = if v.is_finite() { v.clamp(low, top) } else { 0.0 };
    });
    Some((out, changed))
}

/// Reverse the row order of every channel in place.
pub fn flip_rows(img: &mut Image) {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let data = img.data_mut();
    for ch in 0..c {
        crate::parx::flip_rows(&mut data[ch * w * h..(ch + 1) * w * h], w);
    }
}

fn tiff_err(e: tiff::TiffError) -> Error {
    Error::format("TIFF", e.to_string())
}

/// The limits of the TIFF decoder for a file of `length` bytes. The ones of the library stop at
/// 256 MiB, less than one colour stack in 32 bits; no compression of the format goes much past
/// one thousand to one, so a damaged header still cannot ask for more than the file can hold.
fn tiff_limits(length: u64) -> tiff::decoder::Limits {
    const GIB: usize = 1 << 30;
    let defaults = tiff::decoder::Limits::default();
    let most = usize::try_from(length.saturating_mul(1100)).unwrap_or(usize::MAX);
    let mut limits = tiff::decoder::Limits::unlimited();
    limits.decoding_buffer_size = most.clamp(defaults.decoding_buffer_size, 16 * GIB);
    limits.intermediate_buffer_size = most.clamp(defaults.intermediate_buffer_size, 16 * GIB);
    limits.ifd_value_size = 64 * defaults.ifd_value_size;
    limits
}

/// The samples of a decoded piece of a TIFF as the numbers of the engine, and the type they had.
fn tiff_samples(decoded: tiff::decoder::DecodingResult) -> Option<(Vec<f32>, SampleFormat)> {
    use tiff::decoder::DecodingResult;
    Some(match decoded {
        DecodingResult::U8(v) => (crate::parx::map_collect(&v[..], |&x| f32::from(x) / 255.0), SampleFormat::U8),
        DecodingResult::U16(v) => (crate::parx::map_collect(&v[..], |&x| f32::from(x) / 65535.0), SampleFormat::U16),
        DecodingResult::U32(v) => (crate::parx::map_collect(&v[..], |&x| (f64::from(x) / 4_294_967_295.0) as f32), SampleFormat::U32),
        DecodingResult::F16(v) => (crate::parx::map_collect(&v[..], |x| x.to_f32()), SampleFormat::F16),
        DecodingResult::F32(v) => (v, SampleFormat::F32),
        DecodingResult::F64(v) => (crate::parx::map_collect(&v[..], |&x| x as f32), SampleFormat::F64),
        _ => return None,
    })
}

/// The strips of a large TIFF (rows of `row` samples side by side) read and unpacked on every core,
/// each core with a reader of its own. `None` when the file is small, is not made of strips, or a
/// strip cannot be read: the plain reading takes over, and reports what is wrong with the file.
fn tiff_strips<R: std::io::Read + std::io::Seek>(
    path: &Path,
    dec: &mut tiff::decoder::Decoder<R>,
    length: u64,
    row: usize,
    height: usize,
) -> Option<(Vec<f32>, SampleFormat)> {
    use tiff::decoder::{ChunkType, Decoder};
    if row * height < 1 << 20 || !matches!(dec.get_chunk_type(), ChunkType::Strip) {
        return None;
    }
    let (count, rows) = (dec.strip_count().ok()? as usize, dec.chunk_dimensions().1 as usize);
    if count < 2 || rows == 0 || height.div_ceil(rows) != count {
        return None;
    }
    let per = count.div_ceil(4 * astrot_core::host::cores());
    let mut out = vec![0f32; row * height];
    let mut parts: Vec<(usize, &mut [f32], Option<SampleFormat>)> =
        out.chunks_mut(row * rows * per).enumerate().map(|(at, part)| (at, part, None)).collect();
    let read = |part: &mut [f32], at: usize| -> Option<SampleFormat> {
        let mut own = Decoder::new(BufReader::new(File::open(path).ok()?)).ok()?.with_limits(tiff_limits(length));
        let mut found = None;
        for (k, strip) in part.chunks_mut(row * rows).enumerate() {
            let (samples, format) = tiff_samples(own.read_chunk((at * per + k) as u32).ok()?)?;
            if samples.len() != strip.len() || found.is_some_and(|f| f != format) {
                return None;
            }
            strip.copy_from_slice(&samples);
            found = Some(format);
        }
        found
    };
    crate::parx::each_task(&mut parts, |(at, part, format)| *format = read(part, *at));
    let format = parts.first()?.2?;
    let whole = parts.iter().all(|(_, _, f)| *f == Some(format));
    drop(parts);
    whole.then_some((out, format))
}

fn read_tiff(path: &Path) -> Result<Image> {
    use tiff::ColorType;
    use tiff::decoder::{Decoder, DecodingResult};
    let f = File::open(path).map_err(|e| Error::io(path, e))?;
    let length = f.metadata().map_err(|e| Error::io(path, e))?.len();
    let mut dec = Decoder::new(BufReader::new(f)).map_err(tiff_err)?.with_limits(tiff_limits(length));
    let (w, h) = dec.dimensions().map_err(tiff_err)?;
    let ct = dec.colortype().map_err(tiff_err)?;
    let spp = match ct {
        ColorType::Gray(_) => 1,
        ColorType::GrayA(_) => 2,
        ColorType::RGB(_) => 3,
        ColorType::RGBA(_) => 4,
        other => return Err(Error::unsupported("read TIFF", format!("color type {other:?}"))),
    };
    // A colour image may store each channel as a plane of its own (PlanarConfiguration 2): all
    // the planes are read, one after the other.
    let planar = spp > 1 && matches!(dec.get_tag_u32(tiff::tags::Tag::PlanarConfiguration), Ok(2));
    let strips = if planar { None } else { tiff_strips(path, &mut dec, length, w as usize * spp, h as usize) };
    let (vals, fmt) = match strips {
        Some(read) => read,
        None => {
            let mut decoded = DecodingResult::U8(Vec::new());
            dec.read_image_to_buffer(&mut decoded).map_err(tiff_err)?;
            tiff_samples(decoded).ok_or_else(|| Error::unsupported("read TIFF", "sample type"))?
        }
    };
    let np = w as usize * h as usize;
    if vals.len() < np * spp {
        return Err(Error::unsupported("read TIFF", format!("{} samples for {w}x{h}x{spp}", vals.len())));
    }
    // The header of the frame, when the description of the picture is one.
    let header = dec.get_tag_ascii_string(tiff::tags::Tag::ImageDescription).ok().filter(|t| t.starts_with("SIMPLE  ="));
    // The profile travels with the file and is not converted (ICC-001): tag 34675 holds the
    // bytes an ICC reader would find in a profile file.
    let profile = match dec.get_tag(tiff::tags::Tag::IccProfile) {
        Ok(tiff::decoder::ifd::Value::Byte(byte)) => Some(vec![byte]),
        Ok(tiff::decoder::ifd::Value::List(values)) => {
            let bytes: Option<Vec<u8>> = values
                .iter()
                .map(|v| match v {
                    tiff::decoder::ifd::Value::Byte(byte) => Some(*byte),
                    _ => None,
                })
                .collect();
            bytes
        }
        _ => None,
    };
    // Drop alpha: astronomy pipelines work on colour planes only.
    let keep = if spp == 2 {
        1
    } else if spp == 4 {
        3
    } else {
        spp
    };
    let mut img = if planar {
        Image::from_planar(w as usize, h as usize, keep, vals[..np * keep].to_vec())?
    } else {
        let interleaved = Image::from_interleaved(w as usize, h as usize, spp, &vals[..np * spp])?;
        if keep == spp { interleaved } else { Image::from_planar(w as usize, h as usize, keep, interleaved.data()[..np * keep].to_vec())? }
    };
    img.meta.source_format = Some(fmt);
    img.meta.display_top_down = true;
    if let Some(text) = header {
        header_cards(&text, &mut img.meta, h as usize);
    }
    if let Some(profile) = profile.filter(|bytes| !bytes.is_empty()) {
        img.meta.icc_profile = Some(profile);
    }
    Ok(img)
}

/// The cards of a FITS header kept as text, one of 80 characters per line, without those that
/// describe the array of the file they come from.
fn header_cards(text: &str, meta: &mut astrot_core::Metadata, h: usize) {
    for card in text.lines().filter_map(astrot_fits::parse_card) {
        let array = matches!(card.key.as_str(), "SIMPLE" | "BITPIX" | "EXTEND" | "BZERO" | "BSCALE" | "HISTORY" | "END" | "")
            || card.key.starts_with("NAXIS");
        if !array {
            meta.cards.push(card);
        }
    }
    meta.mosaic_from_the_top(h);
}

fn write_tiff(path: &Path, img: &Image, opts: &SaveOptions) -> Result<()> {
    use tiff::encoder::{TiffEncoder, colortype};
    if img.channels() != 1 && img.channels() != 3 {
        return Err(Error::unsupported("write TIFF", "only 1 or 3 channels"));
    }
    // The bytes go to a temporary file beside the destination and are published
    // by the rename: a failed export never truncates the previous one.
    let staged = astrot_core::atomic::StagedFile::new(path)?;
    let f = staged.create()?;
    let mut enc = TiffEncoder::new(BufWriter::new(f)).map_err(tiff_err)?;
    let pack = opts.tiff_deflate;
    let (w, h) = (img.width() as u32, img.height() as u32);
    let inter = img.to_interleaved();
    let q = |v: f32, m: f32| if v.is_nan() { 0.0 } else { (v * m).round().clamp(0.0, m) };
    let rgb = img.channels() == 3;
    let desc = opts.tiff_description.as_deref();
    // The embedded profile is stored in tag 34675 without touching a sample (ICC-001).
    let profile = img.meta.icc_profile.as_deref().filter(|bytes| !bytes.is_empty());
    match opts.sample {
        SampleFormat::U8 => {
            let d: Vec<u8> = crate::parx::map_collect(&inter[..], |&v| q(v, 255.0) as u8);
            if rgb {
                tiff_put::<_, colortype::RGB8>(&mut enc, w, h, &d, desc, profile, pack)
            } else {
                tiff_put::<_, colortype::Gray8>(&mut enc, w, h, &d, desc, profile, pack)
            }
        }
        SampleFormat::U16 | SampleFormat::I16 => {
            let d: Vec<u16> = crate::parx::map_collect(&inter[..], |&v| q(v, 65535.0) as u16);
            if rgb {
                tiff_put::<_, colortype::RGB16>(&mut enc, w, h, &d, desc, profile, pack)
            } else {
                tiff_put::<_, colortype::Gray16>(&mut enc, w, h, &d, desc, profile, pack)
            }
        }
        // `SimpleTiffWriter::Format_uint32` (32-bit Integer save choice).
        SampleFormat::U32 | SampleFormat::I32 => {
            let q32 = |v: f32| if v.is_nan() { 0 } else { (f64::from(v) * 4_294_967_295.0).round().clamp(0.0, 4_294_967_295.0) as u32 };
            let d: Vec<u32> = crate::parx::map_collect(&inter[..], |&v| q32(v));
            if rgb {
                tiff_put::<_, colortype::RGB32>(&mut enc, w, h, &d, desc, profile, pack)
            } else {
                tiff_put::<_, colortype::Gray32>(&mut enc, w, h, &d, desc, profile, pack)
            }
        }
        _ => {
            if rgb {
                tiff_put::<_, colortype::RGB32Float>(&mut enc, w, h, &inter, desc, profile, pack)
            } else {
                tiff_put::<_, colortype::Gray32Float>(&mut enc, w, h, &inter, desc, profile, pack)
            }
        }
    }?;
    drop(enc);
    staged.publish()
}

/// Write an uncompressed TIFF from samples that are already 16-bit words.
///
/// `save` rounds `v * 65535`; the external AI tools of the reference are fed by `SimpleTiffWriter`,
/// which truncates instead, so the callers that have to match it pass the words it computes.
pub fn write_tiff_words(path: &Path, width: usize, height: usize, channels: usize, words: &[u16]) -> Result<()> {
    use tiff::encoder::{TiffEncoder, colortype};
    if channels != 1 && channels != 3 {
        return Err(Error::unsupported("write TIFF", "only 1 or 3 channels"));
    }
    if words.len() != width * height * channels {
        return Err(Error::unsupported("write TIFF", "sample count does not match the dimensions"));
    }
    let staged = astrot_core::atomic::StagedFile::new(path)?;
    let f = staged.create()?;
    let mut enc = TiffEncoder::new(BufWriter::new(f)).map_err(tiff_err)?;
    let (w, h) = (width as u32, height as u32);
    let r = if channels == 3 {
        tiff_put::<_, colortype::RGB16>(&mut enc, w, h, words, None, None, false)
    } else {
        tiff_put::<_, colortype::Gray16>(&mut enc, w, h, words, None, None, false)
    };
    r?;
    drop(enc);
    staged.publish()
}

/// One TIFF image with the Software tag and an optional ImageDescription.
fn tiff_put<W: std::io::Write + std::io::Seek, C: tiff::encoder::colortype::ColorType>(
    enc: &mut tiff::encoder::TiffEncoder<W>,
    w: u32,
    h: u32,
    data: &[C::Inner],
    description: Option<&str>,
    profile: Option<&[u8]>,
    pack: bool,
) -> Result<()>
where
    [C::Inner]: tiff::encoder::TiffValue,
{
    use tiff::tags::Tag;
    if pack {
        return tiff_put_deflate::<W, C>(enc, w, h, data, description, profile);
    }
    let mut im = enc.new_image::<C>(w, h).map_err(tiff_err)?;
    im.encoder().write_tag(Tag::Software, concat!("AstroT ", env!("CARGO_PKG_VERSION"))).map_err(tiff_err)?;
    if let Some(d) = description {
        im.encoder().write_tag(Tag::ImageDescription, d).map_err(tiff_err)?;
    }
    if let Some(bytes) = profile {
        im.encoder().write_tag(Tag::IccProfile, bytes).map_err(tiff_err)?;
    }
    im.write_data(data).map_err(tiff_err)
}

/// [`tiff_put`] with the Deflate compression: the strips the encoder of the library would write one
/// after the other are compressed on every core, to the same bytes.
fn tiff_put_deflate<W: std::io::Write + std::io::Seek, C: tiff::encoder::colortype::ColorType>(
    enc: &mut tiff::encoder::TiffEncoder<W>,
    w: u32,
    h: u32,
    data: &[C::Inner],
    description: Option<&str>,
    profile: Option<&[u8]>,
) -> Result<()>
where
    [C::Inner]: tiff::encoder::TiffValue,
{
    use tiff::encoder::{Rational, TiffValue};
    use tiff::tags::{CompressionMethod, Predictor, ResolutionUnit, Tag};
    let bad = |_| Error::unsupported("write TIFF", "the picture is too large for the format");
    let samples = C::BITS_PER_SAMPLE.len();
    let row = w as usize * samples;
    let row_bytes = row * usize::from(<C::Inner as TiffValue>::BYTE_LEN);
    if row_bytes == 0 || h == 0 {
        return Err(Error::unsupported("write TIFF", "the picture is empty"));
    }
    let rows_per_strip = 1_000_000usize.div_ceil(row_bytes);
    let mut dir = enc.image_directory().map_err(tiff_err)?;
    let mut tags = || -> tiff::TiffResult<()> {
        dir.write_tag(Tag::ImageWidth, w)?;
        dir.write_tag(Tag::ImageLength, h)?;
        dir.write_tag(Tag::Compression, CompressionMethod::Deflate.to_u16())?;
        dir.write_tag(Tag::Predictor, Predictor::None.to_u16())?;
        dir.write_tag(Tag::PhotometricInterpretation, C::TIFF_VALUE.to_u16())?;
        dir.write_tag(Tag::RowsPerStrip, rows_per_strip as u32)?;
        dir.write_tag(Tag::SamplesPerPixel, samples as u16)?;
        dir.write_tag(Tag::XResolution, Rational { n: 1, d: 1 })?;
        dir.write_tag(Tag::YResolution, Rational { n: 1, d: 1 })?;
        dir.write_tag(Tag::ResolutionUnit, ResolutionUnit::None.to_u16())?;
        dir.write_tag(Tag::Software, concat!("AstroT ", env!("CARGO_PKG_VERSION")))?;
        if let Some(d) = description {
            dir.write_tag(Tag::ImageDescription, d)?;
        }
        if let Some(bytes) = profile {
            dir.write_tag(Tag::IccProfile, bytes)?;
        }
        Ok(())
    };
    tags().map_err(tiff_err)?;
    let strips: Vec<&[C::Inner]> = data.chunks(rows_per_strip * row).collect();
    let (mut offsets, mut counts) = (Vec::with_capacity(strips.len()), Vec::with_capacity(strips.len()));
    for group in strips.chunks(4 * astrot_core::host::cores()) {
        // the samples of the library cannot cross to another thread, their bytes can
        let bytes: Vec<_> = group.iter().map(|s| s.data()).collect();
        let packed = crate::parx::tasks(&bytes, |b| {
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
            z.write_all(b).and_then(|()| z.finish())
        });
        for strip in packed {
            let strip = strip.map_err(Error::IoBare)?;
            counts.push(u32::try_from(strip.len()).map_err(bad)?);
            offsets.push(u32::try_from(dir.write_data(&strip[..]).map_err(tiff_err)?).map_err(bad)?);
        }
    }
    let formats: Vec<u16> = C::SAMPLE_FORMAT.iter().map(|s| s.to_u16()).collect();
    dir.write_tag(Tag::BitsPerSample, C::BITS_PER_SAMPLE).map_err(tiff_err)?;
    dir.write_tag(Tag::SampleFormat, &formats[..]).map_err(tiff_err)?;
    dir.write_tag(Tag::StripOffsets, &offsets[..]).map_err(tiff_err)?;
    dir.write_tag(Tag::StripByteCounts, &counts[..]).map_err(tiff_err)?;
    dir.finish().map_err(tiff_err)
}

/// A PNG that cannot be read: the decoder describes a damaged file by its internal chunk
/// structures, the user is told the file is damaged or is not a PNG image.
fn png_read_error(e: png::DecodingError) -> Error {
    match e {
        png::DecodingError::IoError(e) => Error::format("PNG", e.to_string()),
        png::DecodingError::Format(_) => Error::format("PNG", "the file is damaged or is not a PNG image"),
        other => Error::format("PNG", other.to_string()),
    }
}
fn read_png(path: &Path) -> Result<Image> {
    let f = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut dec = png::Decoder::new(BufReader::new(f));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut reader = dec.read_info().map_err(png_read_error)?;
    // The `iCCP` chunk: the profile of the picture, kept with the samples.
    let icc = reader.info().icc_profile.as_ref().map(|p| p.to_vec()).filter(|p| p.len() >= 128);
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(png_read_error)?;
    let spp = info.color_type.samples();
    let (w, h) = (info.width as usize, info.height as usize);
    let (vals, fmt): (Vec<f32>, SampleFormat) = match info.bit_depth {
        png::BitDepth::Sixteen => (
            crate::parx::map_collect(buf[..info.buffer_size()].as_chunks::<2>().0, |c| f32::from(u16::from_be_bytes(*c)) / 65535.0),
            SampleFormat::U16,
        ),
        _ => (crate::parx::map_collect(&buf[..info.buffer_size()], |&b| f32::from(b) / 255.0), SampleFormat::U8),
    };
    let inter = Image::from_interleaved(w, h, spp, &vals)?;
    let keep = if spp == 2 {
        1
    } else if spp == 4 {
        3
    } else {
        spp
    };
    let np = inter.pixel_count();
    let mut img = Image::from_planar(w, h, keep, inter.data()[..np * keep].to_vec())?;
    img.meta.source_format = Some(fmt);
    img.meta.display_top_down = true;
    img.meta.icc_profile = icc;
    Ok(img)
}

/// Load a raster with its alpha channel: width, height and, from the top row, `width * height * 4`
/// interleaved samples of red, green, blue and alpha in `0..=1`. Formats without an alpha channel load
/// through [`load`] and take an opaque alpha.
pub fn load_rgba(path: impl AsRef<Path>) -> Result<(usize, usize, Vec<f32>)> {
    let path = path.as_ref();
    if detect(path) == Some(FileFormat::Png) {
        let f = File::open(path).map_err(|e| Error::io(path, e))?;
        let mut dec = png::Decoder::new(BufReader::new(f));
        dec.set_transformations(png::Transformations::EXPAND);
        let mut reader = dec.read_info().map_err(png_read_error)?;
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).map_err(png_read_error)?;
        let (w, h) = (info.width as usize, info.height as usize);
        let spp = info.color_type.samples();
        let scale = if info.bit_depth == png::BitDepth::Sixteen { 65535.0 } else { 255.0 };
        let raw: Vec<f32> = match info.bit_depth {
            png::BitDepth::Sixteen => {
                crate::parx::map_collect(buf[..info.buffer_size()].as_chunks::<2>().0, |c| f32::from(u16::from_be_bytes(*c)) / scale)
            }
            _ => crate::parx::map_collect(&buf[..info.buffer_size()], |&b| f32::from(b) / scale),
        };
        let mut out = vec![0.0f32; w * h * 4];
        crate::parx::chunks_exact_mut_enum(&mut out, 4, |i, to| {
            let px = &raw[i * spp..(i + 1) * spp];
            let (r, g, b, a) = match spp {
                1 => (px[0], px[0], px[0], 1.0),
                2 => (px[0], px[0], px[0], px[1]),
                3 => (px[0], px[1], px[2], 1.0),
                _ => (px[0], px[1], px[2], px[3]),
            };
            to.copy_from_slice(&[r, g, b, a]);
        });
        return Ok((w, h, out));
    }
    let mut img = load(path)?;
    if !img.meta.display_top_down {
        flip_rows(&mut img);
    }
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    let mut out = vec![1.0f32; w * h * 4];
    crate::parx::chunks_exact_mut_enum(&mut out, 4, |i, to| {
        for c in 0..ch.min(3) {
            to[c] = img.data()[c * w * h + i];
        }
        if ch == 1 {
            to[1] = to[0];
            to[2] = to[0];
        }
    });
    Ok((w, h, out))
}

/// Write a raster with an alpha channel (eight bit PNG, straight alpha), for a signature.
pub fn write_png_rgba(path: impl AsRef<Path>, width: usize, height: usize, data: &[f32]) -> Result<()> {
    let path = path.as_ref();
    if width == 0 || height == 0 || data.len() < width * height * 4 {
        return Err(Error::param("write PNG", "the raster does not hold four samples per pixel"));
    }
    let staged = astrot_core::atomic::StagedFile::new(path)?;
    let f = staged.create()?;
    let mut enc = png::Encoder::new(BufWriter::new(f), width as u32, height as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| Error::format("PNG", e.to_string()))?;
    let q = |v: f32| if v.is_nan() { 0u8 } else { (v * 255.0).round().clamp(0.0, 255.0) as u8 };
    let bytes: Vec<u8> = crate::parx::map_collect(&data[..width * height * 4], |&v| q(v));
    w.write_image_data(&bytes).map_err(|e| Error::format("PNG", e.to_string()))?;
    // `finish` writes the end of the file and closes the writer, which flushes the buffer
    w.finish().map_err(|e| Error::format("PNG", e.to_string()))?;
    staged.publish()
}

fn write_png(path: &Path, img: &Image, sample: SampleFormat) -> Result<()> {
    let staged = astrot_core::atomic::StagedFile::new(path)?;
    encode_png(BufWriter::new(staged.create()?), img, sample)?;
    staged.publish()
}

/// The PNG of an image, of 8 or 16 bits, its first row at the top.
pub fn png_bytes(img: &Image, sample: SampleFormat) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    encode_png(&mut out, img, sample)?;
    Ok(out)
}

fn encode_png(out: impl std::io::Write, img: &Image, sample: SampleFormat) -> Result<()> {
    let ct = match img.channels() {
        1 => png::ColorType::Grayscale,
        3 => png::ColorType::Rgb,
        _ => return Err(Error::unsupported("write PNG", "only 1 or 3 channels")),
    };
    let sixteen = matches!(sample, SampleFormat::U16 | SampleFormat::I16);
    // The profile of the frame goes into an `iCCP` chunk, so the file keeps its colour.
    let mut info = png::Info::with_size(img.width() as u32, img.height() as u32);
    info.color_type = ct;
    info.bit_depth = if sixteen { png::BitDepth::Sixteen } else { png::BitDepth::Eight };
    info.icc_profile = img.meta.icc_profile.as_deref().filter(|p| p.len() >= 128).map(|p| std::borrow::Cow::Owned(p.to_vec()));
    let enc = png::Encoder::with_info(out, info).map_err(|e| Error::format("PNG", e.to_string()))?;
    let mut w = enc.write_header().map_err(|e| Error::format("PNG", e.to_string()))?;
    let inter = img.to_interleaved();
    let q = |v: f32, m: f32| if v.is_nan() { 0.0 } else { (v * m).round().clamp(0.0, m) };
    let bytes: Vec<u8> = if sixteen {
        inter.iter().flat_map(|&v| (q(v, 65535.0) as u16).to_be_bytes()).collect()
    } else {
        crate::parx::map_collect(&inter[..], |&v| q(v, 255.0) as u8)
    };
    w.write_image_data(&bytes).map_err(|e| Error::format("PNG", e.to_string()))?;
    // `finish` writes the end of the file and closes the writer, which flushes the buffer
    w.finish().map_err(|e| Error::format("PNG", e.to_string()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A file that only starts like a PNG is told damaged, not described by its chunks.
    #[test]
    fn a_saved_picture_stays_between_zero_and_one() {
        let img = Image::from_planar(5, 1, 1, vec![-0.1, 0.5, 1.002, f32::NAN, f32::INFINITY]).unwrap();
        let (fits, n) = in_range(&img, FileFormat::Fits).unwrap();
        assert_eq!((fits.data(), n), (&[-0.1, 0.5, 1.0, 0.0, 0.0][..], 3));
        let (tiff, n) = in_range(&img, FileFormat::Tiff).unwrap();
        assert_eq!((tiff.data(), n), (&[0.0, 0.5, 1.0, 0.0, 0.0][..], 4));
        assert!(in_range(&Image::from_planar(2, 1, 1, vec![0.0, 1.0]).unwrap(), FileFormat::Xisf).is_none());
        // Counts of the camera are not a picture between 0 and 1.
        assert!(in_range(&Image::from_planar(2, 1, 1, vec![-3.0, 4000.0]).unwrap(), FileFormat::Fits).is_none());
    }

    #[test]
    fn a_damaged_png_is_named_so() {
        let dir = std::env::temp_dir().join(format!("astrot_png_damaged_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("fake.png");
        std::fs::write(&path, [&b"\x89PNG\r\n\x1a\n"[..], &[0u8; 20]].concat()).unwrap();
        let err = load(&path).unwrap_err().to_string();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(err, "malformed PNG data: the file is damaged or is not a PNG image");
    }

    /// A PNG keeps the profile of the frame in its `iCCP` chunk and gives it back.
    #[test]
    fn an_icc_profile_survives_a_png_roundtrip() {
        let dir = std::env::temp_dir().join(format!("astrot-io-png-icc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let profile = astrot_color::icc::builtin("sRGB").and_then(|p| astrot_color::icc::to_bytes(&p)).expect("the built-in sRGB profile");
        let mut img = Image::from_planar(4, 3, 3, (0..36).map(|i| i as f32 / 40.0).collect()).unwrap();
        img.meta.icc_profile = Some(profile.clone());
        let path = dir.join("icc.png");
        save(&path, &img, &SaveOptions { sample: SampleFormat::U8, ..Default::default() }).unwrap();
        let back = load(&path).unwrap();
        assert_eq!(back.meta.icc_profile.as_deref(), Some(profile.as_slice()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ICC-001: a TIFF carries the profile of the frame and gives it back, with the samples
    /// untouched. The profile is a real sRGB one built by the colour engine.
    #[test]
    fn an_icc_profile_survives_a_tiff_roundtrip() {
        let dir = std::env::temp_dir().join(format!("astrot-io-icc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let n = 8 * 6 * 3;
        let mut img = Image::from_planar(8, 6, 3, (0..n).map(|i| i as f32 / (n - 1) as f32).collect()).unwrap();
        let profile = astrot_color::icc::builtin("sRGB").and_then(|p| astrot_color::icc::to_bytes(&p)).expect("the built-in sRGB profile");
        assert!(profile.len() > 128, "a real profile has header, tags and data: {}", profile.len());
        img.meta.icc_profile = Some(profile.clone());
        for (name, sample) in [("f32.tif", SampleFormat::F32), ("u16.tif", SampleFormat::U16)] {
            let path = dir.join(name);
            save(&path, &img, &SaveOptions { sample, ..Default::default() }).expect("the TIFF is written");
            let back = load_as_stored(&path).expect("the TIFF is read");
            assert!(back.meta.display_top_down);
            assert_eq!(back.meta.icc_profile.as_deref(), Some(profile.as_slice()), "{name}: the profile comes back byte for byte");
            // The samples are the ones written, without a conversion through the profile.
            let tolerance = if sample == SampleFormat::U16 { 0.5 / 65535.0 + 1e-6 } else { 0.0 };
            let error = img.data().iter().zip(back.data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(error <= tolerance, "{name}: {error}");
        }
        // Opened as a picture, it is held like a FITS frame: the top row of the file comes last.
        let opened = load(dir.join("f32.tif")).expect("the TIFF is read");
        assert!(!opened.meta.display_top_down && opened.meta.get_str("ROWORDER") == Some("BOTTOM-UP"));
        assert_eq!(opened.data()[5 * 8..6 * 8], img.data()[..8]);
        // A frame without a profile does not invent one.
        img.meta.icc_profile = None;
        let path = dir.join("none.tif");
        save(&path, &img, &SaveOptions::default()).expect("the TIFF is written");
        assert!(load(&path).expect("the TIFF is read").meta.icc_profile.is_none());
        std::fs::remove_dir_all(&dir).expect("the temporary directory is removed");
    }

    #[test]
    fn float_fits_on_a_sensor_scale_opens_in_the_unit_range_as_tstar_does() {
        let dir = std::env::temp_dir().join(format!("astrot-io-scale-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        for (scale, unit) in [(1.0f32, 1.0f32), (1.07, 1.0), (9.5, 1.0), (255.0, 255.0), (65535.0, 65535.0), (200_000.0, 1.0)] {
            let img = Image::from_planar(8, 4, 1, (0..32).map(|i| i as f32 / 31.0 * scale).collect()).expect("image");
            let p = dir.join(format!("s{scale}.fit"));
            save(&p, &img, &SaveOptions::default()).expect("written");
            let back = load_plan(&p).expect("read");
            let max = back.data().iter().copied().fold(f32::MIN, f32::max);
            assert!((max - scale / unit).abs() <= 1e-4 * (scale / unit), "scale {scale}: max {max}");
        }
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[test]
    fn every_image_of_a_file_opens_as_tstar_opens_them() {
        let dir = std::env::temp_dir().join(format!("astrot-io-all-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let a = Image::from_planar(6, 4, 1, (0..24).map(|i| i as f32 / 23.0).collect()).expect("a");
        let b = Image::from_planar(6, 4, 3, (0..72).map(|i| 1.0 - i as f32 / 71.0).collect()).expect("b");
        // a FITS of two images: the primary and one extension
        let mut fits = astrot_fits::write_image_bytes(&a, SampleFormat::F32).expect("primary");
        fits.extend(astrot_fits::write_image_extension_bytes(&b, SampleFormat::F32).expect("extension"));
        let p = dir.join("two.fit");
        std::fs::write(&p, &fits).expect("written");
        let all = load_all_plan(&p).expect("read");
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].1.channels(), all[1].1.channels()), (1, 3));
        assert_eq!(all[1].1.data(), b.data());
        assert!(all.iter().all(|(name, _)| name.is_some()));
        // a FITS sequence (many frames of one geometry) opens its first frame only
        let mut seq = astrot_fits::write_image_bytes(&a, SampleFormat::F32).expect("frame 0");
        for _ in 0..10 {
            seq.extend(astrot_fits::write_image_extension_bytes(&a, SampleFormat::F32).expect("frame"));
        }
        let ps = dir.join("seq.fit");
        std::fs::write(&ps, &seq).expect("sequence");
        assert_eq!(load_all_plan(&ps).expect("sequence read").len(), 1);
        // a single image stays a single, unnamed one
        let p1 = dir.join("one.fit");
        save(&p1, &b, &SaveOptions::default()).expect("one");
        let one = load_all_plan(&p1).expect("one read");
        assert_eq!((one.len(), one[0].0.is_none(), one[0].1.channels()), (1, true, 3));
        // an XISF of two images, planar Float32 blocks after the header
        let blocks: Vec<Vec<u8>> = [&a, &b].iter().map(|img| img.data().iter().flat_map(|v| v.to_le_bytes()).collect()).collect();
        let header = |at: [usize; 2]| {
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><xisf version=\"1.0\" xmlns=\"http://www.pixinsight.com/xisf\">                 <Image geometry=\"6:4:1\" sampleFormat=\"Float32\" colorSpace=\"Gray\" bounds=\"0:1\" location=\"attachment:{}:{}\"/>                 <Image geometry=\"6:4:3\" sampleFormat=\"Float32\" colorSpace=\"RGB\" bounds=\"0:1\" location=\"attachment:{}:{}\"/></xisf>",
                at[0],
                blocks[0].len(),
                at[1],
                blocks[1].len()
            )
        };
        let base = 16 + header([1_000_000, 1_000_000]).len() + 64;
        let at = [base, base + blocks[0].len()];
        let h = header(at);
        let mut x = b"XISF0100".to_vec();
        x.extend((h.len() as u32).to_le_bytes());
        x.extend(0u32.to_le_bytes());
        x.extend(h.as_bytes());
        x.resize(base, 0);
        x.extend(&blocks[0]);
        x.extend(&blocks[1]);
        let px = dir.join("two.xisf");
        std::fs::write(&px, &x).expect("xisf");
        let all = load_all_plan(&px).expect("xisf read");
        assert_eq!(all.len(), 2);
        // the first row of the file is the top one: it is held last
        for (got, stored) in all.iter().map(|(_, img)| img).zip([&a, &b]) {
            let mut turned = stored.clone();
            flip_rows(&mut turned);
            assert_eq!(got.data(), turned.data());
        }
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    /// The first row of the pixels of an XISF, wherever its block starts.
    fn first_row(bytes: &[u8], w: usize) -> Vec<f32> {
        let text = String::from_utf8_lossy(bytes);
        let at: usize = text.split("attachment:").nth(1).unwrap().split(':').next().unwrap().parse().unwrap();
        bytes[at..at + 4 * w].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
    }

    /// Every format shows the picture the same way up, with its header where it has one.
    #[test]
    fn every_format_keeps_the_picture_upright() {
        let dir = std::env::temp_dir().join(format!("astrot-io-upright-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (16usize, 12usize);
        // dark at the bottom row, the first in memory; bright at the top
        let mut img = Image::from_planar(w, h, 3, (0..3 * w * h).map(|i| ((i % (w * h)) / w) as f32 / 11.0).collect()).unwrap();
        img.meta.set("OBJECT", astrot_core::CardValue::Str("M 42".into()), "");
        for held_top_down in [false, true] {
            let mut frame = img.clone();
            if held_top_down {
                flip_rows(&mut frame);
                frame.meta.display_top_down = true;
            }
            for name in ["a.fit", "a.xisf", "a.tif", "a.png", "a.jpg"] {
                let path = dir.join(name);
                save_as_shown(&path, &frame, &SaveOptions::default()).unwrap();
                let back = load(&path).unwrap();
                assert!(!back.meta.display_top_down && back.data()[0] < 0.1 && back.data()[(h - 1) * w] > 0.9, "{name} {held_top_down}");
                assert_eq!(back.meta.get_str("OBJECT").is_some(), matches!(name, "a.fit" | "a.xisf"), "{name}");
                let (_, _, rgba) = load_rgba(&path).unwrap();
                assert!(rgba[0] > 0.9, "{name}: from the top row");
            }
            // the first row of the file of an XISF is the top one, for the other programs
            assert!(first_row(&std::fs::read(dir.join("a.xisf")).unwrap(), w).iter().all(|v| *v == 1.0));
        }
        // a file of an older version starts from the bottom row and still opens upright
        let bytes = astrot_xisf::write_image_bytes(&img, SampleFormat::F32, XisfOptions::default()).unwrap();
        let mut before = bytes;
        let mut put = |new: &str, old: &str| {
            let at = before.windows(new.len()).position(|b| b == new.as_bytes()).unwrap();
            before[at..at + new.len()].copy_from_slice(format!("{old:<0$}", new.len()).as_bytes());
        };
        put("AstroT:RowOrder", "AstroT:Rows_old");
        put(&format!(">AstroT {}</Property>", env!("CARGO_PKG_VERSION")), " value=\"AstroT 1.3\"/>");
        std::fs::write(dir.join("old.xisf"), &before).unwrap();
        assert!(load(dir.join("old.xisf")).unwrap().data()[0] > 0.9, "the rows stay as stored");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_mosaic_keeps_its_colours_through_an_xisf() {
        let dir = std::env::temp_dir().join(format!("astrot-io-mosaic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for h in [6usize, 7] {
            let mut img = Image::filled(8, h, 1, 0.5).unwrap();
            img.meta.set("BAYERPAT", astrot_core::CardValue::Str("RGGB".into()), "");
            img.meta.set("ROWORDER", astrot_core::CardValue::Str("TOP-DOWN".into()), "");
            let path = dir.join("m.xisf");
            save(&path, &img, &SaveOptions::default()).unwrap();
            let back = load(&path).unwrap();
            // named from the top of the view, which is the last row in memory
            assert_eq!(back.meta.get_str("ROWORDER"), Some("BOTTOM-UP"));
            assert_eq!(back.meta.bayer_pattern(), Some(if h == 6 { "GBRG" } else { "RGGB" }));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn roundtrip_every_container() {
        let dir = std::env::temp_dir().join(format!("astrot-io-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let n = 9 * 5 * 3;
        let img = Image::from_planar(9, 5, 3, (0..n).map(|i| i as f32 / (n - 1) as f32).collect()).unwrap();
        for (name, sample, tol) in [
            ("a.fit", SampleFormat::F32, 0.0),
            ("a.xisf", SampleFormat::F32, 0.0),
            ("a.tif", SampleFormat::F32, 0.0),
            ("b.tif", SampleFormat::U16, 0.5 / 65535.0 + 1e-6),
            ("a.png", SampleFormat::U16, 0.5 / 65535.0 + 1e-6),
            ("b.png", SampleFormat::U8, 0.5 / 255.0 + 1e-6),
        ] {
            let p = dir.join(name);
            save(&p, &img, &SaveOptions { sample, ..Default::default() }).unwrap();
            let back = load_as_stored(&p).unwrap();
            assert_eq!((back.width(), back.height(), back.channels()), (9, 5, 3), "{name}");
            let err = img.data().iter().zip(back.data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(err <= tol, "{name}: {err}");
        }
        // every sample depth of the three astronomical containers, mono and colour: the values
        // come back within half a step of the depth (exactly for 32 and 64-bit float)
        for ext in ["fit", "tif", "xisf"] {
            for ch in [1usize, 3] {
                let n = 13 * 7 * ch;
                let img = Image::from_planar(13, 7, ch, (0..n).map(|i| (i as f32 * 0.618_034).fract()).collect()).unwrap();
                for (sample, tol) in [
                    (SampleFormat::U8, 0.5 / 255.0 + 1e-6),
                    (SampleFormat::U16, 0.5 / 65535.0 + 1e-6),
                    (SampleFormat::U32, 1e-6),
                    (SampleFormat::F16, 1e-3),
                    (SampleFormat::F32, 0.0),
                    (SampleFormat::F64, 0.0),
                ] {
                    let p = dir.join(format!("m{ch}_{sample:?}.{ext}"));
                    let saved = save(&p, &img, &SaveOptions { sample, ..Default::default() });
                    // FITS has no 16-bit float BITPIX: the writer says so instead of writing
                    // another depth
                    if ext == "fit" && sample == SampleFormat::F16 {
                        assert!(saved.is_err(), "FITS Float16 refused");
                        continue;
                    }
                    let Ok(()) = saved else {
                        panic!("{ext} {sample:?} x{ch}: not written: {saved:?}");
                    };
                    let back = load_as_stored(&p).unwrap_or_else(|e| panic!("{ext} {sample:?} x{ch}: not read: {e}"));
                    assert_eq!((back.width(), back.height(), back.channels()), (13, 7, ch), "{ext} {sample:?}");
                    let err = img.data().iter().zip(back.data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                    assert!(err <= tol, "{ext} {sample:?} x{ch}: {err}");
                }
            }
        }
        // magic-byte detection without extension
        let p = dir.join("noext");
        save(&p, &img, &SaveOptions { format: Some(FileFormat::Xisf), ..Default::default() }).unwrap();
        assert_eq!(detect(&p), Some(FileFormat::Xisf));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The strips compressed on every core give the file the encoder of the library writes.
    #[test]
    fn a_deflated_tiff_has_the_bytes_of_the_library() {
        use tiff::encoder::{Compression, DeflateLevel, TiffEncoder, colortype::RGB16};
        let (w, h) = (700u32, 900u32);
        let data: Vec<u16> = (0..w * h * 3).map(|i| (i.wrapping_mul(2_654_435_761) >> 22) as u16).collect();
        let write = |library: bool| {
            let mut file = std::io::Cursor::new(Vec::new());
            let enc = TiffEncoder::new(&mut file).unwrap();
            let mut enc = if library { enc.with_compression(Compression::Deflate(DeflateLevel::Balanced)) } else { enc };
            tiff_put::<_, RGB16>(&mut enc, w, h, &data, Some("a description"), Some(&[7u8; 200]), !library).unwrap();
            file.into_inner()
        };
        assert!(write(true) == write(false));
    }

    #[test]
    fn a_large_tiff_stack_is_within_the_limits() {
        // 6000 x 4000 in three channels of 32 bits: 288 MB.
        let limits = tiff_limits(240_000_000);
        assert!(limits.decoding_buffer_size > 6000 * 4000 * 3 * 4 && limits.intermediate_buffer_size > 6000 * 4000 * 3 * 4);
        // A tiny file does not ask for gigabytes.
        assert!(tiff_limits(1000).decoding_buffer_size <= 256 * 1024 * 1024);
    }

    /// A large file is unpacked strip by strip on every core, a small one is not: same samples.
    #[test]
    fn a_tiff_read_in_strips_holds_the_samples_written() {
        let dir = std::env::temp_dir().join(format!("astrot_tiff_strips_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (w, h, c) in [(1031, 1021, 1), (700, 523, 3), (90, 41, 3)] {
            let data: Vec<f32> = (0..w * h * c).map(|i| (i * 7919 % 65521) as f32 / 65535.0).collect();
            let img = Image::from_planar(w, h, c, data).unwrap();
            for (sample, tiff_deflate) in [(SampleFormat::F32, false), (SampleFormat::F32, true), (SampleFormat::U16, true)] {
                let path = dir.join("t.tif");
                save(&path, &img, &SaveOptions { sample, tiff_deflate, ..Default::default() }).unwrap();
                let back = read_tiff(&path).unwrap();
                let worst = back.data().iter().zip(img.data()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
                assert!(back.channels() == c && worst < 1e-6, "{w}x{h}x{c} {sample:?} {worst}");
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
