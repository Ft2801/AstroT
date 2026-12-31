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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use astrot_stats::platform;

use crate::parx::taps;

/// `ChannelOps::gaussianBlur`: separable kernel of size `max(3, 2 round(3 sigma) + 1)`,
/// `expf` weights normalised by their float sum, clamped borders.
pub fn gaussian_blur(src: &[f32], w: usize, h: usize, ch: usize, sigma: f32) -> Vec<f32> {
    let ksize = 3i64.max(2 * (3.0f32 * sigma).round() as i64 + 1) as usize;
    let half = (ksize / 2) as i64;
    let mut kernel = vec![0.0f32; ksize];
    let mut ksum = 0.0f32;
    for (i, k) in kernel.iter_mut().enumerate() {
        let x = (i as i64 - half) as f32;
        *k = platform::expf(-0.5f32 * x * x / (sigma * sigma));
        ksum += *k;
    }
    crate::parx::each_mut(&mut (kernel)[..], |k| {
        *k /= ksum;
    });
    // Every output row is its own sum in the order of the kernel: the rows run on every core
    // (the reference runs them under OpenMP) and the result is the one of the plain loops.
    let row_len = w * ch;
    let mut temp = vec![0.0f32; w * h * ch];
    if row_len == 0 {
        return temp;
    }
    let taps: Vec<(f32, usize)> = kernel.iter().copied().enumerate().skip(1).map(|(j, k)| (k, j * ch)).collect();
    let k0 = kernel[0];
    let sums = |src: &[f32], out: &mut [f32], at: usize, rest: &[(f32, usize)]| {
        taps::sums(src, out, at, rest, |v| 0.0 + v * k0, |a, k, v| a + v * k, |a| a);
    };
    let reach = half as usize;
    crate::parx::chunks_mut_enum_init(&mut temp[..], row_len, Vec::new, |y, row, line: &mut Vec<f32>| {
        let edge = |i: i64| {
            let (pixel, c) = (i.div_euclid(ch as i64), i.rem_euclid(ch as i64));
            pixel.clamp(0, w as i64 - 1) as usize * ch + c as usize
        };
        taps::extend(line, &src[y * row_len..(y + 1) * row_len], reach * ch, edge, |v| v);
        sums(line, row, 0, &taps);
    });
    let mut dst = vec![0.0f32; w * h * ch];
    taps::strips(&mut dst[..], row_len, ksize, 4, Vec::new, |y, x0, row, down: &mut Vec<(f32, usize)>| {
        let at = |j: usize| (y as i64 + j as i64 - half).clamp(0, h as i64 - 1) as usize * row_len + x0;
        down.clear();
        down.extend(kernel.iter().enumerate().skip(1).map(|(j, &k)| (k, at(j))));
        sums(&temp, row, at(0), down);
    });
    dst
}

/// `ChannelOps::multiscaleDecompose`: detail layers `current - blur(current, sigma 2^k)`.
pub fn decompose(img: Vec<f32>, w: usize, h: usize, ch: usize, layers: usize, base_sigma: f32) -> (Vec<Vec<f32>>, Vec<f32>) {
    let mut details = Vec::with_capacity(layers);
    let mut current = img;
    for k in 0..layers {
        let sigma = base_sigma * platform::powf(2.0, k as f32);
        let blurred = gaussian_blur(&current, w, h, ch, sigma);
        crate::parx::each_mut_zip(&mut current[..], &blurred[..], |c, b| *c -= b);
        details.push(std::mem::replace(&mut current, blurred));
    }
    (details, current)
}

/// `ChannelOps::multiscaleReconstruct`: residual plus every detail layer, in layer order.
pub fn reconstruct(details: &[Vec<f32>], residual: Vec<f32>) -> Vec<f32> {
    let mut out = residual;
    for d in details {
        crate::parx::each_mut_zip(&mut (out)[..], &(d)[..], |o, v| {
            *o += v;
        });
    }
    out
}

/// `ChannelOps::softThreshold`.
pub fn soft_threshold(data: &mut [f32], t: f32) {
    if t <= 0.0 {
        return;
    }
    crate::parx::each_mut(&mut (data)[..], |v| *v = softened(*v, t));
}

/// One value brought `t` nearer to zero.
fn softened(v: f32, t: f32) -> f32 {
    let sign = if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    };
    let d = v.abs() - t;
    sign * if 0.0 < d { d } else { 0.0 }
}

fn nth(v: &mut [f32], k: usize) -> f32 {
    let (_, x, _) = v.select_nth_unstable_by(k, |a, b| crate::parx::cmp_nan_last(a, b));
    *x
}

/// `ChannelOps::robustSigma`: `1.4826 x MAD` of the finite samples (every `len / 500000`-th
/// above 500000), standard deviation when the MAD is zero, at least 1e-6.
pub fn robust_sigma(data: &[f32]) -> f32 {
    if data.is_empty() {
        return 1e-6;
    }
    const MAX_SAMPLES: usize = 500_000;
    let mut samples: Vec<f32> = if data.len() > MAX_SAMPLES {
        let step = data.len() / MAX_SAMPLES;
        let every = crate::parx::collect_range(data.len().div_ceil(step), |i| data[i * step]);
        crate::parx::gather(&every, |_, v| v.is_finite().then_some(*v))
    } else {
        crate::parx::gather(data, |_, v| v.is_finite().then_some(*v))
    };
    if samples.is_empty() {
        return 1e-6;
    }
    let n = samples.len();
    let med = nth(&mut samples, n / 2);
    let mut absdev: Vec<f32> = crate::parx::map_collect(&samples[..], |v| (v - med).abs());
    let mad = nth(&mut absdev, n / 2);
    if mad <= 0.0 {
        let (mut sum, mut sum2) = (0.0f64, 0.0f64);
        for &v in &samples {
            sum += v as f64;
            sum2 += v as f64 * v as f64;
        }
        let var = sum2 / n as f64 - (sum / n as f64) * (sum / n as f64);
        let s = (if 0.0 < var { var } else { 0.0 }).sqrt() as f32;
        return if s > 0.0 { s } else { 1e-6 };
    }
    let sigma = 1.4826f32 * mad;
    if sigma > 0.0 { sigma } else { 1e-6 }
}

