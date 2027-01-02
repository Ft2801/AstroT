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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! `convert_raw_fits`: `ConversionDialog`, a list of RAW (or FITS / TIFF) files written
//! one by one as FITS, XISF or TIFF files of 16 or 32 bits, next to the input or in a folder.

use std::path::{Path, PathBuf};

use astrot_core::{Error, Result, SampleFormat};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const USAGE: &str = "convert_raw_fits file... [-outdir=dir] [-format=fits|xisf|tiff] [-bits=32] [-debayer=1]";

fn parse(args: &[String]) -> Result<Value> {
    let files: Vec<String> = words::positionals(args).into_iter().map(str::to_string).collect();
    let format = words::opt(args, "format").unwrap_or("fits").to_ascii_lowercase();
    if !matches!(format.as_str(), "fits" | "xisf" | "tiff") {
        return Err(Error::param("format", format!("{format} is not fits, xisf or tiff, aborting.")));
    }
    let bits = match words::opt(args, "bits").unwrap_or("32") {
        "16" => 16,
        "32" => 32,
        other => return Err(Error::param("bits", format!("{other} is not 16 or 32, aborting."))),
    };
    let debayer = match words::opt(args, "debayer").unwrap_or("1") {
        "1" | "true" => true,
        "0" | "false" => false,
        other => return Err(Error::param("debayer", format!("{other} is not 0 or 1, aborting."))),
    };
    let outdir = words::opt(args, "outdir").unwrap_or_default();
    Ok(json!({ "files": files.join("\n"), "outdir": outdir, "format": format, "bits": bits, "debayer": debayer }))
}

