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

/// Per-AP reference boxes (`APRefBoxes`): full box and the stride-2 version.
#[derive(Debug, Clone, Default)]
pub struct ApRefBoxes {
    pub second_phase: Vec<f32>,
    pub sp_w: usize,
    pub sp_h: usize,
    pub first_phase: Vec<f32>,
    pub fp_w: usize,
    pub fp_h: usize,
}

/// `shift_prepare_ref_boxes`: slice the blurred mean frame per AP.
pub fn shift_prepare_ref_boxes(mean_frame_f32: &[f32], width: usize, aps: &MppAps) -> Vec<ApRefBoxes> {
    aps.records
        .iter()
        .map(|ap| {
            let (y_lo, y_hi) = (ap.box_y_low as usize, ap.box_y_high as usize);
            let (x_lo, x_hi) = (ap.box_x_low as usize, ap.box_x_high as usize);
            let (w, h) = (x_hi - x_lo, y_hi - y_lo);
            let mut second = vec![0f32; w * h];
            crate::parx::simd(|| {
                for y in 0..h {
                    let off = (y_lo + y) * width + x_lo;
                    second[y * w..y * w + w].copy_from_slice(&mean_frame_f32[off..off + w]);
                }
            });
            let nw = w.div_ceil(2);
            let nh = h.div_ceil(2);
            let mut first = vec![0f32; nw * nh];
            crate::parx::chunks_mut_enum(&mut (first)[..], nw, |y, row_out| {
                if y >= nh {
                    return;
                }
                for x in 0..nw {
                    row_out[x] = second[(y * 2) * w + x * 2];
                }
            });
            ApRefBoxes { second_phase: second, sp_w: w, sp_h: h, first_phase: first, fp_w: nw, fp_h: nh }
        })
        .collect()
}

/// `shift_frame_offsets`: per-frame (dy, dx) folding the intersection origin
/// against the Phase-2 global shift.
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameOffset {
    pub dy: f64,
    pub dx: f64,
}

pub fn shift_frame_offsets(global_shifts: &[(f64, f64)], intersection: [i32; 4]) -> Vec<FrameOffset> {
    crate::parx::map_collect(global_shifts, |s| FrameOffset { dy: f64::from(intersection[0]) - s.0, dx: f64::from(intersection[2]) - s.1 })
}

/// `mpp_shifts_t`: per-AP per-frame shifts plus success flags.
#[derive(Debug, Clone, Default)]
pub struct MppShifts {
    pub num_frames: usize,
    pub num_aps: usize,
    /// (dy, dx) pairs, row-major frame × AP.
    pub shifts: Vec<f64>,
    /// 0 or 1 per (frame, AP).
    pub success: Vec<u8>,
    /// Count of failed (frame, AP) searches; -1 as cancellation sentinel.
    pub failure_counter: i32,
}

impl MppShifts {
    pub fn new(n: usize, m: usize) -> Self {
        Self { num_frames: n, num_aps: m, shifts: vec![0.0; n * m * 2], success: vec![0; n * m], failure_counter: 0 }
    }
}

