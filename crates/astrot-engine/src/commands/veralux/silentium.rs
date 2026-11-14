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
// This file is derived from VeraLux Silentium version 1.0.3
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

// Daubechies-2 (db2) filter coefficients
const DB2_H: [f32; 4] = [0.4829629131445341, 0.8365163037378079, 0.2241438680420134, -0.1294095225512604];

const DB2_G: [f32; 4] = [-0.1294095225512604, -0.2241438680420134, 0.8365163037378079, -0.4829629131445341];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SilentiumParams {
    pub intensity: f32,
    pub detail_guard: f32,
    pub adaptive_noise: bool,
    pub enable_chroma: bool,
    pub chroma_strength: f32,
    pub deep_smooth: f32,
}

impl Default for SilentiumParams {
    fn default() -> Self {
        Self { intensity: 50.0, detail_guard: 50.0, adaptive_noise: true, enable_chroma: false, chroma_strength: 50.0, deep_smooth: 0.0 }
    }
}

pub(crate) fn parse_silentium(args: &[String]) -> Result<Value> {
    let mut p = SilentiumParams::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-intensity=") {
            p.intensity = words::num(v, "intensity")? as f32;
        } else if let Some(v) = a.strip_prefix("-guard=") {
            p.detail_guard = words::num(v, "guard")? as f32;
        } else if a == "-no_adaptive" {
            p.adaptive_noise = false;
        } else if a == "-chroma" {
            p.enable_chroma = true;
        } else if let Some(v) = a.strip_prefix("-chroma_strength=") {
            p.chroma_strength = words::num(v, "chroma_strength")? as f32;
        } else if let Some(v) = a.strip_prefix("-deep_smooth=") {
            p.deep_smooth = words::num(v, "deep_smooth")? as f32;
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

/// Estimate noise map per 64x64 block using robust MAD.
pub fn estimate_noise_map(channel: &[f32], w: usize, h: usize, block_size: usize) -> Vec<f32> {
    let mut map = vec![0.0f32; w * h];
    let mut block_sigmas = Vec::new();

    for by in (0..h).step_by(block_size) {
        let ey = (by + block_size).min(h);
        for bx in (0..w).step_by(block_size) {
            let ex = (bx + block_size).min(w);
            let mut patch = Vec::with_capacity((ey - by) * (ex - bx));
            for y in by..ey {
                for x in bx..ex {
                    patch.push(channel[y * w + x]);
                }
            }
            patch.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let med = patch[patch.len() / 2];

            let mut diffs: Vec<f32> = patch.iter().map(|&v| (v - med).abs()).collect();
            diffs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let mad = diffs[diffs.len() / 2] * 1.4826;
            let sigma = if mad > 1e-7 { mad } else { 1e-6 };
            block_sigmas.push(sigma);

            for y in by..ey {
                for x in bx..ex {
                    map[y * w + x] = sigma;
                }
            }
        }
    }

    block_sigmas.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let global_med = if !block_sigmas.is_empty() { block_sigmas[block_sigmas.len() / 2] } else { 1e-6 };

    for v in map.iter_mut() {
        if *v <= 1e-7 {
            *v = global_med;
        }
    }
    map
}

pub fn compute_signal_probability(channel: &[f32]) -> Vec<f32> {
    let n = channel.len();
    let stride = (n / 200_000).max(1);
    let mut s: Vec<f32> = channel.iter().step_by(stride).copied().collect();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = s[s.len() / 2];

    let mut diffs: Vec<f32> = s.iter().map(|&v| (v - med).abs()).collect();
    diffs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mad = diffs[diffs.len() / 2] * 1.4826;
    let sigma = if mad > 1e-7 { mad } else { 1e-6 };

    let low_thr = med + 1.0 * sigma;
    let high_thr = med + 3.5 * sigma;
    let diff = (high_thr - low_thr).max(1e-9);

    let mut prob = vec![0.0f32; n];
    for i in 0..n {
        prob[i] = ((channel[i] - low_thr) / diff).clamp(0.0, 1.0);
    }
    prob
}

pub fn compute_edge_map(l: &[f32], w: usize, h: usize) -> Vec<f32> {
    let n = w * h;
    // Auto stretch proxy
    let (med, mad) = {
        let stride = (n / 200_000).max(1);
        let mut s: Vec<f32> = l.iter().step_by(stride).copied().collect();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let med = s[s.len() / 2];
        let mut diffs: Vec<f32> = s.iter().map(|&v| (v - med).abs()).collect();
        diffs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        (med, (diffs[diffs.len() / 2] * 1.4826).max(0.001))
    };

    let shadows = (med - 2.8 * mad).max(0.0);
    let x = ((med - shadows) / (1.0 - shadows + 1e-9)).clamp(0.0, 1.0);
    let target_bg = 0.25f32;
    let midtones = if (x - target_bg).abs() < 1e-5 || (2.0 * x * target_bg - x - target_bg).abs() < 1e-6 {
        0.5
    } else {
        ((x * (target_bg - 1.0)) / (2.0 * x * target_bg - x - target_bg)).clamp(0.01, 0.99)
    };

    let mut l_str = vec![0.0f32; n];
    let num_m = midtones - 1.0;
    let den_m1 = 2.0 * midtones - 1.0;
    for i in 0..n {
        let xp = ((l[i] - shadows) / (1.0 - shadows + 1e-9)).clamp(0.0, 1.0);
        let den = den_m1 * xp - midtones;
        l_str[i] = if den.abs() > 1e-9 { (num_m * xp / den).clamp(0.0, 1.0) } else { 0.0 };
    }

    // Sobel gradients
    let mut mag = vec![0.0f32; n];
    for y in 0..h {
        let ym1 = y.saturating_sub(1);
        let yp1 = (y + 1).min(h - 1);
        for x in 0..w {
            let xm1 = x.saturating_sub(1);
            let xp1 = (x + 1).min(w - 1);

            let gx = -l_str[ym1 * w + xm1] + l_str[ym1 * w + xp1] - 2.0 * l_str[y * w + xm1] + 2.0 * l_str[y * w + xp1]
                - l_str[yp1 * w + xm1]
                + l_str[yp1 * w + xp1];

            let gy = -l_str[ym1 * w + xm1] - 2.0 * l_str[ym1 * w + x] - l_str[ym1 * w + xp1]
                + l_str[yp1 * w + xm1]
                + 2.0 * l_str[yp1 * w + x]
                + l_str[yp1 * w + xp1];

            mag[y * w + x] = (gx * gx + gy * gy).sqrt();
        }
    }

    let p98 = percentile(&mag, 98.0).max(1e-6);
    for v in mag.iter_mut() {
        *v = (*v / p98).clamp(0.0, 1.0);
    }
    mag
}

/// 1D convolution with dilated filter and symmetric boundary condition.
fn convolve_1d_dilated(src: &[f32], n: usize, filter: &[f32], step: usize) -> Vec<f32> {
    let mut dst = vec![0.0f32; n];
    let k_len = filter.len();
    let half_len = (k_len / 2) * step;

    for i in 0..n {
        let mut sum = 0.0f32;
        for (k_idx, &coeff) in filter.iter().enumerate() {
            let offset = (k_idx * step) as i32 - half_len as i32;
            let mut pos = i as i32 + offset;
            if pos < 0 {
                pos = -pos;
            }
            if pos >= n as i32 {
                pos = 2 * (n as i32 - 1) - pos;
            }
            let valid_pos = (pos as usize).min(n - 1);
            sum += src[valid_pos] * coeff;
        }
        dst[i] = sum;
    }
    dst
}

/// Stationary Wavelet Transform 2D decomposition step: yields (LL, LH, HL, HH).
fn swt2_step(a: &[f32], w: usize, h: usize, step: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
    // 1. Horizontal pass
    let mut low_h = vec![0.0f32; w * h];
    let mut high_h = vec![0.0f32; w * h];

    for y in 0..h {
        let row = &a[y * w..(y + 1) * w];
        let l_row = convolve_1d_dilated(row, w, &DB2_H, step);
        let h_row = convolve_1d_dilated(row, w, &DB2_G, step);
        low_h[y * w..(y + 1) * w].copy_from_slice(&l_row);
        high_h[y * w..(y + 1) * w].copy_from_slice(&h_row);
    }

    // 2. Vertical pass
    let mut ll = vec![0.0f32; w * h];
    let mut lh = vec![0.0f32; w * h];
    let mut hl = vec![0.0f32; w * h];
    let mut hh = vec![0.0f32; w * h];

    let mut col_in = vec![0.0f32; h];
    for x in 0..w {
        for y in 0..h {
            col_in[y] = low_h[y * w + x];
        }
        let l_col = convolve_1d_dilated(&col_in, h, &DB2_H, step);
        let h_col = convolve_1d_dilated(&col_in, h, &DB2_G, step);
        for y in 0..h {
            ll[y * w + x] = l_col[y];
            lh[y * w + x] = h_col[y];
        }

        for y in 0..h {
            col_in[y] = high_h[y * w + x];
        }
        let l_col = convolve_1d_dilated(&col_in, h, &DB2_H, step);
        let h_col = convolve_1d_dilated(&col_in, h, &DB2_G, step);
        for y in 0..h {
            hl[y * w + x] = l_col[y];
            hh[y * w + x] = h_col[y];
        }
    }

    (ll, lh, hl, hh)
}

/// Stationary Wavelet Transform 2D synthesis step from (LL, LH, HL, HH).
fn iswt2_step(ll: &[f32], lh: &[f32], hl: &[f32], hh: &[f32], w: usize, h: usize, step: usize) -> Vec<f32> {
    // Reverse filters
    let mut h_rev = DB2_H;
    h_rev.reverse();
    let mut g_rev = DB2_G;
    g_rev.reverse();

    let mut low_h = vec![0.0f32; w * h];
    let mut high_h = vec![0.0f32; w * h];

    let mut col_ll = vec![0.0f32; h];
    let mut col_lh = vec![0.0f32; h];
    let mut col_hl = vec![0.0f32; h];
    let mut col_hh = vec![0.0f32; h];

    for x in 0..w {
        for y in 0..h {
            col_ll[y] = ll[y * w + x];
            col_lh[y] = lh[y * w + x];
            col_hl[y] = hl[y * w + x];
            col_hh[y] = hh[y * w + x];
        }
        let rec_l1 = convolve_1d_dilated(&col_ll, h, &h_rev, step);
        let rec_h1 = convolve_1d_dilated(&col_lh, h, &g_rev, step);
        let rec_l2 = convolve_1d_dilated(&col_hl, h, &h_rev, step);
        let rec_h2 = convolve_1d_dilated(&col_hh, h, &g_rev, step);

        for y in 0..h {
            low_h[y * w + x] = (rec_l1[y] + rec_h1[y]) * 0.5;
            high_h[y * w + x] = (rec_l2[y] + rec_h2[y]) * 0.5;
        }
    }

    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        let row_l = &low_h[y * w..(y + 1) * w];
        let row_h = &high_h[y * w..(y + 1) * w];
        let rec1 = convolve_1d_dilated(row_l, w, &h_rev, step);
        let rec2 = convolve_1d_dilated(row_h, w, &g_rev, step);
        for x in 0..w {
            out[y * w + x] = (rec1[x] + rec2[x]) * 0.5;
        }
    }

    out
}

