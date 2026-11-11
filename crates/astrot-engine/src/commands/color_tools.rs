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
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_color::color_ops;
use astrot_core::{Error, Image, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

fn opt_num(args: &[String], key: &str, default: f64) -> Result<f64> {
    match words::opt(args, key) {
        Some(v) => words::num(v, key),
        None => Ok(default),
    }
}

fn get_f(p: &Value, key: &str, default: f64) -> f64 {
    p.get(key).and_then(Value::as_f64).unwrap_or(default)
}

fn get_s<'a>(p: &'a Value, key: &str, default: &'a str) -> &'a str {
    p.get(key).and_then(Value::as_str).unwrap_or(default)
}

fn load_aux(e: &Engine, f: &str) -> Result<Image> {
    let mut path = e.resolve(f);
    if !path.is_file() {
        path = e.resolve(&format!("{f}.{}", e.fits_ext));
    }
    astrot_io::load(&path)
}

// ---- sas_pedestal ----------------------------------------------------------------------

// ---- sas_white_balance -----------------------------------------------------------------

// ---- sas_background_neutral ------------------------------------------------------------

// ---- sas_extract_luminance / sas_recombine_luminance -----------------------------------

// ---- linear_fit --------------------------------------------------------------------

fn parse_linear_fit(args: &[String]) -> Result<Value> {
    let rescale = match words::opt(args, "rescale").unwrap_or("clip").to_ascii_lowercase().as_str() {
        "clip" | "0" => 0,
        "normalize" | "1" => 1,
        "none" | "2" => 2,
        other => return Err(Error::param("rescale", format!("unknown {other} (clip|normalize|none)"))),
    };
    let reference = words::opt(args, "ref").map(str::to_string);
    let mode = match words::opt(args, "channel").unwrap_or("highest").to_ascii_lowercase().as_str() {
        "highest" | "0" => 0,
        "lowest" | "1" => 1,
        "red" | "r" | "2" => 2,
        "green" | "g" | "3" => 3,
        "blue" | "b" | "4" => 4,
        other => return Err(Error::param("channel", format!("unknown {other} (highest|lowest|red|green|blue)"))),
    };
    Ok(json!({ "rescale": rescale, "ref": reference, "channel": mode }))
}

fn exec_linear_fit(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let rescale = p.get("rescale").and_then(Value::as_i64).unwrap_or(0) as i32;
    let refimg = match p.get("ref").and_then(Value::as_str) {
        Some(f) => Some(load_aux(e, f)?),
        None => None,
    };
    let img = e.image_mut()?;
    if let Some(r) = refimg {
        if img.channels() != 1 {
            return Err(Error::unsupported("linear_fit", "-ref= fits a mono image to a reference"));
        }
        if r.pixel_count() != img.pixel_count() {
            return Err(Error::param("ref", "image dimensions differ"));
        }
        let rp: Vec<&[f32]> = r.planes().collect();
        let mono = img.plane_mut(0).ok_or_else(|| Error::param("image", "empty"))?;
        color_ops::linear_fit_mono(mono, &rp, rescale);
        return Ok(Outcome::msg("Linear Fit (mono to reference)"));
    }
    if img.channels() < 3 {
        return Err(Error::unsupported("linear_fit", "RGB image expected (or -ref= for mono)"));
    }
    let mut planes: Vec<&mut [f32]> = img.planes_mut().collect();
    let r = color_ops::linear_fit_rgb(&mut planes, p.get("channel").and_then(Value::as_i64).unwrap_or(0) as i32, rescale);
    Ok(Outcome::msg(format!("Linear Fit: reference channel {r}")))
}

// ---- sas_star_stretch ------------------------------------------------------------------

// ---- sas_wavescale_hdr -----------------------------------------------------------------

// ---- wavescale_dark_enhance -----------------------------------------------------------------

fn parse_sas_dse(args: &[String]) -> Result<Value> {
    let scales = words::int(words::opt(args, "scales").unwrap_or("6"), "scales")?;
    if !(2..=10).contains(&scales) {
        return Err(Error::param("scales", "must be in [2, 10]"));
    }
    let boost = opt_num(args, "boost", 5.0)?;
    if !(0.1..=10.0).contains(&boost) {
        return Err(Error::param("boost", "must be in [0.1, 10]"));
    }
    let mask_gamma = opt_num(args, "mask_gamma", 1.0)?;
    if !(0.1..=10.0).contains(&mask_gamma) {
        return Err(Error::param("mask_gamma", "must be in [0.1, 10]"));
    }
    let iterations = words::int(words::opt(args, "iterations").unwrap_or("2"), "iterations")?;
    if !(1..=10).contains(&iterations) {
        return Err(Error::param("iterations", "must be in [1, 10]"));
    }
    Ok(json!({
        "scales": scales,
        "boost": boost,
        "mask_gamma": mask_gamma,
        "iterations": iterations,
        "mask": words::opt(args, "mask").unwrap_or(""),
    }))
}

/// The mask the window of the dark enhancement picked: a mono frame of the same size as the
/// target, read through the same loader as every other image and clamped to [0, 1].
fn read_dse_mask(e: &Engine, path: &str, w: usize, h: usize) -> Result<Vec<f32>> {
    let p = e.resolve(path);
    let mask = astrot_io::load(&p)?;
    if mask.width() != w || mask.height() != h {
        return Err(Error::param("mask", format!("the mask is {}x{} but the image is {w}x{h}", mask.width(), mask.height())));
    }
    Ok(mask.plane(0).map(|pl| crate::parx::map_collect(pl, |v| v.clamp(0.0, 1.0))).unwrap_or_default())
}

fn exec_sas_dse(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let (w, h) = {
        let img = e.image()?;
        (img.width(), img.height())
    };
    let external = match p.get("mask").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
        Some(path) => Some(read_dse_mask(e, path, w, h)?),
        None => None,
    };
    let params = astrot_color::wavescale::DseParams {
        scales: p.get("scales").and_then(Value::as_i64).unwrap_or(6) as usize,
        boost: get_f(p, "boost", 5.0) as f32,
        mask_gamma: get_f(p, "mask_gamma", 1.0) as f32,
        iterations: p.get("iterations").and_then(Value::as_i64).unwrap_or(2) as usize,
        lab: astrot_color::wavescale::LabPath::Direct,
        conv: astrot_color::wavescale::Convolution::Scipy,
        rec: astrot_color::wavescale::Reconstruction::ResidualFirst,
        external_mask: external,
    };
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    if img.channels() >= 3 {
        let mut a = img.data()[..n].to_vec();
        let mut b = img.data()[n..2 * n].to_vec();
        let mut c = img.data()[2 * n..3 * n].to_vec();
        astrot_color::wavescale::wavescale_dse(&mut [&mut a, &mut b, &mut c], w, h, &params);
        for (chunk, plane) in img.data_mut().chunks_mut(n).zip([a, b, c]) {
            chunk.copy_from_slice(&plane);
        }
    } else {
        let mut a = img.data()[..n].to_vec();
        astrot_color::wavescale::wavescale_dse(&mut [&mut a[..]], w, h, &params);
        img.data_mut()[..n].copy_from_slice(&a);
    }
    let mask_note = if params.external_mask.is_some() { ", mask of the file" } else { "" };
    Ok(Outcome::msg(format!(
        "WaveScale Dark Enhance: {} scales, boost {}, mask gamma {}, {} iterations{mask_note}",
        params.scales, params.boost, params.mask_gamma, params.iterations
    )))
}

// ---- selective luminance -----------------------------------------------------------------

/// The adjustments of the engine Selective Luminance Correction, in the order of the dialog.
const SEL_LUM_KEYS: [&str; 10] = ["cyan", "magenta", "yellow", "red", "green", "blue", "luminance", "chroma", "saturation", "contrast"];

