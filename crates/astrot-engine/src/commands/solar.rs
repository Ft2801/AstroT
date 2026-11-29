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
// This file is an original work of AstroT; the processing it drives is the port of
// ImPPG in astrot-ops (see crates/astrot-ops/src/imppg.rs).
// -----------------------------------------------------------------------------

//! `solar_process`: the post-processing of a solar (or lunar, planetary) stack in one step:
//! normalisation, Lucy-Richardson deconvolution, a chain of unsharp masks and a free tone curve
//! (astrot_ops::imppg), then the colour of a solar palette. The settings are a non-destructive
//! preset: they can come from a settings file (`-preset=`), be written to one (`-save_preset=`),
//! and `-stage=` keeps the result of one step (the sharpened stack, the masked one) for the
//! comparisons of each step.

use astrot_core::{Error, Image, Result};
use astrot_ops::imppg::{self, Settings, ToneCurve, UnsharpMask};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::json;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const USAGE: &str = "solar_process [-preset=file.xml] [-normalize -norm_min=0 -norm_max=1] [-lr_sigma=1.3] [-lr_iters=30] [-deringing] \
[-masks=adaptive,sigma,min,max,threshold,width;...] [-curve=x,y;x,y;...] [-linear] [-gamma=g] [-palette=NAME] [-stage=final|sharpened|masked] \
[-save_preset=file.xml]";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SolarParams {
    #[serde(default)]
    pub preset: String,
    #[serde(default)]
    pub normalize: bool,
    #[serde(default)]
    pub norm_min: f64,
    #[serde(default = "one")]
    pub norm_max: f64,
    #[serde(default = "one")]
    pub lr_sigma: f64,
    #[serde(default)]
    pub lr_iters: f64,
    #[serde(default)]
    pub deringing: bool,
    #[serde(default = "neutral_mask")]
    pub masks: String,
    #[serde(default = "identity_curve")]
    pub curve: String,
    #[serde(default = "yes")]
    pub smooth: bool,
    #[serde(default)]
    pub gamma_mode: bool,
    #[serde(default = "one")]
    pub gamma: f64,
    #[serde(default)]
    pub palette: String,
    #[serde(default = "final_stage")]
    pub stage: String,
    #[serde(default)]
    pub save_preset: String,
}

fn one() -> f64 {
    1.0
}
fn yes() -> bool {
    true
}
fn neutral_mask() -> String {
    "0,1.3,1,1,0.01,0.1".into()
}
fn identity_curve() -> String {
    "0,0;1,1".into()
}
fn final_stage() -> String {
    "final".into()
}

impl Default for SolarParams {
    fn default() -> Self {
        Self {
            preset: String::new(),
            normalize: false,
            norm_min: 0.0,
            norm_max: 1.0,
            lr_sigma: 1.0,
            lr_iters: 0.0,
            deringing: false,
            masks: neutral_mask(),
            curve: identity_curve(),
            smooth: true,
            gamma_mode: false,
            gamma: 1.0,
            palette: String::new(),
            stage: final_stage(),
            save_preset: String::new(),
        }
    }
}

/// `adaptive,sigma,min,max,threshold,width` per mask, the masks separated by `;`.
pub(crate) fn masks_of(text: &str) -> Result<Vec<UnsharpMask>> {
    let mut out = Vec::new();
    for m in text.split(';').map(str::trim).filter(|m| !m.is_empty()) {
        let v: Vec<f32> = m
            .split(',')
            .map(|x| x.trim().parse::<f32>().map_err(|_| Error::param("masks", format!("{m}: six numbers per mask"))))
            .collect::<Result<_>>()?;
        if v.len() != 6 {
            return Err(Error::param("masks", format!("{m}: six numbers per mask (adaptive, sigma, min, max, threshold, width)")));
        }
        if v[1] <= 0.0 || v[5] <= 0.0 {
            return Err(Error::param("masks", "the sigma and the width of a mask must be positive"));
        }
        out.push(UnsharpMask { adaptive: v[0] != 0.0, sigma: v[1], amount_min: v[2], amount_max: v[3], threshold: v[4], width: v[5] });
    }
    if out.is_empty() {
        out.push(UnsharpMask::default());
    }
    Ok(out)
}

pub(crate) fn masks_text(masks: &[UnsharpMask]) -> String {
    masks
        .iter()
        .map(|m| format!("{},{},{},{},{},{}", u8::from(m.adaptive), m.sigma, m.amount_min, m.amount_max, m.threshold, m.width))
        .collect::<Vec<_>>()
        .join(";")
}

/// `x,y` per point, the points separated by `;`.
pub(crate) fn points_of(text: &str) -> Result<Vec<(f32, f32)>> {
    text.split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut it = p.split(',').map(|v| v.trim().parse::<f32>());
            match (it.next(), it.next(), it.next()) {
                (Some(Ok(x)), Some(Ok(y)), None) => Ok((x, y)),
                _ => Err(Error::param("curve", format!("{p}: a point is x,y"))),
            }
        })
        .collect()
}

