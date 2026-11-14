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
// This file is derived from VeraLux Alchemy version 1.0.3
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// Sensor quantum unmixing coefficients for dual-band crosstalk compensation.
#[derive(Debug, Clone, Copy)]
pub struct SensorCoeffs {
    pub name: &'static str,
    pub r1: f32,
    pub r2: f32,
    pub g1: f32,
    pub g2: f32,
    pub b1: f32,
    pub b2: f32,
}

pub const SENSOR_COEFFS_TABLE: &[SensorCoeffs] = &[
    SensorCoeffs { name: "Generic OSC", r1: 0.050, r2: 0.850, g1: 0.850, g2: 0.050, b1: 0.800, b2: 0.010 },
    SensorCoeffs { name: "Sony IMX571 (ASI2600/QHY268)", r1: 0.046, r2: 0.835, g1: 0.864, g2: 0.041, b1: 0.825, b2: 0.007 },
    SensorCoeffs { name: "Sony IMX455 (ASI6200/QHY600)", r1: 0.045, r2: 0.840, g1: 0.860, g2: 0.040, b1: 0.820, b2: 0.006 },
    SensorCoeffs { name: "Sony IMX533 (ASI533)", r1: 0.048, r2: 0.830, g1: 0.860, g2: 0.042, b1: 0.820, b2: 0.008 },
    SensorCoeffs { name: "Sony IMX294 (ASI294)", r1: 0.055, r2: 0.820, g1: 0.850, g2: 0.050, b1: 0.810, b2: 0.010 },
    SensorCoeffs { name: "Sony IMX410 (ASI2400)", r1: 0.044, r2: 0.842, g1: 0.862, g2: 0.039, b1: 0.822, b2: 0.006 },
    SensorCoeffs { name: "Sony IMX269 (Altair/ToupTek)", r1: 0.052, r2: 0.825, g1: 0.855, g2: 0.045, b1: 0.815, b2: 0.009 },
    SensorCoeffs { name: "Sony IMX676 (ASI676)", r1: 0.047, r2: 0.832, g1: 0.861, g2: 0.041, b1: 0.821, b2: 0.007 },
    SensorCoeffs { name: "Sony IMX585 (ASI585)", r1: 0.042, r2: 0.855, g1: 0.870, g2: 0.038, b1: 0.830, b2: 0.005 },
    SensorCoeffs { name: "Sony IMX662 (ASI662)", r1: 0.041, r2: 0.856, g1: 0.871, g2: 0.037, b1: 0.831, b2: 0.005 },
    SensorCoeffs { name: "Sony IMX678 (ASI678)", r1: 0.043, r2: 0.854, g1: 0.869, g2: 0.038, b1: 0.829, b2: 0.005 },
    SensorCoeffs { name: "Sony IMX462 (ASI462)", r1: 0.040, r2: 0.860, g1: 0.875, g2: 0.035, b1: 0.835, b2: 0.005 },
    SensorCoeffs { name: "Sony IMX715 (ASI715)", r1: 0.044, r2: 0.850, g1: 0.868, g2: 0.039, b1: 0.828, b2: 0.006 },
    SensorCoeffs { name: "Sony IMX482 (ASI482)", r1: 0.045, r2: 0.845, g1: 0.865, g2: 0.040, b1: 0.825, b2: 0.006 },
    SensorCoeffs { name: "Sony IMX183 (ASI183)", r1: 0.050, r2: 0.820, g1: 0.850, g2: 0.048, b1: 0.810, b2: 0.010 },
    SensorCoeffs { name: "Sony IMX178 (ASI178)", r1: 0.058, r2: 0.810, g1: 0.845, g2: 0.052, b1: 0.805, b2: 0.012 },
    SensorCoeffs { name: "Sony IMX224 (ASI224)", r1: 0.042, r2: 0.858, g1: 0.872, g2: 0.036, b1: 0.832, b2: 0.005 },
    SensorCoeffs { name: "Panasonic MN34230 (ASI1600)", r1: 0.065, r2: 0.795, g1: 0.830, g2: 0.060, b1: 0.790, b2: 0.015 },
    SensorCoeffs { name: "Canon EOS Modern", r1: 0.045, r2: 0.840, g1: 0.860, g2: 0.040, b1: 0.820, b2: 0.008 },
    SensorCoeffs { name: "Canon EOS Legacy", r1: 0.055, r2: 0.815, g1: 0.840, g2: 0.050, b1: 0.800, b2: 0.012 },
    SensorCoeffs { name: "Nikon DSLR Modern", r1: 0.046, r2: 0.835, g1: 0.862, g2: 0.042, b1: 0.822, b2: 0.007 },
    SensorCoeffs { name: "Nikon DSLR Legacy", r1: 0.052, r2: 0.820, g1: 0.850, g2: 0.048, b1: 0.810, b2: 0.010 },
    SensorCoeffs { name: "Fujifilm X-Trans 5 HR", r1: 0.051, r2: 0.049, g1: 0.413, g2: 0.697, b1: 0.377, b2: 0.650 },
    SensorCoeffs { name: "ZWO Seestar S50", r1: 0.024, r2: 0.822, g1: 0.852, g2: 0.083, b1: 0.501, b2: 0.022 },
    SensorCoeffs { name: "ZWO Seestar S30", r1: 0.063, r2: 0.648, g1: 0.865, g2: 0.126, b1: 0.491, b2: 0.038 },
];

