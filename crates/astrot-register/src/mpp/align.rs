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

use astrot_cv::ocv::{match_template_ccoeff_normed_f32, match_template_ccorr_normed_f32};

use super::config::{MppAlignMode, MppConfig};
use super::rank::stride_subsample_u16;

/// `align_quality_measure_threshold_weighted` for a CV_16U patch.
///
/// PSS computes a NumPy `abs` on a uint16 roll-difference, which wraps on
/// negative differences (`a - b` modulo 65536) - we reproduce the modular
/// arithmetic so dark/bright asymmetric patches score identically.
/// `mask` = frame > black_threshold; when the mask fraction exceeds
/// min_fraction both axis sums are divided by it.
pub fn align_quality_measure_threshold_weighted_u16(
    frame: &[u16],
    width: usize,
    height: usize,
    stride: i32,
    black_threshold: f64,
    min_fraction: f64,
) -> f64 {
    let frame_size = (width * height) as f64;
    let mut mask_nonzero = 0usize;
    for &v in frame {
        if f64::from(v) > black_threshold {
            mask_nonzero += 1;
        }
    }
    let mask_fraction = mask_nonzero as f64 / frame_size;
    let is_on = |y: usize, x: usize| f64::from(frame[y * width + x]) > black_threshold;

    let s2 = stride as usize * 2;
    let st = stride as usize;
    // Horizontal differences: frame[y][x+s2] - frame[y][x] with mask at x+stride.
    let mut sum_h = 0.0f64;
    if width > s2 {
        crate::parx::simd(|| {
            for y in 0..height {
                for x in 0..width - s2 {
                    if is_on(y, x + st) {
                        let d = frame[y * width + x + s2].wrapping_sub(frame[y * width + x]);
                        sum_h += f64::from(d);
                    }
                }
            }
        });
    }
    // Vertical differences.
    let mut sum_v = 0.0f64;
    if height > s2 {
        for y in 0..height - s2 {
            for x in 0..width {
                if is_on(y + st, x) {
                    let d = frame[(y + s2) * width + x].wrapping_sub(frame[y * width + x]);
                    sum_v += f64::from(d);
                }
            }
        }
    }

    if mask_fraction > min_fraction {
        sum_h /= mask_fraction;
        sum_v /= mask_fraction;
    }
    sum_h.min(sum_v)
}

/// CV_32F variant (signed math + abs, per the reference comment).
pub fn align_quality_measure_threshold_weighted_f32(
    frame: &[f32],
    width: usize,
    height: usize,
    stride: i32,
    black_threshold: f64,
    min_fraction: f64,
) -> f64 {
    let frame_size = (width * height) as f64;
    let mut mask_nonzero = 0usize;
    for &v in frame {
        if f64::from(v) > black_threshold {
            mask_nonzero += 1;
        }
    }
    let mask_fraction = mask_nonzero as f64 / frame_size;
    let is_on = |y: usize, x: usize| f64::from(frame[y * width + x]) > black_threshold;

    let s2 = stride as usize * 2;
    let st = stride as usize;
    let mut sum_h = 0.0f64;
    if width > s2 {
        crate::parx::simd(|| {
            for y in 0..height {
                for x in 0..width - s2 {
                    if is_on(y, x + st) {
                        sum_h += f64::from(frame[y * width + x + s2] - frame[y * width + x]).abs();
                    }
                }
            }
        });
    }
    let mut sum_v = 0.0f64;
    if height > s2 {
        for y in 0..height - s2 {
            for x in 0..width {
                if is_on(y + st, x) {
                    sum_v += f64::from(frame[(y + s2) * width + x] - frame[y * width + x]).abs();
                }
            }
        }
    }

    if mask_fraction > min_fraction {
        sum_h /= mask_fraction;
        sum_v /= mask_fraction;
    }
    sum_h.min(sum_v)
}

