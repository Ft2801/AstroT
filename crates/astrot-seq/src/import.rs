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

//! From a capture file to a sequence: the SER and AVI movies an acquisition program leaves in
//! the folder become a `T S` sequence the rest of the engine can register and stack.
//!
//! A SER file is not rewritten: it is copied (hard linked when the file system allows it) under
//! the name of the sequence and described by the `.seq` file, because a SER sequence reads its
//! frames straight from the container. An AVI movie cannot be read frame by frame by the
//! sequence layer, so its frames are decoded once and written into a new SER container, which
//! keeps the capture intact (a planetary clip is 8-bit and the SER holds 8-bit samples) and
//! gives the stacking engine the same frames it would have had from a native SER capture.
//!
//! The Bayer pattern of a colour camera is kept as data, not applied: the frames stay CFA and
//! the demosaicing happens in the stacking stage, where the engine does it.
//! That way a clip can still be debayered with a different algorithm later.

use std::path::{Path, PathBuf};

use astrot_core::{Error, Result};
use astrot_io::ser::{SerDepth, SerReader, SerWriter};

use crate::convert::ConvertReport;
use crate::seqfile::{SeqType, Sequence};

/// What an import has to do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportOptions {
    /// Name of the sequence to create (without extension).
    pub dest_root: String,
    /// Source file, relative to the working directory. Empty: the only SER or AVI of the folder.
    pub source: Option<String>,
    /// Bayer pattern to record on a single plane capture (`rggb`, `bggr`, `gbrg`, `grbg`).
    /// Empty keeps the file as it is: grey or, for a SER, whatever the header declares.
    pub bayer: String,
    /// Write the samples of an 8-bit capture on 16 bits. The masters stacked from it are then on
    /// the scale of the calibrated frames: the stack of an 8-bit film keeps its values 0 to 255.
    pub deep: bool,
}

/// The first SER or AVI file of a folder, in name order.
fn sole_capture(cwd: &Path) -> Result<PathBuf> {
    if std::fs::read_dir(cwd).is_err() {
        return Err(Error::param("import", "the working directory cannot be read"));
    }
    let mut found: Vec<PathBuf> = astrot_core::disk::entries(cwd)
        .into_iter()
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("ser") || astrot_io::avi::is_avi_ext(e)))
        .collect();
    found.sort();
    match found.len() {
        0 => Err(Error::param("import", "no SER or AVI file in the working directory")),
        1 => Ok(found[0].clone()),
        _ => Err(Error::param("import", "several captures in the working directory: name the one to import with -from=")),
    }
}

/// The `.seq` a capture leaves behind, ready to be registered.
fn write_sequence(dir: &Path, name: &str, frames: usize, width: usize, height: usize, planes: i32, depth: SerDepth) -> Result<Sequence> {
    let mut seq = Sequence::new_regular(dir.to_path_buf(), name, 0, frames as i32, 0);
    seq.seq_type = SeqType::Ser;
    seq.rx = width;
    seq.ry = height;
    seq.nb_layers = planes;
    seq.bitpix = match depth {
        SerDepth::U8 => 8,
        SerDepth::U16 => 20,
    };
    seq.write()?;
    Ok(seq)
}

/// Copy the container next to the sequence (a hard link when the file system has them).
fn place_container(src: &Path, dest: &Path) -> Result<()> {
    // the same capture under the name of the sequence, also in other letter case: it is in place
    if astrot_core::paths::same_file(src, dest) {
        return Ok(());
    }
    if dest.exists() {
        std::fs::remove_file(dest).map_err(|e| Error::io(dest, e))?;
    }
    if std::fs::hard_link(src, dest).is_ok() {
        return Ok(());
    }
    std::fs::copy(src, dest).map(|_| ()).map_err(|e| Error::io(dest, e))
}

