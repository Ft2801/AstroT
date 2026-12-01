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
// -----------------------------------------------------------------------------

use std::io::Write;
use std::path::Path;

use astrot_core::{Error, Image, Result};

/// the engine `roundf_to_WORD(f * USHRT_MAX_SINGLE)` (`float_to_ushort_range`), in f32 arithmetic.
pub fn float_to_ushort_range(v: f32) -> u16 {
    let f = v * 65535.0f32 + 0.5f32;
    let f = if f > 65535.0 { 65535.0 } else { f };
    let f = if f < 0.0 || f.is_nan() { 0.0 } else { f };
    f as u16
}

/// the engine `roundf_to_BYTE(f * UCHAR_MAX_SINGLE)` (`float_to_uchar_range`).
pub fn float_to_uchar_range(v: f32) -> u8 {
    let f = v * 255.0f32 + 0.5f32;
    let f = if f > 255.0 { 255.0 } else { f };
    let f = if f < 0.0 || f.is_nan() { 0.0 } else { f };
    f as u8
}

#[inline]
fn src_row(h: usize, reverse: bool, out_y: usize) -> usize {
    if reverse { h - 1 - out_y } else { out_y }
}

/// NetPBM file name: mono gets `.pgm` unless present, colour `.ppm` unless `.ppm`/`.pnm`.
pub fn netpbm_name(name: &str, channels: usize) -> String {
    if channels == 1 {
        if name.ends_with(".pgm") { name.to_string() } else { format!("{name}.pgm") }
    } else if name.ends_with(".ppm") || name.ends_with(".pnm") {
        name.to_string()
    } else {
        format!("{name}.ppm")
    }
}

/// 16-bit binary NetPBM bytes: `P5`/`P6`, a creator comment, maxval 65535, big endian.
pub fn netpbm_bytes(img: &Image, reverse_rows: bool) -> Result<Vec<u8>> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if c != 1 && c != 3 {
        return Err(Error::unsupported("savepnm", "only 1 or 3 channels"));
    }
    let magic = if c == 1 { "P5" } else { "P6" };
    let mut out = format!("{magic}\n# CREATOR : AstroT\n{w} {h}\n65535\n").into_bytes();
    let hdr_len = out.len();
    out.resize(hdr_len + w * h * c * 2, 0);
    let d = img.data();
    let np = w * h;
    crate::parx::chunks_exact_mut_enum(&mut out[hdr_len..], w * c * 2, |out_y, row| {
        let y = src_row(h, reverse_rows, out_y);
        let row_base = y * w;
        for x in 0..w {
            let at = row_base + x;
            for ch in 0..c {
                let bytes = float_to_ushort_range(d[ch * np + at]).to_be_bytes();
                let o = (x * c + ch) * 2;
                row[o] = bytes[0];
                row[o + 1] = bytes[1];
            }
        }
    });
    Ok(out)
}

/// 24-bit BMP bytes (BITMAPINFOHEADER, BGR, rows padded to 4 bytes). BMP stores the bottom
/// row first, so a the engine-frame image is written in memory order (`reverse_rows` false).
/// the engine pads with `fwrite("0", 1, padsize)`: a '0' character followed by the string's NUL
/// (the third byte of a 3-byte pad is undefined in the engine and written as 0 here).
pub fn bmp_bytes(img: &Image, reverse_rows: bool) -> Result<Vec<u8>> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if c != 1 && c != 3 {
        return Err(Error::unsupported("savebmp", "only 1 or 3 channels"));
    }
    let pad = (4 - (w * 3) % 4) % 4;
    let row_stride = w * 3 + pad;
    let datasize = row_stride * h;
    let filesize = datasize + 54;
    let mut out = Vec::with_capacity(filesize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(filesize as u32).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0, 54, 0, 0, 0]);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as u32).to_le_bytes());
    out.extend_from_slice(&(h as u32).to_le_bytes());
    out.extend_from_slice(&[1, 0, 24, 0, 0, 0, 0, 0]);
    // the engine stores the data size in `bmpinfoheader[24..28]`, which is the horizontal
    // resolution field, and leaves biSizeImage at 0 (valid for BI_RGB); kept byte for byte.
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&(datasize as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 12]);
    out.resize(filesize, 0);
    let d = img.data();
    let np = w * h;
    let (p2, p1, p0) = if c == 3 { (2 * np, np, 0) } else { (0, 0, 0) };
    crate::parx::chunks_exact_mut_enum(&mut out[54..], row_stride, |out_y, row| {
        let y = src_row(h, reverse_rows, out_y);
        let row_base = y * w;
        for x in 0..w {
            let at = row_base + x;
            let o = x * 3;
            row[o] = float_to_uchar_range(d[p2 + at]);
            row[o + 1] = float_to_uchar_range(d[p1 + at]);
            row[o + 2] = float_to_uchar_range(d[p0 + at]);
        }
        if pad > 0 {
            row[w * 3] = b'0';
        }
    });
    Ok(out)
}