/// `align_pick_patch(best, cfg)`: pick the most-structured rectangle on the
/// best frame. Returns (y_low, y_high, x_low, x_high).
pub fn align_pick_patch(best: &[u16], width: usize, height: usize, cfg: &MppConfig) -> [i32; 4] {
    let dim_y = height as i32;
    let dim_x = width as i32;
    let border = cfg.align_frames_border_width + cfg.align_frames_search_width;
    let scale = cfg.align_frames_rectangle_scale_factor;

    let rect_y = (((dim_y - 2 * border) as f64) / scale) as i32;
    let rect_x = (((dim_x - 2 * border) as f64) / scale) as i32;
    let step_y = rect_y / 2;
    let step_x = rect_x / 2;
    if rect_y <= 0 || rect_x <= 0 || step_y <= 0 || step_x <= 0 {
        return [0, 0, 0, 0];
    }

    let mut best_quality = -1.0f64;
    let mut best_bounds = [border, border + rect_y, border, border + rect_x];

    let mut x_low = border;
    while x_low + rect_x <= dim_x - border {
        let mut y_low = border;
        while y_low + rect_y <= dim_y - border {
            // Slice patch.
            let (ph, pw) = (rect_y as usize, rect_x as usize);
            let mut patch = vec![0u16; ph * pw];
            for y in 0..ph {
                let src_off = (y_low as usize + y) * width + x_low as usize;
                patch[y * pw..y * pw + pw].copy_from_slice(&best[src_off..src_off + pw]);
            }
            let q = align_quality_measure_threshold_weighted_u16(
                &patch,
                pw,
                ph,
                cfg.align_frames_rectangle_stride,
                f64::from(cfg.align_frames_rectangle_black_threshold),
                cfg.align_frames_rectangle_min_fraction,
            );
            if q > best_quality {
                best_quality = q;
                best_bounds = [y_low, y_low + rect_y, x_low, x_low + rect_x];
            }
            y_low += step_y;
        }
        x_low += step_x;
    }
    best_bounds
}

/// `center_of_gravity` (PSS AlignFrames.center_of_gravity - sub-pixel kept on
/// purpose, per the upstream header).
pub fn center_of_gravity(frame: &[u16], width: usize, height: usize) -> (f64, f64) {
    let (min_val, max_val, _, _) = astrot_cv::ocv::min_max_loc(frame);
    let min_v = f64::from(min_val);
    let max_v = f64::from(max_val);
    let threshold = ((min_v + max_v) / 2.0).trunc();

    let mut m00 = 0.0f64;
    let mut m10 = 0.0f64;
    let mut m01 = 0.0f64;
    crate::parx::simd(|| {
        for y in 0..height {
            for x in 0..width {
                let w = f64::from(frame[y * width + x]) - threshold;
                if w > 0.0 {
                    m00 += w;
                    m10 += w * x as f64;
                    m01 += w * y as f64;
                }
            }
        }
    });
    if m00 <= 0.0 {
        return ((height as f64 - 1.0) / 2.0, (width as f64 - 1.0) / 2.0);
    }
    (m01 / m00, m10 / m00)
}

/// Result of [`multilevel_correlation`], mirrors `MultilevelShiftResult`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MultilevelShiftResult {
    pub dy: f64,
    pub dx: f64,
    pub success: bool,
}

/// Pseudo-inverse (6x9) of the quadratic design matrix for the 3x3
/// correlation sub-pixel fit.
static SUB_PIXEL_SOLVE: [[f64; 9]; 6] = [
    [0.16666667, -0.33333333, 0.16666667, 0.16666667, -0.33333333, 0.16666667, 0.16666667, -0.33333333, 0.16666667],
    [0.16666667, 0.16666667, 0.16666667, -0.33333333, -0.33333333, -0.33333333, 0.16666667, 0.16666667, 0.16666667],
    [0.25, 0.0, -0.25, 0.0, 0.0, 0.0, -0.25, 0.0, 0.25],
    [-0.16666667, 0.0, 0.16666667, -0.16666667, 0.0, 0.16666667, -0.16666667, 0.0, 0.16666667],
    [-0.16666667, -0.16666667, -0.16666667, 0.0, 0.0, 0.0, 0.16666667, 0.16666667, 0.16666667],
    [-0.11111111, 0.22222222, -0.11111111, 0.22222222, 0.55555556, 0.22222222, -0.11111111, 0.22222222, -0.11111111],
];

/// `sub_pixel_solve`: quadratic-surface fit over a 3x3 correlation window.
fn sub_pixel_solve(vals: &[f32; 9]) -> Option<(f64, f64)> {
    let mut coeffs = [0.0f64; 6];
    crate::parx::each_mut_enum(&mut coeffs[..6], |i, coeffs_at| {
        for j in 0..9 {
            (*coeffs_at) += SUB_PIXEL_SOLVE[i][j] * f64::from(vals[j]);
        }
    });
    let (a_f, b_f, c_f, d_f, e_f) = (coeffs[0], coeffs[1], coeffs[2], coeffs[3], coeffs[4]);
    let denom_y = c_f * c_f - 4.0 * a_f * b_f;
    if denom_y.abs() > 1e-10 && a_f.abs() > 1e-10 {
        let yc = (2.0 * a_f * e_f - c_f * d_f) / denom_y;
        let xc = (-c_f * yc - d_f) / (2.0 * a_f);
        return Some((yc, xc));
    }
    if denom_y.abs() > 1e-10 && c_f.abs() > 1e-10 {
        let yc = (2.0 * a_f * e_f - c_f * d_f) / denom_y;
        let xc = (-2.0 * b_f * yc - e_f) / c_f;
        return Some((yc, xc));
    }
    None
}

