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

use std::path::PathBuf;

use astrot_core::{Error, Image, Result, SampleFormat};
use astrot_seq::Sequence;
use serde_json::{Value, json};

use crate::{Engine, Outcome};

/// How the engine's worker is configured for one command.
pub(crate) struct SeqJob {
    /// the engine `args->description`, used in the log.
    pub description: &'static str,
    /// Output prefixes: one per output image of the hook.
    pub prefixes: Vec<String>,
    /// Index of the prefix whose `.seq` the engine creates at the end (`load_new_sequence` with
    /// `new_seq_prefix`), `None` when it creates none (`seqsplit_cfa`, `seqextract_HaOIII`).
    pub seq_for: Option<usize>,
    /// the engine `args->stop_on_error`.
    pub stop_on_error: bool,
    /// Sample format of the written files, from the output image.
    pub format: fn(&Image) -> SampleFormat,
}

/// the engine `generic_save` writes `fit->orig_bitpix`: integer frames stay 16-bit (8-bit frames
/// stay 8-bit), float frames stay float.
pub(crate) fn orig_bitpix_format(img: &Image) -> SampleFormat {
    match img.meta.source_format {
        Some(SampleFormat::U8) => SampleFormat::U8,
        Some(SampleFormat::U16 | SampleFormat::I16) => SampleFormat::U16,
        _ => SampleFormat::F32,
    }
}

/// `multi_save` and the extraction hooks write the type of the new image: USHORT data
/// (8-bit sources included) as 16-bit, float data as float.
pub(crate) fn data_type_format(img: &Image) -> SampleFormat {
    if img.meta.plan_float {
        return SampleFormat::F32;
    }
    match orig_bitpix_format(img) {
        SampleFormat::U8 => SampleFormat::U16,
        f => f,
    }
}

/// the engine `fit_sequence_get_image_filename_prefixed`.
pub(crate) fn prefixed_name(seq: &Sequence, prefix: &str, filenum: i32, ext: &str) -> String {
    let base = std::path::Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{prefix}{base}{filenum:0width$}{ext}", width = seq.fixed.max(0) as usize)
}

/// Extension of the files the engine writes (`com.pref.ext`).
pub(crate) fn fits_ext(e: &Engine) -> String {
    format!(".{}", e.fits_ext)
}

/// the engine `remove_prefixed_sequence_files` for regular and FITSEQ sequences.
fn remove_prefixed(e: &Engine, seq: &Sequence, prefix: &str) {
    if prefix.is_empty() {
        return;
    }
    let base = std::path::Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let _ = std::fs::remove_file(e.cwd.join(format!("{prefix}{base}.seq")));
    let ext = fits_ext(e);
    if seq.seq_type == astrot_seq::SeqType::FitSeq {
        let _ = std::fs::remove_file(e.cwd.join(format!("{prefix}{base}{ext}")));
    } else {
        for p in &seq.imgparam {
            let _ = std::fs::remove_file(e.cwd.join(prefixed_name(seq, prefix, p.filenum, &ext)));
        }
    }
}