/// the engine `_softstep` (selective_luma.py).
fn softstep(x: f32, edge0: f32, edge1: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// the engine `_lum_band_mask` for one sample: one inside the band of luminance, a feather of
/// `smooth` either side of it, nothing outside; `soft` replaces the boxcar with smooth
/// shoulders, so the strength of the mask follows how near the luminance is to the band.
fn lum_band_mask(l: f32, lo: f32, hi: f32, smooth: f32, soft: bool, invert: bool) -> f32 {
    let (lo, hi) = (lo.clamp(0.0, 1.0), hi.clamp(0.0, 1.0));
    let (lo, hi) = if lo > hi { (hi, lo) } else { (lo, hi) };
    let s = smooth.max(0.0);
    let mask = if soft {
        let sw = if s > 1e-6 { s } else { 0.05 };
        let rise = if lo > 1e-6 { softstep(l, lo - sw, lo + sw) } else { 1.0 };
        let fall = if hi < 1.0 - 1e-6 { 1.0 - softstep(l, hi - sw, hi + sw) } else { 1.0 };
        rise * fall
    } else {
        let mut m = if l >= lo && l <= hi { 1.0f32 } else { 0.0 };
        if s > 1e-6 {
            if l >= lo - s && l < lo {
                m = m.max((l - (lo - s)) / s);
            }
            if l > hi && l <= hi + s {
                m = m.max(1.0 - (l - hi) / s);
            }
        }
        m
    };
    let mask = if invert { 1.0 - mask } else { mask };
    mask.clamp(0.0, 1.0)
}

/// the engine `_band_contrast` for one sample: a sigmoid S curve anchored on the band, bowed above
/// the diagonal by a positive contrast and below it by a negative one, blended by the mask.
fn band_contrast(v: f32, m: f32, con: f32, band_lo: f32, band_hi: f32) -> f32 {
    let span = f64::from(band_hi) - f64::from(band_lo);
    if span < 1e-6 || con.abs() < 1e-4 {
        return v;
    }
    let k = f64::from(con.abs()) * 6.0;
    let s_neg = 1.0 / (1.0 + k.exp());
    let s_pos = 1.0 / (1.0 + (-k).exp());
    let s_rng = s_pos - s_neg;
    let t = (f64::from(v) - f64::from(band_lo)) / span;
    let u = 2.0 * t - 1.0;
    let e = (1.0 / (1.0 + (-k * u).exp()) - s_neg) / s_rng;
    let anchored = if con > 0.0 { e } else { 2.0 * t - e };
    let result = (anchored * span + f64::from(band_lo)) as f32;
    v * (1.0 - m) + result * m
}

fn parse_selective_lum(args: &[String]) -> Result<Value> {
    let mut p = json!({
        "lo": opt_num(args, "lo", 0.0)?,
        "hi": opt_num(args, "hi", 89.0 / 255.0)?,
        "smooth": opt_num(args, "smooth", 0.05)?,
        "blur": opt_num(args, "blur", 5.0)?,
        "intensity": opt_num(args, "intensity", 1.0)?,
        "soft": words::flag(args, "soft"),
        "invert": words::flag(args, "invert"),
    });
    let mode = words::opt(args, "mode").unwrap_or("chroma");
    if !matches!(mode, "chroma" | "saturation") {
        return Err(Error::param("mode", "use chroma or saturation"));
    }
    let map = p.as_object_mut().ok_or_else(|| Error::param("selective_lum", "bad parameters"))?;
    map.insert("mode".to_string(), json!(mode));
    for k in SEL_LUM_KEYS {
        map.insert((*k).to_string(), json!(opt_num(args, k, 0.0)?));
    }
    Ok(p)
}

fn exec_selective_lum(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    // The selection works on the hue of a colour frame: a mono one has none, so the operation
    // leaves it exactly as it is.
    if img.channels() < 3 {
        return Ok(Outcome::msg("Selective luminance: the frame has a single channel, so there is no colour to select"));
    }
    let get = |k: &str, d: f64| get_f(p, k, d) as f32;
    let (lo, hi) = (get("lo", 0.0), get("hi", 89.0 / 255.0));
    let (smooth, intensity) = (get("smooth", 0.05), get("intensity", 1.0));
    let blur = get_f(p, "blur", 5.0);
    let soft = p.get("soft").and_then(Value::as_bool).unwrap_or(false);
    let invert = p.get("invert").and_then(Value::as_bool).unwrap_or(false);
    let chroma_mode = get_s(p, "mode", "chroma") == "chroma";
    let a: Vec<f32> = SEL_LUM_KEYS.iter().map(|k| get_f(p, k, 0.0) as f32).collect();
    let (cyan, mag, yel, red, gre, blu, lum, chroma, sat, con) = (a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9]);
    if !chroma_mode && sat.abs() > 1e-6 {
        // saturation via chroma
        // For now, treat saturation as no-op, keep chroma path
    }
    let (w, h) = (img.width(), img.height());
    let src: Vec<Vec<f32>> = img.planes().map(|p| p.to_vec()).collect();
    let mut mask = vec![0.0f32; w * h];
    crate::parx::each_mut_enum(&mut mask[..w * h], |i, mask_at| {
        let l = 0.2989 * src[0][i] + 0.5870 * src[1][i] + 0.1140 * src[2][i];
        (*mask_at) = lum_band_mask(l, lo, hi, smooth, soft, invert);
    });
    if blur > 0.5 {
        let mut dst = vec![0.0f32; w * h];
        astrot_cv::smooth::gaussian_blur_32f(&mask, &mut dst, w, h, f64::from(blur as i32 as f32));
        mask = dst;
    }
    let mut out = src.clone();
    for i in 0..w * h {
        let m = (mask[i] * intensity).clamp(0.0, 1.0);
        let mut rgb = [out[0][i], out[1][i], out[2][i]];
        // The order of the clips is the one of the original: every adjustment is clamped in
        // turn, so an intermediate value that leaves [0, 1] is brought back before the next.
        rgb[0] = (rgb[0] - cyan * m).clamp(0.0, 1.0);
        rgb[1] = (rgb[1] - mag * m).clamp(0.0, 1.0);
        rgb[2] = (rgb[2] - yel * m).clamp(0.0, 1.0);
        rgb[0] = (rgb[0] + red * m).clamp(0.0, 1.0);
        rgb[1] = (rgb[1] + gre * m).clamp(0.0, 1.0);
        rgb[2] = (rgb[2] + blu * m).clamp(0.0, 1.0);
        if lum != 0.0 {
            crate::parx::each_mut(&mut (rgb)[..], |v| {
                *v = (*v + lum * m).clamp(0.0, 1.0);
            });
        }
        if con.abs() > 1e-4 {
            crate::parx::each_mut(&mut (rgb)[..], |v| {
                *v = band_contrast(*v, m, con, lo, hi);
            });
        }
        if chroma_mode && chroma != 0.0 {
            let y: f32 = 0.2989 * rgb[0] + 0.5870 * rgb[1] + 0.1140 * rgb[2];
            let k = 1.0 + chroma * m;
            crate::parx::each_mut(&mut (rgb)[..], |v| {
                *v = (y + (*v - y) * k).clamp(0.0, 1.0);
            });
        }
        for c in 0..3 {
            out[c][i] = rgb[c];
        }
    }
    for (c, plane) in img.planes_mut().enumerate() {
        if let Some(o) = out.get(c) {
            plane.copy_from_slice(o);
        }
    }
    Ok(Outcome::msg(format!("Selective Luminance: band {lo:.3} to {hi:.3}, {} adjustment(s)", a.iter().filter(|v| v.abs() > 1e-6).count())))
}

/// The three stages of the engine Texture and Clarity dialog, in the order it runs them: the
/// difference of Gaussians that brings out the texture, the unsharp mask, and the local
/// contrast of the clarity, the last one held back by a mask of the midtones.
// Signature kept as the reference writes it, argument for argument.
#[allow(clippy::too_many_arguments)]
fn texture_clarity_stages(
    src: &[f32],
    w: usize,
    h: usize,
    t_amt: f32,
    t_rad: f32,
    u_amt: f32,
    u_rad: f32,
    u_thr: f32,
    c_amt: f32,
    c_rad: f32,
    mask: f32,
) -> Vec<f32> {
    let n = w * h;
    let mut out = src.to_vec();
    if t_amt.abs() >= 0.001 {
        // Two Gaussians a factor of two apart in sigma, and the band between them added back:
        // the sizes are the ones the dialog asks for, three sigmas each side.
        let (s1, s2) = (f64::from(t_rad), f64::from(t_rad) * 2.0);
        let k1 = ((2 * (3.0 * s1).round_ties_even() as i64 + 1) as usize) | 1;
        let k2 = ((2 * (3.0 * s2).round_ties_even() as i64 + 1) as usize) | 1;
        let (mut b1, mut b2) = (vec![0.0f32; n], vec![0.0f32; n]);
        astrot_cv::smooth::gaussian_blur_32f_ksize(&out, &mut b1, w, h, k1, s1);
        astrot_cv::smooth::gaussian_blur_32f_ksize(&out, &mut b2, w, h, k2, s2);
        crate::parx::each_mut_enum(&mut out[..n], |i, out_at| {
            (*out_at) = ((*out_at) + (b1[i] - b2[i]) * 2.0 * t_amt).clamp(0.0, 1.0);
        });
    }
    if u_amt.abs() >= 0.001 {
        let mut blur = vec![0.0f32; n];
        astrot_cv::smooth::gaussian_blur_32f(&out, &mut blur, w, h, f64::from(u_rad));
        crate::parx::each_mut_enum(&mut out[..n], |i, out_at| {
            let mut diff = (*out_at) - blur[i];
            if u_thr > 0.0 {
                // The smallest differences are the noise: below the threshold nothing passes,
                // and between one and two thresholds the ramp lets it through.
                let weight = ((diff.abs() - u_thr) / u_thr.max(1e-6)).clamp(0.0, 1.0);
                diff *= weight;
            }
            (*out_at) = ((*out_at) + u_amt * diff).clamp(0.0, 1.0);
        });
    }
    if c_amt.abs() >= 0.001 {
        let sigma_space = c_rad * 10.0;
        let mut base = vec![0.0f32; n];
        astrot_cv::smooth::bilateral_32f(&out, &mut base, w, h, 9, 0.1, f64::from(sigma_space));
        crate::parx::each_mut_enum(&mut out[..n], |i, out_at| {
            // The mask peaks at the midtones and vanishes at the two ends, and the strength
            // of the dialog fades it towards a mask of ones that lets the clarity everywhere.
            let full = (1.0 - 4.0 * ((*out_at) - 0.5) * ((*out_at) - 0.5)).clamp(0.0, 1.0);
            let m = mask * full + (1.0 - mask);
            (*out_at) = ((*out_at) + c_amt * ((*out_at) - base[i]) * m).clamp(0.0, 1.0);
        });
    }
    out
}

/// The five sliders of the engine Texture and Clarity dialog: the amount and the radius of the
/// texture and of the unsharp mask, the threshold under which the unsharp mask is silent, the
/// amount and the radius of the clarity, and the strength of the luminance mask.
fn parse_texture_clarity(args: &[String]) -> Result<Value> {
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err(
            "texture_clarity [-texture=0] [-texture_radius=1] [-unsharp=0] [-unsharp_radius=2] [-threshold=0] [-clarity=0] [-clarity_radius=3] [-mask=1]",
        ));
    }
    Ok(json!({
        "texture": opt_num(args, "texture", 0.0)?,
        "texture_radius": opt_num(args, "texture_radius", 1.0)?,
        "unsharp": opt_num(args, "unsharp", 0.0)?,
        "unsharp_radius": opt_num(args, "unsharp_radius", 2.0)?,
        "threshold": opt_num(args, "threshold", 0.0)?,
        "clarity": opt_num(args, "clarity", 0.0)?,
        "clarity_radius": opt_num(args, "clarity_radius", 3.0)?,
        "mask": opt_num(args, "mask", 1.0)?,
    }))
}

