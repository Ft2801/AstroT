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
// -----------------------------------------------------------------------------

use lcms2::{CIExyY, CIExyYTRIPLE, Flags, PixelFormat, ToneCurve, Transform};

/// The profile type of Little CMS, re-exported so the commands do not depend on the crate.
pub use lcms2::{Intent, Profile};
/// The pieces of the bare library (a context of its own, without the fast float plug-in) the 8-bit
/// conversions of the Soft Proof use.
pub mod bare {
    pub use lcms2::{DisallowCache, Flags, PixelFormat, ThreadContext, Transform};
}

/// The white point of D65, shared by every profile the engine builds.
fn d65() -> CIExyY {
    CIExyY { x: 0.3127, y: 0.3290, Y: 1.0 }
}

/// The white point of D50, the one of the ProPhoto RGB profile.
fn d50() -> CIExyY {
    CIExyY { x: 0.3457, y: 0.3585, Y: 1.0 }
}

/// The primaries of Adobe RGB (1998).
fn adobe_primaries() -> CIExyYTRIPLE {
    CIExyYTRIPLE {
        Red: CIExyY { x: 0.64, y: 0.33, Y: 1.0 },
        Green: CIExyY { x: 0.21, y: 0.71, Y: 1.0 },
        Blue: CIExyY { x: 0.15, y: 0.06, Y: 1.0 },
    }
}

/// The primaries of ProPhoto RGB (ROMM).
fn prophoto_primaries() -> CIExyYTRIPLE {
    CIExyYTRIPLE {
        Red: CIExyY { x: 0.7347, y: 0.2653, Y: 1.0 },
        Green: CIExyY { x: 0.1596, y: 0.8404, Y: 1.0 },
        Blue: CIExyY { x: 0.0366, y: 0.0001, Y: 1.0 },
    }
}

/// The name a profile carries, for the windows that show it.
pub fn description(profile: &Profile) -> Option<String> {
    profile.info(lcms2::InfoType::Description, lcms2::Locale::none())
}

/// The profiles the reference ships (`icc_default_profiles.h`): Elle Stone's well-behaved V4
/// profiles, byte for byte (CC BY-SA 3.0, see `data/icc/README.md`).
pub mod shipped {
    pub const SRGB_LINEAR: &[u8] = include_bytes!("../data/icc/sRGB_elle_V4_g10.icc");
    pub const SRGB_TRC: &[u8] = include_bytes!("../data/icc/sRGB_elle_V4_srgbtrc.icc");
    pub const REC2020_LINEAR: &[u8] = include_bytes!("../data/icc/Rec2020_elle_V4_g10.icc");
    pub const REC2020_TRC: &[u8] = include_bytes!("../data/icc/Rec2020_elle_V4_rec709.icc");
    pub const GRAY_LINEAR: &[u8] = include_bytes!("../data/icc/Gray_elle_V4_g10.icc");
    pub const GRAY_SRGBTRC: &[u8] = include_bytes!("../data/icc/Gray_elle_V4_srgbtrc.icc");
    pub const GRAY_REC709TRC: &[u8] = include_bytes!("../data/icc/Gray_elle_V4_rec709.icc");
    /// The Display P3 profile the reference ships (`legacy/resources/DisplayP3.icc`), the
    /// working colour space of its Soft Proof.
    pub const DISPLAY_P3: &[u8] = include_bytes!("../data/icc/DisplayP3.icc");
}

/// The profile a name stands for, with the prefixes of the reference and its order.
pub fn builtin(name: &str) -> Option<Profile> {
    let lower = name.to_ascii_lowercase();
    let has = |prefix: &str| lower.starts_with(prefix);
    let open = |bytes: &[u8]| Profile::new_icc(bytes).ok();
    if has("srgblinear") {
        return open(shipped::SRGB_LINEAR);
    } else if has("srgb") {
        return open(shipped::SRGB_TRC);
    } else if has("rec2020linear") {
        return open(shipped::REC2020_LINEAR);
    } else if has("rec2020") {
        return open(shipped::REC2020_TRC);
    } else if has("working") {
        // the working profile of the reference: sRGB with its tone curve.
        return open(shipped::SRGB_TRC);
    } else if has("linear") {
        // `color_profile_linear_from_color_profile` of the sRGB working profile.
        return open(shipped::SRGB_LINEAR);
    }
    if has("adobergb") || has("adobe1998") {
        // Adobe RGB (1998): D65 white and the 2.19921875 gamma of the specification.
        let curve = ToneCurve::new(563.0 / 256.0);
        Profile::new_rgb(&d65(), &adobe_primaries(), &[&curve, &curve, &curve]).ok()
    } else if has("prophoto") {
        // ProPhoto RGB: D50 white and a 1.8 gamma.
        let curve = ToneCurve::new(1.8);
        Profile::new_rgb(&d50(), &prophoto_primaries(), &[&curve, &curve, &curve]).ok()
    } else {
        None
    }
}

