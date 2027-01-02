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
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::path_parse::{Mode, path_parse};
use astrot_core::{Error, Result, SampleFormat};
use astrot_io::{FileFormat, SaveOptions, XisfCodec, XisfOptions};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, no_args, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Serialize, Deserialize)]
struct PathParam {
    path: String,
}

/// The engine `process_load`: every word after the command is joined with a space
/// (`load my image` opens "my image").
fn parse_load(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err("load filename[.ext]"));
    }
    ser(&PathParam { path: args.join(" ") })
}

/// First word is the file name; the engine ignores the other words (`savepng`, `savebmp`).
fn parse_first(args: &[String]) -> Result<Value> {
    match args.first() {
        Some(p) => ser(&PathParam { path: p.clone() }),
        None => Err(Error::param("arguments", "missing file name")),
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct SaveParams {
    path: String,
    /// `-chksum`: write the CHECKSUM and DATASUM keywords.
    #[serde(default)]
    chksum: bool,
}

/// The engine `process_save`: `save filename [-chksum]`, other words are ignored.
fn parse_save(args: &[String]) -> Result<Value> {
    let (p, rest) = args.split_first().ok_or_else(|| words::usage_err("save filename [-chksum]"))?;
    ser(&SaveParams { path: p.clone(), chksum: rest.iter().any(|w| w == "-chksum") })
}

#[derive(Debug, Serialize, Deserialize)]
struct TifParams {
    path: String,
    #[serde(default)]
    astro: bool,
    #[serde(default)]
    deflate: bool,
}

/// The engine `process_savetif`: `savetif filename [-astro] [-deflate]`; any other word aborts.
fn parse_savetif(args: &[String]) -> Result<Value> {
    let (p, rest) = args.split_first().ok_or_else(|| words::usage_err("savetif filename [-astro] [-deflate]"))?;
    let mut t = TifParams { path: p.clone(), astro: false, deflate: false };
    for w in rest {
        match w.as_str() {
            "-astro" => t.astro = true,
            "-deflate" => t.deflate = true,
            _ => return Err(Error::param(w, format!("Unknown parameter {w}, aborting."))),
        }
    }
    ser(&t)
}

/// The engine `expand_home_in_filename`: `~` alone or a leading `~/` is the home directory.
pub(crate) fn expand_home(name: &str) -> String {
    let home = || astrot_core::dirs::home().map(|h| h.display().to_string()).unwrap_or_default();
    if name == "~" {
        astrot_core::paths::native_text(&format!("{}/", home()))
    } else if let Some(rest) = name.strip_prefix("~/") {
        astrot_core::paths::native_text(&format!("{}/{rest}", home()))
    } else {
        name.to_string()
    }
}

/// The engine `set_right_extension` in full, with `compressed` = `com.pref.comp.fits_enabled`.
pub fn plan_fits_name_compressible(name: &str, ext: &str, compressed: bool) -> String {
    const FIT_EXT: [&str; 3] = [".fit", ".fits", ".fts"];
    let has_fz = name.ends_with(".fz");
    let stem = if has_fz { &name[..name.len() - 3] } else { name };
    let fits_like = FIT_EXT.iter().any(|x| stem.ends_with(x));
    if fits_like {
        if compressed { format!("{stem}.fz") } else { stem.to_string() }
    } else if compressed {
        format!("{name}.{ext}.fz")
    } else {
        format!("{name}.{ext}")
    }
}

/// The engine tries the configured extension, then the other FITS spellings.
pub(crate) fn find_input(e: &Engine, name: &str) -> Result<std::path::PathBuf> {
    // an empty file field of a window names no file (not the working directory)
    if name.trim().is_empty() {
        return Err(Error::param("file", "No file selected."));
    }
    let p = e.resolve(name);
    if p.is_file() {
        return Ok(p);
    }
    let known =
        [e.fits_ext.as_str(), "fit", "fits", "fts", "xisf", "tif", "tiff", "png", "jpg", "jpeg", "webp", "bmp", "jxl", "ppm", "pgm", "pnm"];
    for ext in known {
        let cand = e.resolve(&format!("{name}.{ext}"));
        if cand.is_file() {
            return Ok(cand);
        }
    }
    // Compressed spellings: `x.fit.fz`, `x.fits.fz`, `x.fts.fz`, also of a name with its extension.
    for ext in [&format!(".{}", e.fits_ext), ".fit", ".fits", ".fts", ""] {
        let cand = e.resolve(&format!("{name}{ext}.fz"));
        if cand.is_file() {
            return Ok(cand);
        }
    }
    // Extensions in capitals (`M42.FIT`), which Linux tells from the others.
    if let Some(found) = in_capitals(&p, &known) {
        return Ok(found);
    }
    // Camera RAW as a last resort.
    if let Some(found) = in_capitals(&p, astrot_io::raw::RAW_EXTENSIONS) {
        return Ok(found);
    }
    Err(Error::io(p, std::io::Error::new(std::io::ErrorKind::NotFound, "no such image file")))
}

/// The file `path` followed by one of `known`, whatever the case of the extension; the first of
/// `known` wins.
fn in_capitals(path: &std::path::Path, known: &[&str]) -> Option<std::path::PathBuf> {
    let stem = path.file_name()?.to_str()?;
    let mut hits: Vec<(usize, std::path::PathBuf)> = std::fs::read_dir(path.parent()?)
        .ok()?
        .flatten()
        .filter_map(|f| {
            let name = f.file_name();
            let ext = name.to_str()?.strip_prefix(stem)?.strip_prefix('.')?;
            Some((known.iter().position(|k| k.eq_ignore_ascii_case(ext))?, f.path()))
        })
        .filter(|(_, p)| p.is_file())
        .collect();
    hits.sort();
    hits.into_iter().next().map(|(_, p)| p)
}

fn exec_load(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: PathParam = de(p)?;
    let path = find_input(e, &expand_home(&pp.path))?;
    let img = astrot_io::load_plan(&path)?;
    let bits = if super::plan_ushort(&img) { 16 } else { 32 };
    let fits =
        path.extension().and_then(|x| x.to_str()).is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "fit" | "fits" | "fts" | "fz"));
    let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let msg = if astrot_core::live::active() && !fits {
        format!("Reading image: file {file}, {} layer(s), {}x{} pixels", img.channels(), img.width(), img.height())
    } else if astrot_core::live::active() {
        format!("Reading FITS: file {file}, {} layer(s), {}x{} pixels, {bits} bits", img.channels(), img.width(), img.height())
    } else {
        format!("Reading image: file {}, {} layer(s), {}x{} pixels", path.display(), img.channels(), img.width(), img.height())
    };
    e.image = Some(img);
    e.fits_header = fits_header_text(&path);
    e.image_path = Some(path);
    e.history.clear();
    // A new frame has its own stars: the engine clears `com.stars` when an image is opened.
    e.stars.clear();
    Ok(Outcome::msg(msg))
}

