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

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The policy above is about production code: a test that cannot fail loudly is not a test.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable, clippy::approx_constant))]
// The element loops run on every core through `parx`, which indexes rows by position.
#![allow(clippy::needless_range_loop)]

pub mod avi;
mod exif;
pub mod export;
pub mod jpeg;
pub mod jpeg_turbo;
pub mod raw;
pub mod ser;

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

use astrot_core::{Error, Image, Result, SampleFormat};

pub use astrot_xisf::{Codec as XisfCodec, WriteOptions as XisfOptions};

use astrot_par as parx;
pub mod zipread;

/// Supported container formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileFormat {
    Fits,
    Xisf,
    Tiff,
    Png,
    Jpeg,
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
        }
    }

    /// Format from a file extension (case-insensitive).
    pub fn from_extension(ext: &str) -> Option<Self> {
        Some(match ext.to_ascii_lowercase().as_str() {
            "fit" | "fits" | "fts" => Self::Fits,
            "xisf" => Self::Xisf,
            "tif" | "tiff" => Self::Tiff,
            "png" => Self::Png,
            "jpg" | "jpeg" => Self::Jpeg,
            _ => return None,
        })
    }
}

/// Detect the format from the extension, falling back to magic bytes.
pub fn detect(path: &Path) -> Option<FileFormat> {
    if let Some(f) = path.extension().and_then(|e| e.to_str()).and_then(FileFormat::from_extension) {
        return Some(f);
    }
    let mut head = [0u8; 8];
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
    };
    img.meta.history.clear();
    Ok(img)
}

/// the engine `INV_USHRT_MAX_SINGLE` (decimal literal of `src/core/the engine.h`).
const INV_USHRT_MAX_SINGLE: f32 = 0.000_015_259_022;
/// the engine `INV_UCHAR_MAX_SINGLE`.
const INV_UCHAR_MAX_SINGLE: f32 = 0.003_921_568_6;

/// Load an image the way the engine does (`read_fits_with_convert`): FITS integer data scaled
/// to [0, 1] (signed 16-bit shifted by 32768 first) and float data kept as stored unless the
/// `DATAMAX` keyword exceeds 10, in which case it is divided by 65535 ("Normalizing input data
/// to our float range [0, 1]"). [`load`] applies TStar's rule instead (float data whose
/// maximum looks like 8 or 16-bit ADU is normalised). Other formats load as with [`load`].
pub fn load_plan(path: impl AsRef<Path>) -> Result<Image> {
    load_plan_with(path, raw::RawOptions::default())
}

/// A snapshot of a workspace project read back as it was in memory: a float FITS whose samples
/// keep their range (no normalisation), like TStar's `.tsnap` buffers.
pub fn load_snapshot(path: impl AsRef<Path>) -> Result<Image> {
    astrot_fits::read_image(path.as_ref(), astrot_fits::ReadOptions { raw_values: true, ..Default::default() })
}

