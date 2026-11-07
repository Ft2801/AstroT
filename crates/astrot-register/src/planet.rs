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
// This file is derived from or incorporates code from Seti Astro Suite Pro
// (https://github.com/setiastro/setiastrosuitepro), Copyright (C) Franklin
// Marek, licensed under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! Lucky imaging stack of a planetary capture: every frame is scored, the best one becomes the
//! reference, each frame is centred on the disc, refined on the edges of the image and warped by
//! the shifts measured at a grid of alignment points, then the best share of the frames is added
//! up weighted by its score.

use astrot_cv::fops;
use astrot_cv::phasecorr;
use astrot_cv::smooth::gaussian_blur_32f;
use astrot_cv::warp::{remap_linear_replicate, warp_affine_linear_replicate};
use rayon::prelude::*;

/// One frame in `[0, 1]`: `channels` interleaved samples per pixel, first row on top.
#[derive(Debug, Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub data: Vec<f32>,
}

/// The settings of the stack.
#[derive(Debug, Clone)]
pub struct PlanetConfig {
    /// Share of the frames that enter the stack, percent.
    pub keep_percent: f64,
    pub ap_size: usize,
    pub ap_spacing: usize,
    pub ap_min_mean: f32,
    /// Follow the surface (Moon, Sun, close-ups) instead of the centre of a disc.
    pub surface: bool,
    /// Brightness above which a smoothed pixel belongs to the disc.
    pub disc_threshold: f32,
    /// Centre the disc in the frame instead of where it is on the reference.
    pub center_on_planet: bool,
}

impl Default for PlanetConfig {
    fn default() -> Self {
        Self {
            keep_percent: 20.0,
            ap_size: 64,
            ap_spacing: 48,
            ap_min_mean: 0.03,
            surface: false,
            disc_threshold: 0.05,
            center_on_planet: false,
        }
    }
}

/// What the analysis of the frames leaves for the stack.
#[derive(Debug, Clone)]
pub struct Analysis {
    pub quality: Vec<f32>,
    pub dx: Vec<f32>,
    pub dy: Vec<f32>,
    pub conf: Vec<f32>,
    pub order: Vec<usize>,
    pub reference: Frame,
    pub ap_centers: Vec<(usize, usize)>,
}

/// Mono from a frame, with the weights of the luminance.
pub fn to_mono(f: &Frame) -> Vec<f32> {
    if f.channels == 1 {
        return f.data.clone();
    }
    f.data.chunks_exact(f.channels).map(|p| 0.2126f32 * p[0] + 0.7152f32 * p[1] + 0.0722f32 * p[2]).collect()
}

/// The size the score is measured at: the long side of a frame stops at 512 pixels.
fn shrunk_for_score(w: usize, h: usize) -> Option<(usize, usize)> {
    const MAX_DIM: usize = 512;
    if w.max(h) <= MAX_DIM {
        return None;
    }
    let scale = MAX_DIM as f64 / w.max(h) as f64;
    let side = |v: usize| (py_round(v as f64 * scale) as usize).max(2);
    Some((side(w), side(h)))
}

/// The score of a mono frame: sharpness inside the disc and how much structure it holds.
pub fn quality_score(m: &[f32], w: usize, h: usize) -> f64 {
    let n_sig = m.iter().filter(|v| **v > 0.05f32).count();
    if n_sig < 16 {
        let gx: Vec<f32> = (0..h).flat_map(|y| (1..w).map(move |x| (y, x))).map(|(y, x)| (m[y * w + x] - m[y * w + x - 1]).abs()).collect();
        let gy: Vec<f32> = (w..w * h).map(|i| (m[i] - m[i - w]).abs()).collect();
        return f64::from(fops::np_mean(&gx)) + f64::from(fops::np_mean(&gy));
    }
    let mut lap = vec![0f32; w * h];
    fops::laplacian5(m, w, h, &mut lap);
    let lap_sig: Vec<f32> = lap.iter().zip(m).filter(|(_, v)| **v > 0.05f32).map(|(l, _)| *l).collect();
    let sharpness = f64::from(fops::np_var(&lap_sig));
    let (mut gx, mut gy, mut mag) = (vec![0f32; w * h], vec![0f32; w * h], vec![0f32; w * h]);
    fops::sobel3(m, w, h, true, &mut gx);
    fops::sobel3(m, w, h, false, &mut gy);
    fops::magnitude(&gx, &gy, &mut mag);
    let gmag: Vec<f32> = mag.iter().zip(m).filter(|(_, v)| **v > 0.05f32).map(|(g, _)| *g).collect();
    // The 75th percentile only decides whether the frame has any gradient at all.
    let mut sorted = gmag.clone();
    sorted.sort_by(f32::total_cmp);
    let pos = 0.75 * (sorted.len() - 1) as f64;
    let (lo, frac) = (pos.floor() as usize, pos - pos.floor());
    let p75 = f64::from(sorted[lo]) + frac * f64::from(sorted[(lo + 1).min(sorted.len() - 1)] - sorted[lo]);
    let richness = if p75 < 1e-9 {
        0.0
    } else {
        let peak = f64::from(sorted[sorted.len() - 1]);
        f64::from(fops::np_mean(&gmag)) / peak.max(1e-9)
    };
    let sharpness_log = (sharpness * 1e4).ln_1p();
    0.70 * sharpness_log + 0.30 * richness
}