/// The engine `copy_header`: the records of the image HDU of a FITS file (cfitsio strips the
/// trailing blanks of each), one per line, then `END`. Not a FITS file: no header.
pub(crate) fn fits_header_text(path: &std::path::Path) -> Option<String> {
    let name = path.to_string_lossy().to_ascii_lowercase();
    if !["fit", "fits", "fts"].iter().any(|x| name.ends_with(&format!(".{x}"))) {
        return None;
    }
    let records = astrot_fits::image_header_records(path).ok()?;
    let mut text = String::new();
    for r in &records {
        text.push_str(r.trim_end());
        text.push('\n');
    }
    text.push_str("END");
    Some(text)
}

/// The engine `update_fits_header`: the header the image would be written with, as text.
pub(crate) fn fits_header_of_image(img: &astrot_core::Image, format: SampleFormat) -> Option<String> {
    let bytes = astrot_fits::write_image_bytes(img, format).ok()?;
    let mut text = String::new();
    for card in bytes.as_chunks::<80>().0 {
        let s: String = card.iter().map(|&b| b as char).collect();
        if s.starts_with("END") && s[3..].trim().is_empty() {
            text.push_str("END");
            return Some(text);
        }
        text.push_str(s.trim_end());
        text.push('\n');
    }
    None
}

pub(crate) fn with_ext(e: &Engine, name: &str, ext: &str) -> std::path::PathBuf {
    // only the extension of an image format counts: `M42.Ha` and `M42 1.5h` have none
    let known = std::path::Path::new(name).extension().and_then(|x| x.to_str()).and_then(FileFormat::from_extension);
    if known.is_some() { e.resolve(name) } else { e.resolve(&format!("{name}.{ext}")) }
}

/// `path` as a file of `format`: a name that ends with the extension of another one gets `ext` after
/// it, so that no file says it is what it is not.
pub(crate) fn as_format(path: std::path::PathBuf, format: FileFormat, ext: &str) -> std::path::PathBuf {
    let own = path
        .extension()
        .and_then(|x| x.to_str())
        .is_some_and(|x| FileFormat::from_extension(x) == Some(format) || format == FileFormat::Fits && x.eq_ignore_ascii_case("fz"));
    if own {
        return path;
    }
    let mut path = path;
    path.as_mut_os_string().push(format!(".{ext}"));
    path
}

/// The name of a `save*` command, with the keywords of the header it holds (`$OBJECT:%s$`).
fn name_of(e: &Engine, command: &'static str, name: &str) -> Result<String> {
    let parsed = path_parse(Some(&e.image()?.meta), e.sequence.as_deref(), &e.prefs, name, Mode::WriteNofail, &e.cwd);
    if parsed.status as i32 > 0 {
        let why = parsed.messages.first().cloned().unwrap_or_else(|| "parse error".to_string());
        return Err(Error::param(command, why));
    }
    Ok(parsed.out.unwrap_or_else(|| name.to_string()))
}

/// The image of a `save*` command as the file takes it ([`astrot_io::in_range`]), with the line
/// that says how many samples had to change.
fn ready_to_save<'a>(
    img: &'a astrot_core::Image,
    path: &std::path::Path,
    opts: &SaveOptions,
) -> (std::borrow::Cow<'a, astrot_core::Image>, Option<String>) {
    let format = opts.format.or_else(|| path.extension().and_then(|e| e.to_str()).and_then(FileFormat::from_extension));
    match format.and_then(|f| astrot_io::in_range(img, f)) {
        Some((fixed, n)) => {
            let note = format!("{n} samples out of the range 0 to 1 were limited in the file");
            (std::borrow::Cow::Owned(fixed), Some(note))
        }
        None => (std::borrow::Cow::Borrowed(img), None),
    }
}

fn save_as(e: &Engine, name: &str, ext: &str, opts: SaveOptions) -> Result<Outcome> {
    let img = e.image()?;
    let format = opts.format.or_else(|| FileFormat::from_extension(ext));
    let path = match format {
        Some(format) => as_format(e.resolve(name), format, ext),
        None => with_ext(e, name, ext),
    };
    let (img, note) = ready_to_save(img, &path, &opts);
    astrot_io::save(&path, &img, &opts)?;
    let messages = std::iter::once(format!("Saving image: {}", path.display())).chain(note).collect();
    Ok(Outcome { messages, data: Some(json!({ "file": path.to_string_lossy() })) })
}

/// Write to exactly `name` (relative to the working directory).
fn save_exact(e: &Engine, name: &str, opts: SaveOptions) -> Result<Outcome> {
    let img = e.image()?;
    let path = e.resolve(&expand_home(name));
    let (img, note) = ready_to_save(img, &path, &opts);
    astrot_io::save(&path, &img, &opts)?;
    let messages = std::iter::once(format!("Saving image: {}", path.display())).chain(note).collect();
    Ok(Outcome { messages, data: Some(json!({ "file": path.to_string_lossy() })) })
}

/// FITS tile-compression plan from the `setcompress` preferences
/// (`compression.enabled`, `compression.method`, `compression.quantization`).
/// `None` = plain write. Methods: 0 RICE_1, 1 GZIP_1, 2 GZIP_2, 3 HCOMPRESS_1
/// (the lossless H-transform of the `hcompress` crate, `SCALE = 0`).
pub(crate) fn fits_compress_plan(e: &Engine) -> Result<Option<astrot_io::CompressPlan>> {
    let enabled = e.prefs.get("compression.enabled").is_some_and(|v| v == "true");
    if !enabled {
        return Ok(None);
    }
    let method = e.prefs.get("compression.method").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let q = e.prefs.get("compression.quantization").and_then(|v| v.parse::<f64>().ok()).unwrap_or(16.0);
    let ctype = match method {
        0 => astrot_io::CompressPlan::default().ctype,
        1 => astrot_io::CompressType::GZip1,
        2 => astrot_io::CompressType::GZip2,
        3 => astrot_io::CompressType::HCompress,
        other => {
            return Err(Error::param(
                "compression.method",
                format!("Unknown FITS compression method {other}; choose rice, gzip1, gzip2 or hcompress"),
            ));
        }
    };
    // The engine's `fits_compress` always quantizes with SUBTRACTIVE_DITHER_2.
    Ok(Some(astrot_io::CompressPlan { ctype, qlevel: q, tile: None, dither: astrot_io::DitherMethod::Subtractive2 }))
}

