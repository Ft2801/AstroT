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

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectraParams {
    pub shadow_auth: f32,
    pub protect_stars: bool,
    pub hue_red: f32,
    pub sat_red: f32,
    pub hue_yellow: f32,
    pub sat_yellow: f32,
    pub hue_green: f32,
    pub sat_green: f32,
    pub hue_cyan: f32,
    pub sat_cyan: f32,
    pub hue_blue: f32,
    pub sat_blue: f32,
    pub hue_magenta: f32,
    pub sat_magenta: f32,
}

impl Default for VectraParams {
    fn default() -> Self {
        Self {
            shadow_auth: 50.0,
            protect_stars: true,
            hue_red: 0.0,
            sat_red: 0.0,
            hue_yellow: 0.0,
            sat_yellow: 0.0,
            hue_green: 0.0,
            sat_green: 0.0,
            hue_cyan: 0.0,
            sat_cyan: 0.0,
            hue_blue: 0.0,
            sat_blue: 0.0,
            hue_magenta: 0.0,
            sat_magenta: 0.0,
        }
    }
}

pub(crate) fn parse_vectra(args: &[String]) -> Result<Value> {
    let mut p = VectraParams::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-shadow_auth=") {
            p.shadow_auth = words::num(v, "shadow_auth")? as f32;
        } else if a == "-no_stars" {
            p.protect_stars = false;
        } else if let Some(v) = a.strip_prefix("-h_red=") {
            p.hue_red = words::num(v, "h_red")? as f32;
        } else if let Some(v) = a.strip_prefix("-s_red=") {
            p.sat_red = words::num(v, "s_red")? as f32;
        } else if let Some(v) = a.strip_prefix("-h_yellow=") {
            p.hue_yellow = words::num(v, "h_yellow")? as f32;
        } else if let Some(v) = a.strip_prefix("-s_yellow=") {
            p.sat_yellow = words::num(v, "s_yellow")? as f32;
        } else if let Some(v) = a.strip_prefix("-h_green=") {
            p.hue_green = words::num(v, "h_green")? as f32;
        } else if let Some(v) = a.strip_prefix("-s_green=") {
            p.sat_green = words::num(v, "s_green")? as f32;
        } else if let Some(v) = a.strip_prefix("-h_cyan=") {
            p.hue_cyan = words::num(v, "h_cyan")? as f32;
        } else if let Some(v) = a.strip_prefix("-s_cyan=") {
            p.sat_cyan = words::num(v, "s_cyan")? as f32;
        } else if let Some(v) = a.strip_prefix("-h_blue=") {
            p.hue_blue = words::num(v, "h_blue")? as f32;
        } else if let Some(v) = a.strip_prefix("-s_blue=") {
            p.sat_blue = words::num(v, "s_blue")? as f32;
        } else if let Some(v) = a.strip_prefix("-h_magenta=") {
            p.hue_magenta = words::num(v, "h_magenta")? as f32;
        } else if let Some(v) = a.strip_prefix("-s_magenta=") {
            p.sat_magenta = words::num(v, "s_magenta")? as f32;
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

fn box_blur_3x3(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut dst = vec![0.0f32; w * h];
    for y in 0..h {
        let ym1 = y.saturating_sub(1);
        let yp1 = (y + 1).min(h - 1);
        for x in 0..w {
            let xm1 = x.saturating_sub(1);
            let xp1 = (x + 1).min(w - 1);

            let sum = src[ym1 * w + xm1]
                + src[ym1 * w + x]
                + src[ym1 * w + xp1]
                + src[y * w + xm1]
                + src[y * w + x]
                + src[y * w + xp1]
                + src[yp1 * w + xm1]
                + src[yp1 * w + x]
                + src[yp1 * w + xp1];
            dst[y * w + x] = sum / 9.0;
        }
    }
    dst
}

pub fn execute_vectra_on_image(img: &mut Image, p: &VectraParams) -> Result<()> {
    if img.channels() < 3 {
        return Err(Error::param("veralux_vectra", "RGB image with 3 channels required"));
    }
    let w = img.width();
    let h = img.height();
    let n = w * h;

    // 1. Convert RGB to CIELAB
    let (r, rest) = img.data().split_at(n);
    let (g, b) = rest.split_at(n);
    let mut bgr = vec![0.0f32; n * 3];
    for i in 0..n {
        bgr[i * 3] = b[i];
        bgr[i * 3 + 1] = g[i];
        bgr[i * 3 + 2] = r[i];
    }
    let mut lab = vec![0.0f32; n * 3];
    astrot_cv::lab::bgr_to_lab_32f(&bgr, &mut lab, n);

    let mut l_plane = vec![0.0f32; n];
    let mut a_plane = vec![0.0f32; n];
    let mut b_plane = vec![0.0f32; n];
    for i in 0..n {
        l_plane[i] = lab[i * 3];
        a_plane[i] = lab[i * 3 + 1];
        b_plane[i] = lab[i * 3 + 2];
    }

    // 2. Polar coordinates (C, H_deg)
    let mut c_plane = vec![0.0f32; n];
    let mut h_deg = vec![0.0f32; n];
    let rad_to_deg = 180.0f32 / std::f32::consts::PI;

    for i in 0..n {
        let a_val = a_plane[i];
        let b_val = b_plane[i];
        let chroma = (a_val * a_val + b_val * b_val).sqrt();
        let angle_rad = b_val.atan2(a_val);
        let mut deg = angle_rad * rad_to_deg;
        if deg < 0.0 {
            deg += 360.0;
        }
        c_plane[i] = chroma;
        h_deg[i] = deg;
    }

    // 3. Protection Mask
    let mut l_norm = vec![0.0f32; n];
    for i in 0..n {
        l_norm[i] = l_plane[i] / 100.0;
    }
    let (_med, sigma) = {
        let stride = (n / 200_000).max(1);
        let mut s: Vec<f32> = l_norm.iter().step_by(stride).copied().collect();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let med = s[s.len() / 2];
        let mut diffs: Vec<f32> = s.iter().map(|&v| (v - med).abs()).collect();
        diffs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        (med, (diffs[diffs.len() / 2] * 1.4826).max(1e-6))
    };

    let bg = percentile(&l_norm, 25.0);
    let sigma_thresh = p.shadow_auth / 20.0;
    let noise_floor = bg + sigma_thresh * sigma;

    let mut signal_mask = vec![0.0f32; n];
    for i in 0..n {
        signal_mask[i] = ((l_norm[i] - noise_floor) / (2.0 * sigma + 1e-9)).clamp(0.0, 1.0);
    }
    signal_mask = box_blur_3x3(&signal_mask, w, h);

    let star_mask = if p.protect_stars {
        // Quick 2-scale Laplacian star energy proxy
        let mut sm = vec![1.0f32; n];
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let lap = (l_norm[(y - 1) * w + x] + l_norm[(y + 1) * w + x] + l_norm[y * w + x - 1] + l_norm[y * w + x + 1]
                    - 4.0 * l_norm[y * w + x])
                    .abs()
                    * 100.0;
                let s_val = ((lap - 1.5) * 0.5).clamp(0.0, 1.0);
                sm[y * w + x] = 1.0 - s_val;
            }
        }
        sm
    } else {
        vec![1.0f32; n]
    };

    let mut global_mask = vec![0.0f32; n];
    for i in 0..n {
        let c_rel = c_plane[i] / (l_plane[i] + 1.0);
        let mut chroma_stability = ((c_rel - 0.015) / 0.07).clamp(0.0, 1.0);
        let assist = 0.25 * ((signal_mask[i] - 0.10) / 0.30).clamp(0.0, 1.0);
        if assist > chroma_stability {
            chroma_stability = assist;
        }

        global_mask[i] = star_mask[i] * chroma_stability * (0.15 + 0.85 * signal_mask[i]);
    }

    // 4. Vector Manipulation across 6 targets
    let vectors: [(&str, f32, f32, f32); 6] = [
        ("Red", 0.0, p.hue_red, p.sat_red),
        ("Yellow", 60.0, p.hue_yellow, p.sat_yellow),
        ("Green", 120.0, p.hue_green, p.sat_green),
        ("Cyan", 180.0, p.hue_cyan, p.sat_cyan),
        ("Blue", 240.0, p.hue_blue, p.sat_blue),
        ("Magenta", 300.0, p.hue_magenta, p.sat_magenta),
    ];

    let two_sigma_sq = 2.0 * 30.0 * 30.0;
    let deg_to_rad = std::f32::consts::PI / 180.0f32;

    for i in 0..n {
        let m = global_mask[i];
        if m < 1e-5 {
            continue;
        }

        let orig_h = h_deg[i];
        let mut total_h_shift = 0.0f32;
        let mut total_s_gain = 0.0f32;

        for &(_, tgt, h_shift, s_boost) in &vectors {
            if h_shift.abs() < 1e-4 && s_boost.abs() < 1e-4 {
                continue;
            }

            let diff = (orig_h - tgt).abs();
            let ang_dist = diff.min(360.0 - diff);
            let weight = (-(ang_dist * ang_dist) / two_sigma_sq).exp();

            total_h_shift += h_shift * weight;
            total_s_gain += s_boost * weight;
        }

        let mut final_h = orig_h + total_h_shift * m;
        final_h = (final_h % 360.0 + 360.0) % 360.0;

        let final_c = (c_plane[i] * (1.0 + total_s_gain * m)).max(0.0);

        let h_rad = final_h * deg_to_rad;
        a_plane[i] = final_c * h_rad.cos();
        b_plane[i] = final_c * h_rad.sin();
    }

    // 5. Reassemble LAB keeping ORIGINAL L (Luminance Lock)
    for i in 0..n {
        lab[i * 3] = l_plane[i];
        lab[i * 3 + 1] = a_plane[i];
        lab[i * 3 + 2] = b_plane[i];
    }

    // 6. Convert back to RGB
    astrot_cv::lab::lab_to_bgr_32f(&lab, &mut bgr, n);
    let (r_out, rest_out) = img.data_mut().split_at_mut(n);
    let (g_out, b_out) = rest_out.split_at_mut(n);
    for i in 0..n {
        b_out[i] = bgr[i * 3].clamp(0.0, 1.0);
        g_out[i] = bgr[i * 3 + 1].clamp(0.0, 1.0);
        r_out[i] = bgr[i * 3 + 2].clamp(0.0, 1.0);
    }

    Ok(())
}

pub(crate) fn exec_vectra(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: VectraParams = de(p)?;
    let img = e.image_mut()?;
    execute_vectra_on_image(img, &params)?;
    Ok(Outcome::msg(format!(
        "VeraLux Vectra applied: shadow auth {:.1}, red H={:.1}/S={:.2}, cyan H={:.1}/S={:.2}",
        params.shadow_auth, params.hue_red, params.sat_red, params.hue_cyan, params.sat_cyan
    )))
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_vectra",
        aliases: &["vectra"],
        usage: "veralux_vectra [-shadow_auth=50.0] [-no_stars] [-h_red=0] [-s_red=0] [-h_cyan=0] [-s_cyan=0] ...",
        summary: "VeraLux Vectra: surgical color grading engine operating in LCH vector space with luminance lock",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_vectra,
        exec: exec_vectra,
        params: &[],
    }
}
