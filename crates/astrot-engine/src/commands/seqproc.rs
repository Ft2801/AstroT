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

use std::path::{Path, PathBuf};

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
    let base = Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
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
    let base = Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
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

/// The files the frames of a sequence go to.
struct Output<'a> {
    cwd: &'a Path,
    seq: &'a Sequence,
    job: &'a SeqJob,
    ext: &'a str,
    plan: Option<astrot_io::CompressPlan>,
    written: Vec<Vec<PathBuf>>,
    frame_counts: Vec<usize>,
    fitseq_writers: Vec<Option<astrot_fits::FitsSequenceWriter>>,
    ser_writers: Vec<Option<astrot_io::ser::SerWriter>>,
    messages: Vec<String>,
}

impl Output<'_> {
    /// Writes what frame `i` became, an image per prefix.
    fn write(&mut self, i: usize, outs: &[Image]) -> Result<()> {
        let (seq, job, ext) = (self.seq, self.job, self.ext);
        let base = Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        for (k, out) in outs.iter().enumerate() {
            if seq.seq_type == astrot_seq::SeqType::FitSeq {
                if let Some(writer) = self.fitseq_writers[k].as_mut() {
                    match &self.plan {
                        Some(plan) => writer.append_compressed(out, plan)?,
                        None => writer.append(out)?,
                    }
                } else {
                    let dest = self.cwd.join(format!("{}{base}{ext}", job.prefixes[k]));
                    let writer = match &self.plan {
                        Some(plan) => astrot_fits::FitsSequenceWriter::create_compressed(&dest, out, (job.format)(out), plan)?,
                        None => astrot_fits::FitsSequenceWriter::create(&dest, out, (job.format)(out))?,
                    };
                    self.fitseq_writers[k] = Some(writer);
                    self.written[k].push(dest);
                }
            } else if seq.seq_type == astrot_seq::SeqType::Ser {
                // the engine short output for SEQ_SER input: `<prefix><seqname>.ser`
                // of ushort samples, when `-fitseq` is not forced.
                if self.ser_writers[k].is_none() {
                    let dest = self.cwd.join(format!("{}{base}.ser", job.prefixes[k]));
                    self.ser_writers[k] = Some(astrot_io::ser::SerWriter::create(&dest)?);
                    self.written[k].push(dest);
                }
                if let Some(writer) = self.ser_writers[k].as_mut() {
                    writer.append(out, astrot_io::ser::SerDepth::U16, &mut self.messages)?;
                }
            } else {
                let dest = self.cwd.join(prefixed_name(seq, &job.prefixes[k], seq.imgparam[i].filenum, ext));
                match &self.plan {
                    Some(plan) => astrot_fits::tilecomp::write_zimage_image(&dest, out, (job.format)(out), plan)?,
                    None => astrot_fits::write_image(&dest, out, (job.format)(out))?,
                }
                self.written[k].push(dest);
            }
            self.frame_counts[k] += 1;
        }
        Ok(())
    }
}

/// Frame `i` of the sequence, which must have the layers of the others.
fn load_frame(seq: &Sequence, i: usize) -> Result<Image> {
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
    Ok(img)
}

/// Whether the next frame is read and the last one written while one is worked on. The two more frames
/// need their memory, and without a prefix the files that are written are those still to be read.
fn reads_ahead(seq: &Sequence, job: &SeqJob) -> bool {
    let layers = usize::try_from(seq.nb_layers).unwrap_or(0);
    let frame = [seq.rx, seq.ry, layers, 4].iter().fold(1u64, |n, &v| n.saturating_mul(v as u64));
    let room = astrot_core::host::available_memory_bytes().is_none_or(|free| free / 8 > frame);
    room && job.prefixes.iter().all(|p| !p.is_empty())
}