/// `save`: always FITS, named by [`fits_name`]. The sample format follows the type
/// the engine holds in memory: float FITS stay float, integer FITS follow `set16bits`/`set32bits`
/// (the engine converts them on load), TIFF and PNG integer data stay 16-bit. Images read from a
/// top-down raster are written bottom-up with `ROWORDER = 'TOP-DOWN'`, as the engine does.
fn exec_save(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mut out = save_fits(e, p)?;
    // savefits: the header of the image becomes the one written.
    if let Some(file) = out.data.as_ref().and_then(|d| d.get("file")).and_then(Value::as_str).map(std::path::PathBuf::from) {
        e.fits_header = fits_header_text(&file);
    }
    // savefits on the live log: the name as it was written.
    if astrot_core::live::active()
        && let Ok(sp) = de::<SaveParams>(p)
        && let Ok(img) = e.image()
    {
        let parsed = path_parse(Some(&img.meta), e.sequence.as_deref(), &e.prefs, &sp.path, Mode::WriteNofail, &e.cwd);
        let raw = parsed.out.unwrap_or(sp.path);
        let name = plan_fits_name_compressible(&raw, &e.fits_ext, false);
        let bits = match plan_memory_format(img, e.save_format) {
            SampleFormat::U8 => 8,
            SampleFormat::U16 | SampleFormat::I16 => 16,
            _ => 32,
        };
        let note = (out.messages.len() > 1).then(|| out.messages.remove(1));
        out.messages =
            vec![format!("Saving FITS: file {name}, {} layer(s), {}x{} pixels, {bits} bits", img.channels(), img.width(), img.height())];
        out.messages.extend(note);
    }
    Ok(out)
}

fn save_fits(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let sp: SaveParams = de(p)?;
    // process_save: the name may hold keywords of the header (`$OBJECT:%s$`).
    let parsed = path_parse(Some(&e.image()?.meta), e.sequence.as_deref(), &e.prefs, &sp.path, Mode::WriteNofail, &e.cwd);
    let Some(raw) = parsed.out else {
        return Err(Error::param("save", format!("Could not parse the file name {}", sp.path)));
    };
    let name = plan_fits_name_compressible(&raw, &e.fits_ext, fits_compress_plan(e)?.is_some());
    let img = e.image()?;
    let sample = plan_memory_format(img, e.save_format);
    if img.meta.display_top_down {
        let mut out = img.clone();
        out.meta.set("ROWORDER", astrot_core::CardValue::Str("TOP-DOWN".into()), "Order of the rows in image array");
        let path = e.resolve(&expand_home(&name));
        let opts = SaveOptions {
            format: Some(FileFormat::Fits),
            sample,
            fits_checksum: sp.chksum,
            flip_rows: true,
            fits_compress: fits_compress_plan(e)?,
            ..Default::default()
        };
        let (out, note) = ready_to_save(&out, &path, &opts);
        astrot_io::save(&path, &out, &opts)?;
        return Ok(Outcome {
            messages: std::iter::once(format!("Saving image: {}", path.display())).chain(note).collect(),
            data: Some(json!({ "file": path.to_string_lossy() })),
        });
    }
    save_exact(
        e,
        &name,
        SaveOptions {
            format: Some(FileFormat::Fits),
            sample,
            fits_checksum: sp.chksum,
            fits_compress: fits_compress_plan(e)?,
            ..Default::default()
        },
    )
}

/// Sample format of the data the engine would hold for this image: `load` keeps 8 and 16-bit
/// integers (FITS, TIFF, PNG) whatever `set16bits`/`set32bits` say, 32-bit integers and
/// floats are float; images without a source file follow the configured depth.
pub(crate) fn plan_memory_format(img: &astrot_core::Image, configured: SampleFormat) -> SampleFormat {
    if img.meta.plan_float {
        return SampleFormat::F32;
    }
    match img.meta.source_format {
        Some(SampleFormat::U8) => SampleFormat::U8,
        Some(SampleFormat::U16 | SampleFormat::I16) => SampleFormat::U16,
        // 16-bit floats are kept as f32 samples in memory, like 32/64-bit floats.
        Some(SampleFormat::F32 | SampleFormat::F64 | SampleFormat::F16 | SampleFormat::U32 | SampleFormat::I32) => SampleFormat::F32,
        None => configured,
    }
}

/// `savetif`, `savetif8`, `savetif32`: the engine always appends `.tif` (`i.tif` -> `i.tif.tif`).
fn save_tif(e: &mut Engine, p: &Value, sample: SampleFormat) -> Result<Outcome> {
    let tp: TifParams = de(p)?;
    let description = if tp.astro { Some(astro_tiff_header(e.image()?)?) } else { None };
    let flip_rows = !e.image()?.meta.display_top_down;
    let opts = SaveOptions {
        format: Some(FileFormat::Tiff),
        sample,
        tiff_deflate: tp.deflate,
        tiff_description: description,
        flip_rows,
        ..Default::default()
    };
    save_exact(e, &format!("{}.tif", name_of(e, "savetif", &tp.path)?), opts)
}

/// AstroTIFF (`-astro`): the FITS header of the image, one 80 character card per line,
/// stored in the TIFF ImageDescription tag (the engine `AstroTiff_build_header`).
fn astro_tiff_header(img: &astrot_core::Image) -> Result<String> {
    let bytes = astrot_fits::write_image_bytes(img, SampleFormat::U16)?;
    let mut lines = Vec::new();
    for r in bytes.chunks(80) {
        let line = String::from_utf8_lossy(r).into_owned();
        if line.trim_end() == "END" {
            break;
        }
        lines.push(line);
    }
    Ok(lines.join("\n"))
}

