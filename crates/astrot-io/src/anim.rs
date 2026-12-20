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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera).
// -----------------------------------------------------------------------------

//! Animated pictures from a list of 8-bit RGBA frames of one size: GIF, APNG and WebP. The frames
//! follow each other at a fixed rate, forever or once.

use std::io::BufWriter;
use std::path::Path;

use astrot_core::{Error, Result};

/// The file format of an animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimFormat {
    Gif,
    Apng,
    Webp,
}

impl AnimFormat {
    /// The extension of the file, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Gif => "gif",
            Self::Apng => "png",
            Self::Webp => "webp",
        }
    }
}

/// How the frames are played.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimOptions {
    /// How long each frame shows, in milliseconds (GIF keeps hundredths of a second, at least
    /// two of them, as the browsers play faster frames slower).
    pub delay_ms: u32,
    /// Play again from the start when the last frame has shown.
    pub repeat: bool,
}

/// The delay of a GIF frame in hundredths of a second.
fn gif_delay(ms: u32) -> u16 {
    (ms as f64 / 10.0).round().clamp(2.0, f64::from(u16::MAX)) as u16
}

/// Writes `frames` (RGBA, `width` x `height`, top row first) as an animation in `format` to
/// `path`. The file appears whole or not at all.
pub fn write_animation(
    path: impl AsRef<Path>,
    format: AnimFormat,
    width: usize,
    height: usize,
    frames: &[Vec<u8>],
    opt: AnimOptions,
) -> Result<()> {
    let bytes = encode_animation(format, width, height, frames, opt)?;
    let staged = astrot_core::atomic::StagedFile::new(path.as_ref())?;
    let mut f = staged.create()?;
    std::io::Write::write_all(&mut f, &bytes).map_err(|e| Error::io(path.as_ref(), e))?;
    drop(f);
    staged.publish()
}

/// The bytes of the animation [`write_animation`] writes.
pub fn encode_animation(format: AnimFormat, width: usize, height: usize, frames: &[Vec<u8>], opt: AnimOptions) -> Result<Vec<u8>> {
    let what = "write animation";
    if frames.is_empty() {
        return Err(Error::param(what, "there are no frames"));
    }
    if width == 0 || height == 0 || width > usize::from(u16::MAX) || height > usize::from(u16::MAX) {
        return Err(Error::param(what, format!("a frame of {width} x {height} pixels cannot be written")));
    }
    if frames.iter().any(|f| f.len() != width * height * 4) {
        return Err(Error::param(what, "the frames do not all have the same size"));
    }
    let delay = opt.delay_ms.max(1);
    match format {
        AnimFormat::Gif => {
            // The palette of every frame is chosen on every core; the encoder then writes them in order.
            let coded: Vec<gif::Frame<'static>> = crate::parx::map_collect(frames, |rgba| {
                let mut px = rgba.clone();
                let mut f = gif::Frame::from_rgba_speed(width as u16, height as u16, &mut px, 10);
                f.delay = gif_delay(delay);
                f
            });
            let mut out = Vec::new();
            {
                let mut enc =
                    gif::Encoder::new(&mut out, width as u16, height as u16, &[]).map_err(|e| Error::format("GIF", e.to_string()))?;
                enc.set_repeat(if opt.repeat { gif::Repeat::Infinite } else { gif::Repeat::Finite(0) })
                    .map_err(|e| Error::format("GIF", e.to_string()))?;
                for f in &coded {
                    enc.write_frame(f).map_err(|e| Error::format("GIF", e.to_string()))?;
                }
            }
            Ok(out)
        }
        AnimFormat::Apng => {
            let mut out = Vec::new();
            {
                let mut enc = png::Encoder::new(BufWriter::new(&mut out), width as u32, height as u32);
                enc.set_color(png::ColorType::Rgb);
                enc.set_depth(png::BitDepth::Eight);
                let png_err = |e: png::EncodingError| Error::format("APNG", e.to_string());
                enc.set_animated(frames.len() as u32, if opt.repeat { 0 } else { 1 }).map_err(png_err)?;
                let (num, den) = if delay <= u32::from(u16::MAX) { (delay as u16, 1000) } else { ((delay / 10).min(65535) as u16, 100) };
                enc.set_frame_delay(num, den).map_err(png_err)?;
                let mut w = enc.write_header().map_err(png_err)?;
                for f in frames {
                    let rgb: Vec<u8> = f.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
                    w.write_image_data(&rgb).map_err(png_err)?;
                }
                w.finish().map_err(png_err)?;
            }
            Ok(out)
        }
        AnimFormat::Webp => {
            let mut config = webp::WebPConfig::new().map_err(|()| Error::format("WebP", "the encoder could not start"))?;
            config.quality = 90.0;
            config.method = 4;
            let mut enc = webp::AnimEncoder::new(width as u32, height as u32, &config);
            enc.set_loop_count(if opt.repeat { 0 } else { 1 });
            enc.set_bgcolor([0, 0, 0, 255]);
            for (i, f) in frames.iter().enumerate() {
                let at = i64::try_from(i).unwrap_or(i64::MAX).saturating_mul(i64::from(delay));
                let at = i32::try_from(at).map_err(|_| Error::param(what, "the animation is too long for WebP"))?;
                enc.add_frame(webp::AnimFrame::from_rgba(f, width as u32, height as u32, at));
            }
            // The encoder sets the last frame to the mean time of the others, which is the delay;
            // a single frame keeps it as well.
            let data = enc.try_encode().map_err(|e| Error::format("WebP", format!("{e:?}")))?;
            Ok(data.to_vec())
        }
    }
}

