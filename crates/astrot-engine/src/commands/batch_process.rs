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

//! `batch_process`: the same steps on every image of a folder. The steps come from a file (the
//! list the Batch Processing window writes, or a script with one command per line) or from a
//! Function Bundle; every image is loaded, processed and saved in another folder, and one that
//! fails does not stop the others.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use astrot_core::{Error, Result, SampleFormat, live, stop};
use astrot_io::FileFormat;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, params, ser};
use crate::registry::{CommandSpec, Origin, ParamKind};
use crate::{Engine, Outcome, words};

const NAME: &str = "batch_process";
const USAGE: &str = "batch_process folder {-steps=file | -bundle=name} [-out=folder] [-format=same|fit|xisf|tif|png|jpg] [-bits=16|32] [-suffix=text] [-overwrite]";
const FORMATS: [&str; 6] = ["same", "fit", "xisf", "tif", "png", "jpg"];
/// The camera files read beside the image formats.
const RAW: [&str; 14] = ["cr2", "cr3", "crw", "nef", "nrw", "arw", "dng", "orf", "rw2", "raf", "pef", "srw", "x3f", "3fr"];

/// One step: a command with its parameters, left out when it is not enabled.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Step {
    command: String,
    #[serde(default)]
    params: Value,
    #[serde(default = "yes")]
    enabled: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct Bundle {
    name: String,
    steps: Vec<Step>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BatchParams {
    folder: String,
    #[serde(default)]
    steps: String,
    #[serde(default)]
    bundle: String,
    #[serde(default)]
    out: String,
    #[serde(default)]
    format: String,
    /// 16 or 32; 0 follows `set16bits` and `set32bits`.
    #[serde(default)]
    bits: u32,
    #[serde(default)]
    suffix: String,
    #[serde(default)]
    overwrite: bool,
}

fn parse(args: &[String]) -> Result<Value> {
    for a in args.iter().filter(|a| a.starts_with('-')) {
        let key = a.trim_start_matches('-').split('=').next().unwrap_or_default();
        if !["steps", "bundle", "out", "format", "bits", "suffix", "overwrite"].contains(&key) {
            return Err(Error::param(NAME, format!("Unknown parameter {a}, aborting.")));
        }
    }
    let text = |key: &str| words::opt(args, key).unwrap_or_default().to_string();
    let folder = words::positionals(args).first().map(|s| (*s).to_string()).ok_or_else(|| words::usage_err(USAGE))?;
    let bits = match words::opt(args, "bits") {
        None => 0,
        Some("16") => 16,
        Some("32") => 32,
        Some(other) => return Err(Error::param("bits", format!("{other} is not 16 or 32, aborting."))),
    };
    let p = BatchParams {
        folder,
        steps: text("steps"),
        bundle: text("bundle"),
        out: text("out"),
        format: words::opt(args, "format").unwrap_or("same").to_ascii_lowercase(),
        bits,
        suffix: text("suffix"),
        overwrite: words::flag(args, "overwrite"),
    };
    if !FORMATS.contains(&p.format.as_str()) {
        return Err(Error::param("format", format!("{} is not one of {}, aborting.", p.format, FORMATS.join(", "))));
    }
    if p.steps.is_empty() == p.bundle.is_empty() {
        return Err(words::usage_err(USAGE));
    }
    ser(&p)
}

/// The file the Function Bundles are kept in.
pub fn bundles_file() -> PathBuf {
    astrot_core::dirs::data_home().unwrap_or_else(std::env::temp_dir).join("AstroT").join("function_bundles.json")
}

/// The images of `folder`, in the order of their names.
pub fn images_of(folder: &Path) -> Vec<PathBuf> {
    let known = |p: &Path| {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        FileFormat::from_extension(&ext).is_some() || RAW.contains(&ext.as_str()) || (ext == "fz" && split_name(p).1 == "fit")
    };
    let mut out: Vec<PathBuf> =
        std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.is_file() && known(p)).collect();
    out.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    out
}

/// The name of a file without its extension, and the extension its result takes when the format
/// stays the same: a camera file and the formats that are only read become FITS.
fn split_name(path: &Path) -> (String, &'static str) {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name = if name.to_ascii_lowercase().ends_with(".fz") { name[..name.len() - 3].to_string() } else { name };
    let (stem, ext) = name.rsplit_once('.').map_or((name.as_str(), ""), |(s, e)| (s, e));
    let ext = match FileFormat::from_extension(ext) {
        Some(f @ (FileFormat::Fits | FileFormat::Xisf | FileFormat::Tiff | FileFormat::Png | FileFormat::Jpeg)) => f.extension(),
        _ if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("fz")) && FileFormat::from_extension(ext).is_none() => "",
        _ => "fit",
    };
    (stem.to_string(), ext)
}