/// JPEG bytes (the engine `savejpg` via libjpeg): 8-bit, quality 10..100, written from the top row
/// of the display. the engine loops `i = height-1 .. 0` over the JPEG buffer while reading the
/// FITS data sequentially, which for a FITS image (bottom row first in memory) writes the
/// bottom FITS row to the bottom JPEG row -- i.e. no extra flip beyond the display orientation.
/// AstroT stores images top-row-first, so the JPEG is written with `reverse_rows = !display_top_down`
/// to match the engine's on-disk orientation, exactly like `netpbm_bytes`.
pub fn jpeg_bytes(img: &Image, quality: u8, reverse_rows: bool) -> Result<Vec<u8>> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if c != 1 && c != 3 {
        return Err(Error::unsupported("savejpg", "only 1 or 3 channels"));
    }
    if !(10..=100).contains(&quality) {
        return Err(Error::param("savejpg", format!("Invalid argument {quality}, aborting.")));
    }
    let d = img.data();
    let np = w * h;
    let mut buf = vec![0u8; np * c];
    crate::parx::chunks_exact_mut_enum(&mut buf, w * c, |out_y, row| {
        let y = src_row(h, reverse_rows, out_y);
        let row_base = y * w;
        for x in 0..w {
            let at = row_base + x;
            for ch in 0..c {
                row[x * c + ch] = float_to_uchar_range(d[ch * np + at]);
            }
        }
    });
    // libjpeg-turbo's defaults (the encoder of the engine), coefficient for coefficient.
    Ok(crate::jpeg_turbo::encode(&buf, w, h, c, quality))
}

/// WebP bytes (8-bit RGB or grey): the lossy encoder at the given quality, or the lossless one.
/// The picture is written from the top row of the display, as the reference saves its previews.
pub fn webp_bytes(img: &Image, quality: f32, lossless: bool, reverse_rows: bool) -> Result<Vec<u8>> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if c != 1 && c != 3 && c != 4 {
        return Err(Error::unsupported("save_webp", "only 1, 3 or 4 channels"));
    }
    let d = img.data();
    let np = w * h;
    // A grey frame is stored as a grey RGB picture: WebP has no single channel layout here.
    let stored = if c == 1 { 3 } else { c };
    let mut buf = vec![0u8; np * stored];
    crate::parx::chunks_exact_mut_enum(&mut buf, w * stored, |out_y, row| {
        let y = src_row(h, reverse_rows, out_y);
        let row_base = y * w;
        if c == 1 {
            for x in 0..w {
                let v = float_to_uchar_range(d[row_base + x]);
                let o = x * 3;
                row[o] = v;
                row[o + 1] = v;
                row[o + 2] = v;
            }
        } else {
            for x in 0..w {
                let at = row_base + x;
                for ch in 0..c {
                    row[x * c + ch] = float_to_uchar_range(d[ch * np + at]);
                }
            }
        }
    });
    let layout = if c == 4 { webp::PixelLayout::Rgba } else { webp::PixelLayout::Rgb };
    let encoder = webp::Encoder::new(&buf, layout, w as u32, h as u32);
    let memory = if lossless { encoder.encode_lossless() } else { encoder.encode(quality.clamp(0.0, 100.0)) };
    Ok(memory.to_vec())
}

