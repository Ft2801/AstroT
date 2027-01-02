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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod solution;

use std::io::Read;
use std::path::Path;

use astrot_core::{Card, CardValue, Error, Image, MAX_CHANNELS, MAX_DIMENSION, Metadata, Result, SampleFormat};
use astrot_par as parx;
use base64::Engine as _;
use quick_xml::events::{BytesStart, Event};

const SIGNATURE: &[u8; 8] = b"XISF0100";
const FMT: &str = "XISF";

/// Compression codec for writing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Codec {
    #[default]
    None,
    Zlib,
    Lz4,
}

/// Writer options.
#[derive(Debug, Clone, Copy, Default)]
pub struct WriteOptions {
    pub codec: Codec,
    /// Byte-shuffle before compressing (improves ratio on float data).
    pub shuffle: bool,
}

#[derive(Debug, Default, Clone)]
struct BlockRef {
    location: String,
    compression: Option<String>,
    embedded: Option<String>,
}

/// What the names of the properties of the astrometric solution begin with.
const SOLUTION: &str = "PCL:AstrometricSolution:";

/// The property that tells the files of AstroT whose first row is the top one.
const ROW_ORDER: &str = "AstroT:RowOrder";

#[derive(Debug, Default)]
struct ImageHeader {
    width: usize,
    height: usize,
    channels: usize,
    sample_format: String,
    /// The samples are stored with their highest byte first.
    big_endian: bool,
    planar: bool,
    color_space: String,
    block: BlockRef,
    cards: Vec<Card>,
    properties: Vec<(String, String, String)>,
    /// The numbers of the astrometric solution, by the last parts of their names.
    solution: Vec<(String, BlockRef)>,
    icc: Option<BlockRef>,
    /// The values a float sample runs between.
    bounds: Option<(f64, f64)>,
    /// The mosaic of the `ColorFilterArray` element, from the top row.
    mosaic: Option<String>,
}

fn attr(e: &BytesStart<'_>, name: &str) -> Option<String> {
    e.attributes().flatten().find(|a| a.key.as_ref() == name.as_bytes()).and_then(|a| a.unescape_value().ok()).map(|v| v.into_owned())
}

fn parse_fits_value(v: &str) -> CardValue {
    let t = v.trim();
    if let Some(inner) = t.strip_prefix('\'') {
        let inner = inner.strip_suffix('\'').unwrap_or(inner);
        return CardValue::Str(inner.replace("''", "'").trim_end().to_string());
    }
    match t {
        "" => CardValue::None,
        "T" => CardValue::Logical(true),
        "F" => CardValue::Logical(false),
        _ => {
            if let Ok(i) = t.parse::<i64>() {
                CardValue::Int(i)
            } else if let Ok(f) = t.replace(['D', 'd'], "E").parse::<f64>() {
                CardValue::Real(f)
            } else {
                CardValue::Str(t.to_string())
            }
        }
    }
}

fn format_fits_value(v: &CardValue) -> String {
    match v {
        CardValue::None => String::new(),
        CardValue::Logical(b) => if *b { "T" } else { "F" }.to_string(),
        CardValue::Int(i) => i.to_string(),
        CardValue::Real(f) => {
            let mut s = format!("{f}");
            if !s.contains('.') && !s.contains('e') && f.is_finite() {
                s.push('.');
            }
            s.replace('e', "E")
        }
        CardValue::Str(s) => format!("'{}'", s.replace('\'', "''")),
    }
}

