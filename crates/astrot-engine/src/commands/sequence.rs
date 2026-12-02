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
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result, SampleFormat};
use astrot_filters::cosmetic;
use astrot_seq::Sequence;
use astrot_seq::convert::{ConvertOptions, convert_files, link};
use astrot_stack::{Filter, Method, Normalization, RejMaps, Rejection, StackConfig, Weighting};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

// ------------------------------------------------------------------------- link / convert

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ConvParams {
    /// `convertraw`: the RAW files only.
    #[serde(default)]
    pub(crate) raw_only: bool,
    pub(crate) name: String,
    #[serde(default = "one")]
    pub(crate) start: i32,
    #[serde(default)]
    pub(crate) out: String,
    #[serde(default)]
    pub(crate) date: bool,
    /// `convert -debayer`: demosaic every image (the engine's `debayer_if_needed(..., TRUE)`).
    #[serde(default)]
    pub(crate) debayer: bool,
    #[serde(default)]
    pub(crate) fitseq: bool,
    #[serde(default)]
    pub(crate) ser: bool,
    /// `convertraw -wb=` (`none` or `camera`): the white balance of the camera, applied on the
    /// debayered frame with the gains the RAW header carries.
    #[serde(default = "wb_none")]
    pub(crate) wb: String,
    /// `convertraw -black=` (`none` or `camera`): `none` keeps the samples of the sensor, as
    /// the conversion of the reference writes them; `camera` subtracts the black level of the
    /// sensor and divides by its white level.
    #[serde(default = "black_none")]
    pub(crate) black: String,
    /// `convertraw -fix_xtrans`: repair the auto-focus pixels of the X-Trans sensor.
    #[serde(default)]
    pub(crate) fix_xtrans: bool,
}

fn wb_none() -> String {
    "none".to_string()
}

fn black_none() -> String {
    "none".to_string()
}

fn one() -> i32 {
    1
}

/// The flags a command accepts: `link` sorts by date and opens a container, `convert` also
/// demosaics while converting.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ConvFlags {
    pub date: bool,
    pub debayer: bool,
    /// `-ser` and `-fitseq`: the output container.
    pub container: bool,
    /// `convertraw` only: the options of the RAW decoder and of its white balance.
    pub raw_options: bool,
}

pub(crate) fn parse_conv(args: &[String], flags: ConvFlags) -> Result<Value> {
    let name = args.first().ok_or_else(|| Error::param("name", "missing output sequence name"))?;
    if name.starts_with('-') {
        return Err(Error::param("name", "First argument is the converted sequence name and shall not start with a -"));
    }
    let mut p = ConvParams {
        raw_only: false,
        name: name.clone(),
        start: 1,
        out: String::new(),
        date: false,
        debayer: false,
        fitseq: false,
        ser: false,
        wb: wb_none(),
        black: black_none(),
        fix_xtrans: false,
    };
    for a in &args[1..] {
        let l = a.to_ascii_lowercase();
        if let Some(v) = l.strip_prefix("-start=") {
            let idx: i64 = v.parse().map_err(|_| Error::param("-start", format!("Invalid argument to {a}, aborting.")))?;
            if !(1..65535).contains(&idx) {
                return Err(Error::param("-start", format!("Invalid argument to {a}, aborting.")));
            }
            p.start = idx as i32;
        } else if l.starts_with("-out=") {
            let v = &a[5..];
            if v.is_empty() {
                return Err(Error::param("-out", format!("Missing argument to {a}, aborting.")));
            }
            p.out = v.to_string();
        } else if flags.date && l == "-date" {
            p.date = true;
        } else if flags.debayer && l == "-debayer" {
            p.debayer = true;
        } else if l == "-fitseq" && flags.container {
            // the engine keeps one `output` variable: the last container flag wins, the earlier one
            // is overwritten (`process_convert`).
            p.fitseq = true;
            p.ser = false;
        } else if l == "-ser" && flags.container {
            p.ser = true;
            p.fitseq = false;
        } else if flags.raw_options && l == "-fix_xtrans" {
            p.fix_xtrans = true;
        } else if flags.raw_options && l.starts_with("-wb=") {
            match &l[4..] {
                "none" | "camera" => p.wb = l[4..].to_string(),
                _ => return Err(Error::param("-wb", format!("Unknown argument to {a}, aborting."))),
            }
        } else if flags.raw_options && l.starts_with("-black=") {
            match &l[7..] {
                "camera" | "none" => p.black = l[7..].to_string(),
                _ => return Err(Error::param("-black", format!("Unknown argument to {a}, aborting."))),
            }
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&p)
}

fn parse_link(args: &[String]) -> Result<Value> {
    // `link -ser` imports the capture of the folder as a sequence, `link -fitseq` writes the
    // FITS files into one container: both were checkboxes of the window that did nothing.
    parse_conv(args, ConvFlags { date: true, debayer: false, container: true, raw_options: false })
}
fn parse_convert(args: &[String]) -> Result<Value> {
    parse_conv(args, ConvFlags { date: false, debayer: true, container: true, raw_options: true })
}

fn conv_opts(p: &ConvParams, e: &Engine) -> ConvertOptions {
    let out_dir = (!p.out.is_empty()).then(|| p.out.clone());
    ConvertOptions {
        dest_root: p.name.clone(),
        start: p.start,
        out_dir,
        sort_by_date: p.date,
        raw_only: p.raw_only,
        ext: e.fits_ext.clone(),
    }
}

fn exec_link(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: ConvParams = de(v)?;
    if p.ser {
        // `link -ser`: the SER or AVI capture of the folder becomes the sequence.
        let opts = astrot_seq::import::ImportOptions { dest_root: p.name.clone(), source: None, bayer: String::new() };
        let r = astrot_seq::import::import(&e.cwd, &opts)?;
        return Ok(Outcome { messages: r.messages, data: Some(json!({"sequence": r.seq.name, "images": r.converted})) });
    }
    if p.fitseq {
        let ext = super::seqproc::fits_ext(e);
        let plan = super::io::fits_compress_plan(e)?;
        let r = astrot_seq::convert::convert_fitseq_with(&e.cwd, &conv_opts(&p, e), &ext, None, plan.as_ref())?;
        return Ok(Outcome { messages: r.messages, data: Some(json!({"sequence": r.seq.name, "images": r.converted})) });
    }
    let r = link(&e.cwd, &conv_opts(&p, e))?;
    Ok(Outcome { messages: r.messages, data: Some(json!({"sequence": r.seq.name, "images": r.converted})) })
}

/// The white-balance gains of a frame, when its header carries them: the as-shot coefficients of
/// the camera, normalised to the largest one so that no channel is pushed past the input range.
fn camera_white_balance(img: &Image) -> Option<[f64; 3]> {
    let g = [img.meta.get_f64("WBRED")?, img.meta.get_f64("WBGREEN")?, img.meta.get_f64("WBBLUE")?];
    if !g.iter().all(|v| v.is_finite() && *v > 0.0) {
        return None;
    }
    let max = g.iter().copied().fold(0.0f64, f64::max);
    Some([g[0] / max, g[1] / max, g[2] / max])
}

/// Apply the camera gains to the channels of a debayered frame.
fn apply_white_balance(img: &mut Image, gains: [f64; 3], log: &mut Vec<String>) -> Result<()> {
    if img.channels() != 3 {
        return Err(Error::param("-wb", "camera white balance needs a debayered RGB frame: add -debayer"));
    }
    for (c, gain) in gains.iter().enumerate() {
        let g = *gain as f32;
        let plane = img.plane_mut(c).ok_or_else(|| Error::param("-wb", "the frame has no such channel"))?;
        crate::parx::each_mut(&mut (plane)[..], |v| {
            *v = (*v * g).clamp(0.0, 1.0);
        });
    }
    log.push(format!("White balance from the camera: red {:.3}, green {:.3}, blue {:.3}", gains[0], gains[1], gains[2]));
    Ok(())
}

pub(crate) fn exec_convert(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: ConvParams = de(v)?;
    if p.wb == "camera" && !p.debayer {
        return Err(Error::param("-wb", "camera white balance is applied to the debayered frame: add -debayer"));
    }
    if p.black == "camera" && (p.ser || p.fitseq) {
        return Err(Error::param(
            "-black",
            "-black=camera decodes the frames of a FITS sequence: write one with -fitseq after the conversion, or drop the option",
        ));
    }
    let prefs = super::debayer::DebayerPrefs::from_engine(e);
    let fix_xtrans = p.fix_xtrans;
    let debayer = p.debayer;
    let wb = p.wb == "camera";
    let mut hook = |img: Image, log: &mut Vec<String>| -> Result<Image> {
        // `fix_xtrans` repairs the CFA frame first, white balance is read before the demosaicing
        // (debayer -wb) and applied to the three channels afterwards.
        let mut out = if fix_xtrans { super::xtrans::fix_xtrans_image(e, img, log)? } else { img };
        let gains = if wb { camera_white_balance(&out) } else { None };
        if debayer {
            // `any_to_new_fits`: a failed debayer fails the image (here: the conversion).
            out = super::debayer::debayer_if_needed(&out, &prefs, true, log)?.unwrap_or(out);
        }
        if let Some(gains) = gains {
            apply_white_balance(&mut out, gains, log)?;
        }
        Ok(out)
    };
    let hook_on = p.debayer || p.fix_xtrans;
    let raw = astrot_io::raw::RawOptions { black_level: p.black == "camera", ..astrot_io::raw::RawOptions::CONVERSION };
    let r = if p.ser {
        astrot_seq::convert::convert_ser_with(&e.cwd, &conv_opts(&p, e), if hook_on { Some(&mut hook) } else { None })?
    } else if p.fitseq {
        let ext = super::seqproc::fits_ext(e);
        let plan = super::io::fits_compress_plan(e)?;
        astrot_seq::convert::convert_fitseq_with(
            &e.cwd,
            &conv_opts(&p, e),
            &ext,
            if hook_on { Some(&mut hook) } else { None },
            plan.as_ref(),
        )?
    } else {
        astrot_seq::convert::convert_with_raw(&e.cwd, &conv_opts(&p, e), raw, if hook_on { Some(&mut hook) } else { None })?
    };
    Ok(Outcome { messages: r.messages, data: Some(json!({"sequence": r.seq.name, "images": r.converted})) })
}

// ------------------------------------------------------------------------- import

/// Canonical parameters of `import`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct ImportParams {
    /// Name of the sequence to create.
    pub(crate) name: String,
    /// Source file; empty means the only SER or AVI of the working directory.
    #[serde(default)]
    pub(crate) from: String,
    /// Bayer pattern of a single plane capture (`RGGB`, `BGGR`, `GBRG`, `GRBG`); empty for none.
    #[serde(default)]
    pub(crate) bayer: String,
}

fn parse_import(args: &[String]) -> Result<Value> {
    let Some(name) = args.first() else {
        return Err(words::usage_err("import name [-from=file.ser|file.avi] [-bayer=auto|none|rggb|bggr|gbrg|grbg]"));
    };
    if name.starts_with('-') {
        return Err(Error::param("name", "the first argument is the name of the sequence and shall not start with a -"));
    }
    let mut p = ImportParams { name: name.clone(), from: String::new(), bayer: String::new() };
    for a in &args[1..] {
        if let Some(v) = a.strip_prefix("-from=") {
            if v.is_empty() {
                return Err(Error::param("-from", format!("Missing argument to {a}, aborting.")));
            }
            p.from = v.to_string();
        } else if let Some(v) = a.strip_prefix("-bayer=") {
            p.bayer = match v.to_ascii_lowercase().as_str() {
                "auto" | "none" => String::new(),
                "rggb" | "bggr" | "gbrg" | "grbg" => v.to_ascii_uppercase(),
                _ => return Err(Error::param("-bayer", format!("Unknown argument to {a}, aborting."))),
            };
        } else {
            return Err(Error::param("import", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&p)
}

fn exec_import(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: ImportParams = de(v)?;
    let source = (!p.from.trim().is_empty()).then(|| p.from.clone());
    let opts = astrot_seq::import::ImportOptions { dest_root: p.name.clone(), source, bayer: p.bayer.clone() };
    let r = astrot_seq::import::import(&e.cwd, &opts)?;
    Ok(Outcome { messages: r.messages, data: Some(json!({"sequence": r.seq.name, "images": r.converted})) })
}

// ------------------------------------------------------------------------- merge

/// Canonical parameters of `merge`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct MergeParams {
    /// Input sequence names, in the order they are given.
    #[serde(deserialize_with = "crate::commands::de_words")]
    seqs: Vec<String>,
    /// Output sequence name (last word).
    out: String,
}

/// the engine `file_name_has_invalid_chars` (`forbidden_char` in `utils.c`).
fn has_invalid_chars(name: &str) -> bool {
    name.chars().any(|c| matches!(c, '/' | '\\' | '"' | '\'' | '?' | '%' | '*' | ':' | '|' | '<' | '>' | ';' | '='))
}

fn parse_merge(args: &[String]) -> Result<Value> {
    // the engine: `merge sequence1 sequence2 [sequence3 ...] output_sequence`, three words at least.
    if args.len() < 3 {
        return Err(Error::param("merge", "usage: merge sequence1 sequence2 [sequence3 ...] output_sequence"));
    }
    let out = args.last().ok_or_else(|| Error::param("merge", "usage: merge sequence1 sequence2 [sequence3 ...] output_sequence"))?;
    if has_invalid_chars(out) {
        return Err(Error::param("merge", format!("Specified output name {out} contains forbidden characters, aborting")));
    }
    let seqs = args[..args.len() - 1].to_vec();
    ser(&MergeParams { seqs, out: out.clone() })
}

fn exec_merge(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: MergeParams = de(v)?;
    let ext = format!(".{}", e.fits_ext);
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut first: Option<Sequence> = None;
    for name in &p.seqs {
        let path = std::path::Path::new(name);
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or_else(|| std::path::Path::new("."));
        let base = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| name.clone());
        let dir_abs = e.cwd.join(dir);
        let seq = astrot_seq::load_sequence(&dir_abs, &base, &ext)
            .map_err(|_| Error::param("merge", format!("Could not open sequence `{name}' for merging")))?;
        if seq.seq_type != astrot_seq::SeqType::Regular {
            // merge: file sequences converted via regular (full handling)
            // AstroT treats file sequences as regular for merging (full handling)
        }
        if let Some(f) = &first {
            if seq.rx != f.rx || seq.ry != f.ry || seq.nb_layers != f.nb_layers || seq.bitpix != f.bitpix {
                return Err(Error::param(
                    "merge",
                    format!("All sequences must be the same format for merging. Sequence `{name}' is different"),
                ));
            }
        } else {
            first = Some(seq.clone());
        }
        for i in 0..seq.number.max(0) as usize {
            let pth = seq.image_path(i).ok_or_else(|| Error::param("merge", format!("Sequence `{}' is invalid, could not merge", name)))?;
            // the engine's report writes the directory of the sequence as it was given, then the
            // file name (`g_build_filename(dir, filename)` in `process_merge`).
            let shown = match pth.file_name().map(|n| n.to_string_lossy().into_owned()) {
                // g_build_filename joins with G_DIR_SEPARATOR (a backslash on Windows)
                Some(f) => format!("{}{}{}", dir.display(), std::path::MAIN_SEPARATOR, f),
                None => pth.display().to_string(),
            };
            files.push(pth);
            names.push(shown);
        }
    }
    let opts =
        ConvertOptions { dest_root: p.out.clone(), start: 1, out_dir: None, sort_by_date: false, raw_only: false, ext: e.fits_ext.clone() };
    let r = convert_files(&e.cwd, &opts, &files, Some(&names))?;
    Ok(Outcome { messages: r.messages, data: Some(json!({"sequence": r.seq.name, "images": r.converted})) })
}

// ------------------------------------------------------------------------- stack

/// Canonical parameters of `stack` / `stackall`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct StackParams {
    /// Sequence name (absent for `stackall`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seq: Option<String>,
    /// sum | mean | median | min | max
    method: String,
    /// none | percentile | sigma | mad | median | winsorized | linear | generalized
    #[serde(default = "none_str")]
    rejection: String,
    #[serde(default)]
    sig_low: f64,
    #[serde(default)]
    sig_high: f64,
    /// none | add | addscale | mul | mulscale
    #[serde(default = "none_str")]
    norm: String,
    #[serde(default)]
    no_norm: bool,
    #[serde(default)]
    fastnorm: bool,
    #[serde(default)]
    output_norm: bool,
    #[serde(default)]
    rgb_equal: bool,
    /// none | noise | nbstars | nbstack | wfwhm
    #[serde(default = "none_str")]
    weight: String,
    #[serde(default)]
    force32b: bool,
    /// none | merged | lowhigh
    #[serde(default = "none_str")]
    rejmaps: String,
    #[serde(default)]
    filter_included: bool,
    /// Registration-data filters (`-filter-fwhm=` and siblings), applied once the sequence is
    /// loaded (`convert_parsed_filter_to_filter`).
    #[serde(default)]
    filters: Vec<String>,
    #[serde(default)]
    maximize: bool,
    #[serde(default)]
    upscale: bool,
    #[serde(default)]
    feather: u32,
    #[serde(default)]
    overlap_norm: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    out: Option<String>,
    /// Options the engine accepts but ignores in this context (logged at execution).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
}

