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

//! The warp-field stack of several shares in one pass (the fast profile). The warp engine of the
//! reference builds the displacement field of a frame from the points that selected it, so every
//! share warps every frame again. Here the field of a frame comes from all its points measured
//! with success (the distortion belongs to the frame, not to the selection): each frame is read
//! and warped once, then added to every share with the weights of that share.

use super::ap::MppAps;
use super::config::MppConfig;
use super::shift::{FrameOffset, MppShifts};
use super::stack::{ApQualities, dc_gray_planes, dc_signal_floor, dc_signal_ramp_f32};
use super::warp_stack::{DerotMapProvider, WarpStackResult, stack_float_to_uint16};
use rayon::prelude::*;

/// Down-weight floor for foreshortened (near-limb) samples (as the warp engine).
const DEROT_MU_FLOOR: f32 = 0.2;

#[derive(Clone, Copy)]
struct NodeAp {
    ap: usize,
    lambda: f32,
}

/// The accumulators of one share in a worker: sums and weights, background sums and weights.
struct ShareSums {
    acc: Vec<f32>,
    bg: Vec<f32>,
    wsum: Vec<f32>,
    bgw: Vec<f32>,
}

impl ShareSums {
    fn new(px: usize, c_ch: usize) -> Self {
        Self { acc: vec![0f32; px * c_ch], bg: vec![0f32; px * c_ch], wsum: vec![0f32; px], bgw: vec![0f32; px] }
    }
    fn add(&mut self, o: &Self) {
        for (d, s) in self.acc.iter_mut().zip(&o.acc) {
            *d += s;
        }
        for (d, s) in self.bg.iter_mut().zip(&o.bg) {
            *d += s;
        }
        for (d, s) in self.wsum.iter_mut().zip(&o.wsum) {
            *d += s;
        }
        for (d, s) in self.bgw.iter_mut().zip(&o.bgw) {
            *d += s;
        }
    }
}

/// [`super::warp_stack::stack_warp_apply_streamed`] for several shares (one [`ApQualities`] each)
/// in one pass; one result per share, in the order of `apqs`.
#[allow(clippy::too_many_arguments, clippy::needless_range_loop, clippy::too_many_lines)]
/// A rectangle of a frame as channel rows (see [`astrot_cv::warp::RectRows`]), on the 16-bit
/// scale; every worker keeps one and the reader refills it frame after frame.
#[derive(Debug, Default)]
pub struct RectFrame {
    pub data: Vec<f32>,
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
    pub cn: usize,
}

/// The reader of the fast profile: `(frame, source rectangle [x0, y0, x1, y1] the alignment points
/// sample, whether the whole frame is needed, the buffer to fill)` -> whether the frame was read.
/// It fills at least that rectangle (the whole frame when asked), with the chosen demosaic on the
/// rectangle and a cheaper one around it.
pub type RectFrameProvider<'a> = &'a (dyn Fn(usize, [usize; 4], bool, &mut RectFrame) -> bool + Sync);