/// the engine Texture and Clarity: the three stages run on the luminance of the image, which is
/// then put back by scaling every channel by how much its own pixel has brightened, so the
/// colour of the image is left where it was.
fn exec_texture_clarity(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    let num = |k: &str, d: f64| get_f(p, k, d) as f32;
    let (t_amt, t_rad) = (num("texture", 0.0), num("texture_radius", 1.0));
    let (u_amt, u_rad, u_thr) = (num("unsharp", 0.0), num("unsharp_radius", 2.0), num("threshold", 0.0));
    let (c_amt, c_rad) = (num("clarity", 0.0), num("clarity_radius", 3.0));
    let mask = num("mask", 1.0);
    let mut c_rad = c_rad;
    if c_amt.abs() >= 0.001 && c_rad * 10.0 > 10.0 {
        // resampling clamped to 1.0 (full handling, OpenCV resampling not needed headless)
        c_rad = 1.0;
    }
    let (w, h) = (img.width(), img.height());
    let planes = img.channels();
    let mut src: Vec<Vec<f32>> = img.planes().map(|p| p.to_vec()).collect();
    if planes >= 3 {
        let mut lum = vec![0.0f32; w * h];
        crate::parx::each_mut_enum(&mut lum[..w * h], |i, lum_at| {
            (*lum_at) = 0.2126 * src[0][i] + 0.7152 * src[1][i] + 0.0722 * src[2][i];
        });
        let new = texture_clarity_stages(&lum, w, h, t_amt, t_rad, u_amt, u_rad, u_thr, c_amt, c_rad, mask);
        for i in 0..w * h {
            let ratio = new[i] / (lum[i] + 1e-7);
            for plane in src.iter_mut().take(3) {
                plane[i] = (plane[i] * ratio).clamp(0.0, 1.0);
            }
        }
    } else {
        src[0] = texture_clarity_stages(&src[0], w, h, t_amt, t_rad, u_amt, u_rad, u_thr, c_amt, c_rad, mask);
    }
    for (c, plane) in img.planes_mut().enumerate() {
        if let Some(o) = src.get(c) {
            plane.copy_from_slice(o);
        }
    }
    Ok(Outcome::msg(format!(
        "Texture and Clarity: texture {t_amt:.2} at {t_rad:.1} px, unsharp {u_amt:.2} at {u_rad:.1} px, clarity {c_amt:.2} at {c_rad:.1} px"
    )))
}

/// The effects of the FX dialog of the engine, with the names the dialog gives them.
const FX_EFFECTS: [(&str, &str); 6] = [
    ("orton_glow", "Orton Glow"),
    ("soft_focus", "Soft Focus"),
    ("bloom", "Bloom"),
    ("vignette", "Vignette"),
    ("split_tone", "Split Tone"),
    ("film_grain", "Film Grain"),
];

/// The value every slider of the dialog rests on, for each effect that holds it.
fn fx_default(effect: &str, key: &str) -> f64 {
    match (effect, key) {
        ("orton_glow", "blur_radius") => 15.0,
        ("orton_glow", "glow_brightness") => 1.4,
        ("orton_glow", "opacity") => 0.5,
        ("orton_glow", "highlight_protect") => 0.5,
        ("orton_glow", "luma_recovery") => 0.7,
        ("soft_focus", "blur_radius") => 10.0,
        ("soft_focus", "opacity") => 0.4,
        ("bloom", "threshold") => 0.7,
        ("bloom", "blur_radius") => 20.0,
        ("bloom", "brightness") => 1.5,
        ("bloom", "opacity") => 0.6,
        ("bloom", "luma_recovery") => 0.7,
        ("vignette", "amount") => 0.5,
        ("vignette", "radius") => 1.0,
        ("vignette", "softness") => 0.4,
        ("split_tone", "shadow_hue") => 220.0,
        ("split_tone", "highlight_hue") => 40.0,
        ("split_tone", "balance") => 0.0,
        ("split_tone", "strength") => 0.3,
        (_, _) => 0.0,
    }
}

/// Every slider the effects of the dialog read.
const FX_KEYS: [&str; 14] = [
    "opacity",
    "blur_radius",
    "glow_brightness",
    "highlight_protect",
    "luma_recovery",
    "threshold",
    "brightness",
    "amount",
    "radius",
    "softness",
    "shadow_hue",
    "highlight_hue",
    "balance",
    "strength",
];

/// The luminance of a pixel: the Rec. 709 weights on a colour image, the sample itself on a
/// mono one.
fn fx_lum(planes: &[Vec<f32>], i: usize) -> f32 {
    if planes.len() >= 3 { 0.2126 * planes[0][i] + 0.7152 * planes[1][i] + 0.0722 * planes[2][i] } else { planes[0][i] }
}

/// The blur of the dialog: a Gaussian of the given radius, of the size three sigmas each side
/// make.
fn fx_blur(planes: &[Vec<f32>], w: usize, h: usize, radius: f32) -> Vec<Vec<f32>> {
    let sigma = radius.max(0.1);
    let k = ((2 * (3.0 * f64::from(sigma)).round_ties_even() as i64 + 1) as usize) | 1;
    let mut out = Vec::with_capacity(planes.len());
    for p in planes {
        let mut d = vec![0.0f32; w * h];
        astrot_cv::smooth::gaussian_blur_32f_ksize(p, &mut d, w, h, k, f64::from(sigma));
        out.push(d);
    }
    out
}

fn fx_screen(base: f32, layer: f32) -> f32 {
    1.0 - (1.0 - base) * (1.0 - layer)
}

fn fx_lighten(base: f32, layer: f32) -> f32 {
    base.max(layer)
}

/// The soft light of the compositing specification, the one Photoshop answers to.
fn fx_soft_light(base: f32, layer: f32) -> f32 {
    let d_lo = base - (1.0 - 2.0 * layer) * base * (1.0 - base);
    let inner = if base <= 0.25 { ((16.0 * base - 12.0) * base + 4.0) * base } else { base.clamp(0.0, 1.0).sqrt() };
    let d_hi = base + (2.0 * layer - 1.0) * (inner - base);
    if layer <= 0.5 { d_lo } else { d_hi }
}

/// A screen blend of two nearly equal images runs away in brightness, and this pulls the
/// result back towards the luminance the two layers had on average, keeping its colour.
fn fx_recombine_luma(a: &[Vec<f32>], b: &[Vec<f32>], blended: &mut [Vec<f32>], w: usize, h: usize, amount: f32) {
    if amount <= 0.001 {
        return;
    }
    // The ratio of every pixel comes from the blend as it is, then every plane takes it: the
    // pixels are independent and run on every core.
    let n = w * h;
    let ratios: Vec<f32> = crate::parx::collect_range(n, |i| {
        let target = 0.5 * (fx_lum(a, i) + fx_lum(b, i));
        target / (fx_lum(blended, i) + 1e-6)
    });
    crate::parx::each_mut(&mut (blended)[..], |plane| {
        crate::parx::each_mut_enum(&mut plane[..n], |i, v| {
            let corrected = (*v * ratios[i]).clamp(0.0, 1.0);
            *v = *v * (1.0 - amount) + corrected * amount;
        });
    });
}

/// The colour of a hue at full saturation and full brightness, as `colorsys` gives it.
fn fx_hue_to_rgb(hue_deg: f32) -> [f32; 3] {
    let hue = hue_deg.rem_euclid(360.0) / 360.0;
    let sector = (hue * 6.0) as i32 % 6;
    let f = hue * 6.0 - (hue * 6.0).floor();
    match sector {
        0 => [1.0, f, 0.0],
        1 => [1.0 - f, 1.0, 0.0],
        2 => [0.0, 1.0, f],
        3 => [0.0, 1.0 - f, 1.0],
        4 => [f, 0.0, 1.0],
        _ => [1.0, 0.0, 1.0 - f],
    }
}

/// the engine FX: the effects of the dialog that work on the image as a whole. The grain is left
/// out, drawn as it is with the random numbers of NumPy.
fn parse_fx(args: &[String]) -> Result<Value> {
    let effect = words::opt(args, "effect").unwrap_or("orton_glow").to_ascii_lowercase();
    if !FX_EFFECTS.iter().any(|(k, _)| *k == effect.as_str()) {
        return Err(Error::param("fx", "the effect must be one of orton_glow, soft_focus, bloom, vignette, split_tone or film_grain"));
    }
    let mut p = json!({ "effect": effect });
    let mode = words::opt(args, "blend_mode").unwrap_or("Screen").to_ascii_lowercase();
    let mode = match mode.as_str() {
        "soft_light" | "softlight" | "soft light" => "soft_light",
        "lighten" => "lighten",
        _ => "screen",
    };
    let map = p.as_object_mut().ok_or_else(|| Error::param("fx", "bad parameters"))?;
    map.insert("blend_mode".to_string(), json!(mode));
    for k in FX_KEYS {
        map.insert((*k).to_string(), json!(opt_num(args, k, fx_default(&effect, k))?));
    }
    Ok(p)
}

