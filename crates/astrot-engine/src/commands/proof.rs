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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! `soft_proof`: the Soft Proof window of the reference (`softproof_dialog_pro.py` with the
//! conversions of `color_space_manager.py`). The frame, clipped to [0, 1] and rounded to 8 bits,
//! goes from the working colour space to the proof profile and from it to the display profile
//! through Little CMS (8-bit RGB, the bare library without the fast
//! float plug-in), with the rendering intent and the black point compensation of the window. The
//! two gamut checks paint the pixels whose round trip through the display (red) or the proof
//! (blue) moves a channel by more than 3 levels.

use astrot_color::icc::bare::{DisallowCache, Flags, PixelFormat, ThreadContext, Transform};
use astrot_color::icc::{Intent, Profile, shipped};
use astrot_core::{Error, Image, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin, Param, ParamKind};
use crate::words;
use crate::{Engine, Outcome};

/// The colour spaces of the reference (`COLOR_SPACES`), in its order.
const SPACES: &[(&str, &str)] =
    &[("DisplayP3", "Display P3"), ("AdobeRGB", "Adobe RGB (1998)"), ("ProPhotoRGB", "ProPhoto RGB"), ("sRGB", "sRGB")];

/// `normalize_color_space_key` with the aliases of the reference.
fn space_key(name: &str) -> Option<&'static str> {
    let l = name.trim().to_ascii_lowercase().replace(['-', '_'], " ");
    Some(match l.as_str() {
        "displayp3" | "display p3" | "p3" => "DisplayP3",
        "adobergb" | "adobe rgb" | "adobergb1998" | "adobe rgb (1998)" => "AdobeRGB",
        "prophotorgb" | "prophoto" | "prophoto rgb" | "romm rgb" | "rommrgb" => "ProPhotoRGB",
        "srgb" | "s rgb" => "sRGB",
        _ => return None,
    })
}

/// The file names the reference looks for (`profile_names`) in the folder of the system profiles.
fn profile_names(key: &str) -> &'static [&'static str] {
    match key {
        "AdobeRGB" => {
            &["AdobeRGB.icc", "AdobeRGB1998.icc", "Adobe RGB (1998).icc", "AdobeRGB.icm", "AdobeRGB1998.icm", "Adobe RGB (1998).icm"]
        }
        "ProPhotoRGB" => &[
            "ProPhotoRGB.icc",
            "ProPhoto RGB.icc",
            "ProPhoto.icc",
            "ROMM RGB.icc",
            "ProPhotoRGB.icm",
            "ProPhoto RGB.icm",
            "ProPhoto.icm",
            "ROMM RGB.icm",
        ],
        "sRGB" => &["sRGB.icc", "sRGB.icm", "srgb.icc", "srgb.icm"],
        _ => &[],
    }
}

/// The folders of the system profiles the reference searches after its own.
fn system_profile_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        dirs.push(std::path::Path::new(&root).join("System32").join("spool").join("drivers").join("color"));
    }
    if let Ok(d) = std::env::var("COLOR_SYNC_PROFILES") {
        dirs.push(d.into());
    }
    for d in ["/System/Library/ColorSync/Profiles", "/Library/ColorSync/Profiles", "/usr/share/color/icc", "/usr/local/share/color/icc"] {
        dirs.push(d.into());
    }
    if let Some(home) = astrot_core::dirs::home().filter(|_| !cfg!(windows)) {
        dirs.extend(["Library/ColorSync/Profiles", ".local/share/icc", ".color/icc"].map(|d| home.join(d)));
    }
    // the packages of Linux keep theirs in a folder each (`colord`, `ghostscript`)
    let inside = |d: &std::path::PathBuf| -> Vec<std::path::PathBuf> {
        let mut sub: Vec<_> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        sub.sort();
        sub
    };
    let deeper: Vec<std::path::PathBuf> = dirs.iter().flat_map(inside).collect();
    dirs.extend(deeper);
    dirs
}

/// `get_icc_profile_bytes(key)`: Display P3 is the profile the reference ships; the others are
/// searched in the system folders by their file names, and a space whose profile is nowhere
/// becomes sRGB, the profile Little CMS builds, as the reference falls back.
fn space_profile(ctx: &ThreadContext, key: &str) -> Result<Profile<ThreadContext>> {
    let icc = |bytes: &[u8]| Profile::new_icc_context(ctx, bytes).map_err(|e| Error::param("soft_proof", e.to_string()));
    if key == "DisplayP3" {
        return icc(shipped::DISPLAY_P3);
    }
    for dir in system_profile_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let files: Vec<std::path::PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        for wanted in profile_names(key) {
            if let Some(found) = files.iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(wanted)))
                && let Ok(bytes) = std::fs::read(found)
            {
                return icc(&bytes);
            }
        }
    }
    Ok(Profile::new_srgb_context(ctx))
}