/// `src` (RGBA, `w` x `h`) at `nw` x `nh`: each output pixel is the mean of the input pixels it
/// covers, or the nearest one when the picture grows.
pub fn resize_rgba(src: &[u8], w: usize, h: usize, nw: usize, nh: usize) -> Vec<u8> {
    if (w, h) == (nw, nh) {
        return src.to_vec();
    }
    let mut out = vec![0u8; nw * nh * 4];
    if w == 0 || h == 0 || nw == 0 || nh == 0 || src.len() < w * h * 4 {
        return out;
    }
    let (sx, sy) = (w as f64 / nw as f64, h as f64 / nh as f64);
    let span = |o: usize, s: f64, n: usize| {
        let a = ((o as f64 * s).floor() as usize).min(n - 1);
        let b = (((o + 1) as f64 * s).ceil() as usize).clamp(a + 1, n);
        (a, b)
    };
    crate::parx::chunks_mut_enum(&mut out[..], nw * 4, |y, row| {
        let (y0, y1) = span(y, sy, h);
        for x in 0..nw {
            let (x0, x1) = span(x, sx, w);
            let mut sum = [0u32; 4];
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let p = (yy * w + xx) * 4;
                    for c in 0..4 {
                        sum[c] += u32::from(src[p + c]);
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            for c in 0..4 {
                row[x * 4 + c] = ((sum[c] + n / 2) / n) as u8;
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn frames(n: usize, w: usize, h: usize) -> Vec<Vec<u8>> {
        (0..n).map(|i| (0..w * h).flat_map(|p| [(p * 7 + i * 40) as u8, (i * 60) as u8, (p % w * 20) as u8, 255]).collect()).collect()
    }

    #[test]
    fn gif_keeps_the_frames_the_delay_and_the_repeat() {
        let fr = frames(3, 12, 8);
        let bytes = encode_animation(AnimFormat::Gif, 12, 8, &fr, AnimOptions { delay_ms: 100, repeat: true }).unwrap();
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::RGBA);
        let mut d = opts.read_info(&bytes[..]).unwrap();
        assert_eq!((d.width(), d.height()), (12, 8));
        let mut n = 0;
        while let Some(f) = d.read_next_frame().unwrap() {
            assert_eq!(f.delay, 10);
            n += 1;
        }
        assert_eq!(n, 3);
        assert_eq!(d.repeat(), gif::Repeat::Infinite);
        assert_eq!(gif_delay(5), 2, "browsers slow down shorter frames");
    }

    #[test]
    fn apng_keeps_the_frames_the_delay_and_plays_once_when_asked() {
        let fr = frames(4, 10, 6);
        let bytes = encode_animation(AnimFormat::Apng, 10, 6, &fr, AnimOptions { delay_ms: 250, repeat: false }).unwrap();
        let dec = png::Decoder::new(std::io::Cursor::new(&bytes[..]));
        let mut r = dec.read_info().unwrap();
        let ctl = r.info().animation_control.unwrap();
        assert_eq!((ctl.num_frames, ctl.num_plays), (4, 1));
        let mut buf = vec![0u8; r.output_buffer_size()];
        let mut n = 0;
        while r.next_frame(&mut buf).is_ok() {
            let fc = r.info().frame_control.unwrap();
            assert_eq!(f64::from(fc.delay_num) / f64::from(fc.delay_den), 0.25);
            // the pixels come back as they went in (RGB)
            assert_eq!(&buf[..3], &fr[n][..3]);
            n += 1;
        }
        assert_eq!(n, 4);
    }

    #[test]
    fn webp_keeps_the_frames_and_the_delay_of_every_frame_the_last_too() {
        let fr = frames(3, 16, 16);
        let bytes = encode_animation(AnimFormat::Webp, 16, 16, &fr, AnimOptions { delay_ms: 200, repeat: true }).unwrap();
        let anim = webp::AnimDecoder::new(&bytes).decode().unwrap();
        assert_eq!(anim.len(), 3);
        assert_eq!(anim.loop_count, 0);
        let stamps: Vec<i32> = (&anim).into_iter().map(|f| f.get_time_ms()).collect();
        // the decoder gives the end time of every frame
        assert_eq!(stamps, vec![200, 400, 600]);
    }

    #[test]
    fn frames_of_other_sizes_are_refused_and_resizing_averages() {
        let mut fr = frames(2, 4, 4);
        fr[1].truncate(8);
        assert!(encode_animation(AnimFormat::Gif, 4, 4, &fr, AnimOptions { delay_ms: 100, repeat: true }).is_err());
        assert!(encode_animation(AnimFormat::Webp, 4, 4, &[], AnimOptions { delay_ms: 100, repeat: true }).is_err());
        // 2x2 to 1x1: the mean of the four pixels
        let src = [0u8, 0, 0, 255, 100, 100, 100, 255, 200, 200, 200, 255, 100, 100, 100, 255];
        assert_eq!(resize_rgba(&src, 2, 2, 1, 1), vec![100, 100, 100, 255]);
        // growing repeats the nearest pixel
        assert_eq!(resize_rgba(&src[..4], 1, 1, 2, 1), vec![0, 0, 0, 255, 0, 0, 0, 255]);
    }
}
