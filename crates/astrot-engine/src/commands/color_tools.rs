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
        boost: get_f(p, "boost", 5.0),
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

/// `_softstep` (selective_luma.py) on a float32 array: the edges are Python floats, cast to single
/// precision by NumPy, and so is the width of the step.
fn softstep(x: f32, edge0: f64, edge1: f64) -> f32 {
    let t = ((x - edge0 as f32) / (edge1 - edge0).max(1e-6) as f32).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `_lum_band_mask` for one sample: one inside the band of luminance, a feather of `smooth`
/// either side of it, nothing outside; `soft` replaces the boxcar with smooth shoulders. The band
/// edges are Python floats compared with a float32 array, so they are cast to single precision.
fn lum_band_mask(l: f32, lo: f64, hi: f64, smooth: f64, soft: bool, invert: bool) -> f32 {
    let (lo, hi) = (lo.clamp(0.0, 1.0), hi.clamp(0.0, 1.0));
    let (lo, hi) = if lo > hi { (hi, lo) } else { (lo, hi) };
    let s = smooth.max(0.0);
    let mask = if soft {
        let sw = if s > 1e-6 { s } else { 0.05 };
        let rise = if lo > 1e-6 { softstep(l, lo - sw, lo + sw) } else { 1.0 };
        let fall = if hi < 1.0 - 1e-6 { 1.0 - softstep(l, hi - sw, hi + sw) } else { 1.0 };
        rise * fall
    } else {
        let mut m = if l >= lo as f32 && l <= hi as f32 { 1.0f32 } else { 0.0 };
        if s > 1e-6 {
            if l >= (lo - s) as f32 && l < lo as f32 {
                m = m.max((l - (lo - s) as f32) / s as f32);
            }
            if l > hi as f32 && l <= (hi + s) as f32 {
                m = m.max(1.0 - (l - hi as f32) / s as f32);
            }
        }
        m
    };
    let mask = if invert { 1.0 - mask } else { mask };
    mask.clamp(0.0, 1.0)
}

/// `_band_contrast` for one sample: a sigmoid S curve anchored on the band, bowed above the
/// diagonal by a positive contrast and below it by a negative one, blended by the mask. The
/// sigmoid runs on float32 through `np.exp` (its AVX2 kernel); the anchors are Python floats.
fn band_contrast(v: f32, m: f32, con: f64, band_lo: f64, band_hi: f64) -> f32 {
    let span = band_hi - band_lo;
    if span < 1e-6 || con.abs() < 1e-4 {
        return v;
    }
    let k = con.abs() * 6.0;
    let s_neg = 1.0 / (1.0 + k.exp());
    let s_pos = 1.0 / (1.0 + (-k).exp());
    let s_rng = s_pos - s_neg;
    let t = (v - band_lo as f32) / span as f32;
    let u = 2.0 * t - 1.0;
    let raw = 1.0 / (1.0 + astrot_cv::npmath::exp_f32(-k as f32 * u));
    let e = (raw - s_neg as f32) / s_rng as f32;
    let anchored = if con > 0.0 { e } else { 2.0 * t - e };
    let result = anchored * span as f32 + band_lo as f32;
    (v * (1.0 - m) + result * m).clamp(0.0, 1.0)
}

fn parse_selective_lum(args: &[String]) -> Result<Value> {
    let mut p = json!({
        "lo": opt_num(args, "lo", 0.0)?,
        "hi": opt_num(args, "hi", 0.349)?,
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

/// `SelectiveLuminanceDialog._apply_fullres`: the frame clipped to [0, 1] (a mono one repeated
/// into three channels, so the result is a colour frame), the luminance band mask blurred by
/// `cv2.GaussianBlur`, then the CMY and RGB shifts, the luminance lift, the band contrast and the
/// chroma boost or the HSV saturation of eight-bit OpenCV, each clipped in turn.
fn exec_selective_lum(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    let get = |k: &str, d: f64| get_f(p, k, d);
    let (lo, hi) = (get("lo", 0.0), get("hi", 0.349));
    let (smooth, intensity) = (get("smooth", 0.05), get("intensity", 1.0));
    let blur = get("blur", 5.0) as i64;
    let soft = p.get("soft").and_then(Value::as_bool).unwrap_or(false);
    let invert = p.get("invert").and_then(Value::as_bool).unwrap_or(false);
    let chroma_mode = get_s(p, "mode", "chroma") == "chroma";
    let a: Vec<f64> = SEL_LUM_KEYS.iter().map(|k| get_f(p, k, 0.0)).collect();
    let (cyan, mag, yel, red, gre, blu, lum, chroma, sat, con) = (a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9]);
    let (w, h, n) = (img.width(), img.height(), img.pixel_count());
    let mono = img.channels() < 3;
    let plane = |c: usize| -> Vec<f32> {
        let src = img.planes().nth(if mono { 0 } else { c }).unwrap_or(&[]);
        crate::parx::map_collect(src, |v| v.clamp(0.0, 1.0))
    };
    let (r0, g0, b0) = (plane(0), plane(1), plane(2));
    // `_luminance01`: the clipped plane of a mono frame, the weighted sum of a colour one.
    let mut mask: Vec<f32> = crate::parx::collect_range(n, |i| {
        let l = if mono { r0[i] } else { 0.2989f32 * r0[i] + 0.5870f32 * g0[i] + 0.1140f32 * b0[i] };
        lum_band_mask(l, lo, hi, smooth, soft, invert)
    });
    if blur > 0 {
        let mut dst = vec![0.0f32; n];
        // `cv2.GaussianBlur` of OpenCV 4.12 (the build of the reference) on one plane.
        astrot_cv::smooth::gaussian_blur_plane_32f(&mask, &mut dst, w, h, 1, 0, blur as f64);
        mask = dst;
    }
    let (fi, fc, fm, fy) = (intensity as f32, -cyan as f32, -mag as f32, -yel as f32);
    let (fr, fg, fb, fl) = (red as f32, gre as f32, blu as f32, lum as f32);
    let extra = [lum, chroma, sat, con].iter().any(|x| x.abs() > 1e-6);
    let weight = |i: usize| (mask[i].clamp(0.0, 1.0) * fi).clamp(0.0, 1.0);
    let mut rgb: Vec<[f32; 3]> = crate::parx::collect_range(n, |i| {
        let m = weight(i);
        let mut o = [(r0[i] + fc * m).clamp(0.0, 1.0), (g0[i] + fm * m).clamp(0.0, 1.0), (b0[i] + fy * m).clamp(0.0, 1.0)];
        o = [(o[0] + fr * m).clamp(0.0, 1.0), (o[1] + fg * m).clamp(0.0, 1.0), (o[2] + fb * m).clamp(0.0, 1.0)];
        if extra {
            if lum.abs() > 0.0 {
                o = o.map(|v| (v + fl * m).clamp(0.0, 1.0));
            }
            if con.abs() > 0.0 {
                o = o.map(|v| band_contrast(v, m, con, lo, hi));
            }
            if chroma_mode && chroma.abs() > 0.0 {
                // `_apply_chroma_boost`
                let y = 0.2989f32 * o[0] + 0.5870f32 * o[1] + 0.1140f32 * o[2];
                let k = 1.0 + chroma as f32 * m;
                o = o.map(|v| (y + (v - y) * k).clamp(0.0, 1.0));
            }
        }
        o
    });
    if extra && !chroma_mode && sat.abs() > 0.0 {
        // The saturation of eight-bit HSV: `(x * 255 + 0.5).astype(uint8)`, RGB2HSV, S scaled by
        // `1 + sat * m` and truncated, HSV2RGB, back to float by 255.
        let mut hsv = vec![0u8; n * 3];
        crate::parx::chunks_mut_enum(&mut hsv[..], 3, |i, px| {
            let to8 = |v: f32| (v * 255.0 + 0.5) as u8;
            let o = rgb[i];
            let mut t = astrot_cv::hsv::bgr_to_hsv_8u(to8(o[0]), to8(o[1]), to8(o[2]));
            t[1] = (f32::from(t[1]) * (1.0 + sat as f32 * weight(i))).clamp(0.0, 255.0) as u8;
            px.copy_from_slice(&t);
        });
        let back = astrot_cv::hsv::hsv_to_rgb_8u(&hsv, w, h);
        crate::parx::each_mut_enum(&mut rgb[..], |i, o| {
            *o = [f32::from(back[i * 3]) / 255.0, f32::from(back[i * 3 + 1]) / 255.0, f32::from(back[i * 3 + 2]) / 255.0];
        });
    }
    let mut data = vec![0.0f32; 3 * n];
    for c in 0..3 {
        crate::parx::each_mut_enum(&mut data[c * n..(c + 1) * n], |i, v| *v = rgb[i][c].clamp(0.0, 1.0));
    }
    *img = img.with_data(w, h, 3, data)?;
    Ok(Outcome::msg(format!("Selective Luminance: band {lo:.3} to {hi:.3}, {} adjustment(s)", a.iter().filter(|v| v.abs() > 1e-6).count())))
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
        ("film_grain", "intensity") => 0.3,
        ("film_grain", "size") => 1.0,
        (_, _) => 0.0,
    }
}

/// Every slider the effects of the dialog read.
const FX_KEYS: [&str; 16] = [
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
    "intensity",
    "size",
];

/// `_luminance` (fx_module.py): the Rec. 709 weights of a colour pixel (float32 arrays times
/// Python floats), the sample itself on a mono frame.
fn fx_lum(planes: &[Vec<f32>], i: usize) -> f32 {
    if planes.len() >= 3 { 0.2126f32 * planes[0][i] + 0.7152f32 * planes[1][i] + 0.0722f32 * planes[2][i] } else { planes[0][i] }
}

/// `_gaussian`: `cv2.GaussianBlur` with the kernel of three sigmas each side (`k = 2 *
/// round(3 * sigma) + 1`, Python rounding) over the interleaved frame, so each plane takes the row
/// loops of its place in the row.
fn fx_blur(planes: &[Vec<f32>], w: usize, h: usize, sigma: f64) -> Vec<Vec<f32>> {
    let sigma = sigma.max(0.1);
    let k = ((2 * (3.0 * sigma).round_ties_even() as i64 + 1) | 1) as usize;
    let cn = planes.len();
    planes
        .iter()
        .enumerate()
        .map(|(c, p)| {
            let mut d = vec![0.0f32; w * h];
            astrot_cv::smooth::gaussian_blur_plane_32f_ksize(p, &mut d, w, h, cn, c, k, sigma);
            d
        })
        .collect()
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

/// `_recombine_luma`: a screen of two nearly equal images runs away in brightness, and this
/// pulls the result back towards the luminance the two layers had on average.
fn fx_recombine_luma(a: &[Vec<f32>], b: &[Vec<f32>], blended: &mut [Vec<f32>], n: usize, amount: f64) {
    if amount <= 0.001 {
        return;
    }
    let ratios: Vec<f32> = crate::parx::collect_range(n, |i| (0.5 * (fx_lum(a, i) + fx_lum(b, i))) / (fx_lum(blended, i) + 1e-6));
    let (keep, amt) = ((1.0 - amount) as f32, amount as f32);
    for plane in blended.iter_mut() {
        crate::parx::each_mut_enum(&mut plane[..n], |i, v| {
            let corrected = (*v * ratios[i]).clamp(0.0, 1.0);
            *v = *v * keep + corrected * amt;
        });
    }
}

/// `_hue_to_rgb`: `colorsys.hsv_to_rgb` at full saturation and value, in double precision, cast
/// to single.
fn fx_hue_to_rgb(hue_deg: f64) -> [f32; 3] {
    let h = hue_deg.rem_euclid(360.0) / 360.0;
    let i = (h * 6.0) as i64;
    let f = h * 6.0 - i as f64;
    let (v, p, q, t) = (1.0f64, 0.0f64, 1.0 - f, 1.0 - (1.0 - f));
    let rgb = match i % 6 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    };
    rgb.map(|c| c as f32)
}

/// `ndarray.std()` of a float32 array: the NumPy pairwise sums of the mean and of the squares.
fn fx_np_std(a: &[f32]) -> f32 {
    astrot_cv::fops::np_var(a).sqrt()
}

/// The FX of the reference suite, effect by effect (`fx_module.py`), on the frame through
/// `to_float01`. The grain is the seeded draw of `RandomState(42)`.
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
    let mono = !matches!(words::opt(args, "mono").map(str::to_ascii_lowercase).as_deref(), Some("no" | "false" | "0"));
    let map = p.as_object_mut().ok_or_else(|| Error::param("fx", "bad parameters"))?;
    map.insert("blend_mode".to_string(), json!(mode));
    map.insert("mono".to_string(), json!(mono));
    for k in FX_KEYS {
        map.insert((*k).to_string(), json!(opt_num(args, k, fx_default(&effect, k))?));
    }
    Ok(p)
}

fn exec_fx(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let img = e.image_mut()?;
    let (w, h, n) = (img.width(), img.height(), img.pixel_count());
    let effect = get_s(p, "effect", "orton_glow").to_string();
    let num = |k: &str| get_f(p, k, fx_default(&effect, k));
    let blend = match get_s(p, "blend_mode", "screen") {
        "soft_light" => fx_soft_light as fn(f32, f32) -> f32,
        "lighten" => fx_lighten,
        _ => fx_screen,
    };
    // `to_float01`: a float frame with samples outside [0, 1] is clipped.
    let mut src: Vec<Vec<f32>> = img.planes().map(<[f32]>::to_vec).collect();
    if src.iter().flatten().any(|v| !(0.0..=1.0).contains(v)) {
        for plane in &mut src {
            crate::parx::each_mut(&mut plane[..], |v| *v = v.clamp(0.0, 1.0));
        }
    }
    let ch = src.len();
    // `img * (1.0 - x) + layer * x` with x a Python float: both factors cast to single precision.
    let mix = |base: &mut [Vec<f32>], layer: &[Vec<f32>], x: f64| {
        let (keep, take) = ((1.0 - x) as f32, x as f32);
        for (b, l) in base.iter_mut().zip(layer) {
            crate::parx::each_mut_zip(&mut b[..], &l[..], |v, &t| *v = (*v * keep + t * take).clamp(0.0, 1.0));
        }
    };
    match effect.as_str() {
        "orton_glow" => {
            let opacity = num("opacity");
            if opacity >= 0.001 {
                let blurred = fx_blur(&src, w, h, num("blur_radius"));
                let gain = num("glow_brightness").max(0.01) as f32;
                let boosted: Vec<Vec<f32>> = blurred.iter().map(|p| crate::parx::map_collect(p, |v| (v * gain).clamp(0.0, 1.0))).collect();
                let mut blended: Vec<Vec<f32>> =
                    (0..ch).map(|c| crate::parx::collect_range(n, |i| blend(src[c][i], boosted[c][i]).clamp(0.0, 1.0))).collect();
                fx_recombine_luma(&src, &boosted, &mut blended, n, num("luma_recovery"));
                let protect = num("highlight_protect");
                if protect > 0.0 {
                    // The weight is a float32 array here: `opacity * (1 - protect * rolloff)`.
                    let (hp, op) = (protect as f32, opacity as f32);
                    let eff: Vec<f32> = crate::parx::collect_range(n, |i| {
                        let rolloff = ((fx_lum(&src, i) - 0.7f32) / 0.3f32).clamp(0.0, 1.0);
                        op * (1.0 - hp * rolloff)
                    });
                    for (b, l) in src.iter_mut().zip(&blended) {
                        crate::parx::each_mut_enum(&mut b[..n], |i, v| *v = (*v * (1.0 - eff[i]) + l[i] * eff[i]).clamp(0.0, 1.0));
                    }
                } else {
                    mix(&mut src, &blended, opacity);
                }
            }
        }
        "soft_focus" => {
            let opacity = num("opacity");
            if opacity >= 0.001 {
                let blurred = fx_blur(&src, w, h, num("blur_radius"));
                mix(&mut src, &blurred, opacity);
            }
        }
        "bloom" => {
            let opacity = num("opacity");
            if opacity >= 0.001 {
                let threshold = num("threshold");
                let (thr, scale) = (threshold as f32, (1.0 - threshold).max(1e-3) as f32);
                let mask: Vec<f32> = crate::parx::collect_range(n, |i| ((fx_lum(&src, i) - thr) / scale).clamp(0.0, 1.0));
                let highlights: Vec<Vec<f32>> = src.iter().map(|p| crate::parx::collect_range(n, |i| p[i] * mask[i])).collect();
                let blurred = fx_blur(&highlights, w, h, num("blur_radius"));
                let gain = num("brightness").max(0.01) as f32;
                let boosted: Vec<Vec<f32>> = blurred.iter().map(|p| crate::parx::map_collect(p, |v| (v * gain).clamp(0.0, 1.0))).collect();
                let mut composite: Vec<Vec<f32>> =
                    (0..ch).map(|c| crate::parx::collect_range(n, |i| fx_screen(src[c][i], boosted[c][i]).clamp(0.0, 1.0))).collect();
                fx_recombine_luma(&src, &boosted, &mut composite, n, num("luma_recovery"));
                mix(&mut src, &composite, opacity);
            }
        }
        "vignette" => {
            let amount = num("amount");
            if amount >= 0.001 {
                // `np.mgrid` gives integers, so the whole falloff runs in double precision.
                let (radius, softness) = (num("radius"), num("softness"));
                let lo = (radius - softness).max(1e-3);
                let hi = (radius + softness).max(lo + 1e-3);
                let (cy, cx) = ((h as f64 - 1.0) / 2.0, (w as f64 - 1.0) / 2.0);
                let vig: Vec<f64> = crate::parx::collect_range(n, |i| {
                    let (y, x) = ((i / w) as f64, (i % w) as f64);
                    let ny = (y - cy) / cy.max(1e-6);
                    let nx = (x - cx) / cx.max(1e-6);
                    let t = (((nx * nx + ny * ny).sqrt() - lo) / (hi - lo)).clamp(0.0, 1.0);
                    1.0 - amount * t
                });
                for plane in &mut src {
                    crate::parx::each_mut_enum(&mut plane[..n], |i, v| *v = (f64::from(*v) * vig[i]).clamp(0.0, 1.0) as f32);
                }
            }
        }
        "film_grain" => {
            let intensity = num("intensity");
            if intensity >= 0.001 {
                let size = num("size");
                let mono = p.get("mono").and_then(Value::as_bool).unwrap_or(true) || ch == 1;
                let mut rng = astrot_cv::nprandom::RandomState::new(42);
                let sigma = size.max(0.3);
                let k = ((2 * (3.0 * sigma).round_ties_even() as i64 + 1) | 1) as usize;
                let blur1 = |plane: &[f32]| {
                    let mut d = vec![0.0f32; n];
                    astrot_cv::smooth::gaussian_blur_plane_32f_ksize(plane, &mut d, w, h, 1, 0, k, sigma);
                    d
                };
                // The noise of each channel, from the draw of NumPy in C order.
                let noise: Vec<Vec<f32>> = if mono {
                    let mut z: Vec<f32> = rng.normal(0.0, 1.0, n).into_iter().map(|v| v as f32).collect();
                    if size > 0.01 {
                        z = blur1(&z);
                        let d = fx_np_std(&z) + 1e-6;
                        crate::parx::each_mut(&mut z[..], |v| *v /= d);
                    }
                    vec![z; ch]
                } else {
                    let draw: Vec<f32> = rng.normal(0.0, 1.0, n * 3).into_iter().map(|v| v as f32).collect();
                    let mut planes: Vec<Vec<f32>> = (0..3).map(|c| crate::parx::collect_range(n, |i| draw[i * 3 + c])).collect();
                    if size > 0.01 {
                        planes = planes.iter().map(|p| blur1(p)).collect();
                        // The deviation of the whole (h, w, 3) array, read in its interleaved order.
                        let inter: Vec<f32> = crate::parx::collect_range(n * 3, |j| planes[j % 3][j / 3]);
                        let d = fx_np_std(&inter) + 1e-6;
                        for p in &mut planes {
                            crate::parx::each_mut(&mut p[..], |v| *v /= d);
                        }
                    }
                    planes
                };
                // The draw fills the rows from the top (C order of the shown frame): a frame held
                // bottom up takes the rows of the noise turned over.
                let noise: Vec<Vec<f32>> = if img.meta.display_top_down {
                    noise
                } else {
                    noise.iter().map(|z| (0..h).rev().flat_map(|r| z[r * w..(r + 1) * w].iter().copied()).collect()).collect()
                };
                let gain = intensity as f32;
                for (plane, z) in src.iter_mut().zip(&noise) {
                    crate::parx::each_mut_zip(&mut plane[..], &z[..], |v, &g| *v = (*v + g * gain * 0.15f32).clamp(0.0, 1.0));
                }
            }
        }
        "split_tone" => {
            let strength = num("strength");
            if strength >= 0.001 && ch >= 3 {
                let shadow = fx_hue_to_rgb(num("shadow_hue"));
                let highlight = fx_hue_to_rgb(num("highlight_hue"));
                let shift = (num("balance") * 0.5) as f32;
                let (keep, take) = ((1.0 - strength) as f32, strength as f32);
                let w_hi: Vec<f32> = crate::parx::collect_range(n, |i| (fx_lum(&src, i) + shift).clamp(0.0, 1.0));
                for (c, plane) in src.iter_mut().enumerate().take(3) {
                    crate::parx::each_mut_enum(&mut plane[..n], |i, v| {
                        let tint = (1.0 - w_hi[i]) * shadow[c] + w_hi[i] * highlight[c];
                        *v = (*v * keep + (*v * 2.0 * tint).clamp(0.0, 1.0) * take).clamp(0.0, 1.0);
                    });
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
}
