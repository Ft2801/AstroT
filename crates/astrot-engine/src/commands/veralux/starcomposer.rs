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

use astrot_core::{Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StarComposerParams {
    pub log_d: f32,
    pub b_hardness: f32,
    pub color_grip: f32,
    pub shadow_convergence: f32,
    pub star_reduction: f32,
    pub optical_healing: f32,
    pub large_structure_rejection: f32,
    pub adaptive_anchor: bool,
}

impl Default for StarComposerParams {
    fn default() -> Self {
        Self {
            log_d: 5.0,
            b_hardness: 50.0,
            color_grip: 1.0,
            shadow_convergence: 0.0,
            star_reduction: 0.0,
            optical_healing: 0.0,
            large_structure_rejection: 0.0,
            adaptive_anchor: false,
        }
    }
}

pub(crate) fn parse_starcomposer(args: &[String]) -> Result<Value> {
    let mut p = StarComposerParams::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-log_d=") {
            p.log_d = words::num(v, "log_d")? as f32;
        } else if let Some(v) = a.strip_prefix("-b=") {
            p.b_hardness = words::num(v, "b")? as f32;
        } else if let Some(v) = a.strip_prefix("-grip=") {
            p.color_grip = words::num(v, "grip")? as f32;
        } else if let Some(v) = a.strip_prefix("-shadow=") {
            p.shadow_convergence = words::num(v, "shadow")? as f32;
        } else if let Some(v) = a.strip_prefix("-reduction=") {
            p.star_reduction = words::num(v, "reduction")? as f32;
        } else if let Some(v) = a.strip_prefix("-healing=") {
            p.optical_healing = words::num(v, "healing")? as f32;
        } else if let Some(v) = a.strip_prefix("-lsr=") {
            p.large_structure_rejection = words::num(v, "lsr")? as f32;
        } else if a == "-adaptive_anchor" {
            p.adaptive_anchor = true;
        }
    }
    ser(&p)
}

/// Bounded rational tone-mapping curve with toe shaping.
#[inline]
pub fn rational_tonemap(x: f32, d_val: f32, b_val: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let d = (d_val as f64).max(1e-12);
    let b = (b_val as f64).max(0.1);

    let log_d = d.log10();
    let sf = ((log_d - 1.0) / 2.0).clamp(0.0, 12.0);
    let k = 3.0f64.powf(sf);

    let u = ((b - 50.0) / 50.0).clamp(-1.5, 1.5);
    let s = u * u * u;
    let t = (1.0 + 0.60 * s).max(1e-3);

    let denom = (x as f64 + t * (1.0 - x as f64)).max(1e-9);
    let x_n = ((x as f64) / denom).clamp(0.0, 1.0);

    let den = (k - 1.0) * x_n + 1.0;
    let y = (k * x_n) / den;
    y.clamp(0.0, 1.0) as f32
}

fn gaussian_blur_1d(src: &[f32], n: usize, sigma: f32) -> Vec<f32> {
    if sigma <= 0.001 {
        return src.to_vec();
    }
    let radius = (sigma * 3.0).ceil() as usize;
    let mut kernel = Vec::with_capacity(2 * radius + 1);
    let mut sum = 0.0f32;
    for i in -(radius as i32)..=(radius as i32) {
        let v = (-(i as f32 * i as f32) / (2.0 * sigma * sigma)).exp();
        kernel.push(v);
        sum += v;
    }
    for k in kernel.iter_mut() {
        *k /= sum;
    }

    let mut dst = vec![0.0f32; n];
    let r = radius as i32;
    for i in 0..n {
        let mut s = 0.0f32;
        for (idx, &w) in kernel.iter().enumerate() {
            let pos = (i as i32 + idx as i32 - r).clamp(0, n as i32 - 1) as usize;
            s += src[pos] * w;
        }
        dst[i] = s;
    }
    dst
}

fn gaussian_blur_2d(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    if sigma <= 0.001 {
        return src.to_vec();
    }
    let mut temp = vec![0.0f32; w * h];
    let mut dst = vec![0.0f32; w * h];

    // Horizontal
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let blurred = gaussian_blur_1d(row, w, sigma);
        temp[y * w..(y + 1) * w].copy_from_slice(&blurred);
    }

    // Vertical
    let mut col = vec![0.0f32; h];
    for x in 0..w {
        for y in 0..h {
            col[y] = temp[y * w + x];
        }
        let blurred = gaussian_blur_1d(&col, h, sigma);
        for y in 0..h {
            dst[y * w + x] = blurred[y];
        }
    }

    dst
}

