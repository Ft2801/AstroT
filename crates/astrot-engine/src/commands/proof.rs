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
// -----------------------------------------------------------------------------

use std::sync::atomic::{AtomicUsize, Ordering};

use astrot_color::icc::{self, Intent, Profile};
use astrot_core::{Error, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin, Param, ParamKind};
use crate::words;
use crate::{Engine, Outcome};

/// The white point of a paper, as multipliers of the three channels.
pub fn paper_white(name: &str) -> Result<[f32; 3]> {
    match name.to_ascii_lowercase().as_str() {
        "neutral" | "" => Ok([1.0, 1.0, 1.0]),
        // A warm paper reflects less blue than red.
        "warm" => Ok([1.0, 0.985, 0.945]),
        "cool" => Ok([0.965, 0.985, 1.0]),
        other => Err(Error::param("paper", format!("unknown paper `{other}`: neutral, warm or cool"))),
    }
}

/// The proof of one sample: compressed towards its luminance, tinted by the paper, lifted off
/// black and brought back towards the original by the strength.
#[allow(clippy::too_many_arguments)] // the sample, its luminance, the paper and the four controls
pub fn proof_sample(value: f32, luma: f32, channel: usize, paper: [f32; 3], saturation: f32, black: f32, white: f32, strength: f32) -> f32 {
    let compressed = luma + (value - luma) * saturation;
    let tinted = compressed * paper[channel];
    let printed = black + tinted * (white - black);
    value + (printed - value) * strength
}

fn parse(args: &[String]) -> Result<Value> {
    let number = |key: &str| -> Result<Option<f64>> { words::opt(args, key).map(|v| words::num(v, key)).transpose() };
    // The paper is checked here so a window never runs with a name the command cannot honour.
    paper_white(words::opt(args, "paper").unwrap_or("neutral"))?;
    let intent = words::opt(args, "intent").unwrap_or("relative").to_string();
    if icc::intent(&intent).is_none() {
        return Err(Error::param("intent", format!("unknown intent `{intent}`: perceptual, relative, saturation or absolute")));
    }
    let proof_intent = words::opt(args, "proof_intent").unwrap_or("relative").to_string();
    if icc::intent(&proof_intent).is_none() {
        return Err(Error::param("proof_intent", format!("unknown intent `{proof_intent}`")));
    }
    let gamut = words::opt(args, "gamut").unwrap_or("off").to_ascii_lowercase();
    if !matches!(gamut.as_str(), "off" | "proof") {
        return Err(Error::param("gamut", format!("unknown gamut overlay `{gamut}`: off or proof")));
    }
    let bpc = match words::opt(args, "bpc").unwrap_or("on").to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => true,
        "off" | "false" | "no" | "0" => false,
        other => return Err(Error::param("bpc", format!("`{other}` is not on or off"))),
    };
    Ok(json!({
        "paper": words::opt(args, "paper").unwrap_or("neutral"),
        "saturation": number("saturation")?.unwrap_or(0.85),
        "black": number("black")?.unwrap_or(0.02),
        "white": number("white")?.unwrap_or(0.98),
        "strength": number("strength")?.unwrap_or(1.0),
        "profile": words::opt(args, "profile").unwrap_or("").to_string(),
        "intent": intent,
        "proof_intent": proof_intent,
        "bpc": bpc,
        "gamut": gamut,
    }))
}

/// The proof profile of a name: a built-in profile of the colour engine, or an ICC file.
fn proof_profile(name: &str) -> Result<Profile> {
    if let Some(profile) = icc::builtin(name) {
        return Ok(profile);
    }
    let path = std::path::Path::new(name);
    Profile::new_file(path)
        .map_err(|err| Error::param("profile", format!("{} is neither a built-in profile nor an ICC file: {err}", path.display())))
}