fn intent_of(name: &str) -> Option<Intent> {
    match name.to_ascii_lowercase().replace(['-', ' '], "_").as_str() {
        "relative" | "relative_colorimetric" => Some(Intent::RelativeColorimetric),
        "perceptual" => Some(Intent::Perceptual),
        _ => None,
    }
}

fn on_off(args: &[String], key: &str, default: bool) -> Result<bool> {
    match words::opt(args, key) {
        None => Ok(if words::flag(args, key) { true } else { default }),
        Some(v) => match v.to_ascii_lowercase().as_str() {
            "on" | "true" | "yes" | "1" => Ok(true),
            "off" | "false" | "no" | "0" => Ok(false),
            other => Err(Error::param(key, format!("`{other}` is not on or off"))),
        },
    }
}

fn parse(args: &[String]) -> Result<Value> {
    let known = ["working", "display", "profile", "intent", "bpc", "softproof", "display_gamut", "proof_gamut"];
    for a in args {
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        if !a.starts_with('-') || !known.contains(&key) {
            return Err(Error::param("soft_proof", format!("Unknown parameter {a}, aborting.")));
        }
    }
    let working = words::opt(args, "working").unwrap_or("DisplayP3");
    let working = space_key(working).ok_or_else(|| Error::param("working", format!("unknown colour space `{working}`")))?;
    let display = match words::opt(args, "display") {
        Some(d) => space_key(d).ok_or_else(|| Error::param("display", format!("unknown colour space `{d}`")))?,
        None => working,
    };
    let intent = words::opt(args, "intent").unwrap_or("relative");
    if intent_of(intent).is_none() {
        return Err(Error::param("intent", format!("unknown intent `{intent}`: relative or perceptual")));
    }
    Ok(json!({
        "working": working,
        "display": display,
        "profile": words::opt(args, "profile").unwrap_or("").to_string(),
        "intent": if intent.to_ascii_lowercase().starts_with('p') { "perceptual" } else { "relative" },
        "bpc": on_off(args, "bpc", true)?,
        "softproof": on_off(args, "softproof", true)?,
        "display_gamut": on_off(args, "display_gamut", false)?,
        "proof_gamut": on_off(args, "proof_gamut", false)?,
    }))
}

/// `profileToProfile` of 8-bit RGB pixels.
fn convert(
    ctx: &ThreadContext,
    px: &[[u8; 3]],
    from: &Profile<ThreadContext>,
    to: &Profile<ThreadContext>,
    intent: Intent,
    bpc: bool,
) -> Result<Vec<[u8; 3]>> {
    let flags = if bpc { Flags::BLACKPOINT_COMPENSATION } else { Flags::default() };
    // without the memory of the last pixel the transform is shared by every core
    let flags = Flags::NO_CACHE | flags;
    let t: Transform<[u8; 3], [u8; 3], ThreadContext, DisallowCache> =
        Transform::new_flags_context(ctx, from, PixelFormat::RGB_8, to, PixelFormat::RGB_8, intent, flags)
            .map_err(|e| Error::param("soft_proof", format!("the colour transform could not be built: {e}")))?;
    let mut out = vec![[0u8; 3]; px.len()];
    const PART: usize = 1 << 14;
    crate::parx::chunks_mut_enum(&mut out, PART, |k, dst| t.transform_pixels(&px[k * PART..k * PART + dst.len()], dst));
    Ok(out)
}

/// Gives `colour` to the pixels of the mask and tells how many they are.
fn paint(rgb: &mut [[u8; 3]], mask: &[bool], colour: [u8; 3]) -> usize {
    crate::parx::each_mut_zip(rgb, mask, |px, out| {
        if *out {
            *px = colour;
        }
    });
    crate::parx::count(mask, |out| *out)
}