#[inline]
fn soft_threshold(c: f32, thr: f32) -> f32 {
    if c > thr {
        c - thr
    } else if c < -thr {
        c + thr
    } else {
        0.0
    }
}

pub fn denoise_channel_swt(
    channel: &[f32],
    w: usize,
    h: usize,
    intensity: f32,
    detail_guard: f32,
    adaptive_noise: bool,
    deep_smooth: f32,
    is_chroma: bool,
) -> Vec<f32> {
    let n = w * h;
    let sigma_map = if adaptive_noise {
        estimate_noise_map(channel, w, h, 64)
    } else {
        let stride = (n / 200_000).max(1);
        let mut s: Vec<f32> = channel.iter().step_by(stride).copied().collect();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let med = s[s.len() / 2];
        let mut diffs: Vec<f32> = s.iter().map(|&v| (v - med).abs()).collect();
        diffs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let sig = (diffs[diffs.len() / 2] * 1.4826).max(1e-6);
        vec![sig; n]
    };

    let edge_map = compute_edge_map(channel, w, h);
    let signal_map = compute_signal_probability(channel);

    let max_levels = 4usize;
    let layer_weights = [0.60f32, 0.80, 1.0, 1.0];
    let base_sigma_mult = 4.5f32 * (intensity / 100.0);

    let mut bands = Vec::with_capacity(max_levels);
    let mut current_approx = channel.to_vec();

    for level in 0..max_levels {
        let step = 1usize << level;
        let (ll, lh, hl, hh) = swt2_step(&current_approx, w, h, step);
        bands.push((lh, hl, hh));
        current_approx = ll;
    }

    // Apply thresholds to bands
    for (i, (lh, hl, hh)) in bands.iter_mut().enumerate() {
        let w_layer = layer_weights[i];
        let level_idx = max_levels - i;
        let scale = (1usize << level_idx) as f32;
        let lvl_degrade = if is_chroma { 1.0 / (1usize << (4 - level_idx).max(0)) as f32 } else { 1.0 };

        for idx in 0..n {
            let robust_edge = edge_map[idx] * signal_map[idx];
            let guard = 1.0 + 40.0 * (detail_guard / 100.0) * robust_edge;

            let shadow_gate = (signal_map[idx] * 4.0).clamp(0.0, 1.0);
            let inv_signal = 1.0 - shadow_gate;
            let boost = 1.0 + 3.0 * (deep_smooth / 100.0) * inv_signal;

            let mut thr = (sigma_map[idx] * base_sigma_mult) / scale.sqrt() * lvl_degrade * w_layer;
            thr = (thr / guard) * boost;

            lh[idx] = soft_threshold(lh[idx], thr);
            hl[idx] = soft_threshold(hl[idx], thr);
            hh[idx] = soft_threshold(hh[idx], thr);
        }
    }

    // Reconstruct backwards
    let mut recon = current_approx;
    for level in (0..max_levels).rev() {
        let step = 1usize << level;
        let (ref lh, ref hl, ref hh) = bands[level];
        recon = iswt2_step(&recon, lh, hl, hh, w, h, step);
    }

    recon
}