/// Why a step cannot run on the images of a folder, `None` when it can.
pub fn batch_refusal(e: &Engine, command: &str, values: &Value) -> Option<&'static str> {
    let Some(spec) = e.find(command) else { return Some("it is not a command") };
    if !spec.needs_image || spec.name == NAME {
        return Some("it does not work on an image");
    }
    let second = params::table(spec.name).is_some_and(|t| {
        t.params.iter().any(|p| {
            matches!(p.kind, ParamKind::View { .. })
                && values.get(p.key).is_some_and(|v| !v.is_null() && v.as_str().is_none_or(|s| !s.trim().is_empty()))
        })
    });
    second.then_some("it uses another open image")
}

fn read_steps(e: &Engine, p: &BatchParams) -> Result<Vec<Step>> {
    let path = if p.bundle.is_empty() { e.resolve(&super::io::expand_home(&p.steps)) } else { bundles_file() };
    let text = astrot_core::textfile::read(&path).map_err(|err| Error::io(&path, err))?;
    let bad = |err: serde_json::Error| Error::param("steps", format!("{}: {err}", path.display()));
    let steps = if !p.bundle.is_empty() {
        let all: Vec<Bundle> = serde_json::from_str(&text).map_err(bad)?;
        all.into_iter()
            .find(|b| b.name.eq_ignore_ascii_case(p.bundle.trim()))
            .ok_or_else(|| Error::param("bundle", format!("there is no bundle named {}", p.bundle)))?
            .steps
    } else if text.trim_start().starts_with('[') {
        serde_json::from_str(&text).map_err(bad)?
    } else {
        let mut steps = Vec::new();
        for line in crate::parse_script(&text)? {
            let Some((name, args)) = line.words.split_first() else { continue };
            let (command, params) = e.parse_words(name, args)?;
            steps.push(Step { command, params, enabled: true });
        }
        steps
    };
    let steps: Vec<Step> = steps.into_iter().filter(|s| s.enabled).collect();
    if steps.is_empty() {
        return Err(Error::param("steps", "there is no step to run"));
    }
    for s in &steps {
        if let Some(why) = batch_refusal(e, &s.command, &s.params) {
            return Err(Error::param("steps", format!("{} cannot run on a folder: {why}", s.command)));
        }
    }
    Ok(steps)
}

fn save(path: &Path, img: &astrot_core::Image, bits: SampleFormat) -> Result<()> {
    let format = path.extension().and_then(|x| x.to_str()).and_then(FileFormat::from_extension).unwrap_or(FileFormat::Fits);
    // A PNG has 8 or 16 bits.
    let sample = if format == FileFormat::Png { SampleFormat::U16 } else { bits };
    let opts = astrot_io::SaveOptions { sample, jpeg_quality: 95, ..Default::default() };
    match astrot_io::in_range(img, format) {
        Some((fixed, _)) => astrot_io::save_as_shown(path, &fixed, &opts),
        None => astrot_io::save_as_shown(path, img, &opts),
    }
}

/// A title as the part of a file name.
fn name_part(text: &str) -> String {
    text.trim().trim_start_matches('_').chars().map(|c| if c.is_alphanumeric() || "-_".contains(c) { c } else { '_' }).collect()
}

struct Batch {
    steps: Vec<Step>,
    out: PathBuf,
    ext: Option<&'static str>,
    bits: SampleFormat,
    suffix: String,
    overwrite: bool,
    /// The files written so far: two sources with one name do not write the same file.
    taken: HashSet<PathBuf>,
}

impl Batch {
    fn target(&self, file: &Path) -> PathBuf {
        let (stem, same) = split_name(file);
        let ext = self.ext.unwrap_or(same);
        let path = self.out.join(format!("{stem}{}.{ext}", self.suffix));
        if !self.taken.contains(&path) {
            return path;
        }
        let source = file.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        self.out.join(format!("{stem}_{source}{}.{ext}", self.suffix))
    }