/// `(cx, cy, confidence)`: the centre of the pixels above the threshold on the smoothed frame.
fn disc_center(m: &[f32], w: usize, h: usize, threshold: f32) -> (f64, f64, f64) {
    let mut g = vec![0f32; w * h];
    gaussian_blur_32f(m, &mut g, w, h, 1.5);
    let (mut sx, mut sy, mut n) = (0f64, 0f64, 0usize);
    for y in 0..h {
        for x in 0..w {
            if g[y * w + x] >= threshold {
                sx += x as f64;
                sy += y as f64;
                n += 1;
            }
        }
    }
    if n < 4 {
        let mut best = 0usize;
        for (i, v) in g.iter().enumerate() {
            if *v > g[best] {
                best = i;
            }
        }
        return ((best % w) as f64, (best / w) as f64, 0.1);
    }
    (sx / n as f64, sy / n as f64, (n as f64 / (w * h).max(1) as f64).clamp(0.0, 1.0))
}

/// Shifts a frame by `(dx, dy)`; an irrelevant shift leaves it as it is.
pub fn shift_image(data: &[f32], w: usize, h: usize, cn: usize, dx: f64, dy: f64) -> Option<Vec<f32>> {
    if dx.abs() < 1e-6 && dy.abs() < 1e-6 {
        return None;
    }
    // the matrix goes through single precision before the warp reads it
    let m = [1.0, 0.0, f64::from(dx as f32), 0.0, 1.0, f64::from(dy as f32)];
    let mut out = vec![0f32; w * h * cn];
    warp_affine_linear_replicate(data, w, h, cn, &m, &mut out);
    Some(out)
}

/// The edge image of the refinement, centred and scaled.
fn grad_img(m: &[f32], w: usize, h: usize) -> Vec<f32> {
    let (mut gx, mut gy, mut g) = (vec![0f32; w * h], vec![0f32; w * h], vec![0f32; w * h]);
    fops::sobel3(m, w, h, true, &mut gx);
    fops::sobel3(m, w, h, false, &mut gy);
    fops::magnitude(&gx, &gy, &mut g);
    let mean = fops::np_mean(&g);
    for v in g.iter_mut() {
        *v -= mean;
    }
    let s = (f64::from(fops::np_var(&g).sqrt()) + 1e-6) as f32;
    for v in g.iter_mut() {
        *v /= s;
    }
    g
}

/// The central window of the refinement.
#[derive(Clone, Copy)]
struct Crop {
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
}

fn crop_of(w: usize, h: usize) -> Crop {
    let cfx = ((w as f64 * (1.0 - 0.80) * 0.5) as usize).max(8);
    let cfy = ((h as f64 * (1.0 - 0.80) * 0.5) as usize).max(8);
    Crop { x0: cfx, y0: cfy, w: w - 2 * cfx, h: h - 2 * cfy }
}

fn cropped(g: &[f32], stride: usize, c: Crop) -> Vec<f32> {
    let mut out = Vec::with_capacity(c.w * c.h);
    for y in c.y0..c.y0 + c.h {
        out.extend_from_slice(&g[y * stride + c.x0..y * stride + c.x0 + c.w]);
    }
    out
}

/// The mean squared difference of two crops, one displaced by a whole number of pixels.
fn ssd(rgc: &[f32], cgc: &[f32], c: Crop, dx: i32, dy: i32, scratch: &mut Vec<f32>) -> f64 {
    let (w, h) = (c.w as i32, c.h as i32);
    let (x0r, x1r) = (dx.max(0), w.min(w + dx));
    let (y0r, y1r) = (dy.max(0), h.min(h + dy));
    let (x0c, y0c) = ((-dx).max(0), (-dy).max(0));
    scratch.clear();
    for y in 0..(y1r - y0r) {
        let rr = ((y0r + y) * w + x0r) as usize;
        let cc = ((y0c + y) * w + x0c) as usize;
        let len = (x1r - x0r) as usize;
        for (a, b) in rgc[rr..rr + len].iter().zip(&cgc[cc..cc + len]) {
            let d = *a - *b;
            scratch.push(d * d);
        }
    }
    f64::from(fops::np_mean(scratch))
}

fn quad_min_offset(vm: f64, v0: f64, vp: f64) -> f64 {
    let denom = vm - 2.0 * v0 + vp;
    if denom.abs() < 1e-12 {
        return 0.0;
    }
    (0.5 * (vm - vp) / denom).clamp(-0.75, 0.75)
}

