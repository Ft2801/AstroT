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
// This file is derived from VeraLux StarComposer version 2.1.1
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! VeraLux StarComposer: `process_star_pipeline` (the micro-blur, the adaptive anchor, the
//! rational tone mapping with its toe, the hybrid scalar / vector engine with the shadow
//! convergence, the large structure rejection, the optical healing and the reduction) and the
//! composition of the stars over the starless image (screen or add). The image the tool runs on
//! is the star mask; the result replaces it, as the script loads the starless frame (or the mask)
//! as the template of its result.

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use super::np;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The `SENSOR_PROFILES` of StarComposer, in the order of the script.
pub const SENSOR_PROFILES: &[(&str, [f64; 3])] = &[
    ("Rec.709 (Recommended)", [0.2126, 0.7152, 0.0722]),
    ("Sony IMX571 (ASI2600/QHY268)", [0.2944, 0.5021, 0.2035]),
    ("Sony IMX533 (ASI533)", [0.2910, 0.5072, 0.2018]),
    ("Sony IMX455 (ASI6200/QHY600)", [0.2987, 0.5001, 0.2013]),
    ("Sony IMX410 (ASI2400)", [0.3015, 0.5050, 0.1935]),
    ("Sony IMX269 (Altair/ToupTek)", [0.3040, 0.5010, 0.1950]),
    ("Sony IMX294 (ASI294)", [0.3068, 0.5008, 0.1925]),
    ("Sony IMX676 (ASI676)", [0.2880, 0.5100, 0.2020]),
    ("Sony IMX183 (ASI183)", [0.2967, 0.4983, 0.2050]),
    ("Sony IMX178 (ASI178)", [0.2346, 0.5206, 0.2448]),
    ("Sony IMX224 (ASI224)", [0.3402, 0.4765, 0.1833]),
    ("Sony IMX585 (ASI585) - STARVIS 2", [0.3431, 0.4822, 0.1747]),
    ("Sony IMX662 (ASI662) - STARVIS 2", [0.3430, 0.4821, 0.1749]),
    ("Sony IMX678 (ASI678) - STARVIS 2", [0.3426, 0.4825, 0.1750]),
    ("Sony IMX715 (ASI715) - STARVIS 2", [0.3410, 0.4840, 0.1750]),
    ("Sony IMX462 (ASI462)", [0.3333, 0.4866, 0.1801]),
    ("Sony IMX482 (ASI482)", [0.3150, 0.4950, 0.1900]),
    ("Panasonic MN34230 (ASI1600/QHY163)", [0.2650, 0.5250, 0.2100]),
    ("Canon EOS (Modern - 60D/600D/500D)", [0.2600, 0.5200, 0.2200]),
    ("Canon EOS (Legacy - 300D/40D/20D)", [0.2450, 0.5350, 0.2200]),
    ("Nikon DSLR (Modern - D5100/D7200)", [0.2650, 0.5100, 0.2250]),
    ("Nikon DSLR (Legacy - D3/D300/D90)", [0.2500, 0.5300, 0.2200]),
    ("Fujifilm X-Trans 5 HR", [0.2800, 0.5100, 0.2100]),
    ("ZWO Seestar S50", [0.3333, 0.4866, 0.1801]),
    ("ZWO Seestar S30", [0.2928, 0.5053, 0.2019]),
    ("Narrowband HOO", [0.5000, 0.2500, 0.2500]),
    ("Narrowband SHO", [0.3333, 0.3400, 0.3267]),
];

fn profile_weights(name: &str) -> [f64; 3] {
    let low = name.trim().to_ascii_lowercase();
    SENSOR_PROFILES
        .iter()
        .find(|(n, _)| n.to_ascii_lowercase() == low)
        .or_else(|| SENSOR_PROFILES.iter().find(|(n, _)| !low.is_empty() && n.to_ascii_lowercase().starts_with(&low)))
        .map_or(SENSOR_PROFILES[0].1, |(_, w)| *w)
}

/// The controls of the window, in the units of its labels.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StarComposerParams {
    /// The starless image the stars are composed over (empty: the stars alone).
    #[serde(deserialize_with = "crate::commands::de_null_string")]
    pub starless: String,
    /// Star Intensity (Log D), 1 .. 21.
    pub log_d: f64,
    /// Profile Hardness (b), 1 .. 100.
    pub b_hardness: f64,
    /// Color Grip (Blend), percent.
    pub color_grip: f64,
    /// Shadow Conv (Hide Artifacts), 0 .. 3.
    pub shadow_convergence: f64,
    /// Core Rejection (LSR), percent.
    pub lsr: f64,
    /// Reduction (Erosion), percent.
    pub reduction: f64,
    /// Optical Healing (Halos), 0 .. 20.
    pub healing: i64,
    pub adaptive_anchor: bool,
    /// Screen blend (Soft); off: linear add.
    pub screen: bool,
    pub sensor_profile: String,
}

