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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use rayon::prelude::*;

use super::ap::MppAps;
use super::config::MppConfig;
use super::rank::{RankLaplacian, rank_blurred_laplacian};
use super::shift::{FrameOffset, MppShifts};

/// `stack_selection_weight(rank, stack_size, taper)`.
pub fn stack_selection_weight(rank: i32, stack_size: i32, taper: i32) -> f32 {
    if rank < 0 {
        return 0.0;
    }
    if taper <= 0 {
        return if rank < stack_size { 1.0 } else { 0.0 };
    }
    let plateau = stack_size - taper;
    if rank < plateau {
        return 1.0;
    }
    if rank >= stack_size + taper {
        return 0.0;
    }
    let t = (rank as f64 + 0.5 - plateau as f64) / (2.0 * taper as f64);
    (0.5 * (1.0 + (std::f64::consts::PI * t).cos())) as f32
}

/// `stack_compute_selection_taper`.
pub fn stack_compute_selection_taper(qualities: &[Vec<f64>], aps: &MppAps, num_frames: usize, stack_size: i32, cfg: &MppConfig) -> i32 {
    if cfg.alignment_points_frame_number > 0 {
        return 0;
    }
    let n = stack_size;
    let room = num_frames as i32 - n;
    let hard_cap = (n / 2).min(n - 1).min(room);
    if hard_cap <= 0 || aps.records.len() < 2 {
        return 0;
    }
    let step = cfg.step_size();
    let thr = (step * 3) / 2;
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (a, ra) in aps.records.iter().enumerate() {
        for (b, rb) in aps.records.iter().enumerate().skip(a + 1) {
            if (ra.y - rb.y).abs() <= thr && (ra.x - rb.x).abs() <= thr {
                pairs.push((a, b));
            }
        }
    }
    const MAX_PAIRS: usize = 200;
    let stride = if pairs.len() > MAX_PAIRS { pairs.len() / MAX_PAIRS + 1 } else { 1 };

    let nf = num_frames;
    let mut rank_of: Vec<Option<Vec<i32>>> = crate::parx::collect_range(aps.records.len(), |_| None);
    let ranks = |a: usize, rank_of: &mut Vec<Option<Vec<i32>>>| -> Vec<i32> {
        match &rank_of[a] {
            Some(r) => r.clone(),
            None => {
                let q = &qualities[a];
                let mut order: Vec<usize> = (0..nf).collect();
                crate::parx::sort_stable(&mut order[..], |&x, &y| crate::parx::cmp_nan_last(q[y], q[x]).then(x.cmp(&y)));
                let mut ro = vec![0i32; nf];
                for (r, &o) in order.iter().enumerate() {
                    ro[o] = r as i32;
                }
                rank_of[a] = Some(ro.clone());
                ro
            }
        }
    };

    let k = 3.max(n / 10);
    let mut jitter: Vec<i32> = Vec::new();
    let mut pi = 0usize;
    while pi < pairs.len() {
        let (a, b) = pairs[pi];
        let rka = ranks(a, &mut rank_of);
        let rkb = ranks(b, &mut rank_of);
        for f in 0..nf {
            let r = rka[f];
            if r < n - k || r >= n + k {
                continue;
            }
            jitter.push((rkb[f] - r).abs());
        }
        pi += stride;
    }

    let t = if jitter.is_empty() {
        2.max(n / 10)
    } else {
        let half = jitter.len() / 2;
        jitter.select_nth_unstable(half);
        let median = jitter[half];
        (2 * median).max(2.max(n / 10))
    };
    t.min(hard_cap)
}

/// `stack_one_dim_weight`: separable Hann-based window for one axis.
pub fn stack_one_dim_weight(patch_low: i32, patch_high: i32, box_center: i32, extend_low: bool, extend_high: bool) -> Vec<f32> {
    let patch_size = patch_high - patch_low;
    let center_offset = box_center - patch_low;
    let mut w = vec![0.0f32; patch_size.max(0) as usize];
    let hann = |t: f64| {
        let s = (std::f64::consts::FRAC_PI_2 * t).sin();
        (s * s) as f32
    };
    if extend_low {
        for v in w.iter_mut().take(center_offset.max(0) as usize) {
            *v = 1.0;
        }
    } else {
        let denom = center_offset as f64 + 1.0;
        for i in 0..center_offset.max(0) {
            w[i as usize] = hann((i as f64 + 1.0) / denom);
        }
    }
    let high_len = patch_size - center_offset;
    if extend_high {
        for i in 0..high_len.max(0) {
            w[(center_offset + i) as usize] = 1.0;
        }
    } else {
        let denom = high_len.max(1) as f64;
        for i in 0..high_len.max(0) {
            w[(center_offset + i) as usize] = hann((high_len - i) as f64 / denom);
        }
    }
    w
}

/// The shares the frames are summed in, each one by itself before they are added up. Their number
/// does not follow the cores, because the order of the sums shows in the last digit; it is a multiple
/// of the usual numbers of cores, so that they all finish together.
pub(crate) const SHARES: usize = 48;

/// `sum` of every share, a core taking the next one as soon as it is free, handed to `add` in order.
pub(crate) fn in_shares<T: Sync, U: Send>(shares: &[T], sum: impl Fn(&T) -> U + Sync + Send, add: impl FnMut(U) + Send) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, PoisonError};
    struct Done<U> {
        waiting: std::collections::BTreeMap<usize, U>,
        next: usize,
        adding: bool,
    }
    let done = Mutex::new(Done { waiting: std::collections::BTreeMap::new(), next: 0, adding: false });
    let state = || done.lock().unwrap_or_else(PoisonError::into_inner);
    let (add, taken) = (Mutex::new(add), AtomicUsize::new(0));
    let stop = astrot_core::stop::token();
    let cores = rayon::current_num_threads().clamp(1, shares.len().max(1));
    crate::parx::task_range(cores, |_| {
        loop {
            stop.point();
            let i = taken.fetch_add(1, Ordering::Relaxed);
            let Some(share) = shares.get(i) else { break };
            let part = sum(share);
            let mut now = state();
            now.waiting.insert(i, part);
            // one core at a time adds, and goes on with what the others leave meanwhile
            if now.adding {
                continue;
            }
            now.adding = true;
            loop {
                let at = now.next;
                let Some(part) = now.waiting.remove(&at) else { break };
                now.next += 1;
                drop(now);
                add.lock().unwrap_or_else(PoisonError::into_inner)(part);
                now = state();
            }
            now.adding = false;
        }
    });
}

/// `RemapBorder`: cumulative maximum clipped extent per border.
#[derive(Debug, Clone, Copy, Default)]
pub struct RemapBorder {
    pub y_low: i32,
    pub y_high: i32,
    pub x_low: i32,
    pub x_high: i32,
}

/// `stack_remap_rigid`: integer-shift accumulation into the AP buffer.
#[allow(clippy::too_many_arguments)]
pub fn stack_remap_rigid(
    frame: &[f32],
    frame_w: usize,
    frame_h: usize,
    num_layers: usize,
    buffer: &mut [f32],
    buf_park: usize, // width of destination buffer
    shift_y: i32,
    shift_x: i32,
    y_low: i32,
    y_high: i32,
    x_low: i32,
    x_high: i32,
    border: &mut RemapBorder,
    weight: f32,
) {
    let mut y_low_src = y_low + shift_y;
    let mut y_high_src = y_high + shift_y;
    let mut y_low_dst = 0;
    if y_low_src < 0 {
        y_low_dst = -y_low_src;
        y_low_src = 0;
        border.y_low = border.y_low.max(y_low_dst);
    }
    if y_high_src > frame_h as i32 {
        border.y_high = border.y_high.max(y_high_src - frame_h as i32);
        y_high_src = frame_h as i32;
    }
    let y_high_dst = y_low_dst + (y_high_src - y_low_src);

    let mut x_low_src = x_low + shift_x;
    let mut x_high_src = x_high + shift_x;
    let mut x_low_dst = 0;
    if x_low_src < 0 {
        x_low_dst = -x_low_src;
        x_low_src = 0;
        border.x_low = border.x_low.max(x_low_dst);
    }
    if x_high_src > frame_w as i32 {
        border.x_high = border.x_high.max(x_high_src - frame_w as i32);
        x_high_src = frame_w as i32;
    }
    let x_high_dst = x_low_dst + (x_high_src - x_low_src);
    if y_high_dst <= y_low_dst || x_high_dst <= x_low_dst {
        return;
    }
    let row_elems = (x_high_dst - x_low_dst) as usize * num_layers;
    let src_x0 = x_low_src as usize * num_layers;
    let dst_x0 = x_low_dst as usize * num_layers;
    let src_stride = frame_w * num_layers;
    let dst_stride = buf_park * num_layers;
    for y in y_low_dst..y_high_dst {
        let sy = (y_low_src + (y - y_low_dst)) as usize;
        let src_off = sy * src_stride + src_x0;
        let dst_off = y as usize * dst_stride + dst_x0;
        let src_row = &frame[src_off..src_off + row_elems];
        let dst_row = &mut buffer[dst_off..dst_off + row_elems];
        for (d, &s) in dst_row.iter_mut().zip(src_row.iter()) {
            *d += weight * s;
        }
    }
}