fn erode_2d(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    let mut dst = vec![0.0f32; w * h];
    let r = radius as i32;

    for y in 0..h {
        for x in 0..w {
            let mut min_val = f32::MAX;
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dy * dy <= r * r {
                        let sx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                        let sy = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                        let v = src[sy * w + sx];
                        if v < min_val {
                            min_val = v;
                        }
                    }
                }
            }
            dst[y * w + x] = min_val;
        }
    }
    dst
}

pub fn execute_starcomposer_on_image(img: &mut Image, p: &StarComposerParams) -> Result<()> {
    let w = img.width();
    let h = img.height();
    let n = w * h;
    let is_rgb = img.channels() >= 3;

    let weights = [0.2126f32, 0.7152, 0.0722];
    let d_val = 10.0f32.powf(p.log_d);
    let b_val = p.b_hardness;

    let anchor =
        if p.adaptive_anchor { super::hypermetric::calculate_anchor_adaptive(img.data(), img.channels(), n, weights) } else { 0.0f32 };

    if is_rgb {
        let (r, rest) = img.data().split_at(n);
        let (g, b) = rest.split_at(n);

        let mut r_anchored = vec![0.0f32; n];
        let mut g_anchored = vec![0.0f32; n];
        let mut b_anchored = vec![0.0f32; n];
        let mut l_anchored = vec![0.0f32; n];

        for i in 0..n {
            let ra = (r[i] - anchor).max(0.0);
            let ga = (g[i] - anchor).max(0.0);
            let ba = (b[i] - anchor).max(0.0);
            r_anchored[i] = ra;
            g_anchored[i] = ga;
            b_anchored[i] = ba;
            l_anchored[i] = weights[0] * ra + weights[1] * ga + weights[2] * ba;
        }

        // A. Scalar Mapping
        let mut sc_r = vec![0.0f32; n];
        let mut sc_g = vec![0.0f32; n];
        let mut sc_b = vec![0.0f32; n];
        for i in 0..n {
            sc_r[i] = rational_tonemap(r_anchored[i], d_val, b_val);
            sc_g[i] = rational_tonemap(g_anchored[i], d_val, b_val);
            sc_b[i] = rational_tonemap(b_anchored[i], d_val, b_val);
        }

        // B. Vector Mapping
        let mut out_r = vec![0.0f32; n];
        let mut out_g = vec![0.0f32; n];
        let mut out_b = vec![0.0f32; n];

        if p.color_grip > 0.001 {
            let mut l_str = vec![0.0f32; n];
            for i in 0..n {
                l_str[i] = rational_tonemap(l_anchored[i], d_val, b_val);
            }

            for i in 0..n {
                let l_safe = l_anchored[i] + 1e-9;
                let vr = (l_str[i] * (r_anchored[i] / l_safe)).clamp(0.0, 1.0);
                let vg = (l_str[i] * (g_anchored[i] / l_safe)).clamp(0.0, 1.0);
                let vb = (l_str[i] * (b_anchored[i] / l_safe)).clamp(0.0, 1.0);

                let damping = if p.shadow_convergence > 0.01 {
                    let l_ref = weights[0] * sc_r[i] + weights[1] * sc_g[i] + weights[2] * sc_b[i];
                    l_ref.powf(p.shadow_convergence)
                } else {
                    1.0
                };
                let grip = p.color_grip * damping;
                out_r[i] = vr * grip + sc_r[i] * (1.0 - grip);
                out_g[i] = vg * grip + sc_g[i] * (1.0 - grip);
                out_b[i] = vb * grip + sc_b[i] * (1.0 - grip);
            }
        } else {
            out_r = sc_r;
            out_g = sc_g;
            out_b = sc_b;
        }

        // Surgery 1: Large Structure Rejection (LSR)
        if p.large_structure_rejection > 0.001 {
            let lsr = p.large_structure_rejection.clamp(0.0, 1.0);
            let sigma = ((w.min(h) as f32) / 30.0).max(1.0);
            let lp_r = gaussian_blur_2d(&out_r, w, h, sigma);
            let lp_g = gaussian_blur_2d(&out_g, w, h, sigma);
            let lp_b = gaussian_blur_2d(&out_b, w, h, sigma);

            for i in 0..n {
                let hp_r = (out_r[i] - lp_r[i]).max(0.0);
                let hp_g = (out_g[i] - lp_g[i]).max(0.0);
                let hp_b = (out_b[i] - lp_b[i]).max(0.0);
                out_r[i] = out_r[i] * (1.0 - lsr) + hp_r * lsr;
                out_g[i] = out_g[i] * (1.0 - lsr) + hp_g * lsr;
                out_b[i] = out_b[i] * (1.0 - lsr) + hp_b * lsr;
            }
        }

        // Surgery 2: Optical healing in YCbCr
        if p.optical_healing > 0.001 {
            let sigma = p.optical_healing.clamp(0.5, 10.0);
            let mut y_ch = vec![0.0f32; n];
            let mut cb_ch = vec![0.0f32; n];
            let mut cr_ch = vec![0.0f32; n];
            for i in 0..n {
                let r_val = out_r[i];
                let g_val = out_g[i];
                let b_val = out_b[i];
                y_ch[i] = 0.299 * r_val + 0.587 * g_val + 0.114 * b_val;
                cb_ch[i] = -0.168736 * r_val - 0.331264 * g_val + 0.5 * b_val;
                cr_ch[i] = 0.5 * r_val - 0.418688 * g_val - 0.081312 * b_val;
            }

            let cb_blur = gaussian_blur_2d(&cb_ch, w, h, sigma);
            let cr_blur = gaussian_blur_2d(&cr_ch, w, h, sigma);

            for i in 0..n {
                let y_val = y_ch[i];
                let cb_val = cb_blur[i];
                let cr_val = cr_blur[i];
                out_r[i] = (y_val + 1.402 * cr_val).clamp(0.0, 1.0);
                out_g[i] = (y_val - 0.344136 * cb_val - 0.714136 * cr_val).clamp(0.0, 1.0);
                out_b[i] = (y_val + 1.772 * cb_val).clamp(0.0, 1.0);
            }
        }

        // Surgery 3: Star reduction
        if p.star_reduction > 0.001 {
            let red = p.star_reduction.clamp(0.0, 1.0);
            let r_radius = if red < 0.5 { 1 } else { 2 };
            let er_r = erode_2d(&out_r, w, h, r_radius);
            let er_g = erode_2d(&out_g, w, h, r_radius);
            let er_b = erode_2d(&out_b, w, h, r_radius);

            for i in 0..n {
                out_r[i] = out_r[i] * (1.0 - red) + er_r[i] * red;
                out_g[i] = out_g[i] * (1.0 - red) + er_g[i] * red;
                out_b[i] = out_b[i] * (1.0 - red) + er_b[i] * red;
            }
        }

        let (r_out, rest_out) = img.data_mut().split_at_mut(n);
        let (g_out, b_out) = rest_out.split_at_mut(n);
        r_out.copy_from_slice(&out_r);
        g_out.copy_from_slice(&out_g);
        b_out.copy_from_slice(&out_b);
    } else {
        let data = img.data_mut();
        for v in data.iter_mut() {
            let a = (*v - anchor).max(0.0);
            *v = rational_tonemap(a, d_val, b_val);
        }
    }

    Ok(())
}

pub(crate) fn exec_starcomposer(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: StarComposerParams = de(p)?;
    let img = e.image_mut()?;
    execute_starcomposer_on_image(img, &params)?;
    Ok(Outcome::msg(format!(
        "VeraLux StarComposer applied: LogD {:.1}, b {:.1}, grip {:.2}, reduction {:.2}",
        params.log_d, params.b_hardness, params.color_grip, params.star_reduction
    )))
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_starcomposer",
        aliases: &["starcomposer"],
        usage: "veralux_starcomposer [-log_d=5.0] [-b=50.0] [-grip=1.0] [-shadow=0.0] [-reduction=0.0] [-healing=0.0] [-lsr=0.0] [-adaptive_anchor]",
        summary: "VeraLux StarComposer: photometric star reconstruction with rational tone-mapping and optical healing",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_starcomposer,
        exec: exec_starcomposer,
        params: &[],
    }
}