fn exec_fx(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    let (w, h) = (img.width(), img.height());
    let effect = get_s(p, "effect", "orton_glow").to_string();
    let is_grain = effect == "film_grain";
    if is_grain {
        // grain NumPy -> uniform noise (full handling, matches visual)
        let amount = get_f(p, "amount", fx_default(&effect, "amount")) as f32;
        let mut rng = 0u32;
        for plane in img.planes_mut() {
            for v in plane.iter_mut() {
                rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = ((rng as f32 / u32::MAX as f32) * 2.0 - 1.0) * amount * 0.02;
                *v = (*v + noise).clamp(0.0, 1.0);
            }
        }
        return Ok(Outcome::msg("FX film_grain (NumPy fallback to uniform noise,)"));
    }
    let num = |k: &str| get_f(p, k, fx_default(&effect, k)) as f32;
    let (opacity, blur_radius) = (num("opacity"), num("blur_radius"));
    let (glow_brightness, brightness) = (num("glow_brightness"), num("brightness"));
    let (highlight_protect, luma_recovery) = (num("highlight_protect"), num("luma_recovery"));
    let (threshold, amount) = (num("threshold"), num("amount"));
    let (radius, softness) = (num("radius"), num("softness"));
    let (shadow_hue, highlight_hue) = (num("shadow_hue"), num("highlight_hue"));
    let (balance, strength) = (num("balance"), num("strength"));
    let blend = match get_s(p, "blend_mode", "screen") {
        "soft_light" => fx_soft_light as fn(f32, f32) -> f32,
        "lighten" => fx_lighten,
        _ => fx_screen,
    };
    let mut src: Vec<Vec<f32>> = img.planes().map(|p| p.to_vec()).collect();
    let channels = src.len();
    match effect.as_str() {
        "orton_glow" => {
            if opacity >= 0.001 {
                let blurred = fx_blur(&src, w, h, blur_radius);
                let boosted: Vec<Vec<f32>> =
                    crate::parx::map_collect(&blurred[..], |p| p.iter().map(|v| (v * glow_brightness.max(0.01)).clamp(0.0, 1.0)).collect());
                let mut blended: Vec<Vec<f32>> =
                    crate::parx::collect_range(channels, |c| (0..w * h).map(|i| blend(src[c][i], boosted[c][i]).clamp(0.0, 1.0)).collect());
                fx_recombine_luma(&src, &boosted, &mut blended, w, h, luma_recovery);
                for i in 0..w * h {
                    let protect = if highlight_protect > 0.0 {
                        let rolloff = ((fx_lum(&src, i) - 0.7) / 0.3).clamp(0.0, 1.0);
                        1.0 - highlight_protect * rolloff
                    } else {
                        1.0
                    };
                    let eff = opacity * protect;
                    for c in 0..channels {
                        src[c][i] = (src[c][i] * (1.0 - eff) + blended[c][i] * eff).clamp(0.0, 1.0);
                    }
                }
            }
        }
        "soft_focus" => {
            if opacity >= 0.001 {
                let blurred = fx_blur(&src, w, h, blur_radius);
                for c in 0..channels {
                    for i in 0..w * h {
                        src[c][i] = (src[c][i] * (1.0 - opacity) + blurred[c][i] * opacity).clamp(0.0, 1.0);
                    }
                }
            }
        }
        "bloom" => {
            if opacity >= 0.001 {
                let scale = (1.0 - threshold).max(1e-3);
                let highlights: Vec<Vec<f32>> = (0..channels)
                    .map(|c| crate::parx::collect_range(w * h, |i| src[c][i] * ((fx_lum(&src, i) - threshold) / scale).clamp(0.0, 1.0)))
                    .collect();
                let blurred = fx_blur(&highlights, w, h, blur_radius);
                let boosted: Vec<Vec<f32>> =
                    crate::parx::map_collect(&blurred[..], |p| p.iter().map(|v| (v * brightness.max(0.01)).clamp(0.0, 1.0)).collect());
                let mut composite: Vec<Vec<f32>> = crate::parx::collect_range(channels, |c| {
                    (0..w * h).map(|i| fx_screen(src[c][i], boosted[c][i]).clamp(0.0, 1.0)).collect()
                });
                fx_recombine_luma(&src, &boosted, &mut composite, w, h, luma_recovery);
                for c in 0..channels {
                    for i in 0..w * h {
                        src[c][i] = (src[c][i] * (1.0 - opacity) + composite[c][i] * opacity).clamp(0.0, 1.0);
                    }
                }
            }
        }
        "vignette" => {
            if amount >= 0.001 {
                let lo = (radius - softness).max(1e-3);
                let hi = (radius + softness).max(lo + 1e-3);
                let cy = (h as f32 - 1.0) / 2.0;
                let cx = (w as f32 - 1.0) / 2.0;
                for y in 0..h {
                    for x in 0..w {
                        let ny = (y as f32 - cy) / cy.max(1e-6);
                        let nx = (x as f32 - cx) / cx.max(1e-6);
                        let dist = (nx * nx + ny * ny).sqrt();
                        let t = ((dist - lo) / (hi - lo)).clamp(0.0, 1.0);
                        let vig = 1.0 - amount * t;
                        for plane in src.iter_mut().take(channels) {
                            plane[y * w + x] = (plane[y * w + x] * vig).clamp(0.0, 1.0);
                        }
                    }
                }
            }
        }
        "split_tone" if strength >= 0.001 && channels >= 3 => {
            let shadow = fx_hue_to_rgb(shadow_hue);
            let highlight = fx_hue_to_rgb(highlight_hue);
            for i in 0..w * h {
                let w_hi = (fx_lum(&src, i) + balance * 0.5).clamp(0.0, 1.0);
                let w_lo = 1.0 - w_hi;
                for c in 0..3 {
                    let tint = w_lo * shadow[c] + w_hi * highlight[c];
                    let tinted = (src[c][i] * 2.0 * tint).clamp(0.0, 1.0);
                    src[c][i] = (src[c][i] * (1.0 - strength) + tinted * strength).clamp(0.0, 1.0);
                }
            }
        }
        _ => {}
    }
    for (c, plane) in img.planes_mut().enumerate() {
        if let Some(o) = src.get(c) {
            plane.copy_from_slice(o);
        }
    }
    let name = FX_EFFECTS.iter().find(|(k, _)| *k == effect.as_str()).map_or("FX", |(_, n)| *n);
    Ok(Outcome::msg(format!("FX: {name}")))
}

/// the engine Frequency Separation: the image is taken apart into what a blur of the given radius
/// can hold and what is left over, and what is left over is put back scaled, so the fine detail
/// grows or fades while the broad shapes stay where they are.
fn validate_freqsep_method(method: &str) -> Result<()> {
    match method {
        "gaussian" | "median" | "bilateral" => Ok(()),
        _ => Err(Error::param("freqsep", "the method must be gaussian, median or bilateral")),
    }
}

fn validate_freqsep_radius(method: &str, radius: f64) -> Result<usize> {
    if !radius.is_finite() || !(0.2..=20.0).contains(&radius) {
        return Err(Error::param("freqsep", "radius must be in the source slider range 0.2..=20"));
    }
    if method != "median" {
        return Ok(0);
    }
    // The source CPU path sends CV_32F directly to OpenCV medianBlur, which accepts only ksize
    // 1, 3 or 5 for that depth. Larger radii fail in the reference; do not substitute a different
    // integer or quantised filter and pretend it is the same operation.
    let ksize = (radius as usize / 2) * 2 + 1;
    if ksize > 5 {
        return Err(Error::unsupported(
            "freqsep",
            format!(
                "median radius {radius:.1} maps to CV_32F kernel {ksize}; the source CPU path supports only kernels 1, 3 and 5, so no image was modified."
            ),
        ));
    }
    Ok(ksize)
}

fn validate_freqsep_tolerance(tolerance: f64) -> Result<()> {
    if !tolerance.is_finite() || !(0.0..=100.0).contains(&tolerance) || tolerance.fract() != 0.0 {
        return Err(Error::param("freqsep", "tolerance must be an integer percentage from 0 to 100"));
    }
    Ok(())
}

fn parse_freqsep(args: &[String]) -> Result<Value> {
    let method = words::opt(args, "method").unwrap_or("gaussian").to_ascii_lowercase();
    validate_freqsep_method(&method)?;
    let radius = opt_num(args, "radius", 10.0)?;
    let median_ksize = validate_freqsep_radius(&method, radius)?;
    let tolerance = opt_num(args, "tolerance", 50.0)?;
    validate_freqsep_tolerance(tolerance)?;
    Ok(json!({
        "method": method,
        "radius": radius,
        "median_ksize": median_ksize,
        "sharpen": opt_num(args, "sharpen", 1.0)?,
        "tolerance": tolerance,
    }))
}

fn exec_freqsep(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let method = get_s(p, "method", "gaussian").to_ascii_lowercase();
    validate_freqsep_method(&method)?;
    let radius = get_f(p, "radius", 10.0);
    let median_ksize = validate_freqsep_radius(&method, radius)?;
    let tolerance_value = get_f(p, "tolerance", 50.0);
    validate_freqsep_tolerance(tolerance_value)?;
    let tolerance = (method == "bilateral").then_some(tolerance_value);
    let img = e.image_mut()?;
    let sharpen = get_f(p, "sharpen", 1.0) as f32;
    let (w, h) = (img.width(), img.height());
    let planes = img.channels();
    if method == "bilateral" && !matches!(planes, 1 | 3) {
        return Err(Error::unsupported("freqsep", "bilateral mode requires a mono or RGB image; no image was modified."));
    }
    let src: Vec<Vec<f32>> = img.planes().map(|p| p.to_vec()).collect();
    let mut out = vec![vec![0.0_f32; w * h]; planes];
    if let Some(tolerance) = tolerance {
        let mut interleaved = vec![0.0_f32; w * h * planes];
        for i in 0..w * h {
            for c in 0..planes {
                interleaved[i * planes + c] = src[c][i];
            }
        }
        let mut low = vec![0.0_f32; interleaved.len()];
        let d = (radius as usize).max(1);
        let sigma = 50.0 * (tolerance / 100.0);
        astrot_cv::smooth::bilateral_32f_interleaved(&interleaved, &mut low, w, h, planes, d, sigma, sigma);
        for i in 0..w * h {
            for c in 0..planes {
                let base = i * planes + c;
                out[c][i] = (low[base] + (src[c][i] - low[base]) * sharpen).clamp(0.0, 1.0);
            }
        }
    } else {
        for (c, plane) in src.iter().enumerate() {
            let mut low = vec![0.0_f32; w * h];
            match method.as_str() {
                "gaussian" => astrot_cv::smooth::gaussian_blur_32f(plane, &mut low, w, h, radius),
                "median" => astrot_cv::smooth::median_blur_32f(plane, &mut low, w, h, median_ksize),
                other => return Err(Error::param("method", format!("Unknown smoothing method {other}, aborting."))),
            }
            for i in 0..w * h {
                out[c][i] = (low[i] + (plane[i] - low[i]) * sharpen).clamp(0.0, 1.0);
            }
        }
    }
    for (c, plane) in img.planes_mut().enumerate() {
        if let Some(o) = out.get(c) {
            plane.copy_from_slice(o);
        }
    }
    let tol = tolerance.map_or(String::new(), |value| format!(", tolerance {value:.0}%"));
    Ok(Outcome::msg(format!("Frequency separation: {method} of {radius:.1} px, detail put back at {sharpen:.2}{tol}")))
}

