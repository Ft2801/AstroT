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
// This file is derived from VeraLux Vectra version 1.0.3
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! VeraLux Vectra: `VectraCore.process_vectors`, the LCH vector grading. The image goes to Lab
//! (the sRGB D65 matrix and the CIE function of the script), the hue of each of the six vectors
//! is turned and its chroma boosted with a Gaussian weight of 30 degrees, gated by the Shadow
//! Authority signal mask, the energy star protection of a two-scale a trous transform and the
//! relative chroma, and the image comes back with its original luminance.

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use super::np;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// The six vectors with their slider values: hue shift in degrees, saturation in percent.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VectraParams {
    /// Shadow Authority, 0 .. 100.
    pub shadow_auth: i64,
    /// White Star Integrity (Energy Protection).
    pub protect_stars: bool,
    pub hue_red: i64,
    pub sat_red: i64,
    pub hue_green: i64,
    pub sat_green: i64,
    pub hue_blue: i64,
    pub sat_blue: i64,
    pub hue_cyan: i64,
    pub sat_cyan: i64,
    pub hue_magenta: i64,
    pub sat_magenta: i64,
    pub hue_yellow: i64,
    pub sat_yellow: i64,
}

impl Default for VectraParams {
    fn default() -> Self {
        Self {
            shadow_auth: 0,
            protect_stars: true,
            hue_red: 0,
            sat_red: 0,
            hue_green: 0,
            sat_green: 0,
            hue_blue: 0,
            sat_blue: 0,
            hue_cyan: 0,
            sat_cyan: 0,
            hue_magenta: 0,
            sat_magenta: 0,
            hue_yellow: 0,
            sat_yellow: 0,
        }
    }
}

pub(crate) fn parse_vectra(args: &[String]) -> Result<Value> {
    let mut p = VectraParams::default();
    for a in args {
        let int = |v: &str, name: &str| -> Result<i64> { Ok(words::num(v, name)?.round() as i64) };
        if let Some(v) = a.strip_prefix("-shadow_auth=") {
            p.shadow_auth = int(v, "shadow_auth")?;
        } else if a == "-no_stars" {
            p.protect_stars = false;
        } else if let Some((k, v)) = a.strip_prefix('-').and_then(|s| s.split_once('=')) {
            let slot = match k {
                "h_red" => &mut p.hue_red,
                "s_red" => &mut p.sat_red,
                "h_green" => &mut p.hue_green,
                "s_green" => &mut p.sat_green,
                "h_blue" => &mut p.hue_blue,
                "s_blue" => &mut p.sat_blue,
                "h_cyan" => &mut p.hue_cyan,
                "s_cyan" => &mut p.sat_cyan,
                "h_magenta" => &mut p.hue_magenta,
                "s_magenta" => &mut p.sat_magenta,
                "h_yellow" => &mut p.hue_yellow,
                "s_yellow" => &mut p.sat_yellow,
                _ => return Err(Error::param("veralux_vectra", format!("unknown option `{a}`"))),
            };
            *slot = int(v, k)?;
        } else {
            return Err(Error::param("veralux_vectra", format!("unknown option `{a}`")));
        }
    }
    ser(&p)
}

// The sRGB matrices of the script, kept digit for digit.
#[allow(clippy::excessive_precision)]
const M: [[f32; 3]; 3] = [[0.4124564, 0.3575761, 0.1804375], [0.2126729, 0.7151522, 0.0721750], [0.0193339, 0.1191920, 0.9503041]];
#[allow(clippy::excessive_precision)]
const M_INV: [[f32; 3]; 3] = [[3.2404542, -1.5371385, -0.4985314], [-0.9692660, 1.8760108, 0.0415560], [0.0556434, -0.2040259, 1.0572252]];
const DELTA: f64 = 6.0 / 29.0;

/// `VectraCore.normalize_input` of a floating point frame.
fn normalize_input(planes: &mut [Vec<f32>]) {
    let max = f64::from(planes.iter().flatten().copied().fold(f32::NEG_INFINITY, f32::max));
    if max <= 1.0 + 1e-5 {
        return;
    }
    let div = if max > 256.0 { 65535.0f32 } else { (max + 1e-12) as f32 };
    for p in planes.iter_mut() {
        crate::parx::each_mut(p, |v| *v /= div);
    }
}

