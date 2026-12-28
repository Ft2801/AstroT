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

use astrot_core::{Error, Result};
use astrot_ops::cbe::{CbeOptions, extract};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// `cbe [-reference=<file>|-survey=<hips>] [-gradient] [-protect_stars=on|off] [-flip_h] [-flip_v] [-rotate=]`.
///
/// The reference is either a survey image already aligned to the target or the survey of the
/// dialog, which downloads it from HiPS, reprojects it onto the WCS of the frame and lets the
/// caller flip and rotate it as `ReferenceAlignDialog` does before the extraction.
fn parse_cbe(args: &[String]) -> Result<Value> {
    let mut reference = None;
    let mut survey = String::new();
    let mut gradient = false;
    let mut protect_stars = true;
    let mut flip_h = false;
    let mut flip_v = false;
    let mut rotate = 0.0f64;
    let mut smoothing = 256i32;
    for a in args {
        if a == "-gradient" {
            gradient = true;
            continue;
        }
        let Some(opt) = a.strip_prefix('-') else {
            return Err(Error::param("arguments", format!("Unexpected argument {a}, aborting.")));
        };
        let Some((key, val)) = opt.split_once('=') else {
            return Err(Error::param("arguments", format!("{a} needs a value, aborting.")));
        };
        match key {
            "reference" => reference = Some(val.to_string()),
            "survey" => survey = val.to_string(),
            "protect_stars" => protect_stars = words::boolean(val, key)?,
            "flip_h" => flip_h = words::boolean(val, key)?,
            "flip_v" => flip_v = words::boolean(val, key)?,
            "smoothing" | "scale" => {
                let v: i32 =
                    val.parse().map_err(|_| Error::param("smoothing", format!("-smoothing={val}, it is not a number of pixels")))?;
                if !(16..=1024).contains(&v) {
                    return Err(Error::param("smoothing", "the smoothing scale runs from 16 to 1024 pixels"));
                }
                smoothing = v;
            }
            "rotate" => {
                let angle: f64 =
                    val.parse().map_err(|_| Error::param("rotate", format!("-rotate={val}, it is not a number of degrees")))?;
                if !angle.is_finite() || !(-180.0..=180.0).contains(&angle) {
                    return Err(Error::param("rotate", "-rotate runs from -180 to 180 degrees"));
                }
                rotate = angle;
            }
            _ => return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting."))),
        }
    }
    // Without a reference on disk the survey is downloaded, the one of the window when none is named.
    let reference = reference.unwrap_or_default();
    if reference.trim().is_empty() && survey.trim().is_empty() {
        survey = super::params::CBE_SURVEY.to_string();
    }
    ser(&serde_json::json!({
        "reference": reference,
        "survey": survey,
        "gradient": gradient,
        "protect_stars": protect_stars,
        "flip_h": flip_h,
        "flip_v": flip_v,
        "rotate": rotate,
        "smoothing": smoothing,
    }))
}

#[derive(serde::Deserialize)]
struct CbeParams {
    reference: String,
    #[serde(default)]
    survey: String,
    gradient: bool,
    #[serde(default = "default_protect_stars")]
    protect_stars: bool,
    #[serde(default)]
    flip_h: bool,
    #[serde(default)]
    flip_v: bool,
    #[serde(default)]
    rotate: f64,
    #[serde(default = "default_smoothing")]
    smoothing: i32,
}

fn default_protect_stars() -> bool {
    true
}

fn default_smoothing() -> i32 {
    256
}

/// Plate solves the active image when it carries no usable solution: with ASTAP when it is
/// installed, else (or when ASTAP does not find the field) with the native solver, which needs the
/// centre and the scale in the header. The solution stays in the image.
fn solve_if_needed(e: &mut Engine, messages: &mut Vec<String>) -> Result<()> {
    let header = |img: &astrot_core::Image, key: &str| img.meta.get_f64(key).filter(|v| v.is_finite());
    let (ra, dec, scale) = {
        let img = e.image()?;
        let usable = |w: &astrot_core::wcs::Wcs| {
            let det = w.cd[0] * w.cd[3] - w.cd[1] * w.cd[2];
            det.is_finite() && det.abs() > 1e-20
        };
        if astrot_core::wcs::Wcs::from_meta(&img.meta).as_ref().is_some_and(usable) {
            return Ok(());
        }
        let scale = match (header(img, "XPIXSZ"), header(img, "FOCALLEN")) {
            (Some(px), Some(focal)) if px > 0.0 && focal > 0.0 => 206.265 * px / focal,
            _ => 0.0,
        };
        (header(img, "RA").unwrap_or(0.0), header(img, "DEC").unwrap_or(0.0), scale)
    };
    e.require_online("cbe")?;
    messages.push("The image is not plate solved: solving it first...".to_string());
    astrot_core::live::flush(messages);
    let hinted = (ra != 0.0 || dec != 0.0) && scale > 0.0;
    let mut why = String::new();
    if super::ai_ops::astap_executable(e).is_some() {
        match super::ai_ops::exec_platesolve(e, &serde_json::json!({ "ra": ra, "dec": dec, "pixelscale": scale })) {
            Ok(out) => {
                messages.extend(out.messages);
                return Ok(());
            }
            Err(err) => why = err.to_string(),
        }
    }
    if hinted {
        match super::native_solve::exec(e, &serde_json::json!({ "ra": ra, "dec": dec, "pixelscale": scale })) {
            Ok(out) => {
                messages.extend(out.messages);
                return Ok(());
            }
            Err(err) => why = err.to_string(),
        }
    }
    if !why.is_empty() {
        messages.push(why);
        astrot_core::live::flush(messages);
    }
    Err(Error::param(
        "cbe",
        "The image could not be plate solved by itself. Solve it with Plate Solving, then run Catalog Background Extraction again.",
    ))
}