/// The proof through the colour engine: every pixel is rendered as the profile prints it and comes
/// back, then blended with the frame by the strength. With `-gamut=proof` the pixels the medium
/// cannot hold are painted in the alarm colour, the way the gamut check of the reference paints
/// them.
fn exec_profile(e: &mut Engine, p: &Value, name: &str, strength: f32) -> Result<Outcome> {
    let intent = icc::intent(p.get("intent").and_then(Value::as_str).unwrap_or("relative")).unwrap_or(Intent::RelativeColorimetric);
    let proof_intent =
        icc::intent(p.get("proof_intent").and_then(Value::as_str).unwrap_or("relative")).unwrap_or(Intent::RelativeColorimetric);
    let bpc = p.get("bpc").and_then(Value::as_bool).unwrap_or(true);
    let gamut = p.get("gamut").and_then(Value::as_str).unwrap_or("off") == "proof";
    let source = icc::builtin("srgb").ok_or_else(|| Error::unsupported("soft_proof", "the screen profile is missing"))?;
    let target = proof_profile(name)?;
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if c != 3 {
        return Err(Error::unsupported("soft_proof", "the proof of a print needs a colour frame"));
    }
    let original = img.data().to_vec();
    let mut rendered = original.clone();
    icc::proof(&mut rendered, c, &source, &target, intent, proof_intent, bpc).map_err(|msg| Error::unsupported("soft_proof", msg))?;
    let n = w * h;
    let changed = AtomicUsize::new(0);
    let outside = AtomicUsize::new(0);
    {
        let data = img.data_mut();
        let (r_plane, rest) = data.split_at_mut(n);
        let (g_plane, b_plane) = rest.split_at_mut(n);
        crate::parx::each_mut_enum3(r_plane, g_plane, b_plane, |i, rp, gp, bp| {
            let before = [original[i], original[n + i], original[2 * n + i]];
            let after = [rendered[i], rendered[n + i], rendered[2 * n + i]];
            let mut lost = false;
            let mut local_changed = 0usize;
            for channel in 0..3 {
                if (after[channel] - before[channel]).abs() > 1.0 / 255.0 {
                    lost = true;
                    local_changed += 1;
                }
            }
            if local_changed > 0 {
                changed.fetch_add(local_changed, Ordering::Relaxed);
            }
            if gamut && lost {
                outside.fetch_add(1, Ordering::Relaxed);
            }
            let out_val = |ch: usize| -> f32 {
                let value = if gamut && lost { if ch == 1 { 0.0 } else { 1.0 } } else { before[ch] + (after[ch] - before[ch]) * strength };
                value.clamp(0.0, 1.0)
            };
            *rp = out_val(0);
            *gp = out_val(1);
            *bp = out_val(2);
        });
    }
    let changed = changed.into_inner();
    let outside = outside.into_inner();
    let mut outcome = Outcome::msg(format!(
        "soft_proof: {changed} samples rendered through {name} ({intent_name} intent, black point compensation {}), {outside} pixels outside the gamut, strength {strength:.2}",
        if bpc { "on" } else { "off" },
        intent_name = p.get("intent").and_then(Value::as_str).unwrap_or("relative"),
    ));
    outcome.data = Some(json!({
        "changed": changed,
        "profile": name,
        "intent": p.get("intent"),
        "proof_intent": p.get("proof_intent"),
        "bpc": bpc,
        "outside": outside,
    }));
    Ok(outcome)
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let strength = p.get("strength").and_then(Value::as_f64).unwrap_or(1.0).clamp(0.0, 1.0) as f32;
    let profile = p.get("profile").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if !profile.is_empty() {
        return exec_profile(e, p, &profile, strength);
    }
    let paper = paper_white(p.get("paper").and_then(Value::as_str).unwrap_or("neutral"))?;
    let saturation = p.get("saturation").and_then(Value::as_f64).unwrap_or(0.85).clamp(0.0, 2.0) as f32;
    let black = p.get("black").and_then(Value::as_f64).unwrap_or(0.02).clamp(0.0, 1.0) as f32;
    let white = p.get("white").and_then(Value::as_f64).unwrap_or(0.98).clamp(0.0, 1.0) as f32;
    if black >= white {
        return Err(Error::param("black", "the black point of the print is below its white point"));
    }
    let img = e.image_mut()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if c != 3 {
        return Err(Error::unsupported("soft_proof", "the proof of a print needs a colour frame"));
    }
    let n = w * h;
    let changed = AtomicUsize::new(0);
    {
        let data = img.data_mut();
        let (r_plane, rest) = data.split_at_mut(n);
        let (g_plane, b_plane) = rest.split_at_mut(n);
        crate::parx::each_mut_enum3(r_plane, g_plane, b_plane, |_i, rp, gp, bp| {
            let (r, g, b) = (*rp, *gp, *bp);
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let mut local_changed = 0usize;
            let or = proof_sample(r, luma, 0, paper, saturation, black, white, strength);
            if or != r {
                local_changed += 1;
            }
            let og = proof_sample(g, luma, 1, paper, saturation, black, white, strength);
            if og != g {
                local_changed += 1;
            }
            let ob = proof_sample(b, luma, 2, paper, saturation, black, white, strength);
            if ob != b {
                local_changed += 1;
            }
            if local_changed > 0 {
                changed.fetch_add(local_changed, Ordering::Relaxed);
            }
            *rp = or.clamp(0.0, 1.0);
            *gp = og.clamp(0.0, 1.0);
            *bp = ob.clamp(0.0, 1.0);
        });
    }
    let changed = changed.into_inner();
    let mut outcome = Outcome::msg(format!(
        "soft_proof: {changed} samples re-rendered for a {}-proof print ({saturation:.2} saturation, black {black:.3}, white {white:.3}, strength {strength:.2})",
        p.get("paper").and_then(Value::as_str).unwrap_or("neutral")
    ));
    outcome.data = Some(json!({ "changed": changed, "paper": p.get("paper"), "white": paper }));
    Ok(outcome)
}

