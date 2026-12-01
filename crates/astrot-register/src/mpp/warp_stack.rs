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

use super::ap::MppAps;
use super::config::MppConfig;
use super::shift::{FrameOffset, MppShifts};
use super::stack::{ApQualities, dc_gray_planes, dc_signal_floor, dc_signal_ramp_f32};
use rayon::prelude::*;

/// Down-weight floor for foreshortened (near-limb) samples.
const DEROT_MU_FLOOR: f32 = 0.2;

/// Per-frame derotation map provider: fills (dmx, dmy, dmu), each DY·DX;
/// returns false when no map is available for the frame.
pub type DerotMapProvider<'a> = &'a (dyn Fn(usize, usize, usize, &mut [f32], &mut [f32], &mut [f32]) -> bool + Sync);

/// `WarpStackResult`.
#[derive(Debug, Clone, Default)]
pub struct WarpStackResult {
    /// The stacked u16 image, channel-interleaved.
    pub image: Vec<u16>,
    pub width: usize,
    pub height: usize,
    pub num_layers: usize,
    pub oom: bool,
    pub cancelled: bool,
}

/// `stack_float_to_uint16`: skimage img_as_uint style final conversion.
/// img_as_uint style converison; num_layers is unused because the
/// [0,1] normalisation is per-layer identical.
pub fn stack_float_to_uint16(buf: &[f32], _num_layers: usize, bitdepth: i32) -> Vec<u16> {
    let in_max = if bitdepth == 8 { 255.0f64 } else { 65535.0 };
    buf.iter()
        .map(|&v| {
            let nv = (f64::from(v) / in_max).clamp(0.0, 1.0);
            let iv = (nv * 65535.0 + 0.5) as i64;
            iv.clamp(0, 65535) as u16
        })
        .collect()
}

#[derive(Clone, Copy)]
struct NodeAp {
    ap: usize,
    lambda: f32,
}

/// The four accumulators a worker hands back: luminance sum and its weights, then the
/// background sums and their weights.
type WorkerSums = (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>);