pub fn find_sensor(name: &str) -> SensorCoeffs {
    let lower = name.to_ascii_lowercase();
    SENSOR_COEFFS_TABLE
        .iter()
        .find(|c| c.name.to_ascii_lowercase() == lower || lower.contains(&c.name.to_ascii_lowercase()))
        .copied()
        .unwrap_or(SENSOR_COEFFS_TABLE[0])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlchemyParams {
    pub sensor_profile: String,
    pub quantum_unmix: bool,
    pub bg_align: bool,
    pub auto_fit: bool,
    pub boost: f32,
    pub mix_r: f32,
    pub mix_g: f32,
    pub mix_b: f32,
}

impl Default for AlchemyParams {
    fn default() -> Self {
        Self {
            sensor_profile: "Generic OSC".into(),
            quantum_unmix: false,
            bg_align: true,
            auto_fit: true,
            boost: 1.0,
            mix_r: 0.0,
            mix_g: 1.0,
            mix_b: 1.0,
        }
    }
}

pub(crate) fn parse_alchemy(args: &[String]) -> Result<Value> {
    let mut p = AlchemyParams::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-sensor=") {
            p.sensor_profile = v.replace('_', " ");
        } else if a == "-quantum" || a == "-quantum_unmix" {
            p.quantum_unmix = true;
        } else if a == "-no_bg" {
            p.bg_align = false;
        } else if a == "-no_auto" {
            p.auto_fit = false;
        } else if let Some(v) = a.strip_prefix("-boost=") {
            p.boost = words::num(v, "boost")? as f32;
        } else if let Some(v) = a.strip_prefix("-mix_r=") {
            p.mix_r = words::num(v, "mix_r")? as f32;
        } else if let Some(v) = a.strip_prefix("-mix_g=") {
            p.mix_g = words::num(v, "mix_g")? as f32;
        } else if let Some(v) = a.strip_prefix("-mix_b=") {
            p.mix_b = words::num(v, "mix_b")? as f32;
        }
    }
    ser(&p)
}

fn calc_channel_stats(data: &[f32]) -> (f32, f32, f32) {
    if data.is_empty() {
        return (0.0, 0.0, 1e-9);
    }
    let stride = (data.len() / 500_000).max(1);
    let mut sample: Vec<f32> = data.iter().step_by(stride).copied().collect();
    if sample.is_empty() {
        return (0.0, 0.0, 1e-9);
    }
    sample.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = sample[sample.len() / 2];

    let mut diffs: Vec<f32> = sample.iter().map(|&v| (v - median).abs()).collect();
    diffs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mad = diffs[diffs.len() / 2] * 1.4826;

    let p995_idx = ((sample.len() as f64) * 0.995) as usize;
    let peak = sample[p995_idx.min(sample.len() - 1)];
    let signal_strength = (peak - median).max(1e-9);

    (median, mad, signal_strength)
}

