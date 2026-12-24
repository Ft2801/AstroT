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

use astrot_core::{Error, Result, SampleFormat};
use astrot_fits::FitsImageReader;
use astrot_stats::imstats;
use astrot_stats::robust::{INV_USHRT_MAX_SINGLE, NULL_STATS};

use crate::seqfile::{SeqStats, SeqType, Sequence};

/// the engine data type of a sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    /// `DATA_USHORT`: 8-bit and 16-bit integer files, values in ADU.
    U16,
    /// `DATA_FLOAT`: 32/64-bit float (and 32-bit integer) files.
    F32,
}

impl Lane {
    /// the engine `get_data_type(bitpix)` for the equivalent BITPIX of a file.
    pub fn for_format(f: SampleFormat) -> Lane {
        match f {
            SampleFormat::U8 | SampleFormat::U16 | SampleFormat::I16 => Lane::U16,
            _ => Lane::F32,
        }
    }
}

/// the engine's equivalent BITPIX (`BYTE_IMG` 8, `USHORT_IMG` 20, `SHORT_IMG` 16, `FLOAT_IMG` -32...).
/// Float16 samples widen to 32-bit float on FITS output (no BITPIX exists for them).
pub fn plan_bitpix(f: SampleFormat) -> i64 {
    match f {
        SampleFormat::U8 => 8,
        SampleFormat::U16 => 20,
        SampleFormat::I16 => 16,
        SampleFormat::U32 => 40,
        SampleFormat::I32 => 32,
        SampleFormat::F32 | SampleFormat::F16 => -32,
        SampleFormat::F64 => -64,
    }
}

/// The backing storage of an open frame: a FITS image HDU, or one frame of a SER file
/// (the engine `ser_read_frame` data path).
#[derive(Debug)]
enum FrameSource {
    Fits(FitsImageReader),
    Ser { reader: astrot_io::ser::SerReader, index: usize },
}

/// What a SER container contributes to the header of a stacked result
/// (`import_metadata_from_serfile`, plus the exposure derived from the frame rate).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SerStackMeta {
    pub instrument: String,
    pub observer: String,
    pub telescope: String,
    pub exposure: f64,
}

/// An open frame of a sequence.
#[derive(Debug)]
pub struct Frame {
    source: FrameSource,
    format: SampleFormat,
    /// Float rescale applied by the engine when the data look like ADU (`DATAMAX > 10`).
    float_rescale: bool,
}