impl Default for StarComposerParams {
    fn default() -> Self {
        Self {
            starless: String::new(),
            log_d: 1.0,
            b_hardness: 50.0,
            color_grip: 50.0,
            shadow_convergence: 0.0,
            lsr: 0.0,
            reduction: 0.0,
            healing: 0,
            adaptive_anchor: true,
            screen: true,
            sensor_profile: SENSOR_PROFILES[0].0.into(),
        }
    }
}

pub(crate) fn parse_starcomposer(args: &[String]) -> Result<Value> {
    let mut p = StarComposerParams::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-starless=") {
            p.starless = v.into();
        } else if let Some(v) = a.strip_prefix("-log_d=") {
            p.log_d = words::num(v, "log_d")?;
        } else if let Some(v) = a.strip_prefix("-b=") {
            p.b_hardness = words::num(v, "b")?;
        } else if let Some(v) = a.strip_prefix("-grip=") {
            p.color_grip = words::num(v, "grip")?;
        } else if let Some(v) = a.strip_prefix("-shadow=") {
            p.shadow_convergence = words::num(v, "shadow")?;
        } else if let Some(v) = a.strip_prefix("-lsr=") {
            p.lsr = words::num(v, "lsr")?;
        } else if let Some(v) = a.strip_prefix("-reduction=") {
            p.reduction = words::num(v, "reduction")?;
        } else if let Some(v) = a.strip_prefix("-healing=") {
            p.healing = words::num(v, "healing")?.round() as i64;
        } else if let Some(v) = a.strip_prefix("-space=") {
            p.sensor_profile = v.replace('_', " ");
        } else if a == "-noadaptive" {
            p.adaptive_anchor = false;
        } else if a == "-add" {
            p.screen = false;
        } else {
            return Err(Error::param("veralux_starcomposer", format!("unknown option `{a}`")));
        }
    }
    ser(&p)
}

/// The `normalize_input` of StarComposer on a floating point frame.
fn normalize_input(planes: &mut [Vec<f32>]) {
    let max = planes.iter().flatten().copied().fold(f32::NEG_INFINITY, f32::max);
    for p in planes.iter_mut() {
        crate::parx::each_mut(p, |v| {
            if v.is_nan() || *v == f32::NEG_INFINITY {
                *v = 0.0;
            } else if *v == f32::INFINITY {
                *v = 1.0;
            }
        });
    }
    let max = f64::from(max);
    if max > 1.0 + 1e-5 {
        let div = if max <= 65535.0 { 65535.0f32 } else { max as f32 };
        for p in planes.iter_mut() {
            crate::parx::each_mut(p, |v| *v /= div);
        }
    } else {
        for p in planes.iter_mut() {
            crate::parx::each_mut(p, |v| *v = v.clamp(0.0, 1.0));
        }
    }
}