pub(crate) fn points_text(points: &[(f32, f32)]) -> String {
    points.iter().map(|(x, y)| format!("{x},{y}")).collect::<Vec<_>>().join(";")
}

/// The settings of the parameters (the rows of the window or of a script line).
pub(crate) fn settings_of(p: &SolarParams) -> Result<Settings> {
    if !(0.0..=1000.0).contains(&p.lr_iters) {
        return Err(Error::param("lr_iters", "the iterations run from 0 to 1000"));
    }
    if p.lr_iters >= 0.5 && !(p.lr_sigma >= 0.5 && p.lr_sigma <= 100.0) {
        return Err(Error::param("lr_sigma", "the sigma of the deconvolution runs from 0.5 to 100"));
    }
    let mut curve = ToneCurve::from_points(&points_of(&p.curve)?, p.smooth)?;
    if p.gamma_mode {
        if p.gamma.is_nan() || p.gamma <= 0.0 {
            return Err(Error::param("gamma", "the gamma must be positive"));
        }
        curve.set_gamma(true, p.gamma as f32);
    }
    Ok(Settings {
        normalization: p.normalize.then_some((p.norm_min as f32, p.norm_max as f32)),
        lr_sigma: p.lr_sigma as f32,
        lr_iterations: p.lr_iters.round() as u32,
        deringing: p.deringing,
        masks: masks_of(&p.masks)?,
        curve,
    })
}

/// The parameters of settings read from a file.
pub(crate) fn params_of(s: &Settings, base: &SolarParams) -> SolarParams {
    let (normalize, norm_min, norm_max) = match s.normalization {
        Some((a, b)) => (true, a as f64, b as f64),
        None => (false, 0.0, 1.0),
    };
    SolarParams {
        preset: String::new(),
        normalize,
        norm_min,
        norm_max,
        lr_sigma: s.lr_sigma as f64,
        lr_iters: s.lr_iterations as f64,
        deringing: s.deringing,
        masks: masks_text(&s.masks),
        curve: points_text(s.curve.points()),
        smooth: s.curve.smooth,
        gamma_mode: s.curve.is_gamma(),
        gamma: s.curve.gamma() as f64,
        ..base.clone()
    }
}

/// The rows of the window from a settings file: the processing rows come from `xml`, the others
/// (the palette, the result shown) stay as they are in `values`.
pub fn preset_values(xml: &str, values: &Value) -> Result<Value> {
    let base: SolarParams = serde_json::from_value(values.clone()).unwrap_or_default();
    let p = params_of(&imppg::from_xml(xml)?, &base);
    let new = ser(&p)?;
    let mut out = if values.is_object() { values.clone() } else { json!({}) };
    if let (Some(map), Some(new)) = (out.as_object_mut(), new.as_object()) {
        for (k, v) in new {
            if !matches!(k.as_str(), "preset" | "save_preset" | "palette" | "stage") {
                map.insert(k.clone(), v.clone());
            }
        }
    }
    Ok(out)
}

