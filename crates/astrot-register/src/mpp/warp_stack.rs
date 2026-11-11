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

    let worker = |fs: &[usize]| -> WorkerSums {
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
        let trust_failed = cfg.alignment_points_smooth_radius > 0.0;

        for &f in fs {
            let Some(frame_raw) = provider(f) else { continue };
            let frame_f32: Vec<f32> = if cfg.frames_normalization && f < frame_brightness.len() {
                let sc = (median_brightness / (frame_brightness[f] + 1e-7)) as f32;

                crate::parx::map_collect(&frame_raw[..], |&v| f32::from(v) * sc)
            } else {
                crate::parx::map_collect(&frame_raw[..], |&v| f32::from(v))
            };
            let (fw_s, fh_s) = if s_scale != 1.0 {
                ((frame_src_w as f64 * s_scale).round() as usize, (frame_src_h as f64 * s_scale).round() as usize)
            } else {
                (frame_src_w, frame_src_h)
            };
            let frame_scaled = if s_scale != 1.0 {
                astrot_cv::ocv::resize_linear_channels_f32(&frame_f32, frame_src_w, frame_src_h, c_ch, fw_s, fh_s)
            } else {
                frame_f32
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
            let mut repl: Vec<(usize, f32, f32)> = Vec::new();
            let mut vy = Vec::new();
            let mut vx = Vec::new();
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
            for (a, my, mx) in repl {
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

            // Dense weight + displacement fields.
            let mut wd = astrot_cv::ocv::resize_linear_f32(&w_c, gx_n, gy_n, d_x, d_y);
            let dyd = astrot_cv::ocv::resize_cubic_f32(&dy_c, gx_n, gy_n, d_x, d_y);
            let dxd = astrot_cv::ocv::resize_cubic_f32(&dx_c, gx_n, gy_n, d_x, d_y);

            // Derotation provider.
            let mut dmx = vec![0f32; d_y * d_x];
            let mut dmy = vec![0f32; d_y * d_x];
            let mut dmu = vec![0f32; d_y * d_x];
            let have_derot = derot.is_some_and(|p| p(f, d_y, d_x, &mut dmx, &mut dmy, &mut dmu));

            let oy = (offsets[f].dy * s_scale) as f32;
            let ox = (offsets[f].dx * s_scale) as f32;
            let s32 = s_scale as f32;
            let mut mapy = vec![0f32; d_y * d_x];
            let mut mapx = vec![0f32; d_y * d_x];
            crate::parx::each_mut_enum2(&mut mapy[..d_y * d_x], &mut mapx[..d_y * d_x], |i, mapy_at, mapx_at| {
                let by = if have_derot { dmy[i] } else { row_idx[i] };
                let bx = if have_derot { dmx[i] } else { col_idx[i] };
                (*mapy_at) = by + oy - dyd[i] * s32;
                (*mapx_at) = bx + ox - dxd[i] * s32;
            });

            // Zero the weight where the sample leaves the source frame.
            let mut vf = vec![0f32; d_y * d_x];
            crate::parx::each_mut_enum(&mut vf[..d_y * d_x], |i, vf_at| {
                if mapy[i] >= 0.0 && mapy[i] <= (hd - 1) as f32 && mapx[i] >= 0.0 && mapx[i] <= (wd_f - 1) as f32 {
                    (*vf_at) = 1.0;
                }
            });
            for i in 0..wd.len() {
                wd[i] *= vf[i];
            }

            if have_derot {
                for i in 0..wd.len() {
                    let wmu = dmu[i].max(DEROT_MU_FLOOR);
                    let onf = if dmu[i] > 0.0 { 1.0 } else { 0.0 };
                    wd[i] *= wmu * onf;
                }
            }

            // Warp the frame once.
            let mut warped = vec![0f32; d_y * d_x * c_ch];
            astrot_cv::warp::remap(
                &frame_scaled,
                fw_s,
                fh_s,
                c_ch,
                &mut warped,
                d_x,
                d_y,
                &mapx,
                &mapy,
                astrot_cv::warp::Interpolation::Lanczos4,
                astrot_cv::warp::Border::Replicate,
            );

            let in_bg = holes && top_for_bg.contains(&f);
            for i in 0..d_y * d_x {
                let w = wd[i];
                for ch in 0..c_ch {
                    lacc[i * c_ch + ch] += warped[i * c_ch + ch] * w;
                }
                if in_bg {
                    for ch in 0..c_ch {
                        lbg[i * c_ch + ch] += warped[i * c_ch + ch] * vf[i];
                    }
                }
            }
            if in_bg {
                for i in 0..lbgw.len() {
                    lbgw[i] += vf[i];
                }
            }
            for i in 0..lwsum.len() {
                lwsum[i] += wd[i];
            }
        }
        (lacc, lbg, lwsum, lbgw)
    };

    // Split frames across threads in contiguous slices (serde-order stable).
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
        let chunk = work.len().div_ceil(nt);
        let slices: Vec<&[usize]> = work.chunks(chunk).collect();
        let mut parts: Vec<WorkerSums> = Vec::with_capacity(slices.len());
        let mut worker_panicked = false;
        std::thread::scope(|scope| {
            let handles: Vec<_> = crate::parx::map_collect(&slices[..], |sl| scope.spawn(|| worker(sl)));
            for h in handles {
                match h.join() {
                    Ok(part) => parts.push(part),
                    Err(_) => worker_panicked = true,
                }
            }
        });
        if worker_panicked {
            // A worker aborted, so the accumulation is partial: no stack goes back to the
            // caller, which reports the empty image as an interrupted run.
            return out;
        }
        for (a, b, w, bw) in parts {
            for i in 0..acc.len() {
                acc[i] += a[i];
            }
            for i in 0..bgc.len() {
                bgc[i] += b[i];
            }
            for i in 0..wsum.len() {
                wsum[i] += w[i];
            }
            for i in 0..bgw.len() {
                bgw[i] += bw[i];
            }
        }
    }

    // Compose acc / wsum, then the PSS soft background blend.
    for i in 0..wsum.len() {
        if wsum[i] < 1e-30 {
            wsum[i] = 1e-30;
        }
    }
    let mut mean_ch = vec![0f32; d_y * d_x * c_ch];
    for i in 0..d_y * d_x {
        let dn = wsum[i];
        for ch in 0..c_ch {
            mean_ch[i * c_ch + ch] = acc[i * c_ch + ch] / dn;
        }
    }

    if holes && apq.stack_size > 0 {
        let blend_denom = cfg.stack_frames_background_blend_threshold * apq.stack_size as f64;
        let mut fg: Vec<f32> = crate::parx::map_collect(&wsum[..], |&w| (f64::from(w) * 0.5 / blend_denom).clamp(0.0, 1.0) as f32);
        // smoothstep: fg = 3fg² − 2fg³.
        crate::parx::each_mut(&mut (fg)[..], |v| {
            let t = *v;
            *v = 3.0 * t * t - 2.0 * t * t * t;
        });
        let lo = dc_signal_floor(cfg);
        if lo > 0.0 {
            let cov: Vec<f32> = crate::parx::map_collect(&wsum[..], |&w| (f64::from(w) * 10.0 / blend_denom).clamp(0.0, 1.0) as f32);
            let gray = dc_gray_planes(&mean_ch, d_x, d_y, c_ch);
            let s = dc_signal_ramp_f32(&gray, lo);
            for i in 0..fg.len() {
                let sv = s[i].min(cov[i]);
                if sv > fg[i] {
                    fg[i] = sv;
                }
            }
        }
        // bg per-pixel normalisation then lerp mean_ch over bg.
        for i in 0..bgw.len() {
            if bgw[i] < 1e-30 {
                bgw[i] = 1e-30;
            }
        }
        for i in 0..d_y * d_x {
            for ch in 0..c_ch {
                let bgm = bgc[i * c_ch + ch] / bgw[i];
                let diff = mean_ch[i * c_ch + ch] - bgm;
                mean_ch[i * c_ch + ch] = bgm + diff * fg[i];
            }
        }
    }

    out.image = stack_float_to_uint16(&mean_ch, c_ch, cfg.bitdepth);
    out.width = d_x;
    out.height = d_y;
    out.num_layers = c_ch;
    out
}