pub fn execute_silentium_on_image(img: &mut Image, p: &SilentiumParams) -> Result<()> {
    let w = img.width();
    let h = img.height();
    let n = w * h;
    let is_rgb = img.channels() >= 3;

    if is_rgb && p.enable_chroma {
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

        let mut l_ch = vec![0.0f32; n];
        let mut a_ch = vec![0.0f32; n];
        let mut b_ch = vec![0.0f32; n];

        for i in 0..n {
            l_ch[i] = (lab[i * 3] / 100.0).clamp(0.0, 1.0);
            a_ch[i] = lab[i * 3 + 1];
            b_ch[i] = lab[i * 3 + 2];
        }

        let l_dn = denoise_channel_swt(&l_ch, w, h, p.intensity, p.detail_guard, p.adaptive_noise, p.deep_smooth, false);
        let a_dn = denoise_channel_swt(&a_ch, w, h, p.chroma_strength, p.detail_guard * 0.5, p.adaptive_noise, p.deep_smooth * 0.5, true);
        let b_dn = denoise_channel_swt(&b_ch, w, h, p.chroma_strength, p.detail_guard * 0.5, p.adaptive_noise, p.deep_smooth * 0.5, true);

        for i in 0..n {
            lab[i * 3] = l_dn[i].clamp(0.0, 1.0) * 100.0;
            lab[i * 3 + 1] = a_dn[i];
            lab[i * 3 + 2] = b_dn[i];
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
        for c in 0..img.channels() {
            let ch_data = &img.data()[c * n..(c + 1) * n];
            let dn = denoise_channel_swt(ch_data, w, h, p.intensity, p.detail_guard, p.adaptive_noise, p.deep_smooth, false);
            let dst = &mut img.data_mut()[c * n..(c + 1) * n];
            for i in 0..n {
                dst[i] = dn[i].clamp(0.0, 1.0);
            }
        }
    }

    Ok(())
}

pub(crate) fn exec_silentium(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: SilentiumParams = de(p)?;
    let img = e.image_mut()?;
    execute_silentium_on_image(img, &params)?;
    Ok(Outcome::msg(format!(
        "VeraLux Silentium applied: intensity {:.1}, guard {:.1}, chroma {}",
        params.intensity, params.detail_guard, params.enable_chroma
    )))
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_silentium",
        aliases: &["silentium"],
        usage: "veralux_silentium [-intensity=50.0] [-guard=50.0] [-no_adaptive] [-chroma] [-chroma_strength=50.0] [-deep_smooth=0.0]",
        summary: "VeraLux Silentium: linear-phase stationary wavelet denoiser with domain separation",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_silentium,
        exec: exec_silentium,
        params: &[],
    }
}
