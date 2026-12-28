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
// -----------------------------------------------------------------------------

use astrot_core::Error;
use astrot_core::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

/// The profiles the engine builds itself, in the order it looks for them (`g_ascii_strncasecmp` on
/// these prefixes, the first that matches winning).
const BUILT_IN: [&str; 11] = [
    "srgblinear",
    "srgb",
    "rec2020linear",
    "rec2020",
    "graysrgb",
    "grayrec2020",
    "graylinear",
    "working",
    "linear",
    "adobergb",
    "prophoto",
];

/// The profile a name stands for: one of the built-in ones, or the file the name points at.
pub(super) fn target_profile(e: &Engine, name: &str) -> Result<astrot_color::icc::Profile> {
    let lower = name.to_ascii_lowercase();
    if let Some(found) = BUILT_IN.iter().find(|n| lower.starts_with(*n)) {
        let profile = astrot_color::icc::builtin(found).or_else(|| astrot_color::icc::builtin_gray(found));
        return profile.ok_or_else(|| Error::param("icc_convert_to", format!("the profile {found} could not be built")));
    }
    let path = e.resolve(name);
    let bytes = std::fs::read(&path).map_err(|err| Error::Io { path: path.clone(), source: err })?;
    if !is_icc(&bytes) {
        return Err(Error::Io { path, source: std::io::Error::new(std::io::ErrorKind::InvalidData, "not an ICC profile") });
    }
    astrot_color::icc::from_bytes(&bytes).ok_or_else(|| Error::param("icc_convert_to", "the profile could not be read"))
}

/// The four intents a conversion can be asked for.
const INTENTS: [&str; 4] = ["perceptual", "relative", "saturation", "absolute"];

/// `icc_assign profile` and `icc_convert_to profile [intent]`.
#[derive(Debug, Serialize, Deserialize)]
struct IccParams {
    profile: String,
    intent: Option<String>,
}

fn parse_icc(args: &[String]) -> Result<Value> {
    let Some(profile) = args.first() else {
        return Err(crate::words::usage_err("icc_assign profile"));
    };
    let intent = match args.get(1) {
        None => None,
        Some(w) => {
            if !INTENTS.iter().any(|i| i.eq_ignore_ascii_case(w)) {
                return Err(Error::param(
                    "icc_convert_to",
                    "Specified intent not recognized. Specify one of \"perceptual\", \"relative\", \"saturation\" or \"absolute\"",
                ));
            }
            Some(w.to_ascii_lowercase())
        }
    };
    if args.len() > 2 {
        return Err(crate::words::usage_err("icc_convert_to profile [intent]"));
    }
    ser(&IccParams { profile: profile.clone(), intent })
}

/// Whether a file is an ICC profile: the four letters every one of them carries, forty bytes
/// from its beginning (`acsp`).
/// The image in sRGB, for the files written without a profile (WebP, JPEG XL): the programs that
/// open them take their samples for it.
pub fn in_srgb(img: &astrot_core::Image) -> std::borrow::Cow<'_, astrot_core::Image> {
    if let Some(profile) = img.meta.icc_profile.as_deref() {
        let mut out = img.clone();
        let channels = out.channels();
        if astrot_color::icc::to_srgb(out.data_mut(), channels, profile) {
            return std::borrow::Cow::Owned(out);
        }
    }
    std::borrow::Cow::Borrowed(img)
}

fn is_icc(b: &[u8]) -> bool {
    b.len() > 40 && &b[36..40] == b"acsp"
}

pub(super) fn exec_icc_assign(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: IccParams = de(v)?;
    let name = p.profile.to_ascii_lowercase();
    if let Some(built) = BUILT_IN.iter().find(|n| name.starts_with(*n)) {
        // The built-in profile is the one engine ships, built from the same primaries and curve;
        // its bytes go into the header, as the reference stores its own.
        let profile = if e.image()?.channels() == 1 {
            astrot_color::icc::builtin_for_mono(built).ok_or_else(|| Error::param("icc_assign", "Error opening target ICC profile."))?
        } else {
            target_profile(e, built)?
        };
        let bytes = astrot_color::icc::to_bytes(&profile)
            .ok_or_else(|| Error::param("icc_assign", format!("the profile {built} could not be written")))?;
        e.image_mut()?.meta.icc_profile = Some(bytes.clone());
        return Ok(Outcome {
            messages: vec!["Color profile assignment complete.".to_string()],
            data: Some(json!({ "profile": built, "size": bytes.len() })),
        });
    }
    let path = e.resolve(&p.profile);
    let bytes = std::fs::read(&path).map_err(|err| Error::Io { path: path.clone(), source: err })?;
    if !is_icc(&bytes) {
        return Err(Error::Io { path, source: std::io::Error::new(std::io::ErrorKind::InvalidData, "not an ICC profile") });
    }
    e.image_mut()?.meta.icc_profile = Some(bytes.clone());
    Ok(Outcome {
        messages: vec!["Color profile assignment complete.".to_string()],
        data: Some(json!({ "profile": p.profile, "size": bytes.len() })),
    })
}