fn exec_savetif(e: &mut Engine, p: &Value) -> Result<Outcome> {
    save_tif(e, p, SampleFormat::U16)
}
fn exec_savetif8(e: &mut Engine, p: &Value) -> Result<Outcome> {
    save_tif(e, p, SampleFormat::U8)
}
fn exec_savetif32(e: &mut Engine, p: &Value) -> Result<Outcome> {
    save_tif(e, p, SampleFormat::F32)
}

/// `savepng`: the engine always appends `.png`; 16-bit unless the source was 8-bit.
fn exec_savepng(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: PathParam = de(p)?;
    let sample = if e.image()?.meta.source_format == Some(SampleFormat::U8) { SampleFormat::U8 } else { SampleFormat::U16 };
    let flip_rows = !e.image()?.meta.display_top_down;
    let name = name_of(e, "savepng", &pp.path)?;
    save_exact(e, &format!("{name}.png"), SaveOptions { format: Some(FileFormat::Png), sample, flip_rows, ..Default::default() })
}

/// `savepnm`: 16-bit NetPBM (`.pgm` mono, `.ppm` colour), written from the top row of
/// the engine's display.
fn exec_savepnm(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: PathParam = de(p)?;
    let img = e.image()?;
    let path = e.resolve(&astrot_io::export::netpbm_name(&name_of(e, "savepnm", &pp.path)?, img.channels()));
    let bytes = astrot_io::export::netpbm_bytes(img, !img.meta.display_top_down)?;
    astrot_io::export::write_bytes(&path, &bytes)?;
    Ok(Outcome::msg(format!(
        "Saving NetPBM: file {}, {} layer(s), {}x{} pixels",
        path.display(),
        img.channels(),
        img.width(),
        img.height()
    )))
}

/// `savebmp`: 24-bit BMP, the engine always appends `.bmp`.
fn exec_savebmp(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: PathParam = de(p)?;
    let img = e.image()?;
    let path = e.resolve(&format!("{}.bmp", name_of(e, "savebmp", &pp.path)?));
    let bytes = astrot_io::export::bmp_bytes(img, img.meta.display_top_down)?;
    astrot_io::export::write_bytes(&path, &bytes)?;
    Ok(Outcome::msg(format!("Saving BMP: file {}, {} layer(s), {}x{} pixels", path.display(), img.channels(), img.width(), img.height())))
}

#[derive(Debug, Serialize, Deserialize)]
struct JpgParams {
    path: String,
    quality: u8,
}

fn parse_savejpg(args: &[String]) -> Result<Value> {
    if args.is_empty() || args.len() > 2 {
        return Err(words::usage_err("savejpg filename [quality]"));
    }
    let path = args[0].clone();
    let quality = if args.len() == 2 {
        let qstr = &args[1];
        let q: u8 = qstr.parse().map_err(|_| Error::param("savejpg", format!("Invalid argument {qstr}, aborting.")))?;
        if !(10..=100).contains(&q) {
            return Err(Error::param("savejpg", format!("Invalid argument {qstr}, aborting.")));
        }
        q
    } else {
        100
    };
    ser(&JpgParams { path, quality })
}

fn exec_savejpg(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: JpgParams = de(p)?;
    let img = e.image()?.clone();
    // The engine `process_savejpg`: `filename = g_strdup_printf("%s.jpg", word[1]);` then
    // `savename = update_header_and_parse(&gfit, filename, PATHPARSE_MODE_WRITE_NOFAIL, TRUE, &status);`
    let raw = format!("{}.jpg", pp.path);
    let parsed = path_parse(Some(&img.meta), e.sequence.as_deref(), &e.prefs, &raw, Mode::WriteNofail, &e.cwd);
    if parsed.status as i32 > 0 {
        // The engine would have returned CMD_GENERIC_ERROR if status >0; we surface first message
        let msg = parsed.messages.first().cloned().unwrap_or_else(|| "parse error".to_string());
        return Err(Error::param("savejpg", msg));
    }
    let savename = parsed.out.unwrap_or(raw);
    // ensure messages from path_parse are emitted (warnings)
    for _m in &parsed.messages {
        // The engine logs via display_path_parse_error; we prepend to outcome messages
        // but keep count; outcome will contain them
    }
    let path = e.resolve(&savename);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let bytes = astrot_io::export::jpeg_bytes(&img, pp.quality, !img.meta.display_top_down)?;
    astrot_io::export::write_bytes(&path, &bytes)?;
    let mut msgs = parsed.messages.clone();
    msgs.push(format!(
        "Saving JPG: file {}, quality={}%, {} layer(s), {}x{} pixels",
        path.display(),
        pp.quality,
        img.channels(),
        img.width(),
        img.height()
    ));
    Ok(Outcome { messages: msgs, data: Some(json!({ "path": path.display().to_string(), "quality": pp.quality })) })
}

#[derive(Debug, Serialize, Deserialize)]
struct JxlParams {
    path: String,
    quality: f64,
    effort: u8,
    force_8bit: bool,
}

fn parse_savejxl(args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err(words::usage_err("savejxl filename [-quality=value] [-effort=value] [-8bit]"));
    }
    let path = args[0].clone();
    let mut quality = 94.0;
    let mut effort: u8 = 7;
    let mut force_8bit = false;
    for arg in &args[1..] {
        if arg == "-8bit" {
            force_8bit = true;
        } else if let Some(v) = arg.strip_prefix("-quality=") {
            let q: f64 = v.parse().map_err(|_| Error::param("savejxl", "Error: quality must be >= 0.0 and <= 100.0."))?;
            if !(0.0..=100.0).contains(&q) {
                return Err(Error::param("savejxl", "Error: quality must be >= 0.0 and <= 100.0."));
            }
            quality = q;
        } else if let Some(v) = arg.strip_prefix("-effort=") {
            let e: u8 = v.parse().map_err(|_| Error::param("savejxl", "Error: effort must be an integer between 1 and 9."))?;
            if !(1..=9).contains(&e) {
                return Err(Error::param("savejxl", "Error: effort must be an integer between 1 and 9."));
            }
            effort = e;
        } else {
            return Err(Error::param("savejxl", format!("Unknown parameter {arg}, aborting.")));
        }
    }
    ser(&JxlParams { path, quality, effort, force_8bit })
}