/// Extract a sub-window of a u16 plane as f32.
fn slice_u16_as_f32(src: &[u16], src_w: usize, y_lo: usize, y_hi: usize, x_lo: usize, x_hi: usize) -> (Vec<f32>, usize, usize) {
    let w = x_hi - x_lo;
    let h = y_hi - y_lo;
    let mut out = vec![0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        let src_off = (y_lo + y) * src_w + x_lo;
        for x in 0..w {
            row_out[x] = f32::from(src[src_off + x]);
        }
    });
    (out, w, h)
}

fn slice_f32(src: &[f32], src_w: usize, y_lo: usize, y_hi: usize, x_lo: usize, x_hi: usize) -> (Vec<f32>, usize, usize) {
    let w = x_hi - x_lo;
    let h = y_hi - y_lo;
    let mut out = vec![0f32; w * h];
    crate::parx::simd(|| {
        for y in 0..h {
            let src_off = (y_lo + y) * src_w + x_lo;
            out[y * w..y * w + w].copy_from_slice(&src[src_off..src_off + w]);
        }
    });
    (out, w, h)
}

/// First-phase weight matrix: (2·sw1+1)² of 1 − pen·(ty² + tx²), optional.
pub fn stack_build_first_phase_weight_matrix(search_width: i32, penalty: f64) -> Option<(Vec<f32>, usize)> {
    if penalty == 0.0 {
        return None;
    }
    let sw2 = 4;
    let sw1 = (search_width - sw2) / 2;
    let extent = 2 * sw1 + 1;
    if extent <= 0 {
        return None;
    }
    let mut m = vec![0f32; (extent as usize) * (extent as usize)];
    let sw1f = sw1 as f64;
    for y in 0..extent {
        let ty = f64::from(y) / sw1f - 1.0;
        for x in 0..extent {
            let tx = f64::from(x) / sw1f - 1.0;
            m[(y as usize) * (extent as usize) + x as usize] = (1.0 - penalty * (ty * ty + tx * tx)) as f32;
        }
    }
    if extent <= 0 || sw1 <= 0 {
        return None;
    }
    Some((m, extent as usize))
}