/// [`load_plan`] with explicit RAW decoder options; every other format ignores them.
pub fn load_plan_with(path: impl AsRef<Path>, raw_opts: raw::RawOptions) -> Result<Image> {
    let path = path.as_ref();
    if detect(path) != Some(FileFormat::Fits) {
        return load_with(path, raw_opts);
    }
    let _ = ();
    let mut img = astrot_fits::read_image(path, astrot_fits::ReadOptions { raw_values: true, ..Default::default() })?;
    let datamax = img.meta.get_f64("DATAMAX").unwrap_or(0.0);
    match img.meta.source_format {
        Some(SampleFormat::U8) => img.map_inplace(|v| v * INV_UCHAR_MAX_SINGLE),
        Some(SampleFormat::U16) => img.map_inplace(|v| v * INV_USHRT_MAX_SINGLE),
        Some(SampleFormat::I16) => img.map_inplace(|v| (32768.0 + v) * INV_USHRT_MAX_SINGLE),
        Some(SampleFormat::F32 | SampleFormat::F64) => {
            if datamax > 10.0 {
                img.map_inplace(|v| v * INV_USHRT_MAX_SINGLE);
            }
        }
        // 32-bit integers: TStar's rule (the engine's `convert_data_float` is not reproduced here).
        _ => return load(path),
    }
    img.meta.history.clear();
    Ok(img)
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
    /// JPEG: quality 10..100; TStar's Save dialog writes JPEG at quality 100.
    pub jpeg_quality: u8,
    /// TIFF: Adobe Deflate compression (the engine `-deflate`).
    pub tiff_deflate: bool,
    /// TIFF: ImageDescription text (AstroTIFF header with the engine `-astro`).
    pub tiff_description: Option<String>,
    /// Write the rows in reverse order (the engine-frame exports, see `Metadata::display_top_down`).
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
                astrot_fits::tilecomp::write_zimage_image(path, img, opts.sample, plan)
            } else {
                astrot_fits::write_image_checksum(path, img, opts.sample, opts.fits_checksum)
            }
        }
        FileFormat::Xisf => astrot_xisf::write_image(path, img, opts.sample, opts.xisf),
        FileFormat::Tiff => write_tiff(path, img, opts),
        FileFormat::Png => write_png(path, img, opts.sample),
        FileFormat::Jpeg => {
            let bytes = export::jpeg_bytes(img, opts.jpeg_quality, false)?;
            std::fs::write(path, bytes).map_err(|e| Error::io(path, e))
        }
    }
}

/// Reverse the row order of every channel in place.
pub fn flip_rows(img: &mut Image) {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let data = img.data_mut();
    for ch in 0..c {
        let plane = &mut data[ch * w * h..(ch + 1) * w * h];
        for y in 0..h / 2 {
            let (top, bottom) = plane.split_at_mut((h - 1 - y) * w);
            top[y * w..(y + 1) * w].swap_with_slice(&mut bottom[..w]);
        }
    }
}

fn tiff_err(e: tiff::TiffError) -> Error {
    Error::format("TIFF", e.to_string())
}

fn read_tiff(path: &Path) -> Result<Image> {
    use tiff::ColorType;
    use tiff::decoder::{Decoder, DecodingResult, Limits};
    let f = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut dec = Decoder::new(BufReader::new(f)).map_err(tiff_err)?.with_limits(Limits::default());
    let (w, h) = dec.dimensions().map_err(tiff_err)?;
    let ct = dec.colortype().map_err(tiff_err)?;
    let spp = match ct {
        ColorType::Gray(_) => 1,
        ColorType::GrayA(_) => 2,
        ColorType::RGB(_) => 3,
        ColorType::RGBA(_) => 4,
        other => return Err(Error::unsupported("read TIFF", format!("colour type {other:?}"))),
    };
    let (vals, fmt): (Vec<f32>, SampleFormat) = match dec.read_image().map_err(tiff_err)? {
        DecodingResult::U8(v) => (crate::parx::map_collect(&v[..], |&x| f32::from(x) / 255.0), SampleFormat::U8),
        DecodingResult::U16(v) => (crate::parx::map_collect(&v[..], |&x| f32::from(x) / 65535.0), SampleFormat::U16),
        DecodingResult::U32(v) => (crate::parx::map_collect(&v[..], |&x| (f64::from(x) / 4_294_967_295.0) as f32), SampleFormat::U32),
        DecodingResult::F32(v) => (v, SampleFormat::F32),
        DecodingResult::F64(v) => (crate::parx::map_collect(&v[..], |&x| x as f32), SampleFormat::F64),
        _ => return Err(Error::unsupported("read TIFF", "sample type")),
    };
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
    let interleaved = Image::from_interleaved(w as usize, h as usize, spp, &vals)?;
    // Drop alpha: astronomy pipelines work on colour planes only.
    let keep = if spp == 2 {
        1
    } else if spp == 4 {
        3
    } else {
        spp
    };
    let np = interleaved.pixel_count();
    let mut img = Image::from_planar(w as usize, h as usize, keep, interleaved.data()[..np * keep].to_vec())?;
    img.meta.source_format = Some(fmt);
    img.meta.display_top_down = true;
    if let Some(profile) = profile.filter(|bytes| !bytes.is_empty()) {
        img.meta.icc_profile = Some(profile);
    }
    Ok(img)
}

