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
// This file is derived from the VeraLux Alchemy script
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! VeraLux Alchemy: the dual-band (Ha / OIII) normalization of `process_final`. The optional
//! Quantum Unmixing separates Ha and OIII with the overlap coefficients of the sensor
//! (`_quantum_unmix_ha_oiii`), `linear_fit_channels` aligns the background and the signal of G
//! and B to R, and `mix_channels` builds the palette from Ha and OIII.

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use super::np;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// `QUANTUM_COEFFS`: r1 r2 r3 g1 g2 g3 b1 b2 b3 of each sensor, in the order of the script.
pub const QUANTUM_COEFFS: &[(&str, [f64; 9])] = &[
    ("Generic OSC", [0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
    ("Sony IMX071", [0.031, 0.776, 0.697, 0.73, 0.106, 0.09, 0.518, 0.033, 0.027]),
    ("Sony IMX178", [0.024, 0.354, 0.111, 0.68, 0.053, 0.012, 0.37, 0.022, 0.006]),
    ("Sony IMX183", [0.038, 0.665, 0.627, 0.722, 0.162, 0.122, 0.505, 0.075, 0.058]),
    ("Sony IMX193", [0.041, 0.658, 0.672, 0.792, 0.134, 0.116, 0.395, 0.016, 0.013]),
    ("Sony IMX224", [0.05, 0.656, 0.624, 0.812, 0.139, 0.112, 0.504, 0.033, 0.022]),
    ("Sony IMX269", [0.037, 0.669, 0.579, 0.835, 0.125, 0.091, 0.577, 0.02, 0.013]),
    ("Sony IMX294", [0.031, 0.658, 0.686, 0.902, 0.149, 0.166, 0.501, 0.052, 0.058]),
    ("Sony IMX385", [0.054, 0.945, 0.871, 0.842, 0.476, 0.417, 0.518, 0.082, 0.076]),
    ("Sony IMX410", [0.045, 0.658, 0.62, 0.803, 0.142, 0.119, 0.501, 0.03, 0.021]),
    ("Sony IMX415", [0.077, 0.873, 0.811, 0.951, 0.283, 0.281, 0.771, 0.127, 0.119]),
    ("Sony IMX455", [0.033, 0.651, 0.59, 0.672, 0.063, 0.081, 0.407, 0.018, 0.035]),
    ("Sony IMX462", [0.043, 0.697, 0.825, 0.84, 0.321, 0.51, 0.49, 0.158, 0.315]),
    ("Sony IMX477", [0.079, 0.741, 0.718, 0.97, 0.134, 0.108, 0.497, 0.04, 0.035]),
    ("Sony IMX482", [0.038, 0.658, 0.686, 0.902, 0.149, 0.166, 0.501, 0.052, 0.058]),
    ("Sony IMX533", [0.029, 0.803, 0.743, 0.893, 0.161, 0.176, 0.504, 0.051, 0.076]),
    ("Sony IMX571", [0.023, 0.822, 0.757, 0.852, 0.083, 0.082, 0.501, 0.022, 0.035]),
    ("Sony IMX585", [0.075, 0.983, 0.966, 0.835, 0.198, 0.252, 0.435, 0.052, 0.079]),
    ("Sony IMX662", [0.043, 0.768, 0.84, 0.884, 0.286, 0.457, 0.493, 0.08, 0.139]),
    ("Sony IMX676", [0.063, 0.648, 0.612, 0.865, 0.126, 0.103, 0.491, 0.038, 0.031]),
    ("Sony IMX678", [0.067, 0.609, 0.611, 0.916, 0.15, 0.128, 0.494, 0.037, 0.031]),
    ("Sony IMX715", [0.072, 0.665, 0.672, 0.871, 0.136, 0.124, 0.502, 0.043, 0.035]),
    ("Canon EOS 1D Mark III", [0.01, 0.231, 0.147, 0.947, 0.034, 0.007, 0.679, 0.001, 0.001]),
    ("Canon EOS 20D", [0.014, 0.244, 0.131, 0.845, 0.043, 0.024, 0.513, 0.002, 0.003]),
    ("Canon EOS 300D", [0.008, 0.232, 0.063, 0.702, 0.012, 0.01, 0.485, 0.001, 0.001]),
    ("Canon EOS 40D", [0.02, 0.224, 0.134, 0.916, 0.022, 0.012, 0.536, 0.004, 0.006]),
    ("Canon EOS 500D", [0.081, 0.247, 0.128, 0.835, 0.038, 0.028, 0.577, 0.002, 0.0]),
    ("Canon EOS 50D", [0.08, 0.231, 0.117, 0.843, 0.043, 0.024, 0.565, 0.004, 0.002]),
    ("Canon EOS 600D", [0.035, 0.187, 0.125, 0.825, 0.024, 0.018, 0.521, 0.002, 0.001]),
    ("Canon EOS 60D", [0.035, 0.212, 0.126, 0.819, 0.023, 0.017, 0.535, 0.002, 0.001]),
    ("Nikon D200", [0.04, 0.219, 0.062, 0.556, 0.009, 0.005, 0.505, 0.001, 0.0]),
    ("Nikon D3", [0.04, 0.193, 0.063, 0.574, 0.008, 0.005, 0.506, 0.001, 0.0]),
    ("Nikon D3X", [0.029, 0.201, 0.12, 0.649, 0.013, 0.009, 0.523, 0.001, 0.001]),
    ("Nikon D300s", [0.049, 0.222, 0.039, 0.533, 0.011, 0.008, 0.537, 0.003, 0.005]),
    ("Nikon D40", [0.02, 0.133, 0.108, 0.56, 0.003, 0.003, 0.722, 0.001, 0.001]),
    ("Nikon D50", [0.019, 0.158, 0.085, 0.524, 0.003, 0.004, 0.381, 0.001, 0.002]),
    ("Nikon D5100", [0.044, 0.177, 0.078, 0.661, 0.018, 0.011, 0.521, 0.003, 0.004]),
    ("Nikon D700", [0.04, 0.198, 0.074, 0.589, 0.007, 0.004, 0.505, 0.001, 0.001]),
    ("Nikon D7200", [0.073, 0.093, 0.074, 0.532, 0.01, 0.011, 0.518, 0.006, 0.009]),
    ("Nikon D80", [0.022, 0.179, 0.048, 0.509, 0.007, 0.005, 0.49, 0.001, 0.001]),
    ("Nikon D90", [0.044, 0.24, 0.059, 0.547, 0.013, 0.011, 0.511, 0.002, 0.002]),
    ("Fujifilm X-Trans 5 HR", [0.051, 0.049, 0.047, 0.413, 0.697, 0.724, 0.377, 0.65, 0.67]),
    ("Samsung ISOCELL", [0.144, 0.665, 0.675, 0.499, 0.082, 0.063, 0.353, 0.055, 0.071]),
    ("ZWO Seestar S30", [0.063, 0.648, 0.612, 0.865, 0.126, 0.103, 0.491, 0.038, 0.031]),
    ("ZWO Seestar S50", [0.024, 0.822, 0.757, 0.852, 0.083, 0.082, 0.501, 0.022, 0.035]),
];

fn coefficients(name: &str) -> [f64; 9] {
    let low = name.trim().to_ascii_lowercase();
    QUANTUM_COEFFS
        .iter()
        .find(|(n, _)| n.to_ascii_lowercase() == low)
        .or_else(|| QUANTUM_COEFFS.iter().find(|(n, _)| !low.is_empty() && n.to_ascii_lowercase().starts_with(&low)))
        .map_or(QUANTUM_COEFFS[0].1, |(_, c)| *c)
}

/// The controls of the window, in the units of its sliders.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AlchemyParams {
    pub sensor_profile: String,
    pub quantum_unmix: bool,
    pub bg_align: bool,
    pub auto_fit: bool,
    /// Manual Boost of the weak channel, percent (50 .. 500).
    pub boost: i64,
    /// Palette mixer, percent of OIII in each output channel.
    pub mix_r: i64,
    pub mix_g: i64,
    pub mix_b: i64,
}

impl Default for AlchemyParams {
    fn default() -> Self {
        Self {
            sensor_profile: "Generic OSC".into(),
            quantum_unmix: false,
            bg_align: true,
            auto_fit: true,
            boost: 100,
            mix_r: 0,
            mix_g: 100,
            mix_b: 100,
        }
    }
}

pub(crate) fn parse_alchemy(args: &[String]) -> Result<Value> {
    let mut p = AlchemyParams::default();
    for a in args {
        let int = |v: &str, name: &str| -> Result<i64> { Ok(words::num(v, name)?.round() as i64) };
        if let Some(v) = a.strip_prefix("-sensor=") {
            p.sensor_profile = super::hypermetric::known_name("sensor", v, QUANTUM_COEFFS.iter().map(|(n, _)| *n))?;
        } else if a == "-unmix" {
            p.quantum_unmix = true;
        } else if a == "-no_bg" {
            p.bg_align = false;
        } else if a == "-no_fit" {
            p.auto_fit = false;
        } else if let Some(v) = a.strip_prefix("-boost=") {
            p.boost = int(v, "boost")?;
        } else if let Some(v) = a.strip_prefix("-mix=") {
            let parts: Vec<&str> = v.split(',').collect();
            if parts.len() != 3 {
                return Err(Error::param("veralux_alchemy", "-mix takes three values: R,G,B"));
            }
            p.mix_r = int(parts[0], "mix")?;
            p.mix_g = int(parts[1], "mix")?;
            p.mix_b = int(parts[2], "mix")?;
        } else {
            return Err(Error::param("veralux_alchemy", format!("unknown option `{a}`")));
        }
    }
    ser(&p)
}

/// `VeraLuxNBCore.normalize_input` of a floating point frame.
fn normalize_input(planes: &mut [Vec<f32>]) {
    let max = f64::from(planes.iter().map(|p| crate::parx::extremes(p).1).fold(f32::NEG_INFINITY, f32::max));
    if max > 1.0 + 1e-5 && max <= 65535.0 {
        for p in planes.iter_mut() {
            crate::parx::each_mut(p, |v| *v /= 65535.0);
        }
    }
}

/// A scalar that is a NumPy single precision value or a Python float.
#[derive(Clone, Copy)]
enum Scalar {
    Single(f32),
    Py(f64),
}

impl Scalar {
    fn as_f32(self) -> f32 {
        match self {
            Scalar::Single(v) => v,
            Scalar::Py(v) => v as f32,
        }
    }
}

/// `VeraLuxNBCore.calc_stats`: the median and the signal strength (99.5th percentile less the
/// median, at least 1e-9) of a sample of the channel.
fn calc_stats(ch: &[f32]) -> (f32, Scalar) {
    let sample = np::strided(ch, (ch.len() / 1_000_000).max(1));
    let median = np::median32(&sample);
    let peak = np::percentile32(&sample, 99.5);
    let strength = peak - median;
    (median, if strength > 1e-9f32 { Scalar::Single(strength) } else { Scalar::Py(1e-9) })
}

/// `a / b` and `gain *= boost` with the types of the script.
fn ratio(a: Scalar, b: Scalar) -> Scalar {
    match (a, b) {
        (Scalar::Py(x), Scalar::Py(y)) => Scalar::Py(x / y),
        (Scalar::Py(x), Scalar::Single(y)) => Scalar::Single(x as f32 / y),
        (Scalar::Single(x), Scalar::Py(y)) => Scalar::Single(x / y as f32),
        (Scalar::Single(x), Scalar::Single(y)) => Scalar::Single(x / y),
    }
}

fn scale(a: Scalar, k: f64) -> Scalar {
    match a {
        Scalar::Py(x) => Scalar::Py(x * k),
        Scalar::Single(x) => Scalar::Single(x * k as f32),
    }
}

/// `VeraLuxNBCore.linear_fit_channels`: G and B aligned to the background and the signal of R.
fn linear_fit(rgb: &mut [Vec<f32>], align_bg: bool, auto_gain: bool, boost: f64) {
    let (med_r, str_r) = calc_stats(&rgb[0]);
    let (med_g, str_g) = calc_stats(&rgb[1]);
    let (med_b, str_b) = calc_stats(&rgb[2]);
    let (mut gain_g, mut gain_b) = (Scalar::Py(1.0), Scalar::Py(1.0));
    if auto_gain {
        gain_g = ratio(str_r, str_g);
        gain_b = ratio(str_r, str_b);
    }
    let (gain_g, gain_b) = (scale(gain_g, boost).as_f32(), scale(gain_b, boost).as_f32());
    for (ch, med, gain) in [(1usize, med_g, gain_g), (2, med_b, gain_b)] {
        crate::parx::each_mut(&mut rgb[ch], |v| {
            let x = if align_bg { (*v - med) + med_r } else { *v };
            *v = ((x - med_r) * gain + med_r).clamp(0.0, 1.0);
        });
    }
}

/// `VeraLuxNBCore._quantum_unmix_ha_oiii`: Ha and OIII from the overlap coefficients, with the
/// median backgrounds put back (DBXtract's algebra).
fn quantum_unmix(rgb: &[Vec<f32>], c: [f64; 9]) -> (Vec<f32>, Vec<f32>) {
    let (r, g, b) = (&rgb[0], &rgb[1], &rgb[2]);
    let fallback = || (r.clone(), crate::parx::collect_range(g.len(), |i| (g[i] + b[i]) * 0.5));
    let [r1, r2, _, g1, g2, _, b1, b2, _] = c;
    let eps = 1e-8;
    if r2.abs() < eps {
        return fallback();
    }
    let cota = (g2 / r2).min(0.12);
    let den_g = g1 - g2 * r1 / r2;
    let den_b = b1 - b2 * r1 / r2;
    if den_g.abs() < eps || den_b.abs() < eps {
        return fallback();
    }
    let (bg_r, bg_g, bg_b) = (f64::from(np::median32(r)), f64::from(np::median32(g)), f64::from(np::median32(b)));
    let bg_gb = if bg_g > bg_b { bg_g } else { bg_b };
    let (bgr, bgg, bgb, bggb) = (bg_r as f32, bg_g as f32, bg_b as f32, bg_gb as f32);
    let (cota, b2f, r2f, dg, db) = (cota as f32, b2 as f32, r2 as f32, den_g as f32, den_b as f32);
    let (two_g1, b1f, wsum, r1f, r2e, bg_sum) =
        ((2.0 * g1) as f32, b1 as f32, (2.0 * g1 + b1 + eps) as f32, r1 as f32, (r2 + eps) as f32, (bg_r + bg_gb) as f32);
    let mut ha = vec![0f32; r.len()];
    let mut oiii = vec![0f32; r.len()];
    crate::parx::each_mut_enum2(&mut ha, &mut oiii, |i, hv, ov| {
        let (r0, g0, b0) = (r[i] - bgr, g[i] - bgg, b[i] - bgb);
        let o_g = (g0 - cota * r0) / dg;
        let o_b = (b0 - b2f * r0 / r2f) / db;
        let o = (two_g1 * o_g + b1f * o_b) / wsum + bggb;
        let h = (r0 - r1f * (o - bggb)) / r2e + bg_sum;
        *hv = h.clamp(0.0, 1.0);
        *ov = o.clamp(0.0, 1.0);
    });
    (ha, oiii)
}

/// `process_final`: the linear Ha / OIII palette of the frame.
pub fn alchemy(planes: Vec<Vec<f32>>, p: &AlchemyParams) -> Vec<Vec<f32>> {
    let mut rgb = planes;
    normalize_input(&mut rgb);
    if p.quantum_unmix {
        let (ha, oiii) = quantum_unmix(&rgb, coefficients(&p.sensor_profile));
        rgb = vec![ha, oiii.clone(), oiii];
    }
    linear_fit(&mut rgb, p.bg_align, p.auto_fit, p.boost as f64 / 100.0);
    let (g, b) = (&rgb[1], &rgb[2]);
    let oiii: Vec<f32> = crate::parx::collect_range(g.len(), |i| (g[i] + b[i]) * 0.5);
    let ha = &rgb[0];
    [p.mix_r, p.mix_g, p.mix_b]
        .iter()
        .map(|m| {
            let mix = *m as f64 / 100.0;
            let (keep, take) = ((1.0 - mix) as f32, mix as f32);
            crate::parx::collect_range(ha.len(), |i| ha[i] * keep + oiii[i] * take)
        })
        .collect()
}

pub fn execute_alchemy_on_image(img: &mut Image, p: &AlchemyParams) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    let planes: Vec<Vec<f32>> = if img.channels() >= 3 {
        (0..3).map(|k| img.data()[k * n..(k + 1) * n].to_vec()).collect()
    } else {
        vec![img.data()[..n].to_vec(); 3]
    };
    let out = alchemy(planes, p);
    *img = img.with_data(w, h, 3, crate::parx::concat(&out))?;
    Ok(())
}

pub(crate) fn exec_alchemy(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: AlchemyParams = de(p)?;
    execute_alchemy_on_image(e.image_mut()?, &params)?;
    let mut messages = vec![format!(
        "VeraLux Alchemy: dual-band normalization applied (mix R {} / G {} / B {}).",
        params.mix_r, params.mix_g, params.mix_b
    )];
    if params.quantum_unmix {
        messages.push(format!("Quantum Unmixing with the {} coefficients.", params.sensor_profile));
    }
    Ok(Outcome { messages, ..Outcome::default() })
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_alchemy",
        aliases: &["alchemy"],
        usage: "veralux_alchemy [-sensor=Generic_OSC] [-unmix] [-no_bg] [-no_fit] [-boost=100] [-mix=0,100,100]",
        summary: "VeraLux Alchemy: dual-band narrowband normalization, quantum unmixing and palette mixing",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_alchemy,
        exec: exec_alchemy,
        params: &[],
    }
}
