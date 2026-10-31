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
//
// This file is derived from or incorporates code from RapidRAW
// (https://github.com/CyberTimon/RapidRAW), Copyright (C) Timon Kach,
// licensed under AGPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};
use astrot_ops::raw_editor::{CurvePoint, RawEditorParams, apply};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const HSL_BANDS: [&str; 8] = ["red", "orange", "yellow", "green", "aqua", "blue", "purple", "magenta"];

/// `x,y,x,y,...` in TStar's curve coordinates (`[0, 255]`, increasing x).
fn parse_curve(s: &str) -> Result<Vec<CurvePoint>> {
    let mut vals = Vec::new();
    for tok in s.split(',') {
        let tok = tok.trim();
        if tok.is_empty() {
            continue;
        }
        let v: f32 = tok.parse().map_err(|_| Error::param("curve", format!("{tok} is not a number, aborting.")))?;
        if !v.is_finite() {
            return Err(Error::param("curve", "curve coordinates must be finite, aborting."));
        }
        vals.push(v);
    }
    if vals.len() < 4 || vals.len() % 2 != 0 {
        return Err(Error::param("curve", "a curve needs at least two x,y control points, aborting."));
    }
    let mut out = Vec::with_capacity(vals.len() / 2);
    for pair in vals.chunks_exact(2) {
        if !(0.0..=255.0).contains(&pair[0]) || !(0.0..=255.0).contains(&pair[1]) {
            return Err(Error::param("curve", "curve coordinates run from 0 to 255, aborting."));
        }
        out.push(CurvePoint { x: pair[0], y: pair[1] });
    }
    if out.windows(2).any(|w| w[1].x <= w[0].x) {
        return Err(Error::param("curve", "curve control points must have increasing x, aborting."));
    }
    Ok(out)
}

fn finite(key: &str, v: f64) -> Result<f32> {
    if !v.is_finite() {
        return Err(Error::param(key, format!("{key} must be a finite number, aborting.")));
    }
    Ok(v as f32)
}

/// One optional control-point list per curve slot: luma, red, green, blue.
type CurveSet = (Option<Vec<CurvePoint>>, Option<Vec<CurvePoint>>, Option<Vec<CurvePoint>>, Option<Vec<CurvePoint>>);

pub(crate) fn parse_raw_editor(args: &[String]) -> Result<Value> {
    let mut p = RawEditorParams::default();
    let mut curves: Option<CurveSet> = None;
    for a in args {
        let Some(opt) = a.strip_prefix('-') else {
            return Err(Error::param("arguments", format!("Unexpected argument {a}, aborting.")));
        };
        let (key, val) = opt.split_once('=').ok_or_else(|| Error::param("arguments", format!("{a} needs a value, aborting.")))?;
        match key {
            "exposure" => p.exposure = finite(key, words::num(val, key)?)?,
            "brightness" => p.brightness = finite(key, words::num(val, key)?)?,
            "contrast" => p.contrast = finite(key, words::num(val, key)?)?,
            "highlights" => p.highlights = finite(key, words::num(val, key)?)?,
            "shadows" => p.shadows = finite(key, words::num(val, key)?)?,
            "whites" => p.whites = finite(key, words::num(val, key)?)?,
            "blacks" => p.blacks = finite(key, words::num(val, key)?)?,
            "temperature" => p.temperature = finite(key, words::num(val, key)?)?,
            "tint" => p.tint = finite(key, words::num(val, key)?)?,
            "saturation" => p.saturation = finite(key, words::num(val, key)?)?,
            "vibrance" => p.vibrance = finite(key, words::num(val, key)?)?,
            "red_hue" => p.red_hue = finite(key, words::num(val, key)?)?,
            "green_hue" => p.green_hue = finite(key, words::num(val, key)?)?,
            "blue_hue" => p.blue_hue = finite(key, words::num(val, key)?)?,
            "red_sat" => p.red_sat = finite(key, words::num(val, key)?)?,
            "green_sat" => p.green_sat = finite(key, words::num(val, key)?)?,
            "blue_sat" => p.blue_sat = finite(key, words::num(val, key)?)?,
            "shadows_tint" => p.shadows_tint = finite(key, words::num(val, key)?)?,
            "sharpness" => p.sharpness = finite(key, words::num(val, key)?)?,
            "clarity" => p.clarity = finite(key, words::num(val, key)?)?,
            "structure" => p.structure = finite(key, words::num(val, key)?)?,
            "dehaze" => p.dehaze = finite(key, words::num(val, key)?)?,
            "luma_nr" => p.luma_nr = finite(key, words::num(val, key)?)?,
            "color_nr" => p.color_nr = finite(key, words::num(val, key)?)?,
            "ca_red_cyan" => p.ca_red_cyan = finite(key, words::num(val, key)?)?,
            "ca_blue_yellow" => p.ca_blue_yellow = finite(key, words::num(val, key)?)?,
            "vignette_amount" => p.vignette_amount = finite(key, words::num(val, key)?)?,
            "vignette_midpoint" => p.vignette_midpoint = finite(key, words::num(val, key)?)?,
            "vignette_roundness" => p.vignette_roundness = finite(key, words::num(val, key)?)?,
            "vignette_feather" => p.vignette_feather = finite(key, words::num(val, key)?)?,
            "grain_amount" => p.grain_amount = finite(key, words::num(val, key)?)?,
            "grain_size" => p.grain_size = finite(key, words::num(val, key)?)?,
            "grain_roughness" => p.grain_roughness = finite(key, words::num(val, key)?)?,
            "grading_blending" => p.grading_blending = finite(key, words::num(val, key)?)?,
            "grading_balance" => p.grading_balance = finite(key, words::num(val, key)?)?,
            "shadows_hue" => p.shadows_hue = finite(key, words::num(val, key)?)?,
            "shadows_sat" => p.shadows_sat = finite(key, words::num(val, key)?)?,
            "shadows_lum" => p.shadows_lum = finite(key, words::num(val, key)?)?,
            "midtones_hue" => p.midtones_hue = finite(key, words::num(val, key)?)?,
            "midtones_sat" => p.midtones_sat = finite(key, words::num(val, key)?)?,
            "midtones_lum" => p.midtones_lum = finite(key, words::num(val, key)?)?,
            "highlights_hue" => p.highlights_hue = finite(key, words::num(val, key)?)?,
            "highlights_sat" => p.highlights_sat = finite(key, words::num(val, key)?)?,
            "highlights_lum" => p.highlights_lum = finite(key, words::num(val, key)?)?,
            "luma_curve" | "red_curve" | "green_curve" | "blue_curve" => {
                let c = parse_curve(val)?;
                let slot = curves.get_or_insert((None, None, None, None));
                match key {
                    "luma_curve" => slot.0 = Some(c),
                    "red_curve" => slot.1 = Some(c),
                    "green_curve" => slot.2 = Some(c),
                    _ => slot.3 = Some(c),
                }
            }
            _ => {
                let Some(band_key) = key.strip_prefix("hsl_") else {
                    return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
                };
                let (band, field) =
                    band_key.rsplit_once('_').ok_or_else(|| Error::param("arguments", format!("Unknown parameter {a}, aborting.")))?;
                let Some(idx) = HSL_BANDS.iter().position(|b| *b == band) else {
                    return Err(Error::param("arguments", format!("Unknown HSL band {band}, aborting.")));
                };
                let v = finite(key, words::num(val, key)?)?;
                match field {
                    "hue" => {
                        p.set_hsl(idx, 0, v);
                    }
                    "sat" => {
                        p.set_hsl(idx, 1, v);
                    }
                    "lum" => {
                        p.set_hsl(idx, 2, v);
                    }
                    _ => return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting."))),
                }
            }
        }
    }
    if let Some((l, r, g, b)) = curves {
        if let Some(c) = l {
            p.luma_curve = c;
        }
        if let Some(c) = r {
            p.red_curve = c;
        }
        if let Some(c) = g {
            p.green_curve = c;
        }
        if let Some(c) = b {
            p.blue_curve = c;
        }
    }
    ser(&p)
}