/// `load_fits`: the frame as three planes (a mono frame repeated) normalized.
fn rgb_planes(img: &Image) -> Vec<Vec<f32>> {
    let n = img.width() * img.height();
    let mut planes: Vec<Vec<f32>> = if img.channels() >= 3 {
        (0..3).map(|k| img.data()[k * n..(k + 1) * n].to_vec()).collect()
    } else {
        vec![img.data()[..n].to_vec(); 3]
    };
    normalize_input(&mut planes);
    planes
}

/// `VeraLuxCore.calculate_anchor_adaptive` of StarComposer: the 5th percentile of the lit
/// luminance samples, none when fewer than 5 % of them are lit.
fn calculate_anchor_adaptive(planes: &[Vec<f32>], weights: [f64; 3]) -> f32 {
    let stride = ((planes.len() * planes[0].len()) / 1_000_000).max(1);
    let l = super::hypermetric::luminance(&planes[0], &planes[1], &planes[2], weights);
    let sample = np::strided(&l, stride);
    let valid: Vec<f32> = sample.iter().copied().filter(|v| *v > 0.0).collect();
    if valid.is_empty() {
        return 0.0;
    }
    if (valid.len() as f64 / sample.len() as f64) < 0.05 {
        return 0.0;
    }
    np::percentile32(&valid, 5.0).max(0.0)
}

/// `VeraLuxCore.rational_tonemap`: the toe `x / (x + t (1 - x))` shaped by the hardness, then
/// `k x / ((k - 1) x + 1)` with `k = 3 ** ((LogD - 1) / 2)`.
fn rational_tonemap(data: &[f32], d: f64, b: f64) -> Vec<f32> {
    let d = d.max(1e-12);
    let b = b.max(0.1);
    let sf = ((d.log10() - 1.0) / 2.0).clamp(0.0, 12.0);
    let k = 3.0f64.powf(sf);
    let u = ((b - 50.0) / 50.0).clamp(-1.5, 1.5);
    let s = u * u * u;
    let t = (1.0 + 0.60 * s).max(1e-3);
    let (t32, k32, km1) = (t as f32, k as f32, (k - 1.0) as f32);
    crate::parx::map_collect(data, |v| {
        let x = v.clamp(0.0, 1.0);
        let denom = (x + t32 * (1.0 - x)).max(1e-9f32);
        let xn = (x / denom).clamp(0.0, 1.0);
        let den = km1 * xn + 1.0;
        ((k32 * xn) / den).clamp(0.0, 1.0)
    })
}

/// `apply_large_structure_rejection`: the image less a Gaussian low pass 1/15 of its short side.
fn large_structure_rejection(planes: &mut [Vec<f32>], w: usize, h: usize, intensity: f64) {
    let mut k = (w.min(h) as f64 / 15.0) as usize;
    if k % 2 == 0 {
        k += 1;
    }
    let k = k.max(3);
    let (keep, take) = ((1.0 - intensity) as f32, intensity as f32);
    let mut low = vec![0f32; w * h];
    for (c, p) in planes.iter_mut().enumerate() {
        astrot_cv::smooth::gaussian_blur_plane_32f_ksize(p, &mut low, w, h, 3, c, k, 0.0);
        crate::parx::each_mut_zip(p, &low, |v, l| {
            let high = (*v - *l).max(0.0);
            *v = *v * keep + high * take;
        });
    }
}