/// The files of the parameter: one per line (the dialog) or separated by spaces (the command).
fn file_list(p: &Value) -> Vec<String> {
    p.get("files")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let files = file_list(p);
    if files.is_empty() {
        return Err(words::usage_err(USAGE));
    }
    let outdir = p.get("outdir").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let format = p.get("format").and_then(Value::as_str).unwrap_or("fits");
    let bits = p.get("bits").and_then(Value::as_i64).unwrap_or(32);
    let debayer = p.get("debayer").and_then(Value::as_bool).unwrap_or(true);
    let (ext, container) = match format {
        "xisf" => ("xisf", astrot_io::FileFormat::Xisf),
        "tiff" => ("tif", astrot_io::FileFormat::Tiff),
        _ => ("fit", astrot_io::FileFormat::Fits),
    };
    let opts = astrot_io::SaveOptions {
        format: Some(container),
        sample: if bits == 16 { SampleFormat::U16 } else { SampleFormat::F32 },
        ..Default::default()
    };
    let prefs = super::debayer::DebayerPrefs::from_engine(e);
    let mut messages = Vec::new();
    let mut done = 0usize;
    let mut written = Vec::new();
    let place = |file: &String| {
        let input = e.resolve(file);
        let target_dir: PathBuf =
            if outdir.is_empty() { input.parent().map(Path::to_path_buf).unwrap_or_else(|| e.cwd.clone()) } else { e.resolve(&outdir) };
        let stem = astrot_core::paths::image_stem(&input).unwrap_or_else(|| "converted".into());
        let output = target_dir.join(format!("{stem}.{ext}"));
        (input, target_dir, output)
    };
    let jobs: Vec<(PathBuf, PathBuf, PathBuf)> = files.iter().map(place).collect();
    // Two files that become the same one are converted in their order: the last one stays.
    let outputs: std::collections::BTreeSet<_> = jobs.iter().map(|(_, _, output)| output.to_string_lossy().to_lowercase()).collect();
    // A raw file keeps about one byte for each pixel; its three planes and what the interpolation
    // and the writer hold take some forty.
    let largest = jobs.iter().filter_map(|(input, ..)| std::fs::metadata(input).ok()).map(|m| m.len()).max().unwrap_or(0);
    let workers = if outputs.len() < jobs.len() { 1 } else { astrot_seq::parallel::parallel_images((largest * 40) >> 20, jobs.len()) };
    let progress = astrot_seq::parallel::Progress::new("Conversion", jobs.len());
    let convert = |(input, target_dir, output): &(PathBuf, PathBuf, PathBuf)| -> Result<()> {
        // A mosaic goes to the calibration, which needs the samples of the sensor with their
        // offset: without it the noise of a dark or bias frame would be cut at zero.
        if astrot_core::paths::same_file(input, output) {
            return Err(Error::param("outdir", "the result would replace the original: choose another folder"));
        }
        let raw = if debayer { astrot_io::raw::RawOptions::default() } else { astrot_io::raw::RawOptions::CONVERSION };
        let mut img = astrot_io::load_with(input, raw)?;
        if debayer && img.channels() == 1 && img.meta.get_str("BAYERPAT").is_some() {
            let mut log = Vec::new();
            if let Some(rgb) = super::debayer::debayer_if_needed(&img, &prefs, true, &mut log)? {
                img = rgb;
            }
        }
        std::fs::create_dir_all(target_dir).map_err(|err| Error::io(target_dir, err))?;
        // a TIFF starts from the top row of the picture
        let flip_rows = opts.format == Some(astrot_io::FileFormat::Tiff) && !img.meta.display_top_down;
        astrot_io::save(output, &img, &astrot_io::SaveOptions { flip_rows, ..opts.clone() })
    };
    let numbered: Vec<_> = jobs.iter().enumerate().collect();
    let results = astrot_seq::parallel::map_ordered(&numbered, workers, |(k, job)| {
        let result = convert(job);
        progress.image_done(*k, &job.0.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        result
    });
    let ok: Vec<bool> = results.iter().map(Result::is_ok).collect();
    for ((input, _, output), result) in jobs.iter().zip(results) {
        match result {
            Ok(()) => {
                done += 1;
                written.push(output.to_string_lossy().into_owned());
                messages.push(format!("Converted {} -> {}", input.display(), output.display()));
            }
            Err(err) => messages.push(format!("{}: {err}", input.display())),
        }
    }
    if done == 0 {
        // Every message is an error here: the first one tells why.
        let why = messages.first().map(String::as_str).unwrap_or_default();
        return Err(Error::param("convert_raw_fits", format!("none of the {} file(s) could be converted: {why}", files.len())));
    }
    messages.push(format!("Converted {done} of {} file(s)", files.len()));
    Ok(Outcome { messages, data: Some(json!({ "converted": done, "total": files.len(), "files": written, "ok": ok })) })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "convert_raw_fits",
        aliases: &[],
        usage: USAGE,
        summary: "Convert RAW Files to FITS: a list of RAW, FITS or TIFF files written as FITS, XISF or TIFF, 16 or 32 bits",
        origins: &[Origin::Application],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use astrot_core::Image;

    #[test]
    fn a_fits_file_is_written_again_in_the_folder_asked_for_with_the_depth_asked_for() {
        let dir = std::env::temp_dir().join(format!("astrot_convfits_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let img = Image::from_planar(8, 8, 1, (0..64).map(|i| i as f32 / 64.0).collect()).unwrap();
        astrot_io::save(dir.join("a.fit"), &img, &astrot_io::SaveOptions::default()).unwrap();
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        let out = e.exec_line("convert_raw_fits a.fit -outdir=out -format=tiff -bits=16").unwrap();
        assert!(out.messages.iter().any(|m| m.starts_with("Converted 1 of 1")));
        let back = astrot_io::load(dir.join("out").join("a.tif")).unwrap();
        assert_eq!((back.width(), back.height()), (8, 8));
        // next to the original a file of the same format would take its name
        let before = std::fs::read(dir.join("a.fit")).unwrap();
        for line in ["convert_raw_fits a.fit -bits=16", "convert_raw_fits a.fit -outdir=out/.."] {
            assert!(e.exec_line(line).unwrap_err().to_string().contains("would replace the original"), "{line}");
        }
        assert_eq!(std::fs::read(dir.join("a.fit")).unwrap(), before);
        assert!(e.exec_line("convert_raw_fits").is_err());
        assert!(e.exec_line("convert_raw_fits a.fit -bits=8").is_err());
        std::fs::write(dir.join("cut.cr3"), b"\0\0\0\x18ftypcrx \0\0\0\x01crx isom").unwrap();
        let why = e.exec_line("convert_raw_fits cut.cr3").unwrap_err().to_string();
        assert!(why.contains("the camera of this file is not supported, or the file is damaged"), "{why}");
    }

    #[test]
    fn a_mosaic_keeps_the_samples_of_the_sensor_like_convert() {
        let dir = std::env::temp_dir().join(format!("astrot_convraw_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.dng"), include_bytes!("../../../astrot-io/tests/data/synthetic_rggb.dng")).unwrap();
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.exec_line("convert_raw_fits a.dng -debayer=0").unwrap();
        let written = astrot_io::load(dir.join("a.fit")).unwrap();
        let sensor = astrot_io::load_with(dir.join("a.dng"), astrot_io::raw::RawOptions::CONVERSION).unwrap();
        assert_eq!(written.channels(), 1);
        assert_eq!(written.data(), sensor.data());
        assert_eq!(written.meta.bayer_pattern(), sensor.meta.bayer_pattern());
        // the fixture holds 505 at least, over a black level of 256
        let min = written.data().iter().copied().fold(f32::MAX, f32::min);
        assert!((min - 505.0 / 65535.0).abs() < 1e-6, "{min}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