/// `stack_warp_apply_streamed`.
#[allow(clippy::too_many_arguments, clippy::needless_range_loop)] // the signature and the numeric accumulators
pub fn stack_warp_apply_streamed<P: Sync + Fn(usize) -> Option<Vec<u16>>>(
    provider: &P,
    num_frames: usize,
    frame_src_w: usize,
    frame_src_h: usize,
    num_layers: usize,
    aps: &MppAps,
    apq: &ApQualities,
    shifts: Option<&MppShifts>,
    offsets: &[FrameOffset],
    frame_brightness: &[f64],
    quality_sorted_idx: &[usize],
    intersection: [i32; 4],
    cfg: &MppConfig,
    included: Option<&[u8]>,
    max_threads: usize,
    derot: Option<DerotMapProvider>,
) -> WarpStackResult {
    let mut out = WarpStackResult::default();
    let m = aps.records.len();
    let n = num_frames;
    let c_ch = num_layers;
    let s_scale = cfg.output_scale.max(1.0);
    let dim_y = (intersection[1] - intersection[0]).max(0) as usize;
    let dim_x = (intersection[3] - intersection[2]).max(0) as usize;
    let d_y = (dim_y as f64 * s_scale).round() as usize;
    let d_x = (dim_x as f64 * s_scale).round() as usize;
    if m == 0 || n == 0 || dim_y == 0 || dim_x == 0 || offsets.len() != n {
        return out;
    }

    // Static geometry: coarse interpolation grid.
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
                crate::parx::each_mut(&mut (list)[..], |e| {
                    e.lambda *= inv;
                });
            }
        }
    }

    // AP neighbour lists for the robust clamp (1.6 × grid step).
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

    // Coverage: does the canvas need the background blend?
    let holes = {
        let mut covc = vec![0f32; gy_n * gx_n];
        for gy in 0..gy_n {
            for gx in 0..gx_n {
                let mut s = 0.0f32;
                for e in &node_aps[gy * gx_n + gx] {
                    s += e.lambda;
                }
                covc[gy * gx_n + gx] = s;
            }
        }
        let cov = astrot_cv::ocv::resize_cubic_f32(&covc, gx_n, gy_n, d_x, d_y);
        cov.iter().any(|&v| v < 0.05)
    };

    let top_for_bg: std::collections::HashSet<usize> = quality_sorted_idx.iter().take(apq.stack_size).copied().collect();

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

    // Shared identity maps.
    let mut row_idx = vec![0f32; d_y * d_x];
    let mut col_idx = vec![0f32; d_y * d_x];
    for y in 0..d_y {
        for x in 0..d_x {
            row_idx[y * d_x + x] = y as f32;
            col_idx[y * d_x + x] = x as f32;
        }
    }

    let work: Vec<usize> = (0..n).filter(|&f| included.is_none_or(|inc| f >= inc.len() || inc[f] != 0)).collect();

    // Accumulators (serial merge; the frame loop parallelises with per-thread
    // buffers and a final reduction with fixed frame order inside a thread's
    // slice - like the OpenMP version. To keep bit-identical results to the
    // single-thread path we run serially when max_threads == 1).
    let nt = max_threads.max(1);

    // The taps of the coarse grid on the canvas: linear for the weights, cubic for the field.
    let (xt_c, yt_c) = (astrot_cv::ocv::ResizeTaps::new(gx_n, d_x, true), astrot_cv::ocv::ResizeTaps::new(gy_n, d_y, true));
    let (xt_l, yt_l) = (astrot_cv::ocv::ResizeTaps::new(gx_n, d_x, false), astrot_cv::ocv::ResizeTaps::new(gy_n, d_y, false));
    let worker = |fs: &[usize]| -> WorkerSums {
        crate::parx::simd(|| {
            let mut lacc = vec![0f32; d_y * d_x * c_ch];
            let mut lbg = vec![0f32; d_y * d_x * c_ch];
            let mut lwsum = vec![0f32; d_y * d_x];
            let mut lbgw = vec![0f32; d_y * d_x];
            let mut w_a = vec![0f32; m];
            let mut sy_a = vec![0f32; m];
            let mut sx_a = vec![0f32; m];
            let mut ok_a = vec![0u8; m];
            let mut w_c = vec![0f32; gy_n * gx_n];
            let mut dy_c = vec![0f32; gy_n * gx_n];
            let mut dx_c = vec![0f32; gy_n * gx_n];
            let mut sup = vec![0u8; gy_n * gx_n];
            let mut supn = vec![0u8; gy_n * gx_n];
            let mut dmx = if derot.is_some() { vec![0f32; d_y * d_x] } else { Vec::new() };
            let mut dmy = if derot.is_some() { vec![0f32; d_y * d_x] } else { Vec::new() };
            let mut dmu = if derot.is_some() { vec![0f32; d_y * d_x] } else { Vec::new() };
            let mut wd = vec![0f32; d_y * d_x];
            let mut dyd = vec![0f32; d_y * d_x];
            let mut dxd = vec![0f32; d_y * d_x];
            let mut rtmp: Vec<f32> = Vec::new();
            let mut col_on = vec![false; gx_n];
            let mut row_on = vec![false; gy_n];
            let mut vf = vec![0f32; d_y * d_x];
            let mut warped = vec![0f32; d_y * d_x * c_ch];
            let mut sub_mx = vec![0f32; d_y * d_x];
            let mut sub_my = vec![0f32; d_y * d_x];
            let mut frame_f32: Vec<f32> = Vec::new();
            let mut repl: Vec<(usize, f32, f32)> = Vec::new();
            let mut vy: Vec<f32> = Vec::new();
            let mut vx: Vec<f32> = Vec::new();
            let trust_failed = cfg.alignment_points_smooth_radius > 0.0;
            let (fw_s, fh_s) = if s_scale != 1.0 {
                ((frame_src_w as f64 * s_scale).round() as usize, (frame_src_h as f64 * s_scale).round() as usize)
            } else {
                (frame_src_w, frame_src_h)
            };

            for &f in fs {
                // A frame no point stacks and the background does not take adds only zeros: it is
                // neither read nor warped (the sums inside the slice keep their order, so the result
                // is the same bit for bit).
                if apq.used_alignment_points.get(f).is_none_or(Vec::is_empty) && !(holes && top_for_bg.contains(&f)) {
                    continue;
                }
                let Some(frame_raw) = provider(f) else { continue };
                frame_f32.resize(frame_raw.len(), 0.0);
                if cfg.frames_normalization && f < frame_brightness.len() {
                    let sc = (median_brightness / (frame_brightness[f] + 1e-7)) as f32;
                    for (dst, &v) in frame_f32.iter_mut().zip(frame_raw.iter()) {
                        *dst = f32::from(v) * sc;
                    }
                } else {
                    for (dst, &v) in frame_f32.iter_mut().zip(frame_raw.iter()) {
                        *dst = f32::from(v);
                    }
                }
                let frame_scaled_buf: Vec<f32>;
                let frame_scaled: &[f32] = if s_scale != 1.0 {
                    frame_scaled_buf = astrot_cv::ocv::resize_linear_channels_f32(&frame_f32, frame_src_w, frame_src_h, c_ch, fw_s, fh_s);
                    &frame_scaled_buf
                } else {
                    &frame_f32
                };
                let (hd, wd_f) = (fh_s, fw_s);

                for u in &apq.used_alignment_points[f] {
                    w_a[u.ap] = u.weight;
                    if let Some(sh) = shifts {
                        let soff = (f * m + u.ap) * 2;
                        if soff + 1 < sh.shifts.len() {
                            sy_a[u.ap] = sh.shifts[soff] as f32;
                            sx_a[u.ap] = sh.shifts[soff + 1] as f32;
                            ok_a[u.ap] = if trust_failed { 1 } else { sh.success[f * m + u.ap] };
                        }
                    } else {
                        sy_a[u.ap] = 0.0;
                        sx_a[u.ap] = 0.0;
                        ok_a[u.ap] = 1;
                    }
                }

                // Robust clamp: snap deviating APs onto neighbour median.
                repl.clear();
                for u in &apq.used_alignment_points[f] {
                    let a = u.ap;
                    if ok_a[a] == 0 {
                        continue;
                    }
                    vy.clear();
                    vx.clear();
                    for &b in &ap_nbrs[a] {
                        if w_a[b] <= 0.0 || ok_a[b] == 0 {
                            continue;
                        }
                        vy.push(sy_a[b]);
                        vx.push(sx_a[b]);
                    }
                    if vy.len() < 3 {
                        continue;
                    }
                    let hl = vy.len() / 2;
                    vy.select_nth_unstable_by(hl, |a, b| crate::parx::cmp_nan_last(a, b));
                    let hc = vx.len() / 2;
                    vx.select_nth_unstable_by(hc, |a, b| crate::parx::cmp_nan_last(a, b));
                    let my = vy[vy.len() / 2];
                    let mx = vx[vx.len() / 2];
                    if (sy_a[a] - my).abs() > clamp_thr || (sx_a[a] - mx).abs() > clamp_thr {
                        repl.push((a, my, mx));
                    }
                }
                for &(a, my, mx) in &repl {
                    sy_a[a] = my;
                    sx_a[a] = mx;
                }

                // Coarse node fields.
                for gy in 0..gy_n {
                    for gx in 0..gx_n {
                        let (mut wsum_n, mut den, mut ny, mut nx) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
                        for e in &node_aps[gy * gx_n + gx] {
                            let lw = f64::from(e.lambda) * f64::from(w_a[e.ap]);
                            if lw <= 0.0 {
                                continue;
                            }
                            wsum_n += lw;
                            if ok_a[e.ap] == 0 {
                                continue;
                            }
                            den += lw;
                            ny += lw * f64::from(sy_a[e.ap]);
                            nx += lw * f64::from(sx_a[e.ap]);
                        }
                        w_c[gy * gx_n + gx] = wsum_n as f32;
                        dy_c[gy * gx_n + gx] = if den > 1e-12 { (ny / den) as f32 } else { 0.0 };
                        dx_c[gy * gx_n + gx] = if den > 1e-12 { (nx / den) as f32 } else { 0.0 };
                        sup[gy * gx_n + gx] = u8::from(den > 1e-12);
                    }
                }

                // Jacobi growth of the displacement field into zero-support nodes.
                {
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
                }

                // Reset scratch.
                for u in &apq.used_alignment_points[f] {
                    w_a[u.ap] = 0.0;
                    sy_a[u.ap] = 0.0;
                    sx_a[u.ap] = 0.0;
                    ok_a[u.ap] = 0;
                }

                // Derotation provider.
                let have_derot = derot.is_some_and(|p| p(f, d_y, d_x, &mut dmx, &mut dmy, &mut dmu));

                // Only the rectangle where this frame weighs (or feeds the background) is computed,
                // warped and added: the canvas samples whose interpolation stencil holds a node of
                // non-zero weight (the whole canvas for a background frame). Outside it the sums
                // received zeros, so the stack is the same bit for bit.
                let in_bg = holes && top_for_bg.contains(&f);
                col_on.fill(false);
                row_on.fill(false);
                let mut any_w = false;
                for (i, &v) in w_c.iter().enumerate() {
                    if v != 0.0 {
                        col_on[i % gx_n] = true;
                        row_on[i / gx_n] = true;
                        any_w = true;
                    }
                }
                if !any_w && !in_bg {
                    continue;
                }
                let reach = |t: &astrot_cv::ocv::ResizeTaps, on: &[bool], n: usize| -> (usize, usize) {
                    let hit = |x: usize| t.idx[x][..t.k].iter().any(|&s| on[s]);
                    let lo = (0..n).find(|&x| hit(x)).unwrap_or(n);
                    let hi = (0..n).rev().find(|&x| hit(x)).map_or(0, |x| x + 1);
                    (lo, hi)
                };
                let ((bx0, bx1), (by0, by1)) =
                    if in_bg || have_derot { ((0, d_x), (0, d_y)) } else { (reach(&xt_l, &col_on, d_x), reach(&yt_l, &row_on, d_y)) };
                if bx1 <= bx0 || by1 <= by0 {
                    continue;
                }
                let (bw, bh) = (bx1 - bx0, by1 - by0);
                let rpx = bw * bh;

                // Dense weight + displacement fields on the rectangle.
                astrot_cv::ocv::resize_rect_f32(&w_c, gx_n, gy_n, &xt_l, &yt_l, bx0, bx1, by0, by1, &mut rtmp, &mut wd[..rpx]);
                astrot_cv::ocv::resize_rect_f32(&dy_c, gx_n, gy_n, &xt_c, &yt_c, bx0, bx1, by0, by1, &mut rtmp, &mut dyd[..rpx]);
                astrot_cv::ocv::resize_rect_f32(&dx_c, gx_n, gy_n, &xt_c, &yt_c, bx0, bx1, by0, by1, &mut rtmp, &mut dxd[..rpx]);

                let oy = (offsets[f].dy * s_scale) as f32;
                let ox = (offsets[f].dx * s_scale) as f32;
                let s32 = s_scale as f32;
                let h_max = (hd - 1) as f32;
                let w_max = (wd_f - 1) as f32;
                for y in 0..bh {
                    for x in 0..bw {
                        let q = y * bw + x;
                        let i = (by0 + y) * d_x + bx0 + x;
                        let by = if have_derot { dmy[i] } else { row_idx[i] };
                        let bx = if have_derot { dmx[i] } else { col_idx[i] };
                        let my = by + oy - dyd[q] * s32;
                        let mx = bx + ox - dxd[q] * s32;
                        sub_my[q] = my;
                        sub_mx[q] = mx;
                        let inside = if my >= 0.0 && my <= h_max && mx >= 0.0 && mx <= w_max { 1.0f32 } else { 0.0f32 };
                        vf[q] = inside;
                        wd[q] *= inside;
                    }
                }

                if have_derot {
                    for q in 0..rpx {
                        let i = (by0 + q / bw) * d_x + bx0 + q % bw;
                        let wmu = dmu[i].max(DEROT_MU_FLOOR);
                        let onf = if dmu[i] > 0.0 { 1.0 } else { 0.0 };
                        wd[q] *= wmu * onf;
                    }
                }
                let (mx_used, my_used): (&[f32], &[f32]) = (&sub_mx[..rpx], &sub_my[..rpx]);
                if cfg.stack_warp_interp == 0 && cfg.alignment_points_method == 1 {
                    // the fast profile: the same Lanczos4 samples summed on vector lanes
                    astrot_cv::warp::remap_lanczos4_lanes_f32(
                        frame_scaled,
                        fw_s,
                        fh_s,
                        c_ch,
                        &mut warped[..bw * bh * c_ch],
                        bw,
                        bh,
                        mx_used,
                        my_used,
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
                        mx_used,
                        my_used,
                    );
                } else {
                    astrot_cv::warp::remap(
                        frame_scaled,
                        fw_s,
                        fh_s,
                        c_ch,
                        &mut warped[..bw * bh * c_ch],
                        bw,
                        bh,
                        mx_used,
                        my_used,
                        match cfg.stack_warp_interp {
                            1 => astrot_cv::warp::Interpolation::Cubic,
                            2 => astrot_cv::warp::Interpolation::Linear,
                            _ => astrot_cv::warp::Interpolation::Lanczos4,
                        },
                        astrot_cv::warp::Border::Replicate,
                    );
                }
                for y in 0..bh {
                    for x in 0..bw {
                        let i = (by0 + y) * d_x + bx0 + x;
                        let q = y * bw + x;
                        let w = wd[q];
                        for ch in 0..c_ch {
                            lacc[i * c_ch + ch] += warped[q * c_ch + ch] * w;
                        }
                        if in_bg {
                            let vfq = vf[q];
                            for ch in 0..c_ch {
                                lbg[i * c_ch + ch] += warped[q * c_ch + ch] * vfq;
                            }
                            lbgw[i] += vfq;
                        }
                        lwsum[i] += w;
                    }
                }
            }
            (lacc, lbg, lwsum, lbgw)
        })
    };

    // Split frames across Rayon workers in contiguous slices so nested `parx` calls stay in one pool.
    let mut acc = vec![0f32; d_y * d_x * c_ch];
    let mut bgc = vec![0f32; d_y * d_x * c_ch];
    let mut wsum = vec![0f32; d_y * d_x];
    let mut bgw = vec![0f32; d_y * d_x];
    if nt <= 1 || work.len() < 4 {
        let (a, b, w, bw) = worker(&work);
        acc = a;
        bgc = b;
        wsum = w;
        bgw = bw;
    } else {
        let chunk = work.len().div_ceil(nt).max(1);
        let parts: Vec<WorkerSums> = work.par_chunks(chunk).map(worker).collect();
        crate::parx::simd(|| {
            for (a, b, w, bw) in parts {
                for (d, &s) in acc.iter_mut().zip(a.iter()) {
                    *d += s;
                }
                for (d, &s) in bgc.iter_mut().zip(b.iter()) {
                    *d += s;
                }
                for (d, &s) in wsum.iter_mut().zip(w.iter()) {
                    *d += s;
                }
                for (d, &s) in bgw.iter_mut().zip(bw.iter()) {
                    *d += s;
                }
            }
        });
    }

    // Compose acc / wsum, then the PSS soft background blend.
    crate::parx::each_mut(&mut wsum[..], |w| {
        if *w < 1e-30 {
            *w = 1e-30;
        }
    });
    let mut mean_ch = vec![0f32; d_y * d_x * c_ch];
    crate::parx::chunks_mut_enum(&mut mean_ch[..], c_ch, |i, px_out| {
        let dn = wsum[i];
        let base = i * c_ch;
        for ch in 0..c_ch {
            px_out[ch] = acc[base + ch] / dn;
        }
    });

    if holes && apq.stack_size > 0 {
        let blend_denom = cfg.stack_frames_background_blend_threshold * apq.stack_size as f64;
        // smoothstep: fg = 3fg² − 2fg³.
        let mut fg: Vec<f32> = crate::parx::map_collect(&wsum[..], |&w| {
            let t = (f64::from(w) * 0.5 / blend_denom).clamp(0.0, 1.0) as f32;
            3.0 * t * t - 2.0 * t * t * t
        });
        let lo = dc_signal_floor(cfg);
        if lo > 0.0 {
            let gray = dc_gray_planes(&mean_ch, d_x, d_y, c_ch);
            let s = dc_signal_ramp_f32(&gray, lo);
            crate::parx::each_mut_enum(&mut fg[..], |i, f| {
                let cov = (f64::from(wsum[i]) * 10.0 / blend_denom).clamp(0.0, 1.0) as f32;
                let sv = s[i].min(cov);
                if sv > *f {
                    *f = sv;
                }
            });
        }
        // bg per-pixel normalisation then lerp mean_ch over bg.
        crate::parx::each_mut(&mut bgw[..], |w| {
            if *w < 1e-30 {
                *w = 1e-30;
            }
        });
        crate::parx::chunks_mut_enum(&mut mean_ch[..], c_ch, |i, px_out| {
            let bw = bgw[i];
            let fgi = fg[i];
            let base = i * c_ch;
            for ch in 0..c_ch {
                let bgm = bgc[base + ch] / bw;
                let diff = px_out[ch] - bgm;
                px_out[ch] = bgm + diff * fgi;
            }
        });
    }

    out.image = stack_float_to_uint16(&mean_ch, c_ch, cfg.bitdepth);
    out.width = d_x;
    out.height = d_y;
    out.num_layers = c_ch;
    out
}