/// The frames in their order through `work`, a thread that reads ahead of it and one that writes
/// behind it.
fn side_by_side<'a>(
    seq: &'a Sequence,
    indices: &[usize],
    mut output: Output<'a>,
    work: &mut dyn FnMut(usize, Image) -> Result<Option<Vec<Image>>>,
) -> Result<Output<'a>> {
    use std::sync::mpsc::sync_channel;
    std::thread::scope(|scope| {
        // Nothing waits in the channels: a thread holds one frame until the next one takes it.
        let (read, frames) = sync_channel(0);
        let (done, results) = sync_channel::<(usize, Vec<Image>)>(0);
        scope.spawn(move || {
            for &i in indices {
                let frame = load_frame(seq, i);
                let last = frame.is_err();
                if read.send((i, frame)).is_err() || last {
                    break;
                }
            }
        });
        let writer = scope.spawn(move || -> Result<Output<'a>> {
            for (i, outs) in results {
                output.write(i, &outs)?;
            }
            Ok(output)
        });
        let mut worked = Ok(());
        for (i, frame) in frames {
            astrot_core::stop::point();
            match frame.and_then(|img| work(i, img)) {
                // the writer only leaves early on an error of its own, told below
                Ok(Some(outs)) => {
                    if done.send((i, outs)).is_err() {
                        break;
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    worked = Err(err);
                    break;
                }
            }
        }
        drop(done);
        let output = writer.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
        worked.map(|()| output)
    })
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
    let mut output = Output {
        cwd: &e.cwd,
        seq,
        job,
        ext: &ext,
        plan,
        written: vec![Vec::new(); job.prefixes.len()],
        frame_counts: vec![0usize; job.prefixes.len()],
        fitseq_writers: job.prefixes.iter().map(|_| None).collect(),
        ser_writers: job.prefixes.iter().map(|_| None).collect(),
        messages: Vec::new(),
    };
    let mut failed = 0usize;
    let mut reason = None;
    // The images that go to the files, `None` when the frame failed and the others go on.
    let mut work = |i: usize, img: Image| match hook(i, img) {
        Ok(outs) if outs.len() != job.prefixes.len() => Err(Error::param("sequence", "internal: one output image per prefix expected")),
        Ok(outs) => Ok(Some(outs)),
        Err(err) if job.stop_on_error => Err(err),
        Err(err) => {
            messages.push(format!("image {}: {err}", i + 1));
            failed += 1;
            reason.get_or_insert(err);
            Ok(None)
        }
    };
    if reads_ahead(seq, job) {
        output = side_by_side(seq, &indices, output, &mut work)?;
    } else {
        for &i in &indices {
            if let Some(outs) = work(i, load_frame(seq, i)?)? {
                output.write(i, &outs)?;
            }
        }
    }
    let Output { written, frame_counts, fitseq_writers, ser_writers, messages: mut notes, .. } = output;
    messages.append(&mut notes);
    for writer in fitseq_writers.into_iter().flatten() {
        writer.finish()?;
    }
    for writer in ser_writers.into_iter().flatten() {
        let mut done = Vec::new();
        writer.finish(&mut done)?;
    }
    if failed == indices.len() {
        // no frame was written: the reason of the first one is the reason of all
        return Err(reason.unwrap_or_else(|| Error::param("sequence", format!("{}: sequence processing failed", job.description))));
    }
    if failed > 0 {
        messages.push(format!("Sequence processing partially succeeded, with {failed} images that failed."));
    } else {
        messages.push("Sequence processing succeeded.".into());
    }
    let mut created = Value::Null;
    if let Some(k) = job.seq_for {
        let base = Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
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
        } else if astrot_seq::regular_seq_of_written(&e.cwd, &root, &ext, &written[k])?.is_some() {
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

    /// The frames written side by side are those of the sequence, in their order, whatever happens to
    /// one of them.
    #[test]
    fn the_frames_keep_their_order_and_their_errors() {
        let dir = std::env::temp_dir().join(format!("astrot-seqproc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for i in 1..=6 {
            let img = Image::from_planar(8, 4, 1, vec![i as f32 / 10.0; 32]).unwrap();
            astrot_fits::write_image(dir.join(format!("f_{i:05}.fit")), &img, SampleFormat::F32).unwrap();
        }
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let seq = crate::commands::sequence::load_sequence(&e, "f_").unwrap();
        let mut job =
            SeqJob { description: "Test", prefixes: vec!["x_".into()], seq_for: Some(0), stop_on_error: false, format: data_type_format };
        let mut seen = Vec::new();
        let mut hook = |i: usize, mut img: Image| {
            seen.push((i, img.data()[0]));
            img.data_mut().iter_mut().for_each(|v| *v += 0.05);
            if i == 2 { Err(Error::param("test", "broken")) } else { Ok(vec![img]) }
        };
        let out = run(&e, &seq, &job, &mut hook).unwrap();
        assert_eq!(seen.iter().map(|s| s.0).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
        assert!(out.messages.iter().any(|m| m.contains("image 3:")), "{:?}", out.messages);
        let data = out.data.unwrap();
        assert_eq!((data["processed"].as_i64(), data["failed"].as_i64()), (Some(5), Some(1)));
        assert_eq!(data["files"][0].as_array().map(Vec::len), Some(5));
        let last = astrot_io::load(dir.join("x_f_00006.fit")).unwrap();
        assert_eq!(last.data()[0], 0.6 + 0.05);

        job.stop_on_error = true;
        job.prefixes = vec!["y_".into()];
        let failing = |i: usize, img: Image| if i == 2 { Err(Error::param("test", "broken")) } else { Ok(vec![img]) };
        assert!(run(&e, &seq, &job, &mut { failing }).is_err());
        assert!(dir.join("y_f_00002.fit").exists() && !dir.join("y_f_00003.fit").exists());

        std::fs::remove_file(dir.join("f_00004.fit")).unwrap();
        job.prefixes = vec!["z_".into()];
        assert!(run(&e, &seq, &job, &mut |_, img| Ok(vec![img])).is_err());
        assert!(dir.join("z_f_00003.fit").exists() && !dir.join("z_f_00005.fit").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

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