/// `shift_compute_all`: measure each AP against each frame with the shared
/// MultilevelCorrelation kernel.
#[allow(clippy::too_many_arguments)] // the parameters are the call contract of the kernel
pub fn shift_compute_all<G: Sync + Fn(usize) -> Option<Vec<u16>>>(
    frame_provider: &G,
    n: usize,
    frame_w: usize,
    frame_h: usize,
    aps: &MppAps,
    ref_boxes: &[ApRefBoxes],
    offsets: &[FrameOffset],
    cfg: &MppConfig,
) -> Option<MppShifts> {
    let m = aps.records.len();
    if n == 0 || m == 0 || ref_boxes.len() != m || offsets.len() != n {
        return None;
    }
    let mut out = MppShifts::new(n, m);
    let gw = cfg.frames_gauss_width;
    let sw = cfg.alignment_points_search_width;
    let subpix = cfg.alignment_points_local_search_subpixel;

    let frames: Vec<Vec<u16>> = crate::parx::collect_range(n, |f| frame_provider(f).unwrap_or_else(|| vec![0u16; frame_w * frame_h]));

    use rayon::prelude::*;
    out.shifts.par_chunks_mut(m * 2).zip(out.success.par_chunks_mut(m)).enumerate().for_each(|(f, (s_row, ok_row))| {
        crate::parx::simd(|| {
            let dy_full = offsets[f].dy;
            let dx_full = offsets[f].dx;
            let dy = dy_full.round() as i32;
            let dx = dx_full.round() as i32;
            let sub_y = dy_full - f64::from(dy);
            let sub_x = dx_full - f64::from(dx);
            for (a, ap) in aps.records.iter().enumerate() {
                let rb = &ref_boxes[a];
                let r = super::align::multilevel_correlation(
                    &rb.second_phase,
                    rb.sp_w,
                    rb.sp_h,
                    &rb.first_phase,
                    rb.fp_w,
                    rb.fp_h,
                    &frames[f],
                    frame_w,
                    frame_h,
                    ap.box_y_low + dy,
                    ap.box_y_high + dy,
                    ap.box_x_low + dx,
                    ap.box_x_high + dx,
                    gw,
                    sw,
                    subpix,
                    None,
                    false,
                );
                s_row[a * 2] = r.dy + sub_y;
                s_row[a * 2 + 1] = r.dx + sub_x;
                ok_row[a] = u8::from(r.success);
            }
        });
    });
    out.failure_counter = out.success.iter().filter(|&&v| v == 0).count() as i32;
    Some(out)
}

#[allow(clippy::needless_range_loop)] // the loop walks a numeric kernel by index
fn solve_sym3(a: &[f64; 6], rhs: &[f64; 3]) -> Option<[f64; 3]> {
    let mut m = [[a[0], a[1], a[2], rhs[0]], [a[1], a[3], a[4], rhs[1]], [a[2], a[4], a[5], rhs[2]]];
    for col in 0..3 {
        let mut piv = col;
        for r in col + 1..3 {
            if m[r][col].abs() > m[piv][col].abs() {
                piv = r;
            }
        }
        if m[piv][col].abs() < 1e-9 {
            return None;
        }
        if piv != col {
            for k in col..4 {
                let t = m[piv][k];
                m[piv][k] = m[col][k];
                m[col][k] = t;
            }
        }
        for r in col + 1..3 {
            let t = m[r][col] / m[col][col];
            for k in col..4 {
                m[r][k] -= t * m[col][k];
            }
        }
    }
    let mut p = [0.0f64; 3];
    for r in (0..3).rev() {
        let mut s = m[r][3];
        for k in r + 1..3 {
            s -= m[r][k] * p[k];
        }
        p[r] = s / m[r][r];
    }
    Some(p)
}