fn exec_savejxl(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: JxlParams = de(p)?;
    if !(0.0..=100.0).contains(&pp.quality) {
        return Err(Error::param("savejxl", "Error: quality must be >= 0.0 and <= 100.0."));
    }
    if !(1..=9).contains(&pp.effort) {
        return Err(Error::param("savejxl", "Error: effort must be an integer between 1 and 9."));
    }
    let img = e.image()?.clone();
    let path = e.resolve(&format!("{}.jxl", name_of(e, "savejxl", &pp.path)?));
    if let Some(parent) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
    }
    let bytes =
        astrot_io::export::jxl_bytes(&super::icc::in_srgb(&img), pp.quality, pp.effort, false, pp.force_8bit, !img.meta.display_top_down)?;
    astrot_io::export::write_bytes(&path, &bytes)?;
    let size = bytes.len();
    drop(bytes);
    Ok(Outcome {
        messages: vec![format!(
            "Saving image: {} (JPEG XL, {} bits, quality {}, effort {}, {} bytes, {}x{})",
            path.display(),
            if pp.force_8bit { 8 } else { 16 },
            pp.quality,
            pp.effort,
            size,
            img.width(),
            img.height()
        )],
        data: Some(json!({ "path": path.display().to_string(), "quality": pp.quality, "effort": pp.effort, "bytes": size })),
    })
}

#[derive(Debug, Serialize, Deserialize)]
struct XisfParams {
    path: String,
    #[serde(default)]
    codec: String,
    #[serde(default)]
    shuffle: bool,
    #[serde(default = "default_xisf_format")]
    format: String,
}
fn default_xisf_format() -> String {
    "32f".into()
}

fn parse_savexisf(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [path] = pos.as_slice() else {
        return Err(words::usage_err("savexisf filename [-codec=zlib|lz4] [-shuffle] [-format=8|16|32|32f|64f]"));
    };
    ser(&XisfParams {
        path: (*path).to_string(),
        codec: words::opt(args, "codec").unwrap_or("none").to_ascii_lowercase(),
        shuffle: words::flag(args, "shuffle"),
        format: words::opt(args, "format").unwrap_or("32f").to_string(),
    })
}

fn exec_savexisf(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let xp: XisfParams = de(p)?;
    let codec = match xp.codec.as_str() {
        "" | "none" => XisfCodec::None,
        "zlib" => XisfCodec::Zlib,
        "lz4" => XisfCodec::Lz4,
        other => return Err(Error::param("codec", format!("unknown codec `{other}`"))),
    };
    let sample = SampleFormat::parse(&xp.format).ok_or_else(|| Error::param("format", "unknown sample format"))?;
    let name = name_of(e, "savexisf", &xp.path)?;
    save_as(
        e,
        &name,
        "xisf",
        SaveOptions { format: Some(FileFormat::Xisf), sample, xisf: XisfOptions { codec, shuffle: xp.shuffle }, ..Default::default() },
    )
}

fn exec_close(e: &mut Engine, _: &Value) -> Result<Outcome> {
    e.image = None;
    e.history.clear();
    Ok(Outcome::default())
}

fn parse_dir(args: &[String]) -> Result<Value> {
    match args {
        [d] => Ok(json!({ "dir": d })),
        _ => Err(Error::param("arguments", "usage: cd directory")),
    }
}

fn exec_cd(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let dir = p.get("dir").and_then(Value::as_str).ok_or_else(|| Error::param("dir", "missing"))?;
    let d = e.resolve(dir);
    if !d.is_dir() {
        return Err(Error::io(&d, std::io::Error::new(std::io::ErrorKind::NotFound, "not a directory")));
    }
    // `change_dir`: the new directory as the system resolves it (`g_get_current_dir`).
    e.cwd = resolved_dir(d);
    Ok(Outcome::msg(format!("Setting CWD (Current working directory) to '{}'", e.cwd.display())))
}

/// The absolute form of `d` without `.` and `..`, a plain drive path on Windows (without the
/// `\\?\` prefix of the extended form); `d` itself when it cannot be resolved.
fn resolved_dir(d: std::path::PathBuf) -> std::path::PathBuf {
    match std::fs::canonicalize(&d) {
        Ok(c) => {
            let text = c.to_string_lossy();
            match text.strip_prefix(r"\\?\") {
                Some(rest) if rest.as_bytes().get(1) == Some(&b':') => std::path::PathBuf::from(rest),
                _ => c,
            }
        }
        Err(_) => d,
    }
}

/// The engine `process_ls` (`dir` and `ls` are the same command): `scandir` ordered by `alphasort`,
/// the hidden entries skipped, a line for every link and every directory, then one for each file
/// whose extension the engine reads (films and SER as sequences, the others as images) or that starts
/// with `seq`, and the end-of-list banner. A file without an extension is not listed at all.
fn parse_ls(args: &[String]) -> Result<Value> {
    if args.len() > 1 {
        return Err(words::usage_err("ls [directory]"));
    }
    Ok(json!({ "path": args.first().cloned() }))
}

/// The engine `get_filename_ext` (`src/core/utils.c`): the text after the last dot of the name, the
/// one before `.fz` for a compressed FITS, and nothing when there is no dot or when the only dot
/// is the first character (names starting with a dot never reach here).
fn plan_filename_ext(name: &str) -> Option<&str> {
    if let Some(stem) = name.strip_suffix(".fz")
        && let Some(i) = stem.rfind('.')
    {
        return Some(&name[i + 1..]);
    }
    match name.rfind('.') {
        Some(0) | None => None,
        Some(i) => Some(&name[i + 1..]),
    }
}

/// The engine `check_for_film_extensions` and `TYPESER`: what `ls` calls a sequence.
const FILM_EXTENSIONS: &[&str] = &["avi", "mpg", "mpeg", "mov", "mp4", "webm", "ser"];
/// The engine `get_type_for_extension` (`src/io/conversion.c`) for the AppImage: the image formats.
const IMAGE_EXTENSIONS: &[&str] = &[
    "bmp", "jpg", "jpeg", "jxl", "heic", "heif", "avif", "tif", "tiff", "png", "pnm", "ppm", "pgm", "pic", "fit", "fits", "fts", "fit.fz",
    "fits.fz", "fts.fz", "xisf", "dng", "mos", "cr2", "crw", "cr3", "bay", "erf", "raf", "3fr", "kdc", "dcr", "mef", "mrw", "nef", "nrw",
    "orf", "raw", "rw2", "pef", "ptx", "x3f", "srw", "arw",
];