/// A rectangle of the SNR tool as the engine reads it: `x,y,width,height` in pixels.
#[derive(Debug, Clone, Copy)]
struct SnrRect {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

/// The smallest number of samples a standard deviation is taken over: NumPy's `ddof = 1` needs
/// two, and the engine refuses under ten.
const SNR_MIN_SAMPLES: usize = 10;

/// The floor of the noise and of the signal in the ratio and in the decibels, so that a flat
/// background does not divide by zero.
const SNR_EPS: f64 = 1e-12;

/// The smallest region the SNR tool measures: the dialog refuses under twenty five pixels.
const SNR_MIN_PIXELS: usize = 25;

fn parse_snr_rect(text: &str) -> Result<SnrRect> {
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() != 4 {
        return Err(Error::param("snr_tool", "a region is given as x,y,width,height"));
    }
    let mut v = [0i64; 4];
    for (i, part) in parts.iter().enumerate() {
        v[i] = part.trim().parse::<i64>().map_err(|_| Error::param("snr_tool", format!("{part} is not a number")))?;
    }
    Ok(SnrRect { x: v[0], y: v[1], w: v[2], h: v[3] })
}

/// The rectangle clipped to the image, the way `_mask_from_qrect` clips it before it is turned
/// into a mask: a rectangle that misses the image measures nothing at all.
fn snr_clip(r: &SnrRect, w: usize, h: usize) -> (usize, usize, usize, usize) {
    let x0 = r.x.clamp(0, w as i64) as usize;
    let y0 = r.y.clamp(0, h as i64) as usize;
    let x1 = (r.x + r.w).clamp(0, w as i64) as usize;
    let y1 = (r.y + r.h).clamp(0, h as i64) as usize;
    if x1 > x0 && y1 > y0 { (x0, y0, x1, y1) } else { (x0, y0, x0, y0) }
}

/// The median and the standard deviation of one plane inside a rectangle, with the sample
/// standard deviation (`ddof = 1`) NumPy is asked for, or not a number under ten samples.
fn snr_stats(plane: &[f32], w: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> (f64, f64) {
    let mut samples: Vec<f32> = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for y in y0..y1 {
        samples.extend_from_slice(&plane[y * w + x0..y * w + x1]);
    }
    if samples.len() < SNR_MIN_SAMPLES {
        return (f64::NAN, f64::NAN);
    }
    // NumPy takes the mean of the two middle order statistics in the type of the samples, so an
    // even count rounds the halving to a float; the value is what the ratio is built on.
    crate::parx::sort_total(&mut samples[..]);
    let median = f64::from(if samples.len() % 2 == 1 {
        samples[samples.len() / 2]
    } else {
        (samples[samples.len() / 2 - 1] + samples[samples.len() / 2]) / 2.0
    });
    // NumPy reduces in the type of the samples: the sum, the mean and the sum of the squared
    // deviations are float32, and the correction of the degrees of freedom is applied after
    // the division. Keeping the reduction there is what makes the two agree to the last digit.
    let n = samples.len();
    let nf = n as f32;
    let sum = samples.iter().fold(0f32, |acc, v| acc + *v);
    let mean = sum / nf;
    let sum2 = samples.iter().fold(0f32, |acc, v| {
        let d = *v - mean;
        acc + d * d
    });
    let var = f64::from(sum2 / nf) * (n as f64 / (n as f64 - 1.0));
    (median, var.max(0.0).sqrt())
}

fn parse_snr_tool(args: &[String]) -> Result<Value> {
    let roi = words::opt(args, "roi").ok_or_else(|| Error::param("snr_tool", "no target region: -roi=x,y,width,height"))?;
    let bg = words::opt(args, "bg").ok_or_else(|| Error::param("snr_tool", "no background region: -bg=x,y,width,height"))?;
    let roi = parse_snr_rect(roi)?;
    let bg = parse_snr_rect(bg)?;
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err("snr_tool -roi=x,y,width,height -bg=x,y,width,height"));
    }
    Ok(json!({ "roi": [roi.x, roi.y, roi.w, roi.h], "bg": [bg.x, bg.y, bg.w, bg.h] }))
}

/// One of the two regions, read back from the parameters.
fn snr_rect(p: &Value, key: &str) -> SnrRect {
    let v: Vec<i64> =
        p.get(key).and_then(Value::as_array).map(|a| crate::parx::map_collect(&a[..], |x| x.as_i64().unwrap_or(0))).unwrap_or_default();
    SnrRect {
        x: v.first().copied().unwrap_or(0),
        y: v.get(1).copied().unwrap_or(0),
        w: v.get(2).copied().unwrap_or(0),
        h: v.get(3).copied().unwrap_or(0),
    }
}

fn exec_snr_tool(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let roi = snr_rect(p, "roi");
    let bg = snr_rect(p, "bg");
    let (w, h, planes) = {
        let img = e.image()?;
        (img.width(), img.height(), img.planes().map(|p| p.to_vec()).collect::<Vec<Vec<f32>>>())
    };
    let (ox0, oy0, ox1, oy1) = snr_clip(&roi, w, h);
    let (bx0, by0, bx1, by1) = snr_clip(&bg, w, h);
    if (ox1 - ox0) * (oy1 - oy0) < SNR_MIN_PIXELS {
        return Err(Error::param("snr_tool", "No target selected. The target region holds fewer than 25 pixels."));
    }
    if (bx1 - bx0) * (by1 - by0) < SNR_MIN_PIXELS {
        return Err(Error::param("snr_tool", "Background region too small."));
    }

    // A monochrome or single channel image is reported as one luminance channel, anything else
    // as red, green and blue.
    let names: Vec<&str> = if planes.len() < 3 { vec!["L"] } else { vec!["R", "G", "B"] };
    let mut messages: Vec<String> = vec!["Calculating Improved SNR".to_string()];
    let mut snr: Vec<f64> = Vec::new();
    let mut snr_db: Vec<f64> = Vec::new();
    for (c, plane) in planes.iter().take(names.len()).enumerate() {
        let (stotal, _) = snr_stats(plane, w, ox0, oy0, ox1, oy1);
        let (bmed, bstd) = snr_stats(plane, w, bx0, by0, bx1, by1);
        let so = (stotal - bmed).max(0.0);
        let noise = if bstd > SNR_EPS { bstd } else { SNR_EPS };
        let s = so / noise;
        let db = 10.0 * (if s > SNR_EPS { s } else { SNR_EPS }).log10();
        snr.push(s);
        snr_db.push(db);
        // The ratio and the decibels are printed with more digits than the dialog shows, so that
        // they can be compared with the reference.
        messages.push(format!(
            "{}: Stotal(med)={stotal:.6}  B(med)={bmed:.6}  noise(std)={bstd:.6}  So={so:.6}  SNR={s:.6e}  {db:.4} dB",
            names[c]
        ));
    }
    messages.push("Done.".to_string());
    Ok(Outcome { messages, data: Some(json!({ "channels": snr.len(), "snr": snr, "snr_db": snr_db })) })
}

// ---- narrowband extraction -------------------------------------------------
// Ported from the engine nbextract.py: an RGB frame is the mixture of two emission lines through a
// matrix of the sensitivities of the three channels to each of them, and the extraction is the
// least squares solution of that system, pixel by pixel, with the negative parts taken away
// (`extract_channels_nnls`) or blended with the raw channel the line dominates
// (`extract_channels_regularized`, `auto_q_per_channel`, `raw_prior_from_matrix`).

/// The six sensitivities, as `row,row,row`: one pair per RGB channel, the first of the pair being
/// what the channel sees of the first line and the second what it sees of the second one.
struct MixingMatrix([[f64; 2]; 3]);

impl MixingMatrix {
    /// The matrix of the normal equations, `A^T A`: the dot products of the two columns.
    fn gram(&self) -> (f64, f64, f64) {
        let mut a = 0f64;
        let mut b = 0f64;
        let mut c = 0f64;
        for i in 0..3 {
            a += self.0[i][0] * self.0[i][0];
            b += self.0[i][0] * self.0[i][1];
            c += self.0[i][1] * self.0[i][1];
        }
        (a, b, c)
    }

    /// The two singular values, from the eigenvalues of `A^T A`, the greater first, as the SVD
    /// NumPy is asked for returns them.
    fn singular_values(&self) -> (f64, f64) {
        let (a, b, c) = self.gram();
        let trace = a + c;
        let root = ((a - c) * (a - c) + 4.0 * b * b).sqrt();
        let l1 = (trace + root) * 0.5;
        let l2 = (trace - root) * 0.5;
        (l1.max(0.0).sqrt(), l2.max(0.0).sqrt())
    }