/// The refinement around `(dx0, dy0)`: a climb over whole pixels and a parabola for the fraction.
fn refine_shift(rgc: &[f32], cur: &[f32], w: usize, h: usize, c: Crop, dx0: f64, dy0: f64) -> (f64, f64, f64) {
    const RADIUS: i32 = 5;
    let shifted = shift_image(cur, w, h, 1, dx0, dy0);
    let cg0 = grad_img(shifted.as_deref().unwrap_or(cur), w, h);
    let cgc0 = cropped(&cg0, w, c);
    let mut sc = Vec::with_capacity(c.w * c.h);
    let (mut best_dx, mut best_dy) = (0i32, 0i32);
    let mut best = ssd(rgc, &cgc0, c, 0, 0, &mut sc);
    const NEIGH: [(i32, i32); 8] = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (-1, 1), (1, -1), (1, 1)];
    for _ in 0..RADIUS.min(6) {
        let mut improved = false;
        for (sx, sy) in NEIGH {
            let (cx, cy) = (best_dx + sx, best_dy + sy);
            if cx.abs() > RADIUS || cy.abs() > RADIUS {
                continue;
            }
            let v = ssd(rgc, &cgc0, c, cx, cy, &mut sc);
            if v < best {
                best = v;
                best_dx = cx;
                best_dy = cy;
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }
    let mut at = |dx: i32, dy: i32| {
        if dx.abs() <= RADIUS && dy.abs() <= RADIUS { ssd(rgc, &cgc0, c, dx, dy, &mut sc) } else { best }
    };
    let (xm, xp) = (at(best_dx - 1, best_dy), at(best_dx + 1, best_dy));
    let (ym, yp) = (at(best_dx, best_dy - 1), at(best_dx, best_dy + 1));
    let conf = (-best / 0.002f64.max(1e-12)).exp().clamp(0.0, 1.0);
    (f64::from(best_dx) + quad_min_offset(xm, best, xp), f64::from(best_dy) + quad_min_offset(ym, best, yp), conf)
}

/// The grid of alignment points that fall on the disc.
fn place_points(m: &[f32], w: usize, h: usize, size: usize, spacing: usize, min_mean: f32) -> Vec<(usize, usize)> {
    let s = size.max(16);
    let step = spacing.max(4);
    let half = s / 2;
    let mut pts = Vec::new();
    let mut cy = half;
    while cy < (half + 1).max(h.saturating_sub(half)) {
        let y0 = cy - half;
        if y0 + s <= h {
            let mut cx = half;
            while cx < (half + 1).max(w.saturating_sub(half)) {
                let x0 = cx - half;
                if x0 + s <= w && fops::np_mean_window(m, w, x0, y0, s, s) >= min_mean {
                    pts.push((cx, cy));
                }
                cx += step;
            }
        }
        cy += step;
    }
    if pts.is_empty() {
        pts.push((w / 2, h / 2));
    }
    pts
}

fn window(m: &[f32], stride: usize, x0: usize, y0: usize, s: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(s * s);
    for y in y0..y0 + s {
        out.extend_from_slice(&m[y * stride + x0..y * stride + x0 + s]);
    }
    out
}

/// The shift of each alignment point, by phase correlation on the window around it.
pub fn point_shifts(
    ref_m: &[f32],
    cur_m: &[f32],
    w: usize,
    h: usize,
    pts: &[(usize, usize)],
    size: usize,
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let s = size.max(16);
    let half = s / 2;
    let (mut dx, mut dy, mut resp) = (vec![0f32; pts.len()], vec![0f32; pts.len()], vec![0f32; pts.len()]);
    for (j, &(cx, cy)) in pts.iter().enumerate() {
        if cx < half || cy < half || cx - half + s > w || cy - half + s > h {
            continue;
        }
        let (x0, y0) = (cx - half, cy - half);
        let a = window(ref_m, w, x0, y0, s);
        let b = window(cur_m, w, x0, y0, s);
        let (sdx, sdy, r) = phasecorr::phase_correlate(&a, &b, s, s, None);
        dx[j] = sdx as f32;
        dy[j] = sdy as f32;
        resp[j] = r as f32;
    }
    (dx, dy, resp)
}

/// The points whose shift agrees with the others, by distance from the median in units of MAD.
pub fn keep_points(dx: &[f32], dy: &[f32], cf: &[f32]) -> Vec<bool> {
    let good: Vec<usize> = (0..cf.len()).filter(|&i| cf[i] > 0.15f32).collect();
    let mut keep = vec![false; cf.len()];
    if good.is_empty() {
        return keep;
    }
    let dxg: Vec<f32> = good.iter().map(|&i| dx[i]).collect();
    let dyg: Vec<f32> = good.iter().map(|&i| dy[i]).collect();
    let (mx, my) = (fops::np_median(&dxg), fops::np_median(&dyg));
    let rx: Vec<f32> = dxg.iter().map(|v| (*v - mx).abs()).collect();
    let ry: Vec<f32> = dyg.iter().map(|v| (*v - my).abs()).collect();
    let madx = (f64::from(fops::np_median(&rx)) + 1e-6) as f32;
    let mady = (f64::from(fops::np_median(&ry)) + 1e-6) as f32;
    for (k, &i) in good.iter().enumerate() {
        keep[i] = rx[k] / madx < 3.5f32 && ry[k] / mady < 3.5f32;
    }
    keep
}

/// `np.linspace(0, n - 1, count, dtype=float32)`.
fn linspace(n: usize, count: usize) -> Vec<f32> {
    let stop = (n - 1) as f64;
    let step = stop / (count - 1) as f64;
    (0..count).map(|i| if i + 1 == count { stop as f32 } else { (i as f64 * step) as f32 }).collect()
}

/// `round(v)` of Python: half to even.
fn py_round(v: f64) -> f64 {
    let r = v.round();
    if (v - v.trunc()).abs() == 0.5 && r % 2.0 != 0.0 { r - v.signum() } else { r }
}

/// The dense displacement of a frame from the shifts of its points.
pub fn dense_field(w: usize, h: usize, pts: &[(usize, usize)], dx: &[f32], dy: &[f32], cf: &[f32], radius: f64) -> (Vec<f32>, Vec<f32>) {
    const GRID: usize = 32;
    let gh = GRID.max(4);
    let gw = (py_round(GRID as f64 * (w as f64 / h.max(1) as f64)) as usize).max(4);
    let ys = linspace(h, gh);
    let xs = linspace(w, gw);
    let r2 = (radius * radius) as f32;
    let mut dxg = vec![0f32; gh * gw];
    let mut dyg = vec![0f32; gh * gw];
    let good: Vec<usize> = (0..pts.len()).filter(|&i| cf[i].max(0.0) >= 0.15f32).collect();
    for gy in 0..gh {
        for gx in 0..gw {
            let (mut wsum, mut sx, mut sy) = (0f32, 0f32, 0f32);
            for &i in &good {
                let dxp = pts[i].0 as f32 - xs[gx];
                let dyp = pts[i].1 as f32 - ys[gy];
                let d2 = dxp * dxp + dyp * dyp;
                let mut wt = 1.0f32 / d2.max(1.0);
                wt *= cf[i].max(0.0);
                if d2 > r2 {
                    wt = 0.0;
                }
                wsum += wt;
                sx += wt * dx[i];
                sy += wt * dy[i];
            }
            let denom = wsum.max(1e-6f32);
            dxg[gy * gw + gx] = sx / denom;
            dyg[gy * gw + gx] = sy / denom;
        }
    }
    (fops::resize_cubic(&dxg, gw, gh, w, h), fops::resize_cubic(&dyg, gw, gh, w, h))
}

/// The edge-free image the surface tracking correlates: a band of the structure, unit variance,
/// under a window that keeps the borders out.
fn bandpass(m: &[f32], w: usize, h: usize) -> Vec<f32> {
    let (mut lo, mut hi) = (vec![0f32; w * h], vec![0f32; w * h]);
    gaussian_blur_32f(m, &mut lo, w, h, 6.0);
    gaussian_blur_32f(m, &mut hi, w, h, 1.2);
    let mut bp: Vec<f32> = hi.iter().zip(&lo).map(|(a, b)| *a - *b).collect();
    let mean = fops::np_mean(&bp);
    for v in bp.iter_mut() {
        *v -= mean;
    }
    let s = (f64::from(fops::np_var(&bp).sqrt()) + 1e-6) as f32;
    let hann = |n: usize| -> Vec<f32> {
        (0..n)
            .map(|k| {
                let x = (2 * k) as f64 + 1.0 - n as f64;
                (0.5 + 0.5 * (std::f64::consts::PI * x / (n as f64 - 1.0)).cos()) as f32
            })
            .collect()
    };
    let (hy, hx) = (hann(h), hann(w));
    for y in 0..h {
        for x in 0..w {
            let v = bp[y * w + x] / s;
            bp[y * w + x] = v * (hy[y] * hx[x]);
        }
    }
    bp
}

/// One frame ready for the coarse search: halved, then through the band-pass.
fn coarse_image(f: &Frame) -> (Vec<f32>, usize, usize) {
    let m = to_mono(f);
    let (w, h) = ((f.width / 2).max(2), (f.height / 2).max(2));
    let small = fops::resize_area(&m, f.width, f.height, w, h);
    (bandpass(&small, w, h), w, h)
}

/// The template of the surface tracking, cut from the first frame.
struct CoarseRef {
    t: Vec<f32>,
    ts: usize,
    rx0: usize,
    ry0: usize,
    w: usize,
    h: usize,
}

/// The place of the template near the prediction: `(mx, my, dx, dy, confidence)`.
fn match_one(cur: &[f32], c: &CoarseRef, pred: (f64, f64), r: f64) -> (f64, f64, f64, f64, f64) {
    let (w, h, ts) = (c.w as i64, c.h as i64, c.ts as i64);
    let x0 = ((pred.0 - r) as i64).clamp(0, (w - 1).max(0));
    let y0 = ((pred.1 - r) as i64).clamp(0, (h - 1).max(0));
    let x1 = ((pred.0 + r + ts as f64) as i64).min(w);
    let y1 = ((pred.1 + r + ts as f64) as i64).min(h);
    if x1 - x0 < ts || y1 - y0 < ts {
        return (pred.0, pred.1, 0.0, 0.0, 0.0);
    }
    let (ww, wh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut win = Vec::with_capacity(ww * wh);
    for y in y0..y1 {
        let o = (y * w + x0) as usize;
        win.extend_from_slice(&cur[o..o + ww]);
    }
    let (res, rw, _) = phasecorr::match_template_ccoeff_normed(&win, ww, wh, &c.t, c.ts, c.ts);
    let mut best = 0usize;
    for (i, v) in res.iter().enumerate() {
        if *v > res[best] {
            best = i;
        }
    }
    let conf_ncc = f64::from(res[best]).clamp(0.0, 1.0);
    let mx = (x0 + (best % rw) as i64) as f64;
    let my = (y0 + (best / rw) as i64) as f64;
    let mut patch = Vec::with_capacity(c.ts * c.ts);
    let (mi, my_i) = (mx as usize, my as usize);
    for y in my_i..my_i + c.ts {
        patch.extend_from_slice(&cur[y * c.w + mi..y * c.w + mi + c.ts]);
    }
    let (sdx, sdy, resp) = phasecorr::phase_correlate(&c.t, &patch, c.ts, c.ts, None);
    let dx = (c.rx0 as f64 - mx + sdx) * 2.0;
    let dy = (c.ry0 as f64 - my + sdy) * 2.0;
    (mx, my, dx, dy, (0.65 * conf_ncc + 0.35 * resp.clamp(0.0, 1.0)).clamp(0.0, 1.0))
}

/// The drift of every frame against the first one: key frames in sequence, the frames between them
/// in parallel segments, so the search never loses the surface and never drifts.
fn coarse_surface<F>(n: usize, frame: &F) -> Result<Vec<(f32, f32, f32)>, String>
where
    F: Fn(usize) -> Result<Frame, String> + Sync,
{
    const SEARCH: f64 = 96.0;
    const STRIDE: usize = 16;
    let (first, w, h) = coarse_image(&frame(0)?);
    let ts = 256usize.min(w.min(h).saturating_sub(4)).max(64);
    let half = ts / 2;
    let rx0 = (w / 2).saturating_sub(half).min(w.saturating_sub(ts));
    let ry0 = (h / 2).saturating_sub(half).min(h.saturating_sub(ts));
    let mut t = Vec::with_capacity(ts * ts);
    for y in ry0..ry0 + ts {
        t.extend_from_slice(&first[y * w + rx0..y * w + rx0 + ts]);
    }
    let c = CoarseRef { t, ts, rx0, ry0, w, h };
    let mut dx = vec![0f32; n];
    let mut dy = vec![0f32; n];
    let mut cc = vec![0f32; n];
    cc[0] = 1.0;
    // A short capture is simply followed from one frame to the next.
    if n <= STRIDE * 2 {
        let mut out = vec![(0f32, 0f32, 1f32)];
        let mut pred = (rx0 as f64, ry0 as f64);
        for i in 1..n {
            let (cur, _, _) = coarse_image(&frame(i)?);
            let (mx, my, d_x, d_y, conf) = match_one(&cur, &c, pred, SEARCH);
            pred = (mx, my);
            let row = if conf < 0.15 { (out[i - 1].0, out[i - 1].1, conf as f32) } else { (d_x as f32, d_y as f32, conf as f32) };
            out.push(row);
        }
        return Ok(out);
    }
    let boundaries: Vec<usize> = (0..n).step_by(STRIDE).collect();
    let mut start = vec![(rx0 as f64, ry0 as f64); boundaries.len()];
    let mut pred = (rx0 as f64, ry0 as f64);
    for (k, &b) in boundaries.iter().enumerate().skip(1) {
        let (cur, _, _) = coarse_image(&frame(b)?);
        let (mx, my, d_x, d_y, conf) = match_one(&cur, &c, pred, SEARCH * 2.0);
        start[k] = (mx, my);
        pred = (mx, my);
        // At this point the frame before a key frame holds nothing yet.
        dx[b] = if conf < 0.15 { 0.0 } else { d_x as f32 };
        dy[b] = if conf < 0.15 { 0.0 } else { d_y as f32 };
        cc[b] = conf as f32;
    }
    type Row = (usize, f32, f32, f32);
    let parts: Result<Vec<Vec<Row>>, String> = boundaries
        .par_iter()
        .enumerate()
        .map(|(k, &b)| {
            let mut pred = start[k];
            let mut out = Vec::with_capacity(STRIDE);
            for i in b + 1..(b + STRIDE).min(n) {
                let (cur, _, _) = coarse_image(&frame(i)?);
                let (mx, my, d_x, d_y, conf) = match_one(&cur, &c, pred, SEARCH);
                out.push((i, d_x as f32, d_y as f32, conf as f32));
                pred = (mx, my);
            }
            Ok(out)
        })
        .collect();
    let mut rows = Vec::with_capacity(n);
    for (k, &b) in boundaries.iter().enumerate() {
        rows.push((b, dx[b], dy[b], cc[b]));
        let _ = k;
    }
    for part in parts? {
        rows.extend(part);
    }
    rows.sort_by_key(|r| r.0);
    // A frame the search cannot trust keeps the place of the one before.
    let mut out: Vec<(f32, f32, f32)> = Vec::with_capacity(n);
    for (i, d_x, d_y, conf) in rows {
        if conf < 0.15 && i % STRIDE != 0 {
            let prev = out[i - 1];
            out.push((prev.0, prev.1, conf));
        } else {
            out.push((d_x, d_y, conf));
        }
    }
    Ok(out)
}

/// The shift of one frame in the surface mode: the drift, what the alignment points add to it and
/// the refinement on the edges.
#[allow(clippy::too_many_arguments)]
fn surface_shift(
    f: &Frame,
    coarse: (f32, f32, f32),
    ref_m: &[f32],
    rgc: &[f32],
    crop: Crop,
    pts: &[(usize, usize)],
    size: usize,
) -> (f32, f32, f32) {
    let (w, h) = (f.width, f.height);
    let m = to_mono(f);
    let (cdx, cdy) = (f64::from(coarse.0), f64::from(coarse.1));
    let shifted = shift_image(&m, w, h, 1, cdx, cdy);
    let (rdx, rdy, resp) = point_shifts(ref_m, shifted.as_deref().unwrap_or(&m), w, h, pts, size);
    let cf: Vec<f32> = resp.iter().map(|r| r.clamp(0.0, 1.0)).collect();
    let kp = keep_points(&rdx, &rdy, &cf);
    let pick = |v: &[f32]| -> Vec<f32> { v.iter().zip(&kp).filter(|(_, k)| **k).map(|(x, _)| *x).collect() };
    let (dres, eres, cap) = if kp.iter().any(|k| *k) {
        (f64::from(fops::np_median(&pick(&rdx))), f64::from(fops::np_median(&pick(&rdy))), f64::from(fops::np_median(&pick(&cf))))
    } else {
        (0.0, 0.0, 0.25)
    };
    let (mut dx, mut dy) = (cdx + dres, cdy + eres);
    let (dxr, dyr, ssd_conf) = refine_shift(rgc, &m, w, h, crop, dx, dy);
    dx += dxr;
    dy += dyr;
    let cfi = (0.60 * f64::from(coarse.2) + 0.40 * cap).clamp(0.0, 1.0);
    let cfi = (0.85 * cfi + 0.15 * ssd_conf).clamp(0.05, 1.0);
    (dx as f32, dy as f32, (cfi as f32).clamp(0.05, 1.0))
}

/// The score of every frame, the reference, the alignment points and the shift of every frame.
pub fn analyze<F>(n: usize, frame: &F, cfg: &PlanetConfig, log: &(dyn Fn(&str) + Sync)) -> Result<Analysis, String>
where
    F: Fn(usize) -> Result<Frame, String> + Sync,
{
    if n == 0 {
        return Err("the capture holds no frames".into());
    }
    log(&format!("Measuring the quality of {n} frames"));
    let scores: Result<Vec<f32>, String> = (0..n)
        .into_par_iter()
        .map(|i| {
            let f = frame(i)?;
            let m = to_mono(&f);
            Ok(match shrunk_for_score(f.width, f.height) {
                Some((nw, nh)) => quality_score(&fops::resize_area(&m, f.width, f.height, nw, nh), nw, nh),
                None => quality_score(&m, f.width, f.height),
            } as f32)
        })
        .collect();
    let mut quality = scores?;
    let q_min = quality.iter().copied().fold(f32::INFINITY, f32::min);
    let pedestal = (f64::from(q_min) * 0.5) as f32;
    for q in quality.iter_mut() {
        *q = (*q - pedestal).max(0.0);
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| (-quality[*a]).total_cmp(&(-quality[*b])));
    // The surface is followed from the first frame, which stays still; a disc from the best one.
    let reference_index = if cfg.surface { 0 } else { order[0] };
    log(&format!("Reference: frame {}", reference_index + 1));
    let reference = frame(reference_index)?;
    let (w, h) = (reference.width, reference.height);
    let ref_m = to_mono(&reference);
    let ap_centers = place_points(&ref_m, w, h, cfg.ap_size, cfg.ap_spacing, cfg.ap_min_mean);
    log(&format!("Alignment points: {}", ap_centers.len()));
    let rg = grad_img(&ref_m, w, h);
    let crop = crop_of(w, h);
    let rgc = cropped(&rg, w, crop);
    if cfg.surface {
        log("Following the surface against the first frame");
        let coarse = coarse_surface(n, frame)?;
        log("Aligning the frames on the alignment points");
        let shifts: Result<Vec<(f32, f32, f32)>, String> = (0..n)
            .into_par_iter()
            .map(|i| Ok(surface_shift(&frame(i)?, coarse[i], &ref_m, &rgc, crop, &ap_centers, cfg.ap_size)))
            .collect();
        let shifts = shifts?;
        return Ok(Analysis {
            quality,
            dx: shifts.iter().map(|s| s.0).collect(),
            dy: shifts.iter().map(|s| s.1).collect(),
            conf: shifts.iter().map(|s| s.2).collect(),
            order,
            reference,
            ap_centers,
        });
    }
    let (mut rx, mut ry, rc) = disc_center(&ref_m, w, h, cfg.disc_threshold);
    if rc <= 0.0 {
        rx = w as f64 * 0.5;
        ry = h as f64 * 0.5;
    }
    let ref_center = if cfg.center_on_planet { (w as f64 * 0.5, h as f64 * 0.5) } else { (rx, ry) };
    log("Aligning the frames on the disc");
    let shifts: Result<Vec<(f32, f32, f32)>, String> = (0..n)
        .into_par_iter()
        .map(|i| {
            let f = frame(i)?;
            let m = to_mono(&f);
            let (cx, cy, conf) = disc_center(&m, w, h, cfg.disc_threshold);
            let (mut dx, mut dy, mut cf) = (ref_center.0 - cx, ref_center.1 - cy, conf);
            if cf >= 0.25 {
                let (dxr, dyr, c) = refine_shift(&rgc, &m, w, h, crop, dx, dy);
                dx += dxr;
                dy += dyr;
                cf = (0.85 * cf + 0.15 * c).clamp(0.05, 1.0);
            }
            Ok((dx as f32, dy as f32, (cf as f32).clamp(0.05, 1.0)))
        })
        .collect();
    let shifts = shifts?;
    let mut confidences: Vec<f32> = shifts.iter().map(|s| s.2).collect();
    confidences.sort_by(f32::total_cmp);
    if confidences[confidences.len() / 2] >= 0.5 {
        log("The object fills most of the frame: a surface (Moon, Sun) stacks much sharper with the surface alignment");
    }
    Ok(Analysis {
        quality,
        dx: shifts.iter().map(|s| s.0).collect(),
        dy: shifts.iter().map(|s| s.1).collect(),
        conf: shifts.iter().map(|s| s.2).collect(),
        order,
        reference,
        ap_centers,
    })
}

/// The best share of the frames, warped and added up weighted by their score. `included` is the
/// selection of the sequence, frames outside it do not enter even when they score well.
pub fn stack<F>(
    n: usize,
    frame: &F,
    cfg: &PlanetConfig,
    a: &Analysis,
    included: Option<&[bool]>,
    log: &(dyn Fn(&str) + Sync),
) -> Result<(Frame, usize), String>
where
    F: Fn(usize) -> Result<Frame, String> + Sync,
{
    let keep_percent = cfg.keep_percent.clamp(0.1, 100.0);
    let k = (py_round(n as f64 * (keep_percent / 100.0)) as usize).max(1);
    let mut keep: Vec<usize> = a.order[..k.min(n)].to_vec();
    if let Some(sel) = included {
        keep.retain(|i| sel[*i]);
        if keep.is_empty() {
            return Err("the selection rejects all the frames of the best share".into());
        }
    }
    log(&format!("Stacking the best {} of {n} frames", keep.len()));
    let (w, h, cn) = (a.reference.width, a.reference.height, a.reference.channels);
    let ref_m = to_mono(&a.reference);
    let s = cfg.ap_size.max(16);
    // The warp runs in parallel over a batch and the sum follows the order of the ranking, so the
    // result does not depend on the number of threads.
    let mut acc = vec![0f32; w * h * cn];
    let mut wacc = 0f64;
    let batch = rayon::current_num_threads().max(1) * 4;
    for part in keep.chunks(batch) {
        let warped: Result<Vec<Vec<f32>>, String> = part
            .par_iter()
            .map(|&i| {
                let f = frame(i)?;
                let (gdx, gdy) = (f64::from(a.dx[i]), f64::from(a.dy[i]));
                let shifted = shift_image(&f.data, w, h, cn, gdx, gdy);
                let warped_g: &[f32] = shifted.as_deref().unwrap_or(&f.data);
                if a.ap_centers.is_empty() {
                    return Ok(warped_g.to_vec());
                }
                let probe = Frame { width: w, height: h, channels: cn, data: warped_g.to_vec() };
                let cur_m = to_mono(&probe);
                let (dx, dy, resp) = point_shifts(&ref_m, &cur_m, w, h, &a.ap_centers, s);
                let cf: Vec<f32> = resp.iter().map(|r| r.clamp(0.0, 1.0)).collect();
                let kp = keep_points(&dx, &dy, &cf);
                if !kp.iter().any(|v| *v) {
                    return Ok(probe.data);
                }
                let idx: Vec<usize> = (0..kp.len()).filter(|&j| kp[j]).collect();
                let pts: Vec<(usize, usize)> = idx.iter().map(|&j| a.ap_centers[j]).collect();
                let pick = |v: &[f32]| -> Vec<f32> { idx.iter().map(|&j| v[j]).collect() };
                let (fx, fy) = dense_field(w, h, &pts, &pick(&dx), &pick(&dy), &pick(&cf), s as f64 * 3.0);
                let mut map_x = vec![0f32; w * h];
                let mut map_y = vec![0f32; w * h];
                for y in 0..h {
                    for x in 0..w {
                        let o = y * w + x;
                        map_x[o] = x as f32 - fx[o];
                        map_y[o] = y as f32 - fy[o];
                    }
                }
                let mut out = vec![0f32; w * h * cn];
                remap_linear_replicate(&probe.data, w, h, cn, &map_x, &map_y, &mut out);
                Ok(out)
            })
            .collect();
        for (&i, img) in part.iter().zip(warped?) {
            let weight = f64::from(a.quality[i]).max(1e-6);
            let wf = weight as f32;
            for (s, v) in acc.iter_mut().zip(&img) {
                *s += *v * wf;
            }
            wacc += weight;
        }
    }
    let denom = wacc.max(1e-6) as f32;
    let data: Vec<f32> = acc.iter().map(|v| (*v / denom).clamp(0.0, 1.0)).collect();
    Ok((Frame { width: w, height: h, channels: cn, data }, keep.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disc(w: usize, h: usize, cx: f64, cy: f64) -> Frame {
        let mut data = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                let r = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
                let texture = 0.1 * ((x as f64 - cx) * 0.7).sin() * ((y as f64 - cy) * 0.5).cos();
                let v = if r < 40.0 { 0.7 + texture } else { 0.01 } as f32;
                data.extend_from_slice(&[v, v, v]);
            }
        }
        Frame { width: w, height: h, channels: 3, data }
    }

    #[test]
    fn analysis_centres_the_disc_and_the_stack_keeps_the_best_share() {
        let shifts = [(0.0, 0.0), (3.0, -2.0), (-4.0, 5.0), (6.0, 1.0), (-1.0, -3.0)];
        let frame = |i: usize| -> Result<Frame, String> { Ok(disc(160, 120, 80.0 + shifts[i].0, 60.0 + shifts[i].1)) };
        let cfg = PlanetConfig { keep_percent: 60.0, ..PlanetConfig::default() };
        let a = analyze(5, &frame, &cfg, &|_| {}).unwrap();
        assert!(!a.ap_centers.is_empty());
        let r = a.order[0];
        for i in 0..5 {
            assert!((f64::from(a.dx[i]) - (shifts[r].0 - shifts[i].0)).abs() < 0.2, "dx of {i}: {}", a.dx[i]);
            assert!((f64::from(a.dy[i]) - (shifts[r].1 - shifts[i].1)).abs() < 0.2, "dy of {i}: {}", a.dy[i]);
        }
        let (out, kept) = stack(5, &frame, &cfg, &a, None, &|_| {}).unwrap();
        assert_eq!(kept, 3);
        assert_eq!((out.width, out.height, out.channels), (160, 120, 3));
        // The disc of the stack stands where the reference has it.
        let c = (((60.0 + shifts[r].1) as usize) * 160 + (80.0 + shifts[r].0) as usize) * 3;
        assert!(out.data[c] > 0.5);
        assert!(out.data[0] < 0.05);
    }

    #[test]
    fn a_selection_that_rejects_every_frame_is_refused() {
        let frame = |_: usize| -> Result<Frame, String> { Ok(disc(160, 120, 80.0, 60.0)) };
        let cfg = PlanetConfig::default();
        let a = analyze(2, &frame, &cfg, &|_| {}).unwrap();
        assert!(stack(2, &frame, &cfg, &a, Some(&[false, false]), &|_| {}).is_err());
    }

    #[test]
    fn surface_mode_follows_a_textured_field_against_the_first_frame() {
        let (w, h) = (320usize, 240usize);
        let shifts = [(0.0f64, 0.0f64), (3.0, -2.0), (-4.0, 5.0), (6.0, 1.0)];
        let scene = |x: f64, y: f64| -> f32 {
            (0.45 + 0.2 * (x * 0.31).sin() * (y * 0.23).cos() + 0.15 * (x * 0.083 + y * 0.057).sin() + 0.1 * (x * 0.71 - y * 0.47).cos())
                as f32
        };
        let frame = |i: usize| -> Result<Frame, String> {
            let (sx, sy) = shifts[i];
            let mut data = Vec::with_capacity(w * h);
            for y in 0..h {
                for x in 0..w {
                    data.push(scene(x as f64 - sx, y as f64 - sy));
                }
            }
            Ok(Frame { width: w, height: h, channels: 1, data })
        };
        let cfg = PlanetConfig { surface: true, keep_percent: 100.0, ..PlanetConfig::default() };
        let a = analyze(4, &frame, &cfg, &|_| {}).unwrap();
        // Within a pixel: a periodic pattern is a hard case for the last refinement; the agreement
        // with the reference is measured on real captures.
        for (i, shift) in shifts.iter().enumerate() {
            assert!((f64::from(a.dx[i]) + shift.0).abs() < 1.0, "dx of {i}: {}", a.dx[i]);
            assert!((f64::from(a.dy[i]) + shift.1).abs() < 1.0, "dy of {i}: {}", a.dy[i]);
        }
        // The reference of the surface mode is the first frame, whatever scores best.
        assert_eq!(a.reference.data, frame(0).unwrap().data);
    }

    #[test]
    fn round_is_half_to_even() {
        assert_eq!(py_round(2.5), 2.0);
        assert_eq!(py_round(3.5), 4.0);
        assert_eq!(py_round(1022.8), 1023.0);
    }
}
