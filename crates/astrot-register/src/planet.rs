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
use astrot_cv::warp::warp_affine_linear_replicate;
use rayon::prelude::*;

/// One frame in `[0, 1]`: `channels` interleaved samples per pixel, first row on top.
#[derive(Debug, Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub data: Vec<f32>,
}

/// The shift of a frame on the reference and the confidence in it.
type Shift = (f32, f32, f32);

/// How the sharpness of a frame is measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum QualityMode {
    /// The energy of the Laplacian of the frame binned 2 x 2 and smoothed by a box of the given
    /// side ("noise robust"): the ranking of the reference lucky-imaging stacker.
    Laplace(usize),
    /// The score of the SASPro stacker: the log variance of the Laplacian and the gradient spread.
    Saspro,
}

/// Where the alignment points of the grid go.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum ApSelect {
    /// Every window of the grid bright enough (the planetary and lunar default).
    #[default]
    Auto,
    /// The windows bright enough whose centre lies on the disc.
    Disc,
    /// The disc and a ring around it out to `margin` times its radius, where a window needs only
    /// `ratio` times the minimum brightness: the faint prominences beyond the solar limb.
    Prominences { margin: f32, ratio: f32 },
    /// The windows bright enough that lie inside a rectangle of the frame.
    Roi { x: usize, y: usize, w: usize, h: usize },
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
    /// The sharpness measure that ranks the frames.
    pub quality: QualityMode,
    /// Every alignment point stacks its own best share of the frames (local quality), instead of
    /// the whole frame taking the frames ranked best overall.
    pub local: bool,
    /// The colour (0 red, 1 green, 2 blue) of the four pixels of the 2 x 2 mosaic, row by row, when
    /// the region reader gives the samples of the sensor instead of a demosaiced frame: every
    /// sample enters only its own colour at the place the alignment gives it, no interpolation.
    pub cfa: Option<[usize; 4]>,
    /// Where the alignment points go.
    pub select: ApSelect,
    /// The surface mode places its grid with the size and the spacing given, instead of the
    /// 64 pixel windows 48 apart it is tuned on (the solar profile); the tracking windows stay
    /// 64 pixels at least.
    pub exact_grid: bool,
}

impl Default for PlanetConfig {
    fn default() -> Self {
        Self {
            keep_percent: 20.0,
            ap_size: 48,
            ap_spacing: 28,
            ap_min_mean: 30.0 / 255.0,
            surface: false,
            disc_threshold: 0.05,
            center_on_planet: false,
            quality: QualityMode::Laplace(6),
            local: true,
            cfa: None,
            select: ApSelect::Auto,
            exact_grid: false,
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
    /// The sharpness of every frame at every alignment point (`n` rows of one value per point),
    /// empty when the selection is global.
    pub local_quality: Vec<Vec<f32>>,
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
    crate::parx::sort_total(&mut sorted[..]);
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

/// The frame binned 2 x 2, smoothed by a box of side `noise` and through the 4-neighbour
/// Laplacian, squared: the sharpness map the Laplace quality reads (`(w / 2) x (h / 2)`).
pub fn laplace_energy(m: &[f32], w: usize, h: usize, noise: usize) -> (Vec<f32>, usize, usize) {
    let (bw, bh) = (w / 2, h / 2);
    if bw < 3 || bh < 3 {
        return (Vec::new(), bw, bh);
    }
    let bin: Vec<f32> = crate::parx::collect_range(bw * bh, |i| {
        let (x, y) = (2 * (i % bw), 2 * (i / bw));
        0.25 * (m[y * w + x] + m[y * w + x + 1] + m[(y + 1) * w + x] + m[(y + 1) * w + x + 1])
    });
    let r = noise.max(1);
    let smooth = if r > 1 { box_mean(&bin, bw, bh, r) } else { bin };
    let mut out = vec![0f32; bw * bh];
    for y in 1..bh - 1 {
        for x in 1..bw - 1 {
            let o = y * bw + x;
            let l = smooth[o - 1] + smooth[o + 1] + smooth[o - bw] + smooth[o + bw] - 4.0 * smooth[o];
            out[o] = l * l;
        }
    }
    (out, bw, bh)
}

/// The mean of a `side` x `side` box around every pixel, the edges clamped (an integral image).
fn box_mean(m: &[f32], w: usize, h: usize, side: usize) -> Vec<f32> {
    let ii = integral(m, w, h);
    let (lo, hi) = (side / 2, side - side / 2);
    crate::parx::collect_range(w * h, |i| {
        let (x, y) = (i % w, i / w);
        let (x0, x1) = (x.saturating_sub(lo), (x + hi).min(w));
        let (y0, y1) = (y.saturating_sub(lo), (y + hi).min(h));
        (rect_sum(&ii, w, x0, y0, x1, y1) / ((x1 - x0) * (y1 - y0)) as f64) as f32
    })
}

/// Summed-area table with a zero first row and column: `(w + 1) x (h + 1)` values.
fn integral(m: &[f32], w: usize, h: usize) -> Vec<f64> {
    let mut ii = vec![0f64; (w + 1) * (h + 1)];
    crate::parx::simd(|| {
        for y in 0..h {
            let mut row = 0f64;
            for x in 0..w {
                row += f64::from(m[y * w + x]);
                ii[(y + 1) * (w + 1) + x + 1] = ii[y * (w + 1) + x + 1] + row;
            }
        }
    });
    ii
}

/// The sum of the pixels `x0..x1`, `y0..y1` from an [`integral`] table.
fn rect_sum(ii: &[f64], w: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> f64 {
    let s = w + 1;
    ii[y1 * s + x1] - ii[y0 * s + x1] - ii[y1 * s + x0] + ii[y0 * s + x0]
}

/// The score of a frame with the configured measure.
fn frame_quality(f: &Frame, mode: QualityMode) -> f32 {
    let m = to_mono(f);
    match mode {
        QualityMode::Laplace(noise) => {
            let (e, bw, bh) = laplace_energy(&m, f.width, f.height, noise);
            if e.is_empty() {
                return 0.0;
            }
            // The mean over the inner pixels, scaled to the 8-bit range of the reference figures.
            let inner = ((bw - 2) * (bh - 2)).max(1) as f64;
            (e.iter().map(|v| f64::from(*v)).sum::<f64>() / inner * 255.0 * 255.0) as f32
        }
        QualityMode::Saspro => {
            (match shrunk_for_score(f.width, f.height) {
                Some((nw, nh)) => quality_score(&fops::resize_area(&m, f.width, f.height, nw, nh), nw, nh),
                None => quality_score(&m, f.width, f.height),
            }) as f32
        }
    }
}

/// The sharpness of a frame shifted by `(dx, dy)` at each alignment point: the Laplace energy
/// summed over the window of the point, read where the point falls on this frame.
#[allow(clippy::too_many_arguments)]
fn point_quality(m: &[f32], w: usize, h: usize, noise: usize, pts: &[(usize, usize)], size: usize, dx: f64, dy: f64) -> Vec<f32> {
    let (e, bw, bh) = laplace_energy(m, w, h, noise.max(1));
    if e.is_empty() {
        return vec![0.0; pts.len()];
    }
    let ii = integral(&e, bw, bh);
    let half = (size / 4).max(2) as f64;
    pts.iter()
        .map(|&(cx, cy)| {
            let (fx, fy) = ((cx as f64 - dx) * 0.5, (cy as f64 - dy) * 0.5);
            let x0 = (fx - half).floor().clamp(0.0, bw as f64) as usize;
            let x1 = (fx + half).ceil().clamp(0.0, bw as f64) as usize;
            let y0 = (fy - half).floor().clamp(0.0, bh as f64) as usize;
            let y1 = (fy + half).ceil().clamp(0.0, bh as f64) as usize;
            if x1 <= x0 || y1 <= y0 {
                return 0.0;
            }
            (rect_sum(&ii, bw, x0, y0, x1, y1) / ((x1 - x0) * (y1 - y0)) as f64) as f32
        })
        .collect()
}

/// A Gaussian blur of `sigma`, separable, the edges replicated, one row per task: the smoothing
/// the disc search and the surface band-pass read on every frame.
fn gaussian_blur_32f(m: &[f32], out: &mut [f32], w: usize, h: usize, sigma: f64) {
    let r = (sigma * 3.0).ceil().max(1.0) as isize;
    let mut k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f64 / (2.0 * sigma * sigma)).exp() as f32).collect();
    let sum: f32 = k.iter().sum();
    crate::parx::each_mut(&mut k[..], |v| {
        *v /= sum;
    });
    let (wi, hi) = (w as isize, h as isize);
    let mut tmp = vec![0f32; w * h];
    crate::parx::chunks_mut_enum(&mut tmp[..], w, |y, row| {
        let line = &m[y * w..(y + 1) * w];
        for (x, o) in row.iter_mut().enumerate() {
            let mut acc = 0f32;
            for (j, kv) in k.iter().enumerate() {
                acc += line[(x as isize + j as isize - r).clamp(0, wi - 1) as usize] * kv;
            }
            *o = acc;
        }
    });
    let tmp = &tmp;
    crate::parx::chunks_mut_enum(out, w, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            let mut acc = 0f32;
            for (j, kv) in k.iter().enumerate() {
                acc += tmp[(y as isize + j as isize - r).clamp(0, hi - 1) as usize * w + x] * kv;
            }
            *o = acc;
        }
    });
}

