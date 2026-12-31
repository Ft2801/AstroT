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

use std::path::Path;

use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use astrot_core::{Error, Image, Result};

/// Load a JPEG file into a 3-channel [0, 1] RGB image.
pub fn read_jpeg(path: &Path) -> Result<Image> {
    let data = astrot_core::disk::read(path).map_err(|e| Error::io(path, e))?;
    read_jpeg_bytes(path, &data)
}

/// Decode a JPEG buffer to interleaved RGB bytes, with its size.
///
/// This is the decoder every caller of the crate shares: the picture loader below and the
/// frames of an MJPEG movie of `avi`, which are one JPEG each.
pub fn decode_rgb_bytes(origin: &Path, data: &[u8]) -> Result<(Vec<u8>, usize, usize)> {
    let fmt_err = |e: zune_jpeg::errors::DecodeErrors| Error::format("JPEG", format!("{}: {e}", origin.display()));
    // Probe the headers first: CMYK/YCCK sources cannot be mapped to RGB
    // faithfully without ICC work, and the reference delegates that to OpenCV.
    let mut probe = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(data));
    probe.decode_headers().map_err(fmt_err)?;
    let input = probe.input_colorspace().unwrap_or(ColorSpace::YCbCr);
    let (w, h) = probe.dimensions().ok_or_else(|| Error::format("JPEG", format!("{}: missing SOF", origin.display())))?;
    match input {
        ColorSpace::Luma | ColorSpace::YCbCr | ColorSpace::RGB | ColorSpace::LumaA | ColorSpace::RGBA => {}
        other => {
            return Err(Error::unsupported(
                "load JPEG",
                format!("{}: colourspace {:?} is not supported (CMYK sources have no RGB mapping)", origin.display(), other),
            ));
        }
    }
    let opts = DecoderOptions::new_fast().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut dec = zune_jpeg::JpegDecoder::new_with_options(std::io::Cursor::new(data), opts);
    dec.decode_headers().map_err(fmt_err)?;
    let px = dec.decode().map_err(fmt_err)?;
    let n = w * h * 3;
    if px.len() < n {
        return Err(Error::format("JPEG", format!("{}: decoded {} bytes, expected {}", origin.display(), px.len(), n)));
    }
    Ok((px[..n].to_vec(), w, h))
}

/// Load a JPEG memory buffer, tagging errors with the origin path. The ICC profile of its APP2
/// segments comes with the samples, so the colour of the picture is known (the reference read the
/// pixels through OpenCV and lost it).
pub fn read_jpeg_bytes(origin: &Path, data: &[u8]) -> Result<Image> {
    let (px, w, h) = decode_rgb_bytes(origin, data)?;
    if !is_complete(data) {
        let line = format!("Warning: {} is not complete, a part of the picture is missing", origin.display());
        astrot_core::live::log(&line);
        astrot_core::logger::warning("JPEG", &line);
    }
    let samples: Vec<f32> = crate::parx::map_collect(&px[..], |&v| f32::from(v) / 255.0);
    let mut img = Image::from_interleaved(w, h, 3, &samples)?;
    img.meta.icc_profile = icc_of(data);
    if let Some(exif) = crate::exif::of_jpeg(data) {
        crate::exif::shooting_cards(exif, &mut img.meta);
    }
    // the first row of a picture file is the top one, as in a PNG or a TIFF
    img.meta.display_top_down = true;
    Ok(img)
}

/// Whether the picture has its end marker. The search starts at the data of the picture itself: the
/// small preview in the header has an end marker of its own, and inside the data the two bytes
/// never appear.
fn is_complete(data: &[u8]) -> bool {
    let mut at = 2;
    while let Some(&[0xFF, marker, hi, lo]) = data.get(at..at + 4) {
        if marker == 0xFF {
            at += 1;
            continue;
        }
        at += 2 + usize::from(u16::from_be_bytes([hi, lo]));
        if marker == 0xDA {
            return data.get(at..).is_some_and(|rest| rest.windows(2).any(|w| w == [0xFF, 0xD9]));
        }
    }
    // not laid out as expected: nothing is said about it
    true
}