/// The grey profile the reference assigns for an RGB name when the image is monochrome
/// (`process_icc_assign`): linear for the linear names, the sRGB and Rec.709 curves otherwise.
pub fn builtin_for_mono(name: &str) -> Option<Profile> {
    let lower = name.to_ascii_lowercase();
    let bytes = if lower.starts_with("srgblinear") || lower.starts_with("rec2020linear") || lower.starts_with("linear") {
        shipped::GRAY_LINEAR
    } else if lower.starts_with("srgb") || lower.starts_with("working") {
        shipped::GRAY_SRGBTRC
    } else if lower.starts_with("rec2020") {
        shipped::GRAY_REC709TRC
    } else {
        return builtin_gray(name);
    };
    Profile::new_icc(bytes).ok()
}

/// The grey profiles of the reference: `graysrgb`, `grayrec2020` and `graylinear`.
/// Whether two RGB profiles describe the same colour space: a grid of 125 colours goes through
/// the transform from one to the other and comes back within a hundredth. This compares the
/// colorimetry (primaries, white point, tone curves), whatever the names, versions or tags of the
/// profiles: two sRGB profiles written by different programs are the same space. Their rounded
/// primaries and curves alone are worth some thousandths near black, where the sRGB curve is steep;
/// two spaces really different are several hundredths apart.
pub fn same_space(a: &Profile, b: &Profile) -> bool {
    let levels = [0.0f32, 0.05, 0.25, 0.6, 1.0];
    let mut data = Vec::with_capacity(125 * 3);
    for r in levels {
        for g in levels {
            for bl in levels {
                data.extend_from_slice(&[r, g, bl]);
            }
        }
    }
    let original = data.clone();
    if convert_rgb(&mut data, a, b, Intent::RelativeColorimetric).is_err() {
        return false;
    }
    data.iter().zip(&original).all(|(x, y)| (x - y).abs() < 1e-2)
}

pub fn builtin_gray(name: &str) -> Option<Profile> {
    let lower = name.to_ascii_lowercase();
    let bytes = if lower.starts_with("graylinear") {
        shipped::GRAY_LINEAR
    } else if lower.starts_with("grayrec2020") {
        shipped::GRAY_REC709TRC
    } else if lower.starts_with("graysrgb") {
        shipped::GRAY_SRGBTRC
    } else {
        return None;
    };
    Profile::new_icc(bytes).ok()
}

/// Install the fast floating point plug-in of Little CMS in the global context, once: the
/// reference creates its colour contexts with it, so its float transforms are the optimised
/// ones of the plug-in (tables of the curves, a matrix in float, tetrahedral CLUTs) and not the
/// ones of the bare library.
fn fast_float() {
    astrot_lcmsff::install();
}

/// Convert pixels between two profiles, in place: three planes for a colour image, one for a
/// monochrome one. Values outside [0, 1] are kept, as the reference keeps them.
pub fn convert(data: &mut [f32], channels: usize, source: &Profile, target: &Profile, rendering: Intent) -> Result<(), String> {
    match channels {
        3 => convert_rgb(data, source, target, rendering),
        1 => transform_pixels(data, source, target, PixelFormat::GRAY_FLT, rendering),
        _ => Err(format!("a {channels} channel image cannot be converted")),
    }
}

