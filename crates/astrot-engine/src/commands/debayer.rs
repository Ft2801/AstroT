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
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
//
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use astrot_demosaic::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cfa::{Samples, plan_plane, set_plan_plane};
use super::seqproc::{self, SeqJob};
use super::sequence::load_sequence;
use super::settings::{pref_bool, pref_int};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

/// The engine `filter_pattern`: the four Bayer patterns then the four X-Trans patterns.
pub(crate) const FILTER_PATTERN: [&str; 8] = [
    "RGGB",
    "BGGR",
    "GBRG",
    "GRBG",
    "GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG",
    "RBGBRGGGRGGBGGBGGRBRGRBGGGBGGRGGRGGB",
    "GRGGBGBGBRGRGRGGBGGBGGRGRGRBGBGBGGRG",
    "GBGGRGRGRBGBGBGGRGGRGGBGBGBRGRGRGGBG",
];

/// `debayer.interpolation` value of the X-Trans method (`XTRANS`).
const XTRANS_METHOD: i64 = 9;

/// The `debayer.*` preferences.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DebayerPrefs {
    pub use_header: bool,
    pub pattern: usize,
    pub method: i64,
    pub orientation: i64,
    pub xoff: i64,
    pub yoff: i64,
    /// `debayer.xtrans_passes`: the passes of the Markesteijn X-Trans demosaicer, 1 to 4.
    pub xtrans_passes: usize,
}

impl DebayerPrefs {
    pub(crate) fn from_engine(e: &Engine) -> Self {
        Self {
            use_header: pref_bool(e, "debayer.use_bayer_header"),
            pattern: pref_int(e, "debayer.pattern").clamp(0, 7) as usize,
            method: pref_int(e, "debayer.interpolation"),
            orientation: pref_int(e, "debayer.orientation"),
            xoff: pref_int(e, "debayer.offset_x"),
            yoff: pref_int(e, "debayer.offset_y"),
            xtrans_passes: pref_int(e, "debayer.xtrans_passes").clamp(1, 4) as usize,
        }
    }
}

/// `get_cfa_pattern_index_from_string` (case-insensitive, all four Bayer and four X-Trans patterns).
pub(crate) fn pattern_index(s: &str) -> Option<usize> {
    if s.is_empty() {
        return None;
    }
    FILTER_PATTERN.iter().position(|p| p.eq_ignore_ascii_case(s))
}

/// `get_debayer_orientation`: (top_down, forced, from_header).
fn debayer_orientation(img: &Image, p: &DebayerPrefs) -> (bool, bool, bool) {
    let forced = p.orientation == 3 || p.orientation == 2;
    match p.orientation {
        3 => (false, forced, false),
        2 => (true, forced, false),
        _ => match img.meta.get_str("ROWORDER").map(str::trim_end) {
            Some("TOP-DOWN") => (true, forced, true),
            Some("BOTTOM-UP") => (false, forced, true),
            _ => (p.orientation == 0, forced, false),
        },
    }
}

/// `adjust_Bayer_pattern_orientation` with `flip`: rows swapped, accounting for an odd height.
fn flip_pattern(idx: usize, ry: usize) -> usize {
    let b = FILTER_PATTERN[idx].as_bytes();
    let off = ry % 2;
    let mut out = [0u8; 4];
    crate::parx::chunks_mut_enum(&mut (out)[..], 2, |i, row_out| {
        if i >= 2 {
            return;
        }
        let y = (1 - i + off) % 2;
        for j in 0..2 {
            row_out[j] = b[y * 2 + j];
        }
    });
    std::str::from_utf8(&out).ok().and_then(pattern_index).unwrap_or(idx)
}

/// `adjust_Bayer_pattern_offset`.
fn offset_pattern(idx: usize, xoff: i64, yoff: i64) -> usize {
    let mut p = idx;
    if xoff % 2 != 0 {
        p = [3, 2, 1, 0][p];
    }
    if yoff % 2 != 0 {
        p = [2, 3, 0, 1][p];
    }
    p
}

/// `get_bayer_pattern` / `get_validated_cfa_pattern(fit, force, verbose)`: the pattern index
/// (`Bayer` is adjusted immediately; X-Trans orientation/offsets are applied when compiling the
/// 6x6 CFA), `None` when no CFA is available.
pub(crate) fn validated_pattern(img: &Image, p: &DebayerPrefs, force: bool, verbose: bool, messages: &mut Vec<String>) -> Option<usize> {
    let mut tmp = Some(p.pattern);
    let mut from_header = false;
    let header = img.meta.get_str("BAYERPAT").map(str::trim_end).and_then(pattern_index);
    if let Some(h) = header
        && h > 3
    {
        tmp = Some(h);
    }
    if header.is_none_or(|h| h <= 3) && p.use_header {
        match header {
            None => {
                if !force {
                    return None;
                }
            }
            Some(h) => {
                from_header = true;
                tmp = Some(h);
            }
        }
    }
    let (top_down, forced, from_hdr) = debayer_orientation(img, p);
    let pat = tmp?;
    if verbose {
        messages.push(format!(
            "Filter Pattern: {} {}, Orientation: {} {} {}",
            FILTER_PATTERN[pat],
            if from_header { "from header" } else { "from settings" },
            if top_down { "top-down" } else { "bottom-up" },
            if from_hdr { "from header" } else { "from settings" },
            if forced { "forced" } else { "" }
        ));
    }
    if pat <= 3 {
        // `get_pattern_offset`: header offsets when present; a missing keyword falls back to
        // the preferences only for files with a Bayer pattern keyword (the engine sets the default
        // value of XBAYROFF/YBAYROFF only then, `set_to_default_not_used`), otherwise it is 0.
        let has_pattern_kw = img.meta.get_str("BAYERPAT").is_some_and(|s| !s.is_empty());
        let header_off = |k: &str, pref: i64| img.meta.get_i64(k).unwrap_or(if has_pattern_kw { pref } else { 0 });
        let (xoff, yoff) = if p.use_header { (header_off("XBAYROFF", p.xoff), header_off("YBAYROFF", p.yoff)) } else { (p.xoff, p.yoff) };
        if xoff > 1 || yoff > 1 {
            messages.push(format!("Offsets: {xoff}, {yoff} not suitable for a Bayer pattern ({pat}), check your preferences"));
        }
        let mut q = pat;
        if !top_down {
            q = flip_pattern(q, img.height());
        }
        return Some(offset_pattern(q, xoff, yoff));
    }
    Some(pat)
}