/// `multilevel_correlation()` - the shared two-phase cross-correlation kernel
/// used by Phase 2 global align, Phase 3.5 AP boxes and Stage B.
///
/// ref_full_f32 / ref_first_phase_f32 come from the (possibly blurred)
/// reference; frame_mono_blurred is the blurred frame being registered.
/// `weight_matrix_first_phase` - optional penalty multiplied onto the phase-1
/// correlation surface before the argmax (penalty matrix from
/// stack_build_first_phase_weight_matrix).
#[allow(clippy::too_many_arguments)]
pub fn multilevel_correlation(
    ref_full_f32: &[f32],
    ref_w: usize,
    ref_h: usize,
    ref_first_phase_f32: &[f32],
    ref_fp_w: usize,
    ref_fp_h: usize,
    frame_mono_blurred: &[u16],
    frame_w: usize,
    frame_h: usize,
    y_low: i32,
    y_high: i32,
    x_low: i32,
    x_high: i32,
    gauss_width: i32,
    search_width: i32,
    subpixel_solve: bool,
    weight_matrix_first_phase: Option<&[f32]>,
    zero_mean: bool,
) -> MultilevelShiftResult {
    let mut result = MultilevelShiftResult::default();
    let sw2: i32 = 4;
    let sw1 = (search_width - sw2) / 2;
    let index_ext = sw1 * 2;
    let h = frame_h as i32;
    let w = frame_w as i32;

    // Phase 1.
    let y_lo1 = y_low - index_ext;
    let y_hi1 = y_high + index_ext;
    let x_lo1 = x_low - index_ext;
    let x_hi1 = x_high + index_ext;
    if y_lo1 < 0 || x_lo1 < 0 || y_hi1 > h || x_hi1 > w {
        return result;
    }
    let _ = slice_u16_as_f32(frame_mono_blurred, frame_w, y_lo1 as usize, y_hi1 as usize, x_lo1 as usize, x_hi1 as usize);
    // stride_subsample of the u16 window - OpenCV keeps u16, blurs, then f32.
    let fwin_u16: Vec<u16> = frame_mono_blurred
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            let y = i / frame_w;
            let x = i % frame_w;
            y >= y_lo1 as usize && y < y_hi1 as usize && x >= x_lo1 as usize && x < x_hi1 as usize
        })
        .map(|(_, &v)| v)
        .collect();
    let (fw, fh) = ((x_hi1 - x_lo1) as usize, (y_hi1 - y_lo1) as usize);
    let (fwin_strided, fsw, fsh) = stride_subsample_u16(&fwin_u16, fw, fh, 2);
    let mut fwin_blurred = vec![0u16; fwin_strided.len()];
    astrot_cv::smooth::gaussian_blur_16u_ksize(&fwin_strided, &mut fwin_blurred, fsw, fsh, gauss_width.max(1) as usize, 0.0);
    let fwin_f32: Vec<f32> = crate::parx::map_collect(&fwin_blurred[..], |&v| f32::from(v));

    if fsw < ref_fp_w || fsh < ref_fp_h {
        return result;
    }
    let ccr1 = if zero_mean {
        match_template_ccoeff_normed_f32(&fwin_f32, fsw, fsh, ref_first_phase_f32, ref_fp_w, ref_fp_h)
    } else {
        match_template_ccorr_normed_f32(&fwin_f32, fsw, fsh, ref_first_phase_f32, ref_fp_w, ref_fp_h)
    };
    let c1_w = fsw + 1 - ref_fp_w;
    let c1_h = fsh + 1 - ref_fp_h;
    if c1_w == 0 || c1_h == 0 {
        return result;
    }
    let max1 = if let Some(wm) = weight_matrix_first_phase {
        // ccr1 should have size (2·sw1+1)² matching the weight matrix.
        let mut weighted = ccr1.clone();
        crate::parx::each_mut_zip(&mut (weighted)[..], wm, |wv, &m| {
            *wv *= m;
        });
        let (_, _, _, imax) = astrot_cv::ocv::min_max_loc(&weighted);
        imax
    } else {
        let (_, _, _, imax) = astrot_cv::ocv::min_max_loc(&ccr1);
        imax
    };
    let max1_y = max1 / c1_w;
    let max1_x = max1 % c1_w;
    let shift_y1 = (sw1 - max1_y as i32) * 2;
    let shift_x1 = (sw1 - max1_x as i32) * 2;
    if shift_y1.abs() == index_ext || shift_x1.abs() == index_ext {
        return result;
    }

    result.dy = shift_y1 as f64;
    result.dx = shift_x1 as f64;

    // Phase 2: ±4 around the phase-1 result at full resolution.
    let y_lo2 = y_low - shift_y1 - sw2;
    let y_hi2 = y_high - shift_y1 + sw2;
    let x_lo2 = x_low - shift_x1 - sw2;
    let x_hi2 = x_high - shift_x1 + sw2;
    if y_lo2 < 0 || x_lo2 < 0 || y_hi2 > h || x_hi2 > w {
        return result;
    }
    let (fwin2, fw2, fh2) = slice_u16_as_f32(frame_mono_blurred, frame_w, y_lo2 as usize, y_hi2 as usize, x_lo2 as usize, x_hi2 as usize);
    if fw2 < ref_w || fh2 < ref_h {
        return result;
    }
    let ccr2 = if zero_mean {
        match_template_ccoeff_normed_f32(&fwin2, fw2, fh2, ref_full_f32, ref_w, ref_h)
    } else {
        match_template_ccorr_normed_f32(&fwin2, fw2, fh2, ref_full_f32, ref_w, ref_h)
    };
    let c2_w = fw2 + 1 - ref_w;
    let c2_h = fh2 + 1 - ref_h;
    if c2_w == 0 || c2_h == 0 {
        return result;
    }
    let (_, _, _, imax2) = astrot_cv::ocv::min_max_loc(&ccr2);
    let max2_y = imax2 / c2_w;
    let max2_x = imax2 % c2_w;
    let shift_y2 = sw2 - max2_y as i32;
    let shift_x2 = sw2 - max2_x as i32;
    if shift_y2.abs() == sw2 || shift_x2.abs() == sw2 {
        return result;
    }

    let mut y_total = (shift_y1 + shift_y2) as f64;
    let mut x_total = (shift_x1 + shift_x2) as f64;

    if subpixel_solve && max2_x > 0 && max2_x < c2_w - 1 && max2_y > 0 && max2_y < c2_h - 1 {
        let mut vals = [0f32; 9];
        crate::parx::chunks_mut_enum(&mut (vals)[..], 3, |j, row_out| {
            if j >= 3 {
                return;
            }
            for i in 0..3 {
                row_out[i] = ccr2[(max2_y - 1 + j) * c2_w + (max2_x - 1 + i)];
            }
        });
        if let Some((yc, xc)) = sub_pixel_solve(&vals) {
            if yc.abs() <= 1.0 && xc.abs() <= 1.0 {
                y_total -= yc;
                x_total -= xc;
            }
        }
    }

    result.dy = y_total;
    result.dx = x_total;
    result.success = true;
    result
}