    /// One image: the file written and those of the images its steps made beside it, or `None`
    /// when the result was there already.
    fn one(&mut self, e: &mut Engine, file: &Path) -> Result<Option<Vec<PathBuf>>> {
        let target = self.target(file);
        let same = |a: &Path, b: &Path| std::fs::canonicalize(a).ok().is_some_and(|x| Some(x) == std::fs::canonicalize(b).ok());
        if target == file || same(&target, file) {
            return Err(Error::param("out", "the result would replace the original: choose another folder or a suffix"));
        }
        if !self.overwrite && !self.taken.contains(&target) && target.exists() {
            return Ok(None);
        }
        self.taken.insert(target.clone());
        e.image = Some(astrot_io::load_plan(file)?);
        e.image_path = Some(file.to_path_buf());
        e.mask = None;
        e.selection = None;
        e.stars.clear();
        e.extra_views.clear();
        for s in &self.steps {
            if stop::requested() {
                return Err(Error::Cancelled);
            }
            e.exec_json(&s.command, &s.params).map_err(|err| match err {
                Error::Cancelled => Error::Cancelled,
                other => Error::param(s.command.clone(), other.to_string()),
            })?;
        }
        if stop::requested() {
            return Err(Error::Cancelled);
        }
        save(&target, e.image()?, self.bits)?;
        let mut written = vec![target.clone()];
        let (stem, ext) =
            (target.file_stem().unwrap_or_default().to_string_lossy(), target.extension().unwrap_or_default().to_string_lossy());
        for (title, view) in std::mem::take(&mut e.extra_views) {
            let beside = self.out.join(format!("{stem}_{}.{ext}", name_part(&title)));
            save(&beside, &view, self.bits)?;
            written.push(beside);
        }
        Ok(Some(written))
    }
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: BatchParams = de(v)?;
    // an empty name would be the working directory
    if p.folder.trim().is_empty() {
        return Err(Error::param("folder", "choose the folder of the images"));
    }
    if p.steps.trim().is_empty() && p.bundle.trim().is_empty() {
        return Err(Error::param("steps", "choose the steps to run, or a bundle"));
    }
    let folder = e.resolve(&super::io::expand_home(&p.folder));
    if !folder.is_dir() {
        return Err(Error::param("folder", format!("{} is not a folder", folder.display())));
    }
    let steps = read_steps(e, &p)?;
    let files = images_of(&folder);
    if files.is_empty() {
        return Err(Error::param("folder", format!("there are no images in {}", folder.display())));
    }
    let out = if p.out.trim().is_empty() { folder.join("processed") } else { e.resolve(&super::io::expand_home(p.out.trim())) };
    std::fs::create_dir_all(&out).map_err(|err| Error::io(&out, err))?;
    let mut batch = Batch {
        steps,
        out: out.clone(),
        ext: FORMATS.iter().copied().find(|f| *f == p.format && *f != "same"),
        bits: match p.bits {
            16 => SampleFormat::U16,
            32 => SampleFormat::F32,
            _ => e.save_format,
        },
        suffix: p.suffix.chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect(),
        overwrite: p.overwrite,
        taken: HashSet::new(),
    };
    // The engine works on the images of the folder and gives back the image it had.
    let kept = (e.image.take(), e.image_path.take(), e.mask.take(), e.selection.take(), std::mem::take(&mut e.stars));
    let (kept_views, kept_history, kept_header) =
        (std::mem::take(&mut e.extra_views), std::mem::take(&mut e.history), e.fits_header.take());
    let total = files.len();
    let (mut done, mut skipped, mut failed, mut cancelled) = (0usize, 0usize, 0usize, false);
    let mut written: Vec<PathBuf> = Vec::new();
    let mut messages = Vec::new();
    for (i, file) in files.iter().enumerate() {
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        live::progress(&format!("{} / {total}: {name}", i + 1), i as f64 / total as f64);
        match batch.one(e, file) {
            Ok(Some(files)) => {
                done += 1;
                messages.push(format!("{} / {total}: {name} saved", i + 1));
                written.extend(files);
            }
            Ok(None) => {
                skipped += 1;
                messages.push(format!("{} / {total}: {name} skipped, the result exists already", i + 1));
            }
            Err(Error::Cancelled) => {
                cancelled = true;
                break;
            }
            Err(err) => {
                failed += 1;
                messages.push(format!("{} / {total}: {name} failed: {err}", i + 1));
            }
        }
        live::flush(&mut messages);
    }
    (e.image, e.image_path, e.mask, e.selection, e.stars) = kept;
    (e.extra_views, e.history, e.fits_header) = (kept_views, kept_history, kept_header);
    if cancelled {
        return Err(Error::Cancelled);
    }
    live::progress("Batch Processing", 1.0);
    if done == 0 && skipped == 0 {
        return Err(Error::param(NAME, format!("none of the {total} images could be processed")));
    }
    messages.push(format!("Images processed: {done}, skipped: {skipped}, failed: {failed}"));
    messages.push(format!("Results in {}", out.display()));
    let written: Vec<String> = written.iter().map(|f| f.to_string_lossy().into_owned()).collect();
    Ok(Outcome { messages, data: Some(json!({ "done": done, "skipped": skipped, "failed": failed, "total": total, "files": written })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: NAME,
        aliases: &[],
        usage: USAGE,
        summary: "Run the same steps, from a file or a Function Bundle, on every image of a folder",
        origins: &[Origin::Application],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use astrot_core::Image;

    use super::*;

    fn folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_batch_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ramp(k: f32) -> Image {
        Image::from_planar(8, 6, 1, (0..48).map(|i| k + i as f32 / 100.0).collect()).unwrap()
    }

    #[test]
    fn every_image_of_the_folder_gets_the_steps_and_the_originals_stay() {
        let dir = folder("all");
        let opts = astrot_io::SaveOptions::default();
        astrot_io::save_as_shown(dir.join("a.fit"), &ramp(0.1), &opts).unwrap();
        astrot_io::save_as_shown(dir.join("b.xisf"), &ramp(0.2), &opts).unwrap();
        astrot_io::save_as_shown(dir.join("a.tif"), &ramp(0.3), &opts).unwrap();
        std::fs::write(dir.join("broken.fit"), b"SIMPLE").unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        std::fs::write(dir.join("steps.atsf"), "# negative\nneg\n").unwrap();
        let original = std::fs::read(dir.join("a.fit")).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(ramp(0.0));
        let out = e.exec_line("batch_process . -steps=steps.atsf").unwrap();
        let data = out.data.unwrap();
        assert_eq!(
            (data["done"].as_i64(), data["failed"].as_i64(), data["total"].as_i64()),
            (Some(3), Some(1), Some(4)),
            "{:?}",
            out.messages
        );
        // the image of the engine is the one it had
        assert_eq!(e.image.as_ref().unwrap().data(), ramp(0.0).data());
        assert_eq!(std::fs::read(dir.join("a.fit")).unwrap(), original);
        for (file, k) in [("a.fit", 0.1f32), ("b.xisf", 0.2), ("a.tif", 0.3)] {
            let (src, got) =
                (astrot_io::load_plan(dir.join(file)).unwrap(), astrot_io::load_plan(dir.join("processed").join(file)).unwrap());
            assert!(src.data().iter().zip(got.data()).all(|(s, g)| (1.0 - s - g).abs() < 1e-5), "{file} {k}");
        }
        // a second run leaves the results alone, unless told otherwise
        let again = e.exec_line("batch_process . -steps=steps.atsf").unwrap().data.unwrap();
        assert_eq!((again["done"].as_i64(), again["skipped"].as_i64()), (Some(0), Some(3)));
        let over = e.exec_line("batch_process . -steps=steps.atsf -overwrite").unwrap().data.unwrap();
        assert_eq!(over["done"].as_i64(), Some(3));
        // one format for all: the two images named `a` keep a file each
        let png = e.exec_line("batch_process . -steps=steps.atsf -format=png -suffix=_neg -out=pictures").unwrap().data.unwrap();
        assert_eq!(png["done"].as_i64(), Some(3));
        assert_eq!(images_of(&dir.join("pictures")).len(), 3);
        // never over the originals
        let same = e.exec_line("batch_process . -steps=steps.atsf -out=. -overwrite");
        assert!(same.is_err());
        assert_eq!(std::fs::read(dir.join("a.fit")).unwrap(), original);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_step_that_cannot_be_repeated_is_named_before_the_start() {
        let dir = folder("refused");
        astrot_io::save(dir.join("a.fit"), &ramp(0.1), &astrot_io::SaveOptions::default()).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        std::fs::write(dir.join("s.json"), r#"[{"command":"load","params":{"path":"a"}}]"#).unwrap();
        let err = e.exec_line("batch_process . -steps=s.json").unwrap_err().to_string();
        assert!(err.contains("load cannot run on a folder"), "{err}");
        std::fs::write(dir.join("s.json"), r#"[{"command":"neg","enabled":false}]"#).unwrap();
        assert!(e.exec_line("batch_process . -steps=s.json").is_err());
        assert!(e.exec_line("batch_process .").is_err());
        assert!(e.exec_line("batch_process . -steps=s.json -format=gif").is_err());
        assert!(!dir.join("processed").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