fn exec_raw_editor(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: RawEditorParams = de(v)?;
    apply(e.image_mut()?, &p)?;
    Ok(Outcome::msg(if p.is_identity() {
        "Raw editor: identity parameters, the image is unchanged".to_string()
    } else {
        "Raw editor applied".to_string()
    }))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "raw_editor",
        aliases: &["raweditor", "raw_edit"],
        usage: "raw_editor [-exposure=] [-brightness=] [-contrast=] [-highlights=] [-shadows=] [-whites=] [-blacks=] \
                [-temperature=] [-tint=] [-saturation=] [-vibrance=] [-red_hue=] [-green_hue=] [-blue_hue=] \
                [-red_sat=] [-green_sat=] [-blue_sat=] [-shadows_tint=] \
                [-shadows_hue=] [-shadows_sat=] [-shadows_lum=] [-midtones_hue=] [-midtones_sat=] [-midtones_lum=] \
                [-highlights_hue=] [-highlights_sat=] [-highlights_lum=] [-grading_blending=] [-grading_balance=] \
                [-hsl_<red|orange|yellow|green|aqua|blue|purple|magenta>_<hue|sat|lum>=] \
                [-sharpness=] [-clarity=] [-structure=] [-dehaze=] [-luma_nr=] [-color_nr=] \
                [-ca_red_cyan=] [-ca_blue_yellow=] \
                [-vignette_amount=] [-vignette_midpoint=] [-vignette_roundness=] [-vignette_feather=] \
                [-grain_amount=] [-grain_size=] [-grain_roughness=] \
                [-luma_curve=x,y,...] [-red_curve=x,y,...] [-green_curve=x,y,...] [-blue_curve=x,y,...]",
        summary: "AstroT RawEditor (Light and Color): tone, white balance, calibration, HSL, grading, detail, vignette and grain",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_raw_editor,
        exec: exec_raw_editor,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_full_parameter_surface() {
        let args: Vec<String> = [
            "-exposure=1.5",
            "-contrast=0.4",
            "-hsl_orange_sat=-0.5",
            "-shadows_hue=210",
            "-luma_curve=0,10,128,140,255,250",
            "-vignette_amount=-0.4",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let v = parse_raw_editor(&args).unwrap();
        let p: RawEditorParams = serde_json::from_value(v).unwrap();
        assert_eq!(p.exposure, 1.5);
        assert_eq!(p.hsl_orange_sat, -0.5);
        assert_eq!(p.shadows_hue, 210.0);
        assert_eq!(p.luma_curve.len(), 3);
        assert_eq!(p.vignette_amount, -0.4);
    }

    #[test]
    fn rejects_unknown_and_malformed_options() {
        let err = |s: &str| parse_raw_editor(&[s.to_string()]).is_err();
        assert!(err("-nope=1"));
        assert!(err("-exposure"));
        assert!(err("-exposure=nan"));
        assert!(err("-luma_curve=0,0"));
        assert!(err("-luma_curve=255,255,0,0"));
        assert!(err("-hsl_pink_hue=1"));
        assert!(err("stray"));
    }

    #[test]
    fn empty_arguments_are_the_identity() {
        let v = parse_raw_editor(&[]).unwrap();
        let p: RawEditorParams = serde_json::from_value(v).unwrap();
        assert!(p.is_identity());
        assert_eq!(RawEditorParams::default(), p);
    }
}
