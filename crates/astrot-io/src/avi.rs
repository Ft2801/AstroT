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
// The container parser follows the published RIFF/AVI structure (Microsoft
// RIFF and AVI documentation, OpenDML extensions), reimplemented for AstroT in
// 2026. No source code of another program is copied here. The JPEG frames of an
// MJPEG stream are decoded by the JPEG decoder the crate already uses.
// -----------------------------------------------------------------------------

//! Reader for the AVI movies an acquisition program writes next to the SER
//! files: the planetary and lunar captures that never become a FITS sequence.
//!
//! The reader walks the RIFF tree, keeps the offsets of the frames of the first
//! video stream and decodes them one at a time, so a multi-gigabyte capture is
//! never held in memory twice. Three payloads are understood, which is what the
//! capture programs write for a camera that is not saving SER:
//!
//! | Payload | Frames |
//! |---|---|
//! | uncompressed DIB, 8 / 24 / 32 bits per pixel | grey or RGB, bottom up or top down |
//! | `Y800` | 8-bit grey |
//! | `MJPG` | one JPEG per frame, decoded to RGB |
//!
//! 16-bit uncompressed and bitfield payloads are refused with a clear message
//! instead of being misread: their byte order depends on the capture program and
//! a wrong guess silently corrupts a planet.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use astrot_core::{Error, Image, Result};

/// Extension check for the callers that scan a folder.
pub fn is_avi_ext(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "avi" | "mov" | "mp4" | "webm" | "mpg" | "mpeg")
}

/// What the video stream of the file holds, as the headers declare it.
#[derive(Debug, Clone, PartialEq)]
pub struct AviHeader {
    pub width: usize,
    pub height: usize,
    /// Frames found in the `movi` list (the header count is reported separately).
    pub frames: usize,
    /// The count written in the main header, which some writers leave at zero.
    pub declared_frames: usize,
    /// Microseconds per frame from the main header (0 when absent).
    pub micro_per_frame: u32,
    /// Handler of the stream (`DIB `, `MJPG`, `Y800`, ...), trimmed.
    pub handler: String,
    /// Compression of the bitmap header (empty for a plain BI_RGB payload).
    pub compression: String,
    pub bits_per_pixel: u16,
    /// Channels the reader produces: 1 for a grey or Bayer payload, 3 for a colour one.
    pub planes: usize,
    /// True when the stored rows run from the bottom of the picture, the DIB default.
    pub bottom_up: bool,
}

impl AviHeader {
    /// Frames per second, or 0 when the header does not declare a rate.
    pub fn fps(&self) -> f64 {
        if self.micro_per_frame == 0 { 0.0 } else { 1_000_000.0 / f64::from(self.micro_per_frame) }
    }
}

/// One AVI file opened for reading.
#[derive(Debug)]
pub struct AviReader {
    path: PathBuf,
    header: AviHeader,
    file: Mutex<File>,
    /// `(offset, size)` of every frame chunk of the first video stream.
    chunks: Vec<(u64, u32)>,
}

fn le_u16(b: &[u8], off: usize) -> u16 {
    if off + 2 > b.len() { 0 } else { u16::from_le_bytes([b[off], b[off + 1]]) }
}

fn le_u32(b: &[u8], off: usize) -> u32 {
    if off + 4 > b.len() { 0 } else { u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]) }
}

fn fourcc(b: &[u8], off: usize) -> String {
    if off + 4 > b.len() || b[off..off + 4].iter().all(|&c| c == 0) {
        return String::new();
    }
    let s: String = b[off..off + 4].iter().map(|&c| if c.is_ascii_graphic() || c == b' ' { char::from(c) } else { '.' }).collect();
    s.trim_end().to_string()
}

/// A chunk header of a RIFF file: what it is and where its payload is.
struct Chunk {
    id: String,
    offset: u64,
    size: u32,
}