/// The engine `debayer(fit, interpolation, pattern)` for Bayer and X-Trans CFA images: the demosaiced
/// RGB image (same sample type, CFA keywords and ICC profile removed). X-Trans uses only the engine's
/// default one-pass CIELab Markesteijn configuration.
pub(crate) fn debayer_image(img: &Image, method: i64, pattern: usize, prefs: &DebayerPrefs) -> Result<Image> {
    if pattern > 3 {
        let (w, h) = (img.width(), img.height());
        let cannot = || Error::param("debayer", "Cannot perform debayering");
        if img.channels() != 1 {
            return Err(cannot());
        }
        let Some(pattern_string) = FILTER_PATTERN.get(pattern).copied() else {
            return Err(cannot());
        };
        let (top_down, _, _) = debayer_orientation(img, prefs);
        let header_offset = |key: &str, preference: i64| img.meta.get_i64(key).unwrap_or(preference);
        let (xoff, yoff) = if prefs.use_header {
            (header_offset("XBAYROFF", prefs.xoff), header_offset("YBAYROFF", prefs.yoff))
        } else {
            (prefs.xoff, prefs.yoff)
        };
        let Some(cfa) = astrot_demosaic::markesteijn::compile_xtrans_pattern(pattern_string, !top_down, h % 6, xoff, yoff) else {
            return Err(cannot());
        };
        let planes: [Samples; 3] = match plan_plane(img, 0) {
            Samples::Words(v) => {
                let raw: Vec<f32> = crate::parx::map_collect(&v[..], |&value| f32::from(value));
                let rgb = astrot_demosaic::markesteijn::markesteijn_demosaic_passes(w, h, &raw, &cfa, prefs.xtrans_passes)
                    .map_err(|_| cannot())?;
                [word_samples(img, rgb.red), word_samples(img, rgb.green), word_samples(img, rgb.blue)]
            }
            Samples::Floats(mut raw) => {
                let (mut min, mut max) = (f32::MAX, -f32::MAX);
                for &value in &raw {
                    if value > max {
                        max = value;
                    }
                    if value < min {
                        min = value;
                    }
                }
                let range = max - min;
                if range == 0.0 {
                    return Err(cannot());
                }
                let factor = 65535.0f32 / range;
                let invfactor = (1.0f64 / f64::from(factor)) as f32;
                crate::parx::each_mut(&mut raw[..], |value| {
                    *value = (*value - min) * factor;
                });
                let rgb = astrot_demosaic::markesteijn::markesteijn_demosaic_passes(w, h, &raw, &cfa, prefs.xtrans_passes)
                    .map_err(|_| cannot())?;
                let back = |plane: &[f32]| -> Vec<f32> { crate::parx::map_collect(plane, |&value| value * invfactor + min) };
                [Samples::Floats(back(&rgb.red)), Samples::Floats(back(&rgb.green)), Samples::Floats(back(&rgb.blue))]
            }
        };
        let mut out = img.with_data(w, h, 3, vec![0.0; w * h * 3])?;
        for (channel, samples) in planes.iter().enumerate() {
            set_plan_plane(&mut out, channel, samples);
        }
        out.meta.remove("BAYERPAT");
        out.meta.remove("XBAYROFF");
        out.meta.remove("YBAYROFF");
        out.meta.icc_profile = None;
        return Ok(out);
    }
    // `debayer_buffer_new_*` default to RCD for values outside the Bayer methods.
    let m = Method::from_plan_index(method).unwrap_or(Method::Rcd);
    let (w, h) = (img.width(), img.height());
    let name = FILTER_PATTERN[pattern];
    let cannot = || Error::param("debayer", "Cannot perform debayering");
    let planes: [Samples; 3] = match plan_plane(img, 0) {
        Samples::Words(v) => {
            let raw: Vec<f32> = crate::parx::map_collect(&v[..], |&x| f32::from(x));
            let out = astrot_demosaic::demosaic_plan(m, w, h, &raw, name, 65535.0).map_err(|_| cannot())?;
            let byte = matches!(img.meta.source_format, Some(astrot_core::SampleFormat::U8)) && !img.meta.plan_float;
            let round = |p: &[f32]| -> Vec<u16> {
                p.iter()
                    .map(|&f| if byte { u16::from((f + 0.5).clamp(0.0, 255.0) as u8) } else { astrot_stats::robust::roundf_to_word(f) })
                    .collect()
            };
            [Samples::Words(round(&out.red)), Samples::Words(round(&out.green)), Samples::Words(round(&out.blue))]
        }
        Samples::Floats(mut buf) => {
            let normvalue = if m == Method::Amaze { 1.0f32 } else { 65535.0 };
            let (mut min, mut max) = (f32::MAX, -f32::MAX);
            for &v in &buf {
                if v > max {
                    max = v;
                }
                if v < min {
                    min = v;
                }
            }
            let range = max - min;
            if range == 0.0 {
                return Err(cannot());
            }
            let factor = normvalue / range;
            let invfactor = (1.0 / f64::from(factor)) as f32;
            crate::parx::each_mut(&mut buf[..], |v| {
                *v = (*v - min) * factor;
            });
            let out = astrot_demosaic::demosaic_plan(m, w, h, &buf, name, 1.0).map_err(|_| cannot())?;
            // The planes are scaled back in place and laid out once in the output buffer (what
            // `set_plan_plane` does for float samples, rows back in AstroT's order).
            let mut data = Vec::with_capacity(w * h * 3);
            for mut plane in [out.red, out.green, out.blue] {
                crate::parx::each_mut(&mut plane[..], |x| {
                    *x = *x * invfactor + min;
                });
                if img.meta.display_top_down {
                    for row in plane.chunks_exact(w).rev() {
                        data.extend_from_slice(row);
                    }
                } else {
                    data.extend_from_slice(&plane);
                }
            }
            let mut out = img.with_data(w, h, 3, data)?;
            out.meta.remove("BAYERPAT");
            out.meta.remove("XBAYROFF");
            out.meta.remove("YBAYROFF");
            out.meta.icc_profile = None;
            return Ok(out);
        }
    };
    let mut out = img.with_data(w, h, 3, vec![0.0; w * h * 3])?;
    for (c, s) in planes.iter().enumerate() {
        set_plan_plane(&mut out, c, s);
    }
    // `clear_Bayer_information`; the engine writes the Bayer offsets only with a Bayer pattern.
    out.meta.remove("BAYERPAT");
    out.meta.remove("XBAYROFF");
    out.meta.remove("YBAYROFF");
    out.meta.icc_profile = None;
    Ok(out)
}