/// Convert 16-bit pixels between two profiles, in place, three planes or one: the reference
/// transforms an image it holds as 16-bit integers with a 16-bit transform (`TYPE_RGB_16` /
/// `TYPE_GRAY_16`), not through float.
pub fn convert_words(data: &mut [u16], channels: usize, source: &Profile, target: &Profile, rendering: Intent) -> Result<(), String> {
    match channels {
        3 => {
            let pixels = data.len() / 3;
            let mut triples: Vec<[u16; 3]> = crate::parx::collect_range(pixels, |i| [data[i], data[pixels + i], data[2 * pixels + i]]);
            transform_pixels(&mut triples, source, target, PixelFormat::RGB_16, rendering)?;
            scatter_planes(data, &triples);
            Ok(())
        }
        1 => transform_pixels(data, source, target, PixelFormat::GRAY_16, rendering),
        _ => Err(format!("a {channels} channel image cannot be converted")),
    }
}

/// The CIE L*a*b* planes of three planes taken as sRGB (`split -lab` of the reference, which takes
/// the profile of the image away first): `TYPE_Lab_FLT`, L* from 0 to 100.
pub fn srgb_to_lab(data: &mut [f32]) -> Result<(), String> {
    let pixels = data.len() / 3;
    let mut triples: Vec<[f32; 3]> = crate::parx::collect_range(pixels, |i| [data[i], data[pixels + i], data[2 * pixels + i]]);
    let (srgb, lab) = srgb_and_lab()?;
    transform_formats(&mut triples, &srgb, &lab, PixelFormat::RGB_FLT, PixelFormat::Lab_FLT, Intent::RelativeColorimetric)?;
    scatter_planes(data, &triples);
    Ok(())
}

/// The same of 16 bit planes (`TYPE_Lab_16`).
pub fn srgb_to_lab_words(data: &mut [u16]) -> Result<(), String> {
    let pixels = data.len() / 3;
    let mut triples: Vec<[u16; 3]> = crate::parx::collect_range(pixels, |i| [data[i], data[pixels + i], data[2 * pixels + i]]);
    let (srgb, lab) = srgb_and_lab()?;
    transform_formats(&mut triples, &srgb, &lab, PixelFormat::RGB_16, PixelFormat::Lab_16, Intent::Perceptual)?;
    scatter_planes(data, &triples);
    Ok(())
}

fn srgb_and_lab() -> Result<(Profile, Profile), String> {
    let srgb = builtin("srgb").ok_or("the sRGB profile could not be opened")?;
    let lab = Profile::new_lab4_context(lcms2::GlobalContext::new(), &d50()).map_err(|e| e.to_string())?;
    Ok((srgb, lab))
}

/// Put converted triples back in the three planes of the image.
fn scatter_planes<T: Copy + Send + Sync>(data: &mut [T], triples: &[[T; 3]]) {
    let pixels = triples.len();
    let (r, rest) = data.split_at_mut(pixels);
    let (g, b) = rest.split_at_mut(pixels);
    crate::parx::each_mut_enum(&mut r[..], |i, v| *v = triples[i][0]);
    crate::parx::each_mut_enum(&mut g[..pixels], |i, v| *v = triples[i][1]);
    crate::parx::each_mut_enum(&mut b[..pixels], |i, v| *v = triples[i][2]);
}

/// Run a transform between two profiles over packed pixels of one format, in place. A transform
/// of the library is used by one thread at a time: a large frame is cut into a block per core,
/// each converted by a transform of its own built from the same two profiles (the result of a
/// pixel does not depend on the transform that converts it).
fn transform_pixels<T: Copy + Send + lcms2::Pod>(
    pixels: &mut [T],
    source: &Profile,
    target: &Profile,
    format: PixelFormat,
    rendering: Intent,
) -> Result<(), String> {
    transform_formats(pixels, source, target, format, format, rendering)
}

