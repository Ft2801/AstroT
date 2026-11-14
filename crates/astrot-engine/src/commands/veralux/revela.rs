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
// This file is derived from VeraLux Revela version 1.0.2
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
pub struct RevelaParams {
    pub texture_amt: f32,
    pub structure_amt: f32,
    pub shadow_auth: f32,
    pub protect_stars: bool,
    pub return_mask: bool,
}

impl Default for RevelaParams {
    fn default() -> Self {
        Self { texture_amt: 0.0, structure_amt: 0.0, shadow_auth: 50.0, protect_stars: true, return_mask: false }
    }
}

pub(crate) fn parse_revela(args: &[String]) -> Result<Value> {
    let mut p = RevelaParams::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-texture=") {
            p.texture_amt = words::num(v, "texture")? as f32;
        } else if let Some(v) = a.strip_prefix("-structure=") {
            p.structure_amt = words::num(v, "structure")? as f32;
        } else if let Some(v) = a.strip_prefix("-shadow_auth=") {
            p.shadow_auth = words::num(v, "shadow_auth")? as f32;
        } else if a == "-no_stars" {
            p.protect_stars = false;
        } else if a == "-mask" {
            p.return_mask = true;
        }
    }
    ser(&p)
}

fn box_blur(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    let mut temp = vec![0.0f32; w * h];
    let mut dst = vec![0.0f32; w * h];

    let r = radius as i32;
    let inv_k = 1.0f32 / ((2 * r + 1) as f32);

    // Horizontal pass
    for y in 0..h {
        let row_offset = y * w;
        for x in 0..w {
            let mut sum = 0.0f32;
            for k in -r..=r {
                let sx = (x as i32 + k).clamp(0, w as i32 - 1) as usize;
                sum += src[row_offset + sx];
            }
            temp[row_offset + x] = sum * inv_k;
        }
    }

    // Vertical pass
    for x in 0..w {
        for y in 0..h {
            let mut sum = 0.0f32;
            for k in -r..=r {
                let sy = (y as i32 + k).clamp(0, h as i32 - 1) as usize;
                sum += temp[sy * w + x];
            }
            dst[y * w + x] = sum * inv_k;
        }
    }

    dst
}

/// Separable 1D B3-spline a trous convolution: kernel [1, 4, 6, 4, 1] / 16 with step 2^s.
fn convolve_atrous_b3(src: &[f32], w: usize, h: usize, step: usize) -> Vec<f32> {
    let mut temp = vec![0.0f32; w * h];
    let mut dst = vec![0.0f32; w * h];
    let step = step as i32;

    // Horizontal
    for y in 0..h {
        let row_offset = y * w;
        for x in 0..w {
            let xi = x as i32;
            let p_m2 = src[row_offset + (xi - 2 * step).clamp(0, w as i32 - 1) as usize];
            let p_m1 = src[row_offset + (xi - step).clamp(0, w as i32 - 1) as usize];
            let p_c = src[row_offset + x];
            let p_p1 = src[row_offset + (xi + step).clamp(0, w as i32 - 1) as usize];
            let p_p2 = src[row_offset + (xi + 2 * step).clamp(0, w as i32 - 1) as usize];

            temp[row_offset + x] = (p_m2 + 4.0 * p_m1 + 6.0 * p_c + 4.0 * p_p1 + p_p2) / 16.0;
        }
    }

    // Vertical
    for x in 0..w {
        for y in 0..h {
            let yi = y as i32;
            let p_m2 = temp[(yi - 2 * step).clamp(0, h as i32 - 1) as usize * w + x];
            let p_m1 = temp[(yi - step).clamp(0, h as i32 - 1) as usize * w + x];
            let p_c = temp[y * w + x];
            let p_p1 = temp[(yi + step).clamp(0, h as i32 - 1) as usize * w + x];
            let p_p2 = temp[(yi + 2 * step).clamp(0, h as i32 - 1) as usize * w + x];

            dst[y * w + x] = (p_m2 + 4.0 * p_m1 + 6.0 * p_c + 4.0 * p_p1 + p_p2) / 16.0;
        }
    }

    dst
}

fn calc_median_mad(data: &[f32]) -> (f32, f32) {
    if data.is_empty() {
        return (0.0, 1e-6);
    }
    let stride = (data.len() / 200_000).max(1);
    let mut s: Vec<f32> = data.iter().step_by(stride).copied().collect();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = s[s.len() / 2];

    let mut diffs: Vec<f32> = s.iter().map(|&v| (v - med).abs()).collect();
    diffs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mad = diffs[diffs.len() / 2] * 1.4826;
    (med, mad.max(1e-6))
}