/// The failed points of every frame take the median shift (per axis) of the points within two
/// grid steps that succeeded on that frame, when there are at least three: the field of the
/// atmosphere is correlated on that scale, so the median of the neighbours is close to the true
/// shift. The measured shifts are not touched; the neighbours are read before any fill.
pub fn shift_field_fill_failed(shifts: &mut MppShifts, aps: &MppAps, cfg: &MppConfig, included: Option<&[u8]>) {
    let m = shifts.num_aps;
    if m != aps.records.len() || shifts.num_frames == 0 || m < 4 {
        return;
    }
    let r = 2.0 * f64::from(cfg.step_size()) + 0.5;
    let nbrs: Vec<Vec<usize>> = (0..m)
        .map(|a| {
            (0..m)
                .filter(|&b| {
                    b != a && {
                        let dy = f64::from(aps.records[b].y - aps.records[a].y);
                        let dx = f64::from(aps.records[b].x - aps.records[a].x);
                        dy.hypot(dx) <= r
                    }
                })
                .collect()
        })
        .collect();
    use rayon::prelude::*;
    type Fills = Vec<(usize, f64, f64)>;
    let rows: Vec<(usize, Fills)> = (0..shifts.num_frames)
        .into_par_iter()
        .filter(|&f| included.is_none_or(|inc| inc.len() != shifts.num_frames || inc[f] != 0))
        .map(|f| {
            let ok = &shifts.success[f * m..(f + 1) * m];
            let s = &shifts.shifts[f * m * 2..(f + 1) * m * 2];
            let mut fills = Vec::new();
            let (mut vy, mut vx) = (Vec::new(), Vec::new());
            for a in 0..m {
                if ok[a] != 0 {
                    continue;
                }
                vy.clear();
                vx.clear();
                for &b in &nbrs[a] {
                    if ok[b] != 0 {
                        vy.push(s[b * 2]);
                        vx.push(s[b * 2 + 1]);
                    }
                }
                if vy.len() >= 3 {
                    fills.push((a, median_of(&mut vy), median_of(&mut vx)));
                }
            }
            (f, fills)
        })
        .collect();
    for (f, fills) in rows {
        for (a, dy, dx) in fills {
            shifts.shifts[(f * m + a) * 2] = dy;
            shifts.shifts[(f * m + a) * 2 + 1] = dx;
            shifts.success[f * m + a] = 1;
        }
    }
}

fn median_of(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { 0.5 * (v[n / 2 - 1] + v[n / 2]) }
}

