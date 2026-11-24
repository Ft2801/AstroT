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
//
// This file is derived from or incorporates code from VeraLux Suite
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.  Original copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

mod aavso;
mod ai_ops;
mod annotate_objects;
pub(crate) mod top_down;
pub(crate) mod annotate;
mod astrobin;
mod astrometric;
mod astrospike;
mod atrous;
mod background;
mod blemish_tools;
mod catalogue;
mod cbe;
mod cfa;
mod classical_denoise;
mod color_tools;
mod colour;
#[cfg(test)]
mod composite_tests;
mod continuum;
mod convert_fits;
mod convo_extra;
mod curves_tools;
mod cut;
pub(crate) mod debayer;
mod deconv_multi;
mod derotate;
mod diffraction_spikes;
mod downloads;
mod export_tools;
mod fft;
mod fieldrot;
mod fileops;
mod filters;
mod finder_chart;
mod flythrough;
mod gaia_library;
mod geometry;
mod gps;
pub(crate) mod gui_process;
pub(crate) mod gui_stack;
pub(crate) mod gui_tools;
mod hdr;
mod header_edit;
mod heal;
mod healpix;
mod hips;
pub(crate) mod history;
mod hunter;
mod icc;
mod info;
mod inspect;
mod io;
mod isophote;
mod lightcurve;
mod masks;
mod measure;
mod misc;
mod models;
mod mpp;
mod narrowband;
mod native_solve;
mod orbits;
mod focal_plane;
mod freqsep;
mod nbextract;
mod palette;
pub(crate) mod panelstats;
pub(crate) mod params;
mod parse;
mod pcc;
mod pcc_distribution;
mod peeker_sip;
mod pixel;
mod pixelmath;
mod planetproj;
mod plot;
pub(crate) mod process_dialogs;
mod project;
mod proof;
mod psfview;
mod raw_editor;
mod rcastro;
mod regions;
mod registration;
mod regshift;
mod rgbalign;
mod seq_platesolve;
mod seqmeta;
mod seqproc;
mod seqreg;
mod sequence;
mod sequence_tools;
mod seqwrap;
mod settings;
mod settings_table;
mod signature_insert;
mod sky_tools;
mod slap;
mod spcc_options;
mod spectral;
mod stars;
mod statistics;
mod streaks;
mod stretch;
mod tilt;
mod tools_extra;
mod updates;
pub(crate) mod veralux;
pub use pcc_distribution::{CalibrationPoint, parse_distribution, read_distribution};
pub use process_dialogs::{display_luts, generate_tstar_mask, lut_lookup, shapes_mask};
pub use spectral::{SpccLists, spcc_lists};