/// Writes the frames of an 8-bit container on 16 bits, with the same picture.
fn deepen_container(mut reader: SerReader, dest: &Path, messages: &mut Vec<String>) -> Result<()> {
    let header = reader.header().clone();
    let mut writer = SerWriter::create(dest)?;
    for i in 0..header.frame_count as usize {
        let img = astrot_core::Image::from_planar(header.width, header.height, header.color.planes(), reader.frame_planes(i)?)?;
        writer.append(&img, SerDepth::U16, messages)?;
    }
    writer.finish(messages).map(|_| ())
}

/// Import a SER movie: the container is placed under the name of the sequence and described by
/// its `.seq` file. The frame count, the geometry, the colour id and the depth come from the
/// header the capture program wrote.
fn import_ser(cwd: &Path, src: &Path, opts: &ImportOptions, messages: &mut Vec<String>) -> Result<ConvertReport> {
    let reader = SerReader::open(src)?;
    let header = reader.header().clone();
    let planes = header.color.planes() as i32;
    let depth = header.depth;
    let frames = header.frame_count as usize;
    messages.extend(header.warnings.iter().cloned());
    if frames == 0 {
        return Err(Error::param("import", format!("{}: the SER file holds no frame", src.display())));
    }
    let dest = cwd.join(format!("{}.ser", opts.dest_root));
    let deepen = opts.deep && depth == SerDepth::U8;
    if deepen {
        if astrot_core::paths::same_file(src, &dest) {
            return Err(Error::param("import", "the 16-bit copy would replace the capture: give the sequence another name"));
        }
        deepen_container(reader, &dest, messages)?;
    } else {
        place_container(src, &dest)?;
    }
    let depth = if deepen { SerDepth::U16 } else { depth };
    messages.push(format!(
        "Imported SER {}: {}x{}, {} frame(s), {} bits, {}",
        src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        header.width,
        header.height,
        frames,
        match depth {
            SerDepth::U8 => 8,
            SerDepth::U16 => 16,
        },
        if planes == 3 { "colour" } else { "single plane" }
    ));
    if !header.timestamps.is_empty() {
        messages.push(format!("Timestamps: {} recorded in the file", header.timestamps.len()));
    }
    let seq = write_sequence(cwd, &opts.dest_root, frames, header.width, header.height, planes, depth)?;
    messages.push(format!("Created sequence {} with {} frame(s)", seq.name, frames));
    Ok(ConvertReport { seq, converted: frames, messages: std::mem::take(messages) })
}

/// Import an AVI movie: every frame is decoded and written into a SER container, then the
/// sequence is described by its `.seq` file.
fn import_avi(cwd: &Path, src: &Path, opts: &ImportOptions, messages: &mut Vec<String>) -> Result<ConvertReport> {
    let reader = astrot_io::avi::AviReader::open(src)?;
    let header = reader.header().clone();
    let dest = cwd.join(format!("{}.ser", opts.dest_root));
    let mut writer = SerWriter::create(&dest)?;
    let bayer = bayer_card(&opts.bayer);
    let mut written = 0usize;
    for i in 0..header.frames {
        let mut img = reader.frame(i)?;
        if let Some(card) = &bayer {
            // Raw colour frames of a one-shot camera: the samples are CFA and stay CFA.
            img.meta.set("BAYERPAT", astrot_core::CardValue::Str(card.clone()), "");
        }
        // Every payload the reader decodes is 8-bit: an uncompressed frame of bytes, a grey
        // frame, or the 8-bit samples of a JPEG.
        let depth = if opts.deep { SerDepth::U16 } else { SerDepth::U8 };
        if let Err(e) = writer.append(&img, depth, messages) {
            let text = e.to_string();
            let _ = std::fs::remove_file(&dest);
            return Err(Error::param("import", format!("frame {i} could not be written: {text}")));
        }
        written += 1;
    }
    let frames = writer.finish(messages)? as usize;
    if frames != written {
        return Err(Error::param("import", format!("only {frames} of {written} frames reached the file")));
    }
    let planes = if header.planes == 3 { 3 } else { 1 };
    messages.push(format!(
        "Imported AVI {}: {}x{}, {} frame(s), {}",
        src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        header.width,
        header.height,
        frames,
        match header.planes {
            3 => "colour".to_string(),
            _ => match &bayer {
                Some(b) => format!("single plane, Bayer {b}"),
                None => "single plane".to_string(),
            },
        }
    ));
    if header.fps() > 0.0 {
        messages.push(format!("Frame rate: {:.3} frames per second", header.fps()));
    }
    let seq = write_sequence(
        cwd,
        &opts.dest_root,
        frames,
        header.width,
        header.height,
        planes,
        if opts.deep { SerDepth::U16 } else { SerDepth::U8 },
    )?;
    messages.push(format!("Created sequence {} with {} frame(s)", seq.name, frames));
    Ok(ConvertReport { seq, converted: frames, messages: std::mem::take(messages) })
}