/// `(cx, cy, confidence)`: the centre of the pixels above the threshold on the smoothed frame.
fn disc_center(m: &[f32], w: usize, h: usize, threshold: f32) -> (f64, f64, f64) {
    let mut g = vec![0f32; w * h];
    gaussian_blur_32f(m, &mut g, w, h, 1.5);
    let (mut sx, mut sy, mut n) = (0f64, 0f64, 0usize);
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                if g[y * w + x] >= threshold {
                    sx += x as f64;
                    sy += y as f64;
                    n += 1;
                }
            }
        }
    });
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

/// Catmull-Rom weights of the four samples around a fraction `t` of a pixel.
fn cubic_weights(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [-0.5 * t3 + t2 - 0.5 * t, 1.5 * t3 - 2.5 * t2 + 1.0, -1.5 * t3 + 2.0 * t2 + 0.5 * t, 0.5 * t3 - 0.5 * t2]
}

/// `out(x, y) = src(map_x, map_y)` with the Catmull-Rom kernel, the edges replicated: sharper than
/// the bilinear reading, which smooths every frame it moves by a fraction of a pixel.
/// The output is `map_x.len()` pixels, `ow` per row; the source is `w` x `h`.
pub fn remap_cubic(src: &[f32], w: usize, h: usize, cn: usize, map_x: &[f32], map_y: &[f32], ow: usize) -> Vec<f32> {
    let mut out = vec![0f32; map_x.len() * cn];
    let (wi, hi) = (w as i64, h as i64);
    crate::parx::chunks_exact_mut_enum(&mut out[..], ow.max(1) * cn, |y, row| {
        for x in 0..ow {
            let (sx, sy) = (map_x[y * ow + x], map_y[y * ow + x]);
            let (fx, fy) = (sx.floor(), sy.floor());
            let (wx, wy) = (cubic_weights(sx - fx), cubic_weights(sy - fy));
            let (x0, y0) = (fx as i64 - 1, fy as i64 - 1);
            for c in 0..cn {
                let mut acc = 0f32;
                for (j, wyj) in wy.iter().enumerate() {
                    let yy = (y0 + j as i64).clamp(0, hi - 1) as usize;
                    let line = &src[yy * w * cn..(yy + 1) * w * cn];
                    let mut r = 0f32;
                    for (i, wxi) in wx.iter().enumerate() {
                        let xx = (x0 + i as i64).clamp(0, wi - 1) as usize;
                        r += line[xx * cn + c] * wxi;
                    }
                    acc += r * wyj;
                }
                row[x * cn + c] = acc;
            }
        }
    });
    out
}