fn parse_header(xml: &str, index: usize) -> Result<ImageHeader> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut current: Option<ImageHeader> = None;
    let mut seen = 0usize;
    let mut in_data = false;
    let mut in_property: Option<(String, String)> = None;
    // The text that follows is the block of the last number of the solution.
    let mut in_solution = false;
    let mut embedded_text = String::new();
    // An `inline` block keeps its data as the text of its own element: the image, or its profile.
    let mut in_icc = false;
    let mut inline_text = String::new();
    let mut icc_text = String::new();
    // How deep the reader is inside the image.
    let mut depth = 0usize;
    loop {
        let ev = reader.read_event().map_err(|e| Error::format(FMT, format!("XML: {e}")))?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let is_empty = matches!(ev, Event::Empty(_));
                if current.is_some() && !is_empty {
                    depth += 1;
                }
                let name = e.local_name();
                match name.as_ref() {
                    b"Image" if current.is_none() => {
                        if seen == index {
                            let geometry = attr(e, "geometry").ok_or_else(|| Error::format(FMT, "Image without geometry"))?;
                            let dims: Vec<usize> = geometry.split(':').map(|p| p.trim().parse().unwrap_or(0)).collect();
                            let (w, h, c) = match dims.as_slice() {
                                [w, h] => (*w, *h, 1),
                                [w, h, c] => (*w, *h, *c),
                                _ => return Err(Error::format(FMT, format!("unsupported geometry {geometry}"))),
                            };
                            if w == 0 || h == 0 || c == 0 || w > MAX_DIMENSION || h > MAX_DIMENSION || c > MAX_CHANNELS {
                                return Err(Error::format(FMT, format!("invalid geometry {geometry}")));
                            }
                            current = Some(ImageHeader {
                                width: w,
                                height: h,
                                channels: c,
                                sample_format: attr(e, "sampleFormat").unwrap_or_default(),
                                big_endian: attr(e, "byteOrder").is_some_and(|o| o.trim().eq_ignore_ascii_case("big")),
                                planar: attr(e, "pixelStorage").map(|s| s != "Normal").unwrap_or(true),
                                color_space: attr(e, "colorSpace").unwrap_or_else(|| "Gray".into()),
                                block: BlockRef {
                                    location: attr(e, "location").unwrap_or_default(),
                                    compression: attr(e, "compression"),
                                    embedded: None,
                                },
                                bounds: attr(e, "bounds").and_then(|b| {
                                    let (lo, hi) = b.split_once(':')?;
                                    let (lo, hi) = (lo.trim().parse::<f64>().ok()?, hi.trim().parse::<f64>().ok()?);
                                    (hi > lo && (lo, hi) != (0.0, 1.0)).then_some((lo, hi))
                                }),
                                ..Default::default()
                            });
                            if is_empty {
                                break;
                            }
                        }
                        seen += 1;
                    }
                    b"FITSKeyword" => {
                        if let Some(img) = current.as_mut() {
                            let key = attr(e, "name").unwrap_or_default().to_ascii_uppercase();
                            let value = attr(e, "value").unwrap_or_default();
                            let comment = attr(e, "comment").unwrap_or_default();
                            let value = if key == "COMMENT" || key == "HISTORY" { CardValue::None } else { parse_fits_value(&value) };
                            let comment = if matches!(value, CardValue::None) && comment.is_empty() {
                                attr(e, "value").unwrap_or_default()
                            } else {
                                comment
                            };
                            img.cards.push(Card { key, value, comment });
                        }
                    }
                    b"Property" => {
                        if let Some(img) = current.as_mut() {
                            let id = attr(e, "id").unwrap_or_default();
                            let ty = attr(e, "type").unwrap_or_default();
                            let location = attr(e, "location");
                            if let (Some(part), Some(location)) = (id.strip_prefix(SOLUTION), &location) {
                                in_solution = !is_empty;
                                let block = BlockRef { location: location.clone(), compression: attr(e, "compression"), embedded: None };
                                img.solution.push((part.to_string(), block));
                            }
                            match attr(e, "value") {
                                Some(v) => img.properties.push((id, ty, v)),
                                None if location.is_some() => img.properties.push((id, ty, "<data block>".into())),
                                None if !is_empty => in_property = Some((id, ty)),
                                None => img.properties.push((id, ty, String::new())),
                            }
                        }
                    }
                    b"ColorFilterArray" => {
                        if let Some(img) = current.as_mut() {
                            img.mosaic = attr(e, "pattern").map(|p| p.trim().to_ascii_uppercase()).filter(|p| matches!(p.len(), 4 | 36));
                        }
                    }
                    b"ICCProfile" => {
                        if let Some(img) = current.as_mut() {
                            in_icc = !is_empty;
                            icc_text.clear();
                            img.icc = Some(BlockRef {
                                location: attr(e, "location").unwrap_or_default(),
                                compression: attr(e, "compression"),
                                embedded: None,
                            });
                        }
                    }
                    b"Data" if current.is_some() && !is_empty => {
                        in_data = true;
                        embedded_text.clear();
                    }
                    _ => {}
                }
            }
            Event::Text(t) => {
                let s = t.unescape().map_err(|e| Error::format(FMT, format!("XML text: {e}")))?;
                if in_data {
                    embedded_text.push_str(&s);
                } else if in_solution {
                    if let Some((_, block)) = current.as_mut().and_then(|img| img.solution.last_mut()) {
                        block.embedded.get_or_insert_default().push_str(&s);
                    }
                } else if let (Some((id, ty)), Some(img)) = (in_property.take(), current.as_mut()) {
                    img.properties.push((id, ty, s.trim().to_string()));
                } else if in_icc {
                    icc_text.push_str(&s);
                } else if current.is_some() && depth == 0 {
                    inline_text.push_str(&s);
                }
            }
            Event::End(ref e) => {
                match e.local_name().as_ref() {
                    b"Data" => {
                        in_data = false;
                        if in_icc {
                            icc_text = std::mem::take(&mut embedded_text);
                        } else if in_solution {
                            if let Some((_, block)) = current.as_mut().and_then(|img| img.solution.last_mut()) {
                                block.embedded = Some(std::mem::take(&mut embedded_text));
                            }
                        } else if let Some(img) = current.as_mut()
                            && img.block.location.starts_with("embedded")
                            && img.block.embedded.is_none()
                        {
                            img.block.embedded = Some(std::mem::take(&mut embedded_text));
                        }
                    }
                    b"Property" => {
                        in_solution = false;
                        if let (Some((id, ty)), Some(img)) = (in_property.take(), current.as_mut()) {
                            img.properties.push((id, ty, String::new()));
                        }
                    }
                    b"ICCProfile" => {
                        in_icc = false;
                        if let Some(icc) = current.as_mut().and_then(|img| img.icc.as_mut()) {
                            icc.embedded = Some(std::mem::take(&mut icc_text));
                        }
                    }
                    b"Image" if current.is_some() && depth == 0 => {
                        if let Some(img) = current.as_mut().filter(|img| img.block.location.starts_with("inline")) {
                            img.block.embedded = Some(std::mem::take(&mut inline_text));
                        }
                        break;
                    }
                    _ => {}
                }
                depth = depth.saturating_sub(1);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    current.ok_or_else(|| Error::format(FMT, format!("no <Image> with index {index}")))
}