fn exec_ls(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let path = match p.get("path").and_then(Value::as_str) {
        Some(a) => e.resolve(a),
        None => e.cwd.clone(),
    };
    let Ok(rd) = std::fs::read_dir(&path) else {
        return Err(Error::param("path", "Cannot open the directory."));
    };
    // `alphasort` is `strcoll`, a byte comparison in the C locale of the reference binary.
    let mut names: Vec<String> = rd.filter_map(|r| r.ok()).map(|r| r.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    let mut out = Vec::new();
    for name in names {
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(path.join(&name)) else { break };
        if meta.is_symlink() {
            out.push(format!("Link: {name}"));
            continue;
        }
        if meta.is_dir() {
            out.push(format!("Directory: {name}"));
            continue;
        }
        let Some(ext) = plan_filename_ext(&name) else { continue };
        let kind = if FILM_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
            "Sequence"
        } else if IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
            "Image"
        } else if ext.starts_with("seq") {
            // The engine compares the first three characters without folding the case.
            "Sequence"
        } else {
            continue;
        };
        out.push(format!("{kind}: {name}"));
    }
    out.push("********* END OF THE LIST *********".to_string());
    Ok(Outcome { messages: out, data: None })
}

fn parse_setext(args: &[String]) -> Result<Value> {
    match args {
        [x] if ["fit", "fits", "fts"].contains(&x.to_ascii_lowercase().as_str()) => Ok(json!({ "ext": x.to_ascii_lowercase() })),
        _ => Err(Error::param("extension", "usage: setext { fit | fits | fts }")),
    }
}

fn exec_setext(e: &mut Engine, p: &Value) -> Result<Outcome> {
    e.fits_ext = p.get("ext").and_then(Value::as_str).unwrap_or("fit").to_string();
    e.save_preferences();
    Ok(Outcome::default())
}

fn exec_set16(e: &mut Engine, _: &Value) -> Result<Outcome> {
    e.save_format = SampleFormat::U16;
    e.save_preferences();
    Ok(Outcome::msg("16-bit per channel in processed images mode is active"))
}
fn exec_set32(e: &mut Engine, _: &Value) -> Result<Outcome> {
    e.save_format = SampleFormat::F32;
    e.save_preferences();
    Ok(Outcome::msg("32-bit per channel in processed images mode is active"))
}

fn parse_requires(args: &[String]) -> Result<Value> {
    match args {
        [v] => Ok(json!({ "version": v })),
        [v, max] => Ok(json!({ "version": v, "max_version": max })),
        _ => Err(Error::param("version", "usage: requires min_version [max_version]")),
    }
}

/// The script language version the engine runs: the scripts written for it name it in `requires`.
pub(crate) const SCRIPT_VERSION: &str = "1.5.0";

/// A version `x.y.z[-type#]` as `get_version_number_from_string` reads it: the text from its
/// first digit, split on `.` and `-`; the fourth field is a patch number, or a beta / RC number
/// when it starts with `beta` / `rc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ScriptVersion {
    major: u64,
    minor: u64,
    micro: u64,
    patch: u64,
    rc: bool,
    beta: bool,
}

fn leading_number(s: &str) -> u64 {
    let digits: String = s.trim_start().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(0)
}

pub(crate) fn script_version(input: &str) -> ScriptVersion {
    let mut v = ScriptVersion::default();
    let Some(start) = input.find(|c: char| c.is_ascii_digit()) else { return v };
    let fields: Vec<&str> = input[start..].split(['.', '-']).collect();
    v.major = leading_number(fields[0]);
    let Some(minor) = fields.get(1) else { return v };
    v.minor = leading_number(minor);
    let Some(micro) = fields.get(2) else { return v };
    v.micro = leading_number(micro);
    if let Some(tag) = fields.get(3) {
        v.beta = tag.starts_with("beta");
        v.rc = !v.beta && tag.starts_with("rc");
        let digits: String = tag.chars().filter(char::is_ascii_digit).collect();
        v.patch = digits.parse().unwrap_or(0);
    }
    v
}

/// `compare_version`: beta < rc < stable < stable with a patch, numbers first.
pub(crate) fn compare_versions(a: ScriptVersion, b: ScriptVersion) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let numbers = (a.major, a.minor, a.micro).cmp(&(b.major, b.minor, b.micro));
    if numbers != Ordering::Equal {
        return numbers;
    }
    let rank = |v: ScriptVersion| {
        if v.beta {
            0
        } else if v.rc {
            1
        } else {
            2
        }
    };
    rank(a).cmp(&rank(b)).then(a.patch.cmp(&b.patch))
}

fn exec_requires(_: &mut Engine, v: &Value) -> Result<Outcome> {
    let current = script_version(SCRIPT_VERSION);
    let required = script_version(v.get("version").and_then(Value::as_str).unwrap_or_default());
    if compare_versions(current, required) == std::cmp::Ordering::Less {
        let tag = if required.beta {
            "beta"
        } else if required.rc {
            "RC"
        } else {
            ""
        };
        return Err(Error::param(
            "version",
            format!(
                "A newer version (>= {}.{}.{}-{tag}{}) is required in order to run this script: please update your installation.",
                required.major, required.minor, required.micro, required.patch
            ),
        ));
    }
    if let Some(max) = v.get("max_version").and_then(Value::as_str)
        && compare_versions(current, script_version(max)) != std::cmp::Ordering::Less
    {
        return Err(Error::param(
            "version",
            "This script has been marked as obsolete for this version, please check for an update to the script.",
        ));
    }
    Ok(Outcome::msg("OK! This script is compatible with this version."))
}

#[cfg(test)]
mod requires_tests {
    use super::*;

    #[test]
    fn versions_order_as_the_reference() {
        let v = script_version;
        assert_eq!(compare_versions(v("1.4.0-beta1"), v("1.4.0-rc2")), std::cmp::Ordering::Less);
        assert_eq!(compare_versions(v("1.4.0-rc2"), v("1.4.0")), std::cmp::Ordering::Less);
        assert_eq!(compare_versions(v("1.4.0"), v("1.4.0-1")), std::cmp::Ordering::Less);
        assert_eq!(compare_versions(v("1.4.4"), v("1.2.0")), std::cmp::Ordering::Greater);
        assert_eq!(compare_versions(v("v1.2"), v("1.2.0")), std::cmp::Ordering::Equal);
    }