/// The edge image of the refinement, centred and scaled.
fn grad_img(m: &[f32], w: usize, h: usize) -> Vec<f32> {
    let (mut gx, mut gy, mut g) = (vec![0f32; w * h], vec![0f32; w * h], vec![0f32; w * h]);
    fops::sobel3(m, w, h, true, &mut gx);
    fops::sobel3(m, w, h, false, &mut gy);
    fops::magnitude(&gx, &gy, &mut g);
    let mean = fops::np_mean(&g);
    crate::parx::each_mut(&mut (g)[..], |v| {
        *v -= mean;
    });
    let s = (f64::from(fops::np_var(&g).sqrt()) + 1e-6) as f32;
    crate::parx::each_mut(&mut (g)[..], |v| {
        *v /= s;
    });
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

/// The box around the pixels of `m` at or above `threshold`, 24 pixels wider on every side and
/// inside the margin of [`crop_of`]; `None` when no pixel reaches the threshold.
fn disc_crop(m: &[f32], w: usize, h: usize, threshold: f32) -> Option<Crop> {
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
    crate::parx::simd(|| {
        for y in 0..h {
            for x in 0..w {
                if m[y * w + x] >= threshold {
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    y0 = y0.min(y);
                    y1 = y1.max(y);
                }
            }
        }
    });
    if x0 > x1 || y0 > y1 {
        return None;
    }
    let outer = crop_of(w, h);
    let left = x0.saturating_sub(24).max(outer.x0);
    let top = y0.saturating_sub(24).max(outer.y0);
    let right = (x1 + 25).min(outer.x0 + outer.w);
    let bottom = (y1 + 25).min(outer.y0 + outer.h);
    (right > left + 16 && bottom > top + 16).then_some(Crop { x0: left, y0: top, w: right - left, h: bottom - top })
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
    let mut pts = grid_points(m, w, h, size, spacing, |_, _, mean| mean >= min_mean);
    if pts.is_empty() {
        pts.push((w / 2, h / 2));
    }
    pts
}

/// The centres of the windows of the grid that `keep` accepts (centre x, centre y, mean of the
/// window), row by row.
fn grid_points(m: &[f32], w: usize, h: usize, size: usize, spacing: usize, keep: impl Fn(usize, usize, f32) -> bool) -> Vec<(usize, usize)> {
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
                if x0 + s <= w && keep(cx, cy, fops::np_mean_window(m, w, x0, y0, s, s)) {
                    pts.push((cx, cy));
                }
                cx += step;
            }
        }
        cy += step;
    }
    pts
}

/// The centre and the radius of the disc of `m`: the pixels of the smoothed frame above
/// `threshold`, their centroid and the radius of a disc of their area.
pub fn disc_geometry(m: &[f32], w: usize, h: usize, threshold: f32) -> Option<(f64, f64, f64)> {
    let mut g = vec![0f32; w * h];
    gaussian_blur_32f(m, &mut g, w, h, 1.5);
    let (mut sx, mut sy, mut n) = (0f64, 0f64, 0usize);
    for (i, v) in g.iter().enumerate() {
        if *v >= threshold {
            sx += (i % w) as f64;
            sy += (i / w) as f64;
            n += 1;
        }
    }
    // fewer than 4 pixels: no disc
    (n >= 4).then(|| (sx / n as f64, sy / n as f64, (n as f64 / std::f64::consts::PI).sqrt()))
}