fn exec_cbe(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: CbeParams = de(v)?;
    let mut messages = Vec::new();
    let mut source = p.reference.clone();
    let reference = if !p.survey.trim().is_empty() {
        // The dialog of the reference downloads the survey itself and aligns it to the frame.
        solve_if_needed(e, &mut messages)?;
        let (image, log) = super::hips::reference_for(e, p.survey.trim())?;
        messages.extend(log);
        source = format!("the {} survey", p.survey.trim());
        image
    } else {
        if p.reference.trim().is_empty() {
            return Err(Error::param("reference", "no reference image selected, aborting."));
        }
        astrot_io::load(super::io::find_input(e, &super::io::expand_home(p.reference.trim()))?)?
    };
    // ReferenceAlignDialog: the manual flips and rotation the dialog offers before the extraction.
    let reference = if p.flip_h || p.flip_v || p.rotate != 0.0 {
        astrot_ops::cbe::reference_align(&reference, p.flip_h, p.flip_v, p.rotate, 1.0)?
    } else {
        reference
    };
    let img = e.image_mut()?;
    let opts = CbeOptions { protect_stars: p.protect_stars, output_gradient_map: p.gradient, smoothing: p.smoothing };
    let found = extract(img, &reference, opts)?;
    let mut out = Outcome::default();
    out.messages.extend(messages);
    for (c, m) in found.iter().enumerate() {
        out.messages.push(format!("Channel {}: correlation with the reference {:.2}", c + 1, m.correlation));
    }
    if p.gradient {
        out.messages.push("Catalog background extraction: the image is now the gradient map".to_string());
    } else {
        out.messages.push(format!("Catalog background extraction: gradient subtracted using {source}"));
    }
    Ok(out)
}

/// The executor of `cbe`, for the tests of the survey path that live with the HiPS command.
#[cfg(test)]
pub(super) fn exec_cbe_for_test(e: &mut Engine, v: &Value) -> Result<Outcome> {
    exec_cbe(e, v)
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "cbe",
        aliases: &["catalog_background_extraction", "catalogbg"],
        usage: "cbe [-reference=<file>|-survey=<hips>] [-smoothing=<16..1024>] [-gradient] [-protect_stars=on|off] [-flip_h=on|off] [-flip_v=on|off] [-rotate=<deg>]",
        summary: "Catalog Background Extraction: subtract the gradient measured against an aligned survey reference",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_cbe,
        exec: exec_cbe,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_the_reference_and_flags() {
        let v = parse_cbe(&args(&["-reference=ref.fit", "-gradient", "-protect_stars=on"])).unwrap_or_default();
        assert_eq!(v["reference"], "ref.fit");
        assert_eq!(v["gradient"], true);
        assert_eq!(v["protect_stars"], true);
    }

    #[test]
    fn reference_is_required() {
        // Without a reference and a survey: the survey of the window.
        assert_eq!(parse_cbe(&args(&[])).unwrap_or_default()["survey"], "CDS/P/DSS2/red");
        assert_eq!(parse_cbe(&args(&["-gradient"])).unwrap_or_default()["survey"], "CDS/P/DSS2/red");
        // The dialog opens on an empty field; the executor refuses to run without a reference.
        assert_eq!(parse_cbe(&args(&["-reference="])).unwrap_or_default()["reference"], "");
        let mut e = Engine::new();
        let err = exec_cbe(&mut e, &serde_json::json!({"reference": "", "gradient": false, "protect_stars": false}));
        assert!(err.is_err());
    }

    #[test]
    fn a_survey_needs_no_reference_file() {
        // `new CBE()` of the console and `cbe -survey=` download their own reference.
        let v = parse_cbe(&args(&["-survey=CDS/P/DSS2/red", "-scale=256"])).unwrap_or_default();
        assert_eq!((v["survey"].as_str(), v["reference"].as_str(), v["smoothing"].as_i64()), (Some("CDS/P/DSS2/red"), Some(""), Some(256)));
    }

    #[test]
    fn rejects_unknown_options() {
        assert!(parse_cbe(&args(&["-reference=ref.fit", "-bogus=1"])).is_err());
        assert!(parse_cbe(&args(&["-reference=ref.fit", "-protect_stars=maybe"])).is_err());
        assert!(parse_cbe(&args(&["ref.fit"])).is_err());
    }
}