/// The settings file of the rows of the window.
pub fn preset_xml(values: &Value) -> Result<String> {
    let p: SolarParams = de(values)?;
    Ok(imppg::to_xml(&settings_of(&p)?))
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = SolarParams::default();
    for a in args {
        if !a.starts_with('-') {
            return Err(Error::param("solar_process", format!("Unknown argument {a}, aborting.")));
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        let text = || words::opt(args, key).unwrap_or("").to_string();
        let num = || -> Result<f64> { text().parse::<f64>().map_err(|_| Error::param(key, format!("{a}: a number is expected"))) };
        match key {
            "preset" => p.preset = text(),
            "normalize" => p.normalize = true,
            "norm_min" => p.norm_min = num()?,
            "norm_max" => p.norm_max = num()?,
            "lr_sigma" => p.lr_sigma = num()?,
            "lr_iters" => p.lr_iters = num()?.round(),
            "deringing" => p.deringing = true,
            "masks" => p.masks = text(),
            "curve" => p.curve = text(),
            "linear" => p.smooth = false,
            "gamma" => {
                p.gamma_mode = true;
                p.gamma = num()?;
            }
            "palette" => p.palette = text(),
            "stage" => p.stage = text(),
            "save_preset" => p.save_preset = text(),
            _ => return Err(Error::param("solar_process", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if !matches!(p.stage.as_str(), "final" | "sharpened" | "masked") {
        return Err(Error::param("stage", "the stage is final, sharpened or masked"));
    }
    if !p.palette.is_empty() && astrot_ops::slap::palette_weights(&p.palette).is_none() {
        return Err(Error::param("palette", format!("Unknown palette {}", p.palette)));
    }
    if p.preset.is_empty() {
        // the rows are checked now; a file is read when the command runs
        settings_of(&p)?;
    }
    ser(&p)
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let mut p: SolarParams = de(v)?;
    let mut messages = Vec::new();
    if !p.preset.is_empty() {
        let path = e.resolve(&p.preset);
        let text = std::fs::read_to_string(&path).map_err(|err| Error::io(&path, err))?;
        let s = imppg::from_xml(&text)?;
        p = params_of(&s, &p);
        messages.push(format!("Settings read from {}", path.display()));
    }
    let settings = settings_of(&p)?;
    if !p.save_preset.is_empty() {
        let path = e.resolve(&p.save_preset);
        std::fs::write(&path, imppg::to_xml(&settings)).map_err(|err| Error::io(&path, err))?;
        messages.push(format!("Settings saved to {}", path.display()));
    }
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if c != 1 && c != 3 {
        return Err(Error::param("image", "a mono or an RGB image is expected"));
    }
    let planes: Vec<Vec<f32>> = (0..c).map(|k| img.plane(k).map(<[f32]>::to_vec).unwrap_or_default()).collect();
    let stages = imppg::process(planes, w, h, &settings)?;
    let out = match p.stage.as_str() {
        "sharpened" => stages.sharpened,
        "masked" => stages.masked.last().cloned().unwrap_or(stages.sharpened),
        _ => stages.output,
    };
    let meta = img.meta.clone();
    let mut result = Image::from_planar(w, h, c, out.concat())?;
    result.meta = meta;
    // the colour of the finish: a mono stack takes the three planes of the palette
    if !p.palette.is_empty() && p.stage == "final" {
        let weights = astrot_ops::slap::palette_weights(&p.palette).ok_or_else(|| Error::param("palette", "Unknown palette"))?;
        if result.channels() == 1 {
            let plane = result.data().to_vec();
            let meta = result.meta.clone();
            result = Image::from_planar(w, h, 3, [plane.clone(), plane.clone(), plane].concat())?;
            result.meta = meta;
        }
        astrot_ops::slap::colorize(result.data_mut(), w, h, 3, weights);
    }
    // the reference processes and saves in float: a 16-bit stack becomes float here, instead of
    // going back to 16-bit words as the integer images of the engine do after a command
    result.meta.plan_float = true;
    *img = result;
    messages.push(format!(
        "Solar post-processing: deconvolution {} x sigma {}, {} unsharp mask{}, tone curve of {} points{}",
        settings.lr_iterations,
        settings.lr_sigma,
        settings.masks.len(),
        if settings.masks.len() == 1 { "" } else { "s" },
        settings.curve.points().len(),
        if p.palette.is_empty() { String::new() } else { format!(", palette {}", p.palette) }
    ));
    let mut out = Outcome::msg(messages.join("\n"));
    out.data = Some(json!({ "stage": p.stage }));
    Ok(out)
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "solar_process",
        aliases: &["solar_post", "lrsharpen"],
        usage: USAGE,
        summary: "Solar post-processing: Lucy-Richardson deconvolution, unsharp masks, free tone curve, palette; settings files as presets",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: true,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(tag: &str) -> Engine {
        let dir = std::env::temp_dir().join(format!("astrot-solar-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let mut e = Engine::new();
        e.cwd = dir;
        let (w, h) = (40usize, 30usize);
        let data: Vec<f32> = (0..w * h).map(|i| 0.2 + 0.5 * ((i % w) as f32 / w as f32) + 0.05 * ((i / 3) % 2) as f32).collect();
        e.image = Some(Image::from_planar(w, h, 1, data).expect("the frame"));
        e
    }

    #[test]
    fn the_neutral_settings_leave_the_frame_alone() {
        let mut e = engine("neutral");
        let before = e.image().expect("frame").data().to_vec();
        e.exec_line("solar_process").expect("the run");
        assert_eq!(e.image().expect("frame").data(), &before[..]);
    }

    #[test]
    fn a_preset_written_is_the_preset_read() {
        let mut e = engine("preset");
        e.exec_line("solar_process -lr_sigma=1.3 -lr_iters=5 -deringing -masks=1,2,1,3,0.4,0.1 -curve=0,0;0.4,0.7;1,1 -save_preset=p.xml")
            .expect("save");
        let a = e.image().expect("frame").data().to_vec();
        let mut e2 = engine("preset2");
        std::fs::copy(e.cwd.join("p.xml"), e2.cwd.join("p.xml")).expect("copy");
        e2.exec_line("solar_process -preset=p.xml").expect("read");
        assert_eq!(e2.image().expect("frame").data(), &a[..]);
        assert!(e.exec_line("solar_process -masks=1,2,3").is_err());
        assert!(e.exec_line("solar_process -stage=other").is_err());
        // the window: the rows of a file, the palette kept
        let xml = std::fs::read_to_string(e.cwd.join("p.xml")).expect("file");
        let v = preset_values(&xml, &json!({ "palette": "Lunar (natural grey)", "lr_iters": 0 })).expect("rows");
        assert_eq!(v["lr_iters"].as_f64(), Some(5.0));
        assert_eq!(v["palette"], json!("Lunar (natural grey)"));
        assert_eq!(preset_xml(&v).expect("xml"), xml);
    }

    #[test]
    fn the_palette_colours_a_mono_stack() {
        let mut e = engine("palette");
        e.exec_line("solar_process -curve=0,1;1,0 -linear '-palette=Hα Solar (deep red)'").expect("the run");
        assert_eq!(e.image().expect("frame").channels(), 3);
    }
}
