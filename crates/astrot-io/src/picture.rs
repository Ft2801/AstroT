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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! The readers of WebP, BMP, NetPBM and JPEG XL: pictures with the first row at the top.

use std::path::Path;

use astrot_core::{Error, Image, Result, SampleFormat};

/// The picture from its interleaved bytes: colour as three channels, the alpha left out.
fn from_bytes(px: &[u8], w: usize, h: usize, spp: usize) -> Result<Image> {
    let mut data = vec![0f32; w * h * 3];
    for c in 0..3 {
        crate::parx::chunks_exact_mut_enum(&mut data[c * w * h..(c + 1) * w * h], w, |y, row| {
            for (x, v) in row.iter_mut().enumerate() {
                *v = f32::from(px[(y * w + x) * spp + c]) / 255.0;
            }
        });
    }
    let mut img = Image::from_planar(w, h, 3, data)?;
    img.meta.source_format = Some(SampleFormat::U8);
    img.meta.display_top_down = true;
    Ok(img)
}

/// The colour profile of a WebP: its `ICCP` chunk.
fn webp_icc(data: &[u8]) -> Option<Vec<u8>> {
    let mut at = 12;
    while let Some(head) = data.get(at..at + 8) {
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let end = (at + 8).checked_add(len)?;
        if head.starts_with(b"ICCP") {
            return data.get(at + 8..end).filter(|p| p.len() >= 128).map(<[u8]>::to_vec);
        }
        // a chunk of odd length is followed by one byte of padding
        at = end + (len & 1);
    }
    None
}

pub fn read_webp(path: &Path) -> Result<Image> {
    read_webp_bytes(path, &astrot_core::disk::read(path).map_err(|e| Error::io(path, e))?)
}

/// A WebP in memory; `path` names it in the errors.
pub fn read_webp_bytes(path: &Path, data: &[u8]) -> Result<Image> {
    let bad = |why: &str| Error::format("WebP", format!("{}: {why}", path.display()));
    let px = webp::Decoder::new(data).decode().ok_or_else(|| bad("damaged file or animation"))?;
    let (w, h) = (px.width() as usize, px.height() as usize);
    let spp = if px.is_alpha() { 4 } else { 3 };
    if px.len() < w * h * spp {
        return Err(bad("truncated picture"));
    }
    let mut img = from_bytes(&px, w, h, spp)?;
    img.meta.icc_profile = webp_icc(data);
    Ok(img)
}

pub fn read_bmp(path: &Path) -> Result<Image> {
    let data = astrot_core::disk::read(path).map_err(|e| Error::io(path, e))?;
    let px = image::load_from_memory_with_format(&data, image::ImageFormat::Bmp)
        .map_err(|e| Error::format("BMP", format!("{}: {e}", path.display())))?
        .into_rgb8();
    let (w, h) = (px.width() as usize, px.height() as usize);
    from_bytes(&px, w, h, 3)
}

/// A NetPBM picture: grey or colour, 8 or 16 bits.
pub fn read_pnm(path: &Path) -> Result<Image> {
    let bad = |why: String| Error::format("NetPBM", format!("{}: {why}", path.display()));
    let data = astrot_core::disk::read(path).map_err(|e| Error::io(path, e))?;
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(&data), image::ImageFormat::Pnm);
    // The memory a header may ask for goes with the size of the file (a black and white picture
    // holds eight pixels in a byte), not with what a damaged header says.
    let mut limits = image::Limits::no_limits();
    limits.max_alloc = Some(data.len() as u64 * 8 + 4096);
    reader.limits(limits);
    let px = reader.decode().map_err(|e| bad(e.to_string()))?;
    let (w, h) = (px.width() as usize, px.height() as usize);
    let (grey, deep) = (!px.color().has_color(), px.color().bytes_per_pixel() / px.color().channel_count() > 1);
    let (spp, samples) = if grey { (1, px.into_luma16().into_raw()) } else { (3, px.into_rgb16().into_raw()) };
    let values: Vec<f32> = crate::parx::map_collect(&samples[..], |&v| f32::from(v) / 65535.0);
    let mut img = Image::from_interleaved(w, h, spp, &values)?;
    img.meta.source_format = Some(if deep { SampleFormat::U16 } else { SampleFormat::U8 });
    img.meta.display_top_down = true;
    Ok(img)
}

/// A JPEG XL: grey or colour, 8 bits or more, turned as its header says. An animation gives its
/// first frame.
pub fn read_jxl(path: &Path) -> Result<Image> {
    let bad = |why: String| Error::format("JPEG XL", format!("{}: {why}", path.display()));
    let file = jxl_oxide::JxlImage::open_with_defaults(path).map_err(|e| bad(e.to_string()))?;
    if file.pixel_format().has_black() {
        return Err(bad("CMYK pictures are not supported".into()));
    }
    let render = file.render_frame(0).map_err(|e| bad(e.to_string()))?;
    let mut stream = render.stream_no_alpha();
    let (w, h, spp) = (stream.width() as usize, stream.height() as usize, stream.channels() as usize);
    let mut px = vec![0f32; w * h * spp];
    if stream.write_to_buffer(&mut px) != px.len() {
        return Err(bad("truncated picture".into()));
    }
    let mut img = Image::from_interleaved(w, h, spp, &px)?;
    img.meta.source_format = Some(match file.image_header().metadata.bit_depth.bits_per_sample() {
        0..=8 => SampleFormat::U8,
        9..=16 => SampleFormat::U16,
        _ => SampleFormat::F32,
    });
    // sRGB is what a picture without a profile is taken for
    if !file.rendered_cicp().is_some_and(|c| c[..2] == [1, 13]) {
        img.meta.icc_profile = Some(file.rendered_icc()).filter(|p| p.len() >= 128);
    }
    img.meta.display_top_down = true;
    Ok(img)
}