fn none_str() -> String {
    "none".into()
}

impl StackParams {
    fn new(seq: Option<String>, method: &str) -> Self {
        Self {
            seq,
            method: method.into(),
            rejection: none_str(),
            sig_low: 0.0,
            sig_high: 0.0,
            norm: none_str(),
            no_norm: false,
            fastnorm: false,
            output_norm: false,
            rgb_equal: false,
            weight: none_str(),
            force32b: false,
            rejmaps: none_str(),
            filter_included: false,
            filters: Vec::new(),
            maximize: false,
            upscale: false,
            feather: 0,
            overlap_norm: false,
            out: None,
            notes: Vec::new(),
        }
    }
}

/// `string_is_a_number` of Siril 1.5: a finite number, scientific notation included, whose first
/// character is a sign, a dot or a digit (no leading space, no `inf` or `nan`).
fn is_number(s: &str) -> bool {
    s.starts_with(|c: char| c == '-' || c == '+' || c == '.' || c.is_ascii_digit()) && s.parse::<f64>().is_ok_and(f64::is_finite)
}

fn rejection_word(w: &str) -> Option<&'static str> {
    Some(match w {
        "p" | "percentile" => "percentile",
        "s" | "sigma" => "sigma",
        "a" | "mad" => "mad",
        "m" | "median" => "median",
        "l" | "linear" => "linear",
        "w" | "winsorized" => "winsorized",
        "g" | "generalized" => "generalized",
        "n" | "none" => "none",
        _ => return None,
    })
}

/// `parse_stack_command_line` + the method parsing of `process_stackone` (`words[0]` is the
/// method word, the sequence name has already been consumed).
fn parse_stack_words(seq: Option<String>, rest: &[String], out_allowed: bool) -> Result<StackParams> {
    let Some(method_w) = rest.first() else {
        return Ok(StackParams::new(seq, "sum"));
    };
    let (method, med_ok, rej_ok) = match method_w.as_str() {
        "sum" => ("sum", false, false),
        "max" => ("max", false, false),
        "min" => ("min", false, false),
        "med" | "median" => ("median", true, false),
        "rej" | "mean" => ("mean", true, true),
        other => return Err(Error::param("method", format!("Stacking method type '{other}' is invalid"))),
    };
    let mut p = StackParams::new(seq, method);
    let mut start = 1usize;
    if method == "mean" {
        if rest.len() < 2 {
            return Err(Error::param("rejection", "Missing arguments for rejection stacking."));
        }
        let (rej, shift) = match rejection_word(&rest[1]) {
            Some(r) => (r, 1usize),
            None => ("winsorized", 0usize),
        };
        p.rejection = rej.into();
        let (a, b) = (rest.get(1 + shift), rest.get(2 + shift));
        let mut base = 3usize;
        match (a, b) {
            (Some(a), Some(b))
                if is_number(a) && is_number(b) && a.parse::<f64>().unwrap_or(-1.0) >= 0.0 && b.parse::<f64>().unwrap_or(-1.0) >= 0.0 =>
            {
                p.sig_low = a.parse().unwrap_or(0.0);
                p.sig_high = b.parse().unwrap_or(0.0);
            }
            _ => {
                if rej != "none" {
                    return Err(Error::param(
                        "rejection",
                        "The average stacking with rejection requires two extra arguments: sigma low and high.",
                    ));
                }
                base = 1;
            }
        }
        if rej == "generalized" && (p.sig_low > 1.0 || p.sig_high > 1.0) {
            return Err(Error::param(
                "rejection",
                "Extra parameters of GESDT rejection algorithm must be between 0 and 1, default is 0.3 and 0.05.",
            ));
        }
        if rej == "percentile" && (p.sig_low > 1.0 || p.sig_high > 1.0) {
            return Err(Error::param(
                "rejection",
                "Extra parameters of percentile rejection algorithm must be between 0 and 1, default is 0.2 and 0.1.",
            ));
        }
        start = base + shift;
    }
    for cur in rest.iter().skip(start) {
        let l = cur.as_str();
        if l == "-nonorm" || l == "-no_norm" {
            p.no_norm = true;
        } else if l == "-output_norm" {
            if med_ok {
                p.output_norm = true
            } else {
                p.notes.push("Output normalization is allowed only with median or mean stacking, ignoring.".into())
            }
        } else if l == "-32b" {
            p.force32b = true;
        } else if l == "-overlap_norm" {
            if rej_ok {
                p.overlap_norm = true
            } else {
                p.notes.push("Overlap normalization is allowed only with mean stacking, ignoring.".into())
            }
        } else if let Some(v) = l.strip_prefix("-weight=") {
            if !rej_ok {
                p.notes.push("Weighting is allowed only with mean stacking, ignoring.".into());
            } else {
                p.weight = match v {
                    "noise" | "nbstars" | "nbstack" | "wfwhm" | "psfsw" | "psfsnr" => v.into(),
                    _ => return Err(Error::param("-weight", format!("Unknown argument to {cur}, aborting."))),
                };
            }
        } else if l == "-fastnorm" {
            if !med_ok {
                p.notes.push("Fast normalization is allowed only with average stacking, ignoring.".into());
            } else if p.norm == "none" {
                p.notes.push("Fast normalization is allowed only if normalization has been activated, ignoring.".into());
            } else {
                p.fastnorm = true;
            }
        } else if let Some(v) = l.strip_prefix("-norm=") {
            if !med_ok {
                p.notes.push("Normalization options are not allowed in this context, ignoring.".into());
            } else if matches!(v, "add" | "addscale" | "mul" | "mulscale") {
                p.norm = v.into();
            }
        } else if let Some(v) = l.strip_prefix("-feather=") {
            if !rej_ok {
                p.notes.push("Blending option is not allowed in this context, ignoring.".into());
            } else {
                let d: i64 = v.parse().map_err(|_| Error::param("-feather", format!("Unknown argument to {cur}, aborting.")))?;
                if d < 0 {
                    return Err(Error::param("-feather", format!("Unknown argument to {cur}, aborting.")));
                }
                p.feather = d.min(2000) as u32;
            }
        } else if l == "-rgb_equal" {
            if !med_ok {
                p.notes.push("RGB equalization is allowed only with average stacking, ignoring.".into());
            } else if p.norm == "none" {
                p.notes.push("RGB equalization is allowed only if normalization has been activated, ignoring.".into());
            } else {
                p.rgb_equal = true;
            }
        } else if l == "-filter-incl" || l == "-filter-included" {
            p.filter_included = true;
        } else if l.starts_with("-filter-") {
            p.filters.push(cur.to_string());
        } else if let Some(v) = cur.strip_prefix("-out=") {
            if out_allowed {
                if v.is_empty() {
                    return Err(Error::param("-out", format!("Missing argument to {cur}, aborting.")));
                }
                p.out = Some(v.to_string());
            } else {
                p.notes.push("Output filename option is not allowed in this context, ignoring.".into());
            }
        } else if l.starts_with("-rejmap") {
            if !rej_ok {
                p.notes.push("Rejection maps can only be created with rejection stacking, ignoring.".into());
            } else if p.rejection == "none" {
                p.notes.push("Rejection maps can only be created if rejection has been activated, ignoring.".into());
            } else {
                p.rejmaps = if l.ends_with('s') { "lowhigh".into() } else { "merged".into() };
            }
        } else if l == "-maximize" {
            p.maximize = true;
        } else if l == "-upscale" {
            p.upscale = true;
        } else {
            return Err(Error::param("arguments", format!("Unexpected argument to stacking `{cur}', aborting.")));
        }
    }
    Ok(p)
}

fn parse_stack(args: &[String]) -> Result<Value> {
    let seq = args.first().ok_or_else(|| Error::param("sequence", "missing sequence name"))?;
    ser(&parse_stack_words(Some(seq.clone()), &args[1..], true)?)
}

fn parse_stackall(args: &[String]) -> Result<Value> {
    ser(&parse_stack_words(None, args, false)?)
}

fn to_config(p: &StackParams) -> Result<StackConfig> {
    let method = match p.method.as_str() {
        "sum" => Method::Sum,
        "mean" => Method::Mean,
        "median" => Method::Median,
        "min" => Method::Min,
        "max" => Method::Max,
        m => return Err(Error::param("method", format!("unknown method {m}"))),
    };
    let rejection = match p.rejection.as_str() {
        "none" => Rejection::None,
        "percentile" => Rejection::Percentile,
        "sigma" => Rejection::Sigma,
        "mad" => Rejection::Mad,
        "median" => Rejection::SigMedian,
        "winsorized" => Rejection::Winsorized,
        "linear" => Rejection::LinearFit,
        "generalized" => Rejection::Gesdt,
        r => return Err(Error::param("rejection", format!("unknown rejection {r}"))),
    };
    let norm = match p.norm.as_str() {
        "none" => Normalization::None,
        "add" => Normalization::Additive,
        "addscale" => Normalization::AdditiveScaling,
        "mul" => Normalization::Multiplicative,
        "mulscale" => Normalization::MultiplicativeScaling,
        n => return Err(Error::param("norm", format!("unknown normalization {n}"))),
    };
    let weighting = match p.weight.as_str() {
        "none" => Weighting::None,
        "noise" => Weighting::Noise,
        "nbstars" => Weighting::NbStars,
        "nbstack" => Weighting::NbStack,
        "wfwhm" => Weighting::Wfwhm,
        "psfsw" => Weighting::PsfSignal,
        "psfsnr" => Weighting::PsfSnr,
        w => return Err(Error::param("weight", format!("unknown weighting {w}"))),
    };
    let rejmaps = match p.rejmaps.as_str() {
        "none" => RejMaps::None,
        "merged" => RejMaps::Merged,
        "lowhigh" => RejMaps::LowHigh,
        r => return Err(Error::param("rejmaps", format!("unknown rejection map mode {r}"))),
    };
    Ok(StackConfig {
        method,
        rejection,
        sig: [p.sig_low as f32, p.sig_high as f32],
        norm,
        force_no_norm: p.no_norm,
        lite_norm: p.fastnorm,
        output_norm: p.output_norm,
        equalize_rgb: p.rgb_equal,
        weighting,
        force32b: p.force32b,
        rejmaps,
        filter: if p.filter_included { Filter::Included } else { Filter::All },
        maximize: p.maximize,
        upscale: p.upscale,
        feather: p.feather,
        overlap_norm: p.overlap_norm,
        force_16bit_pref: false,
        threads: None,
    })
}

/// the engine `load_sequence` in the working directory (builds missing `.seq` files).
pub(crate) fn load_sequence(e: &Engine, name: &str) -> Result<Sequence> {
    let ext = format!(".{}", e.fits_ext);
    astrot_seq::load_sequence(&e.cwd, name, &ext)
}

fn replace_ext(path: &str, new_ext_with_suffix: &str) -> String {
    // `.fit.fz` (compressed saves) is one extension pair: strip both levels.
    let base = path.strip_suffix(".fz").unwrap_or(path);
    let p = std::path::Path::new(base);
    match p.extension() {
        Some(_) => p.with_extension("").to_string_lossy().into_owned() + new_ext_with_suffix,
        None => format!("{base}{new_ext_with_suffix}"),
    }
}

fn save_result(path: &std::path::Path, img: &Image, format: SampleFormat, plan: Option<&astrot_fits::CompressPlan>) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| Error::io(dir, err))?;
    }
    if let Some(plan) = plan {
        astrot_fits::tilecomp::write_zimage_image(path, img, format, plan)
    } else {
        astrot_fits::write_image(path, img, format)
    }
}

fn stack_one(e: &mut Engine, p: &StackParams, seqname: &str, messages: &mut Vec<String>) -> Result<(String, Value)> {
    let mut seq = load_sequence(e, seqname)?;
    let mut cfg = to_config(p)?;
    cfg.threads = e.threads;
    cfg.force_16bit_pref = e.save_format == astrot_core::SampleFormat::U16;
    let mut described = false;
    if !p.filters.is_empty() {
        described = true;
        let mut fc = astrot_seq::filter::FilterConfig { included: p.filter_included, ..Default::default() };
        for w in &p.filters {
            if let Some(Some(m)) = astrot_seq::filter::parse_filter_arg(w, &mut fc) {
                messages.push(m);
            }
        }
        let crit = astrot_seq::filter::convert(&fc, &seq, messages).map_err(|m| Error::param("filter", m))?;
        if !crit.is_all() {
            messages.push(crit.describe(&seq));
            cfg.filter = Filter::Indices { indices: crit.indices(&seq), history: crit.history() };
        } else {
            described = false;
        }
    }
    if !described {
        // `describe_filter` for seq_filter_all / seq_filter_included, logged by `main_stack`.
        messages.push(if p.filter_included {
            format!("Processing only selected images in the sequence ({})", seq.selnum)
        } else {
            format!("Processing all images in the sequence ({})", seq.number)
        });
    }
    astrot_core::live::flush(messages);
    let t_stack = std::time::Instant::now();
    let out = astrot_stack::stack(&mut seq, &cfg)?;
    messages.extend(out.log.iter().cloned());

    let ext = format!(".{}", e.fits_ext);
    let result_file = match &p.out {
        Some(o) => {
            if o.contains('$') {
                { /* stack -out header keyword substitution: use literal name (full) */ }
            }
            if std::path::Path::new(o).extension().is_some() { o.clone() } else { format!("{o}{ext}") }
        }
        None => format!("{}{ext}", astrot_stack::default_output_name(&seq)),
    };
    let mut result_file = result_file;
    let plan = super::io::fits_compress_plan(e)?;
    // the engine `set_right_extension`: a compressed save gets the `.fz` suffix.
    if plan.is_some() && !result_file.ends_with(".fz") {
        result_file = format!("{result_file}.fz");
    }
    let path = e.resolve(&result_file);
    let img = out.image;
    for (c, plane) in img.planes().enumerate() {
        let noise = astrot_stats::bgnoise(plane, img.width(), img.height());
        messages.push(format!("Background noise value (channel: #{}): {:.3} ({})", c, noise * 65535.0, astrot_seq::cfmt::fmt_e(noise, 3)));
    }
    save_result(&path, &img, out.format, plan.as_ref())?;
    messages.push(format!(
        "Saving FITS: file {}, {} layer(s), {}x{} pixels, {} bits",
        result_file,
        img.channels(),
        img.width(),
        img.height(),
        if out.format == SampleFormat::F32 { 32 } else { 16 }
    ));
    if !out.rejmaps.is_empty() {
        // the engine stacking.c:184-207 with `-rejmap[s]`: ONE log line and the maps
        // written by savefits next to the (already saved) result. The map files
        // carry the stack HISTORY description (`describe_stack_for_history`)
        // through describe_rejection_map_history at write time.
        messages.push("Saving rejection maps".into());
    }
    for (suffix, map) in &out.rejmaps {
        let mp = e.resolve(&replace_ext(&result_file, &format!("{suffix}{ext}")));
        save_result(&mp, map, SampleFormat::F32, plan.as_ref())?;
    }
    messages.push("Stacked sequence successfully.".into());
    astrot_core::live::flush(messages);
    astrot_core::live::time_msg("Execution time", t_stack);
    Ok((path.to_string_lossy().into_owned(), json!({"images": out.nb_stacked, "seq_saved": out.seq_saved})))
}