impl Frame {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_image_index(path, 0)
    }

    /// Open the `image_index`th image HDU of a FITS sequence file.
    pub fn open_image_index(path: &Path, image_index: usize) -> Result<Self> {
        let reader = FitsImageReader::open_image_index(path, image_index)?;
        let format = reader.sample_format();
        if matches!(format, SampleFormat::U32 | SampleFormat::I32) {
            return Err(Error::unsupported("sequence frame", "32-bit integer FITS sequences (convert them to float first)"));
        }
        let float_rescale = matches!(format, SampleFormat::F32 | SampleFormat::F64)
            && reader.value("DATAMAX").and_then(|v| v.as_f64()).is_some_and(|m| m > 10.0);
        Ok(Self { source: FrameSource::Fits(reader), format, float_rescale })
    }

    /// Open frame `i` of a SER file (the engine `ser_open_file` then `ser_read_frame`).
    ///
    /// The sample format mirrors the header depth: 16-bit frames behave like 16-bit FITS
    /// words, 8-bit like `BYTE_IMG`, so sequence consumers see the same lanes as with a FITS
    /// sequence of equal depth.
    pub fn open_ser_frame(path: &Path, index: usize) -> Result<Self> {
        let reader = astrot_io::ser::SerReader::open(path)?;
        if index >= reader.header().frame_count as usize {
            return Err(Error::param(
                "sequence frame",
                format!("frame {index} exceeds the {} frames of {}", reader.header().frame_count, path.display()),
            ));
        }
        let format = match reader.header().depth {
            astrot_io::ser::SerDepth::U8 => SampleFormat::U8,
            astrot_io::ser::SerDepth::U16 => SampleFormat::U16,
        };
        Ok(Self { source: FrameSource::Ser { reader, index }, format, float_rescale: false })
    }

    /// Open frame `i` from a regular, FITSEQ or SER `Sequence`.
    pub fn open_sequence(seq: &Sequence, i: usize) -> Result<Self> {
        match seq.seq_type {
            SeqType::Regular | SeqType::FitSeq => {
                let path = seq.image_path(i).ok_or_else(|| {
                    Error::io(
                        seq.dir.join(seq.image_basename(i).unwrap_or_default()),
                        std::io::Error::new(std::io::ErrorKind::NotFound, "sequence image not found"),
                    )
                })?;
                match seq.seq_type {
                    SeqType::Regular => Self::open(&path),
                    _ => Self::open_image_index(&path, i),
                }
            }
            SeqType::Ser => Self::open_ser_frame(&seq.ser_file_path(), i),
        }
    }
    pub fn width(&self) -> usize {
        match &self.source {
            FrameSource::Fits(r) => r.width(),
            FrameSource::Ser { reader, .. } => reader.header().width,
        }
    }
    pub fn height(&self) -> usize {
        match &self.source {
            FrameSource::Fits(r) => r.height(),
            FrameSource::Ser { reader, .. } => reader.header().height,
        }
    }
    pub fn channels(&self) -> usize {
        match &self.source {
            FrameSource::Fits(r) => r.channels(),
            FrameSource::Ser { reader, .. } => reader.header().color.planes(),
        }
    }
    pub fn format(&self) -> SampleFormat {
        self.format
    }
    pub fn lane(&self) -> Lane {
        Lane::for_format(self.format)
    }
    /// The FITS reader of a FITS-backed frame (`None` for SER frames).
    pub fn fits_reader(&self) -> Option<&FitsImageReader> {
        match &self.source {
            FrameSource::Fits(r) => Some(r),
            _ => None,
        }
    }
    /// Kept for source compatibility: callers moved to [`Frame::fits_reader`].
    pub fn reader(&self) -> Option<&FitsImageReader> {
        self.fits_reader()
    }
    /// The header facts `import_metadata_from_serfile` copies into the header of the stacked
    /// result (`INSTRUME`, `OBSERVER`, `TELESCOP`) and the exposure `1 / fps` the container's
    /// timestamp trailer gives (`exposure` stays 0 when the frame rate cannot be derived).
    /// `None` for a FITS-backed frame.
    pub fn ser_stack_meta(&self) -> Option<SerStackMeta> {
        let h = self.ser_header()?;
        let fps = h.fps();
        Some(SerStackMeta {
            instrument: h.instrument.clone(),
            observer: h.observer.clone(),
            telescope: h.telescope.clone(),
            exposure: if fps > 0.0 { 1.0 / fps } else { 0.0 },
        })
    }

    /// The FITS date of a SER-backed frame's timestamp (`ser_read_frame_date` followed by
    /// `date_time_to_FITS_date`); `None` without a timestamp trailer or for a FITS frame.
    pub fn ser_frame_date(&self) -> Option<String> {
        match &self.source {
            FrameSource::Ser { reader, index } => {
                let h = reader.header();
                h.timestamps.get(*index).and_then(|&ts| astrot_io::ser::ser_timestamp_to_fits_date(ts))
            }
            FrameSource::Fits(_) => None,
        }
    }

    /// The header of the SER container of a SER-backed frame (`None` for FITS frames).
    /// The engine reads these fields from the open `ser_struct` of the sequence
    /// (`import_metadata_from_serfile`, `ser_read_frame_date`).
    pub fn ser_header(&self) -> Option<&astrot_io::ser::SerHeader> {
        match &self.source {
            FrameSource::Ser { reader, .. } => Some(reader.header()),
            FrameSource::Fits(_) => None,
        }
    }
    /// The frame number inside its SER container (`None` for FITS frames).
    pub fn ser_index(&self) -> Option<usize> {
        match &self.source {
            FrameSource::Ser { index, .. } => Some(*index),
            FrameSource::Fits(_) => None,
        }
    }

    /// The Bayer pattern of a CFA frame: the FITS `BAYERPAT` card, or the SER colour id.
    pub fn bayer_pattern(&self) -> Option<String> {
        match &self.source {
            FrameSource::Fits(r) => r.value("BAYERPAT").and_then(|v| v.as_str()).map(|s| s.trim().to_string()),
            FrameSource::Ser { reader, .. } => reader.header().color.bayer_pattern().map(str::to_string),
        }
    }

    /// Rows `y0 .. y0 + h` of `channel` as the engine `WORD` values.
    pub fn read_rows_u16(&mut self, channel: usize, y0: usize, h: usize) -> Result<Vec<u16>> {
        let v = match &mut self.source {
            FrameSource::Fits(r) => {
                if let Some(words) = r.read_rows_words(channel, y0, h)? {
                    return Ok(words);
                }
                let v = r.read_rows(channel, y0, h)?;
                v.into_iter().map(|x| x.clamp(0.0, 65535.0) as u16).collect()
            }
            FrameSource::Ser { reader, index } => reader.read_rows_u16(*index, channel, y0, h)?,
        };
        Ok(v)
    }

    /// Rows `y0 .. y0 + h` of `channel` as the engine `float` values.
    /// Rows of a FITS frame as the file stores them (`fits_read_subset` in `TFLOAT`): the
    /// physical values, without the normalisation of integer samples (drizzle weights).
    pub fn read_rows_stored(&mut self, channel: usize, y0: usize, h: usize) -> Result<Vec<f32>> {
        match &mut self.source {
            FrameSource::Fits(r) => r.read_rows(channel, y0, h),
            FrameSource::Ser { .. } => self.read_rows_f32(channel, y0, h),
        }
    }

    pub fn read_rows_f32(&mut self, channel: usize, y0: usize, h: usize) -> Result<Vec<f32>> {
        let mut v = match &mut self.source {
            FrameSource::Fits(r) => {
                if matches!(self.format, SampleFormat::U16 | SampleFormat::I16)
                    && let Some(scaled) = r.read_rows_words_scaled(channel, y0, h, INV_USHRT_MAX_SINGLE)?
                {
                    return Ok(scaled);
                }
                r.read_rows(channel, y0, h)?
            }
            FrameSource::Ser { reader, index } => return reader.read_rows_f32(*index, channel, y0, h),
        };
        match self.format {
            SampleFormat::U8 => v.iter_mut().for_each(|x| *x *= plan_inv_uchar()),
            SampleFormat::U16 | SampleFormat::I16 => v.iter_mut().for_each(|x| *x *= INV_USHRT_MAX_SINGLE),
            _ => {
                if self.float_rescale {
                    v.iter_mut().for_each(|x| *x *= INV_USHRT_MAX_SINGLE);
                }
            }
        }
        Ok(v)
    }
}