#[cfg(test)]
mod tests {
    /// A picture of 5 x 3 with a different value in every sample, red first.
    fn sample(x: usize, y: usize, c: usize) -> u8 {
        (20 + x * 40 + y * 13 + c * 5) as u8
    }

    fn check(name: &str, bytes: &[u8]) {
        let dir = std::env::temp_dir().join(format!("astrot_picture_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // the right extension, then an unknown one: the content tells the format
        for file in [format!("a.{name}"), "a.dat".to_string()] {
            let path = dir.join(file);
            std::fs::write(&path, bytes).unwrap();
            let img = crate::load(&path).unwrap();
            assert_eq!((img.width(), img.height(), img.channels()), (5, 3, 3));
            // held from the bottom row, as a FITS frame
            for c in 0..3 {
                for y in 0..3 {
                    for x in 0..5 {
                        let v = img.data()[c * 15 + (2 - y) * 5 + x];
                        assert_eq!((v * 255.0).round() as u8, sample(x, y, c), "{name} {x} {y} {c}");
                    }
                }
            }
        }
        std::fs::write(dir.join(format!("bad.{name}")), &bytes[..20]).unwrap();
        assert!(crate::load(dir.join(format!("bad.{name}"))).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bmp_opens_with_its_colours_and_its_rows_in_place() {
        // 24 bits: rows from the bottom, blue first, padded to four bytes
        let mut b = b"BM".to_vec();
        for v in [54u32 + 48, 0, 54, 40, 5, 3, 1 | (24 << 16), 0, 48, 0, 0, 0, 0] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for y in (0..3).rev() {
            for x in 0..5 {
                b.extend([sample(x, y, 2), sample(x, y, 1), sample(x, y, 0)]);
            }
            b.push(0);
        }
        check("bmp", &b);
    }

    #[test]
    fn a_netpbm_opens_as_it_was_written() {
        let mut b = b"P6\n# a comment\n5 3\n255\n".to_vec();
        for y in 0..3 {
            for x in 0..5 {
                b.extend((0..3).map(|c| sample(x, y, c)));
            }
        }
        check("ppm", &b);
        // what `savepnm` writes: 16 bits, grey and colour
        let path = std::env::temp_dir().join(format!("astrot_pnm_{}.pnm", std::process::id()));
        for channels in [1, 3] {
            let data: Vec<f32> = (0..15 * channels).map(|i| (i * 1201) as f32 / 65535.0).collect();
            let img = astrot_core::Image::from_planar(5, 3, channels, data).unwrap();
            std::fs::write(&path, crate::export::netpbm_bytes(&img, true).unwrap()).unwrap();
            let back = crate::load(&path).unwrap();
            assert_eq!((back.width(), back.height(), back.channels()), (5, 3, channels));
            assert!(back.data().iter().zip(img.data()).all(|(a, b)| (a - b).abs() < 1e-6), "{channels}");
        }
        // a header that asks for more than the file holds
        std::fs::write(&path, b"P5\n60000 60000\n65535\n12").unwrap();
        assert!(crate::load(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_webp_opens_with_its_colours_and_its_rows_in_place() {
        for spp in [3usize, 4] {
            let mut px = Vec::new();
            for y in 0..3 {
                for x in 0..5 {
                    px.extend((0..spp).map(|c| if c == 3 { 200 } else { sample(x, y, c) }));
                }
            }
            let layout = if spp == 4 { webp::PixelLayout::Rgba } else { webp::PixelLayout::Rgb };
            check("webp", &webp::Encoder::new(&px, layout, 5, 3).encode_lossless());
        }
    }

    #[test]
    fn a_jxl_opens_as_it_was_written() {
        // what `savejxl` writes, without loss: colour, then grey
        let colour: Vec<f32> = (0..3).flat_map(|c| (0..15).map(move |i| f32::from(sample(i % 5, i / 5, c)) / 255.0)).collect();
        let mut img = astrot_core::Image::from_planar(5, 3, 3, colour.clone()).unwrap();
        img.meta.display_top_down = true;
        let bytes = crate::export::jxl_bytes(&img, 100.0, 3, true, true, false).unwrap();
        check("jxl", &bytes);
        let grey = astrot_core::Image::from_planar(5, 3, 1, colour[..15].to_vec()).unwrap();
        let bytes = crate::export::jxl_bytes(&grey, 100.0, 3, true, true, false).unwrap();
        let path = std::env::temp_dir().join(format!("astrot_grey_{}.jxl", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        let back = crate::load(&path).unwrap();
        assert_eq!((back.width(), back.height(), back.channels()), (5, 3, 1));
        assert!(back.meta.icc_profile.is_none());
        let _ = std::fs::remove_file(&path);
    }
}