/// `_gamut_mask`: the pixels whose round trip through `target` moves a channel by more than 3.
fn gamut_mask(
    ctx: &ThreadContext,
    src: &[[u8; 3]],
    working: &Profile<ThreadContext>,
    target: &Profile<ThreadContext>,
    intent: Intent,
    bpc: bool,
) -> Result<Vec<bool>> {
    let there = convert(ctx, src, working, target, intent, bpc)?;
    let back = convert(ctx, &there, target, working, intent, bpc)?;
    Ok(crate::parx::collect_range(src.len(), |i| (0..3).any(|c| (i16::from(src[i][c]) - i16::from(back[i][c])).abs() > 3)))
}

fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let s = |k: &str, d: &'static str| p.get(k).and_then(Value::as_str).unwrap_or(d).to_string();
    let b = |k: &str, d: bool| p.get(k).and_then(Value::as_bool).unwrap_or(d);
    let working_key = space_key(&s("working", "DisplayP3")).unwrap_or("DisplayP3");
    let display_key = space_key(&s("display", working_key)).unwrap_or(working_key);
    let intent = intent_of(&s("intent", "relative")).unwrap_or(Intent::RelativeColorimetric);
    let (bpc, softproof) = (b("bpc", true), b("softproof", true));
    let (display_gamut, proof_gamut) = (b("display_gamut", false), b("proof_gamut", false));
    let proof_name = s("profile", "").trim().to_string();

    let ctx = ThreadContext::new();
    let working = space_profile(&ctx, working_key)?;
    let display = space_profile(&ctx, display_key)?;
    let proof = if proof_name.is_empty() {
        None
    } else {
        let path = e.resolve(&proof_name);
        let bytes = std::fs::read(&path).map_err(|err| Error::param("profile", format!("{}: {err}", path.display())))?;
        Some(
            Profile::new_icc_context(&ctx, &bytes)
                .map_err(|err| Error::param("profile", format!("{} is not an ICC profile: {err}", path.display())))?,
        )
    };

    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    // `_copy_preview_array` and `_source_qimage`: three channels in [0, 1], rounded to 8 bits.
    let byte = |v: f32| if v.is_nan() { 0 } else { (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8 };
    let planes: Vec<&[f32]> = img.planes().collect();
    let src: Vec<[u8; 3]> = crate::parx::collect_range(n, |i| {
        let at = |ch: usize| byte(planes[if c >= 3 { ch } else { 0 }][i]);
        [at(0), at(1), at(2)]
    });

    let mut rgb = match (&proof, softproof) {
        (Some(proof), true) => {
            let printed = convert(&ctx, &src, &working, proof, intent, bpc)?;
            convert(&ctx, &printed, proof, &display, intent, bpc)?
        }
        _ => convert(&ctx, &src, &working, &display, intent, bpc)?,
    };
    let mut outside = (0usize, 0usize);
    if display_gamut {
        let mask = gamut_mask(&ctx, &src, &working, &display, intent, bpc)?;
        outside.0 = paint(&mut rgb, &mask, [255, 0, 0]);
    }
    if proof_gamut && let Some(proof) = &proof {
        let mask = gamut_mask(&ctx, &src, &working, proof, intent, bpc)?;
        outside.1 = paint(&mut rgb, &mask, [0, 80, 255]);
    }

    let mut data = vec![0.0f32; 3 * n];
    crate::parx::each_mut_enum(&mut data, |k, v| *v = f32::from(rgb[k % n][k / n]) / 255.0);
    let mut out = Image::from_planar(w, h, 3, data)?;
    out.meta = img.meta.clone();
    *e.image_mut()? = out;
    let through = match (&proof, softproof) {
        (Some(_), true) => format!("{working_key} -> {proof_name} -> {display_key}"),
        _ => format!("{working_key} -> {display_key}"),
    };
    let mut outcome = Outcome::msg(format!(
        "soft_proof: {through} ({} intent, black point compensation {}), {} display and {} proof pixels outside the gamut",
        if intent == Intent::Perceptual { "perceptual" } else { "relative colorimetric" },
        if bpc { "on" } else { "off" },
        outside.0,
        outside.1
    ));
    outcome.data = Some(json!({
        "working": working_key, "display": display_key, "profile": proof_name, "bpc": bpc,
        "display_outside": outside.0, "proof_outside": outside.1,
    }));
    Ok(outcome)
}