fn write_tiff(path: &Path, img: &Image, opts: &SaveOptions) -> Result<()> {
    use tiff::encoder::{Compression, DeflateLevel, TiffEncoder, colortype};
    if img.channels() != 1 && img.channels() != 3 {
        return Err(Error::unsupported("write TIFF", "only 1 or 3 channels"));
    }
    let tmp = path.with_extension("astrot-tmp");
    let f = File::create(&tmp).map_err(|e| Error::io(path, e))?;
    let mut enc = TiffEncoder::new(BufWriter::new(f)).map_err(tiff_err)?;
    if opts.tiff_deflate {
        enc = enc.with_compression(Compression::Deflate(DeflateLevel::Balanced));
    }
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
                tiff_put::<_, colortype::RGB8>(&mut enc, w, h, &d, desc, profile)
            } else {
                tiff_put::<_, colortype::Gray8>(&mut enc, w, h, &d, desc, profile)
            }
        }
        SampleFormat::U16 | SampleFormat::I16 => {
            let d: Vec<u16> = crate::parx::map_collect(&inter[..], |&v| q(v, 65535.0) as u16);
            if rgb {
                tiff_put::<_, colortype::RGB16>(&mut enc, w, h, &d, desc, profile)
            } else {
                tiff_put::<_, colortype::Gray16>(&mut enc, w, h, &d, desc, profile)
            }
        }
        // TStar `SimpleTiffWriter::Format_uint32` (32-bit Integer save choice).
        SampleFormat::U32 | SampleFormat::I32 => {
            let q32 = |v: f32| if v.is_nan() { 0 } else { (f64::from(v) * 4_294_967_295.0).round().clamp(0.0, 4_294_967_295.0) as u32 };
            let d: Vec<u32> = crate::parx::map_collect(&inter[..], |&v| q32(v));
            if rgb {
                tiff_put::<_, colortype::RGB32>(&mut enc, w, h, &d, desc, profile)
            } else {
                tiff_put::<_, colortype::Gray32>(&mut enc, w, h, &d, desc, profile)
            }
        }
        _ => {
            if rgb {
                tiff_put::<_, colortype::RGB32Float>(&mut enc, w, h, &inter, desc, profile)
            } else {
                tiff_put::<_, colortype::Gray32Float>(&mut enc, w, h, &inter, desc, profile)
            }
        }
    }?;
    drop(enc);
    std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
}

/// Write an uncompressed TIFF from samples that are already 16-bit words.
///
/// `save` rounds `v * 65535`; the external AI tools of TStar are fed by `SimpleTiffWriter`,
/// which truncates instead, so the callers that have to match it pass the words it computes.
pub fn write_tiff_words(path: &Path, width: usize, height: usize, channels: usize, words: &[u16]) -> Result<()> {
    use tiff::encoder::{TiffEncoder, colortype};
    if channels != 1 && channels != 3 {
        return Err(Error::unsupported("write TIFF", "only 1 or 3 channels"));
    }
    if words.len() != width * height * channels {
        return Err(Error::unsupported("write TIFF", "sample count does not match the dimensions"));
    }
    let tmp = path.with_extension("astrot-tmp");
    let f = File::create(&tmp).map_err(|e| Error::io(path, e))?;
    let mut enc = TiffEncoder::new(BufWriter::new(f)).map_err(tiff_err)?;
    let (w, h) = (width as u32, height as u32);
    let r = if channels == 3 {
        tiff_put::<_, colortype::RGB16>(&mut enc, w, h, words, None, None)
    } else {
        tiff_put::<_, colortype::Gray16>(&mut enc, w, h, words, None, None)
    };
    r?;
    drop(enc);
    std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
}