/// JPEG XL bytes (8-bit): the lossy encoder at the given quality with the given effort, or the
/// lossless one. The rows are written from the top of the display, as the other exports are.
pub fn jxl_bytes(img: &Image, quality: f64, effort: u8, lossless: bool, reverse_rows: bool) -> Result<Vec<u8>> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if c != 1 && c != 3 {
        return Err(Error::unsupported("savejxl", "only 1 or 3 channels"));
    }
    let d = img.data();
    let np = w * h;
    let mut buf = vec![0u8; np * c];
    crate::parx::chunks_exact_mut_enum(&mut buf, w * c, |out_y, row| {
        let y = src_row(h, reverse_rows, out_y);
        let row_base = y * w;
        for x in 0..w {
            let at = row_base + x;
            for ch in 0..c {
                row[x * c + ch] = float_to_uchar_range(d[ch * np + at]);
            }
        }
    });
    let layout = if c == 1 { jxl_encoder::PixelLayout::Gray8 } else { jxl_encoder::PixelLayout::Rgb8 };
    let bytes = if lossless {
        jxl_encoder::LosslessConfig::new().with_effort(effort).encode(&buf, w as u32, h as u32, layout)
    } else {
        let distance = jxl_encoder::quality_to_distance(quality.clamp(0.0, 100.0) as f32);
        jxl_encoder::LossyConfig::new(distance).with_effort(effort).encode(&buf, w as u32, h as u32, layout)
    };
    bytes.map_err(|e| Error::Internal { op: "savejxl".to_string(), message: e.to_string() })
}

/// Photoshop large document (PSB, version 2) bytes: 8-bit RGB or grey, raw channel planes with
/// no layer record, which is the form a single picture takes. The header follows the Adobe
/// specification: signature `8BPS`, version 2, three or one channel, the geometry on four bytes
/// (the large document format doubles the two-byte fields of the PSD), depth 8, colour mode RGB
/// (or grey), then the three empty sections and the compression word of the image data.
pub fn psb_bytes(img: &Image, reverse_rows: bool) -> Result<Vec<u8>> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if c != 1 && c != 3 {
        return Err(Error::unsupported("save_psb", "only 1 or 3 channels"));
    }
    if w == 0 || h == 0 {
        return Err(Error::param("save_psb", "an empty image cannot be written"));
    }
    let d = img.data();
    let np = w * h;
    let mut out = Vec::with_capacity(28 + np * c + 2);
    out.extend_from_slice(b"8BPS");
    out.extend_from_slice(&2u16.to_be_bytes());
    out.extend_from_slice(&[0u8; 6]);
    out.extend_from_slice(&(c as u16).to_be_bytes());
    out.extend_from_slice(&(h as u32).to_be_bytes());
    out.extend_from_slice(&(w as u32).to_be_bytes());
    out.extend_from_slice(&8u16.to_be_bytes());
    let mode: u16 = if c == 1 { 1 } else { 3 };
    out.extend_from_slice(&mode.to_be_bytes());
    // Colour mode data, image resources, layer and mask information: all empty.
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    // Image data: compression 0 (raw), then the planes one after the other.
    out.extend_from_slice(&0u16.to_be_bytes());
    let hdr_len = out.len();
    out.resize(hdr_len + np * c, 0);
    for ch in 0..c {
        let plane = &d[ch * np..(ch + 1) * np];
        let dst = &mut out[hdr_len + ch * np..hdr_len + (ch + 1) * np];
        crate::parx::chunks_exact_mut_enum(dst, w, |out_y, row| {
            let y = src_row(h, reverse_rows, out_y);
            let row_base = y * w;
            for x in 0..w {
                row[x] = float_to_uchar_range(plane[row_base + x]);
            }
        });
    }
    Ok(out)
}