#[allow(clippy::too_many_arguments)]
pub fn stack_warp_apply_multi<P: Sync + Fn(usize) -> Option<Vec<u16>>>(
    provider: &P,
    rect_provider: Option<RectFrameProvider<'_>>,
    num_frames: usize,
    frame_src_w: usize,
    frame_src_h: usize,
    num_layers: usize,
    aps: &MppAps,
    apqs: &[ApQualities],
    shifts: Option<&MppShifts>,
    offsets: &[FrameOffset],
    frame_brightness: &[f64],
    quality_sorted_idx: &[usize],
    intersection: [i32; 4],
    cfg: &MppConfig,
    included: Option<&[u8]>,
    max_threads: usize,
    derot: Option<DerotMapProvider>,
) -> Vec<WarpStackResult> {
    let k_n = apqs.len();
    let m = aps.records.len();
    let n = num_frames;
    let c_ch = num_layers;
    let s_scale = cfg.output_scale.max(1.0);
    let dim_y = (intersection[1] - intersection[0]).max(0) as usize;
    let dim_x = (intersection[3] - intersection[2]).max(0) as usize;
    let d_y = (dim_y as f64 * s_scale).round() as usize;
    let d_x = (dim_x as f64 * s_scale).round() as usize;
    if k_n == 0 || m == 0 || n == 0 || dim_y == 0 || dim_x == 0 || offsets.len() != n {
        return vec![WarpStackResult::default(); k_n];
    }

    // Static geometry: the coarse interpolation grid and the weights of the points on it (as the
    // warp engine).
    let step = cfg.step_size();
    let cs = 8.max(step / 3);
    let gy_n = (dim_y as f64 / f64::from(cs)).round().max(2.0) as usize;
    let gx_n = (dim_x as f64 / f64::from(cs)).round().max(2.0) as usize;
    let node_pos = |g: usize, dim: usize, g_n: usize| (g as f64 + 0.5) * dim as f64 / g_n as f64 - 0.5;
    let ap_wy: Vec<Vec<f32>> = aps
        .records
        .iter()
        .map(|r| super::stack::stack_one_dim_weight(r.patch_y_low, r.patch_y_high, r.y, r.patch_y_low == 0, r.patch_y_high == dim_y as i32))
        .collect();
    let ap_wx: Vec<Vec<f32>> = aps
        .records
        .iter()
        .map(|r| super::stack::stack_one_dim_weight(r.patch_x_low, r.patch_x_high, r.x, r.patch_x_low == 0, r.patch_x_high == dim_x as i32))
        .collect();
    let mut node_aps: Vec<Vec<NodeAp>> = vec![Vec::new(); gy_n * gx_n];
    for gy in 0..gy_n {
        let ny = node_pos(gy, dim_y, gy_n).round() as i32;
        for gx in 0..gx_n {
            let nx = node_pos(gx, dim_x, gx_n).round() as i32;
            let list = &mut node_aps[gy * gx_n + gx];
            let mut lsum = 0.0f64;
            for a in 0..m {
                let r = aps.records[a];
                if ny < r.patch_y_low || ny >= r.patch_y_high || nx < r.patch_x_low || nx >= r.patch_x_high {
                    continue;
                }
                let l = f64::from(ap_wy[a][(ny - r.patch_y_low) as usize]) * f64::from(ap_wx[a][(nx - r.patch_x_low) as usize]);
                if l <= 0.0 {
                    continue;
                }
                list.push(NodeAp { ap: a, lambda: l as f32 });
                lsum += l;
            }
            if lsum > 1.0 {
                let inv = (1.0 / lsum) as f32;
                for e in list.iter_mut() {
                    e.lambda *= inv;
                }
            }
        }
    }
    let nbr_radius = (step * 8) / 5;
    let mut ap_nbrs: Vec<Vec<usize>> = vec![Vec::new(); m];
    for a in 0..m {
        for b in a + 1..m {
            if (aps.records[a].y - aps.records[b].y).abs() <= nbr_radius && (aps.records[a].x - aps.records[b].x).abs() <= nbr_radius {
                ap_nbrs[a].push(b);
                ap_nbrs[b].push(a);
            }
        }
    }
    let clamp_thr = 2.0f32.max(0.5 * cfg.alignment_points_search_width as f32);
    let holes = {
        let mut covc = vec![0f32; gy_n * gx_n];
        for (i, list) in node_aps.iter().enumerate() {
            covc[i] = list.iter().map(|e| e.lambda).sum();
        }
        let cov = astrot_cv::ocv::resize_cubic_f32(&covc, gx_n, gy_n, d_x, d_y);
        cov.iter().any(|&v| v < 0.05)
    };
    let tops: Vec<std::collections::HashSet<usize>> =
        apqs.iter().map(|apq| quality_sorted_idx.iter().take(apq.stack_size).copied().collect()).collect();
    let median_brightness = if cfg.frames_normalization {
        let mut sorted_b = frame_brightness.to_vec();
        crate::parx::sort_stable(&mut sorted_b[..], |a, b| crate::parx::cmp_nan_last(a, b));
        let nn = sorted_b.len();
        if nn == 0 {
            0.0
        } else if nn % 2 == 1 {
            sorted_b[nn / 2]
        } else {
            0.5 * (sorted_b[nn / 2 - 1] + sorted_b[nn / 2])
        }
    } else {
        0.0
    };
    let work: Vec<usize> = (0..n).filter(|&f| included.is_none_or(|inc| f >= inc.len() || inc[f] != 0)).collect();
    let nt = max_threads.max(1);
    let trust_failed = cfg.alignment_points_smooth_radius > 0.0;
    let px = d_y * d_x;
    // The taps of the coarse grid on the canvas: cubic for the field, linear for the weights.
    let (xt_c, yt_c) = (astrot_cv::ocv::ResizeTaps::new(gx_n, d_x, true), astrot_cv::ocv::ResizeTaps::new(gy_n, d_y, true));
    let (xt_l, yt_l) = (astrot_cv::ocv::ResizeTaps::new(gx_n, d_x, false), astrot_cv::ocv::ResizeTaps::new(gy_n, d_y, false));

    let worker = |fs: &[usize]| -> Vec<ShareSums> {
        crate::parx::simd(|| {
            let mut sums: Vec<ShareSums> = (0..k_n).map(|_| ShareSums::new(px, c_ch)).collect();
            let mut sy_a = vec![0f32; m];
            let mut sx_a = vec![0f32; m];
            let mut ok_a = vec![0u8; m];
            let mut w_ak = vec![0f32; m];
            let mut dy_c = vec![0f32; gy_n * gx_n];
            let mut dx_c = vec![0f32; gy_n * gx_n];
            let mut sup = vec![0u8; gy_n * gx_n];
            let mut supn = vec![0u8; gy_n * gx_n];
            let mut dmx = if derot.is_some() { vec![0f32; px] } else { Vec::new() };
            let mut dmy = if derot.is_some() { vec![0f32; px] } else { Vec::new() };
            let mut dmu = if derot.is_some() { vec![0f32; px] } else { Vec::new() };
            let mut dyd = vec![0f32; px];
            let mut dxd = vec![0f32; px];
            let mut rtmp: Vec<f32> = Vec::new();
            let (mut ap_mx, mut ap_my, mut ap_warp) = (Vec::<f32>::new(), Vec::<f32>::new(), Vec::<f32>::new());
            let mut rframe = RectFrame::default();
            let mut wcs = vec![vec![0f32; gy_n * gx_n]; k_n];
            let mut wdr = vec![vec![0f32; px]; k_n];
            let mut has_w = vec![false; k_n];
            let mut col_on = vec![false; gx_n];
            let mut row_on = vec![false; gy_n];
            let mut vf = vec![0f32; px];
            let mut sub_mx = vec![0f32; px];
            let mut sub_my = vec![0f32; px];
            let mut warped = vec![0f32; px * c_ch];
            let mut in_bgs = vec![false; k_n];
            let mut repl: Vec<(usize, f32, f32)> = Vec::new();
            let (mut vy, mut vx): (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
            let mut frame_f32: Vec<f32> = Vec::new();
            let (fw_s, fh_s) = if s_scale != 1.0 {
                ((frame_src_w as f64 * s_scale).round() as usize, (frame_src_h as f64 * s_scale).round() as usize)
            } else {
                (frame_src_w, frame_src_h)
            };

            for &f in fs {
                let mut any = false;
                for k in 0..k_n {
                    in_bgs[k] = holes && tops[k].contains(&f);
                    any |= in_bgs[k] || apqs[k].used_alignment_points.get(f).is_some_and(|u| !u.is_empty());
                }
                if !any {
                    continue;
                }
                let norm = if cfg.frames_normalization && f < frame_brightness.len() {
                    Some((median_brightness / (frame_brightness[f] + 1e-7)) as f32)
                } else {
                    None
                };

                // The shifts of every point of the frame.
                for a in 0..m {
                    match shifts {
                        Some(sh) if (f * m + a) * 2 + 1 < sh.shifts.len() => {
                            sy_a[a] = sh.shifts[(f * m + a) * 2] as f32;
                            sx_a[a] = sh.shifts[(f * m + a) * 2 + 1] as f32;
                            ok_a[a] = if trust_failed { 1 } else { sh.success[f * m + a] };
                        }
                        Some(_) => {
                            sy_a[a] = 0.0;
                            sx_a[a] = 0.0;
                            ok_a[a] = 0;
                        }
                        None => {
                            sy_a[a] = 0.0;
                            sx_a[a] = 0.0;
                            ok_a[a] = 1;
                        }
                    }
                }
                // Robust clamp: a point far from the median of its neighbours takes that median.
                repl.clear();
                for a in 0..m {
                    if ok_a[a] == 0 {
                        continue;
                    }
                    vy.clear();
                    vx.clear();
                    for &b in &ap_nbrs[a] {
                        if ok_a[b] != 0 {
                            vy.push(sy_a[b]);
                            vx.push(sx_a[b]);
                        }
                    }
                    if vy.len() < 3 {
                        continue;
                    }
                    let hl = vy.len() / 2;
                    vy.select_nth_unstable_by(hl, |a, b| crate::parx::cmp_nan_last(a, b));
                    vx.select_nth_unstable_by(hl, |a, b| crate::parx::cmp_nan_last(a, b));
                    let (my, mx) = (vy[hl], vx[hl]);
                    if (sy_a[a] - my).abs() > clamp_thr || (sx_a[a] - mx).abs() > clamp_thr {
                        repl.push((a, my, mx));
                    }
                }
                for &(a, my, mx) in &repl {
                    sy_a[a] = my;
                    sx_a[a] = mx;
                }
                // The displacement field of the frame from all its points.
                for (i, list) in node_aps.iter().enumerate() {
                    let (mut den, mut ny, mut nx) = (0f64, 0f64, 0f64);
                    for e in list {
                        if ok_a[e.ap] == 0 {
                            continue;
                        }
                        let l = f64::from(e.lambda);
                        den += l;
                        ny += l * f64::from(sy_a[e.ap]);
                        nx += l * f64::from(sx_a[e.ap]);
                    }
                    dy_c[i] = if den > 1e-12 { (ny / den) as f32 } else { 0.0 };
                    dx_c[i] = if den > 1e-12 { (nx / den) as f32 } else { 0.0 };
                    sup[i] = u8::from(den > 1e-12);
                }
                // Jacobi growth of the field into the nodes without support (as the warp engine).
                let mut remaining = sup.iter().filter(|&&s| s == 0).count();
                while remaining > 0 {
                    supn.copy_from_slice(&sup);
                    let prev = remaining;
                    for gy in 0..gy_n {
                        for gx in 0..gx_n {
                            if sup[gy * gx_n + gx] != 0 {
                                continue;
                            }
                            let (mut sy, mut sx, mut cnt) = (0f64, 0f64, 0usize);
                            for dyy in -1i64..=1 {
                                let nyi = gy as i64 + dyy;
                                if nyi < 0 || nyi >= gy_n as i64 {
                                    continue;
                                }
                                for dxx in -1i64..=1 {
                                    let nxi = gx as i64 + dxx;
                                    if nxi < 0 || nxi >= gx_n as i64 || (dyy == 0 && dxx == 0) {
                                        continue;
                                    }
                                    let idx = (nyi * gx_n as i64 + nxi) as usize;
                                    if sup[idx] == 0 {
                                        continue;
                                    }
                                    sy += f64::from(dy_c[idx]);
                                    sx += f64::from(dx_c[idx]);
                                    cnt += 1;
                                }
                            }
                            if cnt > 0 {
                                dy_c[gy * gx_n + gx] = (sy / cnt as f64) as f32;
                                dx_c[gy * gx_n + gx] = (sx / cnt as f64) as f32;
                                supn[gy * gx_n + gx] = 1;
                                remaining -= 1;
                            }
                        }
                    }
                    std::mem::swap(&mut sup, &mut supn);
                    if remaining == prev {
                        break;
                    }
                }
                let have_derot = derot.is_some_and(|p| p(f, d_y, d_x, &mut dmx, &mut dmy, &mut dmu));

                // The weights of every share on the coarse grid: the points that selected the frame in
                // that share. The canvas samples a weight reaches are those whose interpolation
                // stencil holds a node of non-zero weight: that rectangle (the whole canvas for a
                // background frame) is the only part of the canvas the frame is computed on. Outside
                // it every weight is zero, so the sums are the ones of the whole canvas, bit for bit.
                col_on.iter_mut().for_each(|v| *v = false);
                row_on.iter_mut().for_each(|v| *v = false);
                let mut any_w = false;
                for k in 0..k_n {
                    let used = apqs[k].used_alignment_points.get(f).map_or(&[][..], |u| &u[..]);
                    has_w[k] = !used.is_empty();
                    if used.is_empty() {
                        continue;
                    }
                    for u in used {
                        w_ak[u.ap] = u.weight;
                    }
                    let wc = &mut wcs[k];
                    for (i, list) in node_aps.iter().enumerate() {
                        let mut s = 0f64;
                        for e in list {
                            s += f64::from(e.lambda) * f64::from(w_ak[e.ap]);
                        }
                        wc[i] = s as f32;
                        if wc[i] != 0.0 {
                            col_on[i % gx_n] = true;
                            row_on[i / gx_n] = true;
                            any_w = true;
                        }
                    }
                    for u in used {
                        w_ak[u.ap] = 0.0;
                    }
                }
                let need_all = (0..k_n).any(|k| in_bgs[k]);
                if !any_w && !need_all {
                    continue;
                }
                let reach = |t: &astrot_cv::ocv::ResizeTaps, on: &[bool], n: usize| -> (usize, usize) {
                    let hit = |x: usize| t.idx[x][..t.k].iter().any(|&s| on[s]);
                    let lo = (0..n).find(|&x| hit(x)).unwrap_or(n);
                    let hi = (0..n).rev().find(|&x| hit(x)).map_or(0, |x| x + 1);
                    (lo, hi)
                };
                // the rectangle the points weigh on, and the one the frame is warped on (the whole
                // canvas for a background frame)
                let ((ax0, ax1), (ay0, ay1)) =
                    if any_w && !have_derot { (reach(&xt_l, &col_on, d_x), reach(&yt_l, &row_on, d_y)) } else { ((0, d_x), (0, d_y)) };
                let ((bx0, bx1), (by0, by1)) = if need_all || have_derot { ((0, d_x), (0, d_y)) } else { ((ax0, ax1), (ay0, ay1)) };
                if bx1 <= bx0 || by1 <= by0 {
                    continue;
                }
                let (bw, bh) = (bx1 - bx0, by1 - by0);
                let rpx = bw * bh;

                // The displacement field and the sample positions on the rectangle.
                astrot_cv::ocv::resize_rect_f32(&dy_c, gx_n, gy_n, &xt_c, &yt_c, bx0, bx1, by0, by1, &mut rtmp, &mut dyd[..rpx]);
                astrot_cv::ocv::resize_rect_f32(&dx_c, gx_n, gy_n, &xt_c, &yt_c, bx0, bx1, by0, by1, &mut rtmp, &mut dxd[..rpx]);
                let oy = (offsets[f].dy * s_scale) as f32;
                let ox = (offsets[f].dx * s_scale) as f32;
                let s32 = s_scale as f32;
                let (h_max, w_max) = ((fh_s - 1) as f32, (fw_s - 1) as f32);
                for y in 0..bh {
                    for x in 0..bw {
                        let q = y * bw + x;
                        let i = (by0 + y) * d_x + bx0 + x;
                        let by = if have_derot { dmy[i] } else { (by0 + y) as f32 };
                        let bx = if have_derot { dmx[i] } else { (bx0 + x) as f32 };
                        let my = by + oy - dyd[q] * s32;
                        let mx = bx + ox - dxd[q] * s32;
                        sub_my[q] = my;
                        sub_mx[q] = mx;
                        vf[q] = if my >= 0.0 && my <= h_max && mx >= 0.0 && mx <= w_max { 1.0 } else { 0.0 };
                    }
                }
                for k in 0..k_n {
                    if !has_w[k] {
                        continue;
                    }
                    let wd = &mut wdr[k];
                    astrot_cv::ocv::resize_rect_f32(&wcs[k], gx_n, gy_n, &xt_l, &yt_l, bx0, bx1, by0, by1, &mut rtmp, &mut wd[..rpx]);
                    for y in 0..bh {
                        for x in 0..bw {
                            let q = y * bw + x;
                            wd[q] *= vf[q];
                            if have_derot {
                                let i = (by0 + y) * d_x + bx0 + x;
                                wd[q] *= dmu[i].max(DEROT_MU_FLOOR) * if dmu[i] > 0.0 { 1.0 } else { 0.0 };
                            }
                        }
                    }
                }
                // The frame, read now that the field says which samples are needed: in the fast
                // profile only the source rectangle of the points, into the buffer of the worker
                // (demosaiced with the chosen method there, bilinearly around it for a background
                // frame); otherwise the whole frame as it is stored.
                let rect_path = cfg.stack_warp_interp == 0 && cfg.alignment_points_method == 1 && s_scale == 1.0;
                let frame_scaled_buf: Vec<f32>;
                let frame_scaled: &[f32] = match rect_provider.filter(|_| rect_path) {
                    Some(rp) => {
                        let (mut sx0, mut sy0, mut sx1, mut sy1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                        for y in ay0..ay1 {
                            let o = (y - by0) * bw + (ax0 - bx0);
                            for q in o..o + (ax1 - ax0) {
                                let (mx, my) = (sub_mx[q], sub_my[q]);
                                if mx.is_finite() && my.is_finite() {
                                    sx0 = sx0.min(mx);
                                    sx1 = sx1.max(mx);
                                    sy0 = sy0.min(my);
                                    sy1 = sy1.max(my);
                                }
                            }
                        }
                        // the reach of the Lanczos4 kernel around the samples
                        let src = if sx1 >= sx0 {
                            let cl = |v: f32, hi: usize| (v.max(0.0) as usize).min(hi);
                            [
                                cl(sx0.floor() - 4.0, fw_s),
                                cl(sy0.floor() - 4.0, fh_s),
                                cl(sx1.ceil() + 5.0, fw_s),
                                cl(sy1.ceil() + 5.0, fh_s),
                            ]
                        } else {
                            [0, 0, fw_s, fh_s]
                        };
                        if !rp(f, src, need_all, &mut rframe) {
                            continue;
                        }
                        if let Some(sc) = norm {
                            rframe.data.iter_mut().for_each(|x| *x *= sc);
                        }
                        &[]
                    }
                    None => {
                        let Some(frame_raw) = provider(f) else { continue };
                        frame_f32.resize(frame_raw.len(), 0.0);
                        match norm {
                            Some(sc) => {
                                for (dst, &v) in frame_f32.iter_mut().zip(frame_raw.iter()) {
                                    *dst = f32::from(v) * sc;
                                }
                            }
                            None => {
                                for (dst, &v) in frame_f32.iter_mut().zip(frame_raw.iter()) {
                                    *dst = f32::from(v);
                                }
                            }
                        }
                        if s_scale != 1.0 {
                            frame_scaled_buf =
                                astrot_cv::ocv::resize_linear_channels_f32(&frame_f32, frame_src_w, frame_src_h, c_ch, fw_s, fh_s);
                            &frame_scaled_buf
                        } else {
                            &frame_f32
                        }
                    }
                };
                let partial_ap = ax1 > ax0 && ay1 > ay0 && (ax1 - ax0) * (ay1 - ay0) < bw * bh;
                let rect_src =
                    astrot_cv::warp::RectRows { data: &rframe.data, x0: rframe.x0, y0: rframe.y0, w: rframe.w, h: rframe.h, cn: rframe.cn };
                if rect_path && rect_provider.is_some() {
                    if need_all && partial_ap {
                        // a background frame: bilinear on the canvas the points do not cover,
                        // Lanczos4 on their rectangle
                        astrot_cv::warp::remap_linear_rect(
                            &rect_src,
                            &mut warped[..bw * bh * c_ch],
                            bw,
                            bh,
                            &sub_mx[..bw * bh],
                            &sub_my[..bw * bh],
                        );
                        let (aw, ah) = (ax1 - ax0, ay1 - ay0);
                        ap_mx.resize(aw * ah, 0.0);
                        ap_my.resize(aw * ah, 0.0);
                        ap_warp.resize(aw * ah * c_ch, 0.0);
                        for y in 0..ah {
                            let s = (ay0 - by0 + y) * bw + (ax0 - bx0);
                            ap_mx[y * aw..(y + 1) * aw].copy_from_slice(&sub_mx[s..s + aw]);
                            ap_my[y * aw..(y + 1) * aw].copy_from_slice(&sub_my[s..s + aw]);
                        }
                        astrot_cv::warp::remap_lanczos4_lanes_rect(&rect_src, &mut ap_warp[..], aw, ah, &ap_mx[..], &ap_my[..]);
                        for y in 0..ah {
                            let s = ((ay0 - by0 + y) * bw + (ax0 - bx0)) * c_ch;
                            warped[s..s + aw * c_ch].copy_from_slice(&ap_warp[y * aw * c_ch..(y + 1) * aw * c_ch]);
                        }
                    } else {
                        astrot_cv::warp::remap_lanczos4_lanes_rect(
                            &rect_src,
                            &mut warped[..bw * bh * c_ch],
                            bw,
                            bh,
                            &sub_mx[..bw * bh],
                            &sub_my[..bw * bh],
                        );
                    }
                } else if cfg.stack_warp_interp == 0 && cfg.alignment_points_method == 1 && need_all && partial_ap {
                    // the fast profile, a background frame: the canvas the points do not cover only
                    // feeds the background (the sky, the borders), read bilinearly; the rectangle of
                    // the points is read with Lanczos4 on vector lanes as every other frame
                    astrot_cv::warp::remap(
                        frame_scaled,
                        fw_s,
                        fh_s,
                        c_ch,
                        &mut warped[..bw * bh * c_ch],
                        bw,
                        bh,
                        &sub_mx[..bw * bh],
                        &sub_my[..bw * bh],
                        astrot_cv::warp::Interpolation::Linear,
                        astrot_cv::warp::Border::Replicate,
                    );
                    let (aw, ah) = (ax1 - ax0, ay1 - ay0);
                    ap_mx.resize(aw * ah, 0.0);
                    ap_my.resize(aw * ah, 0.0);
                    ap_warp.resize(aw * ah * c_ch, 0.0);
                    for y in 0..ah {
                        let s = (ay0 - by0 + y) * bw + (ax0 - bx0);
                        ap_mx[y * aw..(y + 1) * aw].copy_from_slice(&sub_mx[s..s + aw]);
                        ap_my[y * aw..(y + 1) * aw].copy_from_slice(&sub_my[s..s + aw]);
                    }
                    astrot_cv::warp::remap_lanczos4_lanes_f32(
                        frame_scaled,
                        fw_s,
                        fh_s,
                        c_ch,
                        &mut ap_warp[..],
                        aw,
                        ah,
                        &ap_mx[..],
                        &ap_my[..],
                    );
                    for y in 0..ah {
                        let s = ((ay0 - by0 + y) * bw + (ax0 - bx0)) * c_ch;
                        warped[s..s + aw * c_ch].copy_from_slice(&ap_warp[y * aw * c_ch..(y + 1) * aw * c_ch]);
                    }
                } else if cfg.stack_warp_interp == 0 && cfg.alignment_points_method == 1 {
                    // the fast profile: the same Lanczos4 samples summed on vector lanes
                    astrot_cv::warp::remap_lanczos4_lanes_f32(
                        frame_scaled,
                        fw_s,
                        fh_s,
                        c_ch,
                        &mut warped[..bw * bh * c_ch],
                        bw,
                        bh,
                        &sub_mx[..bw * bh],
                        &sub_my[..bw * bh],
                    );
                } else if cfg.stack_warp_interp == 3 {
                    astrot_cv::warp::remap_catmull_rom_f32(
                        frame_scaled,
                        fw_s,
                        fh_s,
                        c_ch,
                        &mut warped[..bw * bh * c_ch],
                        bw,
                        bh,
                        &sub_mx[..bw * bh],
                        &sub_my[..bw * bh],
                    );
                } else {
                    let interp = match cfg.stack_warp_interp {
                        1 => astrot_cv::warp::Interpolation::Cubic,
                        2 => astrot_cv::warp::Interpolation::Linear,
                        _ => astrot_cv::warp::Interpolation::Lanczos4,
                    };
                    astrot_cv::warp::remap(
                        frame_scaled,
                        fw_s,
                        fh_s,
                        c_ch,
                        &mut warped[..bw * bh * c_ch],
                        bw,
                        bh,
                        &sub_mx[..bw * bh],
                        &sub_my[..bw * bh],
                        interp,
                        astrot_cv::warp::Border::Replicate,
                    );
                }
                for k in 0..k_n {
                    let sk = &mut sums[k];
                    let wd = if has_w[k] { Some(&wdr[k][..]) } else { None };
                    if wd.is_none() && !in_bgs[k] {
                        continue;
                    }
                    // Row by row; a sample of zero weight adds nothing (`x * 0` leaves every finite
                    // sum as it is), so it is skipped without touching the sums: a frame weighs only
                    // near the points that chose it.
                    for y in 0..bh {
                        let i0 = (by0 + y) * d_x + bx0;
                        let wrow = &warped[y * bw * c_ch..(y + 1) * bw * c_ch];
                        if let Some(wd) = wd {
                            let wd = &wd[y * bw..(y + 1) * bw];
                            let acc = &mut sk.acc[i0 * c_ch..(i0 + bw) * c_ch];
                            let wsum = &mut sk.wsum[i0..i0 + bw];
                            for (x, &w) in wd.iter().enumerate() {
                                if w == 0.0 {
                                    continue;
                                }
                                for ch in 0..c_ch {
                                    acc[x * c_ch + ch] += wrow[x * c_ch + ch] * w;
                                }
                                wsum[x] += w;
                            }
                        }
                        if in_bgs[k] {
                            let vrow = &vf[y * bw..(y + 1) * bw];
                            let bg = &mut sk.bg[i0 * c_ch..(i0 + bw) * c_ch];
                            let bgw = &mut sk.bgw[i0..i0 + bw];
                            for (x, &v) in vrow.iter().enumerate() {
                                if v == 0.0 {
                                    continue;
                                }
                                for ch in 0..c_ch {
                                    bg[x * c_ch + ch] += wrow[x * c_ch + ch] * v;
                                }
                                bgw[x] += v;
                            }
                        }
                    }
                }
            }
            sums
        })
    };

    let mut total: Vec<ShareSums> = (0..k_n).map(|_| ShareSums::new(px, c_ch)).collect();
    if nt <= 1 || work.len() < 4 {
        total = worker(&work);
    } else {
        // Worker t takes the frames t, t + nt, t + 2 nt, ...: the cost of a frame follows the
        // seeing along the capture, so contiguous blocks leave some workers with the costly
        // stretches; a fixed stride keeps the sums deterministic.
        let lanes: Vec<Vec<usize>> = (0..nt).map(|t| work.iter().skip(t).step_by(nt).copied().collect()).collect();
        let parts: Vec<Vec<ShareSums>> = lanes.par_iter().map(|l| worker(l)).collect();
        crate::parx::simd(|| {
            for part in parts {
                for (t, p) in total.iter_mut().zip(&part) {
                    t.add(p);
                }
            }
        });
    }

    total
        .into_iter()
        .zip(apqs)
        .map(|(mut s, apq)| {
            // Compose acc / wsum, then the soft background blend (as the warp engine).
            crate::parx::each_mut(&mut s.wsum[..], |w| {
                if *w < 1e-30 {
                    *w = 1e-30;
                }
            });
            let mut mean_ch = vec![0f32; px * c_ch];
            crate::parx::chunks_mut_enum(&mut mean_ch[..], c_ch, |i, px_out| {
                let dn = s.wsum[i];
                let base = i * c_ch;
                for ch in 0..c_ch {
                    px_out[ch] = s.acc[base + ch] / dn;
                }
            });
            if holes && apq.stack_size > 0 {
                let blend_denom = cfg.stack_frames_background_blend_threshold * apq.stack_size as f64;
                let mut fg: Vec<f32> =
                    crate::parx::map_collect(&s.wsum[..], |&w| (f64::from(w) * 0.5 / blend_denom).clamp(0.0, 1.0) as f32);
                crate::parx::each_mut(&mut fg[..], |v| {
                    let t = *v;
                    *v = 3.0 * t * t - 2.0 * t * t * t;
                });
                let lo = dc_signal_floor(cfg);
                if lo > 0.0 {
                    let cov: Vec<f32> =
                        crate::parx::map_collect(&s.wsum[..], |&w| (f64::from(w) * 10.0 / blend_denom).clamp(0.0, 1.0) as f32);
                    let gray = dc_gray_planes(&mean_ch, d_x, d_y, c_ch);
                    let sig = dc_signal_ramp_f32(&gray, lo);
                    crate::parx::each_mut_enum(&mut fg[..], |i, f| {
                        let sv = sig[i].min(cov[i]);
                        if sv > *f {
                            *f = sv;
                        }
                    });
                }
                crate::parx::each_mut(&mut s.bgw[..], |w| {
                    if *w < 1e-30 {
                        *w = 1e-30;
                    }
                });
                crate::parx::chunks_mut_enum(&mut mean_ch[..], c_ch, |i, px_out| {
                    let bw = s.bgw[i];
                    let fgi = fg[i];
                    let base = i * c_ch;
                    for ch in 0..c_ch {
                        let bgm = s.bg[base + ch] / bw;
                        let diff = px_out[ch] - bgm;
                        px_out[ch] = bgm + diff * fgi;
                    }
                });
            }
            WarpStackResult {
                image: stack_float_to_uint16(&mean_ch, c_ch, cfg.bitdepth),
                width: d_x,
                height: d_y,
                num_layers: c_ch,
                oom: false,
                cancelled: false,
            }
        })
        .collect()
}
