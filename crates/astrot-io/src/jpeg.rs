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

use std::path::Path;

use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use astrot_core::{Error, Image, Result};

/// Extension names the reference lists as ordinary pictures.
pub fn is_jpeg_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg")
}

/// Load a JPEG file into a 3-channel [0, 1] RGB image.
pub fn read_jpeg(path: &Path) -> Result<Image> {
    let data = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    read_jpeg_bytes(path, &data)
}

/// Decode a JPEG buffer to interleaved RGB bytes, with its size.
///
/// This is the decoder every caller of the crate shares: the picture loader below and the
/// frames of an MJPEG movie of `avi`, which are one JPEG each.
pub fn decode_rgb_bytes(origin: &Path, data: &[u8]) -> Result<(Vec<u8>, usize, usize)> {
    let fmt_err = |e: zune_jpeg::errors::DecodeErrors| Error::format("JPEG", format!("{}: {e}", origin.display()));
    // Probe the headers first: CMYK/YCCK sources cannot be mapped to RGB
    // faithfully without ICC work, and TStar delegates that to OpenCV.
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
/// segments comes with the samples, so the colour of the picture is known (TStar read the
/// pixels through OpenCV and lost it).
pub fn read_jpeg_bytes(origin: &Path, data: &[u8]) -> Result<Image> {
    let (px, w, h) = decode_rgb_bytes(origin, data)?;
    let samples: Vec<f32> = crate::parx::map_collect(&px[..], |&v| f32::from(v) / 255.0);
    let mut img = Image::from_interleaved(w, h, 3, &samples)?;
    img.meta.icc_profile = icc_of(data);
    Ok(img)
}

/// The ICC profile carried by the APP2 `ICC_PROFILE` segments of a JPEG, joined in their order.
pub fn icc_of(data: &[u8]) -> Option<Vec<u8>> {
    let mut probe = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(data));
    probe.decode_headers().ok()?;
    probe.icc_profile().filter(|p| p.len() >= 128)
}

#[cfg(test)]
mod tests {
    use super::*;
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
        // TStar loadStandard forces 3 channels even for a grey codestream.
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