/// `transform_pixels` between two formats of the same size.
fn transform_formats<T: Copy + Send + lcms2::Pod>(
    pixels: &mut [T],
    source: &Profile,
    target: &Profile,
    format: PixelFormat,
    out_format: PixelFormat,
    rendering: Intent,
) -> Result<(), String> {
    fast_float();
    let transform: Transform<T, T> = Transform::new(source, format, target, out_format, rendering)
        .map_err(|e| format!("the colour transform could not be created: {e}"))?;
    let (src_bytes, dst_bytes) = (to_bytes(source), to_bytes(target));
    let threads = rayon::current_num_threads();
    let (Some(src_bytes), Some(dst_bytes)) = (src_bytes, dst_bytes) else {
        transform.transform_in_place(pixels);
        return Ok(());
    };
    if pixels.len() < (1 << 16) || threads < 2 {
        transform.transform_in_place(pixels);
        return Ok(());
    }
    let failed = std::sync::atomic::AtomicBool::new(false);
    let block_len = pixels.len().div_ceil(threads);
    crate::parx::chunks_mut(pixels, block_len, |block| {
        let made = Profile::new_icc(&src_bytes).and_then(|s| {
            let t = Profile::new_icc(&dst_bytes)?;
            Transform::<T, T>::new(&s, format, &t, out_format, rendering)
        });
        match made {
            Ok(tr) => tr.transform_in_place(block),
            Err(_) => failed.store(true, std::sync::atomic::Ordering::Relaxed),
        }
    });
    if failed.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("the colour transform could not be created".to_string());
    }
    Ok(())
}

/// [`convert`] with the curves worked out by their formula for each sample. The fast transforms read them
/// from a table: under its first step, where a linear image of faint stars keeps most of its
/// samples, a power curve comes out wrong.
pub fn convert_exact(data: &mut [f32], channels: usize, source: &Profile, target: &Profile, rendering: Intent) -> Result<(), String> {
    match channels {
        3 => {
            let pixels = data.len() / 3;
            let mut triples: Vec<[f32; 3]> = crate::parx::collect_range(pixels, |i| [data[i], data[pixels + i], data[2 * pixels + i]]);
            transform_exact(&mut triples, source, target, PixelFormat::RGB_FLT, rendering)?;
            scatter_planes(data, &triples);
            Ok(())
        }
        1 => transform_exact(data, source, target, PixelFormat::GRAY_FLT, rendering),
        _ => Err(format!("a {channels} channel image cannot be converted")),
    }
}

/// The transform of [`convert_exact`], in a context of its own, where the fast transforms are not
/// installed, and shared by every core.
fn transform_exact<T: Copy + Send + lcms2::Pod>(
    pixels: &mut [T],
    source: &Profile,
    target: &Profile,
    format: PixelFormat,
    rendering: Intent,
) -> Result<(), String> {
    let ctx = lcms2::ThreadContext::new();
    let failed = |e: lcms2::Error| format!("the colour transform could not be created: {e}");
    let open = |p: &Profile| lcms2::Profile::new_icc_context(&ctx, &p.icc().map_err(failed)?).map_err(failed);
    let (from, to) = (open(source)?, open(target)?);
    let flags = Flags::NO_CACHE | Flags::NO_OPTIMIZE;
    let transform: Transform<T, T, lcms2::ThreadContext, lcms2::DisallowCache> =
        Transform::new_flags_context(&ctx, &from, format, &to, format, rendering, flags).map_err(failed)?;
    crate::parx::chunks_mut(pixels, 1 << 16, |block| transform.transform_in_place(block));
    Ok(())
}

/// Open a profile from the bytes of an ICC file.
pub fn from_bytes(bytes: &[u8]) -> Option<Profile> {
    Profile::new_icc(bytes).ok()
}

/// The same colour space with exact curves. Many files carry an sRGB profile whose curve is a
/// table of 16-bit numbers: in the few values just above black, where a linear image keeps nearly
/// all its data, a conversion through it leaves only some steps. The built-in profile of the
/// same space has the formula instead.
pub fn precise(profile: Profile) -> Profile {
    if profile.color_space() != lcms2::ColorSpaceSignature::RgbData {
        return profile;
    }
    ["srgb", "srgblinear", "adobergb", "prophotorgb", "rec2020", "rec2020linear"]
        .into_iter()
        .filter_map(builtin)
        .find(|known| same_space(&profile, known))
        .unwrap_or(profile)
}

/// Whether the bytes of a profile describe an image of `channels` planes: RGB for three, grey for one.
pub fn describes(bytes: &[u8], channels: usize) -> bool {
    let space: &[u8] = if channels == 1 { b"GRAY" } else { b"RGB " };
    bytes.get(36..40) == Some(b"acsp") && bytes.get(16..20) == Some(space)
}