/// Write bytes atomically.
pub fn write_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("astrot-tmp");
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| Error::io(path, e))?;
        f.write_all(bytes).map_err(|e| Error::io(path, e))?;
    }
    std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_jxl_picture_is_written_and_reads_back() {
        let (w, h) = (32usize, 20usize);
        let data: Vec<f32> = (0..w * h * 3).map(|i| (i % 253) as f32 / 252.0).collect();
        let img = Image::from_planar(w, h, 3, data).unwrap();
        // Lossless: the codestream starts with the JPEG XL signature and a decoder gives the
        // samples back unchanged.
        let bytes = jxl_bytes(&img, 90.0, 3, true, false).unwrap();
        assert_eq!(&bytes[..2], &[0xFF, 0x0A], "the JPEG XL codestream signature");
        let parsed = jxl_oxide::JxlImage::read_with_defaults(std::io::Cursor::new(&bytes[..])).unwrap();
        let render = parsed.render_frame(0).unwrap();
        let mut stream = render.stream();
        let mut out = vec![0f32; w * h * 3];
        let written = stream.write_to_buffer(&mut out);
        assert_eq!(written, w * h * 3);
        let d = img.data();
        let mut worst = 0f32;
        for i in 0..w * h {
            for ch in 0..3 {
                let expected = f32::from(float_to_uchar_range(d[ch * w * h + i])) / 255.0;
                worst = worst.max((out[i * 3 + ch] - expected).abs());
            }
        }
        assert!(worst < 1e-3, "lossless difference {worst}");
        // Lossy: the picture is smaller and still decodes at the same size.
        let lossy = jxl_bytes(&img, 60.0, 3, false, false).unwrap();
        assert_eq!(&lossy[..2], &[0xFF, 0x0A]);
        assert!(lossy.len() < bytes.len(), "{} vs {}", lossy.len(), bytes.len());
        let parsed = jxl_oxide::JxlImage::read_with_defaults(std::io::Cursor::new(&lossy[..])).unwrap();
        assert_eq!((parsed.image_header().size.width, parsed.image_header().size.height), (w as u32, h as u32));
    }

    #[test]
    fn a_psb_document_carries_the_picture_plane_by_plane() {
        let (w, h) = (5usize, 4usize);
        let data: Vec<f32> = (0..w * h * 3).map(|i| (i % 17) as f32 / 16.0).collect();
        let img = Image::from_planar(w, h, 3, data).unwrap();
        let bytes = psb_bytes(&img, false).unwrap();
        assert_eq!(&bytes[..4], b"8BPS");
        assert_eq!(u16::from_be_bytes([bytes[4], bytes[5]]), 2, "the large document version");
        assert_eq!(u16::from_be_bytes([bytes[12], bytes[13]]), 3, "three channels");
        assert_eq!(u32::from_be_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]), h as u32);
        assert_eq!(u32::from_be_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]), w as u32);
        assert_eq!(u16::from_be_bytes([bytes[22], bytes[23]]), 8, "eight bits");
        assert_eq!(u16::from_be_bytes([bytes[24], bytes[25]]), 3, "RGB");
        let header = 4 + 2 + 6 + 2 + 4 + 4 + 2 + 2 + 4 + 4 + 4;
        assert_eq!(u16::from_be_bytes([bytes[header], bytes[header + 1]]), 0, "raw compression");
        let pixels = &bytes[header + 2..];
        assert_eq!(pixels.len(), w * h * 3);
        for ch in 0..3 {
            for i in 0..w * h {
                let expected = float_to_uchar_range(img.data()[ch * w * h + i]);
                assert_eq!(pixels[ch * w * h + i], expected, "plane {ch}, sample {i}");
            }
        }
        // A grey frame becomes a single plane in grey colour mode.
        let mono = Image::from_planar(2, 2, 1, vec![0.0, 0.5, 1.0, 0.25]).unwrap();
        let bytes = psb_bytes(&mono, false).unwrap();
        assert_eq!(u16::from_be_bytes([bytes[12], bytes[13]]), 1);
        assert_eq!(u16::from_be_bytes([bytes[24], bytes[25]]), 1, "grey");
    }

    #[test]
    fn conversions_follow_plan_rounding() {
        assert_eq!(float_to_ushort_range(1.0), 65535);
        assert_eq!(float_to_ushort_range(-0.1), 0);
        assert_eq!(float_to_ushort_range(2.0), 65535);
        assert_eq!(float_to_ushort_range(0.5), 32768);
        assert_eq!(float_to_uchar_range(0.5), 128);
        assert_eq!(float_to_uchar_range(f32::NAN), 0);
    }

    #[test]
    fn netpbm_layout() {
        let img = Image::from_planar(2, 2, 1, vec![0.0, 1.0, 0.5, 0.25]).unwrap();
        let b = netpbm_bytes(&img, true).unwrap();
        let head = b"P5\n# CREATOR : AstroT\n2 2\n65535\n";
        assert_eq!(&b[..head.len()], head);
        // reversed rows: memory row 1 first
        assert_eq!(&b[head.len()..], &[0x80, 0x00, 0x40, 0x00, 0x00, 0x00, 0xff, 0xff]);
        assert_eq!(netpbm_name("x", 1), "x.pgm");
        assert_eq!(netpbm_name("x.pnm", 3), "x.pnm");
        assert_eq!(netpbm_name("x.pgm", 3), "x.pgm.ppm");
    }

    #[test]
    fn bmp_layout_and_padding() {
        let img = Image::from_planar(1, 2, 1, vec![1.0, 0.0]).unwrap();
        let b = bmp_bytes(&img, false).unwrap();
        assert_eq!(b.len(), 54 + 2 * 4);
        assert_eq!(&b[54..58], &[255, 255, 255, b'0']);
        assert_eq!(&b[58..62], &[0, 0, 0, b'0']);
    }
}
