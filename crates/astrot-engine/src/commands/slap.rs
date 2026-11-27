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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use astrot_ops::slap::{PALETTES, colorize, palette_weights};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// One step of a recipe: the command of the suite, its lane and the note of the reference.
pub struct Step {
    pub kind: &'static str,
    pub command: &'static str,
    pub lane: &'static str,
    pub note: &'static str,
    pub inputs: &'static [&'static str],
    pub outputs: &'static [&'static str],
}

const fn step(command: &'static str, note: &'static str) -> Step {
    Step { kind: "command", command, lane: "main", note, inputs: &[], outputs: &[] }
}

/// A canned recipe of the toolkit.
pub struct Recipe {
    pub name: &'static str,
    pub description: &'static str,
    pub lanes: &'static [&'static str],
    pub steps: &'static [Step],
}

const fn cmd(command: &'static str, note: &'static str) -> Step {
    step(command, note)
}

/// The five recipes, in the order of the toolkit.
pub const RECIPES: [Recipe; 5] = [
    Recipe {
        name: "SLaP - Solar Surface",
        description: "Full solar surface processing pipeline: crop, pedestal, deconvolution, multiscale sharpening, LHE contrast, denoise, colorize.",
        lanes: &["main"],
        steps: &[
            cmd("crop", "Crop to the solar disc - remove any black border from stacking."),
            cmd("pedestal", "Remove the pedestal / minimum black point."),
            cmd(
                "multiscale_decomp",
                "Multiscale sharpening: boost layers 1-3, suppress layer 4+ to control noise. Use Linear mode for a clean sharpen.",
            ),
            cmd("convo", "Optional: Richardson-Lucy deconvolution with a small PSF radius (1.5-2 px) to restore fine surface detail."),
            cmd("clahe", "CLAHE / LHE to bring out granulation and sunspot structure."),
            cmd("cosmicclarity", "Cosmic Clarity denoise - keep it light, surface detail is precious."),
            cmd("curves", "Inverted-V curves: lift midtones, keep limb darkening natural."),
            cmd("mono_to_rgb", "Colorize: apply a solar palette (warm yellow-orange for white light, red for Ha, violet for Ca-K)."),
            cmd("save_as", "Save your result."),
        ],
    },
    Recipe {
        name: "SLaP - Solar Surface + Prominence",
        description: "Solar processing with prominence enhancement using WaveScale Dark Enhancer and a limb mask to protect the disc.",
        lanes: &["main"],
        steps: &[
            cmd("crop", "Crop to the solar disc, leaving a margin of space around the limb to preserve prominence data."),
            cmd("pedestal", "Remove pedestal."),
            cmd(
                "wavescale_dark_enhance",
                "WaveScale Dark Enhancer: boost faint prominence signal near the solar limb. Set Mask Gamma high (5-8) so the effect stays outside the bright disc.",
            ),
            cmd(
                "multiscale_decomp",
                "Multiscale: sharpen surface detail on layers 1-3. Leave prominence layers (4-5) with Gain <= 1 to avoid boosting noise.",
            ),
            cmd("clahe", "LHE / CLAHE on the disc area. Consider masking out space regions."),
            cmd("cosmicclarity", "Light denoise - protect fine prominence filaments."),
            cmd("curves", "S-curve for surface; inverted-V or gentle lift for the limb."),
            cmd("mono_to_rgb", "Colorize with an Ha or white-light solar palette."),
            cmd("save_as", "Save your result."),
        ],
    },
    Recipe {
        name: "SLaP - Solar Prominence Only",
        description: "Processing for over-exposed prominence-only data where the disc is clipped.",
        lanes: &["main"],
        steps: &[
            cmd("crop", "Crop to the area of interest around the prominences."),
            cmd("pedestal", "Remove pedestal."),
            cmd(
                "wavescale_dark_enhance",
                "WaveScale Dark Enhancer: use a low Mask Gamma (1-2) so the effect spreads into faint prominence regions.",
            ),
            cmd(
                "multiscale_decomp",
                "Multiscale: gentle gain on fine layers to reveal prominence structure without amplifying background noise.",
            ),
            cmd("freqsep", "Optional Frequency Separation: work on the LF component to improve prominence gradient smoothness."),
            cmd("cosmicclarity", "Denoise the background space aggressively."),
            cmd("curves", "Gentle S-curve - protect the faint tips."),
            cmd("mono_to_rgb", "Colorize: deep red / orange palette for Ha prominences."),
            cmd("save_as", "Save your result."),
        ],
    },
    Recipe {
        name: "SLaP - Lunar",
        description: "Lunar surface processing: high-contrast terrain detail with controlled noise and optional false-color.",
        lanes: &["main"],
        steps: &[
            cmd("crop", "Crop to the lunar disc."),
            cmd("pedestal", "Remove pedestal."),
            cmd("convo", "Richardson-Lucy deconvolution - PSF 1.5-2.5 px, 20-40 iterations. Bring out crater rims and rilles."),
            cmd(
                "multiscale_decomp",
                "Multiscale: boost layers 1-4 to enhance fine surface texture. Apply NR on the highest layer to suppress grain.",
            ),
            cmd("clahe", "CLAHE to balance the huge dynamic range from bright highlands to dark mare."),
            cmd("wavescale_dark_enhance", "Optional WaveScale: compress the very bright limb regions so terminator detail isn't lost."),
            cmd("cosmicclarity", "Light denoise - preserve crater rim sharpness."),
            cmd("curves", "Contrast S-curve. Lunar images respond well to strong midtone contrast."),
            cmd("save_as", "Save your result."),
        ],
    },
    Recipe {
        name: "SLaP - Planetary",
        description: "Planetary processing pipeline optimised for small-disc high-magnification RGB or narrowband data.",
        lanes: &["main", "RGB", "L"],
        steps: &[
            Step {
                kind: "command",
                command: "crop",
                lane: "main",
                note: "Crop tightly around the planet to speed up processing.",
                inputs: &[],
                outputs: &["cropped"],
            },
            Step {
                kind: "command",
                command: "pedestal",
                lane: "main",
                note: "Remove pedestal.",
                inputs: &["cropped"],
                outputs: &["linear"],
            },
            Step {
                kind: "split",
                command: "",
                lane: "main",
                note: "Split into RGB colour processing and Luminance sharpening lanes.",
                inputs: &[],
                outputs: &["rgb_path", "lum_path"],
            },
            Step {
                kind: "command",
                command: "white_balance",
                lane: "RGB",
                note: "White balance the RGB data before combining with L.",
                inputs: &["rgb_path"],
                outputs: &["rgb_balanced"],
            },
            Step {
                kind: "command",
                command: "cosmicclarity",
                lane: "RGB",
                note: "Light denoise on RGB - keep chroma noise under control.",
                inputs: &["rgb_balanced"],
                outputs: &["rgb_clean"],
            },
            Step {
                kind: "command",
                command: "convo",
                lane: "L",
                note: "Richardson-Lucy deconvolution on the luminance channel. PSF 1-2 px, 30-60 iterations. This is where planetary detail lives.",
                inputs: &["lum_path"],
                outputs: &["lum_decon"],
            },
            Step {
                kind: "command",
                command: "multiscale_decomp",
                lane: "L",
                note: "Multiscale sharpening on L: strong gain on layers 1-3, NR on layers 4+. Use Linear mode.",
                inputs: &["lum_decon"],
                outputs: &["lum_sharp"],
            },
            Step {
                kind: "command",
                command: "clahe",
                lane: "L",
                note: "LHE / CLAHE on L to boost belt, zone, and polar cap contrast.",
                inputs: &["lum_sharp"],
                outputs: &["lum_final"],
            },
            Step {
                kind: "merge",
                command: "",
                lane: "main",
                note: "Merge the sharpened L back with the clean RGB.",
                inputs: &["rgb_clean", "lum_final"],
                outputs: &["merged"],
            },
            Step {
                kind: "command",
                command: "curves",
                lane: "main",
                note: "Final contrast and colour curves.",
                inputs: &["merged"],
                outputs: &["final"],
            },
            Step { kind: "command", command: "save_as", lane: "main", note: "Save your result.", inputs: &["final"], outputs: &[] },
        ],
    },
];

