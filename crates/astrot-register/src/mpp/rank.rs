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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use crate::mpp::config::MppConfig;
use astrot_cv::ocv::{convert_scale_abs_f32_u8, laplacian_1_u16_f32, mean_std_dev};
use astrot_cv::smooth::gaussian_blur_16u_ksize;

fn blur_u16_ksize(mono: &[u16], w: usize, h: usize, ksize: i32) -> Vec<u16> {
    let mut dst = vec![0u16; mono.len()];
    gaussian_blur_16u_ksize(mono, &mut dst, w, h, ksize.max(1) as usize, 0.0);
    dst
}

/// Back-compat alias kept for align.rs (same semantics).
pub fn stride_subsample_u16(src: &[u16], w: usize, h: usize, s: usize) -> (Vec<u16>, usize, usize) {
    stride_subsample(src, w, h, s)
}

/// NumPy-style [::s, ::s] sub-sampling of a mono u16 plane. Output shape is
/// ceil(N/s) along each axis; element (y, x) is src(y*s, x*s).
pub fn stride_subsample(src: &[u16], w: usize, h: usize, s: usize) -> (Vec<u16>, usize, usize) {
    if s <= 1 {
        return (src.to_vec(), w, h);
    }
    let new_rows = h.div_ceil(s);
    let new_cols = w.div_ceil(s);
    let mut out = vec![0u16; new_rows * new_cols];
    for y in 0..new_rows {
        let srow = y * s * w;
        let drow = y * new_cols;
        for x in 0..new_cols {
            out[drow + x] = src[srow + x * s];
        }
    }
    (out, new_cols, new_rows)
}

fn brightness_threshold(cfg: &MppConfig) -> f64 {
    // mpp_cfg_threshold_scale: 256 for 16-bit, 1 for 8-bit.
    let scale = if cfg.bitdepth == 8 { 1.0 } else { 256.0 };
    cfg.frames_normalization_threshold as f64 * scale
}

/// blur_mono_for_align: upscale 8-bit inputs to the 16-bit range before the
/// blur (decision keys on cfg.bitdepth, NOT the storage type - the engine stores
/// 8-bit SER data as WORD with values still in 0..255). The blur itself is
/// the bit-exact OpenCV fixed-point GaussianBlur already resident in
/// astrot-cv::smooth (window frames_gauss_width x frames_gauss_width, sigma 0).
pub fn blur_mono_for_align(mono_u16: &[u16], w: usize, h: usize, cfg: &MppConfig) -> Vec<u16> {
    if cfg.bitdepth == 8 {
        // the 8-bit samples on the 16-bit scale (v << 8), shifted inside the blur
        let mut dst = vec![0u16; mono_u16.len()];
        astrot_cv::smooth::gaussian_blur_16u_ksize_shl(mono_u16, &mut dst, w, h, cfg.frames_gauss_width.max(1) as usize, 0.0, 8);
        dst
    } else {
        blur_u16_ksize(mono_u16, w, h, cfg.frames_gauss_width)
    }
}

/// 8-bit variant used on the narrowed analysis frames (CV_8U in the engine). The
/// upscaled 16-bit blur of the C++ code is reproduced exactly by upscaling
/// first (v << 8) and then running the 16-bit fixed-point blur.
pub fn blur_mono_for_align_8u(mono_u8: &[u8], w: usize, h: usize, cfg: &MppConfig) -> Vec<u16> {
    let upscaled: Vec<u16> = crate::parx::map_collect(mono_u8, |&v| (v as u16) << 8);
    blur_u16_ksize(&upscaled, w, h, cfg.frames_gauss_width)
}

/// rank_blurred_laplacian: blur -> stride subsample -> Laplacian(ksize=1,
/// CV_32F output) -> |lap|*alpha -> u8 (PSS path) or float (float-rank path).
/// Returns (out, w, h) with out u8 unless float precision is on.
#[derive(Debug)]
pub enum RankLaplacian {
    U8(Vec<u8>),
    F32(Vec<f32>),
}

pub fn rank_blurred_laplacian(mono_u16: &[u16], w: usize, h: usize, cfg: &MppConfig) -> (RankLaplacian, usize, usize) {
    rank_laplacian_of_blurred(&blur_mono_for_align(mono_u16, w, h, cfg), w, h, cfg)
}

/// [`rank_blurred_laplacian`] of a frame already through [`blur_mono_for_align`].
pub fn rank_laplacian_of_blurred(blurred: &[u16], w: usize, h: usize, cfg: &MppConfig) -> (RankLaplacian, usize, usize) {
    let (sub, sw, sh) = stride_subsample(blurred, w, h, cfg.align_frames_sampling_stride as usize);
    let mut lap = vec![0f32; sw * sh];
    laplacian_1_u16_f32(&sub, sw, sh, &mut lap);
    let alpha = cfg.rank_laplacian_alpha as f32;
    if cfg.rank_float_precision {
        let out: Vec<f32> = crate::parx::map_collect(&lap[..], |&v| v.abs() * alpha);
        (RankLaplacian::F32(out), sw, sh)
    } else {
        let mut out = vec![0u8; sw * sh];
        convert_scale_abs_f32_u8(&lap, &mut out, alpha);
        (RankLaplacian::U8(out), sw, sh)
    }
}

pub fn rank_score_mat(mono_u16: &[u16], w: usize, h: usize, cfg: &MppConfig) -> f64 {
    rank_sigma(rank_blurred_laplacian(mono_u16, w, h, cfg).0)
}

/// The sigma of the rank Laplacian (`cv::meanStdDev`).
fn rank_sigma(lap: RankLaplacian) -> f64 {
    match lap {
        RankLaplacian::U8(v) => mean_std_dev(&v).1,
        RankLaplacian::F32(v) => {
            // cv::meanStdDev on CV_32F: mean and sigma in full precision.
            let n = v.len() as f64;
            if n == 0.0 {
                return 0.0;
            }
            let mean = v.iter().map(|&x| x as f64).sum::<f64>() / n;
            let var = v.iter().map(|&x| (x as f64 - mean) * (x as f64 - mean)).sum::<f64>() / n;
            var.sqrt()
        }
    }
}

/// cv::mean(cv::threshold(mono, thr, 255, THRESH_TOZERO))[0] + 1e-10 on the
/// raw (unblurred) mono frame.
pub fn rank_average_brightness(mono_u16: &[u16], cfg: &MppConfig) -> f64 {
    let thr = brightness_threshold(cfg);
    // whole samples summed in 64 bits: below 2^53 the f64 sum of the reference is exact too, so
    // the value is the same, and the integer loop vectorises
    let sum: u64 = mono_u16.iter().map(|&v| if f64::from(v) > thr { u64::from(v) } else { 0 }).sum();
    sum as f64 / mono_u16.len().max(1) as f64 + 1e-10
}

pub fn rank_score_normalized(mono_u16: &[u16], w: usize, h: usize, cfg: &MppConfig) -> f64 {
    let sigma = rank_score_mat(mono_u16, w, h, cfg);
    if !cfg.frames_normalization {
        return sigma;
    }
    sigma / rank_average_brightness(mono_u16, cfg)
}

/// [`rank_score_normalized`] from the frame already blurred and its brightness already measured
/// ([`rank_average_brightness`] of the raw frame): the same value without a second blur.
pub fn rank_score_normalized_blurred(blurred: &[u16], w: usize, h: usize, brightness: f64, cfg: &MppConfig) -> f64 {
    let sigma = rank_sigma(rank_laplacian_of_blurred(blurred, w, h, cfg).0);
    if !cfg.frames_normalization {
        return sigma;
    }
    sigma / brightness
}