/// `shift_field_smooth`: tricube-weighted local plane fit with Tukey
/// bisquare reweighting, applied per frame with commit-after semantics.
pub fn shift_field_smooth(shifts: &mut MppShifts, aps: &MppAps, cfg: &MppConfig, included: Option<&[u8]>) {
    if shifts.num_aps != aps.records.len() || shifts.num_frames == 0 {
        return;
    }
    if cfg.alignment_points_smooth_radius <= 0.0 {
        return;
    }
    let m = shifts.num_aps;
    const MIN_OK: usize = 5;
    if m < MIN_OK {
        return;
    }
    let r = cfg.alignment_points_smooth_radius * f64::from(cfg.step_size());
    if r <= 0.0 {
        return;
    }

    struct Nbr {
        b: usize,
        w_dist: f64,
        dy: f64,
        dx: f64,
    }
    let nbrs: Vec<Vec<Nbr>> = (0..m)
        .map(|a| {
            let mut v = Vec::new();
            for b in 0..m {
                let dy = f64::from(aps.records[b].y - aps.records[a].y);
                let dx = f64::from(aps.records[b].x - aps.records[a].x);
                let d = dy.hypot(dx);
                if d > r {
                    continue;
                }
                let t = d / r;
                let u = 1.0 - t * t * t;
                v.push(Nbr { b, w_dist: u * u * u, dy: dy / r, dx: dx / r });
            }
            v
        })
        .collect();

    // Every frame is smoothed on its own (its row is read whole before anything is written), so
    // the frames run on every core and the result is the one of the sequential loop.
    use rayon::prelude::*;
    let shifts_ro = &*shifts;
    type Smoothed = (usize, Vec<f64>, Vec<bool>);
    let rows: Vec<Option<Smoothed>> = (0..shifts_ro.num_frames)
        .into_par_iter()
        .map(|f| {
            crate::parx::simd(|| {
                let shifts = shifts_ro;
                if let Some(inc) = included {
                    if inc.len() == shifts.num_frames && inc[f] == 0 {
                        return None;
                    }
                }
                let s_row: Vec<f64> = shifts.shifts[f * m * 2..f * m * 2 + m * 2].to_vec();
                let ok_row: Vec<u8> = shifts.success[f * m..f * m + m].to_vec();

                let mut out = vec![0.0f64; m * 2];
                let mut have = vec![false; m];
                let mut w = Vec::new();
                let mut absr = Vec::new();

                for a in 0..m {
                    let nb = &nbrs[a];
                    let n_ok = nb.iter().filter(|v| ok_row[v.b] != 0).count();
                    if n_ok < MIN_OK {
                        continue;
                    }
                    for c in 0..2 {
                        w.clear();
                        w.resize(nb.len(), 0.0);
                        for (i, v) in nb.iter().enumerate() {
                            if ok_row[v.b] != 0 {
                                w[i] = v.w_dist;
                            }
                        }
                        let mut p = [0.0f64; 3];
                        for iter in 0..3 {
                            let mut a_mat = [0.0f64; 6];
                            let mut rhs = [0.0f64; 3];
                            let mut wsum = 0.0f64;
                            let mut wval = 0.0f64;
                            for (i, v) in nb.iter().enumerate() {
                                let wi = w[i];
                                if wi <= 0.0 {
                                    continue;
                                }
                                let val = s_row[v.b * 2 + c];
                                let (b1, b2) = (v.dy, v.dx);
                                a_mat[0] += wi;
                                a_mat[1] += wi * b1;
                                a_mat[2] += wi * b2;
                                a_mat[3] += wi * b1 * b1;
                                a_mat[4] += wi * b1 * b2;
                                a_mat[5] += wi * b2 * b2;
                                rhs[0] += wi * val;
                                rhs[1] += wi * b1 * val;
                                rhs[2] += wi * b2 * val;
                                wsum += wi;
                                wval += wi * val;
                            }
                            if wsum <= 0.0 {
                                p = [s_row[a * 2 + c], 0.0, 0.0];
                                break;
                            }
                            p = match solve_sym3(&a_mat, &rhs) {
                                Some(sol) => sol,
                                None => [wval / wsum, 0.0, 0.0],
                            };
                            if iter == 2 {
                                break;
                            }
                            absr.clear();
                            for (i, v) in nb.iter().enumerate() {
                                if ok_row[v.b] == 0 {
                                    continue;
                                }
                                let val = s_row[v.b * 2 + c];
                                let residual = (val - (p[0] + p[1] * v.dy + p[2] * v.dx)).abs();
                                let _ = i;
                                absr.push(residual);
                            }
                            if absr.is_empty() {
                                break;
                            }
                            let h = absr.len() / 2;
                            absr.select_nth_unstable_by(h, |a, b| crate::parx::cmp_nan_last(a, b));
                            let s = 1.4826 * absr[h];
                            if s < 1e-3 {
                                break;
                            }
                            let cs = 4.685 * s;
                            for (i, v) in nb.iter().enumerate() {
                                if ok_row[v.b] == 0 {
                                    w[i] = 0.0;
                                    continue;
                                }
                                let val = s_row[v.b * 2 + c];
                                let rr = (val - (p[0] + p[1] * v.dy + p[2] * v.dx)) / cs;
                                w[i] = if rr.abs() < 1.0 { v.w_dist * (1.0 - rr * rr).powi(2) } else { 0.0 };
                            }
                        }
                        out[a * 2 + c] = p[0];
                    }
                    have[a] = true;
                }
                Some((f, out, have))
            })
        })
        .collect();
    for (f, out, have) in rows.into_iter().flatten() {
        for a in 0..m {
            if !have[a] {
                continue;
            }
            shifts.shifts[f * m * 2 + a * 2] = out[a * 2];
            shifts.shifts[f * m * 2 + a * 2 + 1] = out[a * 2 + 1];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solve_sym3_identity() {
        let a = [1.0, 0.0, 0.0, 1.0, 0.0, 1.0];
        let rhs = [3.0, 4.0, 5.0];
        let p = solve_sym3(&a, &rhs).unwrap();
        assert_eq!(p, [3.0, 4.0, 5.0]);
    }
}