/// The recommended settings of every tool, per mode, as `_MODE_TIPS` gives them.
const TIPS: [(&str, [(&str, &str); 6]); 5] = [
    (
        "Solar - Surface",
        [
            ("Deconvolution", "Richardson-Lucy, PSF 1.5-2 px, 20-30 iterations, no regularization."),
            ("Multiscale", "4 layers, Base sigma 1.0. Gain layers 1-3 to 1.3-2.0. Layer 4 to 0.8. NR 0.1-0.2 on layer 4."),
            ("LHE / CLAHE", "Kernel 64-128 px. Contrast limit 2.0-3.0. Brings out granulation beautifully."),
            ("WaveScale", "Not typically needed for surface-only. Use for limb brightening correction."),
            ("Colorize", "White Light: warm yellow. Ha: deep red. Ca-K: violet."),
            ("Curves", "Gentle inverted-V: lift midtones, keep shadows and bright limb natural."),
        ],
    ),
    (
        "Solar - Surface + Prominence",
        [
            ("Deconvolution", "Richardson-Lucy, PSF 1.5 px, 20 iterations. Apply only to a surface mask."),
            ("Multiscale", "5 layers. Boost layers 1-3 for surface; keep layers 4-5 at Gain 1.0 for prominence."),
            ("LHE / CLAHE", "Use Surface mask to limit contrast boost to the disc only."),
            (
                "WaveScale",
                "Key tool here. Mask Gamma 5-8 keeps effect outside the bright disc. Compression 1.5-2.0 to lift faint prominences.",
            ),
            ("Colorize", "Ha palette. Consider separate colourisation of disc vs. prominence."),
            ("Curves", "Two-zone: S-curve for disc, gentle lift for prominence region."),
        ],
    ),
    (
        "Solar - Prominence Only",
        [
            ("Deconvolution", "Not usually needed - prominence data is diffuse. Skip or use very light RL."),
            ("Multiscale", "3-4 layers. Very gentle gain (1.1-1.3) on layers 1-2. Strong NR on layers 3-4."),
            ("LHE / CLAHE", "Small kernel (32-64 px), low contrast limit (1.5). Avoid crushing faint tips."),
            ("WaveScale", "Low Mask Gamma (1-2) to spread the enhancement into faint regions. Compression 2.0-3.0."),
            ("Colorize", "Deep red / orange for Ha. Optionally invert for a dramatic black-disc look."),
            ("Curves", "Gentle - protect faint prominence tips from clipping."),
        ],
    ),
    (
        "Lunar",
        [
            (
                "Deconvolution",
                "Richardson-Lucy is very effective on lunar data. PSF 1.5-3 px, 20-50 iterations. Use de-ring to suppress ringing at crater rims.",
            ),
            ("Multiscale", "5-6 layers. Strong gain (1.5-3.0) on layers 1-4 for fine surface texture. Heavy NR (0.3-0.5) on layer 5+."),
            ("LHE / CLAHE", "Large kernel (128-256 px), moderate contrast (2.0-4.0). Balances highland/mare dynamic range."),
            ("WaveScale", "Useful for compressing the very bright limb or terminator zone. Keep Mask Gamma moderate (3-5)."),
            ("Colorize", "Natural grey or false-colour blue. Colour adds little scientifically but can be visually striking."),
            ("Curves", "Strong S-curve - lunar data tolerates aggressive contrast well."),
        ],
    ),
    (
        "Planetary",
        [
            (
                "Deconvolution",
                "Critical for planetary. PSF 1-2 px, 30-80 iterations. RL is best. Deconvolve the L channel before blending with RGB.",
            ),
            (
                "Multiscale",
                "3-4 layers. Very aggressive gain (2.0-4.0) on layers 1-2, Gain <= 1 on layers 3-4. NR 0.2-0.4 on upper layers. Use Linear mode.",
            ),
            ("LHE / CLAHE", "Small kernel (16-64 px), contrast limit 2.0-3.5. Brings out belt detail and polar cap structure."),
            ("WaveScale", "Can help with large-disc targets like Jupiter. Compress highlights to prevent the disc from washing out."),
            ("Colorize", "Use the natural RGB data. Fine-tune with white balance, not a palette."),
            ("Curves", "Targeted S-curve: boost midtones strongly, clip highlights carefully."),
        ],
    ),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SlapParams {
    list: bool,
    palettes: bool,
    workflow: String,
    tips: String,
    palette: String,
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = SlapParams { list: false, palettes: false, workflow: String::new(), tips: String::new(), palette: String::new() };
    for a in args {
        if !a.starts_with('-') {
            return Err(Error::param("slap", format!("Unknown argument {a}, aborting.")));
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "list" => p.list = true,
            "palettes" => p.palettes = true,
            "workflow" => p.workflow = words::opt(args, "workflow").unwrap_or("").to_string(),
            "guidance" | "tips" => p.tips = words::opt(args, key).unwrap_or("").to_string(),
            "palette" => p.palette = words::opt(args, "palette").unwrap_or("").to_string(),
            _ => return Err(Error::param("slap", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if !p.workflow.is_empty() && !RECIPES.iter().any(|r| r.name.eq_ignore_ascii_case(&p.workflow)) {
        let names: Vec<&str> = RECIPES.iter().map(|r| r.name).collect();
        return Err(Error::param("slap", format!("Unknown workflow {}, the toolkit has: {}", p.workflow, names.join(", "))));
    }
    if !p.tips.is_empty() && !TIPS.iter().any(|(m, _)| m.eq_ignore_ascii_case(&p.tips)) {
        return Err(Error::param("slap", format!("Unknown mode {}, the toolkit has five modes", p.tips)));
    }
    if !p.palette.is_empty() && palette_weights(&p.palette).is_none() {
        return Err(Error::param("slap", format!("Unknown palette {}, the toolkit has nine", p.palette)));
    }
    ser(&p)
}

fn recipe_json(r: &Recipe) -> Value {
    let steps: Vec<Value> = r
        .steps
        .iter()
        .map(|s| {
            json!({
                "kind": s.kind,
                "command": s.command,
                "lane": s.lane,
                "note": s.note,
                "inputs": s.inputs,
                "outputs": s.outputs,
            })
        })
        .collect();
    json!({ "name": r.name, "description": r.description, "lanes": r.lanes, "steps": steps })
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SlapParams = de(v)?;
    if !p.palette.is_empty() {
        let weights = palette_weights(&p.palette).ok_or_else(|| Error::param("slap", "Unknown palette"))?;
        let img = e.image_mut()?;
        let (w, h) = (img.width(), img.height());
        if img.channels() == 1 {
            let plane = img.plane(0).map(<[f32]>::to_vec).unwrap_or_default();
            let mut data = Vec::with_capacity(w * h * 3);
            for _ in 0..3 {
                data.extend_from_slice(&plane);
            }
            let meta = img.meta.clone();
            *img = Image::from_planar(w, h, 3, data)?;
            img.meta = meta;
        }
        let channels = img.channels();
        if !colorize(img.data_mut(), w, h, channels, weights) {
            return Ok(Outcome::msg(format!("Colorized with {}: the palette is neutral, the frame is unchanged.", p.palette)));
        }
        return Ok(Outcome {
            messages: vec![format!("Colorized: {} (R={:.2} G={:.2} B={:.2})", p.palette, weights.0, weights.1, weights.2)],
            data: Some(json!({ "palette": p.palette, "weights": [weights.0, weights.1, weights.2], "channels": channels })),
        });
    }
    if !p.workflow.is_empty() {
        let r =
            RECIPES.iter().find(|r| r.name.eq_ignore_ascii_case(&p.workflow)).ok_or_else(|| Error::param("slap", "Unknown workflow"))?;
        let steps = r.steps.len();
        return Ok(Outcome { messages: vec![format!("{}: {steps} step(s)", r.name)], data: Some(recipe_json(r)) });
    }
    if !p.tips.is_empty() {
        let (mode, tips) =
            TIPS.iter().find(|(m, _)| m.eq_ignore_ascii_case(&p.tips)).ok_or_else(|| Error::param("slap", "Unknown mode"))?;
        let map: serde_json::Map<String, Value> = tips.iter().map(|(k, v)| ((*k).to_string(), json!(v))).collect();
        return Ok(Outcome {
            messages: vec![format!("Recommended settings for {mode}")],
            data: Some(json!({ "mode": mode, "tips": map })),
        });
    }
    if p.palettes {
        let list: Vec<Value> = PALETTES.iter().map(|(name, r, g, b)| json!({ "name": name, "r": r, "g": g, "b": b })).collect();
        return Ok(Outcome { messages: vec![format!("{} colourise palette(s)", list.len())], data: Some(json!({ "palettes": list })) });
    }
    let list: Vec<Value> =
        RECIPES.iter().map(|r| json!({ "name": r.name, "description": r.description, "steps": r.steps.len(), "lanes": r.lanes })).collect();
    Ok(Outcome { messages: vec![format!("{} canned workflow(s) of the toolkit", list.len())], data: Some(json!({ "workflows": list })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "slap",
        aliases: &["slap_toolkit"],
        usage: "slap [-list] [-palettes] [-workflow=NAME] [-tips=MODE] [-palette=NAME]",
        summary: "Solar Lunar and Planetary toolkit: the five canned recipes, the nine palettes and their settings",
        origins: &[Origin::Toolkit],
        needs_image: false,
        records_history: true,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(tag: &str, channels: usize, value: f32) -> Engine {
        let dir = std::env::temp_dir().join(format!("astrot-slap-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let mut e = Engine::new();
        e.cwd = dir;
        e.image = Some(Image::filled(4, 3, channels, value).expect("the frame"));
        e
    }

    #[test]
    fn the_five_recipes_are_listed() {
        let mut e = engine("list", 1, 0.5);
        let out = e.exec_line("slap").expect("the list");
        let data = out.data.clone().unwrap_or(Value::Null);
        assert_eq!(data["workflows"].as_array().map(Vec::len), Some(5));
        assert!(out.messages[0].contains("5"), "{}", out.messages[0]);
    }

    #[test]
    fn a_recipe_has_its_steps_in_order() {
        let mut e = engine("recipe", 1, 0.5);
        let out = e.exec_line("slap '-workflow=SLaP - Lunar'").expect("the recipe");
        let data = out.data.clone().unwrap_or(Value::Null);
        let steps = data["steps"].as_array().cloned().unwrap_or_default();
        assert_eq!(steps.len(), 9);
        assert_eq!(steps[0]["command"], json!("crop"));
        assert_eq!(steps[8]["command"], json!("save_as"));
        assert!(e.exec_line("slap -workflow=Nope").is_err());
    }

    #[test]
    fn the_planetary_recipe_has_its_two_lanes() {
        let mut e = engine("planetary", 1, 0.5);
        let out = e.exec_line("slap '-workflow=SLaP - Planetary'").expect("the recipe");
        let data = out.data.clone().unwrap_or(Value::Null);
        assert_eq!(data["lanes"].as_array().map(Vec::len), Some(3));
        let steps = data["steps"].as_array().cloned().unwrap_or_default();
        let lanes: Vec<&str> = steps.iter().filter_map(|s| s["lane"].as_str()).collect();
        assert!(lanes.contains(&"RGB") && lanes.contains(&"L"));
        assert!(steps.iter().any(|s| s["kind"] == json!("split")));
        assert!(steps.iter().any(|s| s["kind"] == json!("merge")));
    }

    #[test]
    fn a_palette_colourises_the_frame() {
        let mut e = engine("palette", 1, 0.5);
        let out = e.exec_line("slap '-palette=Mars (rust)'").expect("the palette");
        assert!(out.messages[0].contains("Mars"), "{}", out.messages[0]);
        let img = e.image().expect("the frame");
        assert_eq!(img.channels(), 3);
        let n = 4 * 3;
        assert!(img.data()[0] > 0.49, "red {}", img.data()[0]);
        assert!((img.data()[n] - 0.30).abs() < 5e-3, "green {}", img.data()[n]);
        assert!((img.data()[2 * n] - 0.175).abs() < 5e-3, "blue {}", img.data()[2 * n]);
    }

    #[test]
    fn the_neutral_palette_leaves_the_frame_alone() {
        let mut e = engine("neutral", 3, 0.4);
        let out = e.exec_line("slap '-palette=Planetary (natural)'").expect("the palette");
        assert!(out.messages[0].contains("unchanged"), "{}", out.messages[0]);
        let img = e.image().expect("the frame");
        assert!(img.data().iter().all(|v| (*v - 0.4).abs() < 1e-9));
    }

    #[test]
    fn the_palettes_and_the_tips_are_reported() {
        let mut e = engine("report", 1, 0.5);
        let palettes = e.exec_line("slap -palettes").expect("the palettes");
        assert_eq!(palettes.data.clone().unwrap_or(Value::Null)["palettes"].as_array().map(Vec::len), Some(9));
        let tips = e.exec_line("slap -tips=Lunar").expect("the tips");
        let data = tips.data.clone().unwrap_or(Value::Null);
        assert_eq!(data["tips"]["Deconvolution"].as_str().map(|s| s.starts_with("Richardson-Lucy")), Some(true));
        assert!(e.exec_line("slap -tips=Mars").is_err());
        assert!(e.exec_line("slap -palette=Nope").is_err());
        assert!(e.exec_line("slap -unknown=1").is_err());
    }
}