/// Run the worker over the included frames of `seq`. The hook receives the input index and
/// the frame as `load` would read it, and returns one image per prefix.
pub(crate) fn run(e: &Engine, seq: &Sequence, job: &SeqJob, hook: &mut dyn FnMut(usize, Image) -> Result<Vec<Image>>) -> Result<Outcome> {
    // the engine `set_right_extension`: compression adds `.fz` to the output names;
    // a SER sequence keeps its SER destination when `-fitseq` is not forced.
    let is_ser = seq.seq_type == astrot_seq::SeqType::Ser;
    let plan = if is_ser { None } else { super::io::fits_compress_plan(e)? };
    let ext = if plan.is_some() { format!("{}.fz", fits_ext(e)) } else { fits_ext(e) };
    let is_fitseq = seq.seq_type == astrot_seq::SeqType::FitSeq;
    let indices: Vec<usize> = (0..seq.imgparam.len()).filter(|&i| seq.imgparam[i].incl).collect();
    if indices.is_empty() {
        return Err(Error::param("sequence", "No image selected for processing, aborting"));
    }
    for p in &job.prefixes {
        remove_prefixed(e, seq, p);
    }
    let mut messages = vec![format!("{}: processing...", job.description)];
    let mut written: Vec<Vec<PathBuf>> = vec![Vec::new(); job.prefixes.len()];
    let mut fitseq_writers: Vec<Option<astrot_fits::FitsSequenceWriter>> = crate::parx::collect_range(job.prefixes.len(), |_| None);
    let mut ser_writers: Vec<Option<astrot_io::ser::SerWriter>> = crate::parx::collect_range(job.prefixes.len(), |_| None);
    let mut frame_counts = vec![0usize; job.prefixes.len()];
    let mut failed = 0usize;
    for &i in &indices {
        if seq.image_path(i).is_none() {
            return Err(Error::param("sequence", format!("image {} of sequence {} not found", i + 1, seq.name)));
        }
        let img = seq.load_image(i)?;
        if img.channels() as i32 != seq.nb_layers {
            return Err(Error::format(
                "sequence",
                format!(
                    "Image #{}: number of layers ({}) is not consistent with sequence ({}), aborting",
                    i + 1,
                    img.channels(),
                    seq.nb_layers
                ),
            ));
        }
        let outs = match hook(i, img) {
            Ok(o) => o,
            Err(err) => {
                if job.stop_on_error {
                    return Err(err);
                }
                messages.push(format!("image {}: {err}", i + 1));
                failed += 1;
                continue;
            }
        };
        if outs.len() != job.prefixes.len() {
            return Err(Error::param("sequence", "internal: one output image per prefix expected"));
        }
        for (k, out) in outs.iter().enumerate() {
            if is_fitseq {
                let base = std::path::Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let dest = e.cwd.join(format!("{}{base}{ext}", job.prefixes[k]));
                if let Some(writer) = fitseq_writers[k].as_mut() {
                    match &plan {
                        Some(plan) => writer.append_compressed(out, plan)?,
                        None => writer.append(out)?,
                    }
                } else {
                    let writer = match &plan {
                        Some(plan) => astrot_fits::FitsSequenceWriter::create_compressed(&dest, out, (job.format)(out), plan)?,
                        None => astrot_fits::FitsSequenceWriter::create(&dest, out, (job.format)(out))?,
                    };
                    fitseq_writers[k] = Some(writer);
                    written[k].push(dest);
                }
                frame_counts[k] += 1;
            } else if is_ser {
                // the engine short output for SEQ_SER input: `<prefix><seqname>.ser`
                // of ushort samples, when `-fitseq` is not forced.
                let base = std::path::Path::new(&seq.name).file_name().map(|b| b.to_string_lossy().into_owned()).unwrap_or_default();
                let dest = e.cwd.join(format!("{}{base}.ser", job.prefixes[k]));
                if ser_writers[k].is_none() {
                    ser_writers[k] = Some(astrot_io::ser::SerWriter::create(&dest)?);
                    written[k].push(dest);
                }
                if let Some(writer) = ser_writers[k].as_mut() {
                    writer.append(out, astrot_io::ser::SerDepth::U16, &mut messages)?;
                }
                frame_counts[k] += 1;
            } else {
                let name = prefixed_name(seq, &job.prefixes[k], seq.imgparam[i].filenum, &ext);
                let dest = e.cwd.join(&name);
                match &plan {
                    Some(plan) => astrot_fits::tilecomp::write_zimage_image(&dest, out, (job.format)(out), plan)?,
                    None => astrot_fits::write_image(&dest, out, (job.format)(out))?,
                }
                written[k].push(dest);
                frame_counts[k] += 1;
            }
        }
    }
    for writer in fitseq_writers.into_iter().flatten() {
        writer.finish()?;
    }
    for writer in ser_writers.into_iter().flatten() {
        let mut done = Vec::new();
        writer.finish(&mut done)?;
    }
    if failed == indices.len() {
        return Err(Error::param("sequence", format!("{}: sequence processing failed", job.description)));
    }
    if failed > 0 {
        messages.push(format!("Sequence processing partially succeeded, with {failed} images that failed."));
    } else {
        messages.push("Sequence processing succeeded.".into());
    }
    let mut created = Value::Null;
    if let Some(k) = job.seq_for {
        let base = std::path::Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let root = format!("{}{base}", job.prefixes[k]);
        if is_ser {
            if frame_counts[k] >= 2 {
                let mut output_seq = Sequence::new_regular(e.cwd.clone(), root.clone(), 0, frame_counts[k] as i32, 0);
                output_seq.seq_type = astrot_seq::SeqType::Ser;
                output_seq.nb_layers = -1;
                output_seq.write()?;
                created = json!(format!("{root}.seq"));
            } else {
                messages.push(format!("Cannot create the sequence {root}.seq: at least two frames are needed."));
            }
        } else if is_fitseq {
            if frame_counts[k] >= 2 {
                let mut output_seq = Sequence::new_regular(e.cwd.clone(), root.clone(), 0, frame_counts[k] as i32, 0);
                output_seq.seq_type = astrot_seq::SeqType::FitSeq;
                output_seq.nb_layers = -1;
                output_seq.write()?;
                created = json!(format!("{root}.seq"));
            } else {
                messages.push(format!("Cannot create the sequence {root}.seq: at least two frames are needed."));
            }
        } else if astrot_seq::create_one_regular_seq(&e.cwd, &root, &ext)?.is_some() {
            created = json!(format!("{root}.seq"));
        } else {
            messages.push(format!("Cannot create the sequence {root}.seq: at least two frames are needed."));
        }
    }
    let files: Vec<Vec<String>> = crate::parx::map_collect(&written[..], |v| v.iter().map(|p| p.display().to_string()).collect());
    Ok(Outcome {
        messages,
        data: Some(json!({"processed": indices.len() - failed, "failed": failed, "files": files, "sequence": created})),
    })
}