fn unshuffle(data: &[u8], item: usize) -> Vec<u8> {
    if item <= 1 || data.len() < item {
        return data.to_vec();
    }
    let n = data.len() / item;
    let tail = n * item;
    let mut out = vec![0u8; data.len()];
    let threads = astrot_core::host::cores().min(32);
    let per = n.div_ceil(threads).max(1 << 16);
    if n <= per || threads <= 1 {
        for (i, px) in out[..tail].chunks_exact_mut(item).enumerate() {
            for (j, dst) in px.iter_mut().enumerate() {
                *dst = data[j * n + i];
            }
        }
    } else {
        std::thread::scope(|scope| {
            for (k, block) in out[..tail].chunks_mut(per * item).enumerate() {
                scope.spawn(move || {
                    let first = k * per;
                    for (idx, px) in block.chunks_exact_mut(item).enumerate() {
                        let i = first + idx;
                        for (j, dst) in px.iter_mut().enumerate() {
                            *dst = data[j * n + i];
                        }
                    }
                });
            }
        });
    }
    out[tail..].copy_from_slice(&data[tail..]);
    out
}

fn shuffle(data: &[u8], item: usize) -> Vec<u8> {
    if item <= 1 || data.len() < item {
        return data.to_vec();
    }
    let n = data.len() / item;
    let tail = n * item;
    let mut out = vec![0u8; data.len()];
    let threads = astrot_core::host::cores().min(32);
    let per = n.div_ceil((threads / item).max(1)).max(1 << 16);
    if n <= per || threads <= 1 {
        for (j, plane) in out[..tail].chunks_exact_mut(n).enumerate() {
            for (i, dst) in plane.iter_mut().enumerate() {
                *dst = data[i * item + j];
            }
        }
    } else {
        std::thread::scope(|scope| {
            for (j, plane) in out[..tail].chunks_exact_mut(n).enumerate() {
                for (k, block) in plane.chunks_mut(per).enumerate() {
                    scope.spawn(move || {
                        let first = k * per;
                        for (idx, dst) in block.iter_mut().enumerate() {
                            *dst = data[(first + idx) * item + j];
                        }
                    });
                }
            }
        });
    }
    out[tail..].copy_from_slice(&data[tail..]);
    out
}

fn decompress(raw: &[u8], spec: &str, max_out: usize) -> Result<Vec<u8>> {
    let parts: Vec<&str> = spec.split(':').collect();
    let codec = parts.first().copied().unwrap_or("");
    let usize_of = |s: Option<&&str>| s.and_then(|v| v.trim().parse::<usize>().ok());
    let size = usize_of(parts.get(1)).ok_or_else(|| Error::format(FMT, format!("bad compression attribute {spec}")))?;
    if size > max_out {
        return Err(Error::format(FMT, "declared uncompressed size exceeds the image size"));
    }
    let (base, shuffled) = match codec.strip_suffix("+sh") {
        Some(b) => (b, true),
        None => (codec, false),
    };
    let mut out = match base {
        "zlib" => {
            let mut v = Vec::with_capacity(size);
            flate2::read::ZlibDecoder::new(raw)
                .take(size as u64)
                .read_to_end(&mut v)
                .map_err(|e| Error::format(FMT, format!("zlib: {e}")))?;
            v
        }
        "lz4" | "lz4hc" => lz4_flex::block::decompress(raw, size).map_err(|e| Error::format(FMT, format!("lz4: {e}")))?,
        "zstd" => {
            let mut dec = ruzstd::decoding::StreamingDecoder::new(raw).map_err(|e| Error::format(FMT, format!("zstd: {e}")))?;
            let mut v = Vec::with_capacity(size);
            (&mut dec).take(size as u64).read_to_end(&mut v).map_err(|e| Error::format(FMT, format!("zstd: {e}")))?;
            v
        }
        other => return Err(Error::unsupported("read XISF", format!("compression codec `{other}`"))),
    };
    if out.len() != size {
        return Err(Error::format(FMT, format!("decompressed {} bytes, expected {size}", out.len())));
    }
    if shuffled {
        let item = usize_of(parts.get(2)).unwrap_or(1);
        out = unshuffle(&out, item);
    }
    Ok(out)
}