/// The canned arguments an absorbed spelling adds before its own words.
///
/// The consolidation keeps one tool per family and the old names as aliases; a handful of those
/// spellings are not just a synonym but a fixed setting of the surviving tool (`rot90cw` is the
/// `rotate` of a lossless quarter turn, `rmgreen` is `scnr` on the green channel with the
/// lightness kept, `mirrory` is `mirror` about the vertical axis). The table is the one place
/// where that equivalence is written down, so every parser stays aware of one form only.
pub(crate) const ALIAS_WORDS: &[(&str, &[&str])] = &[
    ("rotate_clockwise", &["-turn=cw"]),
    ("rotate_counterclockwise", &["-turn=ccw"]),
    ("rotate_180", &["-turn=180"]),
    ("rotatepi", &["-turn=180"]),
    ("rot90ccw", &["-turn=ccw"]),
    ("rot90cw", &["-turn=cw"]),
    ("rot180", &["-turn=180"]),
    ("rotation270", &["-turn=ccw"]),
    ("rotation90", &["-turn=cw"]),
    ("rotation", &["-interp=bilinear"]),
    ("rotateany", &["-interp=bilinear"]),
    ("rmgreen", &["-preserve"]),
    ("mirrorx", &["-axis=x"]),
    ("mirrory", &["-axis=y"]),
    ("flip_vertical", &["-axis=x"]),
    ("flip_horizontal", &["-axis=y"]),
    // The historical spellings of the consolidated tools carry the settings they always had, so
    // a script written before the merge keeps running the same kernel with the same defaults.
    ("monochrome", &["-mode=copy"]),
    ("deconvolution", &["-method=tstar"]),
    ("rldeconv", &["-method=rldeconv"]),
    ("rl", &["-method=rl"]),
    ("sb", &["-method=sb"]),
    ("wiener", &["-method=wiener"]),
    ("vancittert", &["-method=vancittert"]),
    ("removestars", &["-method=inpaint"]),
    ("seqstarnet", &["-method=sequence"]),
    ("atrous", &["-mode=atrous"]),
    ("wavelet", &["-mode=layers"]),
    ("wrecons", &["-mode=reconstruct"]),
    ("waveletdecomp", &["-mode=decompose"]),
    ("waveletdetail", &["-mode=detail"]),
    ("backgroundextr", &["-method=const"]),
    ("pixel_math", &["-mode=tstar"]),
    ("image_blend", &[]),
    ("clone_stamp", &["-mode=stamp"]),
    ("clone_dab", &["-mode=stamp"]),
    // Siril `satu amount [background_factor [hue_range_index]]`: the HSL model of Siril.
    ("satu", &["-mode=pipeline"]),
    ("lumsat", &["-mode=luminance"]),
    ("selectivesat", &["-mode=selective"]),
    ("satchroma", &["-mode=chroma"]),
    ("saturation_img", &["-mode=factor"]),
    ("threshlo", &["-mode=clip-low"]),
    ("threshlow", &["-mode=zero-low"]),
    ("threshhi", &["-mode=clip-high"]),
    ("threshold", &["-mode=binary"]),
    ("imgstats", &["-full"]),
    ("histo", &["-dat"]),
    ("project_new", &["-mode=workspace"]),
    ("new_project", &["-mode=project"]),
    ("new", &["-mode=image"]),
];

/// The canned words of an alias of a consolidated tool, empty for a canonical name.
pub(crate) fn alias_words(name: &str) -> &'static [&'static str] {
    let l = name.to_ascii_lowercase();
    ALIAS_WORDS.iter().find(|(n, _)| *n == l).map(|(_, w)| *w).unwrap_or(&[])
}

/// Whether `name` is one of the command that take `-mask` (the engine).
pub(crate) fn mask_aware(name: &str) -> bool {
    masks::MASK_AWARE.contains(&name)
}

/// `blend_fits_with_mask` on the engine frame: see [`masks::blend_processed`].
pub(crate) fn blend_processed(e: &mut crate::Engine, original: &[Vec<f32>], byte_depth: bool) {
    masks::blend_processed(e, original, byte_depth)
}

/// True when the loaded image is stored as bytes (`orig_bitpix` of the reference is BYTE_IMG).
pub(crate) fn plan_depth_is_byte(img: &Image) -> bool {
    matches!(cfa::plan_depth(img), astrot_stats::imstats::Depth::Byte)
}
mod unwarp;
mod wcs_mosaic;
mod xtrans;