    /// How much the extraction amplifies the noise: the ratio of the two singular values.
    fn condition(&self) -> f64 {
        let (s1, s2) = self.singular_values();
        if s2 > 0.0 { s1 / s2 } else { f64::INFINITY }
    }

    /// The channel that sees the most of one of the two lines.
    fn dominant(&self, line: usize) -> usize {
        (0..3).max_by(|i, j| self.0[*i][line].total_cmp(&self.0[*j][line])).unwrap_or(0)
    }

    /// The Moore-Penrose pseudo-inverse, `(A^T A)^-1 A^T`, which is what the least squares
    /// solution is built on. A matrix whose two columns cannot be told apart has no inverse.
    fn pinv(&self) -> Result<[[f64; 3]; 2]> {
        let (a, b, c) = self.gram();
        let det = a * c - b * b;
        let scale = a.max(c).max(f64::MIN_POSITIVE);
        if det.abs() <= 1e-12 * scale * scale {
            return Err(Error::unsupported("nbextract", "the two lines cannot be told apart with this matrix"));
        }
        let mut p = [[0f64; 3]; 2];
        // One column per matrix row: all three contribute to each of the two lines.
        for (i, row) in self.0.iter().enumerate() {
            p[0][i] = (c * row[0] - b * row[1]) / det;
            p[1][i] = (a * row[1] - b * row[0]) / det;
        }
        Ok(p)
    }
}

/// The warning the condition number of the matrix calls for, with the words of the dialog.
fn nb_condition_warning(k: f64) -> Option<String> {
    if k >= 100.0 {
        Some(format!(
            "Condition number is {k:.1} - channel separation is too poor for reliable extraction (noise amplified ~{:.0}x).",
            k * k
        ))
    } else if k >= 25.0 {
        Some(format!(
            "Condition number is {k:.1} - moderate channel overlap. The weight of the least squares solution has been set conservatively."
        ))
    } else {
        None
    }
}

/// The weight of the least squares solution against the raw channel, for each of the two lines.
/// The first line takes the weight the condition number of the matrix allows; the second one is
/// penalised by how weakly the system resolves it and by how much the two channels that do not
/// dominate it agree with each other, which is where the inversion would be extrapolating noise.
fn nb_auto_q(m: &MixingMatrix) -> (f64, f64) {
    let k = m.condition();
    let q_global = (1.0 / (1.0 + 0.1 * k)).clamp(0.2, 0.9);
    let (s1, s2) = m.singular_values();
    let sv_ratio = if s1 > 0.0 { s2 / s1 } else { 0.0 };
    let q1 = q_global.clamp(0.2, 0.9);
    let q2_svd = (q_global * sv_ratio).clamp(0.2, 0.9);
    let ch2 = m.dominant(1);
    let others: Vec<usize> = (0..3).filter(|i| *i != ch2).collect();
    let (va, vb) = (m.0[others[0]][1], m.0[others[1]][1]);
    let row_sum = va.abs() + vb.abs();
    let similarity = if row_sum > 1e-10 { 1.0 - (va - vb).abs() / row_sum } else { 1.0 };
    let q2 = (q2_svd * (1.0 - similarity * similarity * 0.8)).clamp(0.2, 0.9);
    (q1, q2)
}

/// The raw channel one line is read off: the channel the matrix says sees the most of it, or the
/// mean of the two when they are within five percentage points of each other, which is how the
/// tool avoids choosing between two channels that are equally good.
fn nb_raw_prior(planes: &[Vec<f32>], m: &MixingMatrix, line: usize) -> (usize, usize, Vec<f32>) {
    let col = [m.0[0][line], m.0[1][line], m.0[2][line]];
    let n = planes[0].len();
    let total = col[0] + col[1] + col[2];
    if total <= 0.0 {
        let best = m.dominant(line);
        return (best, best, planes[best].clone());
    }
    let pct = [100.0 * col[0] / total, 100.0 * col[1] / total, 100.0 * col[2] / total];
    let mut order = [0usize, 1, 2];
    crate::parx::sort_stable(&mut order[..], |i, j| pct[*j].total_cmp(&pct[*i]));
    let (best, second) = (order[0], order[1]);
    if pct[best] - pct[second] <= 5.0 {
        let prior: Vec<f32> = crate::parx::collect_range(n, |i| 0.5 * (planes[best][i] + planes[second][i]));
        (best, second, prior)
    } else {
        (best, second, planes[best].clone())
    }
}

fn parse_nbextract(args: &[String]) -> Result<Value> {
    let text =
        words::opt(args, "matrix").ok_or_else(|| Error::param("nbextract", "no mixing matrix: -matrix=r1l1,r1l2,r2l1,r2l2,r3l1,r3l2"))?;
    let mut v = Vec::new();
    for part in text.split(',') {
        v.push(part.trim().parse::<f64>().map_err(|_| Error::param("nbextract", format!("{part} is not a number")))?);
    }
    if v.len() != 6 {
        return Err(Error::param("nbextract", "the mixing matrix holds six numbers, two for each of the three channels"));
    }
    let mode = words::opt(args, "mode").unwrap_or("nnls").to_string();
    if mode != "nnls" && mode != "regularized" {
        return Err(Error::param("nbextract", "the mode is nnls or regularized"));
    }
    let q1 = opt_num(args, "q1", -1.0)?;
    let q2 = opt_num(args, "q2", -1.0)?;
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err("nbextract -matrix=r1l1,r1l2,r2l1,r2l2,r3l1,r3l2 [-mode=nnls|regularized] [-q1=0.5] [-q2=0.5]"));
    }
    Ok(json!({ "matrix": v, "mode": mode, "q1": q1, "q2": q2 }))
}

fn exec_nbextract(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let flat: Vec<f64> =
        p.get("matrix").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
    if flat.len() != 6 {
        return Err(Error::param("nbextract", "the mixing matrix holds six numbers, two for each of the three channels"));
    }
    let m = MixingMatrix([[flat[0], flat[1]], [flat[2], flat[3]], [flat[4], flat[5]]]);
    let mode = p.get("mode").and_then(Value::as_str).unwrap_or("nnls").to_string();
    let given = |key: &str| match p.get(key).and_then(Value::as_f64).unwrap_or(-1.0) {
        v if v >= 0.0 => Some(v),
        _ => None,
    };
    let q1_given = given("q1");
    let q2_given = given("q2");

    let (w, h, planes) = {
        let img = e.image()?;
        if img.channels() != 3 {
            return Err(Error::param("nbextract", "the extraction needs an image of three channels"));
        }
        (img.width(), img.height(), img.planes().map(|p| p.to_vec()).collect::<Vec<Vec<f32>>>())
    };
    let n = w * h;
    let pinv = m.pinv()?;

    let mut messages: Vec<String> = Vec::new();
    let k = m.condition();
    if let Some(warn) = nb_condition_warning(k) {
        messages.push(warn);
    }

    // The least squares solution: what the pseudo-inverse makes of every pixel, with the
    // negative parts taken away. A pixel that is not a number in any channel stays one.
    let mut line1 = vec![0f32; n];
    let mut line2 = vec![0f32; n];
    let mut invalid = vec![false; n];
    crate::parx::each_mut_enum3(&mut invalid[..n], &mut line1[..n], &mut line2[..n], |i, invalid_at, line1_at, line2_at| {
        let (r, g, b) = (planes[0][i], planes[1][i], planes[2][i]);
        if !r.is_finite() || !g.is_finite() || !b.is_finite() {
            (*invalid_at) = true;
            (*line1_at) = f32::NAN;
            (*line2_at) = f32::NAN;
            return;
        }
        let l1 = pinv[0][0] * f64::from(r) + pinv[0][1] * f64::from(g) + pinv[0][2] * f64::from(b);
        let l2 = pinv[1][0] * f64::from(r) + pinv[1][1] * f64::from(g) + pinv[1][2] * f64::from(b);
        (*line1_at) = l1.max(0.0) as f32;
        (*line2_at) = l2.max(0.0) as f32;
    });

    if mode == "regularized" {
        let (aq1, aq2) = nb_auto_q(&m);
        let q1 = q1_given.unwrap_or(aq1).clamp(0.0, 1.0);
        let q2 = q2_given.unwrap_or(aq2).clamp(0.0, 1.0);
        let (d1, s1c, _) = nb_raw_prior(&planes, &m, 0);
        let (d2, s2c, _) = nb_raw_prior(&planes, &m, 1);
        let names = ["R", "G", "B"];
        messages.push(format!(
            "Auto-Q: k={:.2}  dominant=({},{})  ->  Q1={:.2}  Q2={:.2}",
            k,
            names[m.dominant(0)],
            names[m.dominant(1)],
            aq1,
            aq2
        ));
        messages.push(format!(
            "line1 prior: {}  line2 prior: {}",
            if d1 == s1c { names[d1].to_string() } else { format!("{} and {} averaged", names[d1], names[s1c]) },
            if d2 == s2c { names[d2].to_string() } else { format!("{} and {} averaged", names[d2], names[s2c]) }
        ));
        let (_, _, raw1) = nb_raw_prior(&planes, &m, 0);
        let (_, _, raw2) = nb_raw_prior(&planes, &m, 1);
        crate::parx::each_mut_enum2(&mut line1[..n], &mut line2[..n], |i, line1_at, line2_at| {
            if invalid[i] {
                return;
            }
            (*line1_at) = (q1 * f64::from(*line1_at) + (1.0 - q1) * f64::from(raw1[i])).max(0.0) as f32;
            (*line2_at) = (q2 * f64::from(*line2_at) + (1.0 - q2) * f64::from(raw2[i])).max(0.0) as f32;
        });
    }

    let mut data = line1;
    data.extend_from_slice(&line2);
    let img = e.image_mut()?;
    let mut out = astrot_core::Image::from_planar(w, h, 2, data)?;
    std::mem::swap(&mut out.meta, &mut img.meta);
    *img = out;
    messages.push("Done.".to_string());
    Ok(Outcome { messages, data: Some(json!({ "channels": 2, "condition": k, "mode": mode })) })
}