/// The alignment points of the reference `ref_m` and the side of their windows, as the analysis
/// places them: the grid of the settings, the minimum brightness (a share of the bright end of
/// the reference for a disc, as it is for the surface) and the selection of the settings.
pub fn alignment_points(ref_m: &[f32], w: usize, h: usize, cfg: &PlanetConfig) -> (Vec<(usize, usize)>, usize) {
    // The surface tracking keeps the grid it was tuned on (64 pixel windows, 48 apart at least).
    let (ap_size, ap_spacing) =
        if cfg.surface && !cfg.exact_grid { (cfg.ap_size.max(64), cfg.ap_spacing.max(48)) } else { (cfg.ap_size, cfg.ap_spacing) };
    // The minimum brightness of a point is a share of the bright end of the reference (its 99.9th
    // percentile), as the reference stacker reads it on its automatic display range: a faint
    // planet gets as many points as a bright one.
    let min_mean = if cfg.surface {
        cfg.ap_min_mean
    } else {
        let mut sorted: Vec<f32> = ref_m.iter().copied().filter(|v| v.is_finite()).collect();
        crate::parx::sort_total(&mut sorted[..]);
        let top = sorted.get(((sorted.len() as f64 * 0.999) as usize).min(sorted.len().saturating_sub(1))).copied().unwrap_or(1.0);
        cfg.ap_min_mean * top.max(1e-6)
    };
    let pts = match cfg.select {
        ApSelect::Auto => place_points(ref_m, w, h, ap_size, ap_spacing, min_mean),
        ApSelect::Disc | ApSelect::Prominences { .. } => {
            let (margin, ratio) = match cfg.select {
                ApSelect::Prominences { margin, ratio } => (f64::from(margin.max(0.0)), ratio.max(0.0)),
                _ => (0.0, 1.0),
            };
            match disc_geometry(ref_m, w, h, cfg.disc_threshold) {
                Some((dx, dy, r)) => {
                    let mut pts = grid_points(ref_m, w, h, ap_size, ap_spacing, |cx, cy, mean| {
                        let d = ((cx as f64 - dx).powi(2) + (cy as f64 - dy).powi(2)).sqrt();
                        if d <= r {
                            mean >= min_mean
                        } else {
                            d <= r * (1.0 + margin) && mean >= min_mean * ratio
                        }
                    });
                    if pts.is_empty() {
                        pts.push((dx.round() as usize, dy.round() as usize));
                    }
                    pts
                }
                None => place_points(ref_m, w, h, ap_size, ap_spacing, min_mean),
            }
        }
        ApSelect::Roi { x, y, w: rw, h: rh } => {
            let half = ap_size.max(16) / 2;
            let mut pts = grid_points(ref_m, w, h, ap_size, ap_spacing, |cx, cy, mean| {
                cx >= x + half && cy >= y + half && cx + half <= x + rw && cy + half <= y + rh && mean >= min_mean
            });
            if pts.is_empty() {
                pts.push(((x + rw / 2).min(w.saturating_sub(1)), (y + rh / 2).min(h.saturating_sub(1))));
            }
            pts
        }
    };
    (pts, ap_size)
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
    let dxg: Vec<f32> = crate::parx::map_collect(&good[..], |&i| dx[i]);
    let dyg: Vec<f32> = crate::parx::map_collect(&good[..], |&i| dy[i]);
    let (mx, my) = (fops::np_median(&dxg), fops::np_median(&dyg));
    let rx: Vec<f32> = crate::parx::map_collect(&dxg[..], |v| (*v - mx).abs());
    let ry: Vec<f32> = crate::parx::map_collect(&dyg[..], |v| (*v - my).abs());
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

    crate::parx::collect_range(count, |i| if i + 1 == count { stop as f32 } else { (i as f64 * step) as f32 })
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
    crate::parx::each_mut(&mut (bp)[..], |v| {
        *v -= mean;
    });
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
    crate::parx::chunks_mut_enum(&mut bp[..w * h], w, |y, row| {
        for x in 0..w {
            let v = row[x] / s;
            row[x] = v * (hy[y] * hx[x]);
        }
    });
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
    // the window never runs past a small frame (it used to, and the analysis stopped)
    let ts = 256usize.min(w.min(h).saturating_sub(4)).max(64).min(w.min(h));
    if ts < 16 {
        return Err("the frames are too small for the surface alignment (32 pixels at least)".into());
    }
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
            crate::parx::simd(|| {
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
    let cf: Vec<f32> = crate::parx::map_collect(&resp[..], |r| r.clamp(0.0, 1.0));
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
    let clock = std::time::Instant::now();
    let scores: Result<Vec<f32>, String> = (0..n).into_par_iter().map(|i| Ok(frame_quality(&frame(i)?, cfg.quality))).collect();
    let mut quality = scores?;
    if cfg.quality == QualityMode::Saspro {
        let q_min = quality.iter().copied().fold(f32::INFINITY, f32::min);
        let pedestal = (f64::from(q_min) * 0.5) as f32;
        crate::parx::each_mut(&mut (quality)[..], |q| {
            *q = (*q - pedestal).max(0.0);
        });
    }
    let noise = match cfg.quality {
        QualityMode::Laplace(r) => r,
        QualityMode::Saspro => 6,
    };
    let mut order: Vec<usize> = (0..n).collect();
    crate::parx::sort_stable(&mut order[..], |a, b| (-quality[*a]).total_cmp(&(-quality[*b])));
    // The surface is followed from the first frame, which stays still; a disc from the best one.
    let reference_index = if cfg.surface { 0 } else { order[0] };
    log(&format!("Quality measured in {:.1} s", clock.elapsed().as_secs_f64()));
    log(&format!("Reference: frame {}", reference_index + 1));
    let reference = frame(reference_index)?;
    let (w, h) = (reference.width, reference.height);
    let ref_m = to_mono(&reference);
    let (ap_centers, _) = alignment_points(&ref_m, w, h, cfg);
    log(&format!("Alignment points: {}", ap_centers.len()));
    let rg = grad_img(&ref_m, w, h);
    let crop = crop_of(w, h);
    let rgc = cropped(&rg, w, crop);
    if cfg.surface {
        log("Following the surface against the first frame");
        let coarse = coarse_surface(n, frame)?;
        log("Aligning the frames on the alignment points");
        let shifts: Result<Vec<(Shift, Vec<f32>)>, String> = (0..n)
            .into_par_iter()
            .map(|i| {
                crate::parx::simd(|| {
                    let f = frame(i)?;
                    // The tracking of the surface keeps windows of 64 pixels at least: smaller ones lock on a
                    // repeating pattern.
                    let s = surface_shift(&f, coarse[i], &ref_m, &rgc, crop, &ap_centers, cfg.ap_size.max(64));
                    let local = if cfg.local {
                        point_quality(&to_mono(&f), w, h, noise, &ap_centers, cfg.ap_size, f64::from(s.0), f64::from(s.1))
                    } else {
                        Vec::new()
                    };
                    Ok((s, local))
                })
            })
            .collect();
        let (shifts, local_quality): (Vec<Shift>, Vec<Vec<f32>>) = shifts?.into_iter().unzip();
        return Ok(Analysis {
            quality,
            dx: crate::parx::map_collect(&shifts[..], |s| s.0),
            dy: crate::parx::map_collect(&shifts[..], |s| s.1),
            conf: crate::parx::map_collect(&shifts[..], |s| s.2),
            order,
            reference,
            ap_centers,
            local_quality: if cfg.local { local_quality } else { Vec::new() },
        });
    }
    // The refinement of a disc compares the box around it, not most of the frame: a planet fills
    // a small part of the capture and the sky around it only adds work.
    let crop = disc_crop(&ref_m, w, h, cfg.disc_threshold).unwrap_or(crop);
    let rgc = cropped(&rg, w, crop);
    let (mut rx, mut ry, rc) = disc_center(&ref_m, w, h, cfg.disc_threshold);
    if rc <= 0.0 {
        rx = w as f64 * 0.5;
        ry = h as f64 * 0.5;
    }
    let ref_center = if cfg.center_on_planet { (w as f64 * 0.5, h as f64 * 0.5) } else { (rx, ry) };
    log("Aligning the frames on the disc");
    let clock = std::time::Instant::now();
    let shifts: Result<Vec<(Shift, Vec<f32>)>, String> = (0..n)
        .into_par_iter()
        .map(|i| {
            crate::parx::simd(|| {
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
                // The point of the reference at `p` stands at `p - shift` on this frame.
                let local = if cfg.local { point_quality(&m, w, h, noise, &ap_centers, cfg.ap_size, dx, dy) } else { Vec::new() };
                Ok(((dx as f32, dy as f32, (cf as f32).clamp(0.05, 1.0)), local))
            })
        })
        .collect();
    let (shifts, local_quality): (Vec<Shift>, Vec<Vec<f32>>) = shifts?.into_iter().unzip();
    log(&format!("Frames aligned in {:.1} s", clock.elapsed().as_secs_f64()));
    let mut confidences: Vec<f32> = crate::parx::map_collect(&shifts[..], |s| s.2);
    crate::parx::sort_total(&mut confidences[..]);
    if confidences[confidences.len() / 2] >= 0.5 {
        log("The object fills most of the frame: a surface (Moon, Sun) stacks much sharper with the surface alignment");
    }
    let dx: Vec<f32> = crate::parx::map_collect(&shifts[..], |s| s.0);
    let dy: Vec<f32> = crate::parx::map_collect(&shifts[..], |s| s.1);
    Ok(Analysis {
        quality,
        dx,
        dy,
        conf: crate::parx::map_collect(&shifts[..], |s| s.2),
        order,
        reference,
        ap_centers,
        local_quality: if cfg.local { local_quality } else { Vec::new() },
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
    if cfg.local && !a.ap_centers.is_empty() && a.local_quality.len() == n {
        let roi = |i: usize, r: Rect| -> Result<Frame, String> { Ok(crop_frame(&frame(i)?, r)) };
        return stack_local(n, frame, &roi, cfg, a, included, log);
    }
    let keep_percent = cfg.keep_percent.clamp(0.1, 100.0);
    let k = (py_round(n as f64 * (keep_percent / 100.0)) as usize).max(1);
    let mut keep: Vec<usize> = a.order[..k.min(n)].to_vec();
    if let Some(sel) = included {
        keep.retain(|i| sel[*i]);
        if keep.is_empty() {
            return Err("the selection rejects all the frames of the best share".into());
        }
    }
    let (w, h, cn) = (a.reference.width, a.reference.height, a.reference.channels);
    let ref_m = to_mono(&a.reference);
    let s = cfg.ap_size.max(16);
    log(&format!("Stacking the best {} of {n} frames", keep.len()));
    // The warp runs in parallel over a batch and the sum follows the order of the ranking, so the
    // result does not depend on the number of threads.
    let mut acc = vec![0f32; w * h * cn];
    let mut wacc = 0f64;
    let batch = rayon::current_num_threads().max(1) * 4;
    for part in keep.chunks(batch) {
        let warped: Result<Vec<Vec<f32>>, String> = part
            .par_iter()
            .map(|&i| {
                crate::parx::simd(|| {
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
                    let cf: Vec<f32> = crate::parx::map_collect(&resp[..], |r| r.clamp(0.0, 1.0));
                    let kp = keep_points(&dx, &dy, &cf);
                    if !kp.iter().any(|v| *v) {
                        return Ok(probe.data);
                    }
                    let idx: Vec<usize> = (0..kp.len()).filter(|&j| kp[j]).collect();
                    let pts: Vec<(usize, usize)> = crate::parx::map_collect(&idx[..], |&j| a.ap_centers[j]);
                    let pick = |v: &[f32]| -> Vec<f32> { crate::parx::map_collect(&idx[..], |&j| v[j]) };
                    let (fx, fy) = dense_field(w, h, &pts, &pick(&dx), &pick(&dy), &pick(&cf), s as f64 * 3.0);
                    // The global shift and the field of the points in one map, read once on the frame as it
                    // was captured: two interpolations in a row blur the finest detail twice.
                    let (gx, gy) = (gdx as f32, gdy as f32);
                    let map_x: Vec<f32> = crate::parx::collect_range(w * h, |o| (o % w) as f32 - fx[o] - gx);
                    let map_y: Vec<f32> = crate::parx::collect_range(w * h, |o| (o / w) as f32 - fy[o] - gy);
                    Ok(remap_cubic(&f.data, w, h, cn, &map_x, &map_y, w))
                })
            })
            .collect();
        for (&i, img) in part.iter().zip(warped?) {
            let weight = f64::from(a.quality[i]).max(1e-6);
            let wf = weight as f32;
            crate::parx::each_mut_zip(&mut (acc)[..], &(img)[..], |s, v| {
                *s += *v * wf;
            });
            wacc += weight;
        }
    }
    let denom = wacc.max(1e-6) as f32;
    let data: Vec<f32> = crate::parx::map_collect(&acc[..], |v| (*v / denom).clamp(0.0, 1.0));
    Ok((Frame { width: w, height: h, channels: cn, data }, keep.len()))
}

/// A frame moved by `(dx, dy)` (bilinear), with what each pixel received from inside the frame:
/// the pixels the shift brings from beyond an edge get nothing, instead of the edge column or row
/// repeated (a moon at the edge of the capture would draw a streak across the sky).
fn shift_inside(data: &[f32], w: usize, h: usize, cn: usize, dx: f64, dy: f64) -> (Vec<f32>, Vec<f32>) {
    let (fx, fy) = (dx.floor(), dy.floor());
    let (ax, ay) = ((dx - fx) as f32, (dy - fy) as f32);
    let (ix, iy) = (fx as isize, fy as isize);
    let mut out = vec![0f32; w * h * cn];
    let mut cover = vec![0f32; w * h];
    crate::parx::chunks_mut_enum(&mut cover[..], w, |y, row| {
        for (x, c) in row.iter_mut().enumerate() {
            let mut acc = 0f32;
            for (oy, wy) in [(0isize, 1.0 - ay), (1, ay)] {
                for (ox, wx) in [(0isize, 1.0 - ax), (1, ax)] {
                    let (sx, sy) = (x as isize - ix - ox, y as isize - iy - oy);
                    if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                        acc += wx * wy;
                    }
                }
            }
            *c = acc;
        }
    });
    crate::parx::chunks_mut_enum(&mut out[..], w * cn, |y, row| {
        for x in 0..w {
            for (oy, wy) in [(0isize, 1.0 - ay), (1, ay)] {
                for (ox, wx) in [(0isize, 1.0 - ax), (1, ax)] {
                    let (sx, sy) = (x as isize - ix - ox, y as isize - iy - oy);
                    if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                        let s = (sy as usize * w + sx as usize) * cn;
                        for c in 0..cn {
                            row[x * cn + c] += data[s + c] * wx * wy;
                        }
                    }
                }
            }
        }
    });
    (out, cover)
}

/// A rectangle of a frame, in pixels: `x0`, `y0` even so that a Bayer mosaic keeps its pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
}

/// The part `r` of a frame.
pub fn crop_frame(f: &Frame, r: Rect) -> Frame {
    let cn = f.channels;
    let mut data = Vec::with_capacity(r.w * r.h * cn);
    for y in r.y0..r.y0 + r.h {
        data.extend_from_slice(&f.data[(y * f.width + r.x0) * cn..(y * f.width + r.x0 + r.w) * cn]);
    }
    Frame { width: r.w, height: r.h, channels: cn, data }
}

/// The rectangle of `w` x `h` around `(x0..x1, y0..y1)` grown by `margin`, its corner even.
fn rect_around(x0: f64, y0: f64, x1: f64, y1: f64, margin: f64, w: usize, h: usize) -> Rect {
    let left = (((x0 - margin).floor().max(0.0)) as usize) & !1;
    let top = (((y0 - margin).floor().max(0.0)) as usize) & !1;
    let right = ((x1 + margin).ceil().max(0.0) as usize).min(w).max(left + 2);
    let bottom = ((y1 + margin).ceil().max(0.0) as usize).min(h).max(top + 2);
    Rect { x0: left, y0: top, w: (right - left).min(w - left), h: (bottom - top).min(h - top) }
}

/// A mosaic smoothed by `[1 2 1] / 4` on both axes, the edges replicated: every output pixel
/// mixes the four colours of the filters in the same proportion, a luminance to align on.
fn mosaic_luminance(m: &[f32], w: usize, h: usize) -> Vec<f32> {
    let at = |x: isize, y: isize| m[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize];
    crate::parx::collect_range(w * h, |o| {
        let (x, y) = ((o % w) as isize, (o / w) as isize);
        let row = |yy: isize| at(x - 1, yy) + 2.0 * at(x, yy) + at(x + 1, yy);
        (row(y - 1) + 2.0 * row(y) + row(y + 1)) / 16.0
    })
}

/// The local stack (`PlanetConfig::local`): every alignment point keeps the best share of the
/// frames at its place and blends them under a cos^2 window. Only the region the points cover
/// is read through `frame_roi` (the fine demosaic, the field of the points, the bicubic reading);
/// the rest of the picture, the sky and the moons, is the best share overall moved by the
/// global shift and read through `frame`.
pub fn stack_local<F, G>(
    n: usize,
    frame: &F,
    frame_roi: &G,
    cfg: &PlanetConfig,
    a: &Analysis,
    included: Option<&[bool]>,
    log: &(dyn Fn(&str) + Sync),
) -> Result<(Frame, usize), String>
where
    F: Fn(usize) -> Result<Frame, String> + Sync,
    G: Fn(usize, Rect) -> Result<Frame, String> + Sync,
{
    let keep_percent = cfg.keep_percent.clamp(0.1, 100.0);
    let k = (py_round(n as f64 * (keep_percent / 100.0)) as usize).max(1);
    let candidates: Vec<usize> = (0..n).filter(|&i| included.is_none_or(|sel| sel[i])).collect();
    if candidates.is_empty() {
        return Err("the selection rejects all the frames of the best share".into());
    }
    let (w, h, cn) = (a.reference.width, a.reference.height, a.reference.channels);
    let s = cfg.ap_size.max(16);
    let napp = a.ap_centers.len();
    let per_point = k.min(candidates.len()).max(1);
    let mut chosen_by: Vec<Vec<usize>> = vec![Vec::new(); n];
    for j in 0..napp {
        let mut ranked = candidates.clone();
        crate::parx::sort_stable(&mut ranked[..], |x, y| a.local_quality[*y][j].total_cmp(&a.local_quality[*x][j]));
        for &i in ranked.iter().take(per_point) {
            chosen_by[i].push(j);
        }
    }
    let global: Vec<usize> = a.order.iter().copied().filter(|&i| included.is_none_or(|sel| sel[i])).take(k).collect();
    let mut in_global = vec![false; n];
    for &i in &global {
        in_global[i] = true;
    }
    let frames: Vec<usize> = a.order.iter().copied().filter(|&i| in_global[i] || !chosen_by[i].is_empty()).collect();
    log(&format!("Stacking the best {} of {n} frames at each of the {napp} alignment points ({} frames in all)", per_point, frames.len()));
    // The region of the points, in the coordinates of the reference: the windows reach `s` from
    // every centre and fall to zero there.
    let (mut bx0, mut by0, mut bx1, mut by1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(cx, cy) in &a.ap_centers {
        bx0 = bx0.min(cx as f64);
        by0 = by0.min(cy as f64);
        bx1 = bx1.max(cx as f64);
        by1 = by1.max(cy as f64);
    }
    let roi = rect_around(bx0, by0, bx1, by1, s as f64 + 2.0, w, h);
    let (rw, rh) = (roi.w, roi.h);
    let ref_m = to_mono(&a.reference);
    let ref_roi = crop_frame(&Frame { width: w, height: h, channels: 1, data: ref_m }, roi).data;
    let pts_roi: Vec<(usize, usize)> = a.ap_centers.iter().map(|&(x, y)| (x - roi.x0, y - roi.y0)).collect();
    // The windows of the points on the region.
    let windows: Vec<(Rect, Vec<f32>)> = pts_roi
        .iter()
        .map(|&(cx, cy)| {
            let r = s as f64;
            let wr = rect_around(cx as f64 - r, cy as f64 - r, cx as f64 + r, cy as f64 + r, 0.0, rw, rh);
            let mut k = vec![0f32; wr.w * wr.h];
            for y in 0..wr.h {
                let ky = (std::f64::consts::FRAC_PI_2 * ((wr.y0 + y) as f64 - cy as f64) / r).cos().max(0.0);
                for x in 0..wr.w {
                    let kx = (std::f64::consts::FRAC_PI_2 * ((wr.x0 + x) as f64 - cx as f64) / r).cos().max(0.0);
                    k[y * wr.w + x] = (kx * kx * ky * ky) as f32;
                }
            }
            (wr, k)
        })
        .collect();
    let mut roi_acc = vec![0f32; rw * rh * cn];
    let mut roi_w = vec![0f32; rw * rh * cn];
    let mut bg_acc = vec![0f32; w * h * cn];
    let mut bg_n = vec![0f32; w * h];
    // Room for the shift of a point inside its window and for the bicubic support.
    let margin = (s / 2 + 4) as f64;
    let batch = rayon::current_num_threads().max(1) * 4;
    for part in frames.chunks(batch) {
        type Done = (Option<(Vec<f32>, Vec<f32>)>, Option<Vec<Vec<f32>>>);
        let done: Result<Vec<Done>, String> = part
            .par_iter()
            .map(|&i| {
                crate::parx::simd(|| {
                    let (gdx, gdy) = (f64::from(a.dx[i]), f64::from(a.dy[i]));
                    let bg = if in_global[i] {
                        let f = frame(i)?;
                        Some(shift_inside(&f.data, w, h, cn, gdx, gdy))
                    } else {
                        None
                    };
                    if chosen_by[i].is_empty() {
                        return Ok((bg, None));
                    }
                    // The part of the frame the region reads: the region moved back by the shift.
                    let src = rect_around(
                        roi.x0 as f64 - gdx,
                        roi.y0 as f64 - gdy,
                        (roi.x0 + rw) as f64 - gdx,
                        (roi.y0 + rh) as f64 - gdy,
                        margin,
                        w,
                        h,
                    );
                    let f = frame_roi(i, src)?;
                    let (ox, oy) = ((roi.x0 as f64 - src.x0 as f64 - gdx) as f32, (roi.y0 as f64 - src.y0 as f64 - gdy) as f32);
                    // The region on the reference grid by the global shift alone, for the points.
                    let map_x: Vec<f32> = crate::parx::collect_range(rw * rh, |o| (o % rw) as f32 + ox);
                    let map_y: Vec<f32> = crate::parx::collect_range(rw * rh, |o| (o / rw) as f32 + oy);
                    // A mosaic is smoothed by the [1 2 1] kernel on both axes before the points read
                    // it: a luminance without the pattern of the colour filters.
                    let mono = if cfg.cfa.is_some() { mosaic_luminance(&f.data, f.width, f.height) } else { to_mono(&f) };
                    let probe = remap_cubic(&mono, f.width, f.height, 1, &map_x, &map_y, rw);
                    let (dx, dy, resp) = point_shifts(&ref_roi, &probe, rw, rh, &pts_roi, s);
                    let cf: Vec<f32> = crate::parx::map_collect(&resp[..], |r| r.clamp(0.0, 1.0));
                    let kp = keep_points(&dx, &dy, &cf);
                    // Every point that chose this frame reads its window with its own shift (the
                    // patch of the point moved as a whole), a point whose shift disagrees with the
                    // others with the median of the agreeing ones.
                    let good: Vec<usize> = (0..kp.len()).filter(|&j| kp[j]).collect();
                    let median = |v: &[f32]| -> f32 {
                        let mut m: Vec<f32> = good.iter().map(|&j| v[j]).collect();
                        if m.is_empty() {
                            return 0.0;
                        }
                        m.sort_by(f32::total_cmp);
                        m[m.len() / 2]
                    };
                    let (mdx, mdy) = (median(&dx), median(&dy));
                    // The points of this frame as one smooth field (as the global stack warps), read once on the
                    // region: patches moved each by its own noisy shift blur where neighbours disagree.
                    if cfg.cfa.is_none() && !good.is_empty() {
                        let pts: Vec<(usize, usize)> = good.iter().map(|&j| pts_roi[j]).collect();
                        let pick = |v: &[f32]| -> Vec<f32> { good.iter().map(|&j| v[j]).collect() };
                        let (fx, fy) = dense_field(rw, rh, &pts, &pick(&dx), &pick(&dy), &pick(&cf), s as f64 * 3.0);
                        let mx: Vec<f32> = crate::parx::collect_range(rw * rh, |o| (o % rw) as f32 + ox - fx[o]);
                        let my: Vec<f32> = crate::parx::collect_range(rw * rh, |o| (o / rw) as f32 + oy - fy[o]);
                        let warped = remap_cubic(&f.data, f.width, f.height, cn, &mx, &my, rw);
                        let patches: Vec<Vec<f32>> = chosen_by[i].iter().map(|&j| {
                            let (wr, _) = &windows[j];
                            let mut p = Vec::with_capacity(wr.w * wr.h * cn);
                            for y in 0..wr.h { let o = ((wr.y0 + y) * rw + wr.x0) * cn; p.extend_from_slice(&warped[o..o + wr.w * cn]); }
                            p
                        }).collect();
                        return Ok((bg, Some(patches)));
                    }
                    let patches: Vec<Vec<f32>> = chosen_by[i]
                        .iter()
                        .map(|&j| {
                            let (wr, _) = &windows[j];
                            let (sx, sy) = if kp[j] { (dx[j], dy[j]) } else { (mdx, mdy) };
                            if let Some(cfa) = cfg.cfa {
                                // The sample of the sensor nearest to where the pixel falls, in its own
                                // colour; NaN in the two colours it does not carry.
                                let mut patch = vec![f32::NAN; wr.w * wr.h * cn];
                                for q in 0..wr.w * wr.h {
                                    let px = ((wr.x0 + q % wr.w) as f32 + ox - sx).round();
                                    let py = ((wr.y0 + q / wr.w) as f32 + oy - sy).round();
                                    if px < 0.0 || py < 0.0 || px >= f.width as f32 || py >= f.height as f32 {
                                        continue;
                                    }
                                    let (px, py) = (px as usize, py as usize);
                                    let c = cfa[(py % 2) * 2 + px % 2];
                                    patch[q * cn + c.min(cn - 1)] = f.data[py * f.width + px];
                                }
                                return patch;
                            }
                            let mx: Vec<f32> = (0..wr.w * wr.h).map(|o| (wr.x0 + o % wr.w) as f32 + ox - sx).collect();
                            let my: Vec<f32> = (0..wr.w * wr.h).map(|o| (wr.y0 + o / wr.w) as f32 + oy - sy).collect();
                            remap_cubic(&f.data, f.width, f.height, cn, &mx, &my, wr.w)
                        })
                        .collect();
                    Ok((bg, Some(patches)))
                })
            })
            .collect();
        for (&i, (bg, local)) in part.iter().zip(done?) {
            if let Some((bg, cover)) = bg {
                crate::parx::each_mut_zip(&mut bg_acc[..], &bg[..], |s, v| {
                    *s += *v;
                });
                crate::parx::each_mut_zip(&mut bg_n[..], &cover[..], |s, v| {
                    *s += *v;
                });
            }
            if let Some(patches) = local {
                for (&j, patch) in chosen_by[i].iter().zip(&patches) {
                    let (wr, kw) = &windows[j];
                    for y in 0..wr.h {
                        let ry = wr.y0 + y;
                        for x in 0..wr.w {
                            let rx = wr.x0 + x;
                            let kv = kw[y * wr.w + x];
                            if kv <= 0.0 {
                                continue;
                            }
                            let o = ry * rw + rx;
                            let q = y * wr.w + x;
                            for c in 0..cn {
                                let v = patch[q * cn + c];
                                if v.is_nan() {
                                    continue;
                                }
                                roi_w[o * cn + c] += kv;
                                roi_acc[o * cn + c] += v * kv;
                            }
                        }
                    }
                }
            }
        }
    }
    let bg_n = &bg_n;
    let mut data: Vec<f32> = crate::parx::collect_range(bg_acc.len(), |o| {
        let n = bg_n[o / cn];
        if n > 1e-6 { bg_acc[o] / n } else { 0.0 }
    });
    // Inside the region the points rule; where their windows fade, the picture goes over to the
    // global share smoothly: the blend follows how much the windows cover the pixel (full from half
    // the weight of one window over every kept frame), so no edge of the region shows in the sky.
    let full = (per_point as f32 * 0.5).max(1e-6);
    for y in 0..rh {
        for x in 0..rw {
            let o = y * rw + x;
            let g = ((roi.y0 + y) * w + roi.x0 + x) * cn;
            for c in 0..cn {
                let wv = roi_w[o * cn + c];
                if wv <= 0.0 {
                    continue;
                }
                let t = (wv / full).min(1.0);
                let t = t * t * (3.0 - 2.0 * t);
                data[g + c] += (roi_acc[o * cn + c] / wv - data[g + c]) * t;
            }
        }
    }
    crate::parx::each_mut(&mut data[..], |v| *v = v.clamp(0.0, 1.0));
    Ok((Frame { width: w, height: h, channels: cn, data }, per_point))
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
    fn the_selection_keeps_the_points_on_the_disc_its_ring_or_the_rectangle() {
        let f = disc(160, 120, 80.0, 60.0);
        let m = to_mono(&f);
        let base = PlanetConfig { ap_size: 16, ap_spacing: 8, ap_min_mean: 0.0, surface: true, ..PlanetConfig::default() };
        // the grid of the surface mode is the tuned one unless the exact grid is asked
        let (tuned, s) = alignment_points(&m, 160, 120, &base);
        assert_eq!(s, 64);
        let exact = PlanetConfig { exact_grid: true, ..base.clone() };
        let (all, s) = alignment_points(&m, 160, 120, &exact);
        assert_eq!(s, 16);
        assert!(all.len() > tuned.len());
        let inside = |p: &(usize, usize), r: f64| ((p.0 as f64 - 80.0).powi(2) + (p.1 as f64 - 60.0).powi(2)).sqrt() <= r;
        let (disc_pts, _) = alignment_points(&m, 160, 120, &PlanetConfig { select: ApSelect::Disc, ..exact.clone() });
        assert!(!disc_pts.is_empty() && disc_pts.len() < all.len());
        assert!(disc_pts.iter().all(|p| inside(p, 44.0)), "{disc_pts:?}");
        let prom = PlanetConfig { select: ApSelect::Prominences { margin: 0.5, ratio: 0.0 }, ..exact.clone() };
        let (ring_pts, _) = alignment_points(&m, 160, 120, &prom);
        assert!(ring_pts.len() > disc_pts.len());
        assert!(ring_pts.iter().all(|p| inside(p, 64.0)));
        let roi = PlanetConfig { select: ApSelect::Roi { x: 0, y: 0, w: 80, h: 60 }, ..exact };
        let (roi_pts, _) = alignment_points(&m, 160, 120, &roi);
        assert!(!roi_pts.is_empty());
        assert!(roi_pts.iter().all(|p| p.0 + 8 <= 80 && p.1 + 8 <= 60));
    }

    #[test]
    fn round_is_half_to_even() {
        assert_eq!(py_round(2.5), 2.0);
        assert_eq!(py_round(3.5), 4.0);
        assert_eq!(py_round(1022.8), 1023.0);
    }
}
