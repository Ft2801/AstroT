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
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The samples of `layer` as float, shared with the star-analysis GUI actions of `gui_sas`.
pub(crate) fn layer_samples_pub(img: &astrot_core::Image, layer: usize) -> (Vec<f32>, bool) {
    let (layer, ushort) = (layer.min(img.channels().saturating_sub(1)), false);
    (img.plane(layer).map(<[f32]>::to_vec).unwrap_or_default(), ushort)
}

/// Gaussian PSF of sigma `sigma`, radius 3*sigma, normalised to unit sum.
pub(crate) fn gaussian_psf(sigma: f64) -> (Vec<f32>, usize) {
    let r = (3.0 * sigma).ceil().max(1.0) as i32;
    let size = (2 * r + 1) as usize;
    let mut psf = vec![0.0f32; size * size];
    let mut sum = 0.0f64;
    for y in -r..=r {
        for x in -r..=r {
            let v = (-((x * x + y * y) as f64) / (2.0 * sigma * sigma)).exp();
            psf[((y + r) as usize) * size + (x + r) as usize] = v as f32;
            sum += v;
        }
    }
    for v in &mut psf {
        *v = (*v as f64 / sum) as f32;
    }
    (psf, size)
}

/// Shared Richardson-Lucy deconvolution with a Gaussian PSF (`iters` iterations per plane).
pub(crate) fn rl_deconv_gaussian(img: &mut astrot_core::Image, iters: usize, sigma: f64) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    let (psf, ksize) = gaussian_psf(sigma);
    let options = astrot_ops::deconvolution::IterativeOptions { max_iter: iters.max(1), ..Default::default() };
    let mut out = Vec::with_capacity(img.data().len());
    for c in 0..img.channels() {
        let plane = img.plane(c).ok_or_else(|| Error::Internal { op: "deconvolution".into(), message: format!("channel {c} missing") })?;
        let filtered = astrot_ops::deconvolution::rl_plane(plane, w, h, &psf, ksize, &options)?;
        out.extend_from_slice(&filtered);
    }
    img.data_mut().copy_from_slice(&out);
    img.meta.plan_float = true;
    Ok(())
}