/// One TIFF image with the Software tag and an optional ImageDescription.
fn tiff_put<W: std::io::Write + std::io::Seek, C: tiff::encoder::colortype::ColorType>(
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
    use tiff::tags::Tag;
    let mut im = enc.new_image::<C>(w, h).map_err(tiff_err)?;
    im.encoder().write_tag(Tag::Software, concat!("AstroT v", env!("CARGO_PKG_VERSION"))).map_err(tiff_err)?;
    if let Some(d) = description {
        im.encoder().write_tag(Tag::ImageDescription, d).map_err(tiff_err)?;
    }
    if let Some(bytes) = profile {
        im.encoder().write_tag(Tag::IccProfile, bytes).map_err(tiff_err)?;
    }
    im.write_data(data).map_err(tiff_err)
}

fn read_png(path: &Path) -> Result<Image> {
    let f = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut dec = png::Decoder::new(BufReader::new(f));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut reader = dec.read_info().map_err(|e| Error::format("PNG", e.to_string()))?;
    // The `iCCP` chunk: the profile of the picture, kept with the samples.
    let icc = reader.info().icc_profile.as_ref().map(|p| p.to_vec()).filter(|p| p.len() >= 128);
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| Error::format("PNG", e.to_string()))?;
    let spp = info.color_type.samples();
    let (w, h) = (info.width as usize, info.height as usize);
    let (vals, fmt): (Vec<f32>, SampleFormat) = match info.bit_depth {
        png::BitDepth::Sixteen => (
            buf[..info.buffer_size()].chunks_exact(2).map(|c| f32::from(u16::from_be_bytes([c[0], c[1]])) / 65535.0).collect(),
            SampleFormat::U16,
        ),
        _ => (buf[..info.buffer_size()].iter().map(|&b| f32::from(b) / 255.0).collect(), SampleFormat::U8),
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

/// Load a raster with its alpha channel: width, height and `width * height * 4` interleaved
/// samples of red, green, blue and alpha in `0..=1`. Formats without an alpha channel load
/// through [`load`] and take an opaque alpha.
pub fn load_rgba(path: impl AsRef<Path>) -> Result<(usize, usize, Vec<f32>)> {
    let path = path.as_ref();
    if detect(path) == Some(FileFormat::Png) {
        let f = File::open(path).map_err(|e| Error::io(path, e))?;
        let mut dec = png::Decoder::new(BufReader::new(f));
        dec.set_transformations(png::Transformations::EXPAND);
        let mut reader = dec.read_info().map_err(|e| Error::format("PNG", e.to_string()))?;
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).map_err(|e| Error::format("PNG", e.to_string()))?;
        let (w, h) = (info.width as usize, info.height as usize);
        let spp = info.color_type.samples();
        let scale = if info.bit_depth == png::BitDepth::Sixteen { 65535.0 } else { 255.0 };
        let raw: Vec<f32> = match info.bit_depth {
            png::BitDepth::Sixteen => {
                buf[..info.buffer_size()].chunks_exact(2).map(|c| f32::from(u16::from_be_bytes([c[0], c[1]])) / scale).collect()
            }
            _ => buf[..info.buffer_size()].iter().map(|&b| f32::from(b) / scale).collect(),
        };
        let mut out = vec![0.0f32; w * h * 4];
        for i in 0..w * h {
            let px = &raw[i * spp..(i + 1) * spp];
            let (r, g, b, a) = match spp {
                1 => (px[0], px[0], px[0], 1.0),
                2 => (px[0], px[0], px[0], px[1]),
                3 => (px[0], px[1], px[2], 1.0),
                _ => (px[0], px[1], px[2], px[3]),
            };
            out[i * 4..i * 4 + 4].copy_from_slice(&[r, g, b, a]);
        }
        return Ok((w, h, out));
    }
    let img = load(path)?;
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    let mut out = vec![1.0f32; w * h * 4];
    for i in 0..w * h {
        for c in 0..ch.min(3) {
            out[i * 4 + c] = img.data()[c * w * h + i];
        }
        if ch == 1 {
            out[i * 4 + 1] = out[i * 4];
            out[i * 4 + 2] = out[i * 4];
        }
    }
    Ok((w, h, out))
}