use astrot_core::{Error, Image, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::registry::CommandSpec;

/// Every command known to the engine, sorted by name.
pub(crate) fn all() -> Vec<CommandSpec> {
    let mut v = Vec::new();
    v.extend(gui_tools::specs());
    v.extend(gui_stack::specs());
    v.extend(io::specs());
    v.extend(info::specs());
    v.extend(isophote::specs());
    v.extend(masks::specs());
    v.extend(inspect::specs());
    v.extend(stretch::specs());
    v.extend(geometry::specs());
    v.extend(colour::specs());
    v.extend(cfa::specs());
    v.extend(sequence::specs());
    v.extend(sequence::calib_specs());
    v.extend(pixel::specs());
    v.extend(misc::specs());
    v.extend(seqwrap::specs());
    v.extend(statistics::specs());
    v.extend(seqmeta::specs());
    v.extend(stars::specs());
    v.extend(continuum::specs());
    v.extend(atrous::specs());
    v.extend(rgbalign::specs());
    v.extend(hdr::specs());
    v.extend(gps::specs());
    v.extend(streaks::specs());
    v.extend(lightcurve::specs());
    v.extend(measure::specs());
    v.extend(narrowband::specs());
    v.extend(signature_insert::specs());
    v.extend(slap::specs());
    v.extend(diffraction_spikes::specs());
    v.extend(blemish_tools::specs());
    v.extend(catalogue::specs());
    v.extend(finder_chart::specs());
    v.extend(hunter::specs());
    v.extend(sky_tools::specs());
    v.extend(pcc::specs());
    v.extend(pcc_distribution::specs());
    v.extend(plot::specs());
    v.extend(focal_plane::specs());
    v.extend(freqsep::specs());
    v.extend(nbextract::specs());
    v.extend(palette::specs());
    v.extend(peeker_sip::specs());
    v.extend(derotate::specs());
    v.extend(unwarp::specs());
    v.extend(convo_extra::specs());
    v.extend(classical_denoise::specs());
    v.extend(astrobin::specs());
    v.extend(gaia_library::specs());
    v.extend(tilt::specs());
    v.extend(cut::specs());
    v.extend(registration::specs());
    v.extend(mpp::specs());
    v.extend(regshift::specs());
    v.extend(seqreg::specs());
    v.extend(filters::specs());
    v.extend(fft::specs());
    v.extend(icc::specs());
    v.extend(parse::specs());
    v.extend(xtrans::specs());
    v.extend(sequence_tools::specs());
    v.extend(pixelmath::specs());
    v.extend(curves_tools::specs());
    v.extend(process_dialogs::specs());
    v.extend(raw_editor::specs());
    v.extend(heal::specs());
    v.extend(spectral::specs());
    v.extend(astrospike::specs());
    v.extend(cbe::specs());
    v.extend(healpix::specs());
    v.extend(hips::specs());
    v.extend(header_edit::specs());
    v.extend(fileops::specs());
    v.extend(color_tools::specs());
    v.extend(export_tools::specs());
    v.extend(tools_extra::specs());
    v.extend(ai_ops::specs());
    v.extend(annotate_objects::specs());
    v.extend(annotate::specs());
    v.extend(regions::specs());

    v.extend(psfview::specs());

    v.extend(proof::specs());

    v.extend(orbits::specs());

    v.extend(flythrough::specs());

    v.extend(fieldrot::specs());

    v.extend(aavso::specs());

    v.extend(deconv_multi::specs());
    v.extend(rcastro::specs());
    v.extend(downloads::specs());
    v.extend(models::specs());
    v.extend(updates::specs());
    v.extend(project::specs());
    v.extend(convert_fits::specs());
    v.extend(background::specs());
    v.extend(settings::specs());
    v.extend(debayer::specs());
    v.extend(wcs_mosaic::specs());
    v.extend(veralux::specs());
    for c in &mut v {
        if let Some(t) = params::table(c.name) {
            c.params = t.params;
        }
    }
    v.sort_by_key(|c| c.name);
    v
}

/// The folder of the bundled catalogues, the one holding `messier.csv`: the folder given on the
/// line, else the data folder of the installation ([`astrot_core::datadir::find`] returns the
/// folder itself), else the `data` folder of the working directory.
pub(crate) fn catalogue_folder(explicit: Option<&str>) -> Option<std::path::PathBuf> {
    if let Some(dir) = explicit {
        return Some(std::path::PathBuf::from(dir));
    }
    astrot_core::datadir::find("messier.csv").or_else(|| {
        let cwd = std::env::current_dir().ok()?.join("data");
        cwd.join("messier.csv").exists().then_some(cwd)
    })
}

/// Deserialize canonical parameters.
pub(crate) fn de<T: DeserializeOwned>(p: &Value) -> Result<T> {
    serde_json::from_value(p.clone()).map_err(|e| Error::param("params", e.to_string()))
}

/// Serialize canonical parameters.
pub(crate) fn ser<T: Serialize>(t: &T) -> Result<Value> {
    serde_json::to_value(t).map_err(|e| Error::param("params", e.to_string()))
}

/// A number of a dialog row that may be left empty: a missing key, `null`, an empty string or a
/// single dash all mean "the automatic value the command computes".
pub(crate) fn de_opt_num<'de, D>(d: D) -> std::result::Result<Option<f64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(match v {
        Some(serde_json::Value::Number(n)) => n.as_f64(),
        Some(serde_json::Value::String(s)) => {
            let s = s.trim();
            if s.is_empty() || s == "-" { None } else { Some(s.parse::<f64>().map_err(serde::de::Error::custom)?) }
        }
        _ => None,
    })
}