/// The engine's `debayer_ushort` output conversion: `roundf_to_WORD`, or `roundf_to_BYTE` (kept in
/// the word plane, as the engine does) for 8-bit sources.
fn word_samples(img: &Image, plane: Vec<f32>) -> Samples {
    let byte = matches!(img.meta.source_format, Some(astrot_core::SampleFormat::U8)) && !img.meta.plan_float;
    Samples::Words(
        plane
            .iter()
            .map(|&f| if byte { u16::from((f + 0.5).clamp(0.0, 255.0) as u8) } else { astrot_stats::robust::roundf_to_word(f) })
            .collect(),
    )
}

/// The reference's own demosaicers (DEB-004), which the engine command line has no equivalent of:
/// `edge` is the dialog's intensity-weighted edge-aware interpolation, `bilinear` is
/// the reference's bilinear method, and `superpixel` is the batch-only 2x2 binning (so the result is half
/// the size).
///
/// The CFA plane is read and written in the engine's memory order, like [`debayer_image`]; the reference
/// itself works on interleaved pixels, only the layout differs.
fn debayer_tstar(img: &Image, method: &str, pattern: usize) -> Result<Image> {
    let (w, h) = (img.width(), img.height());
    let name = FILTER_PATTERN[pattern];
    // The reference's ImageBuffer kernels receive normalized float samples, including for 8/16-bit
    // FITS images. Do not reinterpret the source-format metadata as the engine WORD samples: for
    // `edgeAware` that would change the intensity-dependent weights by factors of 255/65535.
    let raw = img.plane(0).ok_or_else(|| Error::param("debayer", "Cannot perform debayering"))?;
    let rgb = match method {
        "superpixel" => astrot_demosaic::edge_aware::superpixel(w, h, raw, name),
        "edge" => astrot_demosaic::edge_aware::edge_aware(w, h, raw, name),
        _ => astrot_demosaic::edge_aware::bilinear(w, h, raw, name),
    };
    let Some(rgb) = rgb else {
        return Err(Error::param("debayer", "Cannot perform debayering"));
    };
    let (ow, oh) = (rgb.width, rgb.height);
    let mut data = Vec::with_capacity(ow * oh * 3);
    data.extend(rgb.red);
    data.extend(rgb.green);
    data.extend(rgb.blue);
    let mut out = img.with_data(ow, oh, 3, data)?;
    if ow != w {
        super::geometry::scale_wcs(&mut out.meta, (2, 2), (1, 1));
    }
    // The reference's ImageBuffer remains float-backed after demosaicing. Keep the result in that
    // precision domain so Engine's the engine USHORT post-processing cannot quantize it to words.
    out.meta.plan_float = true;
    // The reference's `Preprocessing::debayerImage` clears the CFA description of the result.
    out.meta.remove("BAYERPAT");
    out.meta.remove("XBAYROFF");
    out.meta.remove("YBAYROFF");
    Ok(out)
}