/// The profile an image of `channels` planes without one takes in the workspace `name`: the
/// profile itself for a colour image, its grey counterpart for a mono one.
pub fn default_bytes(name: &str, channels: usize) -> Option<Vec<u8>> {
    let profile = match channels {
        1 => builtin_for_mono(name).or_else(|| builtin_gray("graysrgb")),
        3 => builtin(name),
        _ => None,
    };
    to_bytes(&profile?)
}

/// The samples of an image with `profile`, turned into sRGB: what a picture without a profile is
/// taken for. False when they already are, or when the profile does not describe them.
pub fn to_srgb(data: &mut [f32], channels: usize, profile: &[u8]) -> bool {
    if !describes(profile, channels) {
        return false;
    }
    let target = if channels == 1 { builtin_gray("graysrgb") } else { builtin("sRGB") };
    let (Some(source), Some(target)) = (from_bytes(profile), target) else { return false };
    let (source, target) = (precise(source), precise(target));
    if channels == 3 && same_space(&source, &target) {
        return false;
    }
    convert_exact(data, channels, &source, &target, intent_or_default(None)).is_ok()
}

/// The bytes of a profile, ready to be stored in an image header.
pub fn to_bytes(profile: &Profile) -> Option<Vec<u8>> {
    profile.icc().ok()
}

/// The intent of a name, the relative colorimetric one when the line names none.
pub fn intent_or_default(name: Option<&str>) -> Intent {
    name.and_then(intent).unwrap_or(Intent::RelativeColorimetric)
}

/// The rendering intents of the command line.
pub fn intent(name: &str) -> Option<Intent> {
    match name.to_ascii_lowercase().as_str() {
        "perceptual" => Some(Intent::Perceptual),
        "relative" => Some(Intent::RelativeColorimetric),
        "saturation" => Some(Intent::Saturation),
        "absolute" => Some(Intent::AbsoluteColorimetric),
        _ => None,
    }
}

/// Convert planar RGB pixels from one profile to another, in place. Values outside [0, 1] are
/// kept, as the reference keeps them.
pub fn convert_rgb(data: &mut [f32], source: &Profile, target: &Profile, rendering: Intent) -> Result<(), String> {
    let pixels = data.len() / 3;
    let mut triples: Vec<[f32; 3]> = crate::parx::collect_range(pixels, |i| [data[i], data[pixels + i], data[2 * pixels + i]]);
    transform_pixels(&mut triples, source, target, PixelFormat::RGB_FLT, rendering)?;
    scatter_planes(data, &triples);
    Ok(())
}