pub(super) fn exec_icc_convert_to(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: IccParams = de(v)?;
    let source_bytes = match e.image()?.meta.icc_profile.clone() {
        Some(bytes) => bytes,
        None => {
            return Err(Error::param("icc_convert_to", "Image has no color profile assigned to convert from. Assign a profile first."));
        }
    };
    let source = astrot_color::icc::from_bytes(&source_bytes)
        .ok_or_else(|| Error::param("icc_convert_to", "The profile of the image could not be read, aborting."))?;
    let target = target_profile(e, &p.profile)?;
    let (exact_source, exact_target) = (astrot_color::icc::precise(source), astrot_color::icc::precise(target_profile(e, &p.profile)?));
    // Two profiles of the same space: the image only changes its label.
    let same = e.image()?.channels() == 3 && astrot_color::icc::same_space(&exact_source, &exact_target);
    // Without an intent the conversion is relative colorimetric.
    let intent = astrot_color::icc::intent_or_default(p.intent.as_deref());
    if !same {
        let img = e.image_mut()?;
        let channels = img.channels();
        if super::plan_ushort(img) {
            // An image held as 16-bit integers goes through a 16-bit transform.
            let mut words: Vec<u16> = img.data().iter().map(|&v| astrot_stats::robust::word_of(v)).collect();
            astrot_color::icc::convert_words(&mut words, channels, &exact_source, &exact_target, intent)
                .map_err(|err| Error::param("icc_convert_to", err))?;
            for (dst, w) in img.data_mut().iter_mut().zip(&words) {
                *dst = f32::from(*w) / 65535.0;
            }
        } else {
            astrot_color::icc::convert_exact(img.data_mut(), channels, &exact_source, &exact_target, intent)
                .map_err(|err| Error::param("icc_convert_to", err))?;
        }
    }
    let bytes = astrot_color::icc::to_bytes(&target)
        .ok_or_else(|| Error::param("icc_convert_to", "The target profile could not be written, aborting."))?;
    e.image_mut()?.meta.icc_profile = Some(bytes.clone());
    Ok(Outcome {
        messages: vec!["Color space conversion complete.".to_string()],
        data: Some(json!({ "profile": p.profile, "size": bytes.len() })),
    })
}

fn parse_icc_remove(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(crate::words::usage_err("icc_remove"));
    }
    ser(&())
}

