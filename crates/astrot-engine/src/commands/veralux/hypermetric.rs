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
// This file is derived from VeraLux HyperMetric Stretch version 1.5.2
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Copy)]
pub struct WorkingSpace {
    pub name: &'static str,
    pub weights: [f32; 3],
}

pub const WORKING_SPACES: &[WorkingSpace] = &[
    WorkingSpace { name: "Rec.709", weights: [0.2126, 0.7152, 0.0722] },
    WorkingSpace { name: "Sony IMX571", weights: [0.2944, 0.5021, 0.2035] },
    WorkingSpace { name: "Sony IMX455", weights: [0.2987, 0.5001, 0.2013] },
    WorkingSpace { name: "Sony IMX533", weights: [0.2910, 0.5072, 0.2018] },
    WorkingSpace { name: "Sony IMX585", weights: [0.3431, 0.4822, 0.1747] },
    WorkingSpace { name: "Sony IMX294", weights: [0.3068, 0.5008, 0.1925] },
    WorkingSpace { name: "Sony IMX410", weights: [0.3015, 0.5050, 0.1935] },
    WorkingSpace { name: "Sony IMX462", weights: [0.3333, 0.4866, 0.1801] },
    WorkingSpace { name: "Sony IMX183", weights: [0.2967, 0.4983, 0.2050] },
    WorkingSpace { name: "DSLR Modern", weights: [0.2650, 0.5100, 0.2250] },
    WorkingSpace { name: "DSLR Legacy", weights: [0.2500, 0.5300, 0.2200] },
    WorkingSpace { name: "Narrowband HOO", weights: [0.5000, 0.2500, 0.2500] },
    WorkingSpace { name: "Narrowband SHO", weights: [0.3333, 0.3400, 0.3267] },
    WorkingSpace { name: "Uniform", weights: [0.3333, 0.3333, 0.3334] },
];

pub fn get_working_space_weights(name: &str) -> [f32; 3] {
    let lower = name.to_ascii_lowercase();
    WORKING_SPACES
        .iter()
        .find(|w| w.name.to_ascii_lowercase() == lower || lower.contains(&w.name.to_ascii_lowercase()))
        .map(|w| w.weights)
        .unwrap_or(WORKING_SPACES[0].weights)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HmsParams {
    pub log_d: f32,
    pub protect_b: f32,
    pub convergence_power: f32,
    pub working_space: String,
    pub mode: String,
    pub target_bg: f32,
    pub color_grip: f32,
    pub shadow_convergence: f32,
    pub linear_expansion: f32,
    pub adaptive_anchor: bool,
}

impl Default for HmsParams {
    fn default() -> Self {
        Self {
            log_d: 2.5,
            protect_b: 1.0,
            convergence_power: 1.0,
            working_space: "Rec.709".into(),
            mode: "ready_to_use".into(),
            target_bg: 0.20,
            color_grip: 1.0,
            shadow_convergence: 0.0,
            linear_expansion: 0.0,
            adaptive_anchor: false,
        }
    }
}

pub(crate) fn parse_hms(args: &[String]) -> Result<Value> {
    let mut p = HmsParams::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-log_d=") {
            p.log_d = words::num(v, "log_d")? as f32;
        } else if let Some(v) = a.strip_prefix("-b=") {
            p.protect_b = words::num(v, "b")? as f32;
        } else if let Some(v) = a.strip_prefix("-conv=") {
            p.convergence_power = words::num(v, "conv")? as f32;
        } else if let Some(v) = a.strip_prefix("-space=") {
            p.working_space = v.replace('_', " ");
        } else if let Some(v) = a.strip_prefix("-mode=") {
            p.mode = v.into();
        } else if let Some(v) = a.strip_prefix("-target_bg=") {
            p.target_bg = words::num(v, "target_bg")? as f32;
        } else if let Some(v) = a.strip_prefix("-grip=") {
            p.color_grip = words::num(v, "grip")? as f32;
        } else if let Some(v) = a.strip_prefix("-shadow=") {
            p.shadow_convergence = words::num(v, "shadow")? as f32;
        } else if let Some(v) = a.strip_prefix("-expansion=") {
            p.linear_expansion = words::num(v, "expansion")? as f32;
        } else if a == "-adaptive_anchor" {
            p.adaptive_anchor = true;
        }
    }
    ser(&p)
}

