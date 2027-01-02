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

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use astrot_core::{Error, Image, Result, SampleFormat};

use crate::seqfile::Sequence;

/// Options shared by `link` and `convert`.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertOptions {
    /// Output sequence root name (the engine's first argument).
    pub dest_root: String,
    /// First index (`-start=`), default 1.
    pub start: i32,
    /// Output directory (`-out=`), relative to the working directory.
    pub out_dir: Option<String>,
    /// `link -date`: sort by DATE-OBS instead of file name.
    pub sort_by_date: bool,
    /// `convertraw`: only the RAW files of the working directory are taken.
    pub raw_only: bool,
    /// `convert -places`: a file that cannot be read keeps its number, with an empty frame the
    /// commands leave out, so the frames have the numbers of the files.
    pub places: bool,
    /// `com.pref.ext`: the extension of the frames written, without the dot.
    pub ext: String,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self { dest_root: String::new(), start: 1, out_dir: None, sort_by_date: false, raw_only: false, places: false, ext: "fit".into() }
    }
}

/// Result of a conversion.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertReport {
    pub seq: Sequence,
    pub converted: usize,
    pub messages: Vec<String>,
}

/// Natural ordering close to GLib's `g_utf8_collate_key_for_filename`: runs of digits compare
/// by numeric value, other characters by code point.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0usize, 0usize);
    while i < ab.len() && j < bb.len() {
        if ab[i].is_ascii_digit() && bb[j].is_ascii_digit() {
            let si = i;
            while i < ab.len() && ab[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < bb.len() && bb[j].is_ascii_digit() {
                j += 1;
            }
            let na = a[si..i].trim_start_matches('0');
            let nb = b[sj..j].trim_start_matches('0');
            let ord = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb)).then_with(|| (i - si).cmp(&(j - sj)));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            let ord = ab[i].cmp(&bb[j]);
            if ord != Ordering::Equal {
                return ord;
            }
            i += 1;
            j += 1;
        }
    }
    (ab.len() - i).cmp(&(bb.len() - j))
}

fn ext_lower(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    for fz in ["fit.fz", "fits.fz", "fts.fz"] {
        if lower.ends_with(&format!(".{fz}")) {
            return Some(fz.to_string());
        }
    }
    Path::new(&lower).extension().and_then(|e| e.to_str()).map(str::to_string)
}

fn is_fits_ext(e: &str) -> bool {
    matches!(e, "fit" | "fits" | "fts" | "fit.fz" | "fits.fz" | "fts.fz")
}

/// Image types `convert` can read today.
fn is_convertible_ext(e: &str) -> bool {
    is_fits_ext(e) || matches!(e, "xisf" | "tif" | "tiff" | "png") || astrot_io::raw::is_raw_ext(e)
}

/// The other pictures, taken only from a folder that has none of the formats above: cameras and
/// telescopes leave a JPEG preview beside each frame.
fn is_picture_ext(e: &str) -> bool {
    matches!(e, "jpg" | "jpeg" | "webp" | "bmp" | "jxl" | "ppm" | "pgm" | "pnm")
}

/// How many frames a FITS file is the stack of, 1 for a single frame.
fn stacked_frames(p: &Path) -> i64 {
    let Ok(r) = astrot_fits::FitsImageReader::open(p) else { return 1 };
    ["STACKCNT", "NCOMBINE"].iter().find_map(|k| r.value(k).and_then(|v| v.as_f64())).map_or(1, |n| n as i64)
}

/// Takes the results of an earlier stack out of a list of single frames: one saved in the folder
/// of its frames would be registered and stacked with them, often as the reference. A folder of
/// stacks, to be put together, is left as it is.
fn take_out_results(files: &mut Vec<PathBuf>) -> Vec<PathBuf> {
    let result = crate::parx::map_collect(&files[..], |f| {
        ext_lower(&f.file_name().unwrap_or_default().to_string_lossy()).is_some_and(|e| is_fits_ext(&e)) && stacked_frames(f) > 1
    });
    let results = result.iter().filter(|r| **r).count();
    if results == 0 || 2 * results >= files.len() {
        return Vec::new();
    }
    let (out, kept): (Vec<_>, Vec<_>) = files.drain(..).zip(result).partition(|(_, r)| *r);
    *files = kept.into_iter().map(|(f, _)| f).collect();
    out.into_iter().map(|(f, _)| f).collect()
}

/// The lines of the log that name the files [`take_out_results`] left out.
fn name_results(out: &[PathBuf]) -> Vec<String> {
    out.iter().map(|f| format!("Warning: {} is left out, it is the result of a stack and not a single frame", own_name(f))).collect()
}

/// The warning about lights or flats of several filters in one sequence, which would be averaged
/// together. One frame for each filter is a composition, and darks and biases have no filter.
fn mixed_filters(files: &[PathBuf], dest_root: &str) -> Option<String> {
    let unfiltered = |t: &str| ["dark", "bias", "offset"].iter().any(|k| t.to_ascii_lowercase().contains(k));
    if unfiltered(&own_name(Path::new(dest_root))) {
        return None;
    }
    let read = crate::parx::map_collect(files, |f| {
        if !ext_lower(&f.file_name()?.to_string_lossy()).is_some_and(|e| is_fits_ext(&e)) {
            return None;
        }
        let header = astrot_fits::FitsImageReader::open(f).ok()?;
        let text = |k: &str| header.value(k).and_then(|v| v.as_str().map(|t| t.trim().to_string())).filter(|t| !t.is_empty());
        if text("IMAGETYP").is_some_and(|t| unfiltered(&t)) { None } else { text("FILTER") }
    });
    let mut names: Vec<String> = Vec::new();
    let mut filtered = 0;
    for name in read.into_iter().flatten() {
        filtered += 1;
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    (names.len() > 1 && filtered > names.len()).then(|| {
        format!(
            "Warning: these frames come from different filters ({}) and would be stacked together: put each filter in its own folder",
            names.join(", ")
        )
    })
}

/// The files of the working directory the conversion takes, and the message it gives when there
/// is none: `convertraw` names the RAW files only.
fn inputs(cwd: &Path, opts: &ConvertOptions) -> Result<Vec<PathBuf>> {
    let files = if opts.raw_only { list_inputs(cwd, astrot_io::raw::is_raw_ext)? } else { list_inputs(cwd, is_convertible_ext)? };
    let files = if files.is_empty() && !opts.raw_only { list_inputs(cwd, is_picture_ext)? } else { files };
    if files.is_empty() {
        return Err(Error::param(
            "convert",
            if opts.raw_only { "No RAW files were found for conversion" } else { "no file to convert in the working directory" },
        ));
    }
    let mut files = files;
    let mut named = name_results(&take_out_results(&mut files));
    named.extend(mixed_filters(&files, &opts.dest_root));
    astrot_core::live::flush(&mut named);
    Ok(files)
}

/// The name given to a sequence without the extension of a file, if it has one: `M31.2024` and
/// `Ha 3.5nm` have a dot but none.
fn sequence_root(name: &str) -> String {
    let p = Path::new(name);
    match (p.file_stem(), p.extension().and_then(|e| e.to_str())) {
        (Some(stem), Some(ext)) if matches!(ext.to_ascii_lowercase().as_str(), "seq" | "fit" | "fits" | "fts" | "ser") => {
            p.with_file_name(stem).to_string_lossy().into_owned()
        }
        _ => name.to_string(),
    }
}

/// The root of the names of a sequence, and whether `_` goes before the numbers.
fn naming(dest_root: &str) -> (String, bool) {
    let noext = sequence_root(dest_root);
    let last = noext.chars().last().unwrap_or('_');
    let append_underscore = last != '_' && last != '-' && !last.is_ascii_digit();
    (noext, append_underscore)
}

fn list_inputs(cwd: &Path, accept: fn(&str) -> bool) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let rd = std::fs::read_dir(cwd).map_err(|e| Error::io(cwd, e))?;
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if astrot_core::disk::hidden(&name) {
            continue;
        }
        let Some(ext) = ext_lower(&name) else { continue };
        if accept(&ext) && ent.path().is_file() {
            out.push(ent.path());
        }
    }
    out.sort_by(|a, b| {
        natural_cmp(&a.file_name().unwrap_or_default().to_string_lossy(), &b.file_name().unwrap_or_default().to_string_lossy())
    });
    Ok(out)
}