/// Write a raster with an alpha channel (eight bit PNG, straight alpha), for a signature.
pub fn write_png_rgba(path: impl AsRef<Path>, width: usize, height: usize, data: &[f32]) -> Result<()> {
    let path = path.as_ref();
    if width == 0 || height == 0 || data.len() < width * height * 4 {
        return Err(Error::param("write PNG", "the raster does not hold four samples per pixel"));
    }
    let f = File::create(path).map_err(|e| Error::io(path, e))?;
    let mut enc = png::Encoder::new(BufWriter::new(f), width as u32, height as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| Error::format("PNG", e.to_string()))?;
    let q = |v: f32| if v.is_nan() { 0u8 } else { (v * 255.0).round().clamp(0.0, 255.0) as u8 };
    let bytes: Vec<u8> = data[..width * height * 4].iter().map(|&v| q(v)).collect();
    w.write_image_data(&bytes).map_err(|e| Error::format("PNG", e.to_string()))?;
    w.finish().map_err(|e| Error::format("PNG", e.to_string()))
}

fn write_png(path: &Path, img: &Image, sample: SampleFormat) -> Result<()> {
    let ct = match img.channels() {
        1 => png::ColorType::Grayscale,
        3 => png::ColorType::Rgb,
        _ => return Err(Error::unsupported("write PNG", "only 1 or 3 channels")),
    };
    let tmp = path.with_extension("astrot-tmp");
    let f = File::create(&tmp).map_err(|e| Error::io(path, e))?;
    let sixteen = matches!(sample, SampleFormat::U16 | SampleFormat::I16);
    // The profile of the frame goes into an `iCCP` chunk, so the file keeps its colour.
    let mut info = png::Info::with_size(img.width() as u32, img.height() as u32);
    info.color_type = ct;
    info.bit_depth = if sixteen { png::BitDepth::Sixteen } else { png::BitDepth::Eight };
    info.icc_profile = img.meta.icc_profile.as_deref().filter(|p| p.len() >= 128).map(|p| std::borrow::Cow::Owned(p.to_vec()));
    let enc = png::Encoder::with_info(BufWriter::new(f), info).map_err(|e| Error::format("PNG", e.to_string()))?;
    let mut w = enc.write_header().map_err(|e| Error::format("PNG", e.to_string()))?;
    let inter = img.to_interleaved();
    let q = |v: f32, m: f32| if v.is_nan() { 0.0 } else { (v * m).round().clamp(0.0, m) };
    let bytes: Vec<u8> = if sixteen {
        inter.iter().flat_map(|&v| (q(v, 65535.0) as u16).to_be_bytes()).collect()
    } else {
        crate::parx::map_collect(&inter[..], |&v| q(v, 255.0) as u8)
    };
    w.write_image_data(&bytes).map_err(|e| Error::format("PNG", e.to_string()))?;
    w.finish().map_err(|e| Error::format("PNG", e.to_string()))?;
    std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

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
            let back = load(&path).expect("the TIFF is read");
            assert_eq!(back.meta.icc_profile.as_deref(), Some(profile.as_slice()), "{name}: the profile comes back byte for byte");
            // The samples are the ones written, without a conversion through the profile.
            let tolerance = if sample == SampleFormat::U16 { 0.5 / 65535.0 + 1e-6 } else { 0.0 };
            let error = img.data().iter().zip(back.data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(error <= tolerance, "{name}: {error}");
        }
        // A frame without a profile does not invent one.
        img.meta.icc_profile = None;
        let path = dir.join("none.tif");
        save(&path, &img, &SaveOptions::default()).expect("the TIFF is written");
        assert!(load(&path).expect("the TIFF is read").meta.icc_profile.is_none());
        std::fs::remove_dir_all(&dir).expect("the temporary directory is removed");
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
            let back = load(&p).unwrap();
            assert_eq!((back.width(), back.height(), back.channels()), (9, 5, 3), "{name}");
            let err = img.data().iter().zip(back.data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(err <= tol, "{name}: {err}");
        }
        // magic-byte detection without extension
        let p = dir.join("noext");
        save(&p, &img, &SaveOptions { format: Some(FileFormat::Xisf), ..Default::default() }).unwrap();
        assert_eq!(detect(&p), Some(FileFormat::Xisf));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