fn load_block(file: &[u8], block: &BlockRef, max_out: usize) -> Result<Vec<u8>> {
    let parts: Vec<&str> = block.location.split(':').collect();
    let raw: Vec<u8> = match parts.first().copied() {
        Some("attachment") => {
            let pos: usize = parts.get(1).and_then(|v| v.parse().ok()).ok_or_else(|| Error::format(FMT, "bad attachment position"))?;
            let len: usize = parts.get(2).and_then(|v| v.parse().ok()).ok_or_else(|| Error::format(FMT, "bad attachment size"))?;
            let end = pos.checked_add(len).ok_or_else(|| Error::format(FMT, "attachment overflow"))?;
            file.get(pos..end).ok_or_else(|| Error::format(FMT, "attachment beyond end of file"))?.to_vec()
        }
        Some("inline") => {
            let enc = parts.get(1).copied().unwrap_or("base64");
            // The text of the element holds the data; some writers put it in the location itself.
            let text = parts.get(2..).map(|p| p.join(":")).filter(|t| !t.is_empty());
            decode_text(enc, text.as_deref().or(block.embedded.as_deref()).unwrap_or(""))?
        }
        Some("embedded") => decode_text("base64", block.embedded.as_deref().unwrap_or(""))?,
        _ => return Err(Error::unsupported("read XISF", format!("data location `{}`", block.location))),
    };
    match &block.compression {
        Some(spec) => decompress(&raw, spec, max_out),
        None => Ok(raw),
    }
}

fn decode_text(enc: &str, text: &str) -> Result<Vec<u8>> {
    let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    match enc {
        "base64" => base64::engine::general_purpose::STANDARD.decode(clean).map_err(|e| Error::format(FMT, format!("base64: {e}"))),
        "hex" => (0..clean.len() / 2)
            .map(|i| u8::from_str_radix(clean.get(2 * i..2 * i + 2).unwrap_or("zz"), 16).map_err(|_| Error::format(FMT, "bad hex data")))
            .collect(),
        other => Err(Error::unsupported("read XISF", format!("inline encoding `{other}`"))),
    }
}

/// Read the `index`-th image of an XISF file held in memory, its rows in the order of the file.
pub fn read_image_bytes(file: &[u8], index: usize) -> Result<Image> {
    if file.len() < 16 || &file[..8] != SIGNATURE {
        return Err(Error::format(FMT, "missing XISF0100 signature"));
    }
    let hlen = u32::from_le_bytes([file[8], file[9], file[10], file[11]]) as usize;
    let xml_bytes = file.get(16..16 + hlen).ok_or_else(|| Error::format(FMT, "truncated XML header"))?;
    let xml = std::str::from_utf8(xml_bytes).map_err(|_| Error::format(FMT, "XML header is not UTF-8"))?;
    let hdr = parse_header(xml.trim_end_matches('\0'), index)?;
    let (fmt, bps) = match hdr.sample_format.as_str() {
        "UInt8" => (SampleFormat::U8, 1),
        "UInt16" => (SampleFormat::U16, 2),
        "UInt32" => (SampleFormat::U32, 4),
        "Float16" | "Half" => (SampleFormat::F16, 2),
        "Float32" | "Float" => (SampleFormat::F32, 4),
        "Float64" | "Double" => (SampleFormat::F64, 8),
        other => return Err(Error::unsupported("read XISF", format!("sample format `{other}`"))),
    };
    let n = hdr.width * hdr.height * hdr.channels;
    let mut bytes = load_block(file, &hdr.block, n * bps)?;
    if hdr.big_endian && bps > 1 {
        bytes.chunks_exact_mut(bps).for_each(<[u8]>::reverse);
    }
    if bytes.len() < n * bps {
        return Err(Error::format(FMT, format!("data block too small: {} < {}", bytes.len(), n * bps)));
    }
    let bytes = &bytes[..n * bps];
    let mut samples: Vec<f32> = match fmt {
        SampleFormat::U8 => crate::parx::map_collect(bytes, |&b| f32::from(b) / 255.0),
        SampleFormat::U16 => crate::parx::map_collect(bytes.as_chunks::<2>().0, |c| f32::from(u16::from_le_bytes(*c)) / 65535.0),
        SampleFormat::U32 => {
            crate::parx::map_collect(bytes.as_chunks::<4>().0, |c| (f64::from(u32::from_le_bytes(*c)) / 4_294_967_295.0) as f32)
        }
        // Float16 values keep their stored numeric value, like Float32/64 (no range scaling).
        SampleFormat::F16 => {
            crate::parx::map_collect(bytes.as_chunks::<2>().0, |c| astrot_core::half::f16_bits_to_f32(u16::from_le_bytes(*c)))
        }
        SampleFormat::F64 => crate::parx::map_collect(bytes.as_chunks::<8>().0, |c| f64::from_le_bytes(*c) as f32),
        _ => crate::parx::map_collect(bytes.as_chunks::<4>().0, |c| f32::from_le_bytes(*c)),
    };
    if let (Some((lo, hi)), SampleFormat::F16 | SampleFormat::F32 | SampleFormat::F64) = (hdr.bounds, fmt) {
        crate::parx::each_mut(&mut samples[..], |v| *v = ((f64::from(*v) - lo) / (hi - lo)) as f32);
    }
    if !hdr.planar && hdr.channels > 1 {
        samples = Image::from_interleaved(hdr.width, hdr.height, hdr.channels, &samples)?.into_data();
    }
    let mut img = Image::from_planar(hdr.width, hdr.height, hdr.channels, samples)?;
    let solution = solution::read(file, &hdr);
    let mut meta = Metadata { cards: hdr.cards, xisf_properties: hdr.properties, source_format: Some(fmt), ..Default::default() };
    solution::keep(&mut meta, solution);
    if let Some(icc) = &hdr.icc {
        meta.icc_profile = load_block(file, icc, 64 << 20).ok().filter(|p| !p.is_empty());
    }
    if hdr.channels == 1
        && meta.bayer_pattern().is_none()
        && let Some(pattern) = hdr.mosaic
    {
        meta.set("BAYERPAT", CardValue::Str(pattern), "Bayer color pattern");
    }
    // The first row of the format is the top one. The files of the versions of AstroT before the
    // property below start from the bottom row.
    meta.display_top_down = !xml.contains("value=\"AstroT ") || xml.contains(ROW_ORDER);
    meta.xisf_properties.push(("AstroT:ColorSpace".into(), "String".into(), hdr.color_space));
    img.meta = meta;
    Ok(img)
}