/// `ChannelOps::LayerCfg`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerCfg {
    pub enabled: bool,
    pub bias_gain: f32,
    pub thr: f32,
    pub amount: f32,
    pub denoise: f32,
}

impl Default for LayerCfg {
    fn default() -> Self {
        LayerCfg { enabled: true, bias_gain: 1.0, thr: 0.0, amount: 0.0, denoise: 0.0 }
    }
}

/// `ChannelOps::applyLayerOps`: mode 0 = soft thresholding (denoise, threshold, gain),
/// mode 1 = linear (gain only).
pub fn apply_layer_ops(layer: &mut [f32], cfg: &LayerCfg, sigma: f32, layer_index: usize, mode: i32) {
    if !cfg.enabled {
        layer.fill(0.0);
        return;
    }
    let gain = |layer: &mut [f32]| {
        if (cfg.bias_gain - 1.0).abs() > 1e-6 {
            crate::parx::each_mut(&mut (layer)[..], |v| {
                *v *= cfg.bias_gain;
            });
        }
    };
    if mode == 1 {
        gain(layer);
        return;
    }
    let sigma_f = if sigma > 0.0 { sigma } else { robust_sigma(layer) };
    if cfg.denoise > 0.0 {
        let scale = platform::powf(platform::powf(2.0, layer_index as f32), 0.5);
        let t_dn = cfg.denoise * 3.0 * scale * sigma_f;
        if t_dn > 0.0 {
            let blend = cfg.denoise;
            crate::parx::each_mut(&mut (layer)[..], |v| *v = (1.0 - blend) * *v + blend * softened(*v, t_dn));
        }
    }
    if cfg.thr > 0.0 {
        let t = cfg.thr * sigma_f;
        if t > 0.0 {
            let amt = cfg.amount;
            crate::parx::each_mut(&mut (layer)[..], |v| *v = (1.0 - amt) * *v + amt * softened(*v, t));
        }
    }
    gain(layer);
}

/// What the viewer of the dialog shows (`m_comboPreview`): the reconstruction, the residual, or one
/// tuned detail layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerView {
    Final,
    Residual,
    Detail(usize),
}

/// `MultiscaleDecompDialog::rebuildPreview`: the residual clamped, a detail layer as
/// `0.5 + 4 x`, or the final image as [`dialog_apply`] gives it.
#[allow(clippy::too_many_arguments)]
pub fn dialog_view(
    img3: Vec<f32>,
    w: usize,
    h: usize,
    layers: usize,
    base_sigma: f32,
    cfgs: &[LayerCfg],
    mode: i32,
    residual_enabled: bool,
    view: LayerView,
) -> Vec<f32> {
    let len = img3.len();
    let (mut tuned, mut residual) = decompose(img3, w, h, 3, layers, base_sigma);
    use rayon::prelude::*;
    let noise: Vec<f32> = tuned.par_iter().map(|d| robust_sigma(d)).collect();
    // The layers are independent of each other: each one is tuned on its own core.
    tuned.par_iter_mut().enumerate().for_each(|(i, layer)| {
        crate::parx::simd(|| {
            let cfg = cfgs.get(i).copied().unwrap_or_default();
            apply_layer_ops(layer, &cfg, noise[i], i, mode);
        })
    });
    match view {
        LayerView::Residual => {
            crate::parx::each_mut(&mut residual[..], |v| *v = v.clamp(0.0, 1.0));
            residual
        }
        LayerView::Detail(i) if i < tuned.len() => {
            let mut detail = tuned.swap_remove(i);
            crate::parx::each_mut(&mut detail[..], |v| *v = (0.5 + *v * 4.0).clamp(0.0, 1.0));
            detail
        }
        _ => {
            let res = if residual_enabled { residual } else { vec![0.0f32; len] };
            let mut raw = reconstruct(&tuned, res);
            crate::parx::each_mut(&mut raw[..], |v| {
                *v = if residual_enabled { v.clamp(0.0, 1.0) } else { (0.5 + *v * 4.0).clamp(0.0, 1.0) };
            });
            raw
        }
    }
}

/// `JSMultiscaleDecompProcess::executeOn`: base sigma 1, every detail layer times `amount`,
/// reconstructed without clamping, on the image's own channels.
pub fn js_apply(img: Vec<f32>, w: usize, h: usize, ch: usize, layers: usize, amount: f32) -> Vec<f32> {
    let (mut details, residual) = decompose(img, w, h, ch, layers, 1.0);
    for d in &mut details {
        crate::parx::each_mut(d, |v| {
            *v *= amount;
        });
    }
    reconstruct(&details, residual)
}