/// A per-frame engine running a single-image command on a sequence frame without recording
/// history (the engine's sequence hooks call the same kernels as the single-image commands).
pub(crate) fn frame_engine(parent: &Engine, img: Image, path: Option<PathBuf>) -> Engine {
    let mut sub = Engine::new();
    sub.cwd = parent.cwd.clone();
    sub.fits_ext = parent.fits_ext.clone();
    sub.save_format = parent.save_format;
    sub.threads = parent.threads;
    sub.record_history = false;
    sub.image = Some(img);
    sub.image_path = path;
    sub
}

/// Split `-prefix=` (and only it) off sequence-command arguments. Returns the prefix value, if
/// any, and the remaining words in order. An empty value is an error (the engine "Missing argument").
pub(crate) fn take_prefix(args: &[String]) -> Result<(Option<String>, Vec<String>)> {
    let mut prefix = None;
    let mut rest = Vec::with_capacity(args.len());
    for a in args {
        if let Some(v) = a.strip_prefix("-prefix=") {
            if v.is_empty() {
                return Err(Error::param("prefix", format!("Missing argument to {a}, aborting.")));
            }
            prefix = Some(v.to_string());
        } else {
            rest.push(a.clone());
        }
    }
    Ok((prefix, rest))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn prefixed_names_follow_the_input_padding() {
        let mut s = Sequence::new_regular("/tmp", "light_", 1, 2, 5);
        assert_eq!(prefixed_name(&s, "mtf_", 7, ".fit"), "mtf_light_00007.fit");
        s.fixed = 0;
        assert_eq!(prefixed_name(&s, "mtf_", 7, ".fit"), "mtf_light_7.fit");
    }

    #[test]
    fn prefix_option_is_split_off() {
        let w: Vec<String> = ["0.1", "-prefix=x_", "R"].iter().map(|s| s.to_string()).collect();
        let (p, rest) = take_prefix(&w).unwrap();
        assert_eq!(p.as_deref(), Some("x_"));
        assert_eq!(rest, vec!["0.1".to_string(), "R".to_string()]);
        assert!(take_prefix(&["-prefix=".to_string()]).is_err());
    }
}