/// `DebayerDialog::autoDetectByScoring`: the Bayer pattern whose bilinear demosaicing
/// has the lowest [`astrot_color::color_math::debayer_score`]. Returns its index in
/// [`FILTER_PATTERN`] (RGGB, BGGR, GRBG, GBRG are the first four entries, in the reference's order).
fn detect_pattern_index(img: &Image) -> Result<usize> {
    let (w, h) = (img.width(), img.height());
    // The reference scores the normalized float samples held by ImageBuffer, not integer WORD ADUs.
    let raw = img.plane(0).ok_or_else(|| Error::param("debayer", "Cannot detect Bayer pattern"))?;
    let name = astrot_color::color_math::detect_pattern(w, h, raw);
    pattern_index(name).ok_or_else(|| Error::param("debayer", format!("unknown Bayer pattern {name}")))
}

/// The header keywords the reference's `DebayerDialog::detectPatternFromHeader` looks for, in the order
/// the dialog stores them (a header card is a match when its key is one of these).
const PATTERN_KEYWORDS: [&str; 7] = ["BAYERPAT", "BAYERPATN", "BAYER_PATTERN", "BAYERPATTERN", "CFAPATTERN", "CFA_PATTERN", "COLORTYPE"];

/// `DebayerDialog::detectPatternFromHeader`: the CFA pattern of the "Detected:" label,
/// read from the first header card (in file order) whose key is one of [`PATTERN_KEYWORDS`].
/// Separators (`,`, space, `/`, `|`) are removed first. X-Trans patterns are tested before Bayer
/// substrings, since their 36-character strings contain Bayer-like fragments.
pub fn detect_pattern_from_header(img: &Image) -> Option<String> {
    for c in &img.meta.cards {
        if !PATTERN_KEYWORDS.iter().any(|k| c.key.eq_ignore_ascii_case(k)) {
            continue;
        }
        let val: String =
            c.value.as_str().unwrap_or_default().to_ascii_uppercase().chars().filter(|ch| !matches!(ch, ',' | ' ' | '/' | '|')).collect();
        if let Some(p) =
            FILTER_PATTERN[4..].iter().find(|p| val.contains(*p)).or_else(|| FILTER_PATTERN[..4].iter().find(|p| val.contains(*p)))
        {
            return Some((*p).to_string());
        }
    }
    None
}

/// `debayer_if_needed(type, fit, force)` for a FITS-like image: `Ok(None)` when nothing is done
/// (several channels: the engine logs and keeps the image), `Ok(Some(rgb))` after debayering.
pub(crate) fn debayer_if_needed(img: &Image, p: &DebayerPrefs, force: bool, messages: &mut Vec<String>) -> Result<Option<Image>> {
    if img.channels() != 1 {
        messages.push("Cannot perform debayering on image with more than one channel".into());
        return Ok(None);
    }
    let Some(pattern) = validated_pattern(img, p, force, true, messages) else {
        return Err(Error::param("debayer", "No pattern found to debayer"));
    };
    let method = if pattern >= 4 { XTRANS_METHOD } else { p.method };
    debayer_image(img, method, pattern, p).map(Some)
}

// ------------------------------------------------------------------------- command