/// `VectraCore.rgb_to_lab` of one pixel.
fn rgb_to_lab(r: f32, g: f32, b: f32) -> [f32; 3] {
    let (r, g, b) = (r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
    let [x, y, z] = np::matmul3(r, g, b, &M);
    let (x, z) = (x / 0.95047f32, z / 1.08883f32);
    let (thr, slope, off) = (DELTA.powi(3) as f32, (3.0 * DELTA * DELTA) as f32, (4.0f64 / 29.0) as f32);
    let f = |t: f32| if t > thr { t.cbrt() } else { t / slope + off };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// `VectraCore.lab_to_rgb` of one pixel.
fn lab_to_rgb(l: f32, a: f32, b: f32) -> [f32; 3] {
    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;
    let (d, slope, off) = (DELTA as f32, (3.0 * DELTA * DELTA) as f32, (4.0f64 / 29.0) as f32);
    let finv = |t: f32| if t > d { t.powf(3.0) } else { slope * (t - off) };
    let (x, y, z) = (0.95047f32 * finv(fx), finv(fy), 1.08883f32 * finv(fz));
    let rgb = np::matmul3(x, y, z, &M_INV);
    [rgb[0].clamp(0.0, 1.0), rgb[1].clamp(0.0, 1.0), rgb[2].clamp(0.0, 1.0)]
}

/// The 3 x 3 box of `np.ones((3, 3)) / 9.0`, in the order NumPy walks it.
fn box3() -> Vec<(i64, i64, f64)> {
    let mut taps = Vec::with_capacity(9);
    for dy in -1..=1 {
        for dx in -1..=1 {
            taps.push((dy, dx, 1.0 / 9.0));
        }
    }
    taps
}

/// `VectraCore.compute_signal_mask`: 0 on the background, 1 on the signal (Shadow Authority).
fn signal_mask(l: &[f32], w: usize, h: usize, threshold_sigma: f64) -> Vec<f32> {
    let mut l_norm: Vec<f32> = crate::parx::map_collect(l, |v| v / 100.0);
    let median = np::median32(&l_norm);
    let dev: Vec<f32> = crate::parx::map_collect(&l_norm, |v| (v - median).abs());
    let mad = np::median32(&dev);
    drop(dev);
    let sigma32 = 1.4826f32 * mad;
    // `sigma` is a NumPy single precision value, or the Python float 1e-6 when it is smaller.
    let (noise_floor, den) = if sigma32 < 1e-6f32 {
        (np::percentile32(&l_norm, 25.0) + (threshold_sigma * 1e-6) as f32, (2.0 * 1e-6 + 1e-9) as f32)
    } else {
        (np::percentile32(&l_norm, 25.0) + threshold_sigma as f32 * sigma32, 2.0 * sigma32 + 1e-9f32)
    };
    crate::parx::each_mut(&mut l_norm[..], |v| *v = ((*v - noise_floor) / den).clamp(0.0, 1.0));
    np::ndimage_convolve(&l_norm, w, h, &box3())
}

/// `VectraCore.compute_star_protection`: one less the energy of the first two scales of the
/// a trous transform with the B3 kernel.
fn star_protection(l: &[f32], w: usize, h: usize) -> Vec<f32> {
    let kernel = [1.0f32 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];
    let mut current = l.to_vec();
    let mut planes = Vec::with_capacity(2);
    for s in 0..2 {
        let step = 1i64 << s;
        let row: Vec<(i64, i64, f64)> = kernel.iter().enumerate().map(|(i, k)| (0, (i as i64 - 2) * step, f64::from(*k))).collect();
        let col: Vec<(i64, i64, f64)> = kernel.iter().enumerate().map(|(i, k)| ((i as i64 - 2) * step, 0, f64::from(*k))).collect();
        let tmp = np::ndimage_convolve(&current, w, h, &row);
        let smooth = np::ndimage_convolve(&tmp, w, h, &col);
        let mut diff = current;
        crate::parx::each_mut_zip(&mut diff, &smooth, |c, s| *c -= *s);
        planes.push(diff);
        current = smooth;
    }
    let (p0, p1) = (&planes[0], &planes[1]);
    crate::parx::collect_range(p0.len(), |i| {
        let star = ((p0[i].abs() + p1[i].abs() - 1.5) * 0.5).clamp(0.0, 1.0);
        (1.0 - star).clamp(0.0, 1.0)
    })
}

/// `VectraCore.process_vectors` of planar RGB data.
pub fn process_vectors(planes: &[Vec<f32>], w: usize, h: usize, p: &VectraParams) -> Vec<Vec<f32>> {
    let n = w * h;
    let mut lab_l = vec![0f32; n];
    let mut chroma = vec![0f32; n];
    let mut hue = vec![0f32; n];
    let deg = 180.0f32 / std::f32::consts::PI;
    let (pr, pg, pb) = (planes[0].as_slice(), planes[1].as_slice(), planes[2].as_slice());
    crate::parx::each_mut_enum3(&mut lab_l, &mut chroma, &mut hue, |i, lv, cv, hv| {
        let [l, a, b] = rgb_to_lab(pr[i], pg[i], pb[i]);
        *lv = l;
        *cv = (a * a + b * b).sqrt();
        // np.degrees(np.arctan2(b, a)) % 360.0 (npy_divmodf).
        let d = b.atan2(a) * deg;
        let m = d % 360.0;
        *hv = if m != 0.0 && m < 0.0 {
            m + 360.0
        } else if m == 0.0 {
            0.0
        } else {
            m
        };
    });
    let signal = signal_mask(&lab_l, w, h, p.shadow_auth as f64 / 20.0);
    let star = if p.protect_stars { Some(star_protection(&lab_l, w, h)) } else { None };
    let global: Vec<f32> = crate::parx::collect_range(n, |i| {
        let c_rel = chroma[i] / (lab_l[i] + 1.0);
        let stability = ((c_rel - 0.015) / 0.07).clamp(0.0, 1.0);
        let assist = 0.25f32 * ((signal[i] - 0.10) / 0.30).clamp(0.0, 1.0);
        let stability = stability.max(assist);
        let gate = star.as_ref().map_or(stability, |s| s[i] * stability);
        gate * (0.15 + 0.85 * signal[i])
    });
    // `get_vectors` order: R, G, B, C, M, Y.
    let vectors = [
        (0.0f64, p.hue_red, p.sat_red),
        (120.0, p.hue_green, p.sat_green),
        (240.0, p.hue_blue, p.sat_blue),
        (180.0, p.hue_cyan, p.sat_cyan),
        (300.0, p.hue_magenta, p.sat_magenta),
        (60.0, p.hue_yellow, p.sat_yellow),
    ];
    let mut shift = vec![0f32; n];
    let mut gain = vec![0f32; n];
    for (target, hue_shift, sat) in vectors {
        if hue_shift == 0 && sat == 0 {
            continue;
        }
        let (tgt, hs, sb) = (target as f32, hue_shift as f32, (sat as f64 / 100.0) as f32);
        crate::parx::each_mut_enum2(&mut shift, &mut gain, |i, sh, ga| {
            let diff = (hue[i] - tgt).abs();
            let diff = diff.min(360.0 - diff);
            let weight = np::exp_f32(-(diff * diff) / 1800.0);
            *sh += hs * weight;
            *ga += sb * weight;
        });
    }
    let rad = (std::f64::consts::PI / 180.0) as f32;
    let (mut out_r, mut out_g, mut out_b) = (vec![0f32; n], vec![0f32; n], vec![0f32; n]);
    crate::parx::each_mut_enum3(&mut out_r, &mut out_g, &mut out_b, |i, rv, gv, bv| {
        let final_h = hue[i] + shift[i] * global[i];
        let final_c = (chroma[i] * (1.0 + gain[i] * global[i])).max(0.0);
        let hr = final_h * rad;
        let a = final_c * np::sincos_f32(hr, true);
        let b = final_c * np::sincos_f32(hr, false);
        let rgb = lab_to_rgb(lab_l[i], a, b);
        *rv = rgb[0];
        *gv = rgb[1];
        *bv = rgb[2];
    });
    vec![out_r, out_g, out_b]
}

pub fn execute_vectra_on_image(img: &mut Image, p: &VectraParams) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    let mut planes: Vec<Vec<f32>> = if img.channels() >= 3 {
        (0..3).map(|k| img.data()[k * n..(k + 1) * n].to_vec()).collect()
    } else {
        vec![img.data()[..n].to_vec(); 3]
    };
    normalize_input(&mut planes);
    let out = process_vectors(&planes, w, h, p);
    *img = img.with_data(w, h, 3, out.concat())?;
    Ok(())
}

pub(crate) fn exec_vectra(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: VectraParams = de(p)?;
    execute_vectra_on_image(e.image_mut()?, &params)?;
    Ok(Outcome::msg("VeraLux Vectra applied."))
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_vectra",
        aliases: &["vectra"],
        usage: "veralux_vectra [-shadow_auth=0] [-no_stars] [-h_red=0] [-s_red=0] [-h_yellow=0] [-s_yellow=0] [-h_green=0] [-s_green=0] [-h_cyan=0] [-s_cyan=0] [-h_blue=0] [-s_blue=0] [-h_magenta=0] [-s_magenta=0]",
        summary: "VeraLux Vectra: LCH vector colour grading with luminance lock, shadow authority and star protection",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_vectra,
        exec: exec_vectra,
        params: &[],
    }
}