pub fn execute_revela_on_image(img: &mut Image, p: &RevelaParams) -> Result<()> {
    let w = img.width();
    let h = img.height();
    let n = w * h;
    let is_rgb = img.channels() >= 3;

    // 1. Prepare Luminance plane
    let lab_data = if is_rgb {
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
        Some((lab, bgr))
    } else {
        None
    };

    let mut l_plane = if let Some((ref lab, _)) = lab_data {
        let mut l = vec![0.0f32; n];
        for i in 0..n {
            l[i] = lab[i * 3];
        }
        l
    } else {
        let mut l = vec![0.0f32; n];
        for i in 0..n {
            l[i] = img.data()[i] * 100.0;
        }
        l
    };

    // 2. A trous wavelet decomposition with 6 scales
    let n_scales = 6usize;
    let mut planes = Vec::with_capacity(n_scales);
    let mut current = l_plane.clone();

    for s in 0..n_scales {
        let step = 1usize << s;
        let smooth = convolve_atrous_b3(&current, w, h, step);
        let mut detail = vec![0.0f32; n];
        for i in 0..n {
            detail[i] = current[i] - smooth[i];
        }
        planes.push(detail);
        current = smooth;
    }
    let residual = current;

    // 3. Signal mask
    let sigma_thresh = (p.shadow_auth * 0.12) - 3.0;
    let mut l_norm = vec![0.0f32; n];
    for i in 0..n {
        l_norm[i] = l_plane[i] / 100.0;
    }
    let (med, sigma) = calc_median_mad(&l_norm);
    let noise_floor = med + sigma_thresh * sigma;

    let mut signal_mask = vec![0.0f32; n];
    for i in 0..n {
        signal_mask[i] = ((l_norm[i] - noise_floor) / (2.0 * sigma + 1e-9)).clamp(0.0, 1.0);
    }
    signal_mask = box_blur(&signal_mask, w, h, 1);

    // 4. Star protection map
    let (star_mask, star_mask_str) = if p.protect_stars {
        let mut energy = vec![0.0f32; n];
        for i in 0..n {
            let e_fine = planes[0][i].abs() + planes[1][i].abs();
            let e_mid = planes[2][i].abs() + planes[3][i].abs();
            energy[i] = e_fine + 0.5 * e_mid;
        }
        let (e_med, e_sigma) = calc_median_mad(&energy);
        let thr = e_med + 4.0 * e_sigma;
        let width = 2.0 * e_sigma;

        let mut sm = vec![0.0f32; n];
        for i in 0..n {
            sm[i] = ((energy[i] - thr) / (width + 1e-9)).clamp(0.0, 1.0);
        }
        sm = box_blur(&sm, w, h, 2);
        for v in sm.iter_mut() {
            *v = (*v * 1.5).clamp(0.0, 1.0);
        }
        sm = box_blur(&sm, w, h, 2);

        let mut prot = vec![0.0f32; n];
        let mut prot_str = vec![0.0f32; n];
        for i in 0..n {
            let p = (1.0 - sm[i]).clamp(0.0, 1.0);
            prot[i] = p;
            prot_str[i] = (p * p).clamp(0.0, 1.0);
        }
        (prot, prot_str)
    } else {
        (vec![1.0f32; n], vec![1.0f32; n])
    };

    let mut active_tex = vec![0.0f32; n];
    let mut active_str = vec![0.0f32; n];
    for i in 0..n {
        active_tex[i] = signal_mask[i] * star_mask[i];
        active_str[i] = signal_mask[i] * star_mask_str[i];
    }

    if p.return_mask {
        for c in 0..img.channels() {
            let ch_data = &mut img.data_mut()[c * n..(c + 1) * n];
            ch_data.copy_from_slice(&active_str);
        }
        return Ok(());
    }

    // 5. Plane boost
    let t_gain = 1.0 + (p.texture_amt * 1.5);
    for i in 0..n {
        planes[0][i] *= 1.0 + (t_gain - 1.0) * active_tex[i];
        planes[1][i] *= 1.0 + (t_gain - 1.0) * active_tex[i];
    }

    let s_gain = 1.0 + (p.structure_amt * 1.0);
    for i in 0..n {
        planes[2][i] *= 1.0 + (s_gain - 1.0) * active_str[i];
        planes[3][i] *= 1.0 + (s_gain - 1.0) * active_str[i];
        planes[4][i] *= 1.0 + (s_gain - 1.0) * active_str[i];
    }

    // 6. Reconstruct L
    for i in 0..n {
        let mut sum = residual[i];
        for k in 0..n_scales {
            sum += planes[k][i];
        }
        l_plane[i] = sum.clamp(0.0, 100.0);
    }

    if let Some((mut lab, mut bgr)) = lab_data {
        for i in 0..n {
            lab[i * 3] = l_plane[i];
        }
        astrot_cv::lab::lab_to_bgr_32f(&lab, &mut bgr, n);
        let (r_out, rest_out) = img.data_mut().split_at_mut(n);
        let (g_out, b_out) = rest_out.split_at_mut(n);
        for i in 0..n {
            b_out[i] = bgr[i * 3].clamp(0.0, 1.0);
            g_out[i] = bgr[i * 3 + 1].clamp(0.0, 1.0);
            r_out[i] = bgr[i * 3 + 2].clamp(0.0, 1.0);
        }
    } else {
        let data = img.data_mut();
        for i in 0..n {
            data[i] = (l_plane[i] / 100.0).clamp(0.0, 1.0);
        }
    }

    Ok(())
}

pub(crate) fn exec_revela(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: RevelaParams = de(p)?;
    let img = e.image_mut()?;
    execute_revela_on_image(img, &params)?;
    Ok(Outcome::msg(format!(
        "VeraLux Revela applied: texture {:.2}, structure {:.2}, shadow auth {:.1}",
        params.texture_amt, params.structure_amt, params.shadow_auth
    )))
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_revela",
        aliases: &["revela"],
        usage: "veralux_revela [-texture=0.0] [-structure=0.0] [-shadow_auth=50.0] [-no_stars] [-mask]",
        summary: "VeraLux Revela: multiscale structure and micro-contrast enhancement engine",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_revela,
        exec: exec_revela,
        params: &[],
    }
}