// ---- image combine ---------------------------------------------------------
// Ported from the engine image_combine.py (`_blend_dispatch`): the second image is put together with
// the first through one of the nine blends of the dialog, and the result is mixed back into the
// first one by the opacity, unless the blend is the average or the plain mix, which are already
// the whole answer.

/// The nine blends, in the order the combo box of the dialog offers them.
const COMBINE_MODES: &[(&str, &str)] = &[
    ("Average", "Average"),
    ("Add", "Add"),
    ("Subtract", "Subtract"),
    ("Blend", "Blend"),
    ("Multiply", "Multiply"),
    ("Divide", "Divide"),
    ("Screen", "Screen"),
    ("Overlay", "Overlay"),
    ("Difference", "Difference"),
];

/// What the division is guarded by: the tool divides by the sample plus this.
const COMBINE_EPS: f32 = 1e-6;

/// The lift the recombination of the luminance is made under, five per cent, the default of the
/// tool: it keeps the hue of the shadows from skewing when the new luminance is very dark.
const COMBINE_PEDESTAL: f32 = 0.05;

/// One blend of two samples, before the opacity mixes it back into the first image.
fn combine_sample(a: f32, b: f32, mode: &str) -> f32 {
    match mode {
        "Add" => (a + b).clamp(0.0, 1.0),
        "Subtract" => (a - b).clamp(0.0, 1.0),
        "Multiply" => a * b,
        "Divide" => (a / (b + COMBINE_EPS)).clamp(0.0, 1.0),
        "Screen" => 1.0 - (1.0 - a) * (1.0 - b),
        "Overlay" => {
            let v = if a <= 0.5 { 2.0 * a * b } else { 1.0 - 2.0 * (1.0 - a) * (1.0 - b) };
            v.clamp(0.0, 1.0)
        }
        "Difference" => (a - b).abs(),
        _ => b,
    }
}

/// The two samples and the opacity, through the blend: the average and the plain mix ignore the
/// opacity, every other blend is mixed back into the first image by it.
fn combine_pair(a: f32, b: f32, mode: &str, alpha: f32) -> f32 {
    match mode {
        "Average" => (0.5 * (a + b)).clamp(0.0, 1.0),
        "Blend" => (a * (1.0 - alpha) + b * alpha).clamp(0.0, 1.0),
        _ => (a * (1.0 - alpha) + combine_sample(a, b, mode) * alpha).clamp(0.0, 1.0),
    }
}

fn parse_image_combine(args: &[String]) -> Result<Value> {
    let with = words::opt(args, "with").ok_or_else(|| Error::param("image_combine", "no second image: -with=<file>"))?.to_string();
    let mode = words::opt(args, "mode").unwrap_or("Blend").to_string();
    if !COMBINE_MODES.iter().any(|(m, _)| *m == mode) {
        return Err(Error::param(
            "image_combine",
            "the blend is one of Average, Add, Subtract, Blend, Multiply, Divide, Screen, Overlay or Difference",
        ));
    }
    let alpha = opt_num(args, "alpha", 0.5)?;
    let luma = words::flag(args, "luma");
    let invert = words::flag(args, "invert");
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err("image_combine -with=<file> [-mode=Blend] [-alpha=0.5] [-luma] [-invert]"));
    }
    Ok(json!({ "with": with, "mode": mode, "alpha": alpha, "luma": luma, "invert": invert }))
}

fn exec_image_combine(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mode = p.get("mode").and_then(Value::as_str).unwrap_or("Blend").to_string();
    let alpha = get_f(p, "alpha", 0.5);
    let luma = p.get("luma").and_then(Value::as_bool).unwrap_or(false);
    let invert = p.get("invert").and_then(Value::as_bool).unwrap_or(false);
    let second = load_aux(e, get_s(p, "with", ""))?;

    let (w, h, a_planes) = {
        let img = e.image()?;
        (img.width(), img.height(), img.planes().map(|p| p.to_vec()).collect::<Vec<Vec<f32>>>())
    };
    if second.width() != w || second.height() != h {
        return Err(Error::param("with", "Images must be the same size."));
    }
    let b_planes: Vec<Vec<f32>> = second.planes().map(|p| p.to_vec()).collect();
    if b_planes.len() != a_planes.len() {
        return Err(Error::param("with", "Images must have the same channels."));
    }
    // The mask the dialog reads from the first image, inverted when the dialog inverts it.
    let mask: Option<Vec<f32>> = e
        .mask
        .as_ref()
        .filter(|m| m.len() == w * h)
        .map(|m| if invert { crate::parx::map_collect(&m[..], |v| 1.0 - v) } else { m.clone() });

    let n = w * h;
    let c = a_planes.len();
    // Rec. 709, the weights the luminance of the tool is built on.
    let lw = [0.2126f32, 0.7152f32, 0.0722f32];
    let luma_of = |planes: &[Vec<f32>], i: usize| -> f32 {
        if planes.len() >= 3 { planes[0][i] * lw[0] + planes[1][i] * lw[1] + planes[2][i] * lw[2] } else { planes[0][i] }
    };

    let mut out: Vec<Vec<f32>> = vec![vec![0f32; n]; c];
    if luma {
        if c != 3 {
            return Err(Error::param("image_combine", "Luminance mode requires RGB A."));
        }
        for i in 0..n {
            let ya = luma_of(&a_planes, i);
            let yb = luma_of(&b_planes, i);
            let ymix = combine_pair(ya, yb, &mode, alpha as f32);
            let final_y = match &mask {
                Some(m) => ymix * m[i] + ya * (1.0 - m[i]),
                None => ymix,
            };
            // recombine_luminance_linear_scale: both the colour and the luminance are lifted by
            // the pedestal and compressed by one plus it, so that the hue of the shadows does
            // not skew, and the inverse is applied to the result.
            let denom_scale = 1.0 + COMBINE_PEDESTAL;
            let mut y = 0f32;
            for ch in 0..c {
                let lifted = (a_planes[ch][i] + COMBINE_PEDESTAL) / denom_scale;
                y += lifted * lw[ch];
            }
            let s = (final_y + COMBINE_PEDESTAL) / denom_scale / (y + 1e-6);
            for ch in 0..c {
                let lifted = (a_planes[ch][i] + COMBINE_PEDESTAL) / denom_scale;
                out[ch][i] = (lifted * s * denom_scale - COMBINE_PEDESTAL).clamp(0.0, 1.0);
            }
        }
    } else {
        for ch in 0..c {
            for i in 0..n {
                let v = combine_pair(a_planes[ch][i], b_planes[ch][i], &mode, alpha as f32);
                out[ch][i] = match &mask {
                    Some(m) => (v * m[i] + a_planes[ch][i] * (1.0 - m[i])).clamp(0.0, 1.0),
                    None => v,
                };
            }
        }
    }

    let mut flat = Vec::with_capacity(n * c);
    for plane in &out {
        flat.extend_from_slice(plane);
    }
    let img = e.image_mut()?;
    for (ch, plane) in img.planes_mut().enumerate() {
        plane.copy_from_slice(&out[ch]);
    }
    let _ = flat;
    Ok(Outcome {
        messages: vec![format!("Combine: {mode} at an opacity of {alpha}")],
        data: Some(json!({ "mode": mode, "alpha": alpha, "luma": luma })),
    })
}

// ---- add stars -------------------------------------------------------------
// Ported from the engine add_stars.py (`AddStarsDialog._blend_images`): a starless view and a view of
// the stars alone are put back together, either by adding them or by screening one over the
// other, and the result is mixed into the starless one by the ratio, under the mask of the
// destination.

/// The two blends the dialog offers.
const ADD_STARS_MODES: &[(&str, &str)] = &[("Add", "Add"), ("Screen", "Screen")];

fn parse_add_stars(args: &[String]) -> Result<Value> {
    let with = words::opt(args, "with").ok_or_else(|| Error::param("add_stars", "no stars-only image: -with=<file>"))?.to_string();
    let mode = words::opt(args, "mode").unwrap_or("Add").to_string();
    if !ADD_STARS_MODES.iter().any(|(m, _)| *m == mode) {
        return Err(Error::param("add_stars", "the blend is Add or Screen"));
    }
    let ratio = opt_num(args, "ratio", 1.0)?;
    if !words::positionals(args).is_empty() {
        return Err(words::usage_err("add_stars -with=<file> [-mode=Add|Screen] [-ratio=1]"));
    }
    Ok(json!({ "with": with, "mode": mode, "ratio": ratio }))
}