/// Convenience: `align_shift_one_frame` - sub-pixel ON unconditionally.
#[allow(clippy::too_many_arguments)]
pub fn align_shift_one_frame(
    ref_window_f32: &[f32],
    ref_w: usize,
    ref_h: usize,
    ref_window_first_f32: &[f32],
    ref_fp_w: usize,
    ref_fp_h: usize,
    frame_mono_blurred: &[u16],
    frame_w: usize,
    frame_h: usize,
    y_low: i32,
    y_high: i32,
    x_low: i32,
    x_high: i32,
    cfg: &MppConfig,
) -> AlignShiftOutcome {
    let r = multilevel_correlation(
        ref_window_f32,
        ref_w,
        ref_h,
        ref_window_first_f32,
        ref_fp_w,
        ref_fp_h,
        frame_mono_blurred,
        frame_w,
        frame_h,
        y_low,
        y_high,
        x_low,
        x_high,
        cfg.frames_gauss_width,
        cfg.align_frames_search_width,
        true,
        None,
        false,
    );
    AlignShiftOutcome { dy: r.dy, dx: r.dx, success: r.success }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AlignShiftOutcome {
    pub dy: f64,
    pub dx: f64,
    pub success: bool,
}

/// Outcome of the global alignment (`AlignGlobalResult`).
#[derive(Debug, Clone, Default)]
pub struct AlignGlobalResult {
    pub shifts: Vec<(f64, f64)>,
    pub best_frame_idx: i32,
    pub patch_yxyx: [i32; 4],
    pub oom: bool,
}

/// `align_global_from_provider`. The provider returns the blurred mono frame
/// for an index; `quality` ranks frames; `seed` (when sized N) re-centres each
/// frame's search window bypassing the cumulative chain.
pub fn align_global_from_provider<P: Fn(usize) -> Option<Vec<u16>>>(
    provider: &P,
    n: usize,
    frame_w: usize,
    frame_h: usize,
    quality: &[f64],
    cfg: &MppConfig,
    seed: Option<&[(f64, f64)]>,
) -> AlignGlobalResult {
    let mut out = AlignGlobalResult::default();
    if n == 0 || quality.len() != n {
        return out;
    }
    out.best_frame_idx = -1;

    let mut best = 0usize;
    for i in 1..n {
        if quality[i] > quality[best] {
            best = i;
        }
    }
    out.best_frame_idx = best as i32;

    if cfg.align_frames_mode == MppAlignMode::Planet {
        let Some(best_blurred) = provider(best) else {
            out.best_frame_idx = -1;
            return out;
        };
        let cog_ref = center_of_gravity(&best_blurred, frame_w, frame_h);
        out.patch_yxyx = [0, 0, 0, 0];
        out.shifts = vec![(0.0, 0.0); n];
        for idx in 0..n {
            if idx == best {
                continue;
            }
            if let Some(frame) = provider(idx) {
                let cog = center_of_gravity(&frame, frame_w, frame_h);
                out.shifts[idx] = (cog_ref.0 - cog.0, cog_ref.1 - cog.1);
            }
        }
        return out;
    }

    // Surface mode: patch correlation.
    let Some(best_blurred) = provider(best) else {
        out.best_frame_idx = -1;
        return out;
    };
    let patch = align_pick_patch(&best_blurred, frame_w, frame_h, cfg);
    out.patch_yxyx = patch;
    let (py_lo, py_hi, px_lo, px_hi) = (patch[0], patch[1], patch[2], patch[3]);
    if py_hi <= py_lo || px_hi <= px_lo {
        out.best_frame_idx = -1;
        return out;
    }

    let (best_f32, _, _) = {
        let v: Vec<f32> = crate::parx::map_collect(&best_blurred[..], |&x| f32::from(x));
        (v, frame_w, frame_h)
    };
    let (ref_window, rw, rh) = slice_f32(&best_f32, frame_w, py_lo as usize, py_hi as usize, px_lo as usize, px_hi as usize);
    // First-phase reference = stride-2 subsample of the f32 window - but the engine
    // sub-samples the FP16... reference_port: ref_window come from best_frame
    // f32 then stride. We operate on f32 directly.
    let (ref_first, rfw, rfh) = {
        if 2 > 1 {
            let nr = rh.div_ceil(2);
            let nc = rw.div_ceil(2);
            let mut r = vec![0f32; nr * nc];
            crate::parx::chunks_mut_enum(&mut (r)[..], nc, |y, row_out| {
                if y >= nr {
                    return;
                }
                for x in 0..nc {
                    row_out[x] = ref_window[(y * 2) * rw + x * 2];
                }
            });
            (r, nc, nr)
        } else {
            (ref_window.clone(), rw, rh)
        }
    };

    out.shifts = vec![(0.0, 0.0); n];
    let seed_slice = seed.filter(|s| s.len() == n);
    let use_seed = seed_slice.is_some();
    let seed_base = seed_slice.map_or((0.0, 0.0), |s| s[best]);

    // Backward sweep: idx from best-1 down to 0.
    let mut dy_int_cum: i32 = 0;
    let mut dx_int_cum: i32 = 0;
    out.shifts[best] = (0.0, 0.0);
    for idx in (0..best).rev() {
        let Some(frame) = provider(idx) else {
            out.best_frame_idx = -1;
            out.oom = true;
            return out;
        };
        if use_seed {
            let s = seed_slice.map_or((0.0, 0.0), |seed| seed[idx]);
            let sdy = (s.0 - seed_base.0).round() as i32;
            let sdx = (s.1 - seed_base.1).round() as i32;
            let rs = align_shift_one_frame(
                &ref_window,
                rw,
                rh,
                &ref_first,
                rfw,
                rfh,
                &frame,
                frame_w,
                frame_h,
                py_lo - sdy,
                py_hi - sdy,
                px_lo - sdx,
                px_hi - sdx,
                cfg,
            );
            let (mut dy_s, mut dx_s) = (sdy as f64, sdx as f64);
            if rs.success {
                dy_s = sdy as f64 + rs.dy;
                dx_s = sdx as f64 + rs.dx;
            }
            out.shifts[idx] = (dy_s, dx_s);
            continue;
        }
        let r = align_shift_one_frame(
            &ref_window,
            rw,
            rh,
            &ref_first,
            rfw,
            rfh,
            &frame,
            frame_w,
            frame_h,
            py_lo - dy_int_cum,
            py_hi - dy_int_cum,
            px_lo - dx_int_cum,
            px_hi - dx_int_cum,
            cfg,
        );
        let mut dy_store = dy_int_cum as f64;
        let mut dx_store = dx_int_cum as f64;
        if r.success {
            let dy_int = r.dy.round() as i32;
            let dx_int = r.dx.round() as i32;
            dy_int_cum += dy_int;
            dx_int_cum += dx_int;
            dy_store = dy_int_cum as f64 + (r.dy - dy_int as f64);
            dx_store = dx_int_cum as f64 + (r.dx - dx_int as f64);
        }
        out.shifts[idx] = (dy_store, dx_store);
    }

    // Forward sweep: idx from best+1 up to n-1.
    let mut dy_int_cum: i32 = 0;
    let mut dx_int_cum: i32 = 0;
    for idx in best + 1..n {
        let Some(frame) = provider(idx) else {
            out.best_frame_idx = -1;
            out.oom = true;
            return out;
        };
        if use_seed {
            let s = seed_slice.map_or((0.0, 0.0), |seed| seed[idx]);
            let sdy = (s.0 - seed_base.0).round() as i32;
            let sdx = (s.1 - seed_base.1).round() as i32;
            let rs = align_shift_one_frame(
                &ref_window,
                rw,
                rh,
                &ref_first,
                rfw,
                rfh,
                &frame,
                frame_w,
                frame_h,
                py_lo - sdy,
                py_hi - sdy,
                px_lo - sdx,
                px_hi - sdx,
                cfg,
            );
            let (mut dy_s, mut dx_s) = (sdy as f64, sdx as f64);
            if rs.success {
                dy_s = sdy as f64 + rs.dy;
                dx_s = sdx as f64 + rs.dx;
            }
            out.shifts[idx] = (dy_s, dx_s);
            continue;
        }
        let r = align_shift_one_frame(
            &ref_window,
            rw,
            rh,
            &ref_first,
            rfw,
            rfh,
            &frame,
            frame_w,
            frame_h,
            py_lo - dy_int_cum,
            py_hi - dy_int_cum,
            px_lo - dx_int_cum,
            px_hi - dx_int_cum,
            cfg,
        );
        let mut dy_store = dy_int_cum as f64;
        let mut dx_store = dx_int_cum as f64;
        if r.success {
            let dy_int = r.dy.round() as i32;
            let dx_int = r.dx.round() as i32;
            dy_int_cum += dy_int;
            dx_int_cum += dx_int;
            dy_store = dy_int_cum as f64 + (r.dy - dy_int as f64);
            dx_store = dx_int_cum as f64 + (r.dx - dx_int as f64);
        }
        out.shifts[idx] = (dy_store, dx_store);
    }
    out
}

/// `align_find_best_frames`: sliding window over neighbour-ratio sums.
pub fn align_find_best_frames(quality: &[f64], number_frames: usize, region_size: usize) -> Vec<usize> {
    let n = quality.len();
    if number_frames > region_size || region_size > n || number_frames == 0 {
        return Vec::new();
    }
    let mut best: Vec<usize> = Vec::new();
    let mut best_rank_sum = 0.0f64;
    for start in 0..=n - region_size {
        let mut in_window: Vec<usize> = (start..start + region_size).collect();
        // partial_sort descending by quality, take number_frames - matches
        // std::partial_sort semantics with the strict-greater comparator.
        crate::parx::sort_stable(&mut in_window[..], |a, b| crate::parx::cmp_nan_last(quality[*b], quality[*a]));
        in_window.truncate(number_frames);
        let s: f64 = in_window.iter().map(|&i| quality[i]).sum();
        if s > best_rank_sum {
            best_rank_sum = s;
            best = in_window;
        }
    }
    best
}

/// `AlignAverageResult`: the mean reference frame plus bookkeeping.
#[derive(Debug, Clone, Default)]
pub struct AlignAverageResult {
    pub mean_frame: Vec<f32>,
    pub width: usize,
    pub height: usize,
    pub indices_used: Vec<usize>,
    pub intersection: [i32; 4],
}

/// `align_average_frame_streamed`: build the aligned averaged reference.
/// `included` empty = all. Frames are raw u16 mono planes.
#[allow(clippy::too_many_arguments, clippy::needless_range_loop)] // the streaming contract and the index walks
pub fn align_average_frame_streamed<P: Fn(usize) -> Option<Vec<u16>>>(
    provider: &P,
    n: usize,
    frame_h: usize,
    frame_w: usize,
    quality: &[f64],
    shifts: &[(f64, f64)],
    cfg: &MppConfig,
    included: &[u8],
) -> AlignAverageResult {
    let mut out = AlignAverageResult::default();
    if n == 0 || shifts.len() != n || quality.len() != n {
        return out;
    }
    let have_mask = included.len() == n;
    let is_included = |i: usize| !have_mask || included[i] != 0;
    let n_included = (0..n).filter(|&i| is_included(i)).count();
    if n_included == 0 {
        return out;
    }

    let mut max_dy = i32::MIN;
    let mut min_dy = i32::MAX;
    let mut max_dx = i32::MIN;
    let mut min_dx = i32::MAX;
    for i in 0..n {
        if !is_included(i) {
            continue;
        }
        let sy = shifts[i].0.round() as i32;
        let sx = shifts[i].1.round() as i32;
        max_dy = max_dy.max(sy);
        min_dy = min_dy.min(sy);
        max_dx = max_dx.max(sx);
        min_dx = min_dx.min(sx);
    }
    out.intersection = [max_dy, min_dy + frame_h as i32, max_dx, min_dx + frame_w as i32];
    let (int_y_lo, int_y_hi, int_x_lo, int_x_hi) = (out.intersection[0], out.intersection[1], out.intersection[2], out.intersection[3]);
    if int_y_hi <= int_y_lo || int_x_hi <= int_x_lo {
        return out;
    }

    let n_target = {
        let base = ((n as f64) * cfg.align_frames_average_frame_percent as f64 / 100.0).ceil() as usize;
        base.max(1).min(n_included)
    };

    let indices: Vec<usize> = if cfg.align_frames_fast_changing_object {
        let window = (n_target * cfg.align_frames_best_frames_window_extension as usize).min(n);
        align_find_best_frames(quality, n_target, window)
    } else {
        let mut idx: Vec<usize> = (0..n).collect();
        crate::parx::sort_stable(&mut idx[..], |a, b| crate::parx::cmp_nan_last(quality[*b], quality[*a]));
        idx.truncate(n_target);
        idx
    };
    out.indices_used = indices.clone();

    let oh = (int_y_hi - int_y_lo) as usize;
    let ow = (int_x_hi - int_x_lo) as usize;
    let mut accum = vec![0f64; oh * ow];
    for &idx in &indices {
        let sy = shifts[idx].0.round() as i32;
        let sx = shifts[idx].1.round() as i32;
        let Some(frame) = provider(idx) else {
            continue;
        };
        crate::parx::chunks_mut_enum(&mut (accum)[..], ow, |y, row_out| {
            if y >= oh {
                return;
            }
            let src_y = (y as i32 + int_y_lo - sy) as usize;
            if src_y >= frame_h {
                return;
            }
            for x in 0..ow {
                let src_x = (x as i32 + int_x_lo - sx) as usize;
                if src_x >= frame_w {
                    continue;
                }
                row_out[x] += f64::from(frame[src_y * frame_w + src_x]);
            }
        });
    }

    let scale = (if cfg.bitdepth == 8 { 256.0 } else { 1.0 }) / indices.len() as f64;
    // `.astype(int32)` = truncation toward zero; stored as f32 here (u16 range).
    let trunc_to_i32 = |v: f64| v as i32;
    out.width = ow;
    out.height = oh;
    out.mean_frame = crate::parx::map_collect(&accum[..], |&v| trunc_to_i32(v * scale) as f32);
    out
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)] // the assertions read the fixtures field by field
mod tests {
    use super::*;