/// the engine `INV_UCHAR_MAX_SINGLE`.
pub fn plan_inv_uchar() -> f32 {
    0.003_921_568_6
}

/// What statistics to compute (the engine `STATS_NORM` or `STATS_LITENORM`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatsLevel {
    /// `STATS_BASIC | STATS_MAD`.
    LiteNorm,
    /// `STATS_BASIC | STATS_MAD | STATS_IKSS`.
    Norm,
}

fn is_null(v: f64) -> bool {
    v == NULL_STATS
}

/// `true` when a cached statistic already holds every field `level` needs (the engine's
/// `statistics()` call without image data succeeds).
pub fn stats_complete(st: &SeqStats, level: StatsLevel) -> bool {
    let basic = !is_null(st.min)
        && !is_null(st.max)
        && st.ngoodpix > 0
        && !is_null(st.mean)
        && !is_null(st.sigma)
        && !is_null(st.bgnoise)
        && !is_null(st.median)
        && !is_null(st.mad);
    basic && (level == StatsLevel::LiteNorm || (!is_null(st.location) && !is_null(st.scale)))
}

/// `statistics_internal_float` for the normalisation fields ([`astrot_stats::imstats`]);
/// fields already present in `cached` are kept (the engine fills only what is missing).
/// `norm_value` is the engine's `normValue`: 1 for float sequences, 65535 (255 for 8-bit) for
/// integer sequences, whose frames the engine reads as float (`force_float`) and whose statistics
/// it stores in ADU. The normalisation computes each channel with one thread per channel.
pub fn stats_float(
    data: &[f32],
    width: usize,
    height: usize,
    norm_value: f64,
    cached: Option<SeqStats>,
    level: StatsLevel,
) -> Option<SeqStats> {
    let depth = if norm_value == 1.0 {
        imstats::Depth::Float
    } else if norm_value == 255.0 {
        imstats::Depth::Byte
    } else {
        imstats::Depth::Ushort
    };
    let option = match level {
        StatsLevel::LiteNorm => imstats::STATS_LITENORM,
        StatsLevel::Norm => imstats::STATS_NORM,
    };
    imstats::stats_float(data, width, height, option, cached, depth, 1)
}

/// [`stats_float`] of a plane no longer needed: the samples are reordered in place.
fn stats_of_plane(data: &mut [f32], width: usize, height: usize, norm_value: f64, level: StatsLevel) -> Option<SeqStats> {
    let depth = if norm_value == 1.0 {
        imstats::Depth::Float
    } else if norm_value == 255.0 {
        imstats::Depth::Byte
    } else {
        imstats::Depth::Ushort
    };
    let option = match level {
        StatsLevel::LiteNorm => imstats::STATS_LITENORM,
        StatsLevel::Norm => imstats::STATS_NORM,
    };
    imstats::stats_float_in_place(data, width, height, option, None, depth, 1)
}

/// the engine `normValue` for a file sample format.
pub fn norm_value(f: SampleFormat) -> f64 {
    match f {
        SampleFormat::U8 => 255.0,
        SampleFormat::U16 | SampleFormat::I16 => 65535.0,
        _ => 1.0,
    }
}

