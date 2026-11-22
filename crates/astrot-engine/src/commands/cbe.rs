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
    let mut protect_stars = false;
    let mut flip_h = false;
    let mut flip_v = false;
    let mut rotate = 0.0f64;
    let mut smoothing = 128i32;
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
    // A survey downloads its own reference: the file is needed only without one.
    let reference = match reference {
        Some(r) => r,
        None if !survey.trim().is_empty() => String::new(),
        None => {
            return Err(Error::param(
                "reference",
                "usage: cbe -reference=<aligned survey image>|-survey=<hips> [-gradient] [-protect_stars=on|off]",
            ));
        }
    };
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

fn default_smoothing() -> i32 {
    128
}

fn exec_cbe(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: CbeParams = de(v)?;
    let mut messages = Vec::new();
    let mut source = p.reference.clone();
    let reference = if !p.survey.trim().is_empty() {
        // The dialog of the reference downloads the survey itself and aligns it to the frame.
        let (image, log) = super::hips::reference_for(e, p.survey.trim())?;
        messages.extend(log);
        source = format!("the {} survey", p.survey.trim());
        image
    } else {
        if p.reference.trim().is_empty() {
            return Err(Error::param("reference", "no reference image selected, aborting."));
        }
        astrot_io::load(&p.reference)?
    };
    // ReferenceAlignDialog: the manual flips and rotation the dialog offers before the extraction.
    let reference = if p.flip_h || p.flip_v || p.rotate != 0.0 {
        astrot_ops::cbe::reference_align(&reference, p.flip_h, p.flip_v, p.rotate, 1.0)?
    } else {
        reference
    };
    let img = e.image_mut()?;
    let opts = CbeOptions { protect_stars: p.protect_stars, output_gradient_map: p.gradient, smoothing: p.smoothing };
    extract(img, Some(&reference), opts)?;
    let mut out = Outcome::default();
    out.messages.extend(messages);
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
        summary: "AstroT Catalog Background Extraction: subtract the gradient measured against an aligned survey reference",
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
        assert!(parse_cbe(&args(&[])).is_err());
        assert!(parse_cbe(&args(&["-gradient"])).is_err());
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