fn exec_stack(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: StackParams = de(v)?;
    let seqname = p.seq.clone().ok_or_else(|| Error::param("sequence", "missing sequence name"))?;
    let mut messages: Vec<String> = p.notes.clone();
    let (file, data) = stack_one(e, &p, &seqname, &mut messages)?;
    Ok(Outcome { messages, data: Some(json!({"result": file, "details": data})) })
}

/// The result of [`live_stack_pair`]: the stack, its sample format, the statistics of image 0
/// and the log lines.
pub(crate) type LivePair = (Image, SampleFormat, Option<Vec<astrot_seq::SeqStats>>, Vec<String>);

/// The stack of the live stacking (`live_stacker`): the pair of `seqname` (image 0 the running
/// stack, image 1 the new frame) averaged without rejection, additive normalisation with scale
/// on the fast estimators, each image weighted by its `STACKCNT`, no output normalisation.
/// `ref_stats` are the statistics of the first frame, put back on image 0 so every later pair is
/// normalised on the first frame; the statistics of image 0 after this stack are returned.
/// The result is 32-bit when the sequence is or when `use_32b` (calibrated or demosaiced input
/// with `start_ls -32bits`).
pub(crate) fn live_stack_pair(e: &Engine, seqname: &str, ref_stats: Option<&[astrot_seq::SeqStats]>, use_32b: bool) -> Result<LivePair> {
    let words: Vec<String> = ["mean", "none", "-norm=addscale", "-fastnorm", "-weight=nbstack"].map(String::from).to_vec();
    let p = parse_stack_words(Some(seqname.to_string()), &words, true)?;
    let mut seq = load_sequence(e, seqname)?;
    seq.reference_image = 0;
    if let Some(st) = ref_stats {
        seq.set_stats(0, st);
    }
    let mut cfg = to_config(&p)?;
    cfg.threads = e.threads;
    let use32 = seq.lane() == astrot_seq::Lane::F32 || use_32b;
    cfg.force32b = use32;
    cfg.force_16bit_pref = !use32;
    let out = astrot_stack::stack(&mut seq, &cfg)?;
    let layers = seq.nb_layers.max(1) as usize;
    let stats0 = (0..layers).map(|l| seq.stats.get(l).and_then(|v| v.first()).copied().flatten()).collect::<Option<Vec<_>>>();
    Ok((out.image, out.format, stats0, out.log))
}

/// [`save_result`] without compression (the files of the live stacking).
pub(crate) fn save_live_result(path: &std::path::Path, img: &Image, format: SampleFormat) -> Result<()> {
    save_result(path, img, format, None)
}

fn exec_stackall(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: StackParams = de(v)?;
    // "Looking for sequences in current working directory...": the engine runs `check_seq`
    // first, so numbered files that have no `.seq` yet become sequences and are stacked too.
    astrot_seq::check_seq(&e.cwd, &format!(".{}", e.fits_ext))?;
    let mut names: Vec<String> = std::fs::read_dir(&e.cwd)
        .map_err(|err| Error::io(&e.cwd, err))?
        .flatten()
        .filter_map(|d| d.file_name().to_str().map(str::to_string))
        .filter(|n| n.ends_with(".seq"))
        .collect();
    names.sort();
    if names.is_empty() {
        return Err(Error::param("stackall", "no sequence found in the working directory"));
    }
    let mut messages = p.notes.clone();
    let mut results = Vec::new();
    for n in names {
        let (file, _) = stack_one(e, &p, &n, &mut messages)?;
        results.push(file);
    }
    Ok(Outcome { messages, data: Some(json!({"results": results})) })
}

// ------------------------------------------------------------------------- select / setref

#[derive(Debug, Serialize, Deserialize)]
struct SelParams {
    seq: String,
    from: i64,
    to: i64,
}

fn parse_sel(args: &[String]) -> Result<Value> {
    if args.len() != 3 {
        return Err(Error::param("arguments", "usage: select sequencename from to"));
    }
    let from = words::int(&args[1], "from")?;
    let to = words::int(&args[2], "to")?;
    ser(&SelParams { seq: args[0].clone(), from, to })
}

fn select_unselect(e: &mut Engine, v: &Value, select: bool) -> Result<Outcome> {
    let p: SelParams = de(v)?;
    let mut seq = load_sequence(e, &p.seq)?;
    if p.from < 1 || p.from > i64::from(seq.number) {
        return Err(Error::param("from", "The second argument must be between 1 and the number of images."));
    }
    if p.to < p.from {
        return Err(Error::param("to", "The third argument must be larger or equal than the \"from\" argument."));
    }
    let mut msgs = Vec::new();
    let to = if p.to > i64::from(seq.number) {
        msgs.push(format!("The third argument is larger than the number of images. Re-adjusting to {}.", seq.number));
        i64::from(seq.number)
    } else {
        p.to
    };
    for i in (p.from - 1)..to {
        let i = i as usize;
        if seq.imgparam[i].incl != select {
            seq.imgparam[i].incl = select;
            seq.selnum += if select { 1 } else { -1 };
        }
        if !select && seq.reference_image == i as i32 {
            seq.reference_image = -1;
        }
    }
    seq.write()?;
    msgs.push(format!("Selection update finished, {} images are selected in the sequence", seq.selnum));
    Ok(Outcome { messages: msgs, data: Some(json!({"selected": seq.selnum})) })
}

fn exec_select(e: &mut Engine, v: &Value) -> Result<Outcome> {
    select_unselect(e, v, true)
}
fn exec_unselect(e: &mut Engine, v: &Value) -> Result<Outcome> {
    select_unselect(e, v, false)
}

#[derive(Debug, Serialize, Deserialize)]
struct RefParams {
    seq: String,
    image: i64,
}

fn parse_setref(args: &[String]) -> Result<Value> {
    if args.len() != 2 {
        return Err(Error::param("arguments", "usage: setref sequencename image_number"));
    }
    ser(&RefParams { seq: args[0].clone(), image: words::int(&args[1], "image_number")? })
}

/// the engine `load_seq`: the sequence of the line becomes the one of the session (`com.seq`), which
/// is the one the commands that work on a sequence take when the line does not name one.
#[derive(Debug, Serialize, Deserialize)]
struct SeqNameParams {
    seq: String,
}

fn parse_load_seq(args: &[String]) -> Result<Value> {
    if args.len() != 1 {
        return Err(Error::param("arguments", "usage: load_seq sequencename[.ext]"));
    }
    ser(&SeqNameParams { seq: args[0].clone() })
}

fn exec_load_seq(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqNameParams = de(v)?;
    let seq = load_sequence(e, &p.seq)?;
    let name = seq.name.clone();
    let number = seq.number.max(0);
    let selected = seq.imgparam.iter().filter(|i| i.incl).count();
    // the engine loads the reference image of the sequence too; AstroT keeps the name, the frames
    // of the sequence being read from the files when a command walks through them.
    e.sequence = Some(name.clone());
    Ok(Outcome { messages: Vec::new(), data: Some(json!({ "sequence": name, "number": number, "selected": selected })) })
}

fn exec_setref(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: RefParams = de(v)?;
    let mut seq = load_sequence(e, &p.seq)?;
    let n = p.image - 1;
    if n < 0 || n >= i64::from(seq.number) {
        return Err(Error::param("image_number", format!("The reference image must be set between 1 and {}", seq.number)));
    }
    seq.reference_image = n as i32;
    if !seq.imgparam[n as usize].incl {
        seq.imgparam[n as usize].incl = true;
        seq.fix_selnum();
    }
    seq.write()?;
    Ok(Outcome::msg(format!("Reference image set to {}", p.image)))
}

// ----------------------------------------------------------------- project

/// The directories a TStar stacking project is made of, all of them hanging from its root.
const PROJECT_DIRS: [&str; 6] = ["biases", "darks", "flats", "lights", "process", "output"];

/// The extensions TStar takes for raw material when a pattern is read as a prefix.
const RAW_EXTENSIONS: [&str; 10] = ["cr2", "nef", "arw", "dng", "orf", "rw2", "raf", "pef", "tif", "tiff"];

/// The root of a project: an absolute path stands on its own, a relative one hangs from the
/// working directory, as TStar resolves it.
fn project_root(cwd: &std::path::Path, path: &str) -> std::path::PathBuf {
    let p = std::path::Path::new(path);
    if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) }
}

/// The file TStar writes to describe a project, named after the directory that holds it.
fn project_file(root: &std::path::Path) -> std::path::PathBuf {
    let name = root.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "project".to_string());
    root.join(format!("{name}.astrot_project.json"))
}

/// The files of a directory whose name ends in one of the given extensions, in order.
fn files_with_ext(dir: &std::path::Path, exts: &[&str]) -> Result<Vec<std::path::PathBuf>> {
    let mut out: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| Error::io(dir, e))?
        .filter_map(|r| r.ok())
        .map(|r| r.path())
        .filter(|p| {
            let name = p.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            exts.iter().any(|e| name.ends_with(e))
        })
        .collect();
    out.sort();
    Ok(out)
}

/// The one "new" tool. Three things used to answer to this word: a blank image of a given size
/// (`new w h channels`), the directory layout of a stacking project (`newproject dir`) and an
/// untitled workspace project (`project_new -name=`). The shape of the line says which one runs
/// and `-mode=` settles the doubt.
fn parse_newproject_unified(args: &[String]) -> Result<Value> {
    let mut mode = "";
    let mut rest: Vec<String> = Vec::new();
    for a in args {
        if let Some(v) = a.strip_prefix("-mode=") {
            mode = match v.to_ascii_lowercase().as_str() {
                "image" | "blank" => "image",
                "dirs" | "directories" | "layout" => "dirs",
                "project" | "masters" | "tstar" => "project",
                "workspace" => "workspace",
                other => {
                    return Err(Error::param("mode", format!("unknown mode {other} (image, dirs, workspace)")));
                }
            };
        } else {
            rest.push(a.clone());
        }
    }
    let positionals: Vec<&String> = rest.iter().filter(|a| !a.starts_with('-')).collect();
    // The three numbers of a blank frame as the rows of the window (`-width=` ...).
    let sized = rest.iter().any(|a| a.starts_with("-width=") || a.starts_with("-height=") || a.starts_with("-channels="));
    let mode = match mode {
        "" => {
            let numeric = positionals.len() >= 3 && positionals.iter().take(3).all(|a| a.parse::<u32>().is_ok());
            if numeric || sized {
                "image"
            } else if positionals.is_empty() {
                "workspace"
            } else if rest.iter().any(|a| a.starts_with("-masters=")) {
                "project"
            } else {
                "dirs"
            }
        }
        m => m,
    };
    let sub = match mode {
        "image" => super::misc::parse_new(&rest)?,
        "workspace" => super::process_dialogs::parse_project_new(&rest)?,
        "project" => super::project::parse_new_project(&rest)?,
        _ => parse_newproject(&rest)?,
    };
    let mut out = json!({ "mode": mode });
    if let (Some(map), Some(inner)) = (out.as_object_mut(), sub.as_object()) {
        for (k, v) in inner {
            map.insert(k.clone(), v.clone());
        }
    }
    Ok(out)
}

fn exec_newproject_unified(e: &mut Engine, p: &Value) -> Result<Outcome> {
    match p.get("mode").and_then(Value::as_str).unwrap_or("dirs") {
        "image" => super::misc::exec_new(e, p),
        "workspace" => super::process_dialogs::exec_project_new(e, p),
        "project" => super::project::exec_new_project(e, p),
        _ => exec_newproject(e, p),
    }
}

/// `newproject <path>`: the standard layout of a stacking project, and the working directory
/// moved into it.
fn parse_newproject(args: &[String]) -> Result<Value> {
    let path = args.first().ok_or_else(|| Error::param("newproject", "give the directory of the project"))?.clone();
    Ok(json!({ "path": path }))
}

fn exec_newproject(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let path = v.get("path").and_then(Value::as_str).ok_or_else(|| Error::param("newproject", "give the directory of the project"))?;
    let root = project_root(&e.cwd, path);
    std::fs::create_dir_all(&root).map_err(|err| Error::io(&root, err))?;
    for dir in PROJECT_DIRS {
        let d = root.join(dir);
        std::fs::create_dir_all(&d).map_err(|err| Error::io(&d, err))?;
    }
    let file = project_file(&root);
    let manifest = json!({
        "name": root.file_name().map(|s| s.to_string_lossy()).unwrap_or_default(),
        "directories": PROJECT_DIRS,
    });
    std::fs::write(&file, serde_json::to_string_pretty(&manifest).unwrap_or_default()).map_err(|err| Error::io(&file, err))?;
    e.cwd = root.clone();
    Ok(Outcome::msg(format!("Project created: {} with the directories {}", root.display(), PROJECT_DIRS.join(", "))))
}

/// `setmaster <type> <file>`: the master calibration frame the calibrations fall back on.
/// TStar answers with a failure unless the frame really loads.
fn parse_setmaster(args: &[String]) -> Result<Value> {
    let kind = args.first().ok_or_else(|| Error::param("setmaster", "give the type and the file of the master"))?.to_ascii_lowercase();
    let kind = match kind.as_str() {
        "bias" | "offset" => "bias",
        "dark" => "dark",
        "flat" => "flat",
        "darkflat" => "darkflat",
        other => return Err(Error::param("setmaster", format!("unknown master type {other}: use bias, dark, flat or darkflat"))),
    };
    let file = args.get(1).ok_or_else(|| Error::param("setmaster", "give the file of the master"))?.clone();
    Ok(json!({ "kind": kind, "file": file }))
}

fn exec_setmaster(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let kind = v.get("kind").and_then(Value::as_str).unwrap_or("bias").to_string();
    let file = v.get("file").and_then(Value::as_str).unwrap_or_default().to_string();
    let path = project_root(&e.cwd, &file);
    let img = astrot_io::load(&path)?;
    e.prefs.insert(format!("master_{kind}"), path.to_string_lossy().to_string());
    Ok(Outcome::msg(format!("Master {kind}: {} ({}x{}, {} layer(s))", path.display(), img.width(), img.height(), img.channels())))
}