/// What the images of a folder are, for a window that turns them into a sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderImages {
    /// FITS files, which [`link`] takes; the other images next to them stay out.
    Fits,
    /// Camera RAW files and no FITS; the previews next to them stay out.
    Raw,
    /// XISF, TIFF or PNG files only.
    Other,
    None,
}

/// The frames of `dir` in the order of the sequence made from them, and their kind.
pub fn folder_images(dir: &Path) -> (FolderImages, Vec<String>) {
    for kind in [FolderImages::Fits, FolderImages::Raw, FolderImages::Other] {
        let accept = match kind {
            FolderImages::Fits => is_fits_ext,
            FolderImages::Raw => astrot_io::raw::is_raw_ext,
            _ => is_convertible_ext,
        };
        let mut files = list_inputs(dir, accept).unwrap_or_default();
        take_out_results(&mut files);
        if !files.is_empty() {
            let names = files.iter().filter_map(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
            return (kind, names);
        }
    }
    (FolderImages::None, Vec::new())
}

fn date_obs(p: &Path) -> Option<String> {
    let r = astrot_fits::FitsImageReader::open(p).ok()?;
    r.value("DATE-OBS").and_then(|v| v.as_str()).map(|s| s.trim().to_string())
}

struct Plan {
    out_dir: PathBuf,
    /// What comes before the number in the names of the frames, with the folder asked for.
    prefix: String,
    seq_name: String,
    noext_abs: String,
    ext: String,
}

fn plan(cwd: &Path, opts: &ConvertOptions) -> Result<Plan> {
    if opts.dest_root.is_empty() || opts.dest_root.starts_with('-') {
        return Err(Error::param("sequence name", "first argument is the converted sequence name and shall not start with a -"));
    }
    if opts.dest_root.contains(['/', '\\']) {
        return Err(Error::param("sequence name", format!("specified output name {} contains forbidden characters", opts.dest_root)));
    }
    let root_rel = match &opts.out_dir {
        Some(d) => format!("{}/{}", d.trim_end_matches('/'), opts.dest_root),
        None => opts.dest_root.clone(),
    };
    let out_dir = match &opts.out_dir {
        Some(d) => cwd.join(d),
        None => cwd.to_path_buf(),
    };
    std::fs::create_dir_all(&out_dir).map_err(|e| Error::io(&out_dir, e))?;
    let (noext_rel, underscore) = naming(&root_rel);
    let base = Path::new(&noext_rel).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let seq_name = if underscore { format!("{base}_") } else { base };
    Ok(Plan {
        out_dir,
        prefix: if underscore { format!("{noext_rel}_") } else { noext_rel.clone() },
        seq_name,
        noext_abs: cwd.join(&noext_rel).to_string_lossy().into_owned(),
        ext: opts.ext.clone(),
    })
}

fn out_name(plan: &Plan, index: i32) -> (String, PathBuf) {
    let rel = format!("{}{index:05}.{}", plan.prefix, plan.ext);
    let name = Path::new(&rel).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    (rel, plan.out_dir.join(name))
}

fn write_report(plan: &Plan, lines: &[String]) -> Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    let p = if plan.noext_abs.ends_with('_') {
        format!("{}conversion.txt", plan.noext_abs)
    } else {
        format!("{}_conversion.txt", plan.noext_abs)
    };
    astrot_core::textfile::write(&p, &lines.concat()).map_err(|e| Error::io(&p, e))
}

/// Staging guard against destination names colliding with inputs (`link a`, `convert a`:
/// the engine links or rewrites each frame under a number-carrying output name; when the output
/// names overlap the input set, creating the destination of frame k clobbers the input file
/// of frame k+1 and every later frame then resolves to the first one). When a collision is
/// detected, the inputs are first renamed to hidden temporary paths, returned here; the
/// caller then creates each destination from its staged path and, for real moves, finds the
/// input bytes unchanged.
fn stage_colliding_inputs(files: &[PathBuf], dests: &[PathBuf]) -> Result<Option<Staged>> {
    use std::collections::HashSet;
    let folder_of = |p: &Path| {
        let parent = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf())
    };
    // names that differ only in their letter case are the same file where the system says so
    use astrot_core::paths::name_key;
    let named = |p: &Path| name_key(&folder_of(p).join(p.file_name().unwrap_or_default()));
    let canonical_srcs: HashSet<PathBuf> =
        files.iter().map(|f| name_key(&std::fs::canonicalize(f).unwrap_or_else(|_| f.clone()))).collect();
    // a frame that is a link to another folder is in the way with its own name
    let names: HashSet<PathBuf> = files.iter().map(|f| named(f)).collect();
    let collision = dests.iter().any(|d| {
        let to = named(d);
        names.contains(&to)
            || canonical_srcs.contains(&to) && !matches!(std::fs::canonicalize(d), Ok(c) if !canonical_srcs.contains(&name_key(&c)))
    });
    if !collision {
        return Ok(None);
    }
    let out_dir = dests.first().and_then(|d| d.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
    let mut staged = Staged { files: Vec::with_capacity(files.len()), done: false };
    for (k, src) in files.iter().enumerate() {
        // with its own name at the end: a computer that goes off half way leaves a file to recognize
        let own = src.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| n.len() < 200).unwrap_or_default();
        let tmp = out_dir.join(format!(".astrot_convert_stage_{}_{k:05}_{own}", std::process::id()));
        std::fs::rename(src, &tmp).map_err(|e| Error::io(&tmp, e))?;
        staged.files.push((src.clone(), tmp));
    }
    Ok(Some(staged))
}

/// The inputs under a temporary name, each with its own one. A conversion that fails gives them back.
struct Staged {
    files: Vec<(PathBuf, PathBuf)>,
    done: bool,
}

/// A file that could not be read, with the reason, while the disk it is on is still there.
fn left_out(src: &Path, name: &str, e: &Error) -> Option<String> {
    if matches!(e, Error::Cancelled) || !src.exists() {
        return None;
    }
    // the reasons that name the file already do it with its whole path
    let shown = src.display().to_string();
    let why = e.to_string().replace(&format!("{shown}: "), "").replace(&format!(" on {shown}"), "");
    Some(format!("Warning: {name} is left out, it cannot be read: {why}"))
}