/// The number of images an XISF file held in memory declares.
pub fn image_count(file: &[u8]) -> usize {
    if file.len() < 16 || &file[..8] != SIGNATURE {
        return 0;
    }
    let hlen = u32::from_le_bytes([file[8], file[9], file[10], file[11]]) as usize;
    let Some(xml) = file.get(16..16 + hlen).and_then(|b| std::str::from_utf8(b).ok()) else { return 0 };
    let xml = xml.trim_end_matches('\0');
    (0..).take_while(|&i| parse_header(xml, i).is_ok()).count()
}

/// Read an XISF file (first image).
pub fn read_image(path: impl AsRef<Path>) -> Result<Image> {
    let path = path.as_ref();
    let bytes = astrot_core::disk::read(path).map_err(|e| Error::io(path, e))?;
    read_image_bytes(&bytes, 0)
}

/// The cards of the first image of a file and its size, without the pixels.
pub fn read_header(path: impl AsRef<Path>) -> Result<(Metadata, usize, usize)> {
    use std::io::Read;
    let path = path.as_ref();
    let xml = astrot_core::disk::retry(|| {
        let mut file = std::fs::File::open(path)?;
        let mut head = [0u8; 16];
        file.read_exact(&mut head)?;
        let mut xml = Vec::new();
        if head.starts_with(b"XISF0100") {
            let length = u32::from_le_bytes([head[8], head[9], head[10], head[11]]);
            file.take(length.into()).read_to_end(&mut xml)?;
        }
        Ok(xml)
    })
    .map_err(|e| Error::io(path, e))?;
    let xml = std::str::from_utf8(&xml).map_err(|_| Error::format(FMT, "XML header is not UTF-8"))?;
    let hdr = parse_header(xml.trim_end_matches('\0'), 0)?;
    let (w, h) = (hdr.width, hdr.height);
    // The blocks beyond the header are not read here: the solution is without its distortion.
    let solution = solution::read(&[], &hdr);
    let mut meta = Metadata { cards: hdr.cards, xisf_properties: hdr.properties, ..Default::default() };
    solution::keep(&mut meta, solution);
    if hdr.channels == 1
        && meta.bayer_pattern().is_none()
        && let Some(pattern) = hdr.mosaic
    {
        meta.set("BAYERPAT", CardValue::Str(pattern), "Bayer color pattern");
    }
    Ok((meta, w, h))
}

fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if c.is_control() => {}
            c => o.push(c),
        }
    }
    o
}

/// The bytes each core compresses on its own.
const ZLIB_BLOCK: usize = 1 << 20;

/// `data` as one zlib stream, its blocks compressed on every core: each one ends on a byte, so the
/// blocks one after the other are the stream any reader expects.
fn zlib(data: &[u8]) -> Result<Vec<u8>> {
    use flate2::{Compress, Compression, FlushCompress, Status};
    let blocks: Vec<&[u8]> = data.chunks(ZLIB_BLOCK).collect();
    let packed = astrot_par::task_range(blocks.len(), |i| -> Result<Vec<u8>> {
        let (block, last) = (blocks[i], i + 1 == blocks.len());
        let mut enc = Compress::new(Compression::new(6), false);
        let mut out = Vec::with_capacity(block.len() / 2 + 1024);
        let flush = if last { FlushCompress::Finish } else { FlushCompress::Sync };
        loop {
            let from = enc.total_in() as usize;
            let status = enc.compress_vec(&block[from..], &mut out, flush).map_err(|e| Error::format(FMT, format!("zlib: {e}")))?;
            // a flush is complete when it leaves room in the output
            if status == Status::StreamEnd || (!last && enc.total_in() as usize == block.len() && out.len() < out.capacity()) {
                return Ok(out);
            }
            out.reserve(out.capacity().max(1024));
        }
    });
    // the header of a deflate stream with a 32 KiB window at the default level
    let mut stream = vec![0x78, 0x9C];
    if blocks.is_empty() {
        stream.extend_from_slice(&[0x03, 0x00]);
    }
    for block in packed {
        stream.extend_from_slice(&block?);
    }
    stream.extend_from_slice(&adler32(data).to_be_bytes());
    Ok(stream)
}

/// The Adler-32 checksum that closes a zlib stream.
fn adler32(data: &[u8]) -> u32 {
    const BASE: u32 = 65_521;
    let (mut a, mut b) = (1u32, 0u32);
    // the sums of 5552 bytes still fit in 32 bits
    for part in data.chunks(5552) {
        for &v in part {
            a += u32::from(v);
            b += a;
        }
        a %= BASE;
        b %= BASE;
    }
    (b << 16) | a
}