/// The ICC profile carried by the APP2 `ICC_PROFILE` segments of a JPEG, joined in their order.
pub fn icc_of(data: &[u8]) -> Option<Vec<u8>> {
    let mut probe = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(data));
    probe.decode_headers().ok()?;
    probe.icc_profile().filter(|p| p.len() >= 128)
}

/// The JPEG with `profile` in APP2 segments after its first ones, where every reader looks for it.
pub(crate) fn with_icc(jpeg: Vec<u8>, profile: &[u8]) -> Vec<u8> {
    const PART: usize = 65_519;
    // after the start of the picture and its JFIF segment
    let at = match jpeg.get(2..6) {
        Some(&[0xFF, 0xE0, hi, lo]) => 4 + usize::from(u16::from_be_bytes([hi, lo])),
        _ => 2,
    };
    let parts = profile.chunks(PART).len();
    if parts == 0 || parts > 255 || at > jpeg.len() {
        return jpeg;
    }
    let mut out = Vec::with_capacity(jpeg.len() + profile.len() + 18 * parts);
    out.extend_from_slice(&jpeg[..at]);
    for (k, part) in profile.chunks(PART).enumerate() {
        out.extend([0xFF, 0xE2]);
        out.extend(((part.len() + 16) as u16).to_be_bytes());
        out.extend(b"ICC_PROFILE\0");
        out.extend([k as u8 + 1, parts as u8]);
        out.extend_from_slice(part);
    }
    out.extend_from_slice(&jpeg[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_jpeg_is_told_from_a_whole_one() {
        let whole = crate::export::jpeg_bytes(&make_rgb(3), 90, false).unwrap();
        assert!(is_complete(&whole));
        assert!(!is_complete(&whole[..whole.len() - 2]));
        // the end marker of a small preview in the header does not count
        let mut preview = vec![0xFF, 0xD8, 0xFF, 0xE1, 0, 6, 0xFF, 0xD9, 0, 0];
        preview.extend_from_slice(&whole[2..whole.len() - 2]);
        assert!(!is_complete(&preview));
        preview.extend([0xFF, 0xD9, 1, 2, 3]);
        assert!(is_complete(&preview));
    }

    #[test]
    fn a_jpeg_carries_its_profile() {
        let mut img = make_rgb(3);
        img.meta.icc_profile = astrot_color::icc::default_bytes("Adobe RGB", 3).or_else(|| astrot_color::icc::default_bytes("sRGB", 3));
        assert!(img.meta.icc_profile.is_some());
        let bytes = crate::export::jpeg_bytes(&img, 95, false).unwrap();
        let back = read_jpeg_bytes(Path::new("a.jpg"), &bytes).unwrap();
        assert_eq!(back.meta.icc_profile, img.meta.icc_profile);
        // a profile longer than a segment is cut in parts
        let long: Vec<u8> = (0..150_000).map(|i| (i % 251) as u8).collect();
        assert_eq!(icc_of(&with_icc(crate::export::jpeg_bytes(&make_rgb(1), 95, false).unwrap(), &long)), Some(long));
    }

    #[test]
    fn a_picture_taken_on_the_side_is_turned_when_it_is_opened() {
        // an EXIF block with the orientation alone
        let block = |turn: u8| {
            let mut b = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
            b.extend([turn, 0, 0, 0, 0, 0, 0, 0]);
            b
        };
        let dir = std::env::temp_dir().join(format!("astrot-io-side-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // bright in the corner at the top left of the file
        let mut img = Image::filled(32, 16, 1, 0.1).unwrap();
        for y in 0..8 {
            for x in 0..8 {
                img.data_mut()[y * 32 + x] = 0.9;
            }
        }
        // where the corner shows: (width, height, right, bottom)
        for (turn, want) in
            [(1u8, (32, 16, false, false)), (3, (32, 16, true, true)), (6, (16, 32, true, false)), (8, (16, 32, false, true))]
        {
            let jpeg = crate::export::jpeg_bytes(&img, 95, false).unwrap();
            let exif = block(turn);
            let mut file = jpeg[..2].to_vec();
            file.extend([0xFF, 0xE1]);
            file.extend(((exif.len() + 2) as u16).to_be_bytes());
            file.extend(&exif);
            file.extend(&jpeg[2..]);
            let path = dir.join("side.jpg");
            std::fs::write(&path, &file).unwrap();
            let got = crate::load_all_plan(&path).unwrap().remove(0).1;
            let (w, h) = (got.width(), got.height());
            assert_eq!((w, h), (want.0, want.1), "{turn}");
            let x = if want.2 { w - 3 } else { 2 };
            // held from the bottom row
            let y = if want.3 { 2 } else { h - 3 };
            assert!(got.data()[y * w + x] > 0.8 && got.data()[(h - 1 - y) * w + w - 1 - x] < 0.2, "{turn}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    use astrot_core::Image;

    fn make_rgb(c: usize) -> Image {
        let (w, h) = (11, 7);
        let n = w * h * c;
        Image::from_planar(w, h, c, (0..n).map(|i| ((i * 29 + 7) % 251) as f32 / 255.0).collect()).unwrap()
    }

    #[test]
    fn jpeg_roundtrip_rgb_is_close_for_unsharp_content() {
        // a gentle gradient: the encoder halves the colour like the engine, so content that
        // changes from a pixel to the next would lose it
        let (w, h) = (11usize, 7usize);
        let data: Vec<f32> = (0..3 * w * h)
            .map(|i| {
                let (c, y, x) = (i / (w * h), (i % (w * h)) / w, i % w);
                0.2 + 0.02 * x as f32 + 0.03 * y as f32 + 0.1 * c as f32
            })
            .collect();
        let img = Image::from_planar(w, h, 3, data).unwrap();
        let bytes = crate::export::jpeg_bytes(&img, 100, false).unwrap();
        let tmp = std::env::temp_dir().join("astrot-jpeg-rt.jpg");
        std::fs::write(&tmp, &bytes).unwrap();
        let back = read_jpeg(&tmp).unwrap();
        std::fs::remove_file(&tmp).ok();
        assert_eq!((back.width(), back.height(), back.channels()), (11, 7, 3));
        // Quality-100 JPEG on smooth synthetic content: well below 1% deviation.
        let err = img.data().iter().zip(back.data()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(err < 0.02, "max |d| = {err}");
    }

    #[test]
    fn jpeg_roundtrip_mono_becomes_rgb_like_tstar() {
        let img = make_rgb(1);
        let bytes = crate::export::jpeg_bytes(&img, 95, false).unwrap();
        let tmp = std::env::temp_dir().join("astrot-jpeg-rt-mono.jpg");
        std::fs::write(&tmp, &bytes).unwrap();
        let back = read_jpeg(&tmp).unwrap();
        std::fs::remove_file(&tmp).ok();
        // The reference loadStandard forces 3 channels even for a grey codestream.
        assert_eq!(back.channels(), 3);
        let (r, g, b) = (back.plane(0).unwrap(), back.plane(1).unwrap(), back.plane(2).unwrap());
        assert_eq!(r, g);
        assert_eq!(g, b);
        let err = img.data().iter().zip(r).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(err < 0.03, "max |d| = {err}");
    }

    #[test]
    fn not_a_jpeg_is_an_error() {
        let tmp = std::env::temp_dir().join("astrot-jpeg-bad.jpg");
        std::fs::write(&tmp, b"definitely not jpeg").unwrap();
        assert!(read_jpeg(&tmp).is_err());
        std::fs::remove_file(&tmp).ok();
    }
}