    #[test]
    fn requires_rejects_newer_and_obsolete_scripts() {
        let mut e = Engine::new();
        assert!(exec_requires(&mut e, &json!({ "version": "1.2.0" })).is_ok());
        let err = exec_requires(&mut e, &json!({ "version": "9.0.0" })).err().map(|e| e.to_string()).unwrap_or_default();
        assert!(err.contains("A newer version (>= 9.0.0-0)"), "{err}");
        assert!(exec_requires(&mut e, &json!({ "version": "1.2.0", "max_version": "1.3.0" })).is_err());
        // The maximum is exclusive: the current script version is already obsolete at 1.5.0.
        assert!(exec_requires(&mut e, &json!({ "version": "1.2.0", "max_version": "1.5.0" })).is_err());
        assert!(exec_requires(&mut e, &json!({ "version": "1.2.0", "max_version": "1.6.0" })).is_ok());
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct CpuParams {
    threads: u64,
}

fn parse_setcpu(args: &[String]) -> Result<Value> {
    match args {
        [n] => ser(&CpuParams { threads: words::uint(n, "number")? }),
        _ => Err(Error::param("arguments", "usage: setcpu number")),
    }
}

fn exec_setcpu(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: CpuParams = de(p)?;
    let max = astrot_core::host::all_cores() as u64;
    if pp.threads == 0 || pp.threads > max {
        return Err(Error::param("number", format!("Number of logical processors MUST be greater than 0 and lower or equal to {max}.")));
    }
    e.threads = Some(pp.threads as usize);
    astrot_core::host::limit_cores(e.threads);
    Ok(Outcome::msg(format!("Using {} logical processor(s).", pp.threads)))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, aliases, usage, summary, origins, needs_image, parse, exec| CommandSpec {
        name,
        aliases,
        usage,
        summary,
        origins,
        needs_image,
        records_history: false,
        parse,
        exec,
        params: &[],
    };
    vec![
        s(
            "load",
            &[],
            "load filename[.ext]",
            "Load an image (FITS, XISF, TIFF, PNG, JPEG, WebP, BMP, NetPBM, JXL, camera RAW)",
            &[Engine, Application, Toolkit],
            false,
            parse_load,
            exec_load,
        ),
        s(
            "save",
            &[],
            "save filename [-chksum]",
            "Save as FITS (current setext / set16bits/set32bits)",
            &[Engine, Application, Toolkit],
            true,
            parse_save,
            exec_save,
        ),
        s("savetif", &[], "savetif filename [-astro] [-deflate]", "Save as 16-bit TIFF", &[Engine], true, parse_savetif, exec_savetif),
        s("savetif8", &[], "savetif8 filename [-astro] [-deflate]", "Save as 8-bit TIFF", &[Engine], true, parse_savetif, exec_savetif8),
        s(
            "savetif32",
            &[],
            "savetif32 filename [-astro] [-deflate]",
            "Save as 32-bit float TIFF",
            &[Engine],
            true,
            parse_savetif,
            exec_savetif32,
        ),
        s(
            "savepng",
            &[],
            "savepng filename",
            "Save as PNG (16-bit unless the source was 8-bit)",
            &[Engine],
            true,
            parse_first,
            exec_savepng,
        ),
        s("savepnm", &[], "savepnm filename", "Save as 16-bit NetPBM (PGM mono, PPM color)", &[Engine], true, parse_first, exec_savepnm),
        s("savebmp", &[], "savebmp filename", "Save as 24-bit BMP", &[Engine], true, parse_first, exec_savebmp),
        s(
            "savejpg",
            &[],
            "savejpg filename [quality]",
            "Save as JPEG (quality 10..100, default 100)",
            &[Engine],
            true,
            parse_savejpg,
            exec_savejpg,
        ),
        s(
            "savejxl",
            &[],
            "savejxl filename [-quality=value] [-effort=value] [-8bit]",
            "Save the image as a JPEG XL picture (quality, effort, 8 bits)",
            &[Engine],
            true,
            parse_savejxl,
            exec_savejxl,
        ),
        s(
            "savexisf",
            &[],
            "savexisf filename [-codec=zlib|lz4] [-shuffle] [-format=8|16|32|32f|64f]",
            "Save as XISF",
            &[Application, Toolkit],
            true,
            parse_savexisf,
            exec_savexisf,
        ),
        s("close", &[], "close", "Close the current image", &[Engine, Application], false, no_args, exec_close),
        s("cd", &[], "cd directory", "Set the working directory", &[Engine, Application], false, parse_dir, exec_cd),
        s("ls", &["dir"], "ls [directory]", "List the images and sequences of a directory", &[Engine], false, parse_ls, exec_ls),
        s("setext", &[], "setext { fit | fits | fts }", "Default FITS extension", &[Engine], false, parse_setext, exec_setext),
        s("set16bits", &[], "set16bits", "Save processed images as 16-bit", &[Engine], false, no_args, exec_set16),
        s("set32bits", &[], "set32bits", "Save processed images as 32-bit float", &[Engine], false, no_args, exec_set32),
        s("setcpu", &[], "setcpu number", "Number of worker threads for parallel commands", &[Engine], false, parse_setcpu, exec_setcpu),
        s(
            "requires",
            &[],
            "requires min_version [max_version]",
            "Script version gate",
            &[Engine, Application],
            false,
            parse_requires,
            exec_requires,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-io-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The engine flow: `setcompress 1` then `save` writes a tile-compressed FITS
    /// (the `ZIMAGE` BINTABLE extension), readable again in full.
    #[test]
    fn save_with_setcompress_writes_a_readable_zimage_file() {
        let dir = scratch("fz");
        let (w, h) = (64usize, 48usize);
        let data: Vec<f32> = (0..w * h).map(|i| (i % 499) as f32 / 499.0).collect();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let mut img = Image::from_planar(w, h, 1, data.clone()).unwrap();
        img.meta.source_format = Some(SampleFormat::U16);
        img.meta.plan_float = false;
        e.image = Some(img);
        e.exec_line("setcompress 1 -type=rice 16").unwrap();
        let out = e.exec_line("save comp").expect("compressed save");
        assert_eq!(out.messages, vec![format!("Saving image: {}", dir.join("comp.fit.fz").display())]);
        let bytes = std::fs::read(dir.join("comp.fit.fz")).unwrap();
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(80 * 240)]);
        assert!(text.contains("ZIMAGE"), "a ZIMAGE extension is written");
        assert!(text.contains("RICE_1"), "RICE_1 tiles");
        // Load it back through the regular `load` path.
        let mut e2 = Engine::new();
        e2.cwd = dir;
        e2.exec_line("load comp").expect("compressed load");
        let loaded = e2.image.unwrap();
        assert_eq!((loaded.width(), loaded.height(), loaded.channels()), (w, h, 1));
        // Integer FITS load comes back normalised to [0, 1], exactly like the
        // uncompressed read path does.
        for (i, (&a, &b)) in data.iter().zip(loaded.plane(0).unwrap().iter()).enumerate() {
            assert!((b - a).abs() < 1.5 / 65535.0, "pixel {i} differs after the compressed round trip: {a} vs {b}");
        }
    }

    /// `setcompress 1 -type=hcompress` then `save` writes HCOMPRESS_1 tiles
    /// (`ZCMPTYPE`, `SCALE = 0`) that the regular `load` path reads back
    /// exactly, for a mono image and a three-channel one.
    #[test]
    fn save_with_setcompress_writes_hcompress_tiles_readable_again() {
        let dir = scratch("hcomp");
        let (w, h) = (37usize, 23usize);
        for channels in [1usize, 3] {
            let mut e = Engine::new();
            e.cwd = dir.clone();
            let data: Vec<f32> = (0..w * h * channels).map(|i| (i % 1000) as f32 / 1000.0).collect();
            let mut img = Image::from_planar(w, h, channels, data.clone()).unwrap();
            img.meta.source_format = Some(SampleFormat::U16);
            img.meta.plan_float = false;
            e.image = Some(img);
            e.exec_line("setcompress 1 -type=hcompress 16").unwrap();
            let name = format!("hc{channels}");
            e.exec_line(&format!("save {name}")).expect("compressed save");
            let path = dir.join(format!("{name}.fit.fz"));
            let bytes = std::fs::read(&path).unwrap();
            let text = String::from_utf8_lossy(&bytes[..bytes.len().min(80 * 240)]);
            assert!(text.contains("HCOMPRESS_1"), "HCOMPRESS_1 tiles, see {path:?}");
            assert!(text.contains("ZNAME1  = 'SCALE"), "the lossless SCALE parameter is recorded");
            let mut e2 = Engine::new();
            e2.cwd = dir.clone();
            e2.exec_line(&format!("load {name}")).expect("compressed load");
            let loaded = e2.image.unwrap();
            assert_eq!((loaded.width(), loaded.height(), loaded.channels()), (w, h, channels));
            for (i, (&a, &b)) in data.iter().zip(loaded.data().iter()).enumerate() {
                assert!((b - a).abs() < 1.5 / 65535.0, "channel {channels} pixel {i}: {a} vs {b}");
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod hcompress_tests {
    use super::*;
    use astrot_core::Image;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-io-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// `setcompress 1 -type=hcompress` then `save` writes HCOMPRESS_1 tiles
    /// (`ZCMPTYPE`, `SCALE = 0`) that the regular `load` path reads back within
    /// the quantization step, for a mono image and a three-channel one.
    #[test]
    fn save_with_setcompress_writes_hcompress_tiles_readable_again() {
        let dir = scratch("hcompress_mod");
        let (w, h) = (37usize, 23usize);
        for channels in [1usize, 3] {
            let mut e = Engine::new();
            e.cwd = dir.clone();
            let data: Vec<f32> = (0..w * h * channels).map(|i| (i % 1000) as f32 / 1000.0).collect();
            let mut img = Image::from_planar(w, h, channels, data.clone()).unwrap();
            img.meta.source_format = Some(astrot_core::SampleFormat::U16);
            img.meta.plan_float = false;
            e.image = Some(img);
            e.exec_line("setcompress 1 -type=hcompress 16").unwrap();
            let name = format!("hc{channels}");
            e.exec_line(&format!("save {name}")).expect("compressed save");
            let path = dir.join(format!("{name}.fit.fz"));
            let bytes = std::fs::read(&path).unwrap();
            let text = String::from_utf8_lossy(&bytes[..bytes.len().min(80 * 240)]).into_owned();
            assert!(text.contains("HCOMPRESS_1"), "HCOMPRESS_1 tiles in {path:?}");
            assert!(text.contains("SCALE"), "the HCOMPRESS parameters are recorded");
            let mut e2 = Engine::new();
            e2.cwd = dir.clone();
            e2.exec_line(&format!("load {name}")).expect("compressed load");
            let loaded = e2.image.unwrap();
            assert_eq!((loaded.width(), loaded.height(), loaded.channels()), (w, h, channels));
            // The quantization step is chosen from the noise of the tile; for this
            // synthetic ramp it stays well under one 16-bit unit.
            for (i, (&a, &b)) in data.iter().zip(loaded.data().iter()).enumerate() {
                assert!((b - a).abs() < 1.5 / 65535.0, "channel {channels} pixel {i}: {a} vs {b}");
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod compression_plan_tests {
    use super::*;

    #[test]
    fn every_setcompress_method_reaches_its_codec() {
        let mut e = Engine::new();
        for (line, expected) in [
            ("setcompress 1 -type=rice 16", astrot_io::CompressType::Rice1),
            ("setcompress 1 -type=gzip1 16", astrot_io::CompressType::GZip1),
            ("setcompress 1 -type=gzip2 16", astrot_io::CompressType::GZip2),
            ("setcompress 1 -type=hcompress 16", astrot_io::CompressType::HCompress),
        ] {
            e.exec_line(line).unwrap();
            let plan = fits_compress_plan(&e).unwrap().expect("compression on");
            assert_eq!(plan.ctype, expected, "{line}");
            assert_eq!(plan.qlevel, 16.0, "{line}");
        }
        e.exec_line("setcompress 0").unwrap();
        assert!(fits_compress_plan(&e).unwrap().is_none(), "off writes plain FITS");
    }
}