/// Serialise an image as a monolithic XISF unit.
pub fn write_image_bytes(img: &Image, format: SampleFormat, opts: WriteOptions) -> Result<Vec<u8>> {
    let (sf_name, item) = match format {
        SampleFormat::U8 => ("UInt8", 1),
        SampleFormat::U16 => ("UInt16", 2),
        SampleFormat::U32 => ("UInt32", 4),
        SampleFormat::F16 => ("Float16", 2),
        SampleFormat::F32 => ("Float32", 4),
        SampleFormat::F64 => ("Float64", 8),
        SampleFormat::I16 | SampleFormat::I32 => {
            return Err(Error::unsupported("write XISF", "signed integer samples are not part of XISF 1.0"));
        }
    };
    let q = |v: f32, m: f64| if v.is_nan() { 0.0 } else { (f64::from(v) * m).round().clamp(0.0, m) };
    // The first row of the file is the one at the top of the view, and so is the one of the mosaic.
    let (w, h) = (img.width(), img.height());
    let mut meta = img.meta.clone();
    if !meta.display_top_down {
        meta.mosaic_from_the_top(h);
    }
    if meta.card("ROWORDER").is_some() {
        meta.set("ROWORDER", CardValue::Str("TOP-DOWN".into()), "");
    }
    let mut raw = vec![0u8; img.data().len() * item];
    crate::parx::chunks_mut_enum(&mut raw, (w * item).max(1), |row, bytes| {
        let (plane, y) = (row / h, row % h);
        let from = plane * h + if img.meta.display_top_down { y } else { h - 1 - y };
        for (to, &v) in bytes.chunks_exact_mut(item).zip(&img.data()[from * w..(from + 1) * w]) {
            match format {
                SampleFormat::U8 => to[0] = q(v, 255.0) as u8,
                SampleFormat::U16 => to.copy_from_slice(&(q(v, 65535.0) as u16).to_le_bytes()),
                SampleFormat::U32 => to.copy_from_slice(&(q(v, 4_294_967_295.0) as u32).to_le_bytes()),
                SampleFormat::F16 => to.copy_from_slice(&astrot_core::half::f32_to_f16_bits(v).to_le_bytes()),
                SampleFormat::F64 => to.copy_from_slice(&f64::from(v).to_le_bytes()),
                _ => to.copy_from_slice(&v.to_le_bytes()),
            }
        }
    });
    let uncompressed = raw.len();
    let mut compression = String::new();
    if opts.codec != Codec::None {
        let src = if opts.shuffle { shuffle(&raw, item) } else { std::mem::take(&mut raw) };
        let (name, packed) = match opts.codec {
            Codec::Zlib => ("zlib", zlib(&src)?),
            Codec::Lz4 => ("lz4", lz4_flex::block::compress(&src)),
            Codec::None => ("", src),
        };
        compression = if opts.shuffle {
            format!(" compression=\"{name}+sh:{uncompressed}:{item}\"")
        } else {
            format!(" compression=\"{name}:{uncompressed}\"")
        };
        raw = packed;
    }
    let color = if img.channels() == 3 { "RGB" } else { "Gray" };
    let mut body = String::new();
    for c in &meta.cards {
        let (value, comment) = match c.value {
            CardValue::None => (String::new(), c.comment.clone()),
            ref v => (format_fits_value(v), c.comment.clone()),
        };
        body.push_str(&format!(
            "<FITSKeyword name=\"{}\" value=\"{}\" comment=\"{}\"/>\n",
            xml_escape(&c.key),
            xml_escape(&value),
            xml_escape(&comment)
        ));
    }
    for h in &img.meta.history {
        body.push_str(&format!("<FITSKeyword name=\"HISTORY\" value=\"\" comment=\"{}\"/>\n", xml_escape(h)));
    }
    for (id, ty, v) in img.meta.xisf_properties.iter().filter(|(id, _, v)| !id.starts_with("AstroT:") && v != "<data block>") {
        // The format keeps a text inside its element, and a number in an attribute.
        body.push_str(&if ty == "String" {
            format!("<Property id=\"{}\" type=\"String\">{}</Property>\n", xml_escape(id), xml_escape(v))
        } else {
            format!("<Property id=\"{}\" type=\"{}\" value=\"{}\"/>\n", xml_escape(id), xml_escape(ty), xml_escape(v))
        });
    }
    if let Some(icc) = img.meta.icc_profile.as_deref().filter(|p| !p.is_empty()) {
        let text = base64::engine::general_purpose::STANDARD.encode(icc);
        body.push_str(&format!("<ICCProfile location=\"inline:base64\">{text}</ICCProfile>\n"));
    }
    if let Some(pattern) = meta.bayer_pattern().filter(|p| img.channels() == 1 && matches!(p.len(), 4 | 36)) {
        let side = if pattern.len() == 4 { 2 } else { 6 };
        body.push_str(&format!("<ColorFilterArray pattern=\"{}\" width=\"{side}\" height=\"{side}\"/>\n", xml_escape(pattern)));
    }
    let render = |pos: usize| -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xisf version=\"1.0\" xmlns=\"http://www.pixinsight.com/xisf\" \
             xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
             xsi:schemaLocation=\"http://www.pixinsight.com/xisf http://pixinsight.com/xisf/xisf-1.0.xsd\">\n\
             <Image geometry=\"{}:{}:{}\" sampleFormat=\"{sf_name}\" bounds=\"0:1\" colorSpace=\"{color}\" \
             pixelStorage=\"Planar\" location=\"attachment:{pos}:{}\"{compression}>\n{body}</Image>\n\
             <Metadata>\n<Property id=\"XISF:CreatorApplication\" type=\"String\">AstroT {}</Property>\n<Property id=\"{ROW_ORDER}\" type=\"String\">TOP-DOWN</Property>\n</Metadata>\n</xisf>",
            img.width(),
            img.height(),
            img.channels(),
            raw.len(),
            env!("CARGO_PKG_VERSION")
        )
    };
    let align = |v: usize| v.div_ceil(4096) * 4096;
    let mut pos = align(16 + render(0).len() + 32);
    let mut xml = render(pos);
    while 16 + xml.len() > pos {
        pos = align(16 + xml.len() + 32);
        xml = render(pos);
    }
    let mut out = vec![0u8; pos + raw.len()];
    out[..8].copy_from_slice(SIGNATURE);
    out[8..12].copy_from_slice(&(xml.len() as u32).to_le_bytes());
    out[16..16 + xml.len()].copy_from_slice(xml.as_bytes());
    crate::parx::each_mut_zip(&mut out[pos..], &raw[..], |to, v| *to = *v);
    Ok(out)
}