fn auto() -> String {
    "auto".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DebayerParams {
    /// The reference's batch form: the sequence (a file prefix) to demosaic frame by frame.
    #[serde(default)]
    sequence: Option<String>,
    /// `auto` (header, then preferences) or a Bayer pattern name.
    #[serde(default = "auto")]
    pattern: String,
    /// `None` = `debayer.interpolation`.
    #[serde(default)]
    method: Option<String>,
}

/// The reference's methods exposed by `-method=` (DEB-004); everything else is the engine's.
const TSTAR_DIALOG_METHODS: [&str; 3] = ["edge", "superpixel", "bilinear"];

fn parse_debayer(args: &[String]) -> Result<Value> {
    let mut p = DebayerParams { sequence: None, pattern: auto(), method: None };
    for a in args {
        // `debayer [prefix]`: the first word without a dash is the sequence to process.
        if !a.starts_with('-') && p.sequence.is_none() {
            p.sequence = Some(a.clone());
        } else if let Some(v) = a.strip_prefix("-pattern=") {
            let up = v.to_ascii_uppercase();
            if up == "AUTO" || up == "DETECT" {
                p.pattern = up.to_ascii_lowercase();
            } else if pattern_index(&up).is_none_or(|i| i > 3) {
                return Err(Error::param("-pattern", format!("Invalid argument to {a}, aborting.")));
            } else {
                p.pattern = up;
            }
        } else if let Some(v) = a.strip_prefix("-method=") {
            let lower = v.to_ascii_lowercase();
            if Method::parse(&lower).is_none() && !TSTAR_DIALOG_METHODS.contains(&lower.as_str()) {
                return Err(Error::param("-method", format!("Invalid argument to {a}, aborting.")));
            }
            p.method = Some(lower);
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&p)
}

/// The `debayer.pattern` preference overridden by an explicit `-pattern=`; `-pattern=detect`
/// is the reference's scoring detection, so it looks at neither the header nor the setting.
fn debayer_prefs(e: &Engine, p: &DebayerParams) -> DebayerPrefs {
    let mut prefs = DebayerPrefs::from_engine(e);
    // `-pattern=detect` is the reference's scoring detection: no preference and no header lookup.
    if !p.pattern.eq_ignore_ascii_case("auto")
        && p.pattern != "detect"
        && let Some(idx) = pattern_index(&p.pattern).filter(|&i| i <= 3)
    {
        prefs.use_header = false;
        prefs.pattern = idx;
    }
    if let Some(m) = p.method.as_deref().and_then(Method::parse) {
        prefs.method = m.plan_index();
    }
    prefs
}

/// Resolve one Debayer pattern of the reference. `auto` prefers a Bayer or exact X-Trans header pattern and
/// falls back to the reference's Bayer-only scoring detector; `detect` always scores, ignoring the header.
/// Explicit patterns remain Bayer-only. Appends the same pattern/progress messages as the command path.
fn resolve_pattern(img: &Image, p: &DebayerParams, prefs: &DebayerPrefs, messages: &mut Vec<String>) -> Result<usize> {
    if img.channels() != 1 {
        return Err(Error::param("debayer", "Cannot perform debayering on image with more than one channel"));
    }
    if p.pattern == "auto"
        && let Some(idx) = detect_pattern_from_header(img).and_then(|name| pattern_index(&name))
    {
        if idx > 3 {
            return Ok(idx);
        }
        // The pattern of the header is the one of the first row of the picture: the order of the
        // rows and the offsets of the file bring it to the first row stored, as calibration does.
        let (top_down, _, _) = debayer_orientation(img, prefs);
        let offset = |key: &str, pref: i64| img.meta.get_i64(key).unwrap_or(pref);
        let idx = if top_down { idx } else { flip_pattern(idx, img.height()) };
        return Ok(offset_pattern(idx, offset("XBAYROFF", prefs.xoff), offset("YBAYROFF", prefs.yoff)));
    }
    // The reference's "Auto (from header)" scores only when the header has no supported Bayer pattern;
    // `-pattern=detect` asks for scoring even when the header does have one.
    if p.pattern == "auto" || p.pattern == "detect" {
        let idx = detect_pattern_index(img)?;
        messages.push(format!("Detected: {}", FILTER_PATTERN[idx]));
        return Ok(idx);
    }
    validated_pattern(img, prefs, true, true, messages).ok_or_else(|| Error::param("debayer", "No pattern found to debayer"))
}

/// Demosaic one image: the reference's own demosaicers for `-method=edge`, `-method=superpixel` and
/// `-method=bilinear`, the demosaicing kernel of the engine for every other method.
fn debayer_one(p: &DebayerParams, prefs: &DebayerPrefs, img: &Image, messages: &mut Vec<String>) -> Result<(Image, usize)> {
    let pattern = resolve_pattern(img, p, prefs, messages)?;
    if pattern >= 4 {
        if let Some(method) = p.method.as_deref().filter(|m| TSTAR_DIALOG_METHODS.contains(m)) {
            return Err(Error::unsupported(
                "debayer",
                format!("{method} supports Bayer only; X-Trans uses the default one-pass Markesteijn method"),
            ));
        }
        return Ok((debayer_image(img, XTRANS_METHOD, pattern, prefs)?, pattern));
    }
    if let Some(method) = p.method.as_deref().filter(|m| TSTAR_DIALOG_METHODS.contains(m)) {
        return Ok((debayer_tstar(img, method, pattern)?, pattern));
    }
    Ok((debayer_image(img, prefs.method, pattern, prefs)?, pattern))
}

/// Name of the demosaicer of one result, for the command's JSON answer.
fn method_name(p: &DebayerParams, prefs: &DebayerPrefs, pattern: usize) -> String {
    if pattern >= 4 {
        return "X-Trans".into();
    }
    if let Some(method) = p.method.as_deref().filter(|m| TSTAR_DIALOG_METHODS.contains(m)) {
        return method.to_string();
    }
    Method::from_plan_index(prefs.method).map_or("X-Trans", Method::name).to_string()
}

fn exec_debayer(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: DebayerParams = de(v)?;
    let prefs = debayer_prefs(e, &p);
    if let Some(seqname) = p.sequence.clone() {
        return exec_debayer_sequence(e, &p, &prefs, &seqname);
    }
    let (out, messages, pattern) = {
        let Some(img) = e.image.as_ref() else {
            return Err(Error::param("debayer", "no image loaded"));
        };
        let mut messages = Vec::new();
        let (out, pattern) = debayer_one(&p, &prefs, img, &mut messages)?;
        (out, messages, pattern)
    };
    let method = method_name(&p, &prefs, pattern);
    e.image = Some(out);
    Ok(Outcome { messages, data: Some(json!({"pattern": FILTER_PATTERN[pattern], "method": method})) })
}

/// `debayer <prefix>` (`cmdDebayer` in batch mode): demosaic every frame of the sequence
/// and write `deb_<frame>.fit` in the working directory, then create the `deb_<prefix>` sequence
/// of the results (the reference keeps that list in memory, `s_sequence`; the `.seq` file is the AstroT
/// equivalent, so a following `stack deb_light_` finds it).
///
/// The frames are written with their own sample type (the engine's `generic_save` writes
/// `fit->orig_bitpix`); the reference's `FitsIO::write` always writes 16-bit instead.
fn exec_debayer_sequence(e: &mut Engine, p: &DebayerParams, prefs: &DebayerPrefs, seqname: &str) -> Result<Outcome> {
    let seq = load_sequence(e, seqname)?;
    let job = SeqJob {
        description: "Debayer",
        prefixes: vec!["deb_".to_string()],
        seq_for: Some(0),
        stop_on_error: false,
        format: seqproc::orig_bitpix_format,
    };
    let mut frames: Vec<String> = Vec::new();
    let mut patterns: Vec<String> = Vec::new();
    let parent: &Engine = e;
    let mut out = seqproc::run(parent, &seq, &job, &mut |_, img| {
        let mut log = Vec::new();
        let (rgb, pattern) = debayer_one(p, prefs, &img, &mut log)?;
        frames.extend(log);
        patterns.push(FILTER_PATTERN[pattern].to_string());
        Ok(vec![rgb])
    })?;
    patterns.sort();
    patterns.dedup();
    // The frames' log lines (the engine's "Filter Pattern:", the reference's "Detected:") belong between
    // the worker's "processing..." line and its final "Sequence processing succeeded.".
    let mut messages = std::mem::take(&mut out.messages);
    let tail = messages.split_off(messages.len().saturating_sub(1));
    messages.extend(frames);
    messages.extend(tail);
    let pattern = if patterns.len() == 1 { json!(patterns.remove(0)) } else { json!(patterns) };
    let mut data = out.data.unwrap_or(Value::Null);
    if let Value::Object(map) = &mut data {
        map.insert("pattern".into(), pattern);
    }
    Ok(Outcome { messages, data: Some(data) })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "debayer",
        aliases: &[],
        usage: "debayer [sequence] [-pattern=auto|detect|RGGB|BGGR|GBRG|GRBG] [-method=edge|bilinear|superpixel|rcd|bilinear|vng|ahd|amaze|dcb|hphd|igv|lmmse]",
        summary: "Demosaic a loaded CFA image or sequence; auto prefers a recognized Bayer/X-Trans header, falls back to Bayer scoring, and uses the one-pass Markesteijn method for X-Trans.",
        origins: &[Origin::Engine, Origin::Application],
        needs_image: false,
        records_history: true,
        parse: parse_debayer,
        exec: exec_debayer,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::CardValue;

    #[test]
    fn the_automatic_pattern_follows_the_rows_and_the_offsets() {
        let mut img = Image::from_planar(8, 6, 1, vec![0.5; 48]).unwrap();
        img.meta.set("BAYERPAT", CardValue::Str("RGGB".into()), "");
        img.meta.set("ROWORDER", CardValue::Str("TOP-DOWN".into()), "");
        let p: DebayerParams = serde_json::from_value(serde_json::json!({})).unwrap();
        let prefs = DebayerPrefs::from_engine(&Engine::new());
        let name = |img: &Image| FILTER_PATTERN[resolve_pattern(img, &p, &prefs, &mut Vec::new()).unwrap()];
        assert_eq!(name(&img), "RGGB");
        img.meta.set("XBAYROFF", CardValue::Int(1), "");
        assert_eq!(name(&img), "GRBG");
        img.meta.set("YBAYROFF", CardValue::Int(1), "");
        assert_eq!(name(&img), "BGGR");
        img.meta.set("ROWORDER", CardValue::Str("BOTTOM-UP".into()), "");
        assert_eq!(name(&img), "GRBG");
    }

    #[test]
    fn pattern_adjustments() {
        // RGGB flipped on an even height is GBRG, on an odd height it stays RGGB.
        assert_eq!(flip_pattern(0, 100), 2);
        assert_eq!(flip_pattern(0, 101), 0);
        // Offsets: x shifts RGGB to GRBG, y to GBRG, both to BGGR.
        assert_eq!(offset_pattern(0, 1, 0), 3);
        assert_eq!(offset_pattern(0, 0, 1), 2);
        assert_eq!(offset_pattern(0, 1, 1), 1);
        assert_eq!(pattern_index("rggb"), Some(0));
        assert_eq!(pattern_index(FILTER_PATTERN[5]), Some(5));
        assert_eq!(pattern_index(""), None);
    }

    #[test]
    fn tstar_edge_method_routes_through_the_tstar_kernel_and_auto_pattern() {
        let (w, h) = (12usize, 10usize);
        let raw: Vec<f32> = (0..w * h).map(|i| ((i * 31 % 251) as f32) / 250.0).collect();
        let img = Image::from_planar(w, h, 1, raw.clone()).unwrap();
        let engine = Engine::new();
        let explicit = DebayerParams { sequence: None, pattern: "GRBG".into(), method: Some("edge".into()) };
        let explicit_prefs = debayer_prefs(&engine, &explicit);
        let (got, pattern) = debayer_one(&explicit, &explicit_prefs, &img, &mut Vec::new()).unwrap();
        assert_eq!(pattern, 3);
        let expected = astrot_demosaic::edge_aware::edge_aware(w, h, &raw, "GRBG").unwrap();
        for (c, plane) in [&expected.red, &expected.green, &expected.blue].into_iter().enumerate() {
            match plan_plane(&got, c) {
                Samples::Floats(actual) => assert_eq!(&actual, plane),
                Samples::Words(_) => panic!("AstroT edge demosaicing of a float image stays float"),
            }
        }

        let automatic = DebayerParams { pattern: "auto".into(), ..explicit };
        let auto_prefs = debayer_prefs(&engine, &automatic);
        let detected = detect_pattern_index(&img).unwrap();
        let (got, pattern) = debayer_one(&automatic, &auto_prefs, &img, &mut Vec::new()).unwrap();
        assert_eq!(pattern, detected);
        let expected = astrot_demosaic::edge_aware::edge_aware(w, h, &raw, FILTER_PATTERN[detected]).unwrap();
        for (c, plane) in [&expected.red, &expected.green, &expected.blue].into_iter().enumerate() {
            match plan_plane(&got, c) {
                Samples::Floats(actual) => assert_eq!(&actual, plane),
                Samples::Words(_) => panic!("AstroT edge demosaicing of a float image stays float"),
            }
        }
    }

    #[test]
    fn tstar_edge_keeps_integer_source_samples_in_the_normalized_float_domain() {
        use astrot_core::SampleFormat;

        let words = [0u16, 16_384, 32_768, 65_535];
        let scale = 1.0f32 / 65_535.0f32;
        let raw: Vec<f32> = words.iter().map(|&v| f32::from(v) * scale).collect();
        let mut image = Image::from_planar(2, 2, 1, raw.clone()).unwrap();
        image.meta.source_format = Some(SampleFormat::U16);
        let actual = debayer_tstar(&image, "edge", 0).unwrap();
        let expected = astrot_demosaic::edge_aware::edge_aware(2, 2, &raw, "RGGB").unwrap();
        assert_eq!(actual.plane(0).unwrap(), expected.red);
        assert_eq!(actual.plane(1).unwrap(), expected.green);
        assert_eq!(actual.plane(2).unwrap(), expected.blue);
        assert_eq!(actual.meta.source_format, Some(SampleFormat::U16));
        assert!(actual.meta.plan_float);

        let mut engine = Engine::new();
        engine.image = Some(image);
        engine.exec_json("debayer", &json!({"sequence": null, "pattern": "RGGB", "method": "edge"})).unwrap();
        let routed = engine.image.unwrap();
        assert_eq!(routed.data(), actual.data(), "Engine must not apply Pipeline's USHORT post-quantization");
        assert!(routed.meta.plan_float);
    }

    #[test]
    fn auto_prefers_a_header_pattern_then_falls_back_to_scoring() {
        let (w, h) = (24usize, 18usize);
        let raw = (0..w * h).map(|i| ((i * 37 % 251) as f32) / 250.0).collect();
        let mut img = Image::from_planar(w, h, 1, raw).unwrap();
        let p = DebayerParams { sequence: None, pattern: "auto".into(), method: Some("bilinear".into()) };
        let engine = Engine::new();
        let prefs = debayer_prefs(&engine, &p);
        let mut messages = Vec::new();

        img.meta.set("BAYERPAT", CardValue::Str("GRBG".into()), "");
        assert_eq!(resolve_pattern(&img, &p, &prefs, &mut messages).unwrap(), 3);
        assert!(messages.is_empty());

        img.meta.remove("BAYERPAT");
        let expected = detect_pattern_index(&img).unwrap();
        assert_eq!(resolve_pattern(&img, &p, &prefs, &mut messages).unwrap(), expected);
        assert_eq!(messages, [format!("Detected: {}", FILTER_PATTERN[expected])]);
    }

    #[test]
    fn detected_label_reads_the_pattern_keywords() {
        let mut img = Image::from_planar(4, 4, 1, vec![0.0; 16]).unwrap();
        assert_eq!(detect_pattern_from_header(&img), None);
        img.meta.set("BAYERPAT", CardValue::Str("grbg".into()), "");
        assert_eq!(detect_pattern_from_header(&img).as_deref(), Some("GRBG"));
        // Separators are removed and the pattern is found inside a longer value.
        img.meta.set("BAYERPAT", CardValue::Str("Bayer RGGB, RGGB".into()), "");
        assert_eq!(detect_pattern_from_header(&img).as_deref(), Some("RGGB"));
        // Every keyword of the dialog's list is accepted, the first card in file order wins.
        img.meta.remove("BAYERPAT");
        img.meta.set("COLORTYPE", CardValue::Str("BGGR".into()), "");
        img.meta.set("CFA_PATTERN", CardValue::Str("GBRG".into()), "");
        assert_eq!(detect_pattern_from_header(&img).as_deref(), Some("BGGR"));
        img.meta.remove("COLORTYPE");
        assert_eq!(detect_pattern_from_header(&img).as_deref(), Some("GBRG"));
        // A keyword without a pattern is not a match.
        img.meta.remove("CFA_PATTERN");
        img.meta.set("BAYERPATN", CardValue::Str("mono".into()), "");
        assert_eq!(detect_pattern_from_header(&img), None);
        for pattern in &FILTER_PATTERN[4..] {
            img.meta.set("BAYERPAT", CardValue::Str((*pattern).into()), "");
            assert_eq!(detect_pattern_from_header(&img).as_deref(), Some(*pattern));
        }
    }

    #[test]
    fn xtrans_header_routes_to_one_pass_with_plan_orientation_and_offsets() {
        let (w, h) = (64usize, 48usize);
        let raw: Vec<f32> = (0..w * h).map(|i| ((i * 31 % 997) as f32) / 1000.0).collect();
        let mut img = Image::from_planar(w, h, 1, raw.clone()).unwrap();
        img.meta.set("BAYERPAT", CardValue::Str(FILTER_PATTERN[4].into()), "");
        img.meta.set("ROWORDER", CardValue::Str("TOP-DOWN".into()), "");
        img.meta.set("XBAYROFF", CardValue::Int(1), "");
        img.meta.set("YBAYROFF", CardValue::Int(4), "");
        img.meta.icc_profile = Some(vec![1, 2, 3]);
        let prefs = DebayerPrefs { use_header: true, pattern: 0, method: 8, orientation: 3, xoff: 0, yoff: 0, xtrans_passes: 1 };

        let cfa = astrot_demosaic::markesteijn::compile_xtrans_pattern(FILTER_PATTERN[4], true, h % 6, 1, 4).unwrap();
        let min = raw.iter().copied().fold(f32::INFINITY, f32::min);
        let max = raw.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let factor = 65535.0f32 / (max - min);
        let inverse = (1.0f64 / f64::from(factor)) as f32;
        let normalized: Vec<f32> = raw.iter().map(|&value| (value - min) * factor).collect();
        let expected = astrot_demosaic::markesteijn::markesteijn_demosaic(w, h, &normalized, &cfa).unwrap();
        let expected_back = [&expected.red, &expected.green, &expected.blue]
            .map(|plane| plane.iter().map(|&value| value * inverse + min).collect::<Vec<_>>());

        let mut messages = Vec::new();
        let out = debayer_if_needed(&img, &prefs, true, &mut messages).unwrap().unwrap();
        assert_eq!(out.channels(), 3);
        assert!(out.meta.get_str("BAYERPAT").is_none());
        assert!(out.meta.get_str("XBAYROFF").is_none());
        assert!(out.meta.get_str("YBAYROFF").is_none());
        assert!(out.meta.icc_profile.is_none());
        for (channel, expected_plane) in expected_back.iter().enumerate() {
            let actual = match plan_plane(&out, channel) {
                Samples::Floats(plane) => plane,
                Samples::Words(_) => Vec::new(),
            };
            assert_eq!(&actual, expected_plane);
        }
    }

    #[test]
    fn the_xtrans_pass_preference_reaches_the_demosaicer() {
        let (w, h) = (64usize, 48usize);
        // a striped mosaic: the second pass has structure to re-interpolate
        let raw: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                0.2 + 0.6 * (((x / 3 + y / 3) % 2) as f32)
            })
            .collect();
        let mut img = Image::from_planar(w, h, 1, raw).unwrap();
        img.meta.set("BAYERPAT", CardValue::Str(FILTER_PATTERN[4].into()), "");
        img.meta.set("ROWORDER", CardValue::Str("TOP-DOWN".into()), "");
        let prefs = |passes: usize| DebayerPrefs {
            use_header: true,
            pattern: 0,
            method: 8,
            orientation: 3,
            xoff: 0,
            yoff: 0,
            xtrans_passes: passes,
        };
        let one = debayer_if_needed(&img, &prefs(1), true, &mut Vec::new()).unwrap().unwrap();
        let two = debayer_if_needed(&img, &prefs(2), true, &mut Vec::new()).unwrap().unwrap();
        assert_eq!((one.width(), one.channels()), (w, 3));
        assert_ne!(one.data(), two.data(), "the second pass interpolates differently");

        // and the number of passes comes from `debayer.xtrans_passes` of the session
        let mut e = Engine::new();
        assert_eq!(DebayerPrefs::from_engine(&e).xtrans_passes, 1, "one pass by default");
        e.prefs.insert("debayer.xtrans_passes".into(), "3".into());
        assert_eq!(DebayerPrefs::from_engine(&e).xtrans_passes, 3);
        e.prefs.insert("debayer.xtrans_passes".into(), "9".into());
        assert_eq!(DebayerPrefs::from_engine(&e).xtrans_passes, 4, "clamped to four");
    }

    #[test]
    fn tstar_debayer_auto_routes_xtrans_header_to_markesteijn() {
        let (w, h) = (64usize, 48usize);
        let raw: Vec<f32> = (0..w * h).map(|i| ((i * 17 % 997) as f32) / 1000.0).collect();
        let mut img = Image::from_planar(w, h, 1, raw).unwrap();
        img.meta.set("BAYERPAT", CardValue::Str(FILTER_PATTERN[4].into()), "");
        let params = DebayerParams { sequence: None, pattern: "auto".into(), method: None };
        let prefs = DebayerPrefs { use_header: true, pattern: 0, method: 8, orientation: 2, xoff: 0, yoff: 0, xtrans_passes: 1 };
        let mut messages = Vec::new();
        let (out, pattern) = debayer_one(&params, &prefs, &img, &mut messages).unwrap();
        assert_eq!(pattern, 4);
        assert_eq!(out.channels(), 3);
        assert!(out.meta.get_str("BAYERPAT").is_none());
        assert_eq!(method_name(&params, &prefs, pattern), "X-Trans");

        let tstar_only = DebayerParams { method: Some("bilinear".into()), ..params };
        assert!(debayer_one(&tstar_only, &prefs, &img, &mut Vec::new()).is_err());
    }
}