/// Read one chunk header at `pos` and return it with the offset of the next one.
fn read_chunk(f: &mut File, pos: u64, end: u64) -> Result<Option<(Chunk, u64)>> {
    if pos + 8 > end {
        return Ok(None);
    }
    let mut h = [0u8; 8];
    f.seek(SeekFrom::Start(pos)).map_err(|e| Error::io("<avi>", e))?;
    f.read_exact(&mut h).map_err(|e| Error::io("<avi>", e))?;
    let size = le_u32(&h, 4);
    let id = fourcc(&h, 0);
    let payload = pos + 8;
    // Chunks are word aligned: an odd payload is followed by one pad byte.
    let next = payload + u64::from(size) + u64::from(size % 2);
    Ok(Some((Chunk { id, offset: payload, size }, next)))
}

impl AviReader {
    /// Open a movie and index its frames.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let mut f = File::open(&path).map_err(|e| Error::io(&path, e))?;
        let end = f.metadata().map_err(|e| Error::io(&path, e))?.len();
        let mut head = [0u8; 12];
        if end < 12 {
            return Err(Error::param("AVI", format!("{}: file too short for a RIFF header", path.display())));
        }
        f.read_exact(&mut head).map_err(|e| Error::io(&path, e))?;
        if &head[..4] != b"RIFF" || &head[8..12] != b"AVI " {
            return Err(Error::param("AVI", format!("{}: not an AVI movie (RIFF type is {})", path.display(), fourcc(&head, 8))));
        }
        let mut main = vec![0u8; 56];
        let mut stream = vec![0u8; 56];
        let mut bitmap: Vec<u8> = Vec::new();
        let mut chunks: Vec<(u64, u32)> = Vec::new();
        let mut pos = 12u64;
        while let Some((ch, next)) = read_chunk(&mut f, pos, end)? {
            if ch.id == "LIST" {
                // The list type lives in the first four bytes of the payload.
                let mut t = [0u8; 4];
                f.seek(SeekFrom::Start(ch.offset)).map_err(|e| Error::io(&path, e))?;
                f.read_exact(&mut t).map_err(|e| Error::io(&path, e))?;
                match &t {
                    b"hdrl" => {
                        let hdrl_end = ch.offset + u64::from(ch.size);
                        let mut p = ch.offset + 4;
                        while let Some((sub, n)) = read_chunk(&mut f, p, hdrl_end)? {
                            match sub.id.as_str() {
                                "avih" => {
                                    main.resize(sub.size as usize, 0);
                                    f.seek(SeekFrom::Start(sub.offset)).map_err(|e| Error::io(&path, e))?;
                                    f.read_exact(&mut main).map_err(|e| Error::io(&path, e))?;
                                }
                                "LIST" => {
                                    // `strl`: the stream of the video (header, then bitmap header).
                                    let mut lt = [0u8; 4];
                                    f.seek(SeekFrom::Start(sub.offset)).map_err(|e| Error::io(&path, e))?;
                                    f.read_exact(&mut lt).map_err(|e| Error::io(&path, e))?;
                                    if &lt == b"strl" {
                                        let strl_end = sub.offset + u64::from(sub.size);
                                        let mut q = sub.offset + 4;
                                        while let Some((s2, m)) = read_chunk(&mut f, q, strl_end)? {
                                            match s2.id.as_str() {
                                                "strh" => {
                                                    stream.resize(s2.size.min(56) as usize, 0);
                                                    f.seek(SeekFrom::Start(s2.offset)).map_err(|e| Error::io(&path, e))?;
                                                    f.read_exact(&mut stream).map_err(|e| Error::io(&path, e))?;
                                                }
                                                "strf" => {
                                                    bitmap.resize(s2.size.min(48) as usize, 0);
                                                    f.seek(SeekFrom::Start(s2.offset)).map_err(|e| Error::io(&path, e))?;
                                                    f.read_exact(&mut bitmap).map_err(|e| Error::io(&path, e))?;
                                                }
                                                _ => {}
                                            }
                                            q = m;
                                        }
                                    }
                                }
                                _ => {}
                            }
                            p = n;
                        }
                    }
                    b"movi" => {
                        let movi_end = ch.offset + u64::from(ch.size);
                        Self::collect_frames(&mut f, ch.offset + 4, movi_end, &mut chunks)?;
                    }
                    _ => {}
                }
            }
            pos = next;
        }
        if bitmap.len() < 40 {
            return Err(Error::param("AVI", format!("{}: no video stream bitmap header", path.display())));
        }
        let stream_type = fourcc(&stream, 0);
        if !stream_type.is_empty() && stream_type != "vids" {
            return Err(Error::unsupported("AVI", format!("{}: the first stream is not a video stream", path.display())));
        }
        let bitmap_width = i32::from_le_bytes([bitmap[4], bitmap[5], bitmap[6], bitmap[7]]);
        let bitmap_height = i32::from_le_bytes([bitmap[8], bitmap[9], bitmap[10], bitmap[11]]);
        let bits = le_u16(&bitmap, 14);
        let compression = fourcc(&bitmap, 16);
        let handler = fourcc(&stream, 4);
        let main_width = le_u32(&main, 32) as usize;
        let main_height = le_u32(&main, 36) as usize;
        let declared_frames = le_u32(&main, 16) as usize;
        let micro_per_frame = le_u32(&main, 0);
        if chunks.is_empty() {
            return Err(Error::param("AVI", format!("{}: the movie holds no frame", path.display())));
        }
        let (width, height) = if bitmap_width > 0 {
            (bitmap_width as usize, bitmap_height.unsigned_abs() as usize)
        } else if main_width > 0 && main_height > 0 {
            (main_width, main_height)
        } else {
            return Err(Error::param("AVI", format!("{}: the video stream has no size", path.display())));
        };
        let mut codec = if compression.is_empty() { handler.clone() } else { compression.clone() };
        // A four character code of NUL bytes reads as dots here: it is no codec at all.
        if codec.chars().all(|c| c == '.') {
            codec.clear();
        }
        let planes = match codec.as_str() {
            "MJPG" => 3,
            _ => 1,
        };
        // A compressed payload declares no depth; only an uncompressed one decides the layout.
        let grey_codec = matches!(codec.as_str(), "Y800" | "Y8  " | "GREY" | "Y8");
        let planes = if codec == "MJPG" || (!grey_codec && bits >= 24) { 3 } else { planes };
        let header = AviHeader {
            width,
            height,
            frames: chunks.len(),
            declared_frames,
            micro_per_frame,
            handler,
            compression,
            bits_per_pixel: bits,
            planes,
            bottom_up: bitmap_height > 0,
        };
        Ok(AviReader { path, header, file: Mutex::new(f), chunks })
    }

    /// Walk a region of `movi` (and the `rec ` lists inside it) for frame chunks.
    fn collect_frames(f: &mut File, mut pos: u64, end: u64, out: &mut Vec<(u64, u32)>) -> Result<()> {
        while let Some((ch, next)) = read_chunk(f, pos, end)? {
            if ch.id == "LIST" {
                let mut t = [0u8; 4];
                f.seek(SeekFrom::Start(ch.offset)).map_err(|e| Error::io("<avi>", e))?;
                if f.read_exact(&mut t).is_ok() && &t == b"rec " {
                    Self::collect_frames(f, ch.offset + 4, ch.offset + u64::from(ch.size), out)?;
                }
            } else if ch.id.len() == 4 && ch.id.ends_with("dc") || ch.id.len() == 4 && ch.id.ends_with("db") {
                out.push((ch.offset, ch.size));
            }
            pos = next;
        }
        Ok(())
    }

    /// The parsed header.
    pub fn header(&self) -> &AviHeader {
        &self.header
    }

    /// The file this reader reads.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Decode frame `index` as an image whose plane row 0 is the bottom of the
    /// picture, the order every other reader of the crate produces.
    pub fn frame(&self, index: usize) -> Result<Image> {
        let (off, size) = *self
            .chunks
            .get(index)
            .ok_or_else(|| Error::param("AVI", format!("frame {index} exceeds the {} frames of the file", self.chunks.len())))?;
        let mut payload = vec![0u8; size as usize];
        {
            let mut f =
                self.file.lock().map_err(|_| Error::Internal { op: "AVI".into(), message: "the movie handle is poisoned".into() })?;
            f.seek(SeekFrom::Start(off)).map_err(|e| Error::io(&self.path, e))?;
            f.read_exact(&mut payload).map_err(|e| Error::io(&self.path, e))?;
        }
        let (w, h) = (self.header.width, self.header.height);
        let mut codec = if self.header.compression.is_empty() { self.header.handler.clone() } else { self.header.compression.clone() };
        if codec.chars().all(|c| c == '.') {
            codec.clear();
        }
        match codec.as_str() {
            "MJPG" => self.decode_mjpeg(&payload, w, h),
            "Y800" | "Y8  " | "GREY" | "Y8" => Self::decode_grey(&payload, w, h, self.header.bottom_up),
            _ if self.header.bits_per_pixel == 8 && codec.is_empty() => Self::decode_grey(&payload, w, h, self.header.bottom_up),
            _ if (self.header.bits_per_pixel == 24 || self.header.bits_per_pixel == 32) && matches!(codec.as_str(), "" | "DIB ") => {
                Self::decode_bgr(&payload, w, h, self.header.bits_per_pixel, self.header.bottom_up)
            }
            other => Err(Error::unsupported(
                "AVI",
                format!("{}: payload `{}` with {} bits per pixel", self.path.display(), other, self.header.bits_per_pixel),
            )),
        }
    }

    /// One 8-bit plane: a grey frame or the raw samples of a colour camera.
    fn decode_grey(payload: &[u8], w: usize, h: usize, bottom_up: bool) -> Result<Image> {
        let n = w * h;
        if payload.len() < n {
            return Err(Error::format("AVI", format!("frame of {} bytes for {w}x{h} pixels", payload.len())));
        }
        let mut planes = vec![0f32; n];
        crate::parx::chunks_mut_enum(&mut (planes)[..], w, |y, row_out| {
            if y >= h {
                return;
            }
            let src = if bottom_up { y } else { h - 1 - y };
            for x in 0..w {
                row_out[x] = f32::from(payload[src * w + x]) / 255.0;
            }
        });
        Image::from_planar(w, h, 1, planes)
    }

    /// Uncompressed 24 or 32-bit BGR(A) rows.
    fn decode_bgr(payload: &[u8], w: usize, h: usize, bits: u16, bottom_up: bool) -> Result<Image> {
        let bpp = (bits / 8) as usize;
        let need = w * h * bpp;
        if payload.len() < need {
            return Err(Error::format("AVI", format!("frame of {} bytes for {w}x{h}x{bpp} bytes", payload.len())));
        }
        let n = w * h;
        let mut planes = vec![0f32; n * 3];
        if w > 0 && h > 0 {
            let (r_plane, rest) = planes.split_at_mut(n);
            let (g_plane, b_plane) = rest.split_at_mut(n);
            crate::parx::chunks_mut_enum3(r_plane, g_plane, b_plane, w, |y, r_row, g_row, b_row| {
                let src = if bottom_up { y } else { h - 1 - y };
                let row_off = src * w * bpp;
                for x in 0..w {
                    let o = row_off + x * bpp;
                    r_row[x] = f32::from(payload[o + 2]) / 255.0;
                    g_row[x] = f32::from(payload[o + 1]) / 255.0;
                    b_row[x] = f32::from(payload[o]) / 255.0;
                }
            });
        }
        Image::from_planar(w, h, 3, planes)
    }

    /// One JPEG frame, decoded to RGB by the crate JPEG decoder.
    fn decode_mjpeg(&self, payload: &[u8], w: usize, h: usize) -> Result<Image> {
        let (rgb, dw, dh) = crate::jpeg::decode_rgb_bytes(&self.path, payload)?;
        if dw != w || dh != h {
            return Err(Error::format(
                "AVI",
                format!("{}: a frame decodes to {dw}x{dh}, the stream header says {w}x{h}", self.path.display()),
            ));
        }
        let n = w * h;
        let mut planes = vec![0f32; n * 3];
        // JPEG rows run from the top: the planes of the crate start at the bottom.
        if w > 0 && h > 0 {
            let (r_plane, rest) = planes.split_at_mut(n);
            let (g_plane, b_plane) = rest.split_at_mut(n);
            crate::parx::chunks_mut_enum3(r_plane, g_plane, b_plane, w, |y, r_row, g_row, b_row| {
                let src = h - 1 - y;
                let row_off = src * w * 3;
                for x in 0..w {
                    let o = row_off + x * 3;
                    r_row[x] = f32::from(rgb[o]) / 255.0;
                    g_row[x] = f32::from(rgb[o + 1]) / 255.0;
                    b_row[x] = f32::from(rgb[o + 2]) / 255.0;
                }
            });
        }
        Image::from_planar(w, h, 3, planes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_avi_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("clip.avi")
    }

    fn chunk(id: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(id);
        v.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        v.extend_from_slice(payload);
        if payload.len() % 2 == 1 {
            v.push(0);
        }
        v
    }

    fn riff(children: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&((children.len() + 4) as u32).to_le_bytes());
        v.extend_from_slice(b"AVI ");
        v.extend_from_slice(children);
        v
    }

    /// A smaller AVI with one video stream, one `movi` list and the given frames.
    fn build(w: u32, h: u32, bits: u16, codec: &[u8; 4], frames: &[Vec<u8>], bottom_up: bool) -> Vec<u8> {
        let mut avih = vec![0u8; 56];
        avih[0..4].copy_from_slice(&40_000u32.to_le_bytes());
        avih[16..20].copy_from_slice(&(frames.len() as u32).to_le_bytes());
        avih[32..36].copy_from_slice(&w.to_le_bytes());
        avih[36..40].copy_from_slice(&h.to_le_bytes());
        let mut strh = vec![0u8; 56];
        strh[0..4].copy_from_slice(b"vids");
        strh[4..8].copy_from_slice(codec);
        strh[20..24].copy_from_slice(&1u32.to_le_bytes());
        strh[24..28].copy_from_slice(&25u32.to_le_bytes());
        strh[32..36].copy_from_slice(&(frames.len() as u32).to_le_bytes());
        let mut strf = vec![0u8; 40];
        strf[0..4].copy_from_slice(&40u32.to_le_bytes());
        strf[4..8].copy_from_slice(&(w as i32).to_le_bytes());
        let signed_h = if bottom_up { h as i32 } else { -(h as i32) };
        strf[8..12].copy_from_slice(&signed_h.to_le_bytes());
        strf[12..14].copy_from_slice(&1u16.to_le_bytes());
        strf[14..16].copy_from_slice(&bits.to_le_bytes());
        if codec != b"\0\0\0\0" {
            strf[16..20].copy_from_slice(codec);
        }
        let strl_body = [chunk(b"strh", &strh), chunk(b"strf", &strf)].concat();
        let mut strl = Vec::new();
        strl.extend_from_slice(b"LIST");
        strl.extend_from_slice(&((strl_body.len() + 4) as u32).to_le_bytes());
        strl.extend_from_slice(b"strl");
        strl.extend_from_slice(&strl_body);
        let hdrl_body = [chunk(b"avih", &avih), strl].concat();
        let mut hdrl = Vec::new();
        hdrl.extend_from_slice(b"LIST");
        hdrl.extend_from_slice(&((hdrl_body.len() + 4) as u32).to_le_bytes());
        hdrl.extend_from_slice(b"hdrl");
        hdrl.extend_from_slice(&hdrl_body);
        let movi_body: Vec<u8> = frames.iter().map(|f| chunk(b"00dc", f)).collect::<Vec<_>>().concat();
        let mut movi = Vec::new();
        movi.extend_from_slice(b"LIST");
        movi.extend_from_slice(&((movi_body.len() + 4) as u32).to_le_bytes());
        movi.extend_from_slice(b"movi");
        movi.extend_from_slice(&movi_body);
        riff(&[hdrl, movi].concat())
    }

    #[test]
    fn a_grey_movie_is_read_frame_by_frame() {
        let path = tmp("grey");
        // Two 3x2 frames, rows stored from the bottom (the DIB default).
        let f0 = vec![0u8, 10, 20, 30, 40, 50];
        let f1 = vec![60u8, 70, 80, 90, 100, 110];
        let bytes = build(3, 2, 8, b"Y800", &[f0.clone(), f1.clone()], true);
        let mut file = File::create(&path).unwrap();
        file.write_all(&bytes).unwrap();
        drop(file);
        let r = AviReader::open(&path).unwrap();
        assert_eq!(r.header().frames, 2);
        assert_eq!((r.header().width, r.header().height), (3, 2));
        assert_eq!(r.header().planes, 1);
        assert!((r.header().fps() - 25.0).abs() < 1e-9);
        let img = r.frame(1).unwrap();
        let d = img.data();
        assert!((d[0] - 60.0 / 255.0).abs() < 1e-6);
        assert!((d[5] - 110.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn a_bottom_up_colour_movie_keeps_the_sky_the_right_way_round() {
        let path = tmp("rgb");
        // A 2x1 frame: the left pixel is pure red, the right one pure blue (BGR on disk).
        let f0 = vec![0u8, 0, 255, 255, 0, 0];
        let bytes = build(2, 1, 24, b"\0\0\0\0", &[f0], true);
        let mut file = File::create(&path).unwrap();
        file.write_all(&bytes).unwrap();
        drop(file);
        let r = AviReader::open(&path).unwrap();
        assert_eq!(r.header().planes, 3);
        let img = r.frame(0).unwrap();
        assert_eq!(img.channels(), 3);
        let d = img.data();
        // Planar layout: R[0..2], G[2..4], B[4..6].
        assert!((d[0] - 1.0).abs() < 1e-6, "red at the left pixel: {}", d[0]);
        assert!((d[1] - 0.0).abs() < 1e-6, "no red at the right pixel: {}", d[1]);
        assert!((d[2] - 0.0).abs() < 1e-6);
        assert!((d[5] - 1.0).abs() < 1e-6, "blue at the right pixel: {}", d[5]);
    }

    #[test]
    fn a_top_down_movie_is_flipped_on_the_way_in() {
        let path = tmp("topdown");
        let f0 = vec![10u8, 20, 30, 40, 60, 50];
        let bytes = build(3, 2, 8, b"Y800", &[f0], false);
        let mut file = File::create(&path).unwrap();
        file.write_all(&bytes).unwrap();
        drop(file);
        let r = AviReader::open(&path).unwrap();
        assert!(!r.header().bottom_up);
        let d = r.frame(0).unwrap();
        // Stored row 0 is the top row, so plane row 0 (the bottom) is the second stored row.
        assert!((d.data()[0] - 40.0 / 255.0).abs() < 1e-6, "{}", d.data()[0]);
    }

    #[test]
    fn an_mjpeg_stream_decodes_each_jpeg_frame() {
        let path = tmp("mjpeg");
        // A 4x4 grey JPEG, made by the crate encoder, is a valid MJPG frame.
        let img = Image::from_planar(4, 4, 1, vec![0.5f32; 16]).unwrap();
        let jpg = crate::export::jpeg_bytes(&img, 90, true).unwrap();
        let bytes = build(4, 4, 24, b"MJPG", &[jpg.clone(), jpg], true);
        let mut file = File::create(&path).unwrap();
        file.write_all(&bytes).unwrap();
        drop(file);
        let r = AviReader::open(&path).unwrap();
        assert_eq!(r.header().planes, 3);
        assert_eq!(r.header().frames, 2);
        let d = r.frame(0).unwrap();
        assert_eq!(d.channels(), 3);
        for v in d.data() {
            assert!((v - 0.5).abs() < 0.02, "{v}");
        }
    }

    #[test]
    fn a_payload_the_reader_does_not_know_is_refused() {
        let path = tmp("bad");
        let bytes = build(2, 2, 16, b"RGB ", &[vec![0u8; 8]], true);
        let mut file = File::create(&path).unwrap();
        file.write_all(&bytes).unwrap();
        drop(file);
        let r = AviReader::open(&path).unwrap();
        let err = r.frame(0).unwrap_err().to_string();
        assert!(err.contains("payload"), "{err}");
        assert!(err.contains("16 bits"), "{err}");
    }

    #[test]
    fn a_file_that_is_not_a_movie_is_refused() {
        let path = tmp("notavi");
        let mut file = File::create(&path).unwrap();
        file.write_all(b"RIFF\x10\0\0\0WAVEfmt ").unwrap();
        drop(file);
        let err = AviReader::open(&path).unwrap_err().to_string();
        assert!(err.contains("not an AVI movie"), "{err}");
    }
}