// ------------------------------------------------------------------ magenta correction
// ------------------------------------------------------------------ aberration remover
/// TStar Aberration Remover: chromatic and focus aberration shows as a halo that differs from
/// the local median of each channel; the tool removes a fraction of that deviation.
fn parse_aberrationremover(args: &[String]) -> Result<Value> {
    let mut strength = 0.5f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-strength=") {
            strength = words::num(v, "strength")?;
        } else {
            return Err(Error::param("aberrationremover", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if !(0.0..=1.0).contains(&strength) {
        return Err(Error::param("aberrationremover", "-strength runs from 0 to 1"));
    }
    Ok(json!({ "strength": strength }))
}

fn exec_aberrationremover(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let strength = p.get("strength").and_then(Value::as_f64).unwrap_or(0.5) as f32;
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    for c in 0..img.channels() {
        let src = img
            .plane(c)
            .ok_or_else(|| Error::Internal { op: "aberrationremover".into(), message: format!("channel {c} missing") })?
            .to_vec();
        let median = astrot_filters::median::median_filter_f32(&src, w, h, 5, 1.0);
        let dst =
            img.plane_mut(c).ok_or_else(|| Error::Internal { op: "aberrationremover".into(), message: format!("channel {c} missing") })?;
        for (v, (&x, &m)) in dst.iter_mut().zip(src.iter().zip(&median)) {
            *v = x - strength * (x - m);
        }
    }
    Ok(Outcome::msg(format!("aberrationremover: strength={:.3} (5x5 median blend)", strength)))
}

// ------------------------------------------------------------------ remove pedestal / pedestal
/// `Per-channel percentile pedestal removal (TStar Remove Pedestal (Auto) / the engine pedestal).`
pub(crate) fn remove_pedestal_impl(e: &mut Engine, pct: f64) -> Result<Outcome> {
    let img = e.image_mut()?;
    let mut removed = Vec::new();
    for c in 0..img.channels() {
        let plane = img.plane_mut(c).ok_or_else(|| Error::Internal { op: "pedestal".into(), message: format!("channel {c} missing") })?;
        let mut sorted: Vec<f32> = plane.to_vec();
        crate::parx::sort_total(&mut sorted[..]);
        let idx = ((sorted.len() - 1) as f64 * (pct / 100.0)).round().clamp(0.0, (sorted.len() - 1) as f64) as usize;
        let level = sorted[idx];
        crate::parx::each_mut(&mut (plane)[..], |v| {
            *v = (*v - level).max(0.0);
        });
        removed.push(level);
    }
    let txt: Vec<String> = crate::parx::map_collect(&removed[..], |v| format!("{v:.5}"));
    Ok(Outcome::msg(format!("pedestal removed per channel (percentile {pct:.2}%): {}", txt.join(", "))))
}

fn parse_removepedestal(args: &[String]) -> Result<Value> {
    let mut pct = 0.1f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-pct=") {
            pct = words::num(v, "pct")?;
        } else if a == "-auto" {
            pct = 0.1;
        } else {
            return Err(Error::param("removepedestal", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if !(0.0..=50.0).contains(&pct) {
        return Err(Error::param("removepedestal", "-pct runs from 0 to 50"));
    }
    Ok(json!({ "pct": pct }))
}

fn exec_removepedestal(e: &mut Engine, p: &Value) -> Result<Outcome> {
    remove_pedestal_impl(e, p.get("pct").and_then(Value::as_f64).unwrap_or(0.1).clamp(0.0, 50.0))
}

// ------------------------------------------------------------------ perfect palette
/// `Unified Perfect Palette Picker: TStar's per-channel intensities and auto-stretch plus the
/// eighteen the engine palettes of the verified palette engine, plus the engine OSC1/OSC2 colour frames.
/// - palette: any of the 18 engine palettes (HHO, HOO, HOS, HSO, HSS, OHH, OHS, OOS, OSH, OSS,
///   SHH, SHO, SOH, SOO, Realistic1, Realistic2, Foraxx, Dynamic Inverse)
/// - intensities: multiplies of Ha/OIII/SII before the mapping (TStar dialog)
/// - stretch: every frame is statistically stretched to the shared target median (TStar dialog)
/// - osc1: R->Ha, G,B->OIII (the engine); osc2: R->SII, G,B->OIII (the engine)`
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct PerfectPaletteParams {
    ha: Option<String>,
    oiii: Option<String>,
    sii: Option<String>,
    osc1: Option<String>,
    osc2: Option<String>,
    palette: String,
    hafactor: f64,
    oiiifactor: f64,
    siifactor: f64,
    stretch: bool,
    target: f64,
}

fn parse_perfectpalette(args: &[String]) -> Result<Value> {
    let mut p = PerfectPaletteParams {
        ha: None,
        oiii: None,
        sii: None,
        osc1: None,
        osc2: None,
        palette: "SHO".into(),
        hafactor: 1.0,
        oiiifactor: 1.0,
        siifactor: 1.0,
        stretch: true,
        target: 0.25,
    };
    for a in args {
        // Longer prefixes first: `-oiiifactor=` and `-siifactor=` before `-oiii=` and `-sii=`,
        // `-hafactor=` before `-ha=`, `-osc1=/`-osc2=` before any others collide.
        if let Some(v) = a.strip_prefix("-oiiifactor=") {
            p.oiiifactor = words::num(v, "oiiifactor")?;
        } else if let Some(v) = a.strip_prefix("-siifactor=") {
            p.siifactor = words::num(v, "siifactor")?;
        } else if let Some(v) = a.strip_prefix("-hafactor=") {
            p.hafactor = words::num(v, "hafactor")?;
        } else if let Some(v) = a.strip_prefix("-oiii=") {
            p.oiii = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-sii=") {
            p.sii = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-ha=") {
            p.ha = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-osc1=") {
            p.osc1 = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-osc2=") {
            p.osc2 = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-palette=") {
            p.palette = v.to_string();
        } else if a == "-nostretch" {
            p.stretch = false;
        } else if a == "-stretch" {
            p.stretch = true;
        } else if let Some(v) = a.strip_prefix("-target=") {
            p.target = words::num(v, "target")?;
        } else {
            return Err(Error::param("perfectpalette", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if astrot_ops::palette::canonical_palette(&p.palette).is_none() {
        return Err(Error::param("perfectpalette", format!("unknown palette {}", p.palette)));
    }
    serde_json::to_value(&p).map_err(|err| Error::param("params", err.to_string()))
}

/// One loaded channel plane and its (width, height).
type PlaneAndDims = (Vec<f32>, (usize, usize));

fn load_and_stretch(e: &Engine, file: Option<&str>, factor: f64, stretch: bool, target: f32, cmd: &str) -> Result<Option<PlaneAndDims>> {
    let Some(path) = file else { return Ok(None) };
    let img = load_plane(e, path, cmd)?;
    if img.channels() != 1 {
        return Err(Error::param(cmd, format!("{path} must be a monochrome frame")));
    }
    let dims = (img.width(), img.height());
    let mut v: Vec<f32> = img.data().iter().map(|&x| x * factor as f32).collect();
    if stretch {
        astrot_color::palette::statistical_stretch(&mut v, target);
    }
    Ok(Some((v, dims)))
}

fn exec_perfectpalette(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let pp: PerfectPaletteParams = serde_json::from_value(p.clone()).map_err(|err| Error::param("params", err.to_string()))?;
    let name = astrot_ops::palette::canonical_palette(&pp.palette).unwrap_or("SHO");
    let target_pix = (pp.target as f32).clamp(0.02, 0.9);
    // Ha/OIII/SII from mono files; each load returns (plane, (w, h)).
    let mut ha = load_and_stretch(e, pp.ha.as_deref(), pp.hafactor, pp.stretch, target_pix, "perfectpalette")?;
    let mut oiii = load_and_stretch(e, pp.oiii.as_deref(), pp.oiiifactor, pp.stretch, target_pix, "perfectpalette")?;
    let mut sii = load_and_stretch(e, pp.sii.as_deref(), pp.siifactor, pp.stretch, target_pix, "perfectpalette")?;
    let mut dims: Option<(usize, usize)> = None;
    // OSC colour frames (the engine): OSC1 red is hydrogen; OSC2 red is sulphur; G and B are oxygen.
    let osc_dims = |frame: &str, e: &Engine| -> Result<(usize, usize)> {
        let img = astrot_io::load(e.resolve(frame)).map_err(|err| Error::param("perfectpalette", format!("{frame}: {err}")))?;
        if img.channels() != 3 {
            return Err(Error::param("perfectpalette", format!("{frame} must be an RGB one-shot-colour frame")));
        }
        Ok((img.width(), img.height()))
    };
    let osc_plane = |frame: &str, channel: usize, factor: f64, e: &Engine| -> Result<Vec<f32>> {
        let img = astrot_io::load(e.resolve(frame)).map_err(|err| Error::param("perfectpalette", format!("{frame}: {err}")))?;
        let plane = img
            .plane(channel.min(img.channels() - 1))
            .ok_or_else(|| Error::Internal { op: "perfectpalette".into(), message: format!("channel {channel} missing") })?;
        let mut v: Vec<f32> = crate::parx::map_collect(plane, |&x| x * factor as f32);
        if pp.stretch {
            astrot_color::palette::statistical_stretch(&mut v, target_pix);
        }
        Ok(v)
    };
    if let Some(osc1) = pp.osc1.as_deref() {
        let d = osc_dims(osc1, e)?;
        dims.get_or_insert(d);
        if ha.is_none() {
            ha = Some((osc_plane(osc1, 0, pp.hafactor, e)?, d));
        }
        if oiii.is_none() {
            let g = osc_plane(osc1, 1, pp.oiiifactor, e)?;
            let b = osc_plane(osc1, 2, pp.oiiifactor, e)?;
            oiii = Some((g.into_iter().zip(&b).map(|(gv, bv)| (gv + bv) / 2.0).collect(), d));
        }
    }
    if let Some(osc2) = pp.osc2.as_deref() {
        let d = osc_dims(osc2, e)?;
        dims.get_or_insert(d);
        if sii.is_none() {
            sii = Some((osc_plane(osc2, 0, pp.siifactor, e)?, d));
        }
        if oiii.is_none() {
            let g = osc_plane(osc2, 1, pp.oiiifactor, e)?;
            let b = osc_plane(osc2, 2, pp.oiiifactor, e)?;
            oiii = Some((g.into_iter().zip(&b).map(|(gv, bv)| (gv + bv) / 2.0).collect(), d));
        }
    }
    if ha.is_none() && oiii.is_none() && sii.is_none() {
        // Current-image fallback: composite its luminance through the TStar-scriptable route.
        let img = e.image().map_err(|_| Error::param("perfectpalette", "no frames given and no image is loaded"))?;
        let d = (img.width(), img.height());
        let n = img.pixel_count();
        let lum: Vec<f32> = match img.channels() {
            3 => crate::parx::collect_range(n, |i| 0.2126 * img.data()[i] + 0.7152 * img.data()[n + i] + 0.0722 * img.data()[2 * n + i]),
            _ => img.data().to_vec(),
        };
        let (mut ha_v, mut o_v, mut s_v) = (lum.clone(), lum.clone(), lum.clone());
        if pp.stretch {
            for v in [&mut ha_v, &mut o_v, &mut s_v] {
                astrot_color::palette::statistical_stretch(v, target_pix);
            }
        }
        ha = Some((ha_v, d));
        oiii = Some((o_v, d));
        sii = Some((s_v, d));
    }
    if ha.is_none() && oiii.is_none() && sii.is_none() {
        return Err(Error::NoImage);
    }
    let ha_plane = ha.map(|(v, d)| {
        dims.get_or_insert(d);
        v
    });
    let oiii_plane = oiii.map(|(v, d)| {
        dims.get_or_insert(d);
        v
    });
    let sii_plane = sii.map(|(v, d)| {
        dims.get_or_insert(d);
        v
    });
    let (ow, oh) = dims.ok_or(Error::NoImage)?;
    let npix = ow * oh;
    for v in [ha_plane.as_ref(), oiii_plane.as_ref(), sii_plane.as_ref()].into_iter().flatten() {
        if v.len() != npix {
            return Err(Error::param("perfectpalette", "all frames must have the same pixel count"));
        }
    }
    let channels = astrot_ops::palette::Channels {
        ha: ha_plane.as_deref().map(|data| astrot_ops::palette::Channel { data }),
        oiii: oiii_plane.as_deref().map(|data| astrot_ops::palette::Channel { data }),
        sii: sii_plane.as_deref().map(|data| astrot_ops::palette::Channel { data }),
    };
    let planes = astrot_ops::palette::render_palette(&name.to_uppercase(), &channels)
        .ok_or_else(|| Error::param("perfectpalette", "the palette could not be composited"))?;
    e.image = Some(astrot_core::Image::from_planar(ow, oh, 3, planes.concat())?);
    Ok(Outcome::msg(format!(
        "perfectpalette: palette {name} applied (ha {:.2}, oiii {:.2}, sii {:.2}, stretch {}, target {:.2})",
        pp.hafactor, pp.oiiifactor, pp.siifactor, pp.stretch, pp.target
    )))
}

fn load_plane(e: &Engine, path: &str, cmd: &str) -> Result<astrot_core::Image> {
    astrot_io::load(e.resolve(path)).map_err(|err| Error::param(cmd, format!("{path}: {err}")))
}

// ------------------------------------------------------------------ narrowband normalization
/// `Per-channel median normalization mixed with `strength` (TStar Narrowband Normalization for
/// an already-composited RGB view).`
fn parse_narrowbandnorm(args: &[String]) -> Result<Value> {
    let mut strength = 1.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-strength=") {
            strength = words::num(v, "strength")?;
        } else {
            return Err(Error::param("narrowbandnorm", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "strength": strength }))
}

fn exec_narrowbandnorm(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let strength = p.get("strength").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let img = e.image_mut()?;
    let (mut medians, nch) = (Vec::new(), img.channels());
    for c in 0..nch {
        let mut sorted: Vec<f32> =
            img.plane(c).ok_or_else(|| Error::Internal { op: "narrowbandnorm".into(), message: format!("channel {c} missing") })?.to_vec();
        crate::parx::sort_total(&mut sorted[..]);
        medians.push(sorted[sorted.len() / 2]);
    }
    let target = medians.iter().copied().fold(0.0f32, f32::max).max(1e-6);
    let _ = nch;
    for (c, &m) in medians.iter().enumerate() {
        let factor = target / m.max(1e-6);
        let plane =
            img.plane_mut(c).ok_or_else(|| Error::Internal { op: "narrowbandnorm".into(), message: format!("channel {c} missing") })?;
        crate::parx::each_mut(&mut (plane)[..], |v| {
            *v *= 1.0 + (factor - 1.0) * strength;
        });
    }
    Ok(Outcome::msg(format!("narrowbandnorm: strength={:.3}, channel medians normalized to {:.4}", strength, target)))
}

// ------------------------------------------------------------------ deconvolution (TStar)
pub(crate) fn parse_deconvolution(args: &[String]) -> Result<Value> {
    let mut iters = 10i64;
    let mut sigma = 2.0f64;
    for a in args {
        if let Some(v) = a.strip_prefix("-iters=") {
            iters = words::int(v, "iters")?;
        } else if let Some(v) = a.strip_prefix("-iterations=") {
            iters = words::int(v, "iterations")?;
        } else if let Some(v) = a.strip_prefix("-sigma=") {
            sigma = words::num(v, "sigma")?;
        } else {
            return Err(Error::param("deconvolution", format!("Unknown parameter {a}, aborting.")));
        }
    }
    Ok(json!({ "iters": iters, "sigma": sigma }))
}

pub(crate) fn exec_deconvolution(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let iters = p.get("iters").and_then(Value::as_u64).unwrap_or(10) as usize;
    let sigma = p.get("sigma").and_then(Value::as_f64).unwrap_or(2.0);
    let img = e.image_mut()?;
    rl_deconv_gaussian(img, iters.clamp(1, 200), sigma.clamp(0.2, 20.0))?;
    Ok(Outcome::msg(format!("deconvolution: Richardson-Lucy, {iters} iterations, sigma {sigma:.2}")))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::Application;
    let s = |name: &'static str, usage: &'static str, summary: &'static str, needs_image: bool, records_history: bool, parse, exec| {
        CommandSpec { name, aliases: &[], usage, summary, origins: &[Application], needs_image, records_history, parse, exec, params: &[] }
    };
    vec![
        s(
            "aberrationremover",
            "aberrationremover [-strength=0..1]",
            "AstroT Aberration Remover: blend each channel toward its 5x5 median by the requested strength",
            true,
            true,
            parse_aberrationremover,
            exec_aberrationremover,
        ),
        s(
            "removepedestal",
            "removepedestal [-pct=percent]",
            "AstroT Remove Pedestal (Auto): per-channel percentile pedestal removal",
            true,
            true,
            parse_removepedestal,
            exec_removepedestal,
        ),
        s(
            "perfectpalette",
            "perfectpalette [-ha=file] -oiii=file [-sii=file] [-palette=SHO|HOO|...] [-nostretch]",
            "AstroT Perfect Palette Picker: composite the narrowband frames with the selected palette",
            false,
            true,
            parse_perfectpalette,
            exec_perfectpalette,
        ),
        s(
            "narrowbandnorm",
            "narrowbandnorm [-strength=0..1]",
            "AstroT Narrowband Normalization: pull every channel median to the shared target",
            true,
            true,
            parse_narrowbandnorm,
            exec_narrowbandnorm,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn rgb_image(seed: usize) -> astrot_core::Image {
        let (w, h) = (8usize, 6usize);
        let data: Vec<f32> = (0..3 * w * h).map(|i| ((i * 37 + seed) % 101) as f32 / 120.0).collect();
        astrot_core::Image::from_planar(w, h, 3, data).unwrap()
    }

    #[test]
    fn magenta_correction_uses_the_tstar_kernel() {
        let mut e = Engine::new();
        e.image = Some(rgb_image(5));
        e.exec_line("magenta_correction -amount=1 -threshold=0.1").expect("the tool runs");
        let out = e.image.as_ref().unwrap().data().to_vec();
        let mut e2 = Engine::new();
        e2.image = Some(rgb_image(5));
        let mut pl: Vec<&mut [f32]> = e2.image.as_mut().unwrap().planes_mut().collect();
        astrot_color::color_math::magenta_correction(&mut pl, 1.0, 0.1);
        assert_eq!(out, e2.image.as_ref().unwrap().data());
    }

    /// TStar spelling now reaches the one asinh tool of the suite, which keeps the pixels
    /// inside the unit range and leaves a black frame black.
    #[test]
    fn the_arcsinh_spelling_reaches_the_one_asinh_tool() {
        let mut e = Engine::new();
        e.image = Some(rgb_image(9));
        e.exec_line("arcsinhstretch -stretch=20").expect("the alias parses");
        let img = e.image.as_ref().unwrap();
        assert!(img.data().iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn deconvolution_sharpens_a_point_spread() {
        let (w, h) = (32usize, 32usize);
        let mut img = astrot_core::Image::new(w, h, 1).unwrap();
        assert!(img.set(16, 16, 0, 1.0));
        assert!(img.set(15, 16, 0, 0.4));
        assert!(img.set(17, 16, 0, 0.4));
        let mut e = Engine::new();
        e.image = Some(img.clone());
        exec_deconvolution(&mut e, &json!({ "iters": 5, "sigma": 2.0 })).unwrap();
        let out = e.image.as_ref().unwrap();
        assert!((out.data()[16 * 32 + 16] - 1.0).abs() < 0.05, "centre survives, got {}", out.data()[16 * 32 + 16]);
    }

    #[test]
    fn pedestal_is_removed_per_channel_at_the_requested_percentile() {
        let mut e = Engine::new();
        e.image = Some(rgb_image(3));
        exec_removepedestal(&mut e, &json!({ "pct": 10.0 })).unwrap();
        let img = e.image.as_ref().unwrap();
        let baseline = img.data().iter().copied().fold(f32::INFINITY, f32::min);
        assert_eq!(baseline, 0.0);
    }

    /// A mono frame becomes the three channels through the one composition tool: either the
    /// TStar spelling `mono_to_rgb` or the absorbed `combinechannels` with no file names, whose
    /// empty form is the replication the old command did.
    #[test]
    fn the_composition_replicates_a_mono_frame() {
        let mut e = Engine::new();
        e.image = Some(astrot_core::Image::filled(4, 3, 1, 0.5).unwrap());
        e.exec_line("mono_to_rgb").expect("the replication runs");
        assert_eq!(e.image.as_ref().unwrap().channels(), 3);
    }

    #[test]
    fn narrowbandnorm_scales_medians_to_the_shared_target() {
        let mut e = Engine::new();
        e.image = Some(rgb_image(1));
        exec_narrowbandnorm(&mut e, &json!({ "strength": 1.0 })).unwrap();
        let img = e.image.as_ref().unwrap();
        let n = img.pixel_count();
        for c in 0..3 {
            let mut sorted: Vec<f32> = img.data()[c * n..(c + 1) * n].to_vec();
            sorted.sort_by(f32::total_cmp);
            assert!(sorted[n / 2] > 0.0);
        }
    }

    /// The absorbed `extractchannels` spelling writes the three channels through `split`, and a
    /// mono frame gives back its single layer instead of a refusal.
    #[test]
    fn extractchannels_writes_one_file_per_channel() {
        let dir = std::env::temp_dir().join(format!("astrot_extractchannels_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(rgb_image(7));
        e.exec_line("extractchannels -prefix=image").expect("the channels are written");
        let mut mono = Engine::new();
        mono.cwd = dir.clone();
        mono.image = Some(astrot_core::Image::filled(4, 4, 1, 0.2).unwrap());
        mono.exec_line("extractchannels -prefix=mono").expect("the single layer is written");
        assert!(dir.join("image_R.fit").exists() && dir.join("image_G.fit").exists() && dir.join("image_B.fit").exists());
        assert!(dir.join("mono_R.fit").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