fn own_name(src: &Path) -> String {
    src.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// The error of a conversion that could read none of its files.
fn none_read(files: usize) -> Error {
    Error::param(
        "convert",
        if files == 1 { "the file cannot be read".to_string() } else { format!("none of the {files} files can be read") },
    )
}

impl Staged {
    fn path(&self, k: usize) -> PathBuf {
        self.files[k].1.clone()
    }

    /// The conversion is complete: the inputs whose name was the one of a frame go, the others, and
    /// the ones that could not be read, get their name back.
    fn finish(mut self, unread: &[usize], dests: &[(String, PathBuf)]) {
        let mut kept = Vec::new();
        for (k, (own, tmp)) in std::mem::take(&mut self.files).into_iter().enumerate() {
            if unread.contains(&k) || !dests.iter().any(|(_, d)| astrot_core::paths::name_key(d) == astrot_core::paths::name_key(&own)) {
                kept.push((own, tmp));
            } else {
                let _ = std::fs::remove_file(tmp);
            }
        }
        self.files = kept;
        self.done = self.files.is_empty();
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        for (own, tmp) in self.files.iter().filter(|(_, tmp)| tmp.symlink_metadata().is_ok()) {
            // another frame may have taken the name already
            let mut to = own.clone();
            let mut n = 0;
            while to.symlink_metadata().is_ok() {
                n += 1;
                to = own.with_file_name(format!("original{n}_{}", own.file_name().unwrap_or_default().to_string_lossy()));
            }
            if let Err(e) = std::fs::rename(tmp, &to) {
                let line = format!("Warning: {} could not get its name back and is now {}: {e}", own.display(), tmp.display());
                astrot_core::live::log(&line);
                astrot_core::logger::warning("Convert", &line);
            }
        }
    }
}

/// Creates `dest` from `src`: renamed straight in place when the input was staged (a link stays a
/// link, and the file it names stays where it is), otherwise the usual link-or-copy of
/// [`link_file`]. A destination equal to its (canonical) source keeps the file as is.
fn place_frame(src: &Path, dest: &Path, staged: bool) -> Result<PathBuf> {
    if !staged {
        return link_file(src, dest);
    }
    let src_abs = std::fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
    if dest.symlink_metadata().is_ok() {
        std::fs::remove_file(dest).map_err(|e| Error::io(dest, e))?;
    }
    std::fs::rename(src, dest).map_err(|e| Error::io(dest, e))?;
    Ok(src_abs)
}

/// The sequence of the frames just written. Its `.seq` is written in the output folder too: the one
/// of an earlier run, with the count and the alignment of other frames, would be used again.
fn finish(plan: &Plan, start: i32, count: usize, first: &Path) -> Result<Sequence> {
    let mut seq = Sequence::new_regular(plan.out_dir.clone(), plan.seq_name.clone(), start, count as i32, 5);
    // a first file cut short does not hide the others
    let next = |k: i32| astrot_fits::FitsImageReader::open(out_name(plan, start + k).1).ok();
    let r = astrot_fits::FitsImageReader::open(first).or_else(|e| (1..count as i32).find_map(next).ok_or(e))?;
    // the engine writes `L -1` here: the layer count is learnt when the sequence is first opened.
    seq.nb_layers = -1;
    seq.rx = r.width();
    seq.ry = r.height();
    seq.bitpix = crate::frames::plan_bitpix(r.sample_format());
    seq.write()?;
    Ok(seq)
}

/// the engine `link`: symbolic links (copies when links are impossible) to every FITS file of `cwd`.
pub fn link(cwd: &Path, opts: &ConvertOptions) -> Result<ConvertReport> {
    let mut files = list_inputs(cwd, is_fits_ext)?;
    if files.is_empty() {
        return Err(Error::param("link", "no FITS files were found for link"));
    }
    let t_start = std::time::Instant::now();
    let mut messages = name_results(&take_out_results(&mut files));
    messages.extend(mixed_filters(&files, &opts.dest_root));
    note_symlinks(&mut messages);
    if opts.sort_by_date {
        messages.push("Sorting FITS files using DATE-OBS".to_string());
        let dated: Option<Vec<(String, PathBuf)>> = files.iter().map(|f| date_obs(f).map(|d| (d, f.clone()))).collect();
        match dated {
            Some(mut d) => {
                d.sort_by(|a, b| a.0.cmp(&b.0));
                files = d.into_iter().map(|(_, f)| f).collect();
            }
            None => messages.push("Sorting by date could not be done, a file doesn't have DATE-OBS, not sorting".to_string()),
        }
    }
    messages.push(format!("Link: processing {} FITS file{}...", files.len(), if files.len() == 1 { "" } else { "s" }));
    let plan = plan(cwd, opts)?;
    let mut report = Vec::new();
    let mut first_out = None;
    let dests: Vec<(String, PathBuf)> = files.iter().enumerate().map(|(k, _)| out_name(&plan, opts.start + k as i32)).collect();
    let staged = stage_colliding_inputs(&files, &crate::parx::map_collect(&dests[..], |(_, d)| d.clone()))?;
    // the inputs have a temporary name until the end
    let _hold = staged.is_some().then(astrot_core::stop::hold);
    astrot_core::live::flush(&mut messages);
    astrot_core::live::progress("Converting files", 0.0);
    // The frames are placed by parallel workers, as the conversion of the reference; the report
    // keeps the order of the files.
    let order: Vec<usize> = (0..files.len()).collect();
    let workers = crate::parallel::max_threads().min(files.len()).max(1);
    let placed_count = std::sync::atomic::AtomicUsize::new(0);
    let first_read = std::sync::atomic::AtomicBool::new(true);
    let placed = crate::parallel::map_ordered(&order, workers, |&k| -> Result<PathBuf> {
        let src = &files[k];
        let (rel, dest) = &dests[k];
        let from = staged.as_ref().map(|s| s.path(k)).unwrap_or_else(|| src.clone());
        let src_abs_place = place_frame(&from, dest, staged.is_some())?;
        if astrot_core::live::active()
            && let Ok(r) = astrot_fits::FitsImageReader::open(dest)
        {
            let (w, h, c, bits) = (r.width(), r.height(), r.channels(), r.bitpix().unsigned_abs() as u32);
            let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            astrot_core::live::reading_fits(&name, c, w, h, bits);
            if first_read.swap(false, std::sync::atomic::Ordering::Relaxed) {
                let fmt = if bits == 32 { SampleFormat::F32 } else { SampleFormat::U16 };
                astrot_core::live::log(&format!("{} image(s) can be processed in parallel", images_in_parallel(w, h, c, fmt)));
            }
            astrot_core::live::saving_fits(&display_dest(rel), c, w, h, bits);
            let done = placed_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            astrot_core::live::progress_fraction(done as f64 / files.len() as f64);
        }
        Ok(std::fs::canonicalize(src).unwrap_or(src_abs_place))
    });
    for (k, src_abs) in placed.into_iter().enumerate() {
        report.push(format!("'{}' -> '{}'\n", src_abs?.display(), dests[k].0));
        if first_out.is_none() {
            first_out = Some(dests[k].1.clone());
        }
    }
    if let Some(staged) = staged {
        staged.finish(&[], &dests);
    }
    write_report(&plan, &report)?;
    let first = first_out.ok_or_else(|| Error::param("link", "nothing linked"))?;
    let seq = finish(&plan, opts.start, files.len(), &first)?;
    messages.push(succeeded(files.len(), 0));
    astrot_core::live::flush(&mut messages);
    astrot_core::live::progress("", 1.0);
    astrot_core::live::time_msg("Execution time", t_start);
    Ok(ConvertReport { seq, converted: files.len(), messages })
}

/// the engine's final conversion message (`end_convert`, regular FITS sequence output).
fn succeeded(n: usize, failed: usize) -> String {
    format!("Conversion succeeded, {n} file(s) created for {} input file(s) ({n} image(s) converted, {failed} failed)", n + failed)
}

/// Symbolic link (copy when links are impossible) from `dest` to `src`; returns the absolute
/// source path.
/// `test_if_symlink_is_ok`: symbolic links ask for the Developer Mode on Windows.
#[cfg(windows)]
pub fn symlinks_allowed() -> bool {
    use std::os::windows::process::CommandExt;
    static ALLOWED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    *ALLOWED.get_or_init(|| {
        std::process::Command::new("reg")
            .args(["query", r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock", "/v", "AllowDevelopmentWithoutDevLicense"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains("0x1"))
    })
}

/// Symbolic links are always there on this system.
#[cfg(not(windows))]
pub fn symlinks_allowed() -> bool {
    true
}

/// `convert_thread_worker`: the log says when the frames will be copied instead of linked.
fn note_symlinks(messages: &mut Vec<String>) {
    if !symlinks_allowed() {
        messages
            .push("You should enable the Developer Mode in order to create symbolic links instead of simply copying files.".to_string());
    }
}

fn link_file(src: &Path, dest: &Path) -> Result<PathBuf> {
    let src_abs = std::fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
    // `convert basename` on a working directory whose frames already carry the output name:
    // the destination path IS the input file (the engine links the file list to its output names).
    // Removing it before linking produced a self-referencing symlink: skip the link instead,
    // the frame already holds the wanted data.
    if std::fs::canonicalize(dest).ok().as_deref() == Some(src_abs.as_path()) {
        return Ok(src_abs);
    }
    if dest.exists() || dest.symlink_metadata().is_ok() {
        std::fs::remove_file(dest).map_err(|e| Error::io(dest, e))?;
    }
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&src_abs, dest).is_ok();
    #[cfg(windows)]
    let linked = symlinks_allowed() && std::os::windows::fs::symlink_file(&src_abs, dest).is_ok();
    #[cfg(not(any(unix, windows)))]
    let linked = false;
    if !linked && rewrite_fits(&src_abs, dest).is_err() {
        astrot_core::disk::copy(&src_abs, dest).map_err(|e| Error::io(dest, e))?;
    }
    Ok(src_abs)
}

/// The frame written again where it cannot be linked (`any_to_new_fits`): the samples in their
/// format, the header kept, the name of the original file in `FILENAME` (65 characters at most,
/// what fits a card without a comment).
fn rewrite_fits(src: &Path, dest: &Path) -> Result<()> {
    if !ext_lower(&src.to_string_lossy()).is_some_and(|e| is_fits_ext(&e) && !e.ends_with(".fz")) {
        return Err(Error::param("convert", "not a plain FITS file"));
    }
    let mut img = astrot_io::load_plan(src)?;
    let fmt = match img.meta.source_format.unwrap_or(SampleFormat::F32) {
        f @ (SampleFormat::U8 | SampleFormat::U16 | SampleFormat::F32) => f,
        SampleFormat::I16 => SampleFormat::U16,
        _ => SampleFormat::F32,
    };
    // `copy_filename` after `any_to_new_fits`: the name of the file read replaces any earlier one
    // (a merged frame names the frame of the sequence it came from).
    let name: String = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().chars().take(65).collect();
    img.meta.set("FILENAME", astrot_core::CardValue::Str(name), "");
    astrot_fits::write_image(dest, &img, fmt)
}

/// Per-image transformation of `convert` (the engine `-debayer`): the loaded image in, the image to
/// write out; it may append log lines or fail the conversion.
pub type ConvertHook<'a> = dyn Fn(Image, &mut Vec<String>) -> Result<Image> + Sync + 'a;

/// the engine `convert` (FITS, XISF, TIFF, PNG and camera RAW inputs, or the other pictures): FITS files are linked (the engine's
/// `allow_link`), other images are rewritten as FITS files keeping their sample format and
/// header.
pub fn convert(cwd: &Path, opts: &ConvertOptions) -> Result<ConvertReport> {
    convert_with(cwd, opts, None)
}

/// [`convert`] with a per-image [`ConvertHook`]; with a hook every image (FITS included) is read,
/// transformed and written, as the engine does with `-debayer`.
pub fn convert_with(cwd: &Path, opts: &ConvertOptions, hook: Option<&mut ConvertHook>) -> Result<ConvertReport> {
    convert_with_raw(cwd, opts, astrot_io::raw::RawOptions::CONVERSION, hook)
}

/// [`convert_with`] with explicit RAW decoder options (`convertraw -black=`): the frames the
/// decoder reads carry the camera black level, or its offsets when it is turned off.
pub fn convert_with_raw(
    cwd: &Path,
    opts: &ConvertOptions,
    raw: astrot_io::raw::RawOptions,
    hook: Option<&mut ConvertHook>,
) -> Result<ConvertReport> {
    let files = inputs(cwd, opts)?;
    run_raw(cwd, opts, &files, None, raw, hook)
}

fn fitseq_plan(cwd: &Path, opts: &ConvertOptions) -> Result<Plan> {
    if opts.dest_root.is_empty() || opts.dest_root.starts_with('-') {
        return Err(Error::param("sequence name", "first argument is the converted sequence name and shall not start with a -"));
    }
    if opts.dest_root.contains(['/', '\\']) {
        return Err(Error::param("sequence name", format!("specified output name {} contains forbidden characters", opts.dest_root)));
    }
    let root_rel = match &opts.out_dir {
        Some(d) => format!("{}/{}", d.trim_end_matches('/'), opts.dest_root),
        None => opts.dest_root.clone(),
    };
    let out_dir = match &opts.out_dir {
        Some(d) => cwd.join(d),
        None => cwd.to_path_buf(),
    };
    std::fs::create_dir_all(&out_dir).map_err(|e| Error::io(&out_dir, e))?;
    let noext_rel = sequence_root(&root_rel);
    let seq_name = Path::new(&noext_rel).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Plan {
        out_dir,
        prefix: noext_rel.clone(),
        seq_name,
        noext_abs: cwd.join(&noext_rel).to_string_lossy().into_owned(),
        ext: opts.ext.clone(),
    })
}

fn convert_sample_format(img: &Image) -> SampleFormat {
    let source = img.meta.source_format.unwrap_or(SampleFormat::F32);
    match source {
        SampleFormat::U8 | SampleFormat::U16 | SampleFormat::F32 => source,
        SampleFormat::I16 => SampleFormat::U16,
        _ => SampleFormat::F32,
    }
}

/// `readraw`: the lines of the RAW decoder on the live log.
fn log_raw_decoding(img: &Image, name: &str) {
    let (iso, shutter) = (img.meta.get_f64("ISOSPEED").unwrap_or(0.0), img.meta.get_f64("EXPTIME").unwrap_or(0.0));
    let camera = img.meta.get_str("INSTRUME").unwrap_or_default().trim().to_string();
    let iso = astrot_core::cfmt::fmt_g(iso);
    astrot_core::live::log(&if shutter > 0.0 && shutter < 1.0 {
        format!("Decoding {camera} file (ISO={iso}, Exposure=1/{:.1} sec)", 1.0 / shutter)
    } else {
        format!("Decoding {camera} file (ISO={iso}, Exposure={shutter:.1} sec)")
    });
    if let Some(pattern) = img.meta.get_str("BAYERPAT") {
        astrot_core::live::log(&format!("Filter pattern: {}", pattern.trim()));
    }
    astrot_core::live::log(&format!("Reading RAW: file {name}, {} layer(s), {}x{} pixels", img.channels(), img.width(), img.height()));
}

/// `compute_nb_images_fit_mem` without debayer: the frames converted at once.
fn images_in_parallel(w: usize, h: usize, c: usize, fmt: SampleFormat) -> usize {
    let bytes = if fmt == SampleFormat::F32 { 4 } else { 2 };
    let image = crate::parallel::image_mb(w, h, c, bytes);
    let threads = crate::parallel::max_threads();
    crate::parallel::max_memory_mb().map_or(threads, |avail| ((avail + image) / image) as usize).min(threads)
}

/// The output of a conversion as the reference names it: its folder, then the system separator.
fn display_dest(rel: &str) -> String {
    match rel.rfind(['/', '\\']) {
        Some(at) => format!("{}{}{}", &rel[..at], std::path::MAIN_SEPARATOR, &rel[at + 1..]),
        None => rel.to_string(),
    }
}

fn load_convert_image(
    src: &Path,
    raw: astrot_io::raw::RawOptions,
    hook: &mut Option<&mut ConvertHook>,
    messages: &mut Vec<String>,
) -> Result<Image> {
    let mut img = astrot_io::load_plan_with(src, raw)?;
    if let Some(h) = hook.as_deref_mut() {
        img = h(img, messages)?;
    }
    Ok(img)
}

/// the engine `convert -fitseq`: one multi-HDU FITS file plus its `T F` sequence metadata.
/// Frames are streamed into the writer; geometry and output sample format must be consistent.
pub fn convert_fitseq_with(
    cwd: &Path,
    opts: &ConvertOptions,
    output_ext: &str,
    mut hook: Option<&mut ConvertHook>,
    compression: Option<&astrot_fits::CompressPlan>,
) -> Result<ConvertReport> {
    let mut files = inputs(cwd, opts)?;
    let plan = fitseq_plan(cwd, opts)?;
    let extension = if output_ext.starts_with('.') { output_ext.to_string() } else { format!(".{output_ext}") };
    let output_path = PathBuf::from(format!("{}{extension}", plan.noext_abs));
    if let Ok(output_abs) = std::fs::canonicalize(&output_path) {
        files.retain(|p| std::fs::canonicalize(p).map(|src| src != output_abs).unwrap_or(true));
    }
    if files.is_empty() {
        return Err(Error::param("convert", "no file to convert in the working directory"));
    }

    let mut messages = vec![format!("Convert: processing {} file{}...", files.len(), if files.len() == 1 { "" } else { "s" })];
    let raw = astrot_io::raw::RawOptions::CONVERSION;
    let inputs = files.len();
    let mut read = |src: &Path, messages: &mut Vec<String>| -> Result<Option<Image>> {
        match load_convert_image(src, raw, &mut hook, messages) {
            Ok(img) => Ok(Some(img)),
            Err(e) => {
                messages.push(left_out(src, &own_name(src), &e).ok_or(e)?);
                Ok(None)
            }
        }
    };
    let first = loop {
        let Some(src) = files.first() else {
            astrot_core::live::flush(&mut messages);
            return Err(none_read(inputs));
        };
        match read(src, &mut messages)? {
            Some(img) => break img,
            None => files.remove(0),
        };
    };
    let format = convert_sample_format(&first);
    let mut writer = match compression {
        Some(plan) => astrot_fits::FitsSequenceWriter::create_compressed(&output_path, &first, format, plan)?,
        None => astrot_fits::FitsSequenceWriter::create(&output_path, &first, format)?,
    };
    let report_dest = output_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let first_src = std::fs::canonicalize(&files[0]).unwrap_or_else(|_| files[0].clone());
    let mut report = vec![format!("'{}' -> '{report_dest}' image 0\n", first_src.display())];
    for src in files.iter().skip(1) {
        let Some(img) = read(src, &mut messages)? else { continue };
        if convert_sample_format(&img) != format {
            return Err(Error::param("convert -fitseq", "all frames must use the same sample format"));
        }
        match compression {
            Some(plan) => writer.append_compressed(&img, plan)?,
            None => writer.append(&img)?,
        }
        let src_abs = std::fs::canonicalize(src).unwrap_or_else(|_| src.clone());
        report.push(format!("'{}' -> '{report_dest}' image {}\n", src_abs.display(), report.len()));
    }
    writer.finish()?;
    let converted = report.len();
    write_report(&plan, &report)?;

    let mut seq = Sequence::new_regular(plan.out_dir.clone(), plan.seq_name.clone(), 0, converted as i32, 0);
    seq.seq_type = crate::SeqType::FitSeq;
    seq.nb_layers = -1;
    seq.rx = first.width();
    seq.ry = first.height();
    seq.bitpix = crate::frames::plan_bitpix(format);
    seq.write()?;
    messages.push(format!(
        "Conversion succeeded, 1 file(s) created for {inputs} input file(s) ({converted} image(s) converted, {} failed)",
        inputs - converted
    ));
    Ok(ConvertReport { seq, converted, messages })
}

/// the engine `convert -ser`: one SER v2/v3 file plus, for two frames or more, its `T S` sequence
/// metadata and the `<root>_conversion.txt` report (`src/core/command.c` `process_convert`,
/// `src/io/conversion.c`, `src/io/ser.c`).
///
/// 32-bit input images are skipped, as the engine skips them for a SER destination ("Converting 32
/// bits images ... to 16 bits is not supported, ignoring file."): a SER holds 8 or 16-bit
/// samples only. Any other failure (a frame whose geometry, colour id or depth differs) discards
/// the file, exactly like the reference, which aborts a SER conversion as soon as one image is
/// rejected.
pub fn convert_ser_with(cwd: &Path, opts: &ConvertOptions, mut hook: Option<&mut ConvertHook>) -> Result<ConvertReport> {
    let mut files = inputs(cwd, opts)?;
    let plan = fitseq_plan(cwd, opts)?;
    let output_path = PathBuf::from(format!("{}.ser", plan.noext_abs));
    if opts.out_dir.is_none() && output_path.exists() {
        return Err(Error::param(
            "convert",
            format!(
                "Destination sequence {} already exists in the current folder, cannot proceed.",
                output_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            ),
        ));
    }
    if let Ok(output_abs) = std::fs::canonicalize(&output_path) {
        files.retain(|p| std::fs::canonicalize(p).map(|src| src != output_abs).unwrap_or(true));
    }
    if files.is_empty() {
        return Err(Error::param("convert", "no file to convert in the working directory"));
    }
    let report_dest = output_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut messages = vec![format!("Convert: processing {} file{}...", files.len(), if files.len() == 1 { "" } else { "s" })];
    messages.push(format!("Created SER file {report_dest}"));
    let mut writer = astrot_io::ser::SerWriter::create(&output_path)?;
    let mut report: Vec<String> = Vec::new();
    let mut failed = 0usize;
    let mut aborted = false;
    let mut unread = 0usize;
    for src in &files {
        let mut img = match astrot_io::load_plan(src) {
            Ok(img) => img,
            Err(e) => {
                messages.push(left_out(src, &own_name(src), &e).ok_or(e)?);
                unread += 1;
                continue;
            }
        };
        if let Some(h) = hook.as_deref_mut() {
            img = h(img, &mut messages)?;
        }
        let depth = match img.meta.source_format {
            Some(SampleFormat::U8) => astrot_io::ser::SerDepth::U8,
            Some(SampleFormat::U16 | SampleFormat::I16) => astrot_io::ser::SerDepth::U16,
            _ => {
                let src_abs = std::fs::canonicalize(src).unwrap_or_else(|_| src.clone());
                messages
                    .push(format!("Converting 32 bits images (from {}) to 16 bits is not supported, ignoring file.", src_abs.display()));
                failed += 1;
                continue;
            }
        };
        if let Err(e) = writer.append(&img, depth, &mut messages) {
            let text = e.to_string();
            let text = text.split_once(": ").map(|(_, m)| m.to_string()).unwrap_or(text);
            messages.push(text);
            aborted = true;
            break;
        }
        let src_abs = std::fs::canonicalize(src).unwrap_or_else(|_| src.clone());
        report.push(format!("'{}' -> '{report_dest}' image {}\n", src_abs.display(), report.len()));
    }
    let frames = writer.frame_count();
    if unread == files.len() {
        // the writer leaves nothing when it is not finished; a film of that name stays as it is
        drop(writer);
        astrot_core::live::flush(&mut messages);
        return Err(none_read(files.len()));
    }
    // the engine's writer reports the frame count when the input list is exhausted; a rejected image
    // aborts the conversion before that point and the line is not printed.
    if !aborted {
        messages.push(format!("Saved {frames} image{} in the sequence", if frames == 1 { "" } else { "s" }));
    }
    if aborted || failed > 0 {
        drop(writer);
        messages.push(format!("Removing failed SER file: {report_dest}"));
        messages.push(format!("Conversion aborted, 0 file(s) created for {} input file(s)", files.len()));
        let mut seq = Sequence::new_regular(plan.out_dir.clone(), plan.seq_name.clone(), 0, frames as i32, 0);
        seq.seq_type = crate::SeqType::Ser;
        return Ok(ConvertReport { seq, converted: 0, messages });
    }
    let has_timestamps = writer.has_timestamps();
    writer.finish(&mut messages)?;
    write_report(&plan, &report)?;
    let mut seq = Sequence::new_regular(plan.out_dir.clone(), plan.seq_name.clone(), 0, frames as i32, 0);
    seq.seq_type = crate::SeqType::Ser;
    seq.nb_layers = -1;
    if let Some(probe) = files.iter().find_map(|f| astrot_io::load_plan(f).ok()) {
        seq.rx = probe.width();
        seq.ry = probe.height();
    }
    messages.push(format!(
        "Conversion succeeded, 1 file(s) created for {} input file(s) ({frames} image(s) converted, {unread} failed)",
        files.len()
    ));
    // the engine reports the successful conversion, then opens the sequence it wrote: the warning and
    // the sequence file come from that second step.
    if frames >= 2 {
        if !has_timestamps {
            messages.push("Warning: no timestamps stored in the SER sequence.".to_string());
        }
        seq.write()?;
    } else {
        messages
            .push("Cannot load SER sequence. Need at least 2 frames to be usable. Please convert the SER file into FITS file.".to_string());
    }
    Ok(ConvertReport { seq, converted: frames as usize, messages })
}

/// the engine `merge` of regular sequences (`process_merge`): the frames of the input sequences, in
/// the order they are given, converted as `convert` converts FITS files.
///
/// `names` are the source paths as the engine writes them in the conversion report: the directory
/// of the sequence as it was given, then the file name; without them the absolute path of the
/// source is written, as `convert` does.
pub fn convert_files(cwd: &Path, opts: &ConvertOptions, files: &[PathBuf], names: Option<&[String]>) -> Result<ConvertReport> {
    run(cwd, opts, files, names, None)
}

/// Numbered FITS files out of `count` frames that `read` gives one at a time, for the sequences
/// that keep all their frames in one file; `names` are the frames as the report writes them.
pub fn convert_frames(
    cwd: &Path,
    opts: &ConvertOptions,
    names: &[String],
    read: &(dyn Fn(usize) -> Result<astrot_core::Image> + Sync),
) -> Result<ConvertReport> {
    let plan = plan(cwd, opts)?;
    let order: Vec<usize> = (0..names.len()).collect();
    let workers = crate::parallel::max_threads().min(order.len()).max(1);
    let written = crate::parallel::map_ordered(&order, workers, |&k| -> Result<(String, PathBuf)> {
        let img = read(k)?;
        let (rel, dest) = out_name(&plan, opts.start + k as i32);
        let format = match img.meta.source_format {
            Some(f @ (SampleFormat::U8 | SampleFormat::U16)) => f,
            Some(SampleFormat::I16) => SampleFormat::U16,
            _ => SampleFormat::F32,
        };
        astrot_fits::write_image(&dest, &img, format)?;
        Ok((rel, dest))
    })
    .into_iter()
    .collect::<Result<Vec<_>>>()?;
    let report: Vec<String> = names.iter().zip(&written).map(|(name, (rel, _))| format!("'{name}' -> '{rel}'\n")).collect();
    write_report(&plan, &report)?;
    let (_, first) = written.first().ok_or_else(|| Error::param("convert", "nothing converted"))?;
    let seq = finish(&plan, opts.start, written.len(), first)?;
    Ok(ConvertReport { seq, converted: written.len(), messages: vec![succeeded(written.len(), 0)] })
}

fn run(
    cwd: &Path,
    opts: &ConvertOptions,
    files: &[PathBuf],
    names: Option<&[String]>,
    hook: Option<&mut ConvertHook>,
) -> Result<ConvertReport> {
    run_raw(cwd, opts, files, names, astrot_io::raw::RawOptions::CONVERSION, hook)
}

fn run_raw(
    cwd: &Path,
    opts: &ConvertOptions,
    files: &[PathBuf],
    names: Option<&[String]>,
    raw: astrot_io::raw::RawOptions,
    hook: Option<&mut ConvertHook>,
) -> Result<ConvertReport> {
    let plan = plan(cwd, opts)?;
    let mut report = Vec::new();
    let mut first_out = None;
    let mut unread: Vec<usize> = Vec::new();
    let t_start = std::time::Instant::now();
    let mut messages = Vec::new();
    note_symlinks(&mut messages);
    messages.push(format!("Convert: processing {} file{}...", files.len(), if files.len() == 1 { "" } else { "s" }));
    let dests: Vec<(String, PathBuf)> = files.iter().enumerate().map(|(k, _)| out_name(&plan, opts.start + k as i32)).collect();
    let staged = stage_colliding_inputs(files, &crate::parx::map_collect(&dests[..], |(_, d)| d.clone()))?;
    // the inputs have a temporary name until the end
    let _hold = staged.is_some().then(astrot_core::stop::hold);
    // Every file is decoded and saved by its own worker, as the conversion of the reference runs
    // on all the cores; the report and the log keep the order of the files.
    {
        let hook: Option<&ConvertHook> = hook.map(|h| &*h);
        let order: Vec<usize> = (0..files.len()).collect();
        let workers = crate::parallel::max_threads().min(files.len()).max(1);
        astrot_core::live::flush(&mut messages);
        astrot_core::live::progress("Converting files", 0.0);
        let done = std::sync::atomic::AtomicUsize::new(0);
        let tick = || {
            let n = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            astrot_core::live::progress_fraction(n as f64 / files.len().max(1) as f64);
        };
        let first_read = std::sync::atomic::AtomicBool::new(true);
        let placed = crate::parallel::map_ordered(&order, workers, |&k| -> Result<(Option<PathBuf>, Vec<String>)> {
            let src = &files[k];
            let dest = &dests[k].1;
            let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let is_fits = ext_lower(&name).is_some_and(|e| is_fits_ext(&e) && !e.ends_with(".fz"));
            let from = staged.as_ref().map(|s| s.path(k)).unwrap_or_else(|| src.clone());
            if is_fits && hook.is_none() {
                let placed = place_frame(&from, dest, staged.is_some());
                tick();
                return placed.map(|p| (Some(p), Vec::new()));
            }
            let mut img = match astrot_io::load_plan_with(&from, raw) {
                Ok(img) => img,
                // one damaged file does not stop the others
                Err(e) => {
                    let line = left_out(&from, &name, &e).ok_or(e)?;
                    tick();
                    return Ok((None, vec![line]));
                }
            };
            // the decoder writes the name of the file it reads
            if staged.is_some() && img.meta.get_str("FILENAME").is_some_and(|n| n.starts_with(".astrot_convert_stage_")) {
                img.meta.set("FILENAME", astrot_core::CardValue::Str(name.clone()), "");
            }
            let mut log = Vec::new();
            if let Some(h) = hook {
                img = h(img, &mut log)?;
                astrot_core::live::flush(&mut log);
            }
            let fmt = match img.meta.source_format.unwrap_or(SampleFormat::F32) {
                f @ (SampleFormat::U8 | SampleFormat::U16 | SampleFormat::F32) => f,
                SampleFormat::I16 => SampleFormat::U16,
                _ => SampleFormat::F32,
            };
            let (w, h, c) = (img.width(), img.height(), img.channels());
            if astrot_core::live::active() {
                if ext_lower(&name).is_some_and(|e| astrot_io::raw::is_raw_ext(&e)) {
                    log_raw_decoding(&img, &name);
                }
                if first_read.swap(false, std::sync::atomic::Ordering::Relaxed) {
                    astrot_core::live::log(&format!("{} image(s) can be processed in parallel", images_in_parallel(w, h, c, fmt)));
                }
            }
            astrot_fits::write_image(dest, &img, fmt)?;
            let bits = match fmt {
                SampleFormat::U8 => 8,
                SampleFormat::U16 => 16,
                _ => 32,
            };
            astrot_core::live::saving_fits(&display_dest(&dests[k].0), c, w, h, bits);
            tick();
            Ok((Some(std::fs::canonicalize(src).unwrap_or_else(|_| src.clone())), log))
        });
        for (k, (src, placed)) in files.iter().zip(placed).enumerate() {
            let (src_abs, mut log) = placed?;
            messages.append(&mut log);
            let Some(src_abs) = src_abs else {
                // a frame of an earlier run does not take the place of this one
                if staged.is_none()
                    && !files.iter().any(|f| astrot_core::paths::same_file(f, &dests[k].1))
                    && dests[k].1.symlink_metadata().is_ok()
                {
                    std::fs::remove_file(&dests[k].1).map_err(|e| Error::io(&dests[k].1, e))?;
                }
                if opts.places {
                    astrot_core::atomic::save(&dests[k].1, b"SIMPLE  =").map_err(|e| Error::io(&dests[k].1, e))?;
                }
                unread.push(k);
                continue;
            };
            // the numbers of the sequence have no holes, unless they are to be those of the files
            let at = if opts.places { k } else { k - unread.len() };
            if at != k {
                astrot_core::atomic::replace(&dests[k].1, &dests[at].1).map_err(|e| Error::io(&dests[at].1, e))?;
            }
            let shown = names
                .map(|n| n[k].clone())
                .unwrap_or_else(|| std::fs::canonicalize(src).unwrap_or_else(|_| src_abs.clone()).display().to_string());
            report.push(format!("'{shown}' -> '{}'\n", dests[at].0));
            if first_out.is_none() {
                first_out = Some(dests[at].1.clone());
            }
        }
    }
    let converted = files.len() - unread.len();
    if converted == 0 {
        astrot_core::live::flush(&mut messages);
        return Err(none_read(files.len()));
    }
    if let Some(staged) = staged {
        staged.finish(&unread, &dests);
    }
    write_report(&plan, &report)?;
    let first = first_out.ok_or_else(|| Error::param("convert", "nothing converted"))?;
    let seq = finish(&plan, opts.start, if opts.places { files.len() } else { converted }, &first)?;
    messages.push(succeeded(converted, unread.len()));
    astrot_core::live::flush(&mut messages);
    astrot_core::live::progress("", 1.0);
    astrot_core::live::time_msg("Execution time", t_start);
    Ok(ConvertReport { seq, converted, messages })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec!["l10.fit", "l2.fit", "l1.fit", "l02.fit"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["l1.fit", "l2.fit", "l02.fit", "l10.fit"]);
    }

    #[test]
    fn a_failed_conversion_gives_the_inputs_back() {
        let dir = std::env::temp_dir().join(format!("astrot-convert-back-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<PathBuf> = (1..=3).map(|k| dir.join(format!("a_{k}.fit"))).collect();
        for (k, f) in files.iter().enumerate() {
            std::fs::write(f, [k as u8]).unwrap();
        }
        let dests: Vec<PathBuf> = (2..=4).map(|k| dir.join(format!("a_{k}.fit"))).collect();
        let staged = stage_colliding_inputs(&files, &dests).unwrap().expect("the names overlap");
        assert!(files.iter().all(|f| !f.exists()));
        // the first frame has been placed when the second one fails
        place_frame(&staged.path(0), &dests[0], true).unwrap();
        drop(staged);
        let read = |name: &str| std::fs::read(dir.join(name)).unwrap()[0];
        assert_eq!((read("a_2.fit"), read("original1_a_2.fit"), read("a_3.fit")), (0, 1, 2));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The result of a stack saved among its frames does not enter the sequence, in the list of a
    /// window as in the command; a folder of stacks is taken whole.
    #[test]
    fn the_result_of_a_stack_is_not_one_of_its_frames() {
        let dir = std::env::temp_dir().join(format!("astrot_result_among_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, count: i64| {
            let mut image = Image::new(4, 4, 1).unwrap();
            image.meta.set("STACKCNT", astrot_core::CardValue::Int(count), "");
            astrot_io::save(dir.join(name), &image, &astrot_io::SaveOptions::default()).unwrap();
        };
        for (name, count) in [("a_stacked.fit", 40), ("light_1.fit", 1), ("light_2.fit", 1), ("light_3.fit", 1)] {
            write(name, count);
        }
        assert_eq!(folder_images(&dir).1, ["light_1.fit", "light_2.fit", "light_3.fit"]);
        let opts = ConvertOptions { dest_root: "s".into(), out_dir: Some("p".into()), ..ConvertOptions::default() };
        let done = link(&dir, &opts).unwrap();
        assert!(done.messages.iter().any(|m| m.contains("a_stacked.fit is left out")), "{:?}", done.messages);
        assert!(dir.join("p").join("s_00003.fit").exists() && !dir.join("p").join("s_00004.fit").exists());
        for (name, count) in [("light_1.fit", 10), ("light_2.fit", 20), ("light_3.fit", 30)] {
            write(name, count);
        }
        assert_eq!(folder_images(&dir).1.len(), 4, "stacks to put together");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lights of several filters in one folder are told, one frame for each filter and the darks are not.
    #[test]
    fn frames_of_different_filters_are_told() {
        let dir = std::env::temp_dir().join(format!("astrot_filters_mixed_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut files = Vec::new();
        for (k, filter) in ["L", "R", "G", "l", "R"].into_iter().enumerate() {
            let mut image = Image::new(4, 4, 1).unwrap();
            image.meta.set("FILTER", astrot_core::CardValue::Str(filter.into()), "");
            files.push(dir.join(format!("f_{k}.fit")));
            astrot_io::save(&files[k], &image, &astrot_io::SaveOptions::default()).unwrap();
        }
        assert!(mixed_filters(&files, "light").unwrap().contains("(L, R, G)"));
        assert_eq!(mixed_filters(&files[..3], "colors"), None, "a composition");
        assert_eq!(mixed_filters(&files, "../process/dark"), None);
        assert_eq!(mixed_filters(&[files[0].clone(), files[3].clone()], "light"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A damaged picture among the others is left out and named, the numbers have no holes, and the
    /// originals that could not be read, or whose name nothing took, are still there.
    #[test]
    fn a_damaged_file_does_not_stop_the_conversion() {
        let dir = std::env::temp_dir().join(format!("astrot-convert-damaged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let put = |to: &Path| {
            std::fs::create_dir_all(to).unwrap();
            for k in 1..=4 {
                let img = Image::from_planar(4, 4, 1, vec![k as f32 / 8.0; 16]).unwrap();
                astrot_io::save(to.join(format!("a_{k}.xisf")), &img, &astrot_io::SaveOptions::default()).unwrap();
            }
            std::fs::write(to.join("a_2.xisf"), b"XISF0100 damaged").unwrap();
        };
        let lights = dir.join("lights");
        put(&lights);
        std::fs::write(lights.join("._a_1.xisf"), b"finder").unwrap();
        let opts = ConvertOptions { dest_root: "light".into(), out_dir: Some("../process".into()), ..Default::default() };
        std::fs::create_dir_all(dir.join("process")).unwrap();
        std::fs::write(dir.join("process/light_00002.fit"), b"old").unwrap();
        let value = |p: PathBuf| astrot_io::load(p).unwrap().data()[0];
        let done = convert(&lights, &opts).unwrap();
        assert_eq!(done.converted, 3);
        assert!(done.messages.iter().any(|m| m.contains("a_2.xisf is left out")), "{:?}", done.messages);
        let frame = |k: usize| dir.join(format!("process/light_{k:05}.fit"));
        assert_eq!([value(frame(1)), value(frame(2)), value(frame(3))], [0.125, 0.375, 0.5]);
        assert!(!frame(4).exists() && lights.join("a_2.xisf").exists());
        // one file for all the frames
        let one =
            convert_fitseq_with(&lights, &ConvertOptions { dest_root: "all".into(), ..Default::default() }, "fit", None, None).unwrap();
        assert_eq!((one.converted, one.seq.number), (3, 3));
        for made in ["all.fit", "all.seq"] {
            let _ = std::fs::remove_file(lights.join(made));
        }
        for k in [1, 3, 4] {
            std::fs::write(lights.join(format!("a_{k}.xisf")), b"no").unwrap();
        }
        assert!(convert(&lights, &opts).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn linked_frames_numbered_again_keep_their_order_and_their_originals() {
        let dir = std::env::temp_dir().join(format!("astrot-convert-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (lights, work) = (dir.join("lights"), dir.join("work"));
        std::fs::create_dir_all(&lights).unwrap();
        std::fs::create_dir_all(&work).unwrap();
        for k in 1..=4 {
            let img = Image::from_planar(4, 4, 1, vec![k as f32 / 8.0; 16]).unwrap();
            astrot_fits::write_image(lights.join(format!("x{k}.fit")), &img, SampleFormat::F32).unwrap();
            #[cfg(unix)]
            let linked = std::os::unix::fs::symlink(lights.join(format!("x{k}.fit")), work.join(format!("a_{k:05}.fit")));
            #[cfg(windows)]
            let linked = std::os::windows::fs::symlink_file(lights.join(format!("x{k}.fit")), work.join(format!("a_{k:05}.fit")));
            if linked.is_err() {
                // Windows without the Developer Mode has no links
                std::fs::remove_dir_all(&dir).unwrap();
                return;
            }
        }
        let opts = ConvertOptions { dest_root: "a".into(), start: 2, ..Default::default() };
        link(&work, &opts).unwrap();
        for k in 1..=4 {
            let value = |p: PathBuf| astrot_io::load(p).unwrap().data()[0];
            assert_eq!(value(work.join(format!("a_{:05}.fit", k + 1))), k as f32 / 8.0);
            assert_eq!(value(lights.join(format!("x{k}.fit"))), k as f32 / 8.0);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn compressed_frames_are_converted_with_the_others() {
        let dir = std::env::temp_dir().join(format!("astrot-convert-fz-{}", std::process::id()));
        let lights = dir.join("lights");
        std::fs::create_dir_all(&lights).unwrap();
        let frame = |k: usize| {
            let data = (0..64 * 48).map(|i| ((i * 7 + k * 100) % 5000) as f32 / 65535.0).collect();
            Image::from_planar(64, 48, 1, data).unwrap()
        };
        let plan = astrot_fits::CompressPlan::default();
        for k in 0..3 {
            let path = lights.join(format!("a_{k}.fit"));
            if k == 1 {
                let packed = lights.join("a_1.fit.fz");
                astrot_fits::FitsSequenceWriter::create_compressed(&packed, &frame(k), SampleFormat::U16, &plan).unwrap().finish().unwrap();
            } else {
                astrot_fits::write_image(&path, &frame(k), SampleFormat::U16).unwrap();
            }
        }
        let opts = ConvertOptions { dest_root: "light".into(), out_dir: Some("../process".into()), ..Default::default() };
        convert(&lights, &opts).unwrap();
        for k in 0..3 {
            let got = astrot_io::load_plan(dir.join("process").join(format!("light_{:05}.fit", k + 1))).unwrap();
            let far = got.data().iter().zip(frame(k).data()).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(far < 1e-6, "frame {k}: {far}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A sequence with the name of its frames in other letter case, or with dots, keeps every frame.
    #[test]
    fn frames_survive_a_name_in_other_case_or_with_dots() {
        let dir = std::env::temp_dir().join(format!("astrot-link-case-{}", std::process::id()));
        for root in ["light", "M31.2024.x"] {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            for k in 0..4 {
                let img = Image::from_planar(4, 4, 1, vec![(k + 1) as f32 / 10.0; 16]).unwrap();
                // starts at 2: each frame takes the name of the one before
                astrot_fits::write_image(dir.join(format!("LIGHT_{:05}.FIT", k + 2)), &img, SampleFormat::F32).unwrap();
            }
            let opts = ConvertOptions { dest_root: root.into(), ..Default::default() };
            let seq = link(&dir, &opts).unwrap().seq;
            assert_eq!(seq.name, format!("{root}_"));
            let seq = crate::load_sequence(&dir, root, "fit").unwrap();
            for k in 0..4 {
                let v = seq.load_image(k).unwrap().data()[0];
                assert!((v - (k + 1) as f32 / 10.0).abs() < 1e-6, "{root} frame {k}: {v}");
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn naming_rules_follow_plan() {
        assert_eq!(naming("light"), ("light".into(), true));
        assert_eq!(naming("light_"), ("light_".into(), false));
        assert_eq!(naming("light2"), ("light2".into(), false));
        assert_eq!(naming("Ha 3.5nm"), ("Ha 3.5nm".into(), true));
        // `Path::with_file_name` rebuilds the name with the separator of the host.
        let out_light = Path::new("out").join("light").to_string_lossy().into_owned();
        assert_eq!(naming("out/light.fit"), (out_light, true));
    }
}