/// `apply_optical_healing`: the chrominance of YCrCb blurred over `2 * strength + 1` pixels.
fn optical_healing(planes: &mut [Vec<f32>], w: usize, h: usize, strength: i64) {
    let n = w * h;
    let mut hwc = vec![0f32; n * 3];
    let (p0, p1, p2) = (planes[0].as_slice(), planes[1].as_slice(), planes[2].as_slice());
    crate::parx::chunks_exact_mut_enum(&mut hwc, 3, |i, px| {
        px[0] = p0[i];
        px[1] = p1[i];
        px[2] = p2[i];
    });
    let mut ycc = astrot_cv::ocv::rgb_to_ycrcb_f32(&hwc, w, h);
    let mut ksize = (strength * 2 + 1) as usize;
    if ksize % 2 == 0 {
        ksize += 1;
    }
    let mut plane = vec![0f32; n];
    let mut out = vec![0f32; n];
    for c in 1..3 {
        crate::parx::each_mut_enum(&mut plane[..], |i, slot| {
            *slot = ycc[i * 3 + c];
        });
        astrot_cv::smooth::gaussian_blur_plane_32f_ksize(&plane, &mut out, w, h, 1, 0, ksize, 0.0);
        crate::parx::chunks_exact_mut_enum(&mut ycc, 3, |i, px| {
            px[c] = out[i];
        });
    }
    let rgb = astrot_cv::ocv::ycrcb_to_rgb_f32(&ycc, w, h);
    let [r, g, b] = planes else { return };
    crate::parx::each_mut_enum3(r, g, b, |i, rv, gv, bv| {
        *rv = rgb[i * 3];
        *gv = rgb[i * 3 + 1];
        *bv = rgb[i * 3 + 2];
    });
}

/// `apply_star_reduction`: a blend with the erosion by a 3 x 3 (below 0.5) or 5 x 5 ellipse.
fn star_reduction(planes: &mut [Vec<f32>], w: usize, h: usize, intensity: f64) {
    let k = if intensity < 0.5 { 3 } else { 5 };
    let (keep, take) = ((1.0 - intensity) as f32, intensity as f32);
    let mut eroded = vec![0f32; w * h];
    for p in planes.iter_mut() {
        astrot_cv::morph::morph_32f(p, &mut eroded, w, h, 1, k, 1, true);
        crate::parx::each_mut_zip(p, &eroded, |v, e| {
            *v = *v * keep + *e * take;
        });
    }
}

/// `process_star_pipeline` with the values the window hands it.
#[allow(clippy::too_many_arguments)]
fn star_pipeline(
    mut img: Vec<Vec<f32>>,
    w: usize,
    h: usize,
    log_d: f64,
    b: f64,
    grip: f64,
    shadow: f64,
    reduction: f64,
    healing: i64,
    lsr: f64,
    weights: [f64; 3],
    adaptive: bool,
) -> Vec<Vec<f32>> {
    normalize_input(&mut img);
    for p in img.iter_mut() {
        crate::parx::each_mut(p, |v| *v = v.clamp(0.0, 1.0));
    }
    // TRANSITION SMOOTHING: cv2.GaussianBlur(img_hwc, (0, 0), 0.5).
    let mut smooth_buf = vec![0f32; w * h];
    for (c, p) in img.iter_mut().enumerate() {
        astrot_cv::smooth::gaussian_blur_plane_32f(p, &mut smooth_buf, w, h, 3, c, 0.5);
        std::mem::swap(p, &mut smooth_buf);
    }
    let anchor = if adaptive { calculate_anchor_adaptive(&img, weights) } else { 0.0 };
    let anchored: Vec<Vec<f32>> = img.iter().map(|p| crate::parx::map_collect(p, |v| (*v - anchor).max(0.0))).collect();
    let d_val = 10f64.powf(log_d);
    let scalar: Vec<Vec<f32>> = anchored.iter().map(|p| rational_tonemap(p, d_val, b)).collect();
    let mut final_: Vec<Vec<f32>> = if grip > 0.001 {
        let l = super::hypermetric::luminance(&anchored[0], &anchored[1], &anchored[2], weights);
        let l_str = rational_tonemap(&l, d_val, b);
        let vector: Vec<Vec<f32>> = anchored
            .iter()
            .map(|a| crate::parx::collect_range(a.len(), |i| (l_str[i] * (a[i] / (l[i] + 1e-9f32))).clamp(0.0, 1.0)))
            .collect();
        let g = grip as f32;
        let grip_map: Vec<f32> = if shadow > 0.01 {
            let l_ref = super::hypermetric::luminance(&scalar[0], &scalar[1], &scalar[2], weights);
            crate::parx::map_collect(&l_ref, |v| g * v.powf(shadow as f32))
        } else {
            vec![g; w * h]
        };
        (0..3)
            .map(|c| {
                let (vc, sc) = (&vector[c], &scalar[c]);
                crate::parx::collect_range(w * h, |i| (vc[i] * grip_map[i] + sc[i] * (1.0 - grip_map[i])).clamp(0.0, 1.0))
            })
            .collect()
    } else {
        scalar
    };
    if lsr > 0.0 {
        large_structure_rejection(&mut final_, w, h, lsr);
    }
    if healing > 0 {
        optical_healing(&mut final_, w, h, healing);
    }
    if reduction > 0.0 {
        star_reduction(&mut final_, w, h, reduction);
    }
    final_
}