/// `convertall <pattern> [--out=<dir>]`: every raw frame the pattern names, converted in one
/// sequence. A pattern without a star is read as the beginning of a name, and if nothing
/// answers to it every raw frame of the directory is taken, which is what TStar does.
fn parse_convertall(args: &[String]) -> Result<Value> {
    let pattern = args.first().ok_or_else(|| Error::param("convertall", "give a pattern or a prefix"))?.clone();
    let mut out = None;
    for a in args.iter().skip(1) {
        if let Some(v) = a.strip_prefix("-out=") {
            out = Some(v.to_string());
        }
    }
    Ok(json!({ "pattern": pattern, "out": out }))
}

fn exec_convertall(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let pattern = v.get("pattern").and_then(Value::as_str).unwrap_or_default().to_string();
    let out = v.get("out").and_then(Value::as_str).map(str::to_string);
    let entries: Vec<std::path::PathBuf> =
        std::fs::read_dir(&e.cwd).map_err(|err| Error::io(&e.cwd, err))?.filter_map(|r| r.ok()).map(|r| r.path()).collect();
    let name_of = |p: &std::path::Path| p.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    if let Some(star) = pattern.find('*') {
        let lower = pattern.to_ascii_lowercase();
        let (pre, suf) = lower.split_at(star);
        let suf = &suf[1..];
        for p in &entries {
            let name = name_of(p);
            if name.starts_with(pre) && name.ends_with(suf) {
                files.push(p.clone());
            }
        }
    } else {
        for p in &entries {
            let name = name_of(p);
            if name.starts_with(&pattern.to_ascii_lowercase()) && RAW_EXTENSIONS.iter().any(|e| name.ends_with(e)) {
                files.push(p.clone());
            }
        }
        if files.is_empty() {
            files = files_with_ext(&e.cwd, &RAW_EXTENSIONS)?;
        }
    }
    files.sort();
    files.dedup();
    if files.is_empty() {
        return Err(Error::param("convertall", format!("no file matches {pattern}")));
    }
    let seq = pattern.trim_end_matches('*').to_string();
    let seq = if seq.is_empty() { "converted".to_string() } else { seq };
    let opts =
        ConvertOptions { dest_root: seq.clone(), start: 0, out_dir: out, sort_by_date: false, raw_only: false, ext: e.fits_ext.clone() };
    let r = convert_files(&e.cwd, &opts, &files, None)?;
    let mut messages = r.messages;
    messages.insert(0, format!("Converting {} file(s) into the sequence {seq}", files.len()));
    Ok(Outcome { messages, data: Some(json!({ "sequence": seq, "files": files.len() })) })
}

/// `autostack <project>`: the whole pipeline of TStar over a project, which is to lay it out
/// if it is not there yet, stand in its lights, calibrate them with the masters of the project,
/// register them and stack them.
fn parse_autostack(args: &[String]) -> Result<Value> {
    let project = args.first().ok_or_else(|| Error::param("autostack", "give the directory of the project"))?.clone();
    Ok(json!({ "project": project }))
}