#[derive(Default)]
struct RemapScratch {
    map_x: Vec<f32>,
    map_y: Vec<f32>,
    patch: Vec<f32>,
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn stack_remap_subpixel_with_scratch(
    frame: &[f32],
    frame_w: usize,
    frame_h: usize,
    num_layers: usize,
    buffer: &mut [f32],
    buf_park: usize,
    shift_y: f64,
    shift_x: f64,
    y_low: i32,
    y_high: i32,
    x_low: i32,
    x_high: i32,
    border: &mut RemapBorder,
    weight: f32,
    scratch: &mut RemapScratch,
) {
    const EPS: f64 = 1e-3;
    let fy = shift_y - shift_y.floor();
    let fx = shift_x - shift_x.floor();
    if (fy < EPS || fy > 1.0 - EPS) && (fx < EPS || fx > 1.0 - EPS) {
        stack_remap_rigid(
            frame,
            frame_w,
            frame_h,
            num_layers,
            buffer,
            buf_park,
            shift_y.round() as i32,
            shift_x.round() as i32,
            y_low,
            y_high,
            x_low,
            x_high,
            border,
            weight,
        );
        return;
    }
    let patch_h = y_high - y_low;
    let patch_w = x_high - x_low;
    let mut y_low_dst = 0;
    let y_first = y_low as f64 + shift_y;
    if y_first < 0.0 {
        y_low_dst = (-y_first).ceil() as i32;
        border.y_low = border.y_low.max(y_low_dst);
    }
    let mut y_high_dst = patch_h;
    let y_last = y_first + (patch_h - 1) as f64;
    if y_last > (frame_h - 1) as f64 {
        let clip = (y_last - (frame_h - 1) as f64).ceil() as i32;
        y_high_dst = patch_h - clip;
        border.y_high = border.y_high.max(clip);
    }
    let mut x_low_dst = 0;
    let x_first = x_low as f64 + shift_x;
    if x_first < 0.0 {
        x_low_dst = (-x_first).ceil() as i32;
        border.x_low = border.x_low.max(x_low_dst);
    }
    let mut x_high_dst = patch_w;
    let x_last = x_first + (patch_w - 1) as f64;
    if x_last > (frame_w - 1) as f64 {
        let clip = (x_last - (frame_w - 1) as f64).ceil() as i32;
        x_high_dst = patch_w - clip;
        border.x_high = border.x_high.max(clip);
    }
    if y_high_dst <= y_low_dst || x_high_dst <= x_low_dst {
        return;
    }
    let (ph, pw) = ((y_high_dst - y_low_dst) as usize, (x_high_dst - x_low_dst) as usize);
    // Inverse-map translation: dst(x', y') samples frame at
    // (y' + y_low + y_low_dst + shift_y, x' + x_low + x_low_dst + shift_x),
    // matching warpAffine(..., INTER_LANCZOS4 | WARP_INVERSE_MAP,
    // BORDER_REPLICATE). Build the CV_32F map and let warp::remap sample it.
    let sy0 = y_low as f64 + y_low_dst as f64 + shift_y;
    let sx0 = x_low as f64 + x_low_dst as f64 + shift_x;
    let n_px = ph * pw;
    scratch.map_y.resize(n_px, 0.0);
    scratch.map_x.resize(n_px, 0.0);
    for y in 0..ph {
        let my = (sy0 + y as f64) as f32;
        let row_y = &mut scratch.map_y[y * pw..(y + 1) * pw];
        let row_x = &mut scratch.map_x[y * pw..(y + 1) * pw];
        row_y.fill(my);
        for (x, mx) in row_x.iter_mut().enumerate() {
            *mx = (sx0 + x as f64) as f32;
        }
    }
    let patch_len = n_px * num_layers;
    scratch.patch.resize(patch_len, 0.0);
    astrot_cv::warp::remap(
        frame,
        frame_w,
        frame_h,
        num_layers,
        &mut scratch.patch[..patch_len],
        pw,
        ph,
        &scratch.map_x[..n_px],
        &scratch.map_y[..n_px],
        astrot_cv::warp::Interpolation::Lanczos4,
        astrot_cv::warp::Border::Replicate,
    );
    let row_elems = pw * num_layers;
    let dst_x0 = x_low_dst as usize * num_layers;
    let dst_stride = buf_park * num_layers;
    for y in 0..ph {
        let src_row = &scratch.patch[y * row_elems..(y + 1) * row_elems];
        let dst_off = (y_low_dst as usize + y) * dst_stride + dst_x0;
        let dst_row = &mut buffer[dst_off..dst_off + row_elems];
        for (d, &v) in dst_row.iter_mut().zip(src_row.iter()) {
            *d += weight * v;
        }
    }
}

/// `APQualities`: per-AP per-frame ranking outputs.
#[derive(Debug, Clone, Default)]
pub struct ApQualities {
    pub qualities: Vec<Vec<f64>>,
    pub stack_size: usize,
    pub taper: i32,
    pub best_frame_indices: Vec<Vec<usize>>,
    pub used_alignment_points: Vec<Vec<ApUse>>,
}

/// One (frame-weight) usage entry of an AP.
#[derive(Debug, Clone, Copy)]
pub struct ApUse {
    pub ap: usize,
    pub weight: f32,
}

/// `ap_compute_frame_qualities_streamed`.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_range_loop)] // the loop walks a numeric kernel by index
pub fn ap_compute_frame_qualities_streamed<P: Sync + Fn(usize) -> Option<Vec<u16>>>(
    provider: &P,
    blurred: Option<&[Option<Vec<u16>>]>,
    n: usize,
    frame_w: usize,
    frame_h: usize,
    frame_brightness: &[f64],
    aps: &MppAps,
    offsets: &[FrameOffset],
    cfg: &MppConfig,
    included: &[u8],
) -> ApQualities {
    let mut out = ApQualities::default();
    let m = aps.records.len();
    let stride = cfg.align_frames_sampling_stride.max(1);
    let normalise = cfg.frames_normalization;
    if n == 0 || m == 0 || frame_brightness.len() != n || offsets.len() != n {
        return out;
    }
    let have_mask = included.len() == n;
    let is_included = |i: usize| !have_mask || included[i] != 0;
    let n_included = (0..n).filter(|&i| is_included(i)).count();
    if n_included == 0 {
        return out;
    }

    out.stack_size = if cfg.alignment_points_frame_number > 0 {
        cfg.alignment_points_frame_number as usize
    } else {
        ((n as f64 * cfg.alignment_points_frame_percent as f64 / 100.0).ceil() as usize).max(1)
    }
    .min(n_included);
    out.qualities = vec![vec![0.0; n]; m];

    #[inline]
    fn rect_std_dev_f32(buf: &[f32], stride: usize, xx: usize, yy: usize, ww: usize, hh: usize) -> f64 {
        let cnt = (ww * hh) as f64;
        if cnt == 0.0 {
            return 0.0;
        }
        let mut sum = 0.0f64;
        for y in 0..hh {
            let row = &buf[(yy + y) * stride + xx..(yy + y) * stride + xx + ww];
            for &v in row {
                sum += f64::from(v);
            }
        }
        let mean = sum / cnt;
        let mut var = 0.0f64;
        for y in 0..hh {
            let row = &buf[(yy + y) * stride + xx..(yy + y) * stride + xx + ww];
            for &v in row {
                let d = f64::from(v) - mean;
                var += d * d;
            }
        }
        (var / cnt).sqrt()
    }

    #[inline]
    fn rect_std_dev_u8(buf: &[u8], stride: usize, xx: usize, yy: usize, ww: usize, hh: usize) -> f64 {
        let cnt = (ww * hh) as f64;
        if cnt == 0.0 {
            return 0.0;
        }
        let mut sum = 0.0f64;
        for y in 0..hh {
            let row = &buf[(yy + y) * stride + xx..(yy + y) * stride + xx + ww];
            for &v in row {
                sum += f64::from(v);
            }
        }
        let mean = sum / cnt;
        let mut var = 0.0f64;
        for y in 0..hh {
            let row = &buf[(yy + y) * stride + xx..(yy + y) * stride + xx + ww];
            for &v in row {
                let d = f64::from(v) - mean;
                var += d * d;
            }
        }
        (var / cnt).sqrt()
    }

    // Parallel over frames (provider must be reentrant; it is Fn+Sync here).
    let results: Vec<Option<Vec<f64>>> = (0..n)
        .into_par_iter()
        .map(|f| {
            crate::parx::simd(|| {
                if !is_included(f) {
                    return Some(vec![-1.0; m]);
                }
                let dy = offsets[f].dy.round() as i32;
                let dx = offsets[f].dx.round() as i32;
                // the blur the analysis kept (its Laplacian only where the points read it), else
                // the frame blurred here (the same samples)
                let (lap, lap_w, lap_h) = match blurred.and_then(|b| b.get(f)).and_then(Option::as_ref) {
                    Some(bl) => {
                        let (mut y0, mut y1, mut x0, mut x1) = (usize::MAX, 0usize, usize::MAX, 0usize);
                        for ap in &aps.records {
                            let yl = (ap.patch_y_low.min(ap.box_y_low) + dy).max(0) / stride;
                            let yh = ((ap.patch_y_high.max(ap.box_y_high) + dy).min(frame_h as i32)) / stride;
                            let xl = (ap.patch_x_low.min(ap.box_x_low) + dx).max(0) / stride;
                            let xh = ((ap.patch_x_high.max(ap.box_x_high) + dx).min(frame_w as i32)) / stride;
                            if yh > yl && xh > xl {
                                (y0, y1) = (y0.min(yl as usize), y1.max(yh as usize));
                                (x0, x1) = (x0.min(xl as usize), x1.max(xh as usize));
                            }
                        }
                        super::rank::rank_laplacian_of_blurred_rect(bl, frame_w, frame_h, cfg, (y0.min(y1), y1), (x0.min(x1), x1))
                    }
                    None => rank_blurred_laplacian(&provider(f)?, frame_w, frame_h, cfg),
                };
                let mut col = vec![0.0f64; m];
                for (a, ap) in aps.records.iter().enumerate() {
                    let yl_raw = ap.patch_y_low.min(ap.box_y_low) + dy;
                    let yh_raw = ap.patch_y_high.max(ap.box_y_high) + dy;
                    let xl_raw = ap.patch_x_low.min(ap.box_x_low) + dx;
                    let xh_raw = ap.patch_x_high.max(ap.box_x_high) + dx;
                    let yl = yl_raw.max(0) / stride;
                    let yh = (yh_raw.min(frame_h as i32)) / stride;
                    let xl = xl_raw.max(0) / stride;
                    let xh = (xh_raw.min(frame_w as i32)) / stride;
                    let mut sigma = 0.0;
                    if yh > yl && xh > xl && (yh as usize) <= lap_h && (xh as usize) <= lap_w {
                        let (yy, xx) = (yl as usize, xl as usize);
                        let (hh, ww) = ((yh - yl) as usize, (xh - xl) as usize);
                        sigma = match &lap {
                            RankLaplacian::F32(lap) => rect_std_dev_f32(lap, lap_w, xx, yy, ww, hh),
                            RankLaplacian::U8(lap) => rect_std_dev_u8(lap, lap_w, xx, yy, ww, hh),
                        };
                    }
                    col[a] = if normalise { sigma / frame_brightness[f] } else { sigma };
                }
                Some(col)
            })
        })
        .collect();
    for (f, col) in results.iter().enumerate() {
        if let Some(col) = col {
            for (a, &v) in col.iter().enumerate() {
                out.qualities[a][f] = v;
            }
        }
    }

    // Selection harmonisation on weak-structure APs.
    let mut rank_q: Vec<Vec<f64>> = out.qualities.clone();
    {
        let sv: Vec<f64> = crate::parx::map_collect(&aps.records[..], |r| r.structure);
        let mut tmp = sv.clone();
        let m_idx = tmp.len() / 2;
        tmp.select_nth_unstable_by(m_idx, |a, b| crate::parx::cmp_nan_last(a, b));
        let med = tmp[m_idx];
        let thr = (cfg.step_size() * 5) / 2;
        let mut any = false;
        if med > 0.0 {
            let mut cons = vec![0.0f64; n];
            for a in 0..m {
                let ra = aps.records[a];
                cons.fill(0.0);
                let mut wsum = 0.0;
                for (b, rb) in aps.records.iter().enumerate() {
                    if b == a {
                        continue;
                    }
                    if (ra.y - rb.y).abs() > thr || (ra.x - rb.x).abs() > thr {
                        continue;
                    }
                    let w = sv[b] + 1e-6;
                    for f in 0..n {
                        cons[f] += w * out.qualities[b][f];
                    }
                    wsum += w;
                }
                if wsum <= 0.0 {
                    continue;
                }
                for c in &mut cons {
                    *c /= wsum;
                }
                let (mut sx, mut sy, mut sxx, mut syy, mut sxy, mut cnt) = (0.0, 0.0, 0.0, 0.0, 0.0, 0usize);
                for f in 0..n {
                    if !is_included(f) {
                        continue;
                    }
                    let x = out.qualities[a][f];
                    let y = cons[f];
                    sx += x;
                    sy += y;
                    sxx += x * x;
                    syy += y * y;
                    sxy += x * y;
                    cnt += 1;
                }
                if cnt < 8 {
                    continue;
                }
                let cntf = cnt as f64;
                let vx = sxx - sx * sx / cntf;
                let vy = syy - sy * sy / cntf;
                let cov = sxy - sx * sy / cntf;
                let r = if vx > 0.0 && vy > 0.0 { cov / (vx * vy).sqrt() } else { 1.0 };
                let alpha_corr = ((0.9 - r) / 0.5).clamp(0.0, 1.0);
                let alpha_struct = (1.0 - 2.0 * sv[a] / med).clamp(0.0, 1.0);
                let alpha = alpha_corr.max(alpha_struct);
                if alpha <= 0.0 {
                    continue;
                }
                for f in 0..n {
                    rank_q[a][f] = (1.0 - alpha) * out.qualities[a][f] + alpha * cons[f];
                }
                any = true;
            }
        }
        if !any {
            rank_q = out.qualities.clone();
        }
    }

    out.taper = stack_compute_selection_taper(&rank_q, aps, n, out.stack_size as i32, cfg);
    let selected = n_included.min(out.stack_size + out.taper as usize);
    out.best_frame_indices = vec![Vec::new(); m];
    out.used_alignment_points = vec![Vec::new(); n];
    for a in 0..m {
        // std::partial_sort equivalent: only the first `selected` entries matter.
        let mut indices: Vec<usize> = (0..n).collect();
        let q = &rank_q[a];
        crate::parx::sort_stable(&mut indices[..], |&x, &y| crate::parx::cmp_nan_last(q[y], q[x]).then(x.cmp(&y)));
        out.best_frame_indices[a] = indices[..selected.min(n)].to_vec();
        for (i, &idx) in out.best_frame_indices[a].iter().enumerate() {
            let w = stack_selection_weight(i as i32, out.stack_size as i32, out.taper);
            if w > 0.0 {
                out.used_alignment_points[idx].push(ApUse { ap: a, weight: w });
            }
        }
    }
    out
}

/// `StackState`: geometry + accumulation buffers.
#[derive(Debug, Clone, Default)]
pub struct StackState {
    pub dim_y: usize,
    pub dim_x: usize,
    pub dim_y_scaled: usize,
    pub dim_x_scaled: usize,
    pub stack_size: usize,
    pub num_layers: usize,
    pub patch_scaled: Vec<[i32; 4]>,
    pub patch_extension: Vec<[i32; 4]>,
    pub ap_scaled: Vec<(i32, i32)>,
    pub weights_yx: Vec<Vec<f32>>,
    pub weights_w: Vec<usize>,
    pub stacking_buffers: Vec<Vec<f32>>,
    pub ap_frame_counts: Vec<f32>,
    pub sum_single_frame_weights: Vec<f32>,
    pub number_stacking_holes: usize,
    pub background_patches: Vec<[i32; 4]>,
    pub averaged_background: Vec<f32>,
}

/// `stack_prepare_for_blending`.
#[allow(clippy::too_many_arguments)]
pub fn stack_prepare_for_blending(
    aps: &MppAps,
    intersection: [i32; 4],
    stack_size: i32,
    output_scale: f64,
    num_layers: usize,
    cfg: &MppConfig,
    ap_effective_counts: Option<&[f32]>,
) -> StackState {
    let mut s = StackState {
        stack_size: stack_size.max(0) as usize,
        num_layers,
        dim_y: (intersection[1] - intersection[0]).max(0) as usize,
        dim_x: (intersection[3] - intersection[2]).max(0) as usize,
        ..StackState::default()
    };
    let scl = |v: i32| (v as f64 * output_scale).round() as i32;
    s.dim_y_scaled = scl(s.dim_y as i32).max(0) as usize;
    s.dim_x_scaled = scl(s.dim_x as i32).max(0) as usize;
    let m = aps.records.len();
    let stack_size_f = stack_size as f32;
    let mut sum_weights = vec![1e-30f32; s.dim_y_scaled * s.dim_x_scaled];

    // Boundary patch extension step.
    let ext_step = cfg.step_size();
    let mut patch = vec![[0i32; 4]; m];
    let mut ext = vec![[0i32; 4]; m];
    for (a, ap) in aps.records.iter().enumerate() {
        patch[a] = [ap.patch_y_low, ap.patch_y_high, ap.patch_x_low, ap.patch_x_high];
        ext[a] = patch[a];
    }
    let covered = |a: usize, lo: i32, hi: i32, edge: i32, horiz_strip: bool| -> bool {
        let mut iv: Vec<(i32, i32)> = Vec::new();
        for (b, &p) in patch.iter().enumerate() {
            if b == a {
                continue;
            }
            let (b_lo, b_hi, b_plo, b_phi) = if horiz_strip { (p[2], p[3], p[0], p[1]) } else { (p[0], p[1], p[2], p[3]) };
            if b_plo > edge || b_phi < edge + 1 {
                continue;
            }
            let s0 = lo.max(b_lo);
            let s1 = hi.min(b_hi);
            if s1 > s0 {
                iv.push((s0, s1));
            }
        }
        iv.sort();
        let mut len = 0i64;
        let mut cur = lo;
        for &(v0, v1) in &iv {
            if v1 <= cur {
                continue;
            }
            len += (v1 - v0.max(cur)) as i64;
            cur = cur.max(v1);
        }
        len as f64 >= 0.98 * (hi - lo) as f64
    };
    for a in 0..m {
        let p = patch[a];
        if p[0] > 0 && !covered(a, p[2], p[3], p[0] - 1, true) {
            ext[a][0] = 0.max(p[0] - ext_step);
        }
        if p[1] < s.dim_y as i32 && !covered(a, p[2], p[3], p[1], true) {
            ext[a][1] = (s.dim_y as i32).min(p[1] + ext_step);
        }
        if p[2] > 0 && !covered(a, p[0], p[1], p[2] - 1, false) {
            ext[a][2] = 0.max(p[2] - ext_step);
        }
        if p[3] < s.dim_x as i32 && !covered(a, p[0], p[1], p[3], false) {
            ext[a][3] = (s.dim_x as i32).min(p[3] + ext_step);
        }
    }

    for (a, ap) in aps.records.iter().enumerate() {
        let py_lo = scl(ext[a][0]);
        let py_hi = scl(ext[a][1]);
        let px_lo = scl(ext[a][2]);
        let px_hi = scl(ext[a][3]);
        let yc = scl(ap.y);
        let xc = scl(ap.x);
        s.patch_scaled.push([py_lo, py_hi, px_lo, px_hi]);
        s.patch_extension.push([scl(patch[a][0]) - py_lo, py_hi - scl(patch[a][1]), scl(patch[a][2]) - px_lo, px_hi - scl(patch[a][3])]);
        s.ap_scaled.push((yc, xc));
        let extend_y_low = scl(patch[a][0]) == 0;
        let extend_y_high = scl(patch[a][1]) == s.dim_y_scaled as i32;
        let extend_x_low = scl(patch[a][2]) == 0;
        let extend_x_high = scl(patch[a][3]) == s.dim_x_scaled as i32;
        let wy = stack_one_dim_weight(py_lo, py_hi, yc, extend_y_low, extend_y_high);
        let wx = stack_one_dim_weight(px_lo, px_hi, xc, extend_x_low, extend_x_high);
        let (hh, ww) = (wy.len(), wx.len());
        let mut wyx = vec![0f32; hh * ww];
        crate::parx::chunks_mut_enum(&mut (wyx)[..], ww, |y, row_out| {
            if y >= hh {
                return;
            }
            for x in 0..ww {
                row_out[x] = wy[y] * wx[x];
            }
        });
        s.weights_yx.push(wyx);
        s.weights_w.push(ww);
        s.stacking_buffers.push(vec![0.0f32; hh * ww * num_layers]);
        let ap_count_f = ap_effective_counts.map_or(stack_size_f, |c| c[a]);
        s.ap_frame_counts.push(ap_count_f);
        for y in 0..hh {
            for x in 0..ww {
                let gy = py_lo as usize + y;
                let gx = px_lo as usize + x;
                if gy < s.dim_y_scaled && gx < s.dim_x_scaled {
                    sum_weights[gy * s.dim_x_scaled + gx] += ap_count_f * s.weights_yx[a][y * ww + x];
                }
            }
        }
    }
    s.number_stacking_holes = sum_weights.iter().filter(|&&w| w < 1e-10).count();
    if s.number_stacking_holes == 0 {
        s.sum_single_frame_weights = sum_weights;
        return s;
    }
    s.averaged_background = vec![0.0f32; s.dim_y * s.dim_x * num_layers];
    let blend_t = cfg.stack_frames_background_blend_threshold as f32;
    let needed: Vec<bool> = crate::parx::map_collect(&sum_weights[..], |&w| w < blend_t * stack_size_f.abs());
    let points_where_used = needed.iter().filter(|&&b| b).count();
    let total_scaled = (s.dim_y_scaled * s.dim_x_scaled) as f64;
    if points_where_used as f64 / total_scaled < cfg.stack_frames_background_fraction {
        let patch_size = cfg.stack_frames_background_patch_size.max(1);
        let mut py = 0;
        while py < s.dim_y as i32 {
            let py_hi = (py + patch_size).min(s.dim_y as i32);
            if py == py_hi {
                break;
            }
            let mut px = 0;
            while px < s.dim_x as i32 {
                let px_hi = (px + patch_size).min(s.dim_x as i32);
                if px == px_hi {
                    break;
                }
                let mut any = false;
                for y in scl(py)..scl(py_hi).max(scl(py) + 1) {
                    for x in scl(px)..scl(px_hi).max(scl(px) + 1) {
                        if y >= 0
                            && x >= 0
                            && (y as usize) < s.dim_y_scaled
                            && (x as usize) < s.dim_x_scaled
                            && needed[y as usize * s.dim_x_scaled + x as usize]
                        {
                            any = true;
                        }
                    }
                }
                if any {
                    s.background_patches.push([py, py_hi, px, px_hi]);
                }
                px = px_hi;
            }
            py = py_hi;
        }
    }
    s.sum_single_frame_weights = sum_weights;
    s
}

/// `StackLoopOutput`.
#[derive(Debug, Clone, Default)]
pub struct StackLoopOutput {
    pub state: StackState,
    pub border: RemapBorder,
    pub shift_failure_counter: i32,
    pub oom: bool,
    pub cancelled: bool,
}

/// `stack_compute_shifts_streamed`.
#[allow(clippy::too_many_arguments)]
pub fn stack_compute_shifts_streamed<P: Sync + Fn(usize) -> Option<Vec<u16>>>(
    provider: &P,
    n: usize,
    frame_w: usize,
    frame_h: usize,
    mean_frame_f32: &[f32],
    mean_w: usize,
    aps: &MppAps,
    apq: &ApQualities,
    offsets: &[FrameOffset],
    cfg: &MppConfig,
    included: Option<&[u8]>,
) -> Option<MppShifts> {
    let m = aps.records.len();
    if n == 0 || m == 0 {
        return None;
    }
    let mut out = MppShifts::new(n, m);
    let sw2 = 4;
    let sw1 = (cfg.alignment_points_search_width - sw2) / 2;
    let pen = cfg.alignment_points_penalty_factor;
    let wm = super::align::stack_build_first_phase_weight_matrix(cfg.alignment_points_search_width, pen).map(|(m2, _)| m2);
    let mut cfg_retry = cfg.clone();
    cfg_retry.alignment_points_search_width += 8;
    let wm_retry = super::align::stack_build_first_phase_weight_matrix(cfg_retry.alignment_points_search_width, pen).map(|(m2, _)| m2);
    let _ = (sw1,);

    let ref_boxes = super::shift::shift_prepare_ref_boxes(mean_frame_f32, mean_w, aps);
    // the gradient method compares the frames with the reference blurred the same way
    let gradient_refs: Vec<super::align::GradientRef> = if cfg.alignment_points_method == 1 && mean_w > 0 {
        let mean_h = mean_frame_f32.len() / mean_w;
        // the mean frame is already on the scale of the blurred frames (8-bit data upscaled): the
        // same Gaussian, without the upscale
        let mean_u16: Vec<u16> = mean_frame_f32.iter().map(|&v| v.round().clamp(0.0, 65535.0) as u16).collect();
        let mut blurred_u16 = vec![0u16; mean_u16.len()];
        astrot_cv::smooth::gaussian_blur_16u_ksize(
            &mean_u16,
            &mut blurred_u16,
            mean_w,
            mean_h,
            cfg.frames_gauss_width.max(1) as usize,
            0.0,
        );
        let blurred: Vec<f32> = blurred_u16.iter().map(|&v| f32::from(v)).collect();
        let boxes = super::shift::shift_prepare_ref_boxes(&blurred, mean_w, aps);
        boxes.iter().map(|b| super::align::GradientRef::new(&b.second_phase, b.sp_w, b.sp_h)).collect()
    } else {
        Vec::new()
    };
    let gradient_reach = f64::from(cfg.alignment_points_search_width + 4);

    type FrameShiftItem = (usize, f64, f64, u8);
    type FrameShifts = (Vec<FrameShiftItem>, i32, i32, i32);
    let per_frame: Vec<Option<FrameShifts>> = (0..n)
        .into_par_iter()
        .map(|f| {
            if let Some(inc) = included
                && f < inc.len()
                && inc[f] == 0
            {
                return Some((Vec::new(), 0, 0, 0));
            }
            let used = &apq.used_alignment_points[f];
            if used.is_empty() {
                return Some((Vec::new(), 0, 0, 0));
            }
            // `provider` returns already-blurred analysis frames per the Stage B contract.
            let frame = provider(f)?;
            let dy_full = offsets[f].dy;
            let dx_full = offsets[f].dx;
            let dy = dy_full.round() as i32;
            let dx = dx_full.round() as i32;
            let sub_y = dy_full - f64::from(dy);
            let sub_x = dx_full - f64::from(dx);
            let mut items = Vec::with_capacity(used.len());
            let mut l_retried = 0i32;
            let mut l_recovered = 0i32;
            let mut l_failed = 0i32;
            for u in used {
                let a = u.ap;
                let ap = aps.records[a];
                let rb = &ref_boxes[a];
                if !gradient_refs.is_empty() {
                    let r = super::align::gradient_local_shift(
                        &gradient_refs[a],
                        &frame,
                        frame_w,
                        frame_h,
                        ap.box_y_low + dy,
                        ap.box_x_low + dx,
                        gradient_reach,
                    );
                    items.push((a, r.dy + sub_y, r.dx + sub_x, u8::from(r.success)));
                    if !r.success {
                        l_failed += 1;
                    }
                    continue;
                }
                let mut r = super::align::multilevel_correlation(
                    &rb.second_phase,
                    rb.sp_w,
                    rb.sp_h,
                    &rb.first_phase,
                    rb.fp_w,
                    rb.fp_h,
                    &frame,
                    frame_w,
                    frame_h,
                    ap.box_y_low + dy,
                    ap.box_y_high + dy,
                    ap.box_x_low + dx,
                    ap.box_x_high + dx,
                    cfg.frames_gauss_width,
                    cfg.alignment_points_search_width,
                    true,
                    wm.as_deref(),
                    cfg.alignment_points_zero_mean,
                );
                if !r.success && cfg.alignment_points_retry {
                    l_retried += 1;
                    let r2 = super::align::multilevel_correlation(
                        &rb.second_phase,
                        rb.sp_w,
                        rb.sp_h,
                        &rb.first_phase,
                        rb.fp_w,
                        rb.fp_h,
                        &frame,
                        frame_w,
                        frame_h,
                        ap.box_y_low + dy,
                        ap.box_y_high + dy,
                        ap.box_x_low + dx,
                        ap.box_x_high + dx,
                        cfg.frames_gauss_width,
                        cfg_retry.alignment_points_search_width,
                        true,
                        wm_retry.as_deref(),
                        cfg.alignment_points_zero_mean,
                    );
                    let r2_useless = !r2.success && r2.dy == 0.0 && r2.dx == 0.0 && (r.dy != 0.0 || r.dx != 0.0);
                    if !r2_useless {
                        r = r2;
                    }
                    if r.success {
                        l_recovered += 1;
                    }
                }
                items.push((a, r.dy + sub_y, r.dx + sub_x, u8::from(r.success)));
                if !r.success {
                    l_failed += 1;
                }
            }
            Some((items, l_retried, l_recovered, l_failed))
        })
        .collect();

    let mut out_failure_counter = 0i32;
    let mut retried = 0i32;
    let mut recovered = 0i32;
    for (f, entry) in per_frame.into_iter().enumerate() {
        let (items, lr, lrec, lf) = entry?;
        retried += lr;
        recovered += lrec;
        out_failure_counter += lf;
        for (a, sy, sx, ok) in items {
            let off = (f * m + a) * 2;
            out.shifts[off] = sy;
            out.shifts[off + 1] = sx;
            out.success[f * m + a] = ok;
        }
    }
    out.failure_counter = out_failure_counter;
    if retried > 0 {
        eprintln!(
            "mpp: {} failed local searches retried at width {}, {} recovered",
            retried, cfg_retry.alignment_points_search_width, recovered
        );
    }
    Some(out)
}

/// `stack_apply_shifts_streamed` - the Stage C accumulation loop. `provider`
/// returns raw u16 planes (one per channel for RGB, interleaved); `num_layers`
/// selects the channel count.
#[allow(clippy::too_many_arguments)]
pub fn stack_apply_shifts_streamed<P: Sync + Fn(usize) -> Option<Vec<u16>>>(
    provider: &P,
    n: usize,
    frame_w: usize,
    frame_h: usize,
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
) -> StackLoopOutput {
    let mut out = StackLoopOutput::default();
    let s_scale = cfg.output_scale.max(1.0);
    let m = aps.records.len();

    let skip_failed = cfg.stack_skip_failed_aps && shifts.is_some();
    let mut ap_skip_enabled = vec![false; m];
    let mut ap_eff_counts = vec![0.0f32; m];
    for f in 0..n {
        if let Some(inc) = included
            && f < inc.len()
            && inc[f] == 0
        {
            continue;
        }
        for u in &apq.used_alignment_points[f] {
            ap_eff_counts[u.ap] += u.weight;
        }
    }
    if let Some(sh) = shifts.filter(|_| skip_failed) {
        let mut failed_w = vec![0.0f32; m];
        let mut failed_n = vec![0usize; m];
        for f in 0..n {
            if let Some(inc) = included
                && f < inc.len()
                && inc[f] == 0
            {
                continue;
            }
            for u in &apq.used_alignment_points[f] {
                if sh.num_frames > f && sh.success[f * m + u.ap] == 0 {
                    failed_w[u.ap] += u.weight;
                    failed_n[u.ap] += 1;
                }
            }
        }
        for a in 0..m {
            if failed_n[a] == 0 {
                continue;
            }
            if failed_w[a] >= ap_eff_counts[a] - 1e-6 {
                continue;
            }
            ap_skip_enabled[a] = true;
            ap_eff_counts[a] -= failed_w[a];
        }
    }

    // Neighbour-interpolated fallback lists.
    let mut ap_nbrs: Vec<Vec<usize>> = Vec::new();
    if let Some(sh) = shifts
        && sh.failure_counter > 0
    {
        let thr = (cfg.step_size() * 3) / 2;
        ap_nbrs = vec![Vec::new(); m];
        for a in 0..m {
            let ra = aps.records[a];
            for b in a + 1..m {
                let rb = aps.records[b];
                if (ra.y - rb.y).abs() <= thr && (ra.x - rb.x).abs() <= thr {
                    ap_nbrs[a].push(b);
                    ap_nbrs[b].push(a);
                }
            }
        }
    }
    let interpolated_shift = |f: usize, a: usize, sy: &mut f64, sx: &mut f64| {
        let Some(sh) = shifts else {
            return;
        };
        if ap_nbrs.is_empty() {
            return;
        }
        let mut ys = Vec::new();
        let mut xs = Vec::new();
        for &b in &ap_nbrs[a] {
            if f * m + b >= sh.success.len() || sh.success[f * m + b] == 0 {
                continue;
            }
            let o = (f * m + b) * 2;
            ys.push(sh.shifts[o]);
            xs.push(sh.shifts[o + 1]);
        }
        if ys.is_empty() {
            return;
        }
        let med = |v: &mut Vec<f64>| {
            let h = v.len() / 2;
            v.select_nth_unstable_by(h, |a, b| crate::parx::cmp_nan_last(a, b));
            v[h]
        };
        *sy = med(&mut ys);
        *sx = med(&mut xs);
    };

    out.state = stack_prepare_for_blending(aps, intersection, apq.stack_size as i32, s_scale, num_layers, cfg, Some(&ap_eff_counts));
    out.shift_failure_counter = shifts.map_or(0, |s| s.failure_counter);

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

    let top_for_bg: std::collections::HashSet<usize> = quality_sorted_idx.iter().take(apq.stack_size).copied().collect();
    let work: Vec<usize> = (0..n).filter(|&f| included.is_none_or(|inc| f >= inc.len() || inc[f] != 0)).collect();
    let holes = out.state.number_stacking_holes > 0;
    let buf_lens: Vec<usize> = out.state.stacking_buffers.iter().map(Vec::len).collect();
    let bg_len = if holes { out.state.averaged_background.len() } else { 0 };
    let patch_scaled = &out.state.patch_scaled;
    let patch_ext = &out.state.patch_extension;
    let dim_x = out.state.dim_x;
    let dim_y = out.state.dim_y;
    let bg_patches = &out.state.background_patches;

    let worker = |slice: &[usize]| -> (Vec<Vec<f32>>, Vec<f32>, RemapBorder) {
        crate::parx::simd(|| {
            let mut local_bufs: Vec<Vec<f32>> = buf_lens.iter().map(|&l| vec![0.0f32; l]).collect();
            let mut local_bg = vec![0.0f32; bg_len];
            let mut local_border = RemapBorder::default();
            let mut frame_f32: Vec<f32> = Vec::new();
            let mut remap_scratch = RemapScratch::default();
            let (fw_s, fh_s) = if s_scale != 1.0 {
                ((frame_w as f64 * s_scale).round() as usize, (frame_h as f64 * s_scale).round() as usize)
            } else {
                (frame_w, frame_h)
            };

            for &f in slice {
                let in_bg = holes && top_for_bg.contains(&f);
                if apq.used_alignment_points[f].is_empty() && !in_bg {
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
                    frame_scaled_buf = astrot_cv::ocv::resize_linear_channels_f32(&frame_f32, frame_w, frame_h, num_layers, fw_s, fh_s);
                    &frame_scaled_buf
                } else {
                    &frame_f32
                };
                let dy = offsets[f].dy.round() as i32;
                let dx = offsets[f].dx.round() as i32;

                for u in &apq.used_alignment_points[f] {
                    let a = u.ap;
                    if skip_failed
                        && ap_skip_enabled[a]
                        && let Some(sh) = shifts
                        && sh.success[f * m + a] == 0
                    {
                        continue;
                    }
                    let soff = (f * m + a) * 2;
                    let (mut shift_y, mut shift_x) = match shifts {
                        Some(s) => (s.shifts[soff], s.shifts[soff + 1]),
                        None => (0.0, 0.0),
                    };
                    if let Some(sh) = shifts
                        && sh.success[f * m + a] == 0
                        && shift_y == offsets[f].dy - f64::from(dy)
                        && shift_x == offsets[f].dx - f64::from(dx)
                    {
                        interpolated_shift(f, a, &mut shift_y, &mut shift_x);
                    }
                    let p = patch_scaled[a];
                    let bw = (p[3] - p[2]).max(0) as usize;
                    let buf = &mut local_bufs[a];
                    let mut pb = RemapBorder::default();
                    stack_remap_subpixel_with_scratch(
                        frame_scaled,
                        fw_s,
                        fh_s,
                        num_layers,
                        buf,
                        bw,
                        (offsets[f].dy - shift_y) * s_scale,
                        (offsets[f].dx - shift_x) * s_scale,
                        p[0],
                        p[1],
                        p[2],
                        p[3],
                        &mut pb,
                        u.weight,
                        &mut remap_scratch,
                    );
                    let e = patch_ext[a];
                    local_border.y_low = local_border.y_low.max(pb.y_low - e[0]);
                    local_border.y_high = local_border.y_high.max(pb.y_high - e[1]);
                    local_border.x_low = local_border.x_low.max(pb.x_low - e[2]);
                    local_border.x_high = local_border.x_high.max(pb.x_high - e[3]);
                }

                if in_bg {
                    if !bg_patches.is_empty() {
                        for bp in bg_patches {
                            blit_add(
                                &frame_f32,
                                frame_w,
                                frame_h,
                                num_layers,
                                &mut local_bg,
                                dim_x,
                                dim_y,
                                bp[0],
                                bp[1],
                                bp[2],
                                bp[3],
                                dy,
                                dx,
                            );
                        }
                    } else {
                        blit_add(
                            &frame_f32,
                            frame_w,
                            frame_h,
                            num_layers,
                            &mut local_bg,
                            dim_x,
                            dim_y,
                            0,
                            dim_y as i32,
                            0,
                            dim_x as i32,
                            dy,
                            dx,
                        );
                    }
                }
            }
            (local_bufs, local_bg, local_border)
        })
    };

    if work.len() < 4 {
        let (bufs, bg, brd) = worker(&work);
        out.state.stacking_buffers = bufs;
        if holes {
            out.state.averaged_background = bg;
        }
        out.border = brd;
    } else {
        let shares: Vec<&[usize]> = work.chunks(work.len().div_ceil(SHARES)).collect();
        in_shares(
            &shares,
            |frames| worker(frames),
            |(bufs, bg, brd)| {
                crate::parx::simd(|| {
                    for (dst, src) in out.state.stacking_buffers.iter_mut().zip(bufs.iter()) {
                        for (d, &s) in dst.iter_mut().zip(src.iter()) {
                            *d += s;
                        }
                    }
                    if holes {
                        for (d, &s) in out.state.averaged_background.iter_mut().zip(bg.iter()) {
                            *d += s;
                        }
                    }
                });
                out.border.y_low = out.border.y_low.max(brd.y_low);
                out.border.y_high = out.border.y_high.max(brd.y_high);
                out.border.x_low = out.border.x_low.max(brd.x_low);
                out.border.x_high = out.border.x_high.max(brd.x_high);
            },
        );
    }

    if holes {
        if s_scale != 1.0 {
            out.state.averaged_background = astrot_cv::ocv::resize_cubic_channels_f32(
                &out.state.averaged_background,
                out.state.dim_x,
                out.state.dim_y,
                num_layers,
                out.state.dim_x_scaled,
                out.state.dim_y_scaled,
            );
        }
        let sc = 1.0f32 / apq.stack_size.max(1) as f32;
        crate::parx::each_mut(&mut out.state.averaged_background[..], |v| *v *= sc);
    }
    out
}

/// Accumulate `src[y + shift_y, x + shift_x]` into `dst[y, x]` for `(y, x)` in
/// `[dst_y0..dst_y1, dst_x0..dst_x1]`, clamped to both `dst` and `src`.
#[allow(clippy::too_many_arguments)]
#[inline]
fn blit_add(
    src: &[f32],
    src_w: usize,
    src_h: usize,
    num_layers: usize,
    dst: &mut [f32],
    dst_w: usize,
    dst_h: usize,
    dst_y0: i32,
    dst_y1: i32,
    dst_x0: i32,
    dst_x1: i32,
    shift_y: i32,
    shift_x: i32,
) {
    let y0 = dst_y0.max(0).max(-shift_y);
    let y1 = dst_y1.min(dst_h as i32).min(src_h as i32 - shift_y);
    let x0 = dst_x0.max(0).max(-shift_x);
    let x1 = dst_x1.min(dst_w as i32).min(src_w as i32 - shift_x);
    if y0 >= y1 || x0 >= x1 {
        return;
    }
    let row_elems = (x1 - x0) as usize * num_layers;
    let src_x0 = (x0 + shift_x) as usize * num_layers;
    let dst_x0_off = x0 as usize * num_layers;
    let src_stride = src_w * num_layers;
    let dst_stride = dst_w * num_layers;
    for dyi in y0..y1 {
        let sy = (dyi + shift_y) as usize;
        let s_off = sy * src_stride + src_x0;
        let d_off = dyi as usize * dst_stride + dst_x0_off;
        let s_row = &src[s_off..s_off + row_elems];
        let d_row = &mut dst[d_off..d_off + row_elems];
        for (d, &v) in d_row.iter_mut().zip(s_row.iter()) {
            *d += v;
        }
    }
}

/// DC equalisation helpers.
pub fn dc_signal_floor(cfg: &MppConfig) -> f64 {
    f64::from(cfg.alignment_points_brightness_threshold) * cfg.threshold_scale()
}

pub fn dc_gray_planes(buf: &[f32], w: usize, h: usize, c: usize) -> Vec<f32> {
    let mut g = vec![0f32; w * h];
    if c == 1 {
        g.copy_from_slice(buf);
        return g;
    }
    crate::parx::each_mut_enum(&mut g[..w * h], |i, g_at| {
        let mut s = 0.0f32;
        for ch in 0..c {
            s += buf[i * c + ch];
        }
        (*g_at) = s / c as f32;
    });
    g
}

pub fn dc_signal_ramp_f32(gray: &[f32], lo: f64) -> Vec<f32> {
    crate::parx::map_collect(gray, |&v| ((f64::from(v) - lo) / lo).clamp(0.0, 1.0) as f32)
}

fn dc_band_masks(gray: &[f32], lo: f64) -> (Vec<f32>, Vec<f32>) {
    let hi: Vec<f32> = crate::parx::map_collect(gray, |&v| ((f64::from(v) / (3.0 * lo)) - 1.0).clamp(0.0, 1.0) as f32);
    let rise: Vec<f32> = crate::parx::map_collect(gray, |&v| ((f64::from(v) * 2.0 / lo) - 2.0).clamp(0.0, 1.0) as f32);
    let midv: Vec<f32> = rise.iter().zip(hi.iter()).map(|(&r, &h)| r * (1.0 - h)).collect();
    (midv, hi)
}

#[derive(Debug, Clone, Copy)]
struct DcEdge {
    b: usize,
    n: f64,
    d: [f64; 3],
}

#[allow(clippy::needless_range_loop)] // the loop walks a numeric kernel by index
fn dc_solve_graph(nbrs: &mut [Vec<DcEdge>], m: usize, c: usize) -> Vec<[f64; 3]> {
    let mut delta = vec![[0.0f64; 3]; m];
    let gauss_seidel = |nbrs: &[Vec<DcEdge>], delta: &mut [[f64; 3]]| {
        for _ in 0..32 {
            for a in 0..m {
                if nbrs[a].is_empty() {
                    continue;
                }
                let mut acc = [0.0f64; 3];
                let mut nsum = 0.0f64;
                for e in &nbrs[a] {
                    for ch in 0..c {
                        acc[ch] += (delta[e.b][ch] - e.d[ch]) * e.n;
                    }
                    nsum += e.n;
                }
                if nsum > 0.0 {
                    for ch in 0..c {
                        delta[a][ch] = acc[ch] / nsum;
                    }
                }
            }
        }
    };
    gauss_seidel(nbrs, &mut delta);

    let mut flagged = vec![false; m];
    let enough = true;
    let mut _round = 0;
    while enough && _round < 2 {
        _round += 1;
        let mut med = [0.0f64; 3];
        let mut mad = [0.0f64; 3];
        let mut vals: Vec<f64> = Vec::new();
        let mut local_enough = true;
        for ch in 0..c {
            vals.clear();
            for a in 0..m {
                if !nbrs[a].is_empty() {
                    vals.push(delta[a][ch]);
                }
            }
            if vals.len() < 4 {
                local_enough = false;
                break;
            }
            let midpoint = |v: &mut Vec<f64>| {
                let h = v.len() / 2;
                v.select_nth_unstable_by(h, |a, b| crate::parx::cmp_nan_last(a, b));
                v[h]
            };
            let mut vcopy = vals.clone();
            med[ch] = midpoint(&mut vcopy);
            crate::parx::each_mut(&mut (vals)[..], |v| {
                *v = (*v - med[ch]).abs();
            });
            mad[ch] = midpoint(&mut vals);
        }
        if !local_enough {
            break;
        }
        let mut newly = 0;
        for a in 0..m {
            if flagged[a] || nbrs[a].is_empty() {
                continue;
            }
            for ch in 0..c {
                if mad[ch] > 1e-9 && (delta[a][ch] - med[ch]).abs() > 6.0 * mad[ch] {
                    flagged[a] = true;
                    newly += 1;
                    break;
                }
            }
        }
        if newly == 0 {
            break;
        }
        for a in 0..m {
            for e in &mut nbrs[a] {
                if flagged[a] || flagged[e.b] {
                    e.d = [0.0; 3];
                }
            }
        }
        gauss_seidel(nbrs, &mut delta);
    }

    let mut mean = [0.0f64; 3];
    let mut connected = 0usize;
    for a in 0..m {
        if nbrs[a].is_empty() {
            continue;
        }
        for ch in 0..c {
            mean[ch] += delta[a][ch];
        }
        connected += 1;
    }
    if connected > 0 {
        for ch in 0..c {
            mean[ch] /= connected as f64;
        }
        for a in 0..m {
            if nbrs[a].is_empty() {
                continue;
            }
            for ch in 0..c {
                delta[a][ch] -= mean[ch];
            }
        }
    }
    delta
}

/// `stack_solve_ap_dc_offsets`.
#[derive(Debug)]
pub struct ApDcOffsets {
    pub hi: Vec<[f64; 3]>,
    pub mid: Vec<[f64; 3]>,
}

pub fn stack_solve_ap_dc_offsets(state: &StackState, cfg: &MppConfig) -> ApDcOffsets {
    let m = state.stacking_buffers.len();
    let mut out = ApDcOffsets { hi: vec![[0.0; 3]; m], mid: vec![[0.0; 3]; m] };
    if m < 2 || state.ap_frame_counts.len() != m {
        return out;
    }
    let lo = dc_signal_floor(cfg);
    let c_ch = state.num_layers;
    let mut nbrs_hi: Vec<Vec<DcEdge>> = vec![Vec::new(); m];
    let mut nbrs_mid: Vec<Vec<DcEdge>> = vec![Vec::new(); m];
    for a in 0..m {
        let pa = state.patch_scaled[a];
        let ca = f64::from(state.ap_frame_counts[a]);
        if ca <= 0.0 {
            continue;
        }
        for b in a + 1..m {
            let cb = f64::from(state.ap_frame_counts[b]);
            if cb <= 0.0 {
                continue;
            }
            let pb = state.patch_scaled[b];
            let y0 = pa[0].max(pb[0]);
            let y1 = pa[1].min(pb[1]);
            let x0 = pa[2].max(pb[2]);
            let x1 = pa[3].min(pb[3]);
            if y1 <= y0 || x1 <= x0 {
                continue;
            }
            let (hh, ww) = ((y1 - y0) as usize, (x1 - x0) as usize);
            let wa = state.weights_w[a];
            let wb = state.weights_w[b];
            let iy0a = (y0 - pa[0]) as usize;
            let ix0a = (x0 - pa[2]) as usize;
            let iy0b = (y0 - pb[0]) as usize;
            let ix0b = (x0 - pb[2]) as usize;
            if lo <= 0.0 {
                let n = (hh * ww) as f64;
                let mut sum_a = [0.0f64; 3];
                let mut sum_b = [0.0f64; 3];
                for y in 0..hh {
                    for x in 0..ww {
                        for ch in 0..c_ch {
                            sum_a[ch] += f64::from(state.stacking_buffers[a][((iy0a + y) * wa + ix0a + x) * c_ch + ch]);
                            sum_b[ch] += f64::from(state.stacking_buffers[b][((iy0b + y) * wb + ix0b + x) * c_ch + ch]);
                        }
                    }
                }
                let mut d = [0.0f64; 3];
                for ch in 0..c_ch {
                    d[ch] = sum_a[ch] / (ca * n) - sum_b[ch] / (cb * n);
                }
                nbrs_hi[a].push(DcEdge { b, n, d });
                let dneg = [-d[0], -d[1], -d[2]];
                nbrs_hi[b].push(DcEdge { b: a, n, d: dneg });
                continue;
            }
            // Band-weighted measurement with gradient regression.
            let va: Vec<f32> = {
                let mut v = vec![0f32; hh * ww * c_ch];
                crate::parx::chunks_mut_enum(&mut (v)[..], ww * c_ch, |y, row_out| {
                    if y >= hh {
                        return;
                    }
                    for x in 0..ww {
                        for ch in 0..c_ch {
                            row_out[x * c_ch + ch] = state.stacking_buffers[a][((iy0a + y) * wa + ix0a + x) * c_ch + ch] / ca as f32;
                        }
                    }
                });
                v
            };
            let vb: Vec<f32> = {
                let mut v = vec![0f32; hh * ww * c_ch];
                crate::parx::chunks_mut_enum(&mut (v)[..], ww * c_ch, |y, row_out| {
                    if y >= hh {
                        return;
                    }
                    for x in 0..ww {
                        for ch in 0..c_ch {
                            row_out[x * c_ch + ch] = state.stacking_buffers[b][((iy0b + y) * wb + ix0b + x) * c_ch + ch] / cb as f32;
                        }
                    }
                });
                v
            };
            let ga = dc_gray_planes(&va, ww, hh, c_ch);
            let gb = dc_gray_planes(&vb, ww, hh, c_ch);
            let vm: Vec<f32> = ga.iter().zip(gb.iter()).map(|(&p, &q)| 0.5 * (p + q)).collect();
            let (s_mid, s_hi) = dc_band_masks(&vm, lo);
            // Sobel 3x3 /8 on vm.
            let (gx, gy) = astrot_cv::ocv::sobel_3x3_xy_32f(&vm, ww, hh);
            let tau = 0.5 * cfg.threshold_scale();
            let tau2 = tau * tau;
            let flat: Vec<f32> = gx
                .iter()
                .zip(gy.iter())
                .map(|(&px, &py)| (tau2 / (f64::from(px) * f64::from(px) + f64::from(py) * f64::from(py) + tau2)) as f32)
                .collect();
            let band_edge = |mask: &[f32], nbrs: &mut [Vec<DcEdge>]| {
                let s: Vec<f64> = mask.iter().zip(flat.iter()).map(|(&mm, &ff)| f64::from(mm) * f64::from(ff)).collect();
                let n: f64 = s.iter().sum();
                if n < 1.0 {
                    return;
                }
                let sgx: Vec<f64> = s.iter().zip(gx.iter()).map(|(&si, &g)| si * f64::from(g)).collect();
                let sgy: Vec<f64> = s.iter().zip(gy.iter()).map(|(&si, &g)| si * f64::from(g)).collect();
                let a00 = n;
                let a01: f64 = sgx.iter().sum();
                let a02: f64 = sgy.iter().sum();
                let a11: f64 = sgx.iter().zip(gx.iter()).map(|(&s_, &g)| s_ * f64::from(g)).sum();
                let a12: f64 = sgx.iter().zip(gy.iter()).map(|(&s_, &g)| s_ * f64::from(g)).sum();
                let a22: f64 = sgy.iter().zip(gy.iter()).map(|(&s_, &g)| s_ * f64::from(g)).sum();
                let mut d = [0.0f64; 3];
                for ch in 0..c_ch {
                    let rhs0: f64 = s.iter().enumerate().map(|(i, &si)| si * f64::from(va[i * c_ch + ch] - vb[i * c_ch + ch])).sum();
                    let rhs1: f64 = sgx.iter().enumerate().map(|(i, &si)| si * f64::from(va[i * c_ch + ch] - vb[i * c_ch + ch])).sum();
                    let rhs2: f64 = sgy.iter().enumerate().map(|(i, &si)| si * f64::from(va[i * c_ch + ch] - vb[i * c_ch + ch])).sum();
                    // Solve normal equations via SVD-free path: the engine uses
                    // cv::solve(DECOMP_SVD). For a symmetric 3x3 the SVD
                    // solution is the least-squares solution; pseudo-inverse
                    // via normal equations on an already normal system is
                    // just solving A·sol = rhs directly.
                    let sol = solve3_svd(&[a00, a01, a02, a01, a11, a12, a02, a12, a22], &[rhs0, rhs1, rhs2]);
                    d[ch] = sol[0];
                }
                nbrs[a].push(DcEdge { b, n, d });
                let dneg = [-d[0], -d[1], -d[2]];
                nbrs[b].push(DcEdge { b: a, n, d: dneg });
            };
            band_edge(&s_hi, &mut nbrs_hi);
            band_edge(&s_mid, &mut nbrs_mid);
        }
    }
    out.hi = dc_solve_graph(&mut nbrs_hi, m, c_ch);
    out.mid = dc_solve_graph(&mut nbrs_mid, m, c_ch);
    out
}

/// Jacobi-free 3x3 solve (SVD equivalent for well-conditioned symmetric
/// matrices: cv::solve DECOMP_SVD on a square system equals the exact solve).
#[allow(clippy::needless_range_loop)] // the loop walks a numeric kernel by index
fn solve3_svd(a: &[f64; 9], rhs: &[f64; 3]) -> [f64; 3] {
    // Gaussian elimination with partial pivoting; on singular systems the
    // residual stays, matching DECOMP_SVD's minimum-norm least-squares only
    // approximately - the systems here are diagonally dominant by design.
    let mut m = [[a[0], a[1], a[2], rhs[0]], [a[3], a[4], a[5], rhs[1]], [a[6], a[7], a[8], rhs[2]]];
    for col in 0..3 {
        let mut piv = col;
        for r in col + 1..3 {
            if m[r][col].abs() > m[piv][col].abs() {
                piv = r;
            }
        }
        if m[piv][col].abs() < 1e-12 {
            return [0.0; 3];
        }
        if piv != col {
            m.swap(piv, col);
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
        p[r] = if m[r][r].abs() > 1e-12 { s / m[r][r] } else { 0.0 };
    }
    p
}

/// `stack_merge_alignment_point_buffers`: produce the final u16 image.
#[allow(clippy::needless_range_loop)] // the loop walks a numeric kernel by index
pub fn stack_merge_alignment_point_buffers(
    state: &StackState,
    border: &RemapBorder,
    aps: &MppAps,
    cfg: &MppConfig,
) -> (Vec<u16>, usize, usize, usize) {
    let c_ch = state.num_layers;
    let sw_dim = (state.dim_y_scaled, state.dim_x_scaled);
    let mut buf = vec![0f32; sw_dim.0 * sw_dim.1 * c_ch];
    let dc = stack_solve_ap_dc_offsets(state, cfg);
    let mut max_hi = 0.0f64;
    let mut max_mid = 0.0f64;
    for a in 0..dc.hi.len() {
        for ch in 0..c_ch {
            max_hi = max_hi.max(dc.hi[a][ch].abs());
            max_mid = max_mid.max(dc.mid[a][ch].abs());
        }
    }

    let mut corr_hi = if max_hi > 0.0 { vec![0f32; sw_dim.0 * sw_dim.1 * c_ch] } else { Vec::new() };
    let mut corr_mid = if max_mid > 0.0 { vec![0f32; sw_dim.0 * sw_dim.1 * c_ch] } else { Vec::new() };

    crate::parx::simd(|| {
        for a in 0..aps.records.len() {
            let p = state.patch_scaled[a];
            let (hh, ww) = ((p[1] - p[0]).max(0) as usize, (p[3] - p[2]).max(0) as usize);
            let apw = state.weights_w[a];
            for y in 0..hh {
                let gy = (p[0] as usize) + y;
                if gy >= state.dim_y_scaled {
                    continue;
                }
                for x in 0..ww {
                    let gx = (p[2] as usize) + x;
                    if gx >= state.dim_x_scaled {
                        continue;
                    }
                    let wy = state.weights_yx[a][y * apw + x];
                    for ch in 0..c_ch {
                        let v = state.stacking_buffers[a][(y * apw + x) * c_ch + ch] * wy;
                        buf[(gy * state.dim_x_scaled + gx) * c_ch + ch] += v;
                    }
                }
            }
            if a >= state.ap_frame_counts.len() {
                continue;
            }
            let cnt = f64::from(state.ap_frame_counts[a]);
            for (corr, delta) in [(&mut corr_hi, dc.hi[a]), (&mut corr_mid, dc.mid[a])] {
                if corr.is_empty() {
                    continue;
                }
                let term = [delta[0] * cnt, delta[1] * cnt, delta[2] * cnt];
                if term[0].abs() + term[1].abs() + term[2].abs() <= 0.0 {
                    continue;
                }
                for y in 0..hh {
                    let gy = (p[0] as usize) + y;
                    if gy >= state.dim_y_scaled {
                        continue;
                    }
                    for x in 0..ww {
                        let gx = (p[2] as usize) + x;
                        if gx >= state.dim_x_scaled {
                            continue;
                        }
                        let wy = state.weights_yx[a][y * apw + x];
                        for ch in 0..c_ch {
                            corr[(gy * state.dim_x_scaled + gx) * c_ch + ch] += term[ch] as f32 * wy;
                        }
                    }
                }
            }
        }
    });

    // buf /= sum_single_frame_weights (broadcast channels); guard holes against 0/0 = NaN.
    crate::parx::chunks_mut_enum(&mut buf[..], c_ch, |i, px_out| {
        let w = state.sum_single_frame_weights[i].max(1e-30);
        for ch in 0..c_ch {
            px_out[ch] /= w;
        }
    });

    if !corr_hi.is_empty() || !corr_mid.is_empty() {
        let lo = dc_signal_floor(cfg);
        let (s_mid, s_hi) = if lo > 0.0 {
            let g = dc_gray_planes(&buf, state.dim_x_scaled, state.dim_y_scaled, c_ch);
            dc_band_masks(&g, lo)
        } else {
            (Vec::new(), Vec::new())
        };
        for (corr, mask) in [(&mut corr_hi, &s_hi), (&mut corr_mid, &s_mid)] {
            if corr.is_empty() {
                continue;
            }
            crate::parx::chunks_mut_enum(&mut corr[..], c_ch, |i, px_out| {
                let w = state.sum_single_frame_weights[i].max(1e-30);
                for ch in 0..c_ch {
                    px_out[ch] /= w;
                }
            });
            if !mask.is_empty() {
                crate::parx::chunks_mut_enum(&mut corr[..], c_ch, |i, px_out| {
                    let m = mask[i];
                    for ch in 0..c_ch {
                        px_out[ch] *= m;
                    }
                });
            }
            crate::parx::each_mut_enum(&mut buf[..corr.len()], |i, buf_at| {
                (*buf_at) += corr[i];
            });
        }
    }

    // Background blend with the smoothstep-then-brightness-aware boost.
    if state.number_stacking_holes > 0 {
        let denom = (cfg.stack_frames_background_blend_threshold * state.stack_size as f64) as f32;
        let mut fg: Vec<f32> = crate::parx::map_collect(&state.sum_single_frame_weights[..], |&w| (w / denom).clamp(0.0, 1.0));
        let lo = dc_signal_floor(cfg);
        if lo > 0.0 {
            let cov: Vec<f32> = crate::parx::map_collect(&state.sum_single_frame_weights[..], |&w| (w * 10.0 / denom).clamp(0.0, 1.0));
            let g = dc_gray_planes(&buf, state.dim_x_scaled, state.dim_y_scaled, c_ch);
            let s = dc_signal_ramp_f32(&g, lo);
            for i in 0..fg.len() {
                let sv = s[i].min(cov[i]);
                if sv > fg[i] {
                    fg[i] = sv;
                }
            }
        }
        for i in 0..sw_dim.0 * sw_dim.1 {
            for ch in 0..c_ch {
                let idx = i * c_ch + ch;
                let diff = buf[idx];
                let bg = state.averaged_background[idx];
                buf[idx] = bg + (diff - bg) * fg[i];
            }
        }
    }

    // Border trim.
    let trim_y_lo = border.y_low.max(0) as usize;
    let trim_y_hi = sw_dim.0.saturating_sub(border.y_high.max(0) as usize);
    let trim_x_lo = border.x_low.max(0) as usize;
    let trim_x_hi = sw_dim.1.saturating_sub(border.x_high.max(0) as usize);
    let (ow, oh) = (trim_x_hi.saturating_sub(trim_x_lo), trim_y_hi.saturating_sub(trim_y_lo));
    let mut trimmed = vec![0f32; oh * ow * c_ch];
    crate::parx::chunks_mut_enum(&mut (trimmed)[..], ow * c_ch, |y, row_out| {
        if y >= oh {
            return;
        }
        let sy = trim_y_lo + y;
        for x in 0..ow {
            let sx = trim_x_lo + x;
            for ch in 0..c_ch {
                row_out[x * c_ch + ch] = buf[(sy * state.dim_x_scaled + sx) * c_ch + ch];
            }
        }
    });

    // Normalise to [0,1] then to u16 - skimage img_as_uint (floor(x·65535 + 0.5)).
    let in_max = if cfg.bitdepth == 8 { 255.0 } else { 65535.0 };
    let mut out = vec![0u16; oh * ow * c_ch];
    crate::parx::each_mut_zip(&mut (out)[..], &(trimmed)[..], |o, &v| {
        let nv = (f64::from(v) / in_max).clamp(0.0, 1.0);
        let val = (nv * 65535.0 + 0.5).floor();
        *o = val.clamp(0.0, 65535.0) as u16;
    });
    (out, ow, oh, c_ch)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shares are the same, and are added in the same order, with any number of cores.
    #[test]
    fn the_shares_are_added_in_order_with_any_cores() {
        let frames: Vec<f32> = (0..SHARES).map(|i| 1.0 / (3 + 7 * i) as f32).collect();
        let total = || {
            let (mut sum, mut order) = (0f32, Vec::new());
            in_shares(
                &frames,
                |f| *f,
                |f| {
                    sum += f;
                    order.push(f);
                },
            );
            (sum.to_bits(), order)
        };
        let whole = total();
        assert_eq!(whole.1, frames);
        for cores in [1, 2, 5] {
            assert_eq!(astrot_core::host::with_cores(cores, total), whole, "{cores} cores");
        }
    }

    #[test]
    fn blit_add_places_shifted_background_patch_at_destination_rect() {
        // Source 6x6 where src[y, x] = 100 * y + x.
        let (sw, sh) = (6usize, 6usize);
        let src: Vec<f32> = (0..sh * sw).map(|i| (100 * (i / sw) + (i % sw)) as f32).collect();
        let (dw, dh) = (6usize, 6usize);
        let mut dst = vec![0.0f32; dh * dw];
        // Destination patch y in [2..5), x in [3..6), with shift (dy=1, dx=-2).
        // Each dst[y, x] must receive src[y + 1, x - 2].
        blit_add(&src, sw, sh, 1, &mut dst, dw, dh, 2, 5, 3, 6, 1, -2);
        for y in 0..dh {
            for x in 0..dw {
                let got = dst[y * dw + x];
                let expected = if (2..5).contains(&y) && (3..6).contains(&x) { src[(y + 1) * sw + (x - 2)] } else { 0.0 };
                assert_eq!(got, expected, "mismatch at ({y},{x})");
            }
        }
    }

    #[test]
    fn stack_merge_fills_zero_weight_holes_from_averaged_background() {
        let cfg = MppConfig::default();
        let aps = MppAps::default();
        let (dw, dh) = (4usize, 4usize);
        let state = StackState {
            dim_x: dw,
            dim_y: dh,
            dim_x_scaled: dw,
            dim_y_scaled: dh,
            num_layers: 1,
            stack_size: 4,
            number_stacking_holes: dw * dh,
            sum_single_frame_weights: vec![0.0f32; dw * dh],
            averaged_background: vec![12345.0f32; dw * dh],
            ..Default::default()
        };
        let (out, ow, oh, ch) = stack_merge_alignment_point_buffers(&state, &RemapBorder::default(), &aps, &cfg);
        assert_eq!((ow, oh, ch), (dw, dh, 1));
        assert!(out.iter().all(|&v| v == 12345), "expected hole fill 12345, got {out:?}");
    }
}
