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
// This file is derived from or incorporates code from VeraLux Suite
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.  Original copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

pub(crate) mod aavso_batch;
pub(crate) mod acquisition;
pub(crate) mod ai_ops;
pub(crate) mod ai_runtime;
pub(crate) mod annotate;
mod annotate_objects;
mod asnet;
pub(crate) mod astrobin;
mod astrometric;
pub(crate) mod astrospike;
mod atrous;
mod background;
pub(crate) mod batch_process;
mod blemish_tools;
mod border;
mod catalogue;
mod cbe;
mod cfa;
mod classical_denoise;
mod color_tools;
pub mod colour;
#[cfg(test)]
mod composite_tests;
mod continuum;
mod continuum_photometry;
mod convert_fits;
mod convo_extra;
mod curves_tools;
mod cut;
pub(crate) mod debayer;
mod derotate;
mod downloads;
mod export_tools;
pub(crate) mod external_tools;
mod fft;
mod fieldrot;
mod fileops;
mod filters;
mod focal_plane;
mod freqsep;
mod gaia_library;
mod geometry;
mod gpu_retry;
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
pub(crate) mod icc;
mod info;
mod inspect;
mod io;
mod isophote;
mod lightcurve;
pub(crate) mod live_filters;
pub(crate) mod live_run;
mod masks;
pub(crate) mod measure;
mod misc;
mod models;
pub mod moving;
mod mpc;
mod mpp;
mod narrowband;
mod native_solve;
mod nbextract;
mod palette;
pub(crate) mod panelstats;
pub(crate) mod params;
mod parse;
pub(crate) mod pcc;
mod pcc_distribution;
mod peeker_sip;
pub mod period;
mod pixel;
pub(crate) mod pixelmath;
mod planetproj;
mod plot;
pub(crate) mod proc;
pub(crate) mod process_dialogs;
mod project;
mod proof;
mod psfview;
mod raw_editor;
mod rcastro;
mod region;
mod registration;
mod regshift;
pub mod rgbalign;
mod seq_platesolve;
mod seqmeta;
mod seqproc;
mod seqreg;
mod sequence;
mod sequence_tools;
mod seqwrap;
mod settings;
pub mod solar_objects;
pub(crate) mod surface_mosaic;
pub mod timeseries;
pub(crate) use io::{expand_home, find_input};

/// Why two images of these sizes (width, height, channels) cannot be used together.
pub(crate) fn unlike(a: (usize, usize, usize), b: (usize, usize, usize)) -> String {
    if (a.0, a.1) == (b.0, b.1) {
        return format!("The images have a different number of channels ({} and {}): use two mono images or two color images", a.2, b.2);
    }
    format!("The images have different sizes: {}x{} and {}x{}", a.0, a.1, b.0, b.1)
}
pub(crate) use settings::publish_fftw;
mod settings_table;
mod signature_insert;
mod slap;
mod snr;
pub(crate) mod solar;
mod spcc_options;
mod spectral;
mod stars;
mod statistics;
mod stretch;
mod tilt;
mod tools_extra;
pub(crate) mod top_down;
mod updates;
pub(crate) mod veralux;
pub(crate) mod web_export;
pub use pcc_distribution::{CalibrationPoint, parse_distribution, read_distribution};
pub use process_dialogs::{display_luts, generate_tstar_mask, lut_lookup, shapes_mask};
pub use spectral::{SpccCurveRole, SpccLists, SpccPlotCurve, SpccViewerQuery, spcc_lists, spcc_selection_curves};

/// The tools that work on a mono or a colour frame: on two channels, or more than three, each
/// channel goes through them as a mono frame.
pub(crate) const EACH_CHANNEL: &[&str] =
    &["denoise", "multiscale_decomp", "subsky", "veralux_curves", "veralux_nox", "veralux_revela", "veralux_silentium"];

/// The tools that read the colour of a frame and give back three channels: other channels would
/// be lost.
pub(crate) const MONO_OR_RGB: &[&str] = &["selective_lum", "veralux_alchemy", "veralux_starcomposer", "veralux_vectra", "wavescale_hdr"];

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
    ("deconvolution", &["-method=tstar"]),
    ("rl", &["-method=rl"]),
    ("sb", &["-method=sb"]),
    ("wiener", &["-method=wiener"]),
    ("vancittert", &["-method=vancittert"]),
    ("seqstarnet", &["-method=sequence"]),
    ("convertraw", &["-raw"]),
    ("linear_match", &["-method=line"]),
    ("linearmatch", &["-method=line"]),
    ("atrous", &["-mode=atrous"]),
    ("wavelet", &["-mode=layers"]),
    ("wrecons", &["-mode=reconstruct"]),
    ("pixel_math", &["-mode=tstar"]),
    ("image_blend", &[]),
    ("clone_stamp", &["-mode=stamp"]),
    ("clone_dab", &["-mode=stamp"]),
    // `AlignChannels`: the channels aligned on the green one, which stays in place.
    ("align_channels", &["-ref=1"]),
    // The engine `satu amount [background_factor [hue_range_index]]`: the HSL model of the engine.
    ("satu", &["-mode=pipeline"]),
    ("satchroma", &["-mode=chroma"]),
    ("threshlo", &["-mode=clip-low"]),
    ("threshhi", &["-mode=clip-high"]),
    ("imgstats", &["-full"]),
    ("histo", &["-dat"]),
    ("project_new", &["-mode=workspace"]),
    ("new_project", &["-mode=project"]),
    ("new", &["-mode=image"]),
];