fn percentile(v: &[f32], pct: f64) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s: Vec<f32> = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((s.len() as f64) * (pct / 100.0)).clamp(0.0, (s.len() - 1) as f64) as usize;
    s[idx]
}

pub fn calculate_anchor_statistical(data: &[f32], channels: usize, n: usize) -> f32 {
    let stride = (n / 500_000).max(1);
    let mut min_floor = f32::MAX;
    for c in 0..channels {
        let ch = &data[c * n..(c + 1) * n];
        let sample: Vec<f32> = ch.iter().step_by(stride).copied().collect();
        let p = percentile(&sample, 0.5);
        if p < min_floor {
            min_floor = p;
        }
    }
    (min_floor - 0.00025).max(0.0)
}

pub fn calculate_anchor_adaptive(data: &[f32], channels: usize, n: usize, weights: [f32; 3]) -> f32 {
    let stride = (n / 1_000_000).max(1);
    let mut sample = Vec::with_capacity(n / stride + 1);
    if channels >= 3 {
        let (r, rest) = data.split_at(n);
        let (g, b) = rest.split_at(n);
        for i in (0..n).step_by(stride) {
            sample.push(weights[0] * r[i] + weights[1] * g[i] + weights[2] * b[i]);
        }
    } else {
        for i in (0..n).step_by(stride) {
            sample.push(data[i]);
        }
    }

    // Histogram 65536 bins
    let mut hist = vec![0u32; 65536];
    for &v in &sample {
        let bin = ((v.clamp(0.0, 1.0) * 65535.0) as usize).min(65535);
        hist[bin] += 1;
    }

    // Moving average smooth window 50
    let mut smoothed = vec![0.0f32; 65536];
    let half_w = 25;
    let mut sum = 0.0f32;
    for i in 0..50.min(65536) {
        sum += hist[i] as f32;
    }
    for i in 0..65536 {
        if i >= half_w && i + half_w < 65536 {
            sum += hist[i + half_w] as f32 - hist[i - half_w] as f32;
        }
        smoothed[i] = sum / 50.0;
    }

    let mut peak_idx = 0;
    let mut peak_val = 0.0f32;
    for (i, &v) in smoothed.iter().enumerate() {
        if v > peak_val {
            peak_val = v;
            peak_idx = i;
        }
    }

    let target_val = peak_val * 0.06;
    let mut anchor_bin = 0;
    for i in (0..peak_idx).rev() {
        if smoothed[i] < target_val {
            anchor_bin = i;
            break;
        }
    }

    if anchor_bin > 0 { (anchor_bin as f32) / 65535.0 } else { percentile(&sample, 0.5) }
}

#[inline]
pub fn hyperbolic_stretch(x: f32, d: f32, b: f32) -> f32 {
    let d = d.max(0.1);
    let b = b.max(0.1);
    let term1 = (d * x + b).asinh();
    let term2 = b.asinh();
    let norm = (d + b).asinh() - term2;
    let den = if norm.abs() < 1e-12 { 1e-6 } else { norm };
    (term1 - term2) / den
}

#[inline]
pub fn apply_mtf_f32(x: f32, m: f32) -> f32 {
    let num = (m - 1.0) * x;
    let den = (2.0 * m - 1.0) * x - m;
    if den.abs() < 1e-12 { 0.0 } else { (num / den).clamp(0.0, 1.0) }
}