/// A text of a dialog row that may be left empty: an empty string, `null` or a missing key mean
/// "not given".
pub(crate) fn de_opt_string<'de, D>(d: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let v = Option::<String>::deserialize(d)?;
    Ok(v.filter(|s| !s.is_empty()))
}

/// The words of a dialog row: a line of the window is split into the arguments the command line
/// would carry, while a list of words is already the line.
/// A string the window may send as `null` (an image picker with no image): `null` is empty.
pub(crate) fn de_null_string<'de, D>(d: D) -> std::result::Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(de_opt_string(d)?.unwrap_or_default())
}

pub(crate) fn de_words<'de, D>(d: D) -> std::result::Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(match v {
        Some(serde_json::Value::Array(a)) => a.iter().map(value_word).collect(),
        Some(serde_json::Value::String(s)) => s.split_whitespace().map(str::to_string).collect(),
        _ => Vec::new(),
    })
}

/// Four words of a dialog row: the four files of a mosaic, or the four sequences of a split.
pub(crate) fn de_files4<'de, D>(d: D) -> std::result::Result<[String; 4], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let words = de_words(d)?;
    if words.len() != 4 {
        return Err(serde::de::Error::custom(format!("four values are needed, {} were given", words.len())));
    }
    let mut it = words.into_iter();
    Ok([it.next().unwrap_or_default(), it.next().unwrap_or_default(), it.next().unwrap_or_default(), it.next().unwrap_or_default()])
}

/// One word of a list of values, as the line of a command would hold it.
pub(crate) fn value_word(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The nine coefficients of a 3x3 matrix as the rows of a window give them (`m00` to `m22`), or
/// `None` when the window does not show them.
pub(crate) fn matrix_rows(values: &serde_json::Value) -> Option<[[f32; 3]; 3]> {
    let mut m = [[0f32; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            let key = format!("m{i}{j}");
            *cell = values.get(&key).and_then(serde_json::Value::as_f64)? as f32;
        }
    }
    Some(m)
}

/// Parser for commands without arguments.
pub(crate) fn no_args(args: &[String]) -> Result<Value> {
    if args.is_empty() { Ok(Value::Object(Default::default())) } else { Err(Error::param("arguments", "this command takes no arguments")) }
}

/// True when the engine would hold this image as 16-bit integers (USHORT): loaded from a
/// 16-bit file and not turned into float since (`Metadata::`float``). Commands with a
/// distinct the engine USHORT code path use their `_u16` kernels then.
pub(crate) fn plan_ushort(img: &Image) -> bool {
    !img.meta.plan_float && matches!(img.meta.source_format, Some(astrot_core::SampleFormat::U16 | astrot_core::SampleFormat::I16))
}

/// Round every sample to a 16-bit value (the engine stores each USHORT result as a WORD, so the
/// next operation sees rounded data).
pub(crate) fn quantize_words(img: &mut Image) {
    img.map_inplace(|v| f32::from(astrot_stats::robust::word_of(v.clamp(0.0, 1.0))) / 65535.0);
}

/// Replace each 16-bit sample by the float the engine computes from it: `w * (1.0f / 65535)`.
pub(crate) fn to_plan_ushort_floats(img: &mut Image) {
    let inv = 1.0f32 / 65535.0;
    img.map_inplace(|v| f32::from(astrot_stats::robust::word_of(v)) * inv);
}

/// Store `roundf_to_WORD(65535 * v)` as `w / 65535`.
pub(crate) fn store_roundf_words(img: &mut Image) {
    img.map_inplace(|v| f32::from(astrot_stats::robust::roundf_to_word(65535.0 * v)) / 65535.0);
}

/// Convert a the engine-frame rectangle (y = top-left row of the engine's display) into TStar
/// frame. the engine shows FITS row 0 at the bottom whatever `ROWORDER` declares (reference
/// `rowprobe`: a TOP-DOWN and a BOTTOM-UP file crop identically); images read from top-down
/// raster formats (TIFF, PNG) are flipped by the engine on load, so both frames coincide.
pub(crate) fn engine_to_tstar(img: &Image, y: usize, h: usize) -> Result<usize> {
    if img.meta.display_top_down {
        return Ok(y);
    }
    img.height()
        .checked_sub(y)
        .and_then(|v| v.checked_sub(h))
        .ok_or_else(|| Error::param("crop", format!("area exceeds the image height {}", img.height())))
}