    #[test]
    fn align_pick_patch_prefers_structure() {
        let mut cfg = MppConfig::default();
        cfg.align_frames_border_width = 2;
        cfg.align_frames_search_width = 4;
        cfg.align_frames_rectangle_scale_factor = 2.0;
        // 64x64 frame: smooth on left half, structured block on right.
        let mut img = vec![1000u16; 64 * 64];
        for y in 30..50 {
            for x in 40..60 {
                img[y * 64 + x] = if (x + y) % 2 == 0 { 30000 } else { 1000 };
            }
        }
        let patch = align_pick_patch(&img, 64, 64, &cfg);
        assert!(patch[2] > 20, "patch should sit over the structured side: {:?}", patch);
    }

    #[test]
    fn centroid_blank_falls_back_to_centre() {
        let c = center_of_gravity(&[0u16; 100], 10, 10);
        assert_eq!(c, (4.5, 4.5));
    }

    #[test]
    fn centroid_single_dot() {
        let mut img = vec![0u16; 100];
        img[5 * 10 + 7] = 1000;
        let c = center_of_gravity(&img, 10, 10);
        assert!((c.0 - 5.0).abs() < 0.25 && (c.1 - 7.0).abs() < 0.25);
    }

    #[test]
    fn multilevel_finds_zero_shift_on_copy() {
        let cfg = MppConfig { frames_gauss_width: 5, align_frames_search_width: 14, ..MppConfig::default() };
        // 40x40 frame with a clear structure, 12x12 reference window.
        let mut frame = vec![0u16; 40 * 40];
        for y in 0..40 {
            for x in 0..40 {
                frame[y * 40 + x] = ((x * 37 + y * 51 + (x * y) % 13) % 31) as u16 * 800;
            }
        }
        let (py_lo, py_hi, px_lo, px_hi) = (12, 24, 12, 24);
        let f32win: Vec<f32> = frame.iter().map(|&v| v as f32).collect();
        let (refw, rw, rh) = slice_f32(&f32win, 40, py_lo, py_hi, px_lo, px_hi);
        let mut reff = Vec::new();
        for y in 0..rh.div_ceil(2) {
            for x in 0..rw.div_ceil(2) {
                reff.push(refw[(y * 2) * rw + x * 2]);
            }
        }
        let r = multilevel_correlation(
            &refw,
            rw,
            rh,
            &reff,
            rw.div_ceil(2),
            rh.div_ceil(2),
            &frame,
            40,
            40,
            py_lo as i32,
            py_hi as i32,
            px_lo as i32,
            px_hi as i32,
            cfg.frames_gauss_width,
            cfg.align_frames_search_width,
            false,
            None,
            false,
        );
        assert!(r.success);
        assert!(r.dy.abs() <= 1.0 && r.dx.abs() <= 1.0);
    }
}