pub(super) fn params() -> &'static [Param] {
    &[
        Param {
            key: "paper",
            label: "Paper",
            kind: ParamKind::Choice { options: &[("neutral", "Neutral"), ("warm", "Warm"), ("cool", "Cool")], default: "neutral" },
            tooltip: "Colour of the paper the print lands on",
        },
        Param {
            key: "saturation",
            label: "Ink saturation",
            kind: ParamKind::Float { min: 0.0, max: 1.5, default: 0.85, step: 0.01, decimals: 2 },
            tooltip: "How far the colours are compressed towards the luminance; 1 keeps them",
        },
        Param {
            key: "black",
            label: "Black point",
            kind: ParamKind::Float { min: 0.0, max: 0.5, default: 0.02, step: 0.005, decimals: 3 },
            tooltip: "What the darkest ink reflects",
        },
        Param {
            key: "white",
            label: "White point",
            kind: ParamKind::Float { min: 0.5, max: 1.0, default: 0.98, step: 0.005, decimals: 3 },
            tooltip: "What the paper reflects where no ink is laid",
        },
        Param {
            key: "strength",
            label: "Strength",
            kind: ParamKind::Float { min: 0.0, max: 1.0, default: 1.0, step: 0.05, decimals: 2 },
            tooltip: "Blend between the frame and its proof",
        },
        Param {
            key: "profile",
            label: "Proof profile",
            kind: ParamKind::Text { default: "", multiline: false },
            tooltip: "An ICC file or a built-in profile; empty keeps the paper model",
        },
        Param {
            key: "intent",
            label: "Intent",
            kind: ParamKind::Choice {
                options: &[
                    ("perceptual", "Perceptual"),
                    ("relative", "Relative colorimetric"),
                    ("saturation", "Saturation"),
                    ("absolute", "Absolute colorimetric"),
                ],
                default: "relative",
            },
            tooltip: "Rendering intent of the frame into the profile",
        },
        Param {
            key: "proof_intent",
            label: "Proof intent",
            kind: ParamKind::Choice {
                options: &[
                    ("perceptual", "Perceptual"),
                    ("relative", "Relative colorimetric"),
                    ("saturation", "Saturation"),
                    ("absolute", "Absolute colorimetric"),
                ],
                default: "relative",
            },
            tooltip: "Rendering intent of the medium back to the screen",
        },
        Param {
            key: "bpc",
            label: "Black point compensation",
            kind: ParamKind::Bool { default: true },
            tooltip: "Map the black of the frame onto the black of the medium",
        },
        Param {
            key: "gamut",
            label: "Gamut check",
            kind: ParamKind::Choice { options: &[("off", "Off"), ("proof", "Proof")], default: "off" },
            tooltip: "Paint the pixels the medium cannot hold",
        },
    ]
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "soft_proof",
        aliases: &[],
        usage: "soft_proof [-profile=icc|name] [-intent=perceptual|relative|saturation|absolute] [-proof_intent=] [-bpc=on|off] [-gamut=off|proof] [-paper=neutral|warm|cool] [-saturation=0.85] [-black=0.02] [-white=0.98] [-strength=1]",
        summary: "Proof the frame through an ICC profile of a printer, or against the paper tint and the black point of a print",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: true,
        parse,
        exec,
        params: params(),
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn three(image: &mut Image, r: f32, g: f32, b: f32) {
        let (w, h) = (image.width(), image.height());
        for y in 0..h {
            for x in 0..w {
                let _ = image.set(x, y, 0, r);
                let _ = image.set(x, y, 1, g);
                let _ = image.set(x, y, 2, b);
            }
        }
    }

    #[test]
    fn the_proof_compresses_the_colours_and_tints_the_neutrals() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(4, 4, 3, 0.0).unwrap());
        // A saturated red loses chroma, a neutral grey keeps its luminance but takes the tint.
        three(e.image.as_mut().unwrap(), 0.9, 0.1, 0.1);
        e.exec_line("soft_proof -saturation=0.8 -black=0.02 -white=0.98 -paper=warm").expect("the proof runs");
        let img = e.image().expect("the frame");
        let (r, g, b) = (img.get(0, 0, 0).unwrap(), img.get(0, 0, 1).unwrap(), img.get(0, 0, 2).unwrap());
        assert!(r > g && g > b, "the tint survives the compression: {r} {g} {b}");
        assert!((r - 0.9).abs() > 1e-4, "the red moved towards its luminance");
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        assert!(luma < 0.9, "and lost brightness with it: {luma}");
    }

    #[test]
    fn white_becomes_the_paper_and_black_the_black_point() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(2, 2, 3, 0.0).unwrap());
        three(e.image.as_mut().unwrap(), 1.0, 1.0, 1.0);
        e.exec_line("soft_proof -saturation=1 -black=0 -white=0.98 -paper=warm").expect("the proof runs");
        let img = e.image().expect("the frame");
        assert!((img.get(0, 0, 0).unwrap() - 0.98).abs() < 1e-6);
        assert!((img.get(0, 0, 2).unwrap() - 0.98 * 0.945).abs() < 1e-6, "the warm paper reflects less blue");
        three(e.image.as_mut().unwrap(), 0.0, 0.0, 0.0);
        e.exec_line("soft_proof -saturation=1 -black=0.03 -white=0.98 -paper=neutral").expect("the proof runs");
        assert!((e.image().unwrap().get(0, 0, 1).unwrap() - 0.03).abs() < 1e-6, "black is the ink, not the frame");
    }

    #[test]
    fn a_strength_of_zero_is_the_frame_and_an_unknown_paper_is_refused() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(3, 3, 3, 0.0).unwrap());
        three(e.image.as_mut().unwrap(), 0.2, 0.6, 0.4);
        let before = e.image().unwrap().data().to_vec();
        e.exec_line("soft_proof -strength=0 -paper=warm").expect("the proof runs");
        assert_eq!(e.image().unwrap().data(), before.as_slice());
        assert!(e.exec_line("soft_proof -paper=silk").is_err());
        assert!(e.exec_line("soft_proof -black=0.9 -white=0.1").is_err());
        let mono = Image::filled(3, 3, 1, 0.5).unwrap();
        e.image = Some(mono);
        assert!(e.exec_line("soft_proof").is_err());
    }

    /// A profile whose primaries are pulled towards the white point: a medium that cannot hold the
    /// saturated colours of the screen, like a printer.
    fn narrow_profile(dir: &std::path::Path) -> std::path::PathBuf {
        use lcms2::{CIExyY, CIExyYTRIPLE, ToneCurve};
        let white = CIExyY { x: 0.3457, y: 0.3585, Y: 1.0 };
        let primaries = CIExyYTRIPLE {
            Red: CIExyY { x: 0.47, y: 0.33, Y: 1.0 },
            Green: CIExyY { x: 0.28, y: 0.52, Y: 1.0 },
            Blue: CIExyY { x: 0.18, y: 0.12, Y: 1.0 },
        };
        let (r, g, b) = (ToneCurve::new(2.2), ToneCurve::new(2.2), ToneCurve::new(2.2));
        let profile = Profile::new_rgb(&white, &primaries, &[&r, &g, &b]).expect("the narrow profile");
        let path = dir.join("narrow.icc");
        std::fs::write(&path, icc::to_bytes(&profile).expect("the bytes of the profile")).expect("the profile file");
        path
    }

    #[test]
    fn a_proof_profile_of_the_same_space_leaves_the_frame_where_it_was() {
        let mut e = Engine::new();
        let mut img = Image::filled(4, 1, 3, 0.0).expect("the frame");
        for (x, value) in [0.1f32, 0.3, 0.6, 0.9].into_iter().enumerate() {
            for channel in 0..3 {
                let _ = img.set(x, 0, channel, value);
            }
        }
        e.image = Some(img);
        let before = e.image().expect("the frame").data().to_vec();
        let outcome = e.exec_line("soft_proof -profile=srgb -strength=1").expect("the proof runs");
        assert!(outcome.data.as_ref().and_then(|d| d.get("profile")).and_then(Value::as_str) == Some("srgb"));
        let after = e.image().expect("the proof").data().to_vec();
        for (index, (a, b)) in before.iter().zip(after.iter()).enumerate() {
            assert!((a - b).abs() < 2e-3, "sample {index}: {a} became {b}");
        }
        // A neutral stays neutral through the round trip of the engine.
        for x in 0..4 {
            let (r, g, b) = (
                e.image().unwrap().get(x, 0, 0).unwrap(),
                e.image().unwrap().get(x, 0, 1).unwrap(),
                e.image().unwrap().get(x, 0, 2).unwrap(),
            );
            assert!((r - g).abs() < 2e-3 && (g - b).abs() < 2e-3, "({x}) is not neutral: {r} {g} {b}");
        }
    }

    #[test]
    fn the_gamut_check_paints_what_the_medium_cannot_hold() {
        let dir = std::env::temp_dir().join(format!("astrot_proof_gamut_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder");
        let profile = narrow_profile(&dir);
        let mut e = Engine::new();
        let mut img = Image::filled(3, 1, 3, 0.0).expect("the frame");
        for (x, rgb) in [(0usize, [1.0f32, 0.0, 0.0]), (1, [0.5, 0.5, 0.5]), (2, [0.0, 0.0, 1.0])] {
            for (channel, value) in rgb.into_iter().enumerate() {
                let _ = img.set(x, 0, channel, value);
            }
        }
        e.image = Some(img);
        let line = format!("soft_proof -profile={} -intent=relative -gamut=proof -strength=1", profile.display());
        let outcome = e.exec_line(&line).expect("the proof runs");
        let outside = outcome.data.as_ref().and_then(|d| d.get("outside")).and_then(Value::as_u64).expect("the count of the overlay");
        assert!(outside >= 2, "the saturated red and blue leave the gamut of the medium: {outside}");
        let img = e.image().expect("the proof");
        // The warning colour is magenta, and the grey of the frame is not painted.
        for x in [0usize, 2] {
            assert!(
                (img.get(x, 0, 0).unwrap() - 1.0).abs() < 1e-6
                    && img.get(x, 0, 1).unwrap() < 1e-6
                    && (img.get(x, 0, 2).unwrap() - 1.0).abs() < 1e-6,
                "({x}) is not painted"
            );
        }
        let (r, g, b) = (img.get(1, 0, 0).unwrap(), img.get(1, 0, 1).unwrap(), img.get(1, 0, 2).unwrap());
        assert!((r - g).abs() < 0.02 && (g - b).abs() < 0.02, "the neutral is not painted: {r} {g} {b}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_options_of_the_icc_proof_are_checked() {
        let mut e = Engine::new();
        e.image = Some(Image::filled(2, 2, 3, 0.5).expect("the frame"));
        assert!(e.exec_line("soft_proof -intent=none").is_err());
        assert!(e.exec_line("soft_proof -proof_intent=none").is_err());
        assert!(e.exec_line("soft_proof -gamut=display").is_err());
        assert!(e.exec_line("soft_proof -bpc=perhaps").is_err());
        let err = e.exec_line("soft_proof -profile=/nowhere/missing.icc").expect_err("no profile there");
        assert!(err.to_string().contains("neither a built-in profile nor an ICC file"), "{err}");
        // The black point compensation is a switch, and both positions run.
        e.exec_line("soft_proof -profile=srgb -bpc=off").expect("the proof without compensation");
        e.exec_line("soft_proof -profile=srgb -bpc=on").expect("the proof with compensation");
    }
}