/// The canned words of an alias of a consolidated tool, empty for a canonical name.
/// Whether RCAstro parameters only manage the CLI and need no image.
pub(crate) fn rcastro_is_management(p: &Value) -> bool {
    rcastro::is_management(p)
}

pub(crate) fn alias_words(name: &str) -> &'static [&'static str] {
    let l = name.to_ascii_lowercase();
    ALIAS_WORDS.iter().find(|(n, _)| *n == l).map(|(_, w)| *w).unwrap_or(&[])
}

/// Whether `name` is one of the command that take `-mask` (the engine).
pub(crate) fn mask_aware(name: &str) -> bool {
    masks::MASK_AWARE.contains(&name)
}

pub use masks::limited_by_mask;

/// `blend_fits_with_mask` on the engine frame: see [`masks::blend_processed`].
pub(crate) fn blend_processed(e: &mut crate::Engine, original: &astrot_core::Image, byte_depth: bool) {
    masks::blend_processed(e, original, byte_depth)
}

/// True when the loaded image is stored as bytes (`orig_bitpix` of the reference is BYTE_IMG).
pub(crate) fn plan_depth_is_byte(img: &Image) -> bool {
    matches!(cfa::plan_depth(img), astrot_stats::imstats::Depth::Byte)
}
mod unwarp;
pub(crate) mod wcs_check;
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
    v.extend(moving::specs());
    v.extend(period::specs());
    v.extend(solar_objects::specs());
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
    v.extend(rgbalign::specs());
    v.extend(hdr::specs());
    v.extend(lightcurve::specs());
    v.extend(measure::specs());
    v.extend(aavso_batch::specs());
    v.extend(narrowband::specs());
    v.extend(signature_insert::specs());
    v.extend(slap::specs());
    v.extend(solar::specs());
    v.extend(blemish_tools::specs());
    v.extend(catalogue::specs());
    v.extend(hunter::specs());
    v.extend(pcc::specs());
    v.extend(pcc_distribution::specs());
    v.extend(plot::specs());
    v.extend(focal_plane::specs());
    v.extend(snr::specs());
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
    v.extend(batch_process::specs());
    v.extend(surface_mosaic::specs());
    v.extend(web_export::specs());
    v.extend(tools_extra::specs());
    v.extend(ai_ops::specs());
    v.extend(external_tools::specs());
    v.extend(annotate_objects::specs());
    v.extend(annotate::specs());

    v.extend(psfview::specs());

    v.extend(proof::specs());

    v.extend(fieldrot::specs());

    v.extend(rcastro::specs());
    v.extend(downloads::specs());
    v.extend(ai_runtime::specs());
    v.extend(models::specs());
    v.extend(updates::specs());
    v.extend(project::specs());
    v.extend(convert_fits::specs());
    v.extend(crate::frames::specs());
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

/// Convert an engine-frame rectangle (y = top-left row of the engine's display) into the reference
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

/// Whether `img` is the mosaic of a colour sensor, not debayered yet.
pub(crate) fn is_mosaic(img: &Image) -> bool {
    geometry::is_mosaic(img)
}

/// The commands that make each pixel out of its neighbours, whatever their colour in a mosaic.
const MIX_NEIGHBOURS: [&str; 11] =
    ["classical_denoise", "clahe", "convo", "deconv", "denoise", "epf", "fmedian", "gauss", "multiscale_decomp", "unsharp", "wavelets"];

/// What is left to say and to set after a command ran on a mosaic: a colour image made from it is
/// no mosaic any more, and mixed colours are told.
pub(crate) fn after_mosaic(canon: &str, img: &mut Image, out: &mut crate::Outcome) {
    if img.channels() > 1 {
        for key in ["BAYERPAT", "XBAYROFF", "YBAYROFF"] {
            img.meta.remove(key);
        }
    } else if MIX_NEIGHBOURS.contains(&canon) && is_mosaic(img) {
        out.messages.push(geometry::MIXED_COLORS.into());
    }
}