pub fn execute_hms_on_image(img: &mut Image, p: &HmsParams) -> Result<()> {
    let n = img.width() * img.height();
    let channels = img.channels();
    let is_rgb = channels >= 3;

    let weights = get_working_space_weights(&p.working_space);

    let anchor = if p.adaptive_anchor {
        calculate_anchor_adaptive(img.data(), channels, n, weights)
    } else {
        calculate_anchor_statistical(img.data(), channels, n)
    };

    let d_val = 10.0f32.powf(p.log_d);
    let b_val = p.protect_b;

    if is_rgb {
        let (r, rest) = img.data().split_at(n);
        let (g, b) = rest.split_at(n);

        let mut l_anchored = vec![0.0f32; n];
        let mut r_anchored = vec![0.0f32; n];
        let mut g_anchored = vec![0.0f32; n];
        let mut b_anchored = vec![0.0f32; n];

        for i in 0..n {
            let ra = (r[i] - anchor).max(0.0);
            let ga = (g[i] - anchor).max(0.0);
            let ba = (b[i] - anchor).max(0.0);
            r_anchored[i] = ra;
            g_anchored[i] = ga;
            b_anchored[i] = ba;
            l_anchored[i] = weights[0] * ra + weights[1] * ga + weights[2] * ba;
        }

        let mut l_str = vec![0.0f32; n];
        for i in 0..n {
            l_str[i] = hyperbolic_stretch(l_anchored[i], d_val, b_val).clamp(0.0, 1.0);
        }

        // Linear expansion on luminance if scientific mode
        if p.mode != "ready_to_use" && p.linear_expansion > 0.001 {
            let factor = p.linear_expansion.clamp(0.0, 1.0);
            let p_low = percentile(&l_str, 0.001);
            let p_high = percentile(&l_str, 99.999);
            let denom = (p_high - p_low).max(1e-6);
            for v in l_str.iter_mut() {
                let norm = (*v - p_low) / denom;
                *v = *v * (1.0 - factor) + norm.clamp(0.0, 1.0) * factor;
            }
        }

        // Color convergence
        let cp = p.convergence_power;
        let mut final_r = vec![0.0f32; n];
        let mut final_g = vec![0.0f32; n];
        let mut final_b = vec![0.0f32; n];

        let needs_hybrid = p.color_grip < 0.999 || p.shadow_convergence > 0.01;

        for i in 0..n {
            let ls = l_str[i];
            let k = ls.powf(cp);
            let l_safe = l_anchored[i] + 1e-9;
            let rr = r_anchored[i] / l_safe;
            let gr = g_anchored[i] / l_safe;
            let br = b_anchored[i] / l_safe;

            let rf = rr * (1.0 - k) + k;
            let gf = gr * (1.0 - k) + k;
            let bf = br * (1.0 - k) + k;

            let mut vr = ls * rf;
            let mut vg = ls * gf;
            let mut vb = ls * bf;

            if needs_hybrid {
                let sc_r = hyperbolic_stretch(r_anchored[i], d_val, b_val).clamp(0.0, 1.0);
                let sc_g = hyperbolic_stretch(g_anchored[i], d_val, b_val).clamp(0.0, 1.0);
                let sc_b = hyperbolic_stretch(b_anchored[i], d_val, b_val).clamp(0.0, 1.0);

                let damping = if p.shadow_convergence > 0.01 { ls.powf(p.shadow_convergence) } else { 1.0 };
                let grip = p.color_grip * damping;
                vr = vr * grip + sc_r * (1.0 - grip);
                vg = vg * grip + sc_g * (1.0 - grip);
                vb = vb * grip + sc_b * (1.0 - grip);
            }

            // Pedestal lift
            final_r[i] = (vr * 0.995 + 0.005).clamp(0.0, 1.0);
            final_g[i] = (vg * 0.995 + 0.005).clamp(0.0, 1.0);
            final_b[i] = (vb * 0.995 + 0.005).clamp(0.0, 1.0);
        }

        // Ready-to-use adaptive scaling & soft clip
        if p.mode == "ready_to_use" {
            let mut l_out = vec![0.0f32; n];
            for i in 0..n {
                l_out[i] = weights[0] * final_r[i] + weights[1] * final_g[i] + weights[2] * final_b[i];
            }
            let med_l = percentile(&l_out, 50.0);
            let min_l = l_out.iter().copied().fold(f32::INFINITY, f32::min);

            let mut sum_sq = 0.0f64;
            for &v in &l_out {
                let d = (v - med_l) as f64;
                sum_sq += d * d;
            }
            let std_l = ((sum_sq / (n as f64)).sqrt()) as f32;
            let global_floor = min_l.max(med_l - 2.7 * std_l);

            let soft_ceil = percentile(&final_r, 99.0).max(percentile(&final_g, 99.0)).max(percentile(&final_b, 99.0));
            let abs_max = final_r.iter().chain(final_g.iter()).chain(final_b.iter()).copied().fold(f32::NEG_INFINITY, f32::max);

            let scale_contrast = (0.98 - 0.001) / (soft_ceil - global_floor).max(1e-6);
            let scale_limit = (1.0 - 0.001) / (abs_max - global_floor).max(1e-6);
            let final_scale = scale_contrast.min(scale_limit);

            for i in 0..n {
                final_r[i] = ((final_r[i] - global_floor) * final_scale + 0.001).clamp(0.0, 1.0);
                final_g[i] = ((final_g[i] - global_floor) * final_scale + 0.001).clamp(0.0, 1.0);
                final_b[i] = ((final_b[i] - global_floor) * final_scale + 0.001).clamp(0.0, 1.0);
                l_out[i] = weights[0] * final_r[i] + weights[1] * final_g[i] + weights[2] * final_b[i];
            }

            let curr_bg = percentile(&l_out, 50.0);
            let target_bg = p.target_bg;
            if curr_bg > 0.0 && curr_bg < 1.0 && (curr_bg - target_bg).abs() > 1e-3 {
                let m = (curr_bg * (target_bg - 1.0)) / (curr_bg * (2.0 * target_bg - 1.0) - target_bg);
                for i in 0..n {
                    final_r[i] = apply_mtf_f32(final_r[i], m);
                    final_g[i] = apply_mtf_f32(final_g[i], m);
                    final_b[i] = apply_mtf_f32(final_b[i], m);
                }
            }

            // Soft-clip > 0.98
            let thresh = 0.98f32;
            let roll = 2.0f32;
            for i in 0..n {
                if final_r[i] > thresh {
                    let t = ((final_r[i] - thresh) / (1.0 - thresh)).clamp(0.0, 1.0);
                    final_r[i] = thresh + (1.0 - thresh) * (1.0 - (1.0 - t).powf(roll));
                }
                if final_g[i] > thresh {
                    let t = ((final_g[i] - thresh) / (1.0 - thresh)).clamp(0.0, 1.0);
                    final_g[i] = thresh + (1.0 - thresh) * (1.0 - (1.0 - t).powf(roll));
                }
                if final_b[i] > thresh {
                    let t = ((final_b[i] - thresh) / (1.0 - thresh)).clamp(0.0, 1.0);
                    final_b[i] = thresh + (1.0 - thresh) * (1.0 - (1.0 - t).powf(roll));
                }
            }
        }

        let (r_out, rest_out) = img.data_mut().split_at_mut(n);
        let (g_out, b_out) = rest_out.split_at_mut(n);
        r_out.copy_from_slice(&final_r);
        g_out.copy_from_slice(&final_g);
        b_out.copy_from_slice(&final_b);
    } else {
        // Mono path
        let data = img.data_mut();
        for v in data.iter_mut() {
            let a = (*v - anchor).max(0.0);
            let s = hyperbolic_stretch(a, d_val, b_val);
            *v = (s * 0.995 + 0.005).clamp(0.0, 1.0);
        }
        if p.mode == "ready_to_use" {
            let med = percentile(img.data(), 50.0);
            let target_bg = p.target_bg;
            if med > 0.0 && med < 1.0 && (med - target_bg).abs() > 1e-3 {
                let m = (med * (target_bg - 1.0)) / (med * (2.0 * target_bg - 1.0) - target_bg);
                for v in img.data_mut() {
                    *v = apply_mtf_f32(*v, m);
                }
            }
        }
    }

    Ok(())
}

pub(crate) fn exec_hms(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: HmsParams = de(p)?;
    let img = e.image_mut()?;
    execute_hms_on_image(img, &params)?;
    Ok(Outcome::msg(format!(
        "VeraLux HyperMetric Stretch applied: LogD {:.2}, b {:.2}, space {}, mode {}",
        params.log_d, params.protect_b, params.working_space, params.mode
    )))
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_hms",
        aliases: &["hms", "hypermetric"],
        usage: "veralux_hms [-log_d=2.5] [-b=1.0] [-conv=1.0] [-space=Rec.709] [-mode=ready_to_use|scientific] [-target_bg=0.20] [-grip=1.0] [-shadow=0.0] [-expansion=0.0] [-adaptive_anchor]",
        summary: "VeraLux HyperMetric Stretch: precision linear-to-nonlinear photometric stretching engine",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_hms,
        exec: exec_hms,
        params: &[],
    }
}