/// Render the pixels as the proof profile would print them and bring them back into the source
/// space: the frame then shows on screen what the print will look like. `bpc` asks Little CMS for
/// the black point compensation of the reference dialog, `intent` and `proof_intent` are the two
/// rendering intents of a proofing transform (source and proof).
pub fn proof(
    data: &mut [f32],
    channels: usize,
    source: &Profile,
    proof: &Profile,
    intent: Intent,
    proof_intent: Intent,
    bpc: bool,
) -> Result<(), String> {
    fast_float();
    let flags = if bpc { Flags::SOFT_PROOFING | Flags::BLACKPOINT_COMPENSATION } else { Flags::SOFT_PROOFING };
    // without the memory of the last pixel the transform is shared by every core
    let flags = Flags::NO_CACHE | flags;
    if channels == 3 {
        let transform: Transform<[f32; 3], [f32; 3], lcms2::GlobalContext, lcms2::DisallowCache> = Transform::new_proofing_context(
            lcms2::GlobalContext::new(),
            source,
            PixelFormat::RGB_FLT,
            source,
            PixelFormat::RGB_FLT,
            proof,
            intent,
            proof_intent,
            flags,
        )
        .map_err(|e| format!("the proofing transform could not be created: {e}"))?;
        let pixels = data.len() / 3;
        let mut triples: Vec<[f32; 3]> = crate::parx::collect_range(pixels, |i| [data[i], data[pixels + i], data[2 * pixels + i]]);
        crate::parx::chunks_mut(&mut triples, 1 << 14, |block| transform.transform_in_place(block));
        let (r, rest) = data.split_at_mut(pixels);
        let (g, b) = rest.split_at_mut(pixels);
        crate::parx::each_mut_enum3(r, g, &mut b[..pixels], |i, r, g, b| {
            [*r, *g, *b] = triples[i].map(|v| v.clamp(0.0, 1.0));
        });
        return Ok(());
    }
    if channels == 1 {
        let transform: Transform<f32, f32, lcms2::GlobalContext, lcms2::DisallowCache> = Transform::new_proofing_context(
            lcms2::GlobalContext::new(),
            source,
            PixelFormat::GRAY_FLT,
            source,
            PixelFormat::GRAY_FLT,
            proof,
            intent,
            proof_intent,
            flags,
        )
        .map_err(|e| format!("the proofing transform could not be created: {e}"))?;
        let mut values: Vec<f32> = data.to_vec();
        crate::parx::chunks_mut(&mut values, 1 << 16, |block| transform.transform_in_place(block));
        crate::parx::each_mut_zip(&mut (data)[..], &(values)[..], |dst, v| {
            *dst = v.clamp(0.0, 1.0);
        });
        return Ok(());
    }
    Err(format!("a {channels} channel image cannot be proofed"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    /// The sRGB profile most files carry: rounded primaries and a curve of 1024 16-bit numbers.
    fn tabled_srgb() -> Profile {
        let table: Vec<u16> = (0..1024)
            .map(|i| {
                let v = f64::from(i) / 1023.0;
                let linear = if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
                (linear * 65535.0).round() as u16
            })
            .collect();
        let curve = ToneCurve::new_tabulated(&table);
        let xy = |x, y| lcms2::CIExyY { x, y, Y: 1.0 };
        let primaries = lcms2::CIExyYTRIPLE { Red: xy(0.64, 0.33), Green: xy(0.3, 0.6), Blue: xy(0.15, 0.06) };
        let made = Profile::new_rgb(&d65(), &primaries, &[&curve, &curve, &curve]).unwrap();
        from_bytes(&to_bytes(&made).unwrap()).unwrap()
    }

    #[test]
    fn an_srgb_profile_of_another_program_is_srgb() {
        let file = tabled_srgb();
        assert!(same_space(&file, &builtin("srgb").unwrap()));
        for other in ["srgblinear", "adobergb", "prophotorgb", "rec2020", "rec2020linear"] {
            assert!(!same_space(&file, &builtin(other).unwrap()), "{other}");
        }
    }

    /// A linear image keeps its data just above black: a conversion must not leave steps in it.
    #[test]
    fn the_faintest_stars_come_back_from_every_space() {
        let srgb = builtin("srgb").unwrap();
        let faint: Vec<f32> = (0..300).map(|i| 1e-9 * 1.07f32.powi(i % 100) * (1.0 + (i / 100) as f32)).collect();
        for name in ["srgblinear", "adobergb", "prophotorgb", "rec2020"] {
            let space = builtin(name).unwrap();
            let mut data = faint.clone();
            convert_exact(&mut data, 3, &srgb, &space, Intent::RelativeColorimetric).unwrap();
            convert_exact(&mut data, 3, &space, &srgb, Intent::RelativeColorimetric).unwrap();
            let far = data.iter().zip(&faint).map(|(a, b)| ((a - b) / b).abs()).fold(0.0f32, f32::max);
            assert!(far < 0.01, "{name}: {far}");
        }
    }

    #[test]
    fn a_conversion_keeps_the_faint_shades() {
        let n = 4000;
        let ramp: Vec<f32> = (0..n).map(|i| 0.0022 + 0.0003 * i as f32 / n as f32).collect();
        let shades = |source: &Profile| {
            let mut data = [ramp.clone(), ramp.clone(), ramp.clone()].concat();
            convert_rgb(&mut data, source, &builtin("adobergb").unwrap(), Intent::RelativeColorimetric).unwrap();
            let mut red: Vec<u32> = data[..n].iter().map(|v| v.to_bits()).collect();
            red.dedup();
            red.len()
        };
        let (table, exact) = (shades(&tabled_srgb()), shades(&precise(tabled_srgb())));
        assert!(exact > n / 2 && table < exact / 4, "{table} shades through the table, {exact} without");
    }

    #[test]
    fn the_built_in_names_follow_the_prefixes_of_the_reference() {
        assert!(builtin("srgblinear").is_some());
        assert!(builtin("srgb").is_some());
        assert!(builtin("SRGB").is_some());
        assert!(builtin("rec2020linear").is_some());
        assert!(builtin("rec2020").is_some());
        assert!(builtin("working").is_some());
        assert!(builtin("linear").is_some());
        // The first matching prefix wins, as `g_ascii_strncasecmp` does in the reference.
        assert!(builtin("srgblinear_extra").is_some());
        assert!(builtin("adobe").is_none());
        assert!(builtin("").is_none());
    }

    #[test]
    fn a_linear_profile_is_gamma_one() {
        let srgb = builtin("srgb").expect("sRGB");
        let linear = builtin("srgblinear").expect("linear sRGB");
        let mut data = [0.5f32; 3];
        convert_rgb(&mut data, &srgb, &linear, Intent::RelativeColorimetric).expect("the transform");
        // 0.5 in sRGB is 0.2140 in linear light.
        assert!((data[0] - 0.2140).abs() < 5e-4, "{data:?}");
        // And back again.
        convert_rgb(&mut data, &linear, &srgb, Intent::RelativeColorimetric).expect("the inverse");
        assert!((data[0] - 0.5).abs() < 1e-3, "{data:?}");
    }

    #[test]
    fn a_conversion_to_the_same_profile_changes_nothing() {
        let srgb = builtin("srgb").expect("sRGB");
        let srgb2 = builtin("srgb").expect("sRGB again");
        let mut data = [0.1f32, 0.9, 0.4];
        let before = data;
        convert_rgb(&mut data, &srgb, &srgb2, Intent::Perceptual).expect("the identity");
        for (a, b) in before.iter().zip(data.iter()) {
            assert!((a - b).abs() < 1e-6, "{before:?} {data:?}");
        }
    }

    #[test]
    fn the_bytes_of_a_profile_come_back_as_a_profile() {
        let srgb = builtin("srgb").expect("sRGB");
        let bytes = to_bytes(&srgb).expect("the profile bytes");
        assert!(bytes.len() > 100);
        assert_eq!(&bytes[36..40], b"acsp");
        assert!(from_bytes(&bytes).is_some());
        assert!(from_bytes(b"nothing").is_none());
    }

    #[test]
    fn the_grey_profiles_are_gamma_one_and_the_srgb_curve() {
        assert!(builtin_gray("graylinear").is_some());
        assert!(builtin_gray("graysrgb").is_some());
        assert!(builtin_gray("grayrec2020").is_some());
        assert!(builtin_gray("gray").is_none());
        // A monochrome image converts through the grey transform.
        let lin = builtin_gray("graylinear").expect("linear grey");
        let srgb = builtin_gray("graysrgb").expect("grey sRGB");
        let mut data = [0.5f32];
        convert(&mut data, 1, &srgb, &lin, Intent::RelativeColorimetric).expect("the transform");
        assert!(data[0] < 0.5 && data[0] > 0.0, "{data:?}");
        assert!(convert(&mut data, 2, &srgb, &lin, Intent::Perceptual).is_err());
    }

    #[test]
    fn the_four_intents_are_read() {
        assert_eq!(intent("perceptual"), Some(Intent::Perceptual));
        assert_eq!(intent("relative"), Some(Intent::RelativeColorimetric));
        assert_eq!(intent("saturation"), Some(Intent::Saturation));
        assert_eq!(intent("absolute"), Some(Intent::AbsoluteColorimetric));
        assert_eq!(intent("sideways"), None);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod same_space_tests {
    use super::*;

    #[test]
    fn equal_spaces_are_recognised_whatever_their_bytes() {
        let a = builtin("sRGB").unwrap();
        let b = from_bytes(&to_bytes(&builtin("sRGB").unwrap()).unwrap()).unwrap();
        assert!(same_space(&a, &b));
        assert!(!same_space(&a, &builtin("AdobeRGB").unwrap()));
        assert!(!same_space(&a, &builtin("sRGBLinear").unwrap()));
    }
}