/// The FITS card name of a Bayer pattern given on the command line.
fn bayer_card(value: &str) -> Option<String> {
    match value.to_ascii_uppercase().as_str() {
        "RGGB" | "BGGR" | "GBRG" | "GRBG" => Some(value.to_ascii_uppercase()),
        _ => None,
    }
}

/// Import `opts.source`, or the only capture of the working directory, as `opts.dest_root`.
pub fn import(cwd: &Path, opts: &ImportOptions) -> Result<ConvertReport> {
    if opts.dest_root.is_empty() || opts.dest_root.starts_with('-') {
        return Err(Error::param("import", "the first argument is the name of the sequence and shall not start with a -"));
    }
    if opts.dest_root.contains(['/', '\\']) {
        return Err(Error::param("import", format!("the sequence name {} contains forbidden characters", opts.dest_root)));
    }
    let src = match &opts.source {
        Some(s) if !s.is_empty() => cwd.join(s),
        _ => sole_capture(cwd)?,
    };
    if !src.is_file() {
        return Err(Error::param("import", format!("{}: no such file", src.display())));
    }
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mut messages = Vec::new();
    if ext == "ser" {
        import_ser(cwd, &src, opts, &mut messages)
    } else if astrot_io::avi::is_avi_ext(&ext) {
        import_avi(cwd, &src, opts, &mut messages)
    } else {
        Err(Error::param("import", format!("{}: only SER and AVI captures can be imported", src.display())))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// An 8-bit film imported on 16 bits shows the same picture.
    #[test]
    fn a_film_can_be_written_on_sixteen_bits() {
        let dir = std::env::temp_dir().join(format!("astrot-import-deep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = astrot_core::Image::from_planar(4, 3, 1, (0..12).map(|v| v as f32 / 255.0).collect()).unwrap();
        let mut writer = SerWriter::create(dir.join("a.ser")).unwrap();
        writer.append(&img, SerDepth::U8, &mut Vec::new()).unwrap();
        writer.finish(&mut Vec::new()).unwrap();
        let opts = ImportOptions { dest_root: "deep".into(), source: Some("a.ser".into()), deep: true, ..Default::default() };
        let r = import(&dir, &opts).unwrap();
        assert_eq!((r.converted, r.seq.bitpix), (1, 20));
        let mut deep = SerReader::open(dir.join("deep.ser")).unwrap();
        assert_eq!(deep.header().depth, SerDepth::U16);
        let old = SerReader::open(dir.join("a.ser")).unwrap().frame_planes(0).unwrap();
        assert!(deep.frame_planes(0).unwrap().iter().zip(&old).all(|(a, b)| (a - b).abs() < 1e-6));
        // the capture itself under the name of the sequence, in capitals too, is never replaced
        std::fs::rename(dir.join("a.ser"), dir.join("M42.SER")).unwrap();
        let before = std::fs::read(dir.join("M42.SER")).unwrap();
        let opts = ImportOptions { dest_root: "M42".into(), source: Some("M42.SER".into()), ..Default::default() };
        assert_eq!(import(&dir, &opts).unwrap().converted, 1);
        if cfg!(any(windows, target_os = "macos")) {
            assert!(import(&dir, &ImportOptions { deep: true, ..opts }).is_err());
        }
        assert!(std::fs::read(dir.join("M42.SER")).is_ok_and(|now| now == before));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