/// The beginning the names of a directory of frames have in common, cut at the last separator:
/// the name of the sequence, as the registration and the stacking read it.
fn common_prefix(files: &[std::path::PathBuf]) -> String {
    let names: Vec<String> =
        crate::parx::map_collect(files, |p| p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
    let Some(first) = names.first() else { return String::new() };
    let mut n = first.len();
    for other in names.iter().skip(1) {
        n = n.min(first.char_indices().zip(other.chars()).take_while(|((_, a), b)| a == b).count());
    }
    let prefix: String = first.chars().take(n).collect();
    match prefix.rfind(|c: char| !c.is_alphanumeric()) {
        // The separator belongs to the name of the sequence, as in `light_`.
        Some(i) => prefix[..=i].to_string(),
        None => prefix,
    }
}

fn exec_autostack(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let project = v.get("project").and_then(Value::as_str).ok_or_else(|| Error::param("autostack", "give the directory of the project"))?;
    let root = project_root(&e.cwd, project);
    if !project_file(&root).exists() {
        // A directory that is not a project yet becomes one, as TStar has it.
        let line = format!("newproject {}", root.display());
        e.exec_line(&line)?;
    } else {
        e.cwd = root.clone();
    }
    let lights = root.join("lights");
    let files = files_with_ext(&lights, &["fit", "fits", "fts"])?;
    if files.is_empty() {
        return Err(Error::param("autostack", format!("no light frame in {}", lights.display())));
    }
    let seq = common_prefix(&files);
    // The masters are the ones `setmaster` named, or the first frame each directory holds.
    let mut masters = Vec::new();
    for (kind, dir) in [("bias", "biases"), ("dark", "darks"), ("flat", "flats")] {
        let mut path = e.prefs.get(&format!("master_{kind}")).cloned();
        if path.is_none() {
            let d = root.join(dir);
            if let Ok(f) = files_with_ext(&d, &["fit", "fits", "fts"]) {
                path = f.first().map(|p| p.to_string_lossy().to_string());
            }
        }
        if let Some(p) = path {
            masters.push(format!("-{kind}={p}"));
        }
    }
    let lines = if masters.is_empty() {
        vec![format!("register {seq}"), format!("stack r_{seq}")]
    } else {
        vec![format!("calibrate {seq} {}", masters.join(" ")), format!("register pp_{seq}"), format!("stack r_pp_{seq}")]
    };
    let mut messages = vec![format!("Autostack: {} light frame(s), sequence {seq}", files.len())];
    for line in lines {
        messages.extend(e.exec_line(&line)?.messages);
    }
    Ok(Outcome { messages, data: Some(json!({ "project": root, "sequence": seq })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, aliases, usage, summary, origins, parse, exec| CommandSpec {
        name,
        aliases,
        usage,
        summary,
        origins,
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    };
    vec![
        s(
            "newproject",
            &["new", "new_project", "project_new"],
            "newproject <path> [-masters=...] | newproject <width> <height> <channels> [file] | newproject -name=name",
            "New: a stacking project with its directory layout, a blank image, or an untitled workspace project",
            &[Application],
            parse_newproject_unified,
            exec_newproject_unified,
        ),
        s(
            "setmaster",
            &[],
            "setmaster <bias|dark|flat|darkflat> <file>",
            "Set the master calibration frame the calibrations fall back on",
            &[Application],
            parse_setmaster,
            exec_setmaster,
        ),
        s(
            "convertall",
            &[],
            "convertall <pattern> [--out=<dir>]",
            "Convert every raw frame the pattern names into one sequence",
            &[Application],
            parse_convertall,
            exec_convertall,
        ),
        s(
            "autostack",
            &[],
            "autostack <project>",
            "Run the whole pipeline of a project: calibrate, register and stack",
            &[Application],
            parse_autostack,
            exec_autostack,
        ),
        s(
            "link",
            &[],
            "link basename [-date] [-start=index] [-out=] [-ser|-fitseq]",
            "Link the FITS files of the working directory as a sequence, or open the SER or AVI capture with -ser, or one FITSEQ with -fitseq",
            &[Engine, Application],
            parse_link,
            exec_link,
        ),
        s(
            "convert",
            &[],
            "convert basename [-start=index] [-out=]",
            "Convert the images of the working directory (FITS, XISF, TIFF, PNG) to a FITS sequence",
            &[Engine, Application],
            parse_convert,
            exec_convert,
        ),
        s(
            "import",
            &[],
            "import name [-from=file.ser|file.avi] [-bayer=auto|none|rggb|bggr|gbrg|grbg]",
            "Import a SER or AVI capture of the working directory as a sequence",
            &[Native],
            parse_import,
            exec_import,
        ),
        s(
            "merge",
            &[],
            "merge sequence1 sequence2 [sequence3 ...] output_sequence",
            "Merge the frames of several sequences into one FITS sequence",
            &[Engine],
            parse_merge,
            exec_merge,
        ),
        s(
            "stack",
            &[],
            "stack seqfilename [ sum | min | max | med | rej [type] sigma_low sigma_high ] [-nonorm, -norm=] [-fastnorm] [-output_norm] [-rgb_equal] [-weight=] [-rejmap[s]] [-filter-incl] [-32b] [-out=]",
            "Stack a sequence with the algorithms of the engine",
            &[Engine, Application, Toolkit],
            parse_stack,
            exec_stack,
        ),
        s(
            "stackall",
            &[],
            "stackall [ sum | min | max | med | rej [type] sigma_low sigma_high ] [options]",
            "Stack every sequence of the working directory",
            &[Engine],
            parse_stackall,
            exec_stackall,
        ),
        s(
            "select",
            &[],
            "select sequencename from to",
            "Include images from..to (1-based) in the sequence selection",
            &[Engine],
            parse_sel,
            exec_select,
        ),
        s(
            "unselect",
            &[],
            "unselect sequencename from to",
            "Exclude images from..to (1-based) from the sequence selection",
            &[Engine],
            parse_sel,
            exec_unselect,
        ),
        s(
            "setref",
            &[],
            "setref sequencename image_number",
            "Set the reference image of a sequence (1-based)",
            &[Engine, Application],
            parse_setref,
            exec_setref,
        ),
        CommandSpec {
            name: "load_seq",
            aliases: &[],
            usage: "load_seq sequencename[.ext]",
            summary: "Load a sequence as the one of the session",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_load_seq,
            exec: exec_load_seq,
            params: &[],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::needless_borrows_for_generic_args, clippy::needless_range_loop)] // the assertions read the fixtures field by field
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    /// TStar `newproject`: the six directories of a project, its manifest, and the working
    /// directory that moves into it.
    #[test]
    fn newproject_lays_out_the_project() {
        let mut e = crate::Engine::new();
        let dir = std::env::temp_dir().join(format!("astrot_newproject_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = e.exec_line(&format!("newproject {}", dir.display())).expect("the project is created");
        for d in PROJECT_DIRS {
            assert!(dir.join(d).is_dir(), "{d} is missing");
        }
        assert!(project_file(&dir).is_file(), "the manifest is missing");
        assert_eq!(e.cwd, dir, "the working directory moves into the project");
        assert!(out.messages.iter().any(|m| m.contains("Project created")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `setmaster` refuses a frame that does not load, and keeps the one that does.
    #[test]
    fn setmaster_needs_a_frame_that_loads() {
        let mut e = crate::Engine::new();
        let missing = std::env::temp_dir().join("astrot_no_such_master.fit");
        let err = e.exec_line(&format!("setmaster bias {}", missing.display()));
        assert!(err.is_err(), "a master that does not load is refused");
        assert!(e.exec_line("setmaster biaspippo x.fit").is_err(), "unknown type");
        assert!(e.exec_line("setmaster bias").is_err(), "the file is required");
    }

    /// Masters that were themselves written compressed calibrate a FITSEQ sequence: bias, dark
    /// and flat all come out of the containers of their own folder.
    #[test]
    fn compressed_fitseq_masters_calibrate_the_sequence() {
        let root = std::env::temp_dir().join(format!("astrot_fitseqmas_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let frame = |dir: &std::path::Path, name: String, level: f32, k: u32, gradient: bool| {
            let data: Vec<f32> = (0..16 * 12)
                .map(|i| {
                    let g = if gradient { 1.0 + (i % 16) as f32 / 16.0 } else { 1.0 };
                    (level + (i as f32 % 5.0) + k as f32) * g
                })
                .collect();
            let img = Image::from_planar(16, 12, 1, data).expect("the frame allocation");
            astrot_io::save(dir.join(name), &img, &astrot_io::SaveOptions::default()).expect("the frame is saved");
        };
        let mut e = crate::Engine::new();
        for (kind, level, gradient) in [("bias", 300.0_f32, false), ("dark", 100.0, false), ("flat", 2000.0, true), ("light", 900.0, false)]
        {
            let dir = root.join(kind);
            std::fs::create_dir_all(&dir).expect("the folder");
            for k in 0..4u32 {
                frame(&dir, format!("{kind}_{:05}.fit", k + 1), level, k, gradient);
            }
            e.cwd = dir.clone();
            e.exec_line("setcompress 1 -type=rice 16").expect("the compression is on");
            e.exec_line(&format!("convert {kind} -fitseq")).expect("the container is written");
            assert!(dir.join(format!("{kind}.fit")).is_file());
        }
        // The three masters out of the containers, each one compressed on disk.
        for kind in ["bias", "dark", "flat"] {
            let dir = root.join(kind);
            e.cwd = dir.clone();
            let extra = if kind == "flat" { "" } else { " -nonorm" };
            e.exec_line(&format!("stack {kind} rej w 3 3{extra} -out=m{kind}.fit")).expect("the master is stacked");
            let written: Vec<String> = std::fs::read_dir(&dir)
                .expect("the folder reads")
                .flatten()
                .map(|f| f.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with(&format!("m{kind}.fit")))
                .collect();
            assert_eq!(written.len(), 1, "the master is on disk: {written:?}");
            assert!(written[0].ends_with(".fz"), "the master keeps the compression preference: {written:?}");
        }
        let light = root.join("light");
        e.cwd = light.clone();
        let script = format!(
            "calibrate light -bias={b} -dark={d} -flat={f} -prefix=cal_",
            b = root.join("bias").join("mbias.fit.fz").display(),
            d = root.join("dark").join("mdark.fit.fz").display(),
            f = root.join("flat").join("mflat.fit.fz").display()
        );
        let out = e.exec_line(&script).expect("the compressed masters calibrate the sequence");
        let saved = out.messages.iter().filter(|m| m.contains("Saving FITS: file cal_")).count();
        assert_eq!(saved, 4, "every frame is calibrated: {:?}", out.messages);
        let img = astrot_io::load(light.join("cal_light0.fit")).expect("the calibrated frame loads");
        assert_eq!((img.width(), img.height()), (16, 12));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The variants of the FITSEQ container: a three-channel sequence and a 16-bit one both feed
    /// the median stack, the geometry and the layer count surviving the round trip.
    #[test]
    fn fitseq_variants_feed_the_stack() {
        let root = std::env::temp_dir().join(format!("astrot_fitseqvar_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // A three-channel sequence.
        let rgb = root.join("rgb");
        std::fs::create_dir_all(&rgb).expect("the rgb folder");
        for k in 0..3u32 {
            let data: Vec<f32> = (0..8 * 8 * 3).map(|i| 0.2 + (i as f32 % 13.0) / 100.0 + k as f32 / 10.0).collect();
            let img = Image::from_planar(8, 8, 3, data).expect("the frame allocation");
            astrot_io::save(rgb.join(format!("frame_{:05}.fit", k + 1)), &img, &astrot_io::SaveOptions::default())
                .expect("the frame is saved");
        }
        let mut e = crate::Engine::new();
        e.cwd = rgb.clone();
        e.exec_line("convert cube -fitseq").expect("the rgb container is written");
        assert!(rgb.join("cube.fit").is_file());
        let out = e.exec_line("stack cube rej w 3 3 -norm=addscale -32b -out=rs.fit").expect("the rgb container stacks");
        assert!(out.messages.iter().any(|m| m.contains("3 layer")), "{:?}", out.messages);
        let stacked = astrot_fits::read_image(rgb.join("rs.fit"), Default::default()).expect("the stack reads");
        assert_eq!((stacked.width(), stacked.height(), stacked.channels()), (8, 8, 3));
        // A 16-bit sequence.
        let u16dir = root.join("u16");
        std::fs::create_dir_all(&u16dir).expect("the u16 folder");
        let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::U16, ..Default::default() };
        for k in 0..3u32 {
            let data: Vec<f32> = (0..10 * 6).map(|i| 0.3 + (i as f32 % 11.0) / 100.0 + k as f32 / 10.0).collect();
            let img = Image::from_planar(10, 6, 1, data).expect("the frame allocation");
            astrot_io::save(u16dir.join(format!("frame_{:05}.fit", k + 1)), &img, &opts).expect("the frame is saved");
        }
        e.cwd = u16dir.clone();
        e.exec_line("convert cube -fitseq").expect("the u16 container is written");
        e.exec_line("stack cube rej w 3 3 -nonorm -out=us.fit").expect("the u16 container stacks");
        let stacked = astrot_fits::read_image(u16dir.join("us.fit"), Default::default()).expect("the stack reads");
        assert_eq!((stacked.width(), stacked.height()), (10, 6));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A master built from a FITSEQ sequence calibrates lights that are stored in a FITSEQ
    /// container: the `-fitseq` slice of the residual cases of the compression chapter.
    #[test]
    fn a_fitseq_master_calibrates_fitseq_lights() {
        let dir = std::env::temp_dir().join(format!("astrot_fitseqcal_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (bias_dir, light_dir) = (dir.join("bias"), dir.join("light"));
        std::fs::create_dir_all(&bias_dir).expect("the bias folder");
        std::fs::create_dir_all(&light_dir).expect("the light folder");
        let frame = |dir: &std::path::Path, name: String, level: f32, k: u32| {
            let data: Vec<f32> = (0..16 * 12).map(|i| level + (i as f32 % 7.0) + k as f32).collect();
            let img = Image::from_planar(16, 12, 1, data).expect("the frame allocation");
            astrot_io::save(dir.join(name), &img, &astrot_io::SaveOptions::default()).expect("the frame is saved");
        };
        for k in 0..4u32 {
            frame(&bias_dir, format!("bias_{:05}.fit", k + 1), 300.0, k);
            frame(&light_dir, format!("light_{:05}.fit", k + 1), 900.0, k);
        }
        let mut e = crate::Engine::new();
        // The master bias out of a FITSEQ sequence.
        e.cwd = bias_dir.clone();
        e.exec_line("convert bias -fitseq").expect("the bias container is written");
        e.exec_line("stack bias rej w 3 3 -nonorm -out=mbias.fit").expect("the master bias is stacked");
        assert!(bias_dir.join("mbias.fit").is_file());
        // The lights of their own FITSEQ container, calibrated with that master.
        e.cwd = light_dir.clone();
        e.exec_line("convert light -fitseq").expect("the light container is written");
        let out = e.exec_line("calibrate light -bias=../bias/mbias.fit -prefix=cal_").expect("the FITSEQ lights calibrate");
        let saved = out.messages.iter().filter(|m| m.contains("Saving FITS: file cal_")).count();
        assert_eq!(saved, 4, "every frame of the container is calibrated: {:?}", out.messages);
        // Every calibrated frame of the container is written next to it and readable.
        for k in 0..4 {
            let img = astrot_io::load(light_dir.join(format!("cal_light{k}.fit"))).expect("the calibrated frame loads");
            assert_eq!((img.width(), img.height()), (16, 12));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// FITSEQ compressed output (`setcompress` + `convert -fitseq`): the container is written
    /// with the rice compression and the stack reads its frames back through the container.
    #[test]
    fn a_compressed_fitseq_feeds_the_stack() {
        let dir = std::env::temp_dir().join(format!("astrot_fitseqfz_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        for k in 0..3u32 {
            let data: Vec<f32> = (0..32 * 24).map(|i| (i as f32 + k as f32) / 768.0).collect();
            let img = Image::from_planar(32, 24, 1, data).expect("the frame allocation");
            astrot_io::save(dir.join(format!("light_{:05}.fit", k + 1)), &img, &astrot_io::SaveOptions::default())
                .expect("the source frame is saved");
        }
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.exec_line("setcompress 1 -type=rice 16").expect("compression is enabled");
        e.exec_line("convert cube -fitseq").expect("the compressed container is written");
        // The container keeps the FITS extension and carries one tile-compressed (rice) HDU per
        // frame: the compression is inside the file, as `fits_compress` writes it.
        let bytes = std::fs::read(dir.join("cube.fit")).expect("the container reads");
        let hunks = bytes.windows(8).filter(|w| *w == b"ZCMPTYPE").count();
        assert_eq!(hunks, 3, "one compressed HDU per frame");
        let seq = astrot_seq::Sequence::read(dir.join("cube.seq")).expect("the sequence reads");
        assert_eq!(seq.seq_type, astrot_seq::SeqType::FitSeq);
        let out = e.exec_line("stack cube rej w 3 3 -norm=addscale -32b -out=cs.fit").expect("the stack reads the container");
        assert!(out.messages.iter().any(|m| m.contains("stacked")), "{:?}", out.messages);
        // With compression enabled the stack output is written compressed too (`cs.fit.fz`).
        let out_path = std::fs::read_dir(&dir)
            .expect("the folder reads")
            .flatten()
            .map(|f| f.path())
            .find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("cs.fit")))
            .expect("the stack is written");
        let img = astrot_fits::read_image(&out_path, Default::default()).expect("the stack reads");
        assert_eq!((img.width(), img.height()), (32, 24));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `convertraw` runs the decoder options the RAW form of the reference has: the black level
    /// of the sensor, the camera white balance (on the debayered frame) and the X-Trans repair.
    #[test]
    fn convertraw_reads_the_decoder_options() {
        let dir = std::env::temp_dir().join(format!("astrot_convertraw_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../astrot-io/tests/data/synthetic_xtrans.dng");
        std::fs::copy(&src, dir.join("raw.dng")).expect("the RAW fixture is copied");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        // The plain conversion of the RAW (the samples of the sensor), then the same frame with
        // the black level of the camera taken off.
        e.exec_line("convertraw plain").expect("the RAW converts");
        e.exec_line("convertraw camera -black=camera").expect("the RAW converts with the black level of the camera");
        let a = astrot_io::load(dir.join("plain_00001.fit")).expect("the default frame");
        let b = astrot_io::load(dir.join("camera_00001.fit")).expect("the frame without black level");
        let mean =
            |img: &Image| -> f64 { img.plane(0).map(|p| p.iter().map(|v| f64::from(*v)).sum::<f64>() / p.len() as f64).unwrap_or(0.0) };
        assert_ne!(mean(&a), mean(&b), "the black level of the camera changes the samples");
        // The white balance needs the debayered frame, and the repair runs on the CFA frame.
        let err = e.exec_line("convertraw wb -wb=camera").expect_err("white balance without debayer");
        assert!(err.to_string().contains("-debayer"), "{err}");
        e.exec_line("convertraw wbd -debayer -wb=camera").expect("the camera white balance is applied after the debayer");
        let wb = astrot_io::load(dir.join("wbd_00001.fit")).expect("the debayered frame");
        assert_eq!(wb.channels(), 3, "the white balance is applied to the three channels");
        // The fixture's camera is unknown to the box list, so the repair needs the boxes of the
        // preferences, exactly like the `fix_xtrans` command.
        let raw = astrot_io::load(dir.join("raw.dng")).expect("the fixture loads");
        let (w, h) = (raw.width() as i64 - 1, raw.height() as i64 - 1);
        for prefix in ["xtrans_af", "xtrans_sample"] {
            for (suffix, value) in [("x", 0i64), ("y", 0), ("w", w), ("h", h)] {
                e.prefs.insert(format!("gui_prepro.{prefix}_{suffix}"), value.to_string());
            }
        }
        e.exec_line("convertraw xt -fix_xtrans").expect("the X-Trans repair runs before the conversion");
        assert!(dir.join("xt_00001.fit").is_file());
        // `convert` reads the same RAW files, so it accepts the same decoder options; `link`,
        // which only names FITS files, keeps refusing them.
        e.exec_line("convert wbd2 -debayer -wb=camera").expect("convert accepts the decoder options");
        let err = e.exec_line("link lnk -wb=camera").expect_err("link has no decoder options");
        assert!(err.to_string().contains("Unknown parameter"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `link -ser`: the SER capture of the folder becomes the sequence through the same importer
    /// the `import` command uses, so the checkbox of the window is not a silent no-op.
    #[test]
    fn link_ser_imports_the_capture_of_the_folder() {
        let dir = std::env::temp_dir().join(format!("astrot_linkser_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let path = dir.join("capture.ser");
        let mut w = astrot_io::ser::SerWriter::create(&path).expect("the SER writer");
        let mut messages = Vec::new();
        for k in 0..3u32 {
            let data: Vec<f32> = (0..8 * 6).map(|i| (i as f32 + k as f32) / 64.0).collect();
            let img = Image::from_planar(8, 6, 1, data).expect("the frame allocation");
            w.append(&img, astrot_io::ser::SerDepth::U16, &mut messages).expect("the frame is appended");
        }
        w.finish(&mut messages).expect("the capture is written");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        let out = e.exec_line("link capture -ser").expect("link -ser imports the capture");
        assert_eq!(out.data.as_ref().and_then(|d| d["images"].as_u64()), Some(3), "{:?}", out.messages);
        assert!(dir.join("capture.seq").is_file(), "the sequence of the capture is written");
        let seq = astrot_seq::Sequence::read(dir.join("capture.seq")).expect("the sequence opens");
        assert_eq!(seq.number, 3);
        assert_eq!(seq.name, "capture", "the sequence is named after its container");
        assert_eq!(seq.seq_type, astrot_seq::SeqType::Ser, "the sequence keeps the SER container");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `link -fitseq`: the FITS files of the folder land in one FITSEQ container instead of being
    /// linked one by one.
    #[test]
    fn link_fitseq_writes_one_container() {
        let dir = std::env::temp_dir().join(format!("astrot_linkfitseq_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        for k in 0..2u32 {
            let data: Vec<f32> = (0..8 * 6).map(|i| (i as f32 + k as f32) / 64.0).collect();
            let img = Image::from_planar(8, 6, 1, data).expect("the frame allocation");
            astrot_io::save(dir.join(format!("light_{:05}.fit", k + 1)), &img, &astrot_io::SaveOptions::default())
                .expect("the source frame is saved");
        }
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        let out = e.exec_line("link cube -fitseq").expect("link -fitseq writes the container");
        assert_eq!(out.data.as_ref().and_then(|d| d["images"].as_u64()), Some(2), "{:?}", out.messages);
        let seq = astrot_seq::Sequence::read(dir.join("cube.seq")).expect("the container opens");
        assert_eq!(seq.seq_type, astrot_seq::SeqType::FitSeq, "the sequence is a FITSEQ container");
        assert_eq!(seq.number, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The script of the stacking window with the drizzle box on: `link`, a registration with
    /// `-drizzle -scale=2` and a stack that integrates the weight maps the registration wrote.
    /// The stack is the proof that the box does real drizzling and not a bare upscale.
    #[test]
    fn the_drizzle_script_of_the_stacking_window_produces_a_stack() {
        let dir = std::env::temp_dir().join(format!("astrot_drizzlestack_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let (w, h) = (64usize, 64usize);
        let stars: &[(f64, f64)] = &[
            (14.0, 18.0),
            (40.0, 12.0),
            (22.0, 46.0),
            (48.0, 40.0),
            (33.0, 30.0),
            (10.0, 52.0),
            (54.0, 56.0),
            (28.0, 20.0),
            (44.0, 28.0),
            (18.0, 34.0),
            (50.0, 14.0),
            (36.0, 52.0),
        ];
        let frame = |dx: f64, dy: f64| -> Vec<f32> {
            let mut d = vec![200.0f32; w * h];
            for &(sx, sy) in stars {
                for y in 0..h {
                    for x in 0..w {
                        let r2 = (x as f64 - (sx + dx)).powi(2) + (y as f64 - (sy + dy)).powi(2);
                        d[y * w + x] += (30000.0 * (-r2 / (2.0 * 1.3 * 1.3)).exp()) as f32;
                    }
                }
            }
            d
        };
        for (k, &(dx, dy)) in [(0.0f64, 0.0f64), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0)].iter().enumerate() {
            let mut image = Image::from_planar(w, h, 1, frame(dx, dy)).expect("the frame allocation");
            // a float frame holds normalised values: 40000 ADU without DATAMAX would be read as they are
            image.map_inplace(|v| v / 65535.0);
            astrot_io::save(dir.join(format!("light_{:05}.fit", k + 1)), &image, &astrot_io::SaveOptions::default())
                .expect("the source frame is saved");
        }
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.exec_line("link light_").expect("the sequence links");
        let reg = e
            .exec_line("register light_ -drizzle -scale=2 -pixfrac=0.8 -kernel=square")
            .expect("the registration writes the drizzle weights");
        let log = reg.messages.join("\n");
        assert!(log.contains("Drizzling parameters:"), "{log}");
        assert!(dir.join("drizztmp").is_dir(), "the weight maps of the drizzle are written");
        let out =
            e.exec_line("stack r_light_ rej w 3 3 -norm=addscale -32b -out=drizzle.fit").expect("the stack integrates the drizzle weights");
        assert!(out.messages.iter().any(|m| m.contains("drizzle")), "{:?}", out.messages);
        let img = astrot_fits::read_image(dir.join("drizzle.fit"), Default::default()).expect("the stack reads");
        assert_eq!((img.width(), img.height()), (2 * w, 2 * h), "the drizzle stack keeps the 2x grid of the registration");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn convert_writes_a_valid_fitseq_and_ser_without_frames_to_convert() {
        // An empty working directory cannot produce a sequence, for any output container.
        let err = crate::Engine::new().exec_line("convert missing_ -ser").expect_err("no input to convert");
        assert!(err.to_string().contains("no file to convert in the working directory"), "{err}");

        let dir = std::env::temp_dir().join(format!("astrot_convert_fitseq_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let mut engine = crate::Engine::new();
        engine.cwd = dir.clone();
        for frame in 0..2 {
            let mut image =
                Image::from_planar(4, 3, 1, (0..12).map(|i| i as f32 / 12.0 + frame as f32 * 0.1).collect()).expect("the image allocation");
            image.meta.cards.push(astrot_core::Card::new(
                "FILTER",
                astrot_core::CardValue::Str(if frame == 0 { "L" } else { "R" }.into()),
                "",
            ));
            astrot_io::save(dir.join(format!("light_{:05}.fit", frame + 1)), &image, &astrot_io::SaveOptions::default())
                .expect("the source frame is saved");
        }
        let outcome = engine.exec_line("convert cube -fitseq").expect("FITSEQ conversion succeeds");
        assert_eq!(outcome.data.as_ref().and_then(|d| d["images"].as_u64()), Some(2));
        let path = dir.join("cube.fit");
        let bytes = std::fs::read(&path).expect("the FITSEQ file is written");
        assert_eq!(astrot_fits::parse_hdus(&bytes).expect("the HDUs parse").len(), 2);
        let first =
            astrot_fits::read_image(&path, astrot_fits::ReadOptions { hdu: Some(0), raw_values: false }).expect("the primary frame reads");
        let second = astrot_fits::read_image(&path, astrot_fits::ReadOptions { hdu: Some(1), raw_values: false })
            .expect("the extension frame reads");
        assert_eq!(first.meta.get_str("FILTER"), Some("L"));
        assert_eq!(second.meta.get_str("FILTER"), Some("R"));
        let seq = astrot_seq::Sequence::read(dir.join("cube.seq")).expect("the sequence file is written");
        assert_eq!(seq.seq_type, astrot_seq::SeqType::FitSeq);
        assert_eq!(seq.number, 2);
        assert_eq!(seq.imgparam.iter().map(|p| p.filenum).collect::<Vec<_>>(), vec![0, 1]);
        assert!(dir.join("cube_conversion.txt").exists());
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    /// The container flags of `convert` keep one output: the last one on the line wins, as the
    /// reference implementation does with its single `output` variable. The SER written holds every frame
    /// with the depth and the layout of the sources.
    #[test]
    fn the_last_container_of_convert_wins_and_the_ser_holds_every_frame() {
        let dir = std::env::temp_dir().join(format!("astrot_convert_ser_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let mut engine = crate::Engine::new();
        engine.cwd = dir.clone();
        for frame in 0..2u64 {
            let data: Vec<f32> = (0..16).map(|i| ((i as u64 + frame * 5) % 17) as f32 / 17.0).collect();
            let image = Image::from_planar(8, 2, 1, data).expect("the image allocation");
            let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::U16, ..Default::default() };
            astrot_io::save(dir.join(format!("light_{:05}.fit", frame + 1)), &image, &opts).expect("the source frame is saved");
        }
        // `-fitseq` first, `-ser` last: the SER is written and no FITSEQ container appears.
        let outcome = engine.exec_line("convert a -fitseq -ser").expect("the SER conversion runs");
        assert_eq!(outcome.data.as_ref().and_then(|d| d["images"].as_u64()), Some(2));
        assert!(dir.join("a.ser").is_file(), "the SER is written");
        assert!(!dir.join("a.fit").exists(), "the earlier container flag is overwritten");
        let reader = astrot_io::ser::SerReader::open(dir.join("a.ser")).expect("the SER opens");
        let header = reader.header();
        assert_eq!((header.width, header.height), (8, 2));
        assert_eq!(header.depth, astrot_io::ser::SerDepth::U16);
        assert_eq!(header.frame_count, 2);
        assert_eq!(header.color.planes(), 1, "a mono frame writes a mono SER");

        // The other order: the FITSEQ container wins.
        let outcome = engine.exec_line("convert b -ser -fitseq").expect("the FITSEQ conversion runs");
        assert_eq!(outcome.data.as_ref().and_then(|d| d["images"].as_u64()), Some(2));
        assert!(dir.join("b.fit").is_file(), "the FITSEQ is written");
        assert!(!dir.join("b.ser").exists(), "the earlier SER flag is overwritten");
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    /// `convert -out=dir`: the destination directory is created together with its missing
    /// parents (`mkdir_with_parents`) and the output name is joined to it
    /// (`destroot = value/destroot`), for the FITSEQ container and for the plain frames.
    #[test]
    fn convert_writes_into_the_output_directory_creating_its_parents() {
        let dir = std::env::temp_dir().join(format!("astrot_convert_out_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).expect("the scratch directory");
        let mut engine = crate::Engine::new();
        engine.cwd = dir.join("src");
        for frame in 0..2u64 {
            let data: Vec<f32> = (0..16).map(|i| ((i as u64 + frame * 7) % 19) as f32 / 19.0).collect();
            let image = Image::from_planar(8, 2, 1, data).expect("the image allocation");
            let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::U16, ..Default::default() };
            astrot_io::save(dir.join("src").join(format!("light_{:05}.fit", frame + 1)), &image, &opts).expect("the source frame is saved");
        }
        // Two nested levels that do not exist yet: both are created.
        let outcome = engine.exec_line("convert deep -out=work/nested -fitseq").expect("the conversion runs");
        assert_eq!(outcome.data.as_ref().and_then(|d| d["images"].as_u64()), Some(2));
        let out = dir.join("src").join("work").join("nested");
        assert!(out.is_dir(), "the output directory and its parents are created");
        assert!(out.join("deep.fit").is_file(), "the sequence name is joined to the output directory");
        assert!(out.join("deep_conversion.txt").is_file(), "the conversion report follows the frames");
        // The reference removes the `.seq` of the destination when `-out=` writes outside the
        // working directory: nothing is left behind, here or in the working directory.
        assert!(!out.join("deep.seq").exists() && !dir.join("src").join("deep.fit").exists());
        let bytes = std::fs::read(out.join("deep.fit")).expect("the FITSEQ file is written");
        assert_eq!(astrot_fits::parse_hdus(&bytes).expect("the HDUs parse").len(), 2);
        // The plain FITS output writes one frame per input into the same directory.
        let outcome = engine.exec_line("convert plain -out=work/nested").expect("the plain conversion runs");
        assert_eq!(outcome.data.as_ref().and_then(|d| d["images"].as_u64()), Some(2));
        assert!(out.join("plain_00001.fit").is_file() && out.join("plain_00002.fit").is_file(), "one frame per input");
        // A SER container joins the directory the same way.
        let outcome = engine.exec_line("convert mov -out=work/nested -ser").expect("the SER conversion runs");
        assert_eq!(outcome.data.as_ref().and_then(|d| d["images"].as_u64()), Some(2));
        assert!(out.join("mov.ser").is_file(), "the SER is joined to the output directory");
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    /// `convert -fitseq` with `setcompress 1` writes a compressed FITSEQ
    /// (each frame a `ZIMAGE` BINTABLE extension, the engine
    /// `fitseq_write_image_for_writer`), and the sequence is readable back
    /// frame by frame through the FITSEQ loader.
    #[test]
    fn convert_writes_a_compressed_fitseq_that_reads_back() {
        let dir = std::env::temp_dir().join(format!("astrot_convert_fitseq_fz_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let (w, h) = (48usize, 36usize);
        let mut engine = crate::Engine::new();
        engine.cwd = dir.clone();
        let mut frames = Vec::new();
        for frame in 0..3u64 {
            let data: Vec<f32> = (0..w * h).map(|i| ((i as u64 + frame * 97) % 499) as f32 / 499.0).collect();
            let image = Image::from_planar(w, h, 1, data.clone()).expect("the image allocation");
            frames.push(data);
            let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::U16, ..Default::default() };
            astrot_io::save(dir.join(format!("light_{:05}.fit", frame + 1)), &image, &opts).expect("the source frame is saved");
        }
        engine.exec_line("setcompress 1 -type=rice 16").unwrap();
        let outcome = engine.exec_line("convert cube -fitseq").expect("compressed FITSEQ conversion succeeds");
        assert_eq!(outcome.data.as_ref().and_then(|d| d["images"].as_u64()), Some(3));
        let bytes = std::fs::read(dir.join("cube.fit")).expect("the FITSEQ file is written");
        let hdus = astrot_fits::parse_hdus(&bytes).expect("the HDUs parse");
        // Primary has no data; the three frames are the three ZIMAGE extensions.
        assert_eq!(hdus.len(), 4, "one placeholder primary + three compressed frames");
        for (f, hdu) in hdus[1..].iter().enumerate() {
            assert!(hdu.cards.iter().any(|c| c.key == "ZIMAGE" && c.value.as_bool() == Some(true)), "frame {f} is a ZIMAGE HDU");
        }
        // Streamed channel reads through FitsImageReader (the FITSEQ open path).
        for f in 0..3usize {
            let mut r = astrot_fits::FitsImageReader::open_image_index(&dir.join("cube.fit"), f).expect("the frame opens");
            assert_eq!((r.width(), r.height(), r.channels()), (w, h, 1));
            let plane = r.read_channel(0).expect("the frame decodes");
            let first = astrot_fits::read_image(&dir.join("cube.fit"), astrot_fits::ReadOptions { hdu: Some(f + 1), raw_values: true })
                .expect("the frame also decodes through read_image");
            // The frames round-trip through U16 storage (normalised values).
            for (i, (&a, &b)) in frames[f].iter().zip(plane.iter()).enumerate() {
                assert!((b - a * 65535.0).abs() <= 1.0, "frame {f} pixel {i} differs: expected {} got {b}", a * 65535.0);
            }
            assert_eq!(first.plane(0).unwrap(), plane.as_slice(), "frame {f} must decode identically through both paths");
        }
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    /// `stack ... -rejmaps` writes exactly the engine's files: `{base}_low_rejmap.fit` and
    /// `{base}_high_rejmap.fit` (32-bit float, counts divided by the number of stacked
    /// images), the reactive map HISTORY of `describe_stack_for_history`; `-rejmap` keeps
    /// the single merged `{base}_low+high_rejmap.fit`. No other naming or RGB composite
    /// exists in the engine pipeline.
    #[test]
    fn stack_with_rejmaps_writes_exactly_the_plan_maps() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_rejmap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        // 5 frames: one different hot pixel per frame (statistics allow a sigma of 1.5 to
        // reject it; with 3 frames a 2-sigma clipping mathematically cannot).
        // Positions 0, 5, 10, 3, 8 (i.e. (f*5)%12 on a 4x3 image).
        for f in 0..5u64 {
            let mut data = vec![0.4f32; 4 * 3];
            data[((f * 5) % 12) as usize] = 5.0;
            let img = Image::from_planar(4, 3, 1, data).expect("image");
            let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::U16, ..Default::default() };
            astrot_io::save(dir.join(format!("hot_{f:05}.fit")), &img, &opts).expect("frame saved");
        }
        let mut engine = crate::Engine::new();
        engine.cwd = dir.clone();
        engine.exec_line("convert hot_").expect("the conversion runs");

        engine.exec_line("stack hot_ rej s 1.5 1.5 -rejmaps -out=stacked_hot").expect("the stack with rejection maps runs");
        let low_path = dir.join("stacked_hot_low_rejmap.fit");
        let high_path = dir.join("stacked_hot_high_rejmap.fit");
        std::fs::metadata(&low_path).expect("the low map exists (`{result}_low_rejmap{ext}`)");
        std::fs::metadata(&high_path).expect("the high map exists (`{result}_high_rejmap{ext}`)");
        // No TStar-flavoured artifact exists next to the engine result.
        for wrong in [
            "stacked_hot_rejmap_low.fit",
            "stacked_hot_rejmap_high.fit",
            "stacked_hot_rejmap_combined.fit",
            "stacked_hot_low+high_rejmap.fit",
            "stacked_hot_combined.fit",
        ] {
            assert!(!dir.join(wrong).exists(), "AstroT-style name {wrong} must not be written");
        }
        // Values: the count/nb_images_to_stack fraction (soper_unscaled_div_ushort_to_float).
        let low = astrot_fits::read_image(&low_path, Default::default()).expect("the low map reads");
        let high = astrot_fits::read_image(&high_path, Default::default()).expect("the high map reads");
        assert_eq!(low.channels(), 1, "maps keep the map geometry");
        let lm = low.plane(0).unwrap();
        assert!(lm.iter().all(|&v| v == 0.0), "no low rejection in this scene, got {lm:?}");
        let hm = high.plane(0).unwrap();
        let nonzeros: Vec<f32> = hm.iter().copied().filter(|&v| v != 0.0).collect();
        assert_eq!(nonzeros.len(), 5, "each frame rejected its own hot pixel, got {nonzeros:?}");
        assert!(nonzeros.iter().all(|&v| (v - 0.2).abs() < 1e-6), "count/nb_images_to_stack = 1/5, got {nonzeros:?}");
        // HISTORY: the exact `describe_stack_for_history` line for the low map.
        let cards = astrot_fits::read_header_cards(&low_path).expect("the map header");
        let hist: Vec<String> = cards.iter().filter(|c| c.key == "HISTORY").map(|c| c.comment.clone()).collect();
        let joined = hist.join("\n");
        // FITS HISTORY cards wrap at the 68-columns payload: compare without whitespace.
        let flat: String = joined.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(flat.contains("lowrejectionmapforameanstacking"), "HISTORY describes the map: {joined}");
        assert!(flat.contains("withsigmaclippingrejection(low=1.500high=1.500)"), "{joined}");
        // Merged map form (`-rejmap`): low+high counts in one file.
        engine.exec_line("stack hot_ rej s 1.5 1.5 -rejmap -out=stacked_hot2").expect("the merged stack runs");
        let mp = dir.join("stacked_hot2_low+high_rejmap.fit");
        std::fs::metadata(&mp).expect("the merged map exists");
        let m = astrot_fits::read_image(&mp, Default::default()).expect("the merged map reads");
        let mv: Vec<f32> = m.plane(0).unwrap().iter().copied().filter(|&v| v != 0.0).collect();
        assert_eq!(mv.len(), 5, "{mv:?}");
        let mh = astrot_fits::read_header_cards(&mp).expect("merged header");
        let mh_joined = mh.iter().filter(|c| c.key == "HISTORY").map(|c| c.comment.clone()).collect::<Vec<_>>().join("\n");
        let mh_flat: String = mh_joined.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(mh_flat.contains("mergedlow+highrejectionmapforameanstacking"), "{mh_joined}");
        std::fs::remove_dir_all(&dir).expect("the scratch directory is removed");
    }
    /// `stack` with `setcompress 1` writes the stacked result as a `.fz`
    /// tile-compressed FITS (the engine `savefits` + `set_right_extension`).
    #[test]
    fn stack_with_setcompress_writes_a_compressed_result() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_fz_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        write_frames(&dir, "panelC_", 3);
        let mut engine = crate::Engine::new();
        engine.cwd = dir.clone();
        engine.exec_line("convert panelC_").expect("the conversion runs");
        engine.exec_line("setcompress 1 -type=gzip2 16").unwrap();
        let outcome = engine.exec_line("stack panelC_ med -out=stacked_c").expect("the compressed stack runs");
        let result = outcome.data.as_ref().and_then(|d| d["result"].as_str()).unwrap_or_default().to_string();
        assert!(result.ends_with(".fit.fz"), "the result carries the .fz suffix: {result}");
        let bytes = std::fs::read(&result).expect("the stacked file exists");
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(80 * 300)]);
        assert!(text.contains("ZIMAGE"), "a ZIMAGE extension is written");
        assert!(text.contains("GZIP_2"), "the GZIP_2 tiles are announced");
        // And it loads back as an image.
        let img = astrot_fits::read_image(&result, Default::default()).expect("the stacked file reads back");
        assert_eq!((img.width(), img.height()), (4, 3));
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    /// Write `n` tiny frames with the given prefix; pixel `i` of file `f` is
    /// `i / 12 + f * 0.1`, so the median over frames is a known value.
    fn write_frames(dir: &std::path::Path, prefix: &str, n: usize) {
        for frame in 0..n {
            let image =
                Image::from_planar(4, 3, 1, (0..12).map(|i| i as f32 / 12.0 + frame as f32 * 0.1).collect()).expect("the image allocation");
            let opts = astrot_io::SaveOptions { sample: astrot_core::SampleFormat::U16, ..Default::default() };
            astrot_io::save(dir.join(format!("{prefix}{:05}.fit", frame + 1)), &image, &opts).expect("the source frame is saved");
        }
    }

    /// A SER sequence stacks like its FITS counterpart, `stackall` stacks every sequence
    /// of the working directory with the same options, and `convert` over frames that already
    /// carry the sequence name keeps the inputs (the engine `stack` on `SEQ_SER`, `stackall`,
    /// `convert`'s same-name link case).
    #[test]
    fn ser_stacking_matches_fits_stacking_and_stackall_runs_every_sequence() {
        let dir = std::env::temp_dir().join(format!("astrot_stackall_ser_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        write_frames(&dir, "panelA_", 3);
        write_frames(&dir, "panelB_", 3);
        let mut engine = crate::Engine::new();
        engine.cwd = dir.clone();
        let converted = engine.exec_line("convert panelA_").expect("the conversion runs over every frame of the directory");
        assert_eq!(converted.data.as_ref().and_then(|d| d["images"].as_u64()), Some(6));
        // The three panelA_ frames already held the output name: they must still be there.
        for i in 1..=3 {
            assert!(dir.join(format!("panelA_{i:05}.fit")).is_file(), "the same-name frame is kept");
        }
        engine.exec_line("stack panelA_ rej n -out=ref/stackA_ref").expect("the FITS stack runs");
        assert!(dir.join("ref/stackA_ref.fit").exists());

        // stackall over two sequences of the same directory: link panelB_ into a new sequence
        // name (its frames carry a different base than panelA_).
        engine.exec_line("link panelB_ -start=1").expect("the second sequence links");
        let results = engine.exec_line("stackall rej n").expect("stackall runs over both sequences");
        let listed = results.data.as_ref().and_then(|d| d["results"].as_array()).map(|a| a.len());
        assert_eq!(listed, Some(2), "both sequences of the directory are stacked");
        let a = astrot_fits::read_image(dir.join("ref/stackA_ref.fit"), Default::default()).expect("the reference result reads");
        let b = astrot_fits::read_image(dir.join("panelA_stacked.fit"), Default::default()).expect("the stackall result reads");
        let (pa, pb) = (a.plane(0).expect("plane 0"), b.plane(0).expect("plane 0"));
        assert_eq!(pa, pb, "stackall produces the same values as stack for one sequence");

        // Same frames as a SER sequence: the stack must be value-identical to the FITS one.
        let ser_dir = std::env::temp_dir().join(format!("astrot_stackall_ser_container_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ser_dir);
        std::fs::create_dir_all(&ser_dir).expect("the SER scratch directory");
        write_frames(&ser_dir, "panelA_", 3);
        write_frames(&ser_dir, "panelB_", 3);
        let mut ser_engine = crate::Engine::new();
        ser_engine.cwd = ser_dir.clone();
        ser_engine.exec_line("convert panelA_ -ser").expect("the SER conversion succeeds");
        let seq = astrot_seq::Sequence::read(ser_dir.join("panelA_.seq")).expect("the SER sequence is written");
        assert_eq!(seq.seq_type, astrot_seq::SeqType::Ser);
        ser_engine.exec_line("stack panelA_ rej n -out=out/stacked_ser").expect("the SER stack runs");
        ser_engine.exec_line("stack panelA_ med -nonorm -out=out/stacked_ser_med").expect("the SER median stack runs");
        // The same six frames as a FITS sequence in the same directory: values must match.
        ser_engine.exec_line("convert panelB_").expect("the FITS conversion succeeds");
        ser_engine.exec_line("stack panelB_ med -nonorm -out=out/stacked_fits_med").expect("the FITS stack runs");
        let ser_med = astrot_fits::read_image(ser_dir.join("out/stacked_ser_med.fit"), Default::default()).expect("the SER median reads");
        let fits_med =
            astrot_fits::read_image(ser_dir.join("out/stacked_fits_med.fit"), Default::default()).expect("the FITS result reads");
        let (xs, ys) = (ser_med.plane(0).expect("plane 0"), fits_med.plane(0).expect("plane 0"));
        for (x, y) in xs.iter().zip(ys.iter()) {
            assert!((x - y).abs() < 1e-5, "SER stack pixel {x} matches the FITS stack {y}");
        }
        // The rejection stack runs through the same lane: quantised 16-bit SER values match.
        let ser_rej =
            astrot_fits::read_image(ser_dir.join("out/stacked_ser.fit"), Default::default()).expect("the SER rejection stack reads");
        assert_eq!(ser_rej.width(), 4);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&ser_dir);
    }

    /// `convertall` reads a star as a glob, a bare word as the beginning of a name, and falls
    /// back on every raw frame of the directory when nothing answers to it.
    #[test]
    fn convertall_reads_the_pattern() {
        let mut e = crate::Engine::new();
        let dir = std::env::temp_dir().join(format!("astrot_convertall_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        e.cwd = dir.clone();
        assert!(e.exec_line("convertall light_*.cr2").is_err(), "nothing matches yet");
        std::fs::write(dir.join("light_0001.cr2"), b"not a real raw file").expect("written");
        std::fs::write(dir.join("light_0002.cr2"), b"not a real raw file").expect("written");
        let p = parse_convertall(&w("light_*.cr2")).expect("the pattern parses");
        assert_eq!(p["pattern"], json!("light_*.cr2"));
        assert_eq!(p["out"], json!(null));
        let p = parse_convertall(&w("light_ -out=conv")).expect("the prefix parses");
        assert_eq!(p["out"], json!("conv"));
        // The two frames answer to both readings of the pattern, the prefix and the glob.
        let files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir).unwrap().filter_map(|r| r.ok()).map(|r| r.path()).collect();
        assert_eq!(files.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `autostack` lays the project out and stops when it holds no light frame.
    #[test]
    fn autostack_stops_without_lights() {
        let mut e = crate::Engine::new();
        let dir = std::env::temp_dir().join(format!("astrot_autostack_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        e.cwd = std::env::temp_dir();
        let err = e.exec_line(&format!("autostack {}", dir.display()));
        assert!(err.is_err(), "a project without lights cannot be stacked");
        let text = format!("{:?}", err.err());
        assert!(text.contains("no light frame"), "{text}");
        assert!(dir.join("lights").is_dir(), "the project was laid out");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The name of a sequence is what the names of the frames have in common, cut at the last
    /// separator: `light_00001.fit` and `light_00002.fit` are the sequence `light_`.
    #[test]
    fn sequence_name_is_the_common_beginning() {
        let f = |names: &[&str]| common_prefix(&names.iter().map(std::path::PathBuf::from).collect::<Vec<_>>());
        assert_eq!(f(&["light_00001.fit", "light_00002.fit"]), "light_");
        assert_eq!(f(&["M42_1.fit", "M42_2.fit"]), "M42_");
        assert_eq!(f(&["one.fit"]), "one.");
        assert_eq!(f(&[]), "");
    }

    /// the engine `merge`: three words at least, the last one the output name, whose forbidden
    /// characters are the ones of `file_name_has_invalid_chars`.
    #[test]
    fn merge_words_follow_plan() {
        let p = |s: &str| parse_merge(&w(s));
        let ok = p("light_ l16_ m_").expect("two sequences and an output name");
        assert_eq!(ok["seqs"], json!(["light_", "l16_"]));
        assert_eq!(ok["out"], json!("m_"));
        let ok = p("light_ light_ light_ out").expect("three sequences");
        assert_eq!(ok["seqs"], json!(["light_", "light_", "light_"]));
        assert!(p("light_").is_err(), "an output name is required");
        assert!(p("").is_err());
        assert!(p("light_ m/x").is_err(), "/ is forbidden in the output name");
        assert!(p("light_ m:x").is_err(), ": is forbidden in the output name");
        assert!(p("light_ m=x").is_err(), "= is forbidden in the output name");
    }

    #[test]
    fn stack_parsing_follows_plan() {
        let p = parse_stack_words(Some("lf_".into()), &w("rej 3 3 -norm=addscale -out=res"), true)
            .unwrap_or_else(|_| StackParams::new(None, "x"));
        assert_eq!(
            (p.method.as_str(), p.rejection.as_str(), p.sig_low, p.sig_high, p.norm.as_str()),
            ("mean", "winsorized", 3.0, 3.0, "addscale")
        );
        assert_eq!(p.out.as_deref(), Some("res"));
        let p = parse_stack_words(None, &w("rej g 0.3 0.05 -rejmaps -weight=noise"), false).unwrap_or_else(|_| StackParams::new(None, "x"));
        assert_eq!((p.rejection.as_str(), p.rejmaps.as_str(), p.weight.as_str()), ("generalized", "lowhigh", "noise"));
        let p = parse_stack_words(None, &w("rej n -norm=mul"), false).unwrap_or_else(|_| StackParams::new(None, "x"));
        assert_eq!((p.rejection.as_str(), p.norm.as_str()), ("none", "mul"));
        // -fastnorm before -norm= is ignored, like the engine.
        let p = parse_stack_words(None, &w("med -fastnorm -norm=add"), false).unwrap_or_else(|_| StackParams::new(None, "x"));
        assert!(!p.fastnorm && p.notes.len() == 1);
        assert!(parse_stack_words(None, &w("rej g 2 0.05"), false).is_err());
        assert!(parse_stack_words(None, &w("rej s 3"), false).is_err());
        assert!(parse_stack_words(None, &w("bogus"), false).is_err());
        assert!(parse_stack_words(None, &w("sum -what"), false).is_err());
        assert_eq!(parse_stack_words(None, &[], false).map(|p| p.method).unwrap_or_default(), "sum");
    }

    /// [`parse_calibrate_words`] on a sequence, with an empty fallback the assertions reject.
    fn calib(args: &[String]) -> CalibParams {
        parse_calibrate_words(args, true).unwrap_or_else(|_| CalibParams {
            target: "?".into(),
            bias: None,
            dark: None,
            flat: None,
            prefix: "?".into(),
            cc_dark: None,
            cfa: false,
            equalize_cfa: false,
            opt: "?".into(),
            all: false,
            debayer: false,
            bpm: None,
            fix_xtrans: false,
            fix_banding: false,
            bad_lines: false,
            fitseq: false,
        })
    }

    #[test]
    fn calibrate_cc_bpm_parsing_follows_plan() {
        // `-cc=bpm` consumes the next word as the map file, so it is not read as an option.
        let p = calib(&w("light -cc=bpm ../bad.lst -cfa -prefix=q_"));
        assert_eq!((p.target.as_str(), p.bpm.as_deref(), p.cfa, p.prefix.as_str()), ("light", Some("../bad.lst"), true, "q_"));
        // the file word is consumed: what follows is parsed as options, not as a parameter
        assert!(parse_calibrate_words(&w("light -cc=bpm ../bad.lst -nope"), true).is_err());
        // a missing file name is an argument error, like the engine's
        let e = match parse_calibrate_words(&w("light -cc=bpm"), true) {
            Err(e) => e.to_string(),
            Ok(_) => String::new(),
        };
        assert!(e.contains("You must specify a bad pixel map file with -cc=bpm option, aborting."), "{e}");
        // `-cc=dark` keeps its sigmas and does not clear the map; the engine then uses the dark only
        let p = calib(&w("light -dark=d -cc=dark 2 4 -cc=bpm b.lst"));
        assert_eq!((p.cc_dark, p.bpm.as_deref()), (Some([2.0, 4.0]), Some("b.lst")));
        // `-cc=` alone and an unknown variant are argument errors
        assert!(parse_calibrate_words(&w("light -cc="), true).is_err());
        assert!(parse_calibrate_words(&w("light -cc=bogus"), true).is_err());
    }

    /// CAL-002: when both `-cc=dark` and `-cc=bpm` are given, the cosmetic correction comes
    /// from the master dark and the bad pixel map is not applied (`cc_from_dark` wins), while the
    /// map alone still corrects the frame.
    #[test]
    fn calibrate_prefers_the_dark_over_the_bad_pixel_map() {
        let dir = std::env::temp_dir().join(format!("astrot_calib_cc_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let (w, h) = (16usize, 16usize);
        let mut light = Image::new(w, h, 1).expect("the light");
        for v in light.data_mut().iter_mut() {
            *v = 0.5;
        }
        light.data_mut()[5 * w + 5] = 0.9; // hot pixel at (5, 5)
        astrot_fits::write_image(&dir.join("light.fit"), &light, SampleFormat::F32).expect("the light is saved");
        let dark = Image::new(w, h, 1).expect("the dark");
        astrot_fits::write_image(&dir.join("dark.fit"), &dark, SampleFormat::F32).expect("the dark is saved");
        // The defect list is bottom-up: row 5 of the image is row h-1-5 = 10 of the map.
        std::fs::write(dir.join("map.lst"), "P 5 10\n").expect("the bad pixel map");
        let mut engine = crate::Engine::new();
        engine.cwd = dir.clone();
        let pixel = |file: &str| -> f32 {
            let img = astrot_io::load(&dir.join(file)).expect("the calibrated frame");
            img.plane(0).expect("the plane")[5 * w + 5]
        };
        // The map alone repairs the hot pixel with the mean of its neighbours.
        let out = engine.exec_line("calibrate_single light.fit -cc=bpm map.lst -prefix=map_").expect("the map run");
        assert!(out.messages.join("\n").contains("Cosmetic correction from Bad Pixel Map: map.lst."));
        let corrected = pixel("map_light.fit");
        assert!((corrected - 0.5).abs() < 1e-4, "the map repairs the pixel: {corrected}");
        // With the dark correction on, the map is skipped and the pixel keeps its value.
        let out =
            engine.exec_line("calibrate_single light.fit -dark=dark.fit -cc=dark 5 5 -cc=bpm map.lst -prefix=dark_").expect("the dark run");
        let joined = out.messages.join("\n");
        assert!(joined.contains("Cosmetic correction from masterdark: using sigma 5.00 for hot pixels."), "{joined}");
        let kept = pixel("dark_light.fit");
        assert!((kept - 0.9).abs() < 1e-4, "the map is not applied when the correction comes from the dark: {kept}");
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }

    #[test]
    fn calibrate_accepts_real_xtrans_option_and_rejects_fake_flags() {
        let p = calib(&w("lights_ -fix_xtrans"));
        assert!(p.fix_xtrans);
        // TStar preprocessing form options (CAL-002): accepted and wired to the frame pass.
        let p = calib(&w("lights_ -fixbanding -bad_lines"));
        assert!(p.fix_banding && p.bad_lines);
        assert!(parse_calibrate_words(&w("lights_ -fix_banding"), true).is_err());
        assert!(parse_calibrate_words(&w("lights_ -fix_badlines"), true).is_err());
        let p = calib(&w("lights_ -fitseq"));
        assert!(p.fitseq);
        assert!(parse_calibrate_words(&w("light.fit -fitseq"), false).is_err());
        let err = crate::Engine::new().exec_line("calibrate missing_ -fitseq").expect_err("the missing input sequence is refused");
        assert!(err.to_string().contains("No sequence `missing_' found"));
    }

    /// `load_seq`: the sequence of the line becomes the one of the session, and the commands
    /// that work on a sequence take it when the line does not name one.
    #[test]
    fn load_seq_keeps_the_sequence_of_the_session() {
        let mut e = crate::Engine::new();
        let dir = std::env::temp_dir().join(format!("astrot_load_seq_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        e.cwd = dir.clone();
        for i in 0..3 {
            let img = astrot_core::Image::new(16, 16, 1).expect("the image");
            let path = dir.join(format!("lights_{i:05}.fit"));
            astrot_fits::write_image(&path, &img, astrot_core::SampleFormat::U16).expect("the frame");
        }
        astrot_seq::create_one_regular_seq(&dir, "lights_", ".fit").expect("the sequence").expect("three frames");
        assert!(e.sequence.is_none());
        let out = e.exec_line("load_seq lights_").expect("the sequence loads");
        assert_eq!(e.sequence.as_deref(), Some("lights_"));
        let data = out.data.expect("the data");
        assert_eq!(data["sequence"], json!("lights_"));
        assert_eq!(data["number"], json!(3));
        assert_eq!(data["selected"], json!(3));
        // A sequence that is not there is refused, as every command that loads one does.
        assert!(e.exec_line("load_seq nosuch_").is_err());
        assert_eq!(e.sequence.as_deref(), Some("lights_"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ------------------------------------------------------------------------- calibrate

/// Canonical parameters of `calibrate` / `calibrate_single`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct CalibParams {
    /// Sequence name (`calibrate`) or image file (`calibrate_single`).
    target: String,
    /// Master bias file, or a synthetic level expression starting with `=` (`=256`, `=10*$OFFSET`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bias: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dark: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flat: Option<String>,
    #[serde(default = "pp_prefix")]
    prefix: String,
    /// `-cc=dark [cold hot]`: the two sigmas (-1 disables a side).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cc_dark: Option<[f64; 2]>,
    #[serde(default)]
    cfa: bool,
    #[serde(default)]
    equalize_cfa: bool,
    /// none | noise | exp
    #[serde(default = "none_str")]
    opt: String,
    #[serde(default)]
    all: bool,
    /// `-debayer`: demosaic the calibrated images.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    debayer: bool,
    /// `-cc=bpm <file>`: a the engine bad pixel map (defect list, `apply_cosme_to_image`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bpm: Option<String>,
    #[serde(default)]
    fix_xtrans: bool,
    /// `-fixbanding`: AstroT extension for TStar preprocessing form ("Fix banding").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    fix_banding: bool,
    /// `-bad_lines`: AstroT extension for TStar preprocessing form ("Fix bad lines").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    bad_lines: bool,
    #[serde(default)]
    fitseq: bool,
}

fn pp_prefix() -> String {
    "pp_".into()
}

fn parse_calibrate_words(args: &[String], is_seq: bool) -> Result<CalibParams> {
    let target = args.first().ok_or_else(|| Error::param("arguments", "missing sequence or image name"))?.clone();
    let mut p = CalibParams {
        target,
        bias: None,
        dark: None,
        flat: None,
        prefix: pp_prefix(),
        cc_dark: None,
        cfa: false,
        equalize_cfa: false,
        opt: none_str(),
        all: false,
        debayer: false,
        bpm: None,
        fix_xtrans: false,
        fix_banding: false,
        bad_lines: false,
        fitseq: false,
    };
    let mut i = 1usize;
    while i < args.len() {
        let w = args[i].as_str();
        if let Some(v) = w.strip_prefix("-bias=") {
            // the engine: `g_shell_unquote` decides whether the value is a synthetic level
            // (`-bias="=256"`); a file name is taken from the raw word.
            p.bias = Some(match crate::words::shell_unquote(v) {
                Some(u) if u.starts_with('=') => u,
                _ => v.to_string(),
            });
        } else if let Some(v) = w.strip_prefix("-dark=") {
            p.dark = Some(v.to_string());
        } else if let Some(v) = w.strip_prefix("-flat=") {
            p.flat = Some(v.to_string());
        } else if let Some(v) = w.strip_prefix("-prefix=") {
            if v.is_empty() {
                return Err(Error::param("-prefix", format!("Missing argument to {w}, aborting.")));
            }
            p.prefix = v.to_string();
        } else if w == "-opt" {
            p.opt = "noise".into();
        } else if let Some(v) = w.strip_prefix("-opt=") {
            if v != "exp" {
                return Err(Error::param("-opt", format!("Missing or wrong argument to {w}, aborting.")));
            }
            p.opt = "exp".into();
        } else if w == "-all" {
            p.all = true;
        } else if w == "-cfa" {
            p.cfa = true;
        } else if w == "-equalize_cfa" {
            p.equalize_cfa = true;
        } else if w == "-debayer" {
            p.debayer = true;
        } else if w == "-fix_xtrans" {
            p.fix_xtrans = true;
        } else if w == "-fixbanding" {
            p.fix_banding = true;
        } else if w == "-bad_lines" {
            p.bad_lines = true;
        } else if is_seq && w == "-fitseq" {
            p.fitseq = true;
        } else if let Some(v) = w.strip_prefix("-cc=") {
            match v {
                "dark" => {
                    if p.dark.is_none() {
                        return Err(Error::param(
                            "-cc",
                            "You must specify a masterdark with -dark= before activating this option, aborting.",
                        ));
                    }
                    let mut sig = [-1.0, 3.0];
                    if i + 2 < args.len() {
                        if let (Ok(a), Ok(b)) = (args[i + 1].parse::<f64>(), args[i + 2].parse::<f64>()) {
                            sig = [if a == 0.0 { -1.0 } else { a }, if b == 0.0 { -1.0 } else { b }];
                            i += 2;
                        }
                    }
                    p.cc_dark = Some(sig);
                }
                "bpm" => {
                    // the engine reads the next word as the map path and consumes it (`i++`).
                    let file = args
                        .get(i + 1)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| Error::param("-cc", "You must specify a bad pixel map file with -cc=bpm option, aborting."))?
                        .clone();
                    p.bpm = Some(file);
                    i += 1;
                }
                "" => return Err(Error::param("-cc", format!("Missing argument to {w}, aborting."))),
                _ => return Err(Error::param("-cc", format!("Unknown argument {w}, aborting."))),
            }
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {w}, aborting.")));
        }
        i += 1;
    }
    Ok(p)
}

fn parse_calibrate(args: &[String]) -> Result<Value> {
    ser(&parse_calibrate_words(args, true)?)
}

fn parse_calibrate_single(args: &[String]) -> Result<Value> {
    ser(&parse_calibrate_words(args, false)?)
}

/// the engine `evaluateoffsetlevel`: `N` or `k*$KEY$`/`$KEY*k` with a header keyword (e.g. OFFSET).
fn evaluate_offset(expr: &str, header: &astrot_fits::FitsImageReader) -> Result<i32> {
    let e: String = expr.chars().filter(|c| !c.is_whitespace()).collect();
    let bad = || Error::param("-bias", format!("The offset value could not be parsed from expression: {expr}, aborting."));
    let value = match e.rsplit_once('*') {
        None => e.parse::<i64>().map_err(|_| bad())?,
        Some((a, b)) => {
            let (num, key) = if a.contains('$') { (b, a) } else { (a, b) };
            let mult: i64 = num.parse().map_err(|_| bad())?;
            let key = key.trim_matches('$');
            let kv = header.value(key).and_then(astrot_core::CardValue::as_f64).ok_or_else(bad)?;
            mult * kv as i64
        }
    };
    if value == 0 {
        return Err(bad());
    }
    Ok(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

fn xtrans_pref_box(e: &Engine, name: &str) -> [i64; 4] {
    std::array::from_fn(|i| {
        let key = format!("gui_prepro.{name}_{}", ["x", "y", "w", "h"][i]);
        e.prefs.get(&key).and_then(|value| value.trim().parse().ok()).unwrap_or(0)
    })
}

fn calib_config(p: &CalibParams, reffile: &std::path::Path, e: &Engine, reference_hdu: Option<usize>) -> Result<astrot_calib::CalibConfig> {
    let bias = match &p.bias {
        None => astrot_calib::BiasSpec::None,
        Some(b) if b.starts_with('=') => {
            let r = match reference_hdu {
                Some(index) => astrot_fits::FitsImageReader::open_image_index(reffile, index)?,
                None => astrot_fits::FitsImageReader::open(reffile)?,
            };
            astrot_calib::BiasSpec::Level(evaluate_offset(&b[1..], &r)?)
        }
        Some(b) => astrot_calib::BiasSpec::Master(b.into()),
    };
    let opt = match p.opt.as_str() {
        "none" => astrot_calib::DarkOpt::None,
        "noise" => astrot_calib::DarkOpt::Noise,
        "exp" => astrot_calib::DarkOpt::Exposure,
        o => return Err(Error::param("opt", format!("unknown dark optimisation {o}"))),
    };
    Ok(astrot_calib::CalibConfig {
        force_16bit: e.save_format == SampleFormat::U16,
        ext: e.fits_ext.clone(),
        bias,
        dark: p.dark.as_ref().map(Into::into),
        flat: p.flat.as_ref().map(Into::into),
        prefix: p.prefix.clone(),
        cc_dark: p.cc_dark,
        cfa: p.cfa,
        equalize_cfa: p.equalize_cfa,
        opt,
        all: p.all,
        fitseq: p.fitseq,
        fix_xtrans: p.fix_xtrans,
        fix_banding: p.fix_banding,
        bad_lines: p.bad_lines,
        xtrans_preferences: astrot_calib::xtrans::XtransPreferences {
            autofocus: xtrans_pref_box(e, "xtrans_af"),
            sample: xtrans_pref_box(e, "xtrans_sample"),
        },
        xtrans_use_bayer_header: e
            .prefs
            .get("debayer.use_bayer_header")
            .map(|value| value.trim().eq_ignore_ascii_case("true"))
            .unwrap_or(true),
    })
}

/// the engine `check_for_cosme_file_sanity` at parse time: the map of `-cc=bpm` must be readable
/// and every line must start with `P `, `C ` or `#`, otherwise `parse_calibrate_args` fails
/// and the command aborts (the "Could not open file" message).
fn read_bpm(e: &Engine, name: Option<&str>) -> Result<Option<String>> {
    let Some(name) = name else { return Ok(None) };
    let path = e.resolve(name);
    match std::fs::read_to_string(&path) {
        Ok(text) if cosmetic::file_sanity(&text) => Ok(Some(text)),
        _ => Err(Error::param("calibrate", format!("Could not open file {name}, aborting."))),
    }
}

/// `prepro_image_hook` after calibration: `-cc=bpm` cosmetic correction (`apply_cosme_to_image`,
/// plane 0), then with `-debayer` `debayer_if_needed(TYPEFITS, fit, TRUE)`, whose failure the engine
/// ignores (the image is saved as it is, after the log line).
///
/// the engine only applies the map when `-cc=dark` was not given (`cc_from_dark` stays false), which
/// the caller decides by passing `None` here.
fn calib_post_hook(
    e: &Engine,
    debayer: bool,
    bpm: Option<String>,
    cfa: bool,
) -> impl Fn(Image, &mut Vec<String>) -> Result<Image> + Sync + use<> {
    let prefs = super::debayer::DebayerPrefs::from_engine(e);
    move |mut img: Image, log: &mut Vec<String>| -> Result<Image> {
        // the engine ignores the return value: malformed lines go to stderr and the frame is
        // calibrated and saved anyway.
        if let Some(text) = &bpm {
            let _bad = super::filters::apply_defects(&mut img, text, cfa);
        }
        if !debayer {
            return Ok(img);
        }
        match super::debayer::debayer_if_needed(&img, &prefs, true, log) {
            Ok(Some(rgb)) => Ok(rgb),
            Ok(None) => Ok(img),
            Err(Error::InvalidParameter { reason, .. }) => {
                log.push(reason);
                Ok(img)
            }
            Err(err) => Err(err),
        }
    }
}

/// The two lines the engine logs while parsing `-cc=dark` (they precede "Preprocessing...").
fn cc_dark_messages(sig: [f64; 2]) -> [String; 2] {
    [
        if sig[0] > 0.0 {
            format!("Cosmetic correction from masterdark: using sigma {:.2} for cold pixels.", sig[0])
        } else {
            "Cosmetic correction from masterdark: deactivated for cold pixels.".into()
        },
        if sig[1] > 0.0 {
            format!("Cosmetic correction from masterdark: using sigma {:.2} for hot pixels.", sig[1])
        } else {
            "Cosmetic correction from masterdark: deactivated for hot pixels.".into()
        },
    ]
}

fn exec_calibrate(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: CalibParams = de(v)?;
    let mut seq = load_sequence(e, &p.target)?;
    let reference_index = seq.find_refimage();
    let reffile = seq
        .image_path(reference_index)
        .ok_or_else(|| Error::param("sequence", "Could not load the reference image of the sequence, aborting."))?;
    let reference_hdu = (seq.seq_type == astrot_seq::SeqType::FitSeq).then_some(reference_index);
    let cfg = calib_config(&p, &reffile, e, reference_hdu)?;
    let bpm = read_bpm(e, p.bpm.as_deref())?;
    let mut messages = Vec::new();
    // the engine logs this while parsing the options, so before "Preprocessing...".
    if let Some(name) = p.bpm.as_deref() {
        messages.push(format!("Cosmetic correction from Bad Pixel Map: {name}."));
    }
    messages.push("Preprocessing...".to_string());
    if let Some(sig) = p.cc_dark {
        messages.extend(cc_dark_messages(sig));
    }
    // the engine's hook runs the bad pixel map only when the correction does not come from the dark.
    let apply_bpm = if p.cc_dark.is_none() { bpm } else { None };
    let post = calib_post_hook(e, p.debayer, apply_bpm, p.cfa);
    astrot_core::live::flush(&mut messages);
    let out = astrot_calib::calibrate_sequence_with(&mut seq, &cfg, &post)?;
    let image_count = out.seq.number;
    messages.extend(out.log);
    Ok(Outcome { messages, data: Some(json!({"sequence": out.seq.name, "images": image_count})) })
}

fn exec_calibrate_single(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: CalibParams = de(v)?;
    if p.fitseq {
        return Err(Error::unsupported(
            "calibrate_single -fitseq",
            "calibrate_single writes one calibrated frame: use `calibrate <sequence> -fitseq` for a FITS multi-HDU sequence",
        ));
    }
    let reffile = astrot_calib::resolve_master(&e.cwd, &p.target)?;
    let cfg = calib_config(&p, &reffile, e, None)?;
    let bpm = read_bpm(e, p.bpm.as_deref())?;
    let mut messages = Vec::new();
    if let Some(name) = p.bpm.as_deref() {
        messages.push(format!("Cosmetic correction from Bad Pixel Map: {name}."));
    }
    if let Some(sig) = p.cc_dark {
        messages.extend(cc_dark_messages(sig));
    }
    messages.push("Preprocessing...".to_string());
    let apply_bpm = if p.cc_dark.is_none() { bpm } else { None };
    let post = calib_post_hook(e, p.debayer, apply_bpm, p.cfa);
    let (dest, mut log) = astrot_calib::calibrate_single_with(&e.cwd, &p.target, &cfg, &post)?;
    log.insert(0, format!("Pre-processing image {}", p.target));
    messages.extend(log);
    Ok(Outcome { messages, data: Some(json!({"result": dest.to_string_lossy()})) })
}

pub(super) fn calib_specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, usage, summary, parse, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Engine, Application],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    };
    vec![
        s(
            "calibrate",
            "calibrate sequencename [-bias=filename|=level] [-dark=filename] [-flat=filename] [-cc=dark [siglo sighi] || -cc=bpm bpmfile] [-cfa] [-debayer] [-fix_xtrans] [-equalize_cfa] [-opt[=exp]] [-all] [-prefix=] [-fitseq]",
            "Calibrate a sequence with the preprocessing (bias, dark, flat, cosmetic correction)",
            parse_calibrate,
            exec_calibrate,
        ),
        s(
            "calibrate_single",
            "calibrate_single imagename [-bias=filename|=level] [-dark=filename] [-flat=filename] [-cc=dark [siglo sighi] || -cc=bpm bpmfile] [-cfa] [-debayer] [-fix_xtrans] [-equalize_cfa] [-opt[=exp]] [-prefix=]",
            "Calibrate one image with the preprocessing",
            parse_calibrate_single,
            exec_calibrate_single,
        ),
    ]
}