fn exec_icc_remove(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let (): () = de(v)?;
    e.image_mut()?.meta.icc_profile = None;
    // the engine says nothing here, which leaves one line to say what is no longer there.
    Ok(Outcome { messages: vec!["Color profile removed.".to_string()], data: None })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "icc_assign",
            aliases: &[],
            usage: "icc_assign profile",
            summary: "Say what the colours of the image mean",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: false,
            parse: parse_icc,
            exec: exec_icc_assign,
            params: &[],
        },
        CommandSpec {
            name: "icc_convert_to",
            aliases: &[],
            usage: "icc_convert_to profile [intent]",
            summary: "Convert the colours of the image to another profile",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: false,
            parse: parse_icc,
            exec: exec_icc_convert_to,
            params: &[],
        },
        CommandSpec {
            name: "icc_remove",
            aliases: &[],
            usage: "icc_remove",
            summary: "Forget the colour profile of the image",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: false,
            parse: parse_icc_remove,
            exec: exec_icc_remove,
            params: &[],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::Image;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_TEST_DIR: AtomicUsize = AtomicUsize::new(0);

    /// A directory with a file that is a colour profile in it, and one that is not.
    fn dir() -> std::path::PathBuf {
        let suffix = NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("astrot_icc_{}_{}", std::process::id(), suffix));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("the directory");
        let mut profile = vec![0u8; 128];
        profile[36..40].copy_from_slice(b"acsp");
        std::fs::write(d.join("camera.icc"), &profile).expect("the profile");
        std::fs::write(d.join("not.icc"), b"this is nothing at all").expect("the file");
        d
    }

    fn engine(dir: &std::path::Path) -> Engine {
        let mut e = Engine::new();
        e.cwd = dir.to_path_buf();
        e.image = Some(Image::new(4, 4, 3).expect("the image"));
        e
    }

    #[test]
    fn a_profile_is_put_in_the_image() {
        let d = dir();
        let mut e = engine(&d);
        let out = e.exec_line("icc_assign camera.icc").expect("the line runs");
        assert_eq!(out.messages, vec!["Color profile assignment complete."]);
        let profile = e.image.as_ref().expect("the image").meta.icc_profile.clone().expect("the profile");
        assert_eq!(profile.len(), 128);
        assert_eq!(&profile[36..40], b"acsp");
        assert_eq!(out.data.as_ref().expect("the data")["size"], 128);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_conversion_to_the_space_the_image_is_in_leaves_the_pixels() {
        let d = dir();
        let mut e = engine(&d);
        let data: Vec<f32> = (0..48).map(|i| 0.001 + i as f32 * 1e-5).collect();
        e.image = Some(Image::from_planar(4, 4, 3, data.clone()).expect("the image"));
        e.exec_line("icc_assign srgb").expect("the line runs");
        e.exec_line("icc_convert_to srgb").expect("the line runs");
        assert_eq!(e.image.as_ref().expect("the image").data(), &data[..]);
        e.exec_line("icc_convert_to srgblinear").expect("the line runs");
        assert_ne!(e.image.as_ref().expect("the image").data(), &data[..]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_profile_that_is_not_one_is_refused() {
        let d = dir();
        let mut e = engine(&d);
        assert!(e.exec_line("icc_assign not.icc").is_err());
        assert!(e.exec_line("icc_assign nowhere.icc").is_err());
        assert!(e.image.as_ref().expect("the image").meta.icc_profile.is_none());
        assert!(e.exec_line("icc_assign").is_err());
        // A name that begins with one of the built-in profiles is taken for that profile: the
        // comparison is made on the first letters only, as the reference does.
        let out = e.exec_line("icc_assign srgb_extra.icc").expect("the built-in wins");
        assert_eq!(out.data.as_ref().expect("the data")["profile"], "srgb");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_profile_is_taken_away() {
        let d = dir();
        let mut e = engine(&d);
        e.exec_line("icc_assign camera.icc").expect("the line runs");
        let out = e.exec_line("icc_remove").expect("the line runs");
        assert_eq!(out.messages, vec!["Color profile removed."]);
        assert!(e.image.as_ref().expect("the image").meta.icc_profile.is_none());
        assert!(e.exec_line("icc_remove now").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_conversion_is_refused_without_a_profile() {
        let d = dir();
        let mut e = engine(&d);
        // Without a profile there is nothing to convert from, and the engine says so before all else.
        let err = e.exec_line("icc_convert_to srgb").expect_err("no profile");
        assert!(err.to_string().contains("Image has no color profile assigned to convert from."), "{err}");
        // The intent is read and recognised or refused before anything else is tried.
        assert!(e.exec_line("icc_convert_to srgb sideways").is_err());
        assert!(e.exec_line("icc_convert_to").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_built_in_profile_is_assigned_and_converted_to() {
        let d = dir();
        let mut e = engine(&d);
        // A grey ramp, assigned sRGB and converted to linear sRGB: the mid grey becomes darker,
        // the black and the white stay where they are.
        {
            let img = e.image_mut().expect("the image");
            let data = img.data_mut();
            for (i, v) in data.iter_mut().enumerate() {
                *v = [0.0f32, 0.25, 0.5, 0.75][i % 4];
            }
        }
        let out = e.exec_line("icc_assign srgb").expect("the built-in profile");
        assert_eq!(out.messages, vec!["Color profile assignment complete."]);
        let out = e.exec_line("icc_convert_to srgblinear").expect("the conversion");
        assert_eq!(out.messages, vec!["Color space conversion complete."]);
        let data = e.image.as_ref().expect("the image").data().to_vec();
        // 0.5 sRGB is 0.2140 in linear light, 0.25 is 0.0509, 0.75 is 0.5225.
        let mid: Vec<f32> = data.iter().copied().filter(|v| (*v - 0.214).abs() < 0.01).collect();
        assert!(!mid.is_empty(), "{data:?}");
        assert!(data.iter().any(|v| *v < 0.06), "{data:?}");
        assert!(data.iter().all(|v| (0.0..=1.0).contains(v)), "{data:?}");
        // The profile of the image is the linear one now.
        let stored = e.image.as_ref().expect("the image").meta.icc_profile.clone().expect("a profile");
        assert_eq!(&stored[36..40], b"acsp");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_four_letters_of_a_profile_are_looked_for() {
        let mut b = vec![0u8; 128];
        assert!(!is_icc(&b));
        b[36..40].copy_from_slice(b"acsp");
        assert!(is_icc(&b));
        assert!(!is_icc(&b[..40]));
    }
}