/// The rows of the window and of the dialog table.
pub(super) const PARAMS: &[Param] = &[
    Param {
        key: "working",
        label: "Working color space",
        kind: ParamKind::Choice { options: SPACES, default: "DisplayP3" },
        tooltip: "The colour space the frame is in (the working colour space of the settings)",
    },
    Param {
        key: "display",
        label: "Display profile",
        kind: ParamKind::Choice { options: SPACES, default: "DisplayP3" },
        tooltip: "Use the profile that matches the monitor you are proofing on: sRGB for most standard monitors, Display P3 many wide-gamut screens.",
    },
    Param {
        key: "profile",
        label: "Proof profile",
        kind: ParamKind::Path { optional: true },
        tooltip: "The ICC profile of the printer, paper or output device to simulate",
    },
    Param {
        key: "intent",
        label: "Rendering intent",
        kind: ParamKind::Choice { options: &[("relative", "Relative Colorimetric"), ("perceptual", "Perceptual")], default: "relative" },
        tooltip: "Relative colorimetric keeps the colours the medium can hold and clips the others; perceptual compresses the whole gamut",
    },
    Param {
        key: "bpc",
        label: "Black-point compensation",
        kind: ParamKind::Bool { default: true },
        tooltip: "Map the black of the source onto the black of the medium",
    },
    Param {
        key: "softproof",
        label: "Soft proof view",
        kind: ParamKind::Bool { default: true },
        tooltip: "Show the frame as the proof profile renders it",
    },
    Param {
        key: "display_gamut",
        label: "Show display out-of-gamut areas",
        kind: ParamKind::Bool { default: false },
        tooltip: "Red where the display cannot show the colour",
    },
    Param {
        key: "proof_gamut",
        label: "Show proof out-of-gamut areas",
        kind: ParamKind::Bool { default: false },
        tooltip: "Blue where the proof profile cannot hold the colour",
    },
];

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "soft_proof",
        aliases: &[],
        usage: "soft_proof [-working=DisplayP3|AdobeRGB|ProPhotoRGB|sRGB] [-display=...] [-profile=file.icc] [-intent=relative|perceptual] [-bpc=on|off] [-softproof=on|off] [-display_gamut] [-proof_gamut]",
        summary: "Soft proof: the frame as an ICC proof profile and the display render it, with the gamut checks",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: true,
        parse,
        exec,
        params: PARAMS,
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn frame() -> Image {
        let (w, h) = (16usize, 8usize);
        let mut data = vec![0.0f32; w * h * 3];
        for i in 0..w * h {
            let t = i as f32 / (w * h) as f32;
            data[i] = t;
            data[w * h + i] = 1.0 - t;
            data[2 * w * h + i] = (0.3 + t * 0.9).min(1.0);
        }
        Image::from_planar(w, h, 3, data).unwrap()
    }

    #[test]
    fn the_same_space_on_both_sides_keeps_the_8_bit_frame() {
        let mut e = Engine::new();
        e.image = Some(frame());
        let before: Vec<f32> = frame().data().iter().map(|v| f32::from((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8) / 255.0).collect();
        e.exec_line("soft_proof -working=srgb -display=srgb").unwrap();
        let after = e.image().unwrap().data().to_vec();
        for (a, b) in before.iter().zip(&after) {
            assert!((a - b).abs() <= 1.0 / 255.0 + 1e-6, "{a} {b}");
        }
    }

    #[test]
    fn the_gamut_check_of_a_wider_working_space_paints_the_display() {
        let mut e = Engine::new();
        e.image = Some(frame());
        let out = e.exec_line("soft_proof -working=DisplayP3 -display=sRGB -display_gamut").unwrap();
        let outside = out.data.unwrap()["display_outside"].as_u64().unwrap();
        assert!(outside > 0, "saturated P3 colours fall outside sRGB");
        let img = e.image().unwrap();
        let n = img.width() * img.height();
        let red = (0..n).filter(|&i| img.data()[i] == 1.0 && img.data()[n + i] == 0.0 && img.data()[2 * n + i] == 0.0).count();
        assert!(red as u64 >= outside);
    }

    #[test]
    fn the_options_are_checked() {
        let mut e = Engine::new();
        e.image = Some(frame());
        assert!(e.exec_line("soft_proof -intent=saturation").is_err());
        assert!(e.exec_line("soft_proof -working=cmyk").is_err());
        assert!(e.exec_line("soft_proof -paper=warm").is_err());
        assert!(e.exec_line("soft_proof -profile=/nowhere/missing.icc").is_err());
        assert!(e.exec_line("soft_proof -bpc=perhaps").is_err());
    }
}