/// Write an XISF file atomically (temporary file, flush to the disk, rename).
pub fn write_image(path: impl AsRef<Path>, img: &Image, format: SampleFormat, opts: WriteOptions) -> Result<()> {
    let path = path.as_ref();
    let bytes = write_image_bytes(img, format, opts)?;
    astrot_core::atomic::write_atomic_unless_identical(path, &bytes)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_compressed_in_blocks_reads_back() {
        for n in [0, 1, ZLIB_BLOCK - 1, ZLIB_BLOCK, ZLIB_BLOCK + 1, 3 * ZLIB_BLOCK + 77] {
            let data: Vec<u8> = (0..n as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 27) as u8).collect();
            let mut back = Vec::new();
            flate2::read::ZlibDecoder::new(&zlib(&data).unwrap()[..]).read_to_end(&mut back).unwrap();
            assert!(back == data, "{n} bytes");
        }
    }

    fn sample(c: usize) -> Image {
        let (w, h) = (13, 7);
        let n = w * h * c;
        let mut img = Image::from_planar(w, h, c, (0..n).map(|i| ((i * 37) % 101) as f32 / 100.0).collect()).unwrap();
        img.meta.set("EXPTIME", CardValue::Real(300.0), "Exposure <s> & more");
        img.meta.set("BAYERPAT", CardValue::Str("RGGB".into()), "");
        img.meta.xisf_properties.push(("Instrument:Camera:Name".into(), "String".into(), "ZWO \"ASI\"".into()));
        img
    }

    #[test]
    fn roundtrip_formats_and_codecs() {
        for c in [1usize, 3] {
            let img = sample(c);
            for fmt in [SampleFormat::F32, SampleFormat::U16, SampleFormat::U8, SampleFormat::F64, SampleFormat::U32, SampleFormat::F16] {
                for codec in [Codec::None, Codec::Zlib, Codec::Lz4] {
                    for sh in [false, true] {
                        let bytes = write_image_bytes(&img, fmt, WriteOptions { codec, shuffle: sh }).unwrap();
                        let back = read_image_bytes(&bytes, 0).unwrap();
                        assert_eq!((back.width(), back.height(), back.channels()), (13, 7, c));
                        let tol = match fmt {
                            SampleFormat::U8 => 0.5 / 255.0 + 1e-6,
                            SampleFormat::U16 => 0.5 / 65535.0 + 1e-6,
                            SampleFormat::U32 => 1e-6,
                            // Samples here stay in [0, 1.01]: half ulp is <= 2^-10 there.
                            SampleFormat::F16 => 0.5 * 2f32.powi(-10) + 1e-7,
                            _ => 0.0,
                        };
                        // the first row of the file is the top one, the last of the image
                        assert!(back.meta.display_top_down);
                        let (w, h) = (img.width(), img.height());
                        let rows = img.data().chunks_exact(w * h).flat_map(|p| p.chunks_exact(w).rev().flatten());
                        let err = rows.zip(back.data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                        assert!(err <= tol, "{fmt:?} {codec:?} sh={sh} err={err}");
                        assert_eq!(back.meta.exposure(), Some(300.0));
                        assert_eq!(back.meta.bayer_pattern(), Some("RGGB"));
                        assert!(back.meta.xisf_properties.iter().any(|(id, _, v)| id == "Instrument:Camera:Name" && v == "ZWO \"ASI\""));
                    }
                }
            }
        }
    }

    /// The profile and the pixels of an `inline` block are the text of their element.
    #[test]
    fn inline_blocks_are_read_from_the_text_of_their_element() {
        let xml = "<xisf><Image geometry=\"2:1:1\" sampleFormat=\"UInt8\" colorSpace=\"Gray\" location=\"inline:base64\">\
                   <ICCProfile location=\"inline:base64\">AQID\nBA==</ICCProfile>AP8=</Image></xisf>";
        let file = |xml: &str| {
            let mut file = Vec::from(&SIGNATURE[..]);
            file.extend_from_slice(&(xml.len() as u32).to_le_bytes());
            file.extend_from_slice(&[0; 4]);
            file.extend_from_slice(xml.as_bytes());
            file
        };
        let img = read_image_bytes(&file(xml), 0).unwrap();
        assert_eq!(img.data(), &[0.0, 1.0]);
        assert_eq!(img.meta.icc_profile.as_deref(), Some(&[1u8, 2, 3, 4][..]));
        // Written again, the profile is still there; an empty one counts as none.
        let bytes = write_image_bytes(&img, SampleFormat::F32, WriteOptions { codec: Codec::Zlib, shuffle: true }).unwrap();
        assert_eq!(read_image_bytes(&bytes, 0).unwrap().meta.icc_profile, img.meta.icc_profile);
        let empty = file(&xml.replace("AQID\nBA==", ""));
        assert!(read_image_bytes(&empty, 0).unwrap().meta.icc_profile.is_none());
    }

    #[test]
    fn float16_xisf_file_reads_exactly() {
        // Float16 header, inline base64 block.
        // Samples: 1.0 (0x3c00), 0.5 (0x3800), min subnormal (0x0001), max finite (0x7bff),
        // encoded little endian as `ADwAOAEA/3s=` in base64.
        let xml = "<?xml version=\"1.0\"?><xisf version=\"1.0\"><Image geometry=\"2:2:1\" sampleFormat=\"Float16\" \
                   pixelStorage=\"Normal\" colorSpace=\"Gray\" location=\"inline:base64:ADwAOAEA/3s=\"/></xisf>";
        let mut file = Vec::from(&SIGNATURE[..]);
        file.extend_from_slice(&(xml.len() as u32).to_le_bytes());
        file.extend_from_slice(&[0; 4]);
        file.extend_from_slice(xml.as_bytes());
        let img = read_image_bytes(&file, 0).unwrap();
        assert_eq!(img.meta.source_format, Some(SampleFormat::F16));
        assert_eq!(img.plane(0).unwrap(), &[1.0, 0.5, 5.960_464_5e-8, 65504.0]);
    }

    #[test]
    fn samples_with_the_highest_byte_first() {
        let xml = "<?xml version=\"1.0\"?><xisf version=\"1.0\"><Image geometry=\"2:1:1\" sampleFormat=\"UInt16\" \
                   byteOrder=\"big\" colorSpace=\"Gray\" location=\"inline:hex:0001ff00\"/></xisf>";
        let mut file = Vec::from(&SIGNATURE[..]);
        file.extend_from_slice(&(xml.len() as u32).to_le_bytes());
        file.extend_from_slice(&[0; 4]);
        file.extend_from_slice(xml.as_bytes());
        assert_eq!(read_image_bytes(&file, 0).unwrap().data(), &[1.0 / 65535.0, 65280.0 / 65535.0]);
    }

    #[test]
    fn shuffle_roundtrip() {
        let d: Vec<u8> = (0..23u8).collect();
        assert_eq!(unshuffle(&shuffle(&d, 4), 4), d);
    }

    #[test]
    fn interleaved_storage_and_inline_blocks() {
        let xml = "<?xml version=\"1.0\"?><xisf version=\"1.0\"><Image geometry=\"2:1:3\" sampleFormat=\"UInt8\" \
                   pixelStorage=\"Normal\" colorSpace=\"RGB\" location=\"inline:base64:AAECAwQF\"/></xisf>";
        let mut file = Vec::from(&SIGNATURE[..]);
        file.extend_from_slice(&(xml.len() as u32).to_le_bytes());
        file.extend_from_slice(&[0; 4]);
        file.extend_from_slice(xml.as_bytes());
        let img = read_image_bytes(&file, 0).unwrap();
        // interleaved bytes 0..6 = R0 G0 B0 R1 G1 B1
        assert_eq!(img.plane(0).unwrap(), &[0.0, 3.0 / 255.0]);
        assert_eq!(img.plane(2).unwrap(), &[2.0 / 255.0, 5.0 / 255.0]);
    }

    #[test]
    fn hostile_headers_are_errors() {
        assert!(read_image_bytes(b"XISF0100", 0).is_err());
        let xml = "<xisf><Image geometry=\"100000000:100000000:3\" sampleFormat=\"Float32\" location=\"attachment:0:12\"/></xisf>";
        let mut file = Vec::from(&SIGNATURE[..]);
        file.extend_from_slice(&(xml.len() as u32).to_le_bytes());
        file.extend_from_slice(&[0; 4]);
        file.extend_from_slice(xml.as_bytes());
        assert!(read_image_bytes(&file, 0).is_err());
        let xml2 = "<xisf><Image geometry=\"2:2:1\" sampleFormat=\"Float32\" location=\"attachment:999999:16\"/></xisf>";
        let mut f2 = Vec::from(&SIGNATURE[..]);
        f2.extend_from_slice(&(xml2.len() as u32).to_le_bytes());
        f2.extend_from_slice(&[0; 4]);
        f2.extend_from_slice(xml2.as_bytes());
        assert!(read_image_bytes(&f2, 0).is_err());
    }
}