pub fn execute_alchemy_on_image(img: &mut Image, p: &AlchemyParams) -> Result<()> {
    if img.channels() < 3 {
        return Err(Error::param("veralux_alchemy", "RGB image with 3 channels required"));
    }
    let n = img.width() * img.height();
    let (r, rest) = img.data_mut().split_at_mut(n);
    let (g, b) = rest.split_at_mut(n);

    // 1. Quantum unmix if requested
    let (ha, mut oiii) = if p.quantum_unmix {
        let coef = find_sensor(&p.sensor_profile);
        let (med_r, _, _) = calc_channel_stats(r);
        let (med_g, _, _) = calc_channel_stats(g);
        let (med_b, _, _) = calc_channel_stats(b);

        let eps = 1e-8f32;
        let r2 = coef.r2;
        let r1 = coef.r1;
        let g1 = coef.g1;
        let g2 = coef.g2;
        let b1 = coef.b1;
        let b2 = coef.b2;

        if r2.abs() < eps {
            let ha = r.to_vec();
            let mut oiii = vec![0.0f32; n];
            for i in 0..n {
                oiii[i] = (g[i] + b[i]) * 0.5;
            }
            (ha, oiii)
        } else {
            let cota = (g2 / r2).min(0.12);
            let den_g = g1 - g2 * r1 / r2;
            let den_b = b1 - b2 * r1 / r2;

            if den_g.abs() < eps || den_b.abs() < eps {
                let ha = r.to_vec();
                let mut oiii = vec![0.0f32; n];
                for i in 0..n {
                    oiii[i] = (g[i] + b[i]) * 0.5;
                }
                (ha, oiii)
            } else {
                let bg_gb = med_b.max(med_g);
                let mut ha = vec![0.0f32; n];
                let mut oiii = vec![0.0f32; n];

                for i in 0..n {
                    let r0 = r[i] - med_r;
                    let g0 = g[i] - med_g;
                    let b0 = b[i] - med_b;

                    let oiii_g = (g0 - cota * r0) / den_g;
                    let oiii_b = (b0 - (b2 * r0 / r2)) / den_b;

                    let o = ((2.0 * g1 * oiii_g) + (b1 * oiii_b)) / (2.0 * g1 + b1 + eps) + bg_gb;
                    let h = (r0 - r1 * (o - bg_gb)) / (r2 + eps) + (med_r + bg_gb);

                    ha[i] = h.clamp(0.0, 1.0);
                    oiii[i] = o.clamp(0.0, 1.0);
                }
                (ha, oiii)
            }
        }
    } else {
        let ha = r.to_vec();
        let mut oiii = vec![0.0f32; n];
        for i in 0..n {
            oiii[i] = (g[i] + b[i]) * 0.5;
        }
        (ha, oiii)
    };

    // 2. Linear fit normalization
    let (med_r, _, str_r) = calc_channel_stats(&ha);
    let (med_g, _, str_g) = calc_channel_stats(&oiii);

    let mut gain = if p.auto_fit && str_g > 1e-9 { str_r / str_g } else { 1.0 };
    gain *= p.boost;

    let bg_offset = if p.bg_align { med_r - med_g } else { 0.0 };

    for i in 0..n {
        let mut v = oiii[i] + bg_offset;
        v = (v - med_r) * gain + med_r;
        oiii[i] = v.clamp(0.0, 1.0);
    }

    // 3. Palette mixing
    let mix_r = p.mix_r;
    let mix_g = p.mix_g;
    let mix_b = p.mix_b;

    for i in 0..n {
        let h = ha[i];
        let o = oiii[i];
        r[i] = (h * (1.0 - mix_r) + o * mix_r).clamp(0.0, 1.0);
        g[i] = (h * (1.0 - mix_g) + o * mix_g).clamp(0.0, 1.0);
        b[i] = (h * (1.0 - mix_b) + o * mix_b).clamp(0.0, 1.0);
    }

    Ok(())
}

pub(crate) fn exec_alchemy(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: AlchemyParams = de(p)?;
    let img = e.image_mut()?;
    execute_alchemy_on_image(img, &params)?;
    Ok(Outcome::msg(format!(
        "VeraLux Alchemy applied: sensor {}, boost {:.2}, mix R={:.2} G={:.2} B={:.2}",
        params.sensor_profile, params.boost, params.mix_r, params.mix_g, params.mix_b
    )))
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_alchemy",
        aliases: &["alchemy"],
        usage: "veralux_alchemy [-sensor=name] [-quantum] [-no_bg] [-no_auto] [-boost=1.0] [-mix_r=0.0] [-mix_g=1.0] [-mix_b=1.0]",
        summary: "VeraLux Alchemy: linear-phase narrowband normalization and unmixing",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_alchemy,
        exec: exec_alchemy,
        params: &[],
    }
}