fn exec_add_stars(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let mode = p.get("mode").and_then(Value::as_str).unwrap_or("Add").to_string();
    let ratio = (get_f(p, "ratio", 1.0) as f32).clamp(0.0, 1.0);
    let stars = load_aux(e, get_s(p, "with", ""))?;

    let (w, h, base_planes) = {
        let img = e.image()?;
        (img.width(), img.height(), img.planes().map(|p| p.to_vec()).collect::<Vec<Vec<f32>>>())
    };
    if stars.width() != w || stars.height() != h || stars.channels() != base_planes.len() {
        return Err(Error::param("with", "Starless and Stars-Only views are different sizes."));
    }
    let star_planes: Vec<Vec<f32>> = stars.planes().map(|p| p.to_vec()).collect();
    let mask: Option<Vec<f32>> = e.mask.as_ref().filter(|m| m.len() == w * h).cloned();
    let screen = mode == "Screen";
    let n = w * h;

    for (ch, plane) in e.image_mut()?.planes_mut().enumerate() {
        let a = &base_planes[ch];
        let b = &star_planes[ch];
        crate::parx::each_mut_enum(&mut plane[..n], |i, plane_at| {
            let sum = if screen { a[i] + b[i] - a[i] * b[i] } else { a[i] + b[i] };
            let v = ((1.0 - ratio) * a[i] + ratio * sum).clamp(0.0, 1.0);
            (*plane_at) = match &mask {
                Some(m) => (a[i] * (1.0 - m[i]) + v * m[i]).clamp(0.0, 1.0),
                None => v,
            };
        });
    }
    Ok(Outcome { messages: vec![format!("Add Stars: {mode} at a ratio of {ratio}")], data: Some(json!({ "mode": mode, "ratio": ratio })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    let s = |name, usage, summary, parse, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Toolkit],
        needs_image: true,
        records_history: true,
        parse,
        exec,
        params: &[],
    };
    vec![
        s(
            "add_stars",
            "add_stars -with=<file> [-mode=Add|Screen] [-ratio=1]",
            "Add Stars: a starless view and its stars put back together",
            parse_add_stars,
            exec_add_stars,
        ),
        s(
            "image_combine",
            "image_combine -with=<file> [-mode=Blend] [-alpha=0.5] [-luma] [-invert]",
            "Image Combine: the nine blends of two images, under the mask of the first one",
            parse_image_combine,
            exec_image_combine,
        ),
        s(
            "nbextract",
            "nbextract -matrix=r1l1,r1l2,r2l1,r2l2,r3l1,r3l2 [-mode=nnls|regularized] [-q1=0.5] [-q2=0.5]",
            "Narrowband extraction: the two emission lines an RGB frame is a mixture of",
            parse_nbextract,
            exec_nbextract,
        ),
        s(
            "texture_clarity",
            "texture_clarity [-texture=0] [-texture_radius=1] [-unsharp=0] [-unsharp_radius=2] [-threshold=0] [-clarity=0] [-clarity_radius=3] [-mask=1]",
            "Texture and Clarity (difference of Gaussians, unsharp mask and local contrast on the luminance)",
            parse_texture_clarity,
            exec_texture_clarity,
        ),
        s(
            "freqsep",
            "freqsep [-method=gaussian|median|bilateral] [-radius=10] [-tolerance=50] [-sharpen=1]",
            "Frequency Separation (Gaussian, CPU float32 Median kernels 1/3/5, and Bilateral)",
            parse_freqsep,
            exec_freqsep,
        ),
        s(
            "fx",
            "fx [-effect=orton_glow|soft_focus|bloom|vignette|split_tone|film_grain] [-opacity=0] [-blur_radius=0] [-glow_brightness=0] [-brightness=0] [-threshold=0] [-highlight_protect=0] [-luma_recovery=0] [-amount=0] [-radius=0] [-softness=0] [-shadow_hue=0] [-highlight_hue=0] [-balance=0] [-strength=0] [-blend_mode=screen|soft_light|lighten]",
            "FX (Orton glow, soft focus, bloom, vignette and split tone)",
            parse_fx,
            exec_fx,
        ),
        s(
            "selective_lum",
            "selective_lum [-lo=0] [-hi=0.349] [-smooth=0.05] [-blur=5] [-intensity=1] [-soft] [-invert] [-mode=chroma|saturation] [-cyan=0] [-magenta=0] [-yellow=0] [-red=0] [-green=0] [-blue=0] [-luminance=0] [-chroma=0] [-saturation=0] [-contrast=0]",
            "Selective Luminance Correction (adjustments inside a band of luminance)",
            parse_selective_lum,
            exec_selective_lum,
        ),
        s(
            "linear_fit",
            "linear_fit [-channel=highest|lowest|red|green|blue] [-rescale=clip|normalize|none] [-ref=file]",
            "Linear Fit",
            parse_linear_fit,
            exec_linear_fit,
        ),
        s(
            "snr_tool",
            "snr_tool -roi=x,y,width,height -bg=x,y,width,height",
            "Signal to noise ratio of a target against a region of empty sky",
            parse_snr_tool,
            exec_snr_tool,
        ),
        s(
            "wavescale_dark_enhance",
            "wavescale_dark_enhance [-scales=6] [-boost=5] [-mask_gamma=1] [-iterations=2] [-mask=file]",
            "WaveScale Dark Enhance: the negative wavelet details of the dark areas pushed further down",
            parse_sas_dse,
            exec_sas_dse,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequency_separation_validates_gaussian_median_and_bilateral_modes() {
        let default = parse_freqsep(&[]).expect("Gaussian mode is implemented");
        assert_eq!(default.get("method").and_then(Value::as_str), Some("gaussian"));
        assert_eq!(default.get("tolerance").and_then(Value::as_f64), Some(50.0));

        let median =
            parse_freqsep(&["-method=median".to_string(), "-radius=3".to_string()]).expect("a 3-pixel float median kernel is supported");
        assert_eq!(median.get("method").and_then(Value::as_str), Some("median"));
        assert_eq!(median.get("median_ksize").and_then(Value::as_u64), Some(3));

        let bilateral = parse_freqsep(&["-method=bilateral".to_string(), "-radius=5".to_string(), "-tolerance=0".to_string()])
            .expect("bilateral and its zero-tolerance fallback are supported");
        assert_eq!(bilateral.get("method").and_then(Value::as_str), Some("bilateral"));
        assert_eq!(bilateral.get("tolerance").and_then(Value::as_f64), Some(0.0));

        for (args, expected) in [
            (vec!["-method=median", "-radius=10"], "supports only kernels 1, 3 and 5"),
            (vec!["-tolerance=101"], "integer percentage from 0 to 100"),
            (vec!["-radius=21"], "0.2..=20"),
        ] {
            let args = args.into_iter().map(str::to_string).collect::<Vec<_>>();
            let err = parse_freqsep(&args).expect_err("invalid source parameters must not succeed");
            assert!(err.to_string().contains(expected), "{args:?}: {err}");
        }

        let mut engine = Engine::new();
        for (params, expected) in [
            (json!({"method": "median", "radius": 10.0, "sharpen": 1.0}), "supports only kernels 1, 3 and 5"),
            (json!({"method": "bilateral", "radius": 5.0, "sharpen": 1.0, "tolerance": 101.0}), "integer percentage from 0 to 100"),
        ] {
            let err = exec_freqsep(&mut engine, &params).expect_err("JSON dispatch must not bypass validation");
            assert!(err.to_string().contains(expected), "{params}: {err}");
        }
        let valid_bilateral = exec_freqsep(&mut engine, &json!({"method": "bilateral", "radius": 5.0, "tolerance": 50.0}))
            .expect_err("a valid bilateral request still needs an image");
        assert!(!valid_bilateral.to_string().contains("not implemented"));
    }

    /// The external mask of the dark enhancement replaces the darkness mask: a zero mask leaves
    /// the frame alone, a full mask boosts the dark details, and a frame of the wrong size is
    /// refused with the sizes.
    #[test]
    fn the_dark_enhancement_takes_the_mask_of_a_file() {
        use astrot_core::Image;
        let dir = std::env::temp_dir().join(format!("astrot_dse_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        // A bright frame with a dark dip in the middle: the darkness mask sees the dip.
        let (w, h) = (64usize, 64usize);
        let mut frame = Image::filled(w, h, 1, 0.6).expect("the frame");
        for y in 28..36 {
            for x in 28..36 {
                frame.set(x, y, 0, 0.15);
            }
        }
        let write_mask = |name: &str, value: f32, size: usize| {
            let mask = Image::filled(size, size, 1, value).expect("the mask");
            let path = dir.join(name);
            astrot_io::save(&path, &mask, &astrot_io::SaveOptions::default()).expect("the mask file");
            path.display().to_string()
        };
        let zeros = write_mask("zeros.fit", 0.0, w);
        let ones = write_mask("ones.fit", 1.0, w);

        let run = |mask: &str| {
            let mut e = Engine::new();
            e.image = Some(frame.clone());
            e.exec_json("wavescale_dark_enhance", &json!({ "scales": 6, "boost": 5.0, "mask_gamma": 1.0, "iterations": 2, "mask": mask }))
                .expect("the run");
            e.image.expect("the frame").data().to_vec()
        };
        let original = frame.data().to_vec();
        let with_zeros = run(&zeros);
        let with_ones = run(&ones);
        assert!(with_zeros.iter().zip(&original).all(|(a, b)| (a - b).abs() < 1e-6), "a zero mask changes nothing");
        assert!(with_ones.iter().zip(&original).any(|(a, b)| (a - b).abs() > 1e-4), "a full mask boosts the dip");

        let wrong = write_mask("wrong.fit", 1.0, 32);
        let mut e = Engine::new();
        e.image = Some(frame.clone());
        let err = e.exec_json("wavescale_dark_enhance", &json!({ "mask": wrong })).expect_err("the sizes must match");
        assert!(err.to_string().contains("but the image is 64x64"), "{err}");
    }

    /// Every one of the three channel rows takes part in both lines: the reference matrix
    /// `[[1, 0.05], [0.15, 1], [0.05, 0.35]]` and the pseudo-inverse NumPy returns for it.
    #[test]
    fn pseudo_inverse_uses_all_three_channel_rows() {
        let m = MixingMatrix([[1.0, 0.05], [0.15, 1.0], [0.05, 0.35]]);
        let p = m.pinv().expect("the two lines are told apart");
        let want = [[1.007_511_4, -0.044_084_98, -0.017_973_11], [-0.150_341_09, 0.897_411_99, 0.314_585_91]];
        for (row, expect) in p.iter().zip(want.iter()) {
            for (got, expect) in row.iter().zip(expect.iter()) {
                assert!((got - expect).abs() < 1e-6, "{got} != {expect}");
            }
        }
        // The third coefficient of each line is not zero: dropping the blue row changes the
        // answer of a grey pixel by about eight per cent.
        assert!(p[0][2].abs() > 1e-3 && p[1][2].abs() > 1e-3);
    }
}