/// The stars of `mask` composed over `starless` (screen or add); `None` composes nothing.
pub fn compose(mask: &Image, starless: Option<&Image>, p: &StarComposerParams) -> Result<Image> {
    let (w, h) = (mask.width(), mask.height());
    let stars = star_pipeline(
        rgb_planes(mask),
        w,
        h,
        p.log_d,
        p.b_hardness,
        p.color_grip / 100.0,
        p.shadow_convergence,
        p.reduction / 100.0,
        p.healing,
        p.lsr / 100.0,
        profile_weights(&p.sensor_profile),
        p.adaptive_anchor,
    );
    let (ow, oh, planes) = match starless {
        None => (w, h, stars),
        Some(sl) => {
            let base = rgb_planes(sl);
            let slw = sl.width();
            let (ow, oh) = (w.min(slw), h.min(sl.height()));
            let screen = p.screen;
            let mut out = vec![vec![0f32; ow * oh]; 3];
            for c in 0..3 {
                let (bc, sc) = (&base[c], &stars[c]);
                crate::parx::chunks_exact_mut_enum(&mut out[c], ow, |y, row| {
                    let bs = &bc[y * slw..y * slw + ow];
                    let ss = &sc[y * w..y * w + ow];
                    for x in 0..ow {
                        let (s, t) = (bs[x], ss[x]);
                        row[x] = if screen { 1.0 - (1.0 - s) * (1.0 - t) } else { (s + t).clamp(0.0, 1.0) };
                    }
                });
            }
            (ow, oh, out)
        }
    };
    let template = starless.unwrap_or(mask);
    template.with_data(ow, oh, 3, planes.concat())
}

fn load_aux(e: &Engine, f: &str) -> Result<Image> {
    let mut path = e.resolve(f);
    if !path.is_file() {
        path = e.resolve(&format!("{f}.{}", e.fits_ext));
    }
    astrot_io::load(&path)
}

pub(crate) fn exec_starcomposer(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: StarComposerParams = de(p)?;
    let starless = if params.starless.trim().is_empty() { None } else { Some(load_aux(e, params.starless.trim())?) };
    let out = compose(e.image()?, starless.as_ref(), &params)?;
    *e.image_mut()? = out;
    let mut messages = vec![format!(
        "VeraLux StarComposer applied: Log D {:.2}, b {:.1}, grip {:.0}%",
        params.log_d, params.b_hardness, params.color_grip
    )];
    if starless.is_some() {
        messages.push(if params.screen {
            "Stars composed over the starless base (screen blend).".into()
        } else {
            "Stars composed over the starless base (linear add).".into()
        });
    }
    Ok(Outcome { messages, ..Outcome::default() })
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_starcomposer",
        aliases: &["starcomposer"],
        usage: "veralux_starcomposer [-starless=file] [-log_d=1.0] [-b=50] [-grip=50] [-shadow=0] [-lsr=0] [-reduction=0] [-healing=0] [-space=Rec.709] [-noadaptive] [-add]",
        summary: "VeraLux StarComposer: star mask stretching with rational tone mapping and composition over the starless image",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_starcomposer,
        exec: exec_starcomposer,
        params: &[],
    }
}