/// Compute (or complete from the cache) the statistics of every layer of image `i`,
/// as the engine's `compute_all_channels_statistics_seqimage` does for normalisation.
/// Returns the stats and whether anything had to be computed (the `.seq` then needs saving).
pub fn frame_stats(seq: &Sequence, i: usize, level: StatsLevel) -> Result<(Vec<SeqStats>, bool)> {
    let layers = seq.nb_layers.max(1) as usize;
    let cached: Vec<Option<SeqStats>> = crate::parx::collect_range(layers, |l| seq.stats.get(l).and_then(|v| v.get(i)).copied().flatten());
    if cached.iter().all(|c| c.is_some_and(|s| stats_complete(&s, level))) {
        return Ok((cached.into_iter().flatten().collect(), false));
    }
    let mut frame = Frame::open_sequence(seq, i)?;
    if frame.channels() != layers {
        return Err(Error::format("sequence", "It looks like your sequence contains a mix of monochrome and RGB images"));
    }
    let (w, h) = (frame.width(), frame.height());
    let nv = norm_value(frame.format());
    // `compute_all_channels_statistics_seqimage` reads the frame with `force_float`, then computes
    // the channels still missing in parallel. The first `statistics()` call without data failed,
    // which resets the cached values (`stats_set_default_values`): everything is recomputed, the
    // median included (a median cached at `%g` precision would otherwise change the MAD).
    let mut planes: Vec<Option<Vec<f32>>> = Vec::with_capacity(layers);
    for (l, c) in cached.iter().enumerate() {
        planes.push(if c.is_some_and(|s| stats_complete(&s, level)) { None } else { Some(frame.read_rows_f32(l, 0, h)?) });
    }
    drop(frame);
    if let Some(file) = seq.image_path(i).and_then(|f| f.file_name().map(|n| n.to_string_lossy().into_owned())) {
        astrot_core::live::reading_fits(&file, layers, w, h, 32);
    }
    use rayon::prelude::*;
    let computed: Vec<Option<SeqStats>> =
        planes.par_iter_mut().map(|d| d.as_mut().and_then(|d| stats_of_plane(d, w, h, nv, level))).collect();
    let mut out = Vec::with_capacity(layers);
    for (l, (c, (d, st))) in cached.into_iter().zip(planes.iter().zip(computed)).enumerate() {
        match (d, c) {
            (None, Some(s)) => out.push(s),
            _ => out.push(
                st.ok_or_else(|| Error::format("statistics", format!("statistics cannot be computed for image {} layer {l}", i + 1)))?,
            ),
        }
    }
    Ok((out, true))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod signed_samples {
    use super::*;

    /// A 16-bit file without `BZERO`, or with `BZERO = 0`, holds the values it shows: they are read
    /// as they are, alone and in a sequence, like the ones of a file with the usual offset.
    #[test]
    fn signed_files_keep_their_values() {
        let dir = std::env::temp_dir().join(format!("astrot_signed_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let values = [500i32, 0, 32767, -3];
        for (name, zero) in [("offset", Some(32768)), ("none", None), ("zero", Some(0))] {
            let mut cards: Vec<String> = [("SIMPLE", "T"), ("BITPIX", "16"), ("NAXIS", "2"), ("NAXIS1", "4"), ("NAXIS2", "1")]
                .iter()
                .map(|(k, v)| format!("{:<80}", format!("{k:<8}= {v:>20}")))
                .collect();
            if let Some(z) = zero {
                cards.push(format!("{:<80}", format!("BZERO   = {z:>20}")));
            }
            cards.push(format!("{:<80}", "END"));
            let mut bytes = cards.concat().into_bytes();
            bytes.resize(2880, b' ');
            let shown = values.map(|v| if zero == Some(32768) { v.max(0) } else { v });
            for v in shown {
                bytes.extend_from_slice(&((v - zero.unwrap_or(0)) as i16).to_be_bytes());
            }
            bytes.resize(5760, 0);
            let path = dir.join(format!("{name}.fit"));
            std::fs::write(&path, bytes).unwrap();
            let mut f = Frame::open(&path).unwrap();
            assert_eq!(f.read_rows_u16(0, 0, 1).unwrap(), shown.map(|v| v.max(0) as u16), "{name}: words");
            let floats = shown.map(|v| v as f32 * INV_USHRT_MAX_SINGLE);
            assert_eq!(f.read_rows_f32(0, 0, 1).unwrap(), floats, "{name}: floats");
            assert_eq!(astrot_io::load_plan(&path).unwrap().data(), floats, "{name}: opened alone");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
